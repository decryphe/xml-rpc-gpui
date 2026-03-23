use gpui::*;
use gpui_component::{
    ActiveTheme, Disableable, IconName, IndexPath, Root, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    label::Label,
    list::{List, ListState},
    select::{SearchableVec, SelectEvent, SelectState},
    v_flex,
};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    time::Duration,
};
use strum::{IntoEnumIterator, VariantNames};

use crate::{
    model::{
        ConnectionDraft, ConnectionId, HistoryRecordMode, Language, ResponseFormat, ThemeName,
    },
    settings::{
        SettingsControls, SettingsRuntime, apply_theme_by_name, load_settings_file,
        save_settings_file,
    },
    ui::connection_editor::build_connection_dialog,
    ui::connection_list::ConnectionListDelegate,
    ui::history_list::HistoryListDelegate,
    ui::method_editor::build_method_dialog,
    ui::method_list::MethodListDelegate,
    ui::settings::render_settings_page,
    ui_helpers::AppUiHelpers,
    ui_state::{AppSection, AppUiState, ConnectionSummary},
    xmlrpc::{
        CallRecord, Method, MethodId,
        engine::{XmlRpcEvent, XmlRpcRuntime, json_to_params, value_to_pretty_json, value_to_pretty_xml},
        request_body_from_params,
    },
};

const CALL_HISTORY_LIMIT: usize = 30;

#[derive(Default)]
struct CallControls {
    parameter_inputs: Vec<Entity<InputState>>,
    response_input: Option<Entity<InputState>>,
}

pub struct App {
    state: AppUiState,
    settings_runtime: SettingsRuntime,
    settings_controls: SettingsControls,
    xmlrpc_runtime: XmlRpcRuntime,
    call_controls: CallControls,
}

impl App {
    pub fn new() -> Self {
        let (settings_runtime, connections) = load_settings_file();
        let mut state = AppUiState::default();
        state.connections_view.connections = connections;
        Self {
            state,
            settings_runtime,
            settings_controls: SettingsControls::default(),
            xmlrpc_runtime: XmlRpcRuntime::new(),
            call_controls: CallControls::default(),
        }
    }

    fn set_section(&mut self, section: AppSection) {
        self.state.set_section(section);
    }

    fn open_create_connection_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app_entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            build_connection_dialog(dialog, window, cx, app_entity.clone(), None)
        });
    }

    pub(crate) fn open_edit_connection_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(connection) = self.selected_connection().cloned() else {
            return;
        };
        let app_entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            build_connection_dialog(
                dialog,
                window,
                cx,
                app_entity.clone(),
                Some(connection.clone()),
            )
        });
    }

    fn open_create_method_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection_id) = self.state.connections_view.selected_connection_id else {
            return;
        };
        let app_entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            build_method_dialog(
                dialog,
                window,
                cx,
                app_entity.clone(),
                connection_id,
                None,
                None,
            )
        });
    }

    pub(crate) fn open_edit_method_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        method_id: MethodId,
    ) {
        let Some(connection_id) = self.state.connections_view.selected_connection_id else {
            return;
        };
        let Some(method) = self
            .selected_connection()
            .and_then(|connection| {
                connection
                    .manual_methods
                    .iter()
                    .find(|method| method.id == method_id)
            })
            .cloned()
        else {
            return;
        };
        let app_entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            build_method_dialog(
                dialog,
                window,
                cx,
                app_entity.clone(),
                connection_id,
                Some(method_id),
                Some(method.clone()),
            )
        });
    }

    fn ensure_xmlrpc_pump(&mut self, cx: &mut Context<Self>) {
        if self.xmlrpc_runtime.pump_started() {
            return;
        }
        let Some(event_rx) = self.xmlrpc_runtime.take_event_rx() else {
            return;
        };
        self.xmlrpc_runtime.mark_pump_started();

        let app_async = cx.to_async();
        let mut pump_app = app_async.clone();
        let foreground = app_async.foreground_executor().clone();
        let app_entity = cx.entity();
        foreground
            .spawn(async move {
                loop {
                    pump_app
                        .background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let mut drained = Vec::new();
                    while let Ok(event) = event_rx.try_recv() {
                        drained.push(event);
                    }
                    if drained.is_empty() {
                        continue;
                    }
                    for event in drained {
                        let _ = pump_app.update_entity(&app_entity, |app, cx| {
                            app.apply_xmlrpc_event(event);
                            cx.notify();
                        });
                    }
                }
            })
            .detach();
    }

    fn apply_xmlrpc_event(&mut self, event: XmlRpcEvent) {
        match event {
            XmlRpcEvent::Connected {
                connection_id,
                methods,
                warning,
            } => {
                if let Some(connection) = self
                    .state
                    .connections_view
                    .connections
                    .iter_mut()
                    .find(|conn| conn.id == connection_id)
                {
                    connection.mark_connected(methods);
                }
                if self.state.connections_view.selected_connection_id.as_ref()
                    == Some(&connection_id)
                {
                    let selected_method_id = self
                        .selected_connection()
                        .and_then(first_available_method)
                        .map(|method| method.id);
                    let response_body = normalize_response_text(
                        &warning
                            .clone()
                            .unwrap_or_else(|| "Connected. Introspection completed.".to_string()),
                    );
                    if let Some(method) =
                        selected_method_id.and_then(|id| self.selected_method_by_id(id))
                    {
                        self.state.connections_view.select_method_with_request(
                            method.id,
                            request_template_for_method(method),
                        );
                    } else {
                        self.state.connections_view.set_selected_method(None);
                        self.state
                            .connections_view
                            .sync_request_body("[]".to_string());
                    }
                    self.state.connections_view.set_response_body(response_body);
                }
                self.persist_settings();
            }
            XmlRpcEvent::Disconnected { connection_id } => {
                if let Some(connection) = self
                    .state
                    .connections_view
                    .connections
                    .iter_mut()
                    .find(|conn| conn.id == connection_id)
                {
                    connection.mark_disconnected();
                }
                if self.state.connections_view.selected_connection_id.as_ref()
                    == Some(&connection_id)
                {
                    self.state
                        .connections_view
                        .finish_request(normalize_response_text("Disconnected."));
                }
            }
            XmlRpcEvent::ConnectionError {
                connection_id,
                message,
            } => {
                self.xmlrpc_runtime.disconnect(&connection_id);
                if let Some(connection) = self
                    .state
                    .connections_view
                    .connections
                    .iter_mut()
                    .find(|conn| conn.id == connection_id)
                {
                    connection.mark_disconnected();
                }
                if self.state.connections_view.selected_connection_id.as_ref()
                    == Some(&connection_id)
                {
                    self.state
                        .connections_view
                        .finish_request(normalize_response_text(&message));
                }
            }
            XmlRpcEvent::CallCompleted {
                connection_id,
                response,
                record,
            } => {
                if let Some(connection) = self
                    .state
                    .connections_view
                    .connections
                    .iter_mut()
                    .find(|conn| conn.id == connection_id)
                {
                    connection.record_call(
                        record,
                        CALL_HISTORY_LIMIT,
                        self.settings_runtime.history_record_mode,
                    );
                }
                if self.state.connections_view.selected_connection_id.as_ref()
                    == Some(&connection_id)
                {
                    self.state
                        .connections_view
                        .finish_request(normalize_response_text(&format_response_value(
                            &response,
                            self.settings_runtime.default_response_format,
                        )));
                }
                self.persist_settings();
            }
            XmlRpcEvent::CallFailed {
                connection_id,
                record,
            } => {
                if let Some(connection) = self
                    .state
                    .connections_view
                    .connections
                    .iter_mut()
                    .find(|conn| conn.id == connection_id)
                {
                    connection.record_call(
                        record.clone(),
                        CALL_HISTORY_LIMIT,
                        self.settings_runtime.history_record_mode,
                    );
                }
                if self.state.connections_view.selected_connection_id.as_ref()
                    == Some(&connection_id)
                {
                    self.state
                        .connections_view
                        .finish_request(normalize_response_text(
                            &record
                                .error
                                .unwrap_or_else(|| "XML-RPC call failed.".to_string()),
                        ));
                }
                self.persist_settings();
            }
        }
    }

    fn selected_connection(&self) -> Option<&ConnectionSummary> {
        let selected = self
            .state
            .connections_view
            .selected_connection_id
            .as_ref()?;
        self.state
            .connections_view
            .connections
            .iter()
            .find(|connection| &connection.id == selected)
    }

    fn selected_connection_mut(&mut self) -> Option<&mut ConnectionSummary> {
        let selected = self.state.connections_view.selected_connection_id?;
        self.state
            .connections_view
            .connections
            .iter_mut()
            .find(|connection| connection.id == selected)
    }

    fn selected_method(&self) -> Option<&Method> {
        let id = self.state.connections_view.selected_method_id?;
        self.selected_method_by_id(id)
    }

    fn selected_method_by_id(&self, id: MethodId) -> Option<&Method> {
        let connection = self.selected_connection()?;
        connection
            .manual_methods
            .iter()
            .find(|method| method.id == id)
            .or_else(|| {
                connection
                    .introspected_methods
                    .iter()
                    .find(|method| method.id == id)
            })
    }

    pub(crate) fn select_connection(&mut self, connection_id: ConnectionId) {
        self.state.connections_view.select_connection(connection_id);
        self.set_section(AppSection::Connections);
    }

    pub(crate) fn select_method(&mut self, method_id: MethodId) {
        self.state
            .connections_view
            .set_selected_method(Some(method_id));
        if self.state.connections_view.last_request_method_id != Some(method_id) {
            if let Some(method) = self.selected_method_by_id(method_id) {
                self.state
                    .connections_view
                    .select_method_with_request(method_id, request_template_for_method(method));
            }
        }
    }

    pub(crate) fn upsert_connection_from_draft(
        &mut self,
        existing_id: Option<ConnectionId>,
        draft: ConnectionDraft,
    ) -> Option<ConnectionId> {
        let existing_methods = existing_id
            .as_ref()
            .and_then(|id| {
                self.state
                    .connections_view
                    .connections
                    .iter()
                    .find(|conn| &conn.id == id)
                    .map(|conn| conn.manual_methods.clone())
            })
            .unwrap_or_default();
        let existing_history = existing_id
            .as_ref()
            .and_then(|id| {
                self.state
                    .connections_view
                    .connections
                    .iter()
                    .find(|conn| &conn.id == id)
                    .map(|conn| conn.call_history.clone())
            })
            .unwrap_or_default();

        let mut connection = ConnectionSummary::try_from(draft).ok()?;
        connection.id = existing_id.unwrap_or_else(ConnectionId::new);
        connection.manual_methods = existing_methods;
        connection.call_history = existing_history;

        if let Some(id) = existing_id {
            if let Some(item) = self
                .state
                .connections_view
                .connections
                .iter_mut()
                .find(|item| item.id == id)
            {
                *item = connection.clone();
            }
        } else {
            self.state
                .connections_view
                .connections
                .push(connection.clone());
        }

        self.select_connection(connection.id);
        self.persist_settings();
        Some(connection.id)
    }

    pub(crate) fn add_manual_method(
        &mut self,
        connection_id: &ConnectionId,
        method: Method,
    ) -> Result<(), String> {
        let Some(connection) = self
            .state
            .connections_view
            .connections
            .iter_mut()
            .find(|conn| conn.id == *connection_id)
        else {
            return Err("Select a connection before adding a method.".to_string());
        };

        if connection
            .manual_methods
            .iter()
            .any(|existing| existing.same_shape_as(&method))
        {
            return Err(format!(
                "A manually added entry for '{}' with the same signature already exists.",
                method.name
            ));
        }

        connection.manual_methods.push(method.clone());
        connection
            .manual_methods
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.state
            .connections_view
            .select_method_with_request(method.id, request_template_for_method(&method));
        self.persist_settings();
        Ok(())
    }

    pub(crate) fn update_manual_method(
        &mut self,
        connection_id: &ConnectionId,
        original_id: MethodId,
        mut method: Method,
    ) -> Result<(), String> {
        let Some(connection) = self
            .state
            .connections_view
            .connections
            .iter_mut()
            .find(|conn| conn.id == *connection_id)
        else {
            return Err("Select a connection before editing a method.".to_string());
        };

        if connection
            .manual_methods
            .iter()
            .any(|existing| existing.id != original_id && existing.same_shape_as(&method))
        {
            return Err(format!(
                "A manually added entry for '{}' with the same signature already exists.",
                method.name
            ));
        }

        let Some(existing) = connection
            .manual_methods
            .iter_mut()
            .find(|existing| existing.id == original_id)
        else {
            return Err("The selected manual method could not be found.".to_string());
        };

        method.id = existing.id;
        *existing = method.clone();
        connection
            .manual_methods
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.state
            .connections_view
            .select_method_with_request(method.id, request_template_for_method(&method));
        self.persist_settings();
        Ok(())
    }

    pub(crate) fn remove_manual_method(
        &mut self,
        connection_id: &ConnectionId,
        method_id: MethodId,
    ) -> Result<(), String> {
        let Some(connection) = self
            .state
            .connections_view
            .connections
            .iter_mut()
            .find(|conn| conn.id == *connection_id)
        else {
            return Err("Select a connection before deleting a method.".to_string());
        };

        let original_len = connection.manual_methods.len();
        connection
            .manual_methods
            .retain(|method| method.id != method_id);

        if connection.manual_methods.len() == original_len {
            return Err("The selected manual method could not be found.".to_string());
        }

        if self.state.connections_view.selected_method_id == Some(method_id) {
            self.state.connections_view.selected_method_id =
                first_available_method(connection).map(|method| method.id);

            if let Some(selected_id) = self.state.connections_view.selected_method_id {
                if let Some(method) = self.selected_method_by_id(selected_id) {
                    self.state.connections_view.select_method_with_request(
                        selected_id,
                        request_template_for_method(method),
                    );
                }
            } else {
                self.state
                    .connections_view
                    .sync_request_body("[]".to_string());
                self.state.connections_view.last_request_method_id = None;
            }
        }

        self.persist_settings();
        Ok(())
    }

    pub(crate) fn connect_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = self.selected_connection().cloned() else {
            return;
        };
        self.ensure_xmlrpc_pump(cx);
        self.state
            .connections_view
            .set_response_body(normalize_response_text(&format!(
                "Connecting to {} and loading XML-RPC introspection...",
                connection.endpoint
            )));
        self.xmlrpc_runtime.connect(connection);
        window.push_notification("Connecting to XML-RPC server", cx);
    }

    pub(crate) fn disconnect_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection_id) = self.selected_connection().map(|conn| conn.id) else {
            return;
        };
        self.xmlrpc_runtime.disconnect(&connection_id);
        if let Some(connection) = self.selected_connection_mut() {
            connection.mark_disconnected();
        }
        self.state.connections_view.request_in_flight = false;
        window.push_notification("Disconnected", cx);
    }

    fn call_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = self.selected_connection().cloned() else {
            return;
        };
        let Some(method) = self.selected_method().cloned() else {
            window.push_notification("Select a method to call.", cx);
            return;
        };
        if !connection.is_connected {
            window.push_notification("Connect before calling a method.", cx);
            return;
        }

        let (body, args) = if method.parameters.is_empty() {
            ("[]".to_string(), Vec::new())
        } else {
            let args = match structured_params_from_inputs(
                &method,
                &self.call_controls.parameter_inputs,
                cx,
            ) {
                Ok(args) => args,
                Err(message) => {
                    window.push_notification(message, cx);
                    return;
                }
            };
            (request_body_from_params(&args), args)
        };

        self.state
            .connections_view
            .start_request(body, normalize_response_text("Calling method..."));
        self.xmlrpc_runtime.call(&connection.id, method, args);
    }

    pub(crate) fn recall_history_entry(&mut self, record: &CallRecord) {
        self.state.connections_view.recall_request(
            record
                .method
                .as_ref()
                .and_then(|method| self.find_matching_method_id(method)),
            record.request_body.clone(),
            normalize_response_text("Recalled history entry into the request editor."),
        );
    }

    pub(crate) fn recall_and_execute_history_entry(
        &mut self,
        record: &CallRecord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.recall_history_entry(record);

        let Some(connection) = self.selected_connection().cloned() else {
            return;
        };
        if !connection.is_connected {
            window.push_notification("Connect before calling a method.", cx);
            return;
        }

        let method_id = record
            .method
            .as_ref()
            .and_then(|method| self.find_matching_method_id(method));
        let method = method_id
            .and_then(|id| self.selected_method_by_id(id).cloned())
            .or_else(|| record.method.clone())
            .unwrap_or_else(|| Method {
                id: MethodId::new(),
                name: record.method_name.clone(),
                signature: Vec::new(),
                help: None,
                parameters: Vec::new(),
            });

        let args = match json_to_params(&record.request_body) {
            Ok(args) => args,
            Err(message) => {
                window.push_notification(message, cx);
                return;
            }
        };

        self.state.connections_view.start_request(
            record.request_body.clone(),
            normalize_response_text("Calling method..."),
        );
        self.xmlrpc_runtime.call(&connection.id, method, args);
    }

    pub(crate) fn clear_selected_history(&mut self) {
        if let Some(connection) = self.selected_connection_mut() {
            connection.clear_call_history();
            self.persist_settings();
        }
    }

    pub(crate) fn delete_history_entry(&mut self, record: &CallRecord) {
        if let Some(connection) = self.selected_connection_mut()
            && connection.remove_call_record(record)
        {
            self.persist_settings();
        }
    }

    fn persist_settings(&self) {
        let _ = save_settings_file(
            &self.settings_runtime,
            &self.state.connections_view.connections,
        );
    }

    pub(crate) fn remove_connection(&mut self, connection_id: &ConnectionId) {
        self.xmlrpc_runtime.disconnect(connection_id);
        self.state
            .connections_view
            .connections
            .retain(|connection| connection.id != *connection_id);

        if self.state.connections_view.selected_connection_id.as_ref() == Some(connection_id) {
            if let Some(next_id) = self
                .state
                .connections_view
                .connections
                .first()
                .map(|connection| connection.id)
            {
                self.select_connection(next_id);
            } else {
                self.state.connections_view.clear_selection();
            }
        }

        self.persist_settings();
    }

    pub(crate) fn reset_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_runtime = SettingsRuntime::default();
        self.persist_settings();
        self.sync_settings_controls(window, cx);
        apply_theme_by_name(cx, &self.settings_runtime.theme);
    }

    pub(crate) fn settings_runtime(&self) -> &SettingsRuntime {
        &self.settings_runtime
    }

    pub(crate) fn settings_controls(&self) -> &SettingsControls {
        &self.settings_controls
    }

    pub(crate) fn set_pretty_print_responses(&mut self, enabled: bool) {
        self.settings_runtime.pretty_print_responses = enabled;
        self.persist_settings();
    }

    pub(crate) fn set_history_record_mode(&mut self, mode: HistoryRecordMode) {
        self.settings_runtime.history_record_mode = mode;
        self.persist_settings();
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .size_full()
            .child(self.render_main(window, cx))
            .children(Root::render_dialog_layer(window, cx))
            .children(Root::render_sheet_layer(window, cx))
            .children(Root::render_notification_layer(window, cx))
    }
}

impl App {
    fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.state.active_section {
            AppSection::Connections => self.render_connections(window, cx).into_any_element(),
            AppSection::Settings => self.render_settings_layout(window, cx).into_any_element(),
        }
    }

    fn render_connections(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content = if self.state.connections_view.selected_connection_id.is_none() {
            self.render_create_connection_panel(window, cx)
                .into_any_element()
        } else {
            self.render_connection_workspace(window, cx)
        };

        h_flex()
            .size_full()
            .child(self.render_connection_list(window, cx))
            .child(content)
    }

    fn render_settings_layout(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .size_full()
            .child(self.render_connection_list(window, cx))
            .child(self.render_settings(window, cx))
    }

    fn render_create_connection_panel(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on_create = cx.listener(|app, _ev: &ClickEvent, window, cx| {
            app.open_create_connection_dialog(window, cx);
        });

        div()
            .size_full()
            .bg(cx.theme().muted)
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .gap_3()
                    .items_center()
                    .child("Create your first XML-RPC connection")
                    .child(
                        Button::new("create-connection")
                            .primary()
                            .label("Create Connection")
                            .on_click(on_create),
                    ),
            )
    }

    fn render_connection_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(connection) = self.selected_connection().cloned() else {
            return div().into_any_element();
        };
        let selected_method = self.selected_method().cloned();

        h_flex()
            .size_full()
            .child(self.render_method_browser(window, cx, &connection))
            .child(self.render_call_panel(window, cx, &connection, selected_method.as_ref()))
            .into_any_element()
    }

    fn render_connection_list(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on_new = cx.listener(|app, _ev: &ClickEvent, window, cx| {
            app.open_create_connection_dialog(window, cx);
        });
        let on_settings = cx.listener(|app, _ev: &ClickEvent, _window, cx| {
            app.set_section(AppSection::Settings);
            cx.notify();
        });
        let app_entity = cx.entity();
        let connection_list = window.use_keyed_state("connection-list", cx, |window, cx| {
            ListState::new(
                ConnectionListDelegate::new(
                    app_entity.clone(),
                    self.state.connections_view.connections.clone(),
                    self.state.connections_view.selected_connection_id,
                ),
                window,
                cx,
            )
        });

        connection_list.update(cx, |list, cx| {
            list.delegate_mut().update_connections(
                self.state.connections_view.connections.clone(),
                self.state.connections_view.selected_connection_id,
            );

            let selected_index = list.delegate().selected_index();
            if list.selected_index() != selected_index {
                list.set_selected_index(selected_index, window, cx);
            }
        });

        let title = h_flex()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().sidebar_border)
            .items_center()
            .gap_1()
            .child(Label::new("XML-RPC-GPUI").flex_grow())
            .child(
                Button::new("new-connection")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .on_click(on_new),
            )
            .child(
                Button::new("open-settings")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .on_click(on_settings),
            );

        v_flex()
            .w(px(360.0))
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(title)
            .child(
                List::new(&connection_list)
                    .size_full()
                    .search_placeholder("Search connections")
                    .scrollbar_visible(false),
            )
    }

    fn render_method_browser(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        connection: &ConnectionSummary,
    ) -> impl IntoElement {
        let app_entity = cx.entity();
        let selected_method_id = self.state.connections_view.selected_method_id;
        let method_list = window.use_keyed_state(
            ("method-list", hash_key(&connection.id.to_string())),
            cx,
            |window, cx| {
                ListState::new(
                    MethodListDelegate::new(
                        app_entity.clone(),
                        connection.id,
                        connection.manual_methods.clone(),
                        connection.introspected_methods.clone(),
                        selected_method_id,
                        connection.is_connected,
                    ),
                    window,
                    cx,
                )
                .searchable(true)
            },
        );

        method_list.update(cx, |list, cx| {
            list.delegate_mut().update_connection(
                connection.id,
                connection.manual_methods.clone(),
                connection.introspected_methods.clone(),
                self.state.connections_view.selected_method_id,
                connection.is_connected,
            );

            let selected_index = list.delegate().selected_index();
            if list.selected_index() != selected_index {
                list.set_selected_index(selected_index, window, cx);
            }
        });

        let title = h_flex()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().sidebar_border)
            .justify_between()
            .items_center()
            .child(Label::new("Methods").flex_grow())
            .child(
                Button::new("add-method")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|app, _ev: &ClickEvent, window, cx| {
                        app.open_create_method_dialog(window, cx);
                    })),
            );

        v_flex()
            .w(px(320.0))
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(title)
            .child(
                List::new(&method_list)
                    .size_full()
                    .search_placeholder("Search methods")
                    .scrollbar_visible(false),
            )
    }

    fn render_call_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        connection: &ConnectionSummary,
        method: Option<&Method>,
    ) -> impl IntoElement {
        let parameter_inputs = method
            .map(|method| {
                method
                    .parameters
                    .iter()
                    .enumerate()
                    .map(|(index, parameter)| {
                        let state_key = format!("{}::{}::{}", method.id, index, parameter.name);
                        let placeholder = parameter.input_placeholder().to_string();
                        let is_multi_line = parameter.supports_multiline_input();
                        window.use_keyed_state(
                            ("rpc-parameter-input", hash_key(&state_key)),
                            cx,
                            move |window, cx| {
                                InputState::new(window, cx)
                                    .multi_line(is_multi_line)
                                    .soft_wrap(is_multi_line)
                                    .placeholder(placeholder)
                            },
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let response_state = window.use_keyed_state("rpc-response", cx, |window, cx| {
            InputState::new(window, cx)
                .code_editor("plaintext")
                .line_number(false)
                .soft_wrap(true)
                .multi_line(true)
                .placeholder("Responses appear here")
        });

        self.call_controls.parameter_inputs = parameter_inputs.clone();
        self.call_controls.response_input = Some(response_state.clone());

        if self.state.connections_view.request_body_needs_sync {
            if let Some(method) = method {
                sync_parameter_inputs_from_request(
                    &parameter_inputs,
                    method,
                    &self.state.connections_view.request_body,
                    window,
                    cx,
                );
            }
            self.state.connections_view.request_body_needs_sync = false;
        }
        sync_input_value(
            &response_state,
            &self.state.connections_view.response_body,
            window,
            cx,
        );

        let selected_help = method
            .and_then(|item| item.help.as_deref())
            .map(str::trim)
            .filter(|help| !help.is_empty())
            .map(ToOwned::to_owned);
        let selected_signature = method
            .map(ToString::to_string)
            .unwrap_or_else(|| "No method selected".to_string());

        let call_label = if self.state.connections_view.request_in_flight {
            "Calling..."
        } else {
            "Call"
        };
        let on_call = cx.listener(|app, _ev: &ClickEvent, window, cx| {
            app.call_selected(window, cx);
            cx.notify();
        });
        let on_clear_history = cx.listener(|app, _ev: &ClickEvent, _window, cx| {
            app.clear_selected_history();
            cx.notify();
        });

        let app_entity = cx.entity();
        let history_list = window.use_keyed_state(
            ("history-list", hash_key(&connection.id.to_string())),
            cx,
            |window, cx| {
                ListState::new(
                    HistoryListDelegate::new(app_entity.clone(), connection.call_history.clone()),
                    window,
                    cx,
                )
                .searchable(true)
                .selectable(false)
            },
        );
        history_list.update(cx, |list, cx| {
            list.delegate_mut()
                .update_entries(connection.call_history.clone());
            cx.notify();
        });

        let title = h_flex()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().sidebar_border)
            .justify_between()
            .items_center()
            .child(Label::new(selected_signature).flex_grow())
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("clear-history")
                            .ghost()
                            .small()
                            .label("Clear History")
                            .disabled(connection.call_history.is_empty())
                            .on_click(on_clear_history),
                    )
                    .child(
                        Button::new("call-method")
                            .primary()
                            .small()
                            .label(call_label)
                            .disabled(self.state.connections_view.request_in_flight)
                            .on_click(on_call),
                    ),
            );

        let selected_help = selected_help.map(|help| {
            div()
                .p_3()
                .border_b_1()
                .border_color(cx.theme().sidebar_border)
                .child(cx.subtitle(help))
        });

        v_flex()
            .size_full()
            .child(title)
            .children(selected_help.into_iter())
            .child(render_parameter_editor(&parameter_inputs, method, cx))
            .child(
                div()
                    .py_1()
                    .px_3()
                    .child(Input::new(&response_state).disabled(true).h(px(180.0))),
            )
            .child(
                div().flex_grow().child(
                    List::new(&history_list)
                        .size_full()
                        .search_placeholder("Search history")
                        .scrollbar_visible(true),
                ),
            )
    }

    fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_settings_page(self, window, cx)
    }

    pub(crate) fn ensure_settings_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_controls.initialized {
            return;
        }

        let language_items: Vec<String> = Language::VARIANTS
            .iter()
            .map(|value| value.to_string())
            .collect();
        let language_selected =
            find_index(&language_items, &self.settings_runtime.language.to_string());
        let language_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(language_items),
                language_selected,
                window,
                cx,
            )
        });

        let mut theme_items: Vec<String> = gpui_component::ThemeRegistry::global(cx)
            .themes()
            .keys()
            .map(|name| name.to_string())
            .collect();
        theme_items.sort();
        if theme_items.is_empty() {
            theme_items = vec!["Ayu Light".to_string(), "Ayu Dark".to_string()];
        }
        let theme_selected = find_index(&theme_items, &self.settings_runtime.theme.to_string());
        let theme_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(theme_items), theme_selected, window, cx)
        });

        let response_format_items: Vec<String> = ResponseFormat::iter()
            .map(|value| value.to_string())
            .collect();
        let response_format_selected = find_index(
            &response_format_items,
            &self.settings_runtime.default_response_format.to_string(),
        );
        let response_format_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(response_format_items),
                response_format_selected,
                window,
                cx,
            )
        });

        let history_record_mode_items: Vec<String> = HistoryRecordMode::iter()
            .map(|value| value.to_string())
            .collect();
        let history_record_mode_selected = find_index(
            &history_record_mode_items,
            &self.settings_runtime.history_record_mode.to_string(),
        );
        let history_record_mode_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(history_record_mode_items),
                history_record_mode_selected,
                window,
                cx,
            )
        });

        let response_limit_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(app_default_number(
                    &self.settings_runtime.response_display_limit_kb,
                ))
                .placeholder("Response size limit (KB)")
        });
        let timeout_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(app_default_number(
                    &self.settings_runtime.request_timeout_secs,
                ))
                .placeholder("Request timeout (seconds)")
        });

        let mut subscriptions = Vec::new();

        subscriptions.push(cx.subscribe_in(&language_select, window, {
            move |app: &mut App,
                  _select,
                  event: &SelectEvent<SearchableVec<String>>,
                  _window,
                  cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    app.settings_runtime.language = value.parse().unwrap_or(Language::English);
                    app.persist_settings();
                    cx.notify();
                }
            }
        }));

        subscriptions.push(cx.subscribe_in(&theme_select, window, {
            move |app: &mut App,
                  _select,
                  event: &SelectEvent<SearchableVec<String>>,
                  _window,
                  cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    let theme = value.parse().unwrap_or(ThemeName::AyuLight);
                    app.settings_runtime.theme = theme.clone();
                    app.persist_settings();
                    apply_theme_by_name(cx, &theme);
                    cx.notify();
                }
            }
        }));

        subscriptions.push(cx.subscribe_in(&response_format_select, window, {
            move |app: &mut App,
                  _select,
                  event: &SelectEvent<SearchableVec<String>>,
                  _window,
                  cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    app.settings_runtime.default_response_format =
                        value.parse().unwrap_or(ResponseFormat::Auto);
                    app.persist_settings();
                    cx.notify();
                }
            }
        }));

        subscriptions.push(cx.subscribe_in(&history_record_mode_select, window, {
            move |app: &mut App,
                  _select,
                  event: &SelectEvent<SearchableVec<String>>,
                  _window,
                  cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    app.set_history_record_mode(
                        value.parse().unwrap_or(HistoryRecordMode::RecentCommands),
                    );
                    cx.notify();
                }
            }
        }));

        subscriptions.push(cx.subscribe_in(&response_limit_input, window, {
            move |app: &mut App, input, event: &InputEvent, window, cx| {
                if let InputEvent::Change = event {
                    input.update(cx, |input, cx| {
                        if let Some(value) = parse_u32(input.value().as_ref()) {
                            app.settings_runtime.response_display_limit_kb = value.max(1);
                            app.persist_settings();
                        } else {
                            input.set_value(
                                app_default_number(&app.settings_runtime.response_display_limit_kb),
                                window,
                                cx,
                            );
                        }
                    });
                }
            }
        }));

        subscriptions.push(cx.subscribe_in(&timeout_input, window, {
            move |app: &mut App, input, event: &InputEvent, window, cx| {
                if let InputEvent::Change = event {
                    input.update(cx, |input, cx| {
                        if let Some(value) = parse_u32(input.value().as_ref()) {
                            app.settings_runtime.request_timeout_secs = value.max(1);
                            app.persist_settings();
                        } else {
                            input.set_value(
                                app_default_number(&app.settings_runtime.request_timeout_secs),
                                window,
                                cx,
                            );
                        }
                    });
                }
            }
        }));

        self.settings_controls = SettingsControls {
            initialized: true,
            language_select: Some(language_select),
            theme_select: Some(theme_select),
            response_format_select: Some(response_format_select),
            history_record_mode_select: Some(history_record_mode_select),
            response_limit_input: Some(response_limit_input),
            timeout_input: Some(timeout_input),
            _subscriptions: subscriptions,
        };
    }

    fn sync_settings_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_controls.initialized {
            return;
        }

        if let Some(select) = &self.settings_controls.language_select {
            select.update(cx, |select, cx| {
                let value = self.settings_runtime.language.to_string();
                select.set_selected_value(&value, window, cx);
            });
        }

        if let Some(select) = &self.settings_controls.theme_select {
            select.update(cx, |select, cx| {
                let value = self.settings_runtime.theme.to_string();
                select.set_selected_value(&value, window, cx);
            });
        }

        if let Some(select) = &self.settings_controls.response_format_select {
            select.update(cx, |select, cx| {
                let value = self.settings_runtime.default_response_format.to_string();
                select.set_selected_value(&value, window, cx);
            });
        }

        if let Some(select) = &self.settings_controls.history_record_mode_select {
            select.update(cx, |select, cx| {
                let value = self.settings_runtime.history_record_mode.to_string();
                select.set_selected_value(&value, window, cx);
            });
        }

        if let Some(input) = &self.settings_controls.response_limit_input {
            input.update(cx, |input, cx| {
                input.set_value(
                    app_default_number(&self.settings_runtime.response_display_limit_kb),
                    window,
                    cx,
                );
            });
        }

        if let Some(input) = &self.settings_controls.timeout_input {
            input.update(cx, |input, cx| {
                input.set_value(
                    app_default_number(&self.settings_runtime.request_timeout_secs),
                    window,
                    cx,
                );
            });
        }
    }
}

fn sync_input_value(
    state: &Entity<InputState>,
    desired: &str,
    window: &mut Window,
    cx: &mut gpui::Context<App>,
) {
    let current = state.read(cx).value().to_string();
    if current != desired {
        state.update(cx, |state, cx| {
            state.set_value(desired.to_string(), window, cx);
        });
    }
}

fn sync_parameter_inputs_from_request(
    inputs: &[Entity<InputState>],
    method: &Method,
    request_body: &str,
    window: &mut Window,
    cx: &mut gpui::Context<App>,
) {
    let values = method.parameter_input_values_from_request(request_body);
    for (input, value) in inputs.iter().zip(values) {
        sync_input_value(input, &value, window, cx);
    }
}

fn render_parameter_editor(
    parameter_inputs: &[Entity<InputState>],
    method: Option<&Method>,
    cx: &mut Context<App>,
) -> AnyElement {
    let Some(method) = method else {
        return div().into_any_element();
    };

    if method.parameters.is_empty() {
        return div().into_any_element();
    }

    let mut content = v_flex().gap_1().py_2();
    for (index, parameter) in method.parameters.iter().enumerate() {
        let Some(input) = parameter_inputs.get(index) else {
            continue;
        };
        let label = parameter.input_label();
        let hint = parameter.display_type_name();
        content = content.child(
            h_flex()
                .px_3()
                .gap_1()
                .justify_between()
                .items_center()
                .child(label)
                .child(
                    div()
                        .flex_grow()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint.to_string()),
                )
                .child(Input::new(input).w(px(240.0))),
        );
    }

    content.into_any_element()
}

fn first_available_method(connection: &ConnectionSummary) -> Option<&Method> {
    connection
        .manual_methods
        .first()
        .or_else(|| connection.introspected_methods.first())
}

fn request_template_for_method(method: &Method) -> String {
    method.request_template()
}

fn structured_params_from_inputs(
    method: &Method,
    inputs: &[Entity<InputState>],
    cx: &gpui::App,
) -> Result<Vec<dxr::Value>, String> {
    let raw_values = inputs
        .iter()
        .map(|input| input.read(cx).value().to_string())
        .collect::<Vec<_>>();
    method.params_from_input_values(&raw_values)
}

fn normalize_response_text(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.contains('<') && trimmed.contains('>') {
        trimmed.replace("><", ">\n<")
    } else {
        trimmed.to_string()
    }
}

fn format_response_value(value: &dxr::Value, format: ResponseFormat) -> String {
    match format {
        ResponseFormat::Auto | ResponseFormat::Json => value_to_pretty_json(value),
        ResponseFormat::Xml => value_to_pretty_xml(value),
        ResponseFormat::Plaintext => match value {
            dxr::Value::String(text) => text.clone(),
            _ => value_to_pretty_json(value),
        },
    }
}

impl App {
    fn find_matching_method_id(&self, target: &Method) -> Option<MethodId> {
        let connection = self.selected_connection()?;
        connection
            .manual_methods
            .iter()
            .chain(connection.introspected_methods.iter())
            .find(|method| method.same_shape_as(target))
            .map(|method| method.id)
    }
}

fn find_index<S: AsRef<str>>(items: &[S], value: &str) -> Option<IndexPath> {
    items
        .iter()
        .position(|item| item.as_ref() == value)
        .map(|ix| IndexPath::default().row(ix))
}

fn parse_u32(value: &str) -> Option<u32> {
    value.trim().parse::<u32>().ok()
}

fn app_default_number(value: &u32) -> SharedString {
    SharedString::from(value.to_string())
}

pub(crate) fn hash_key(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

pub fn open_main_window(cx: &mut AsyncApp) {
    let _ = cx.open_window(WindowOptions::default(), |window, cx| {
        let view = cx.new(|_| App::new());
        view.update(cx, |app, cx| {
            apply_theme_by_name(cx, &app.settings_runtime.theme);
        });
        cx.new(|cx| Root::new(view, window, cx))
    });
}
