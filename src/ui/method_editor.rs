use gpui::{
    App as GpuiApp, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Task, Window,
    div, px,
};
use gpui_component::{
    ActiveTheme, IconName, IndexPath, Sizable, WindowExt,
    button::Button,
    dialog::Dialog,
    h_flex,
    input::{Input, InputState},
    list::{List, ListDelegate, ListItem, ListState},
    scroll::ScrollableElement,
    select::{SearchableVec, Select, SelectState},
    v_flex,
};

use crate::{
    app::{App, hash_key},
    model::ConnectionId,
    xmlrpc::{Method, MethodId, Parameter},
};

const PARAMETER_TYPE_OPTIONS: &[&str] = &[
    "string",
    "int",
    "boolean",
    "double",
    "array",
    "struct",
    "dateTime.iso8601",
    "base64",
    "nil",
];

#[derive(Clone)]
struct ParameterEditorRow {
    id: u64,
    name_input: Entity<InputState>,
    type_select: Entity<SelectState<SearchableVec<String>>>,
}

struct ParameterListDelegate {
    rows_state: Entity<Vec<ParameterEditorRow>>,
    rows: Vec<ParameterEditorRow>,
}

impl ParameterListDelegate {
    fn new(rows_state: Entity<Vec<ParameterEditorRow>>, rows: Vec<ParameterEditorRow>) -> Self {
        Self { rows_state, rows }
    }

    fn set_rows(&mut self, rows: Vec<ParameterEditorRow>) {
        self.rows = rows;
    }
}

impl ListDelegate for ParameterListDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        _: &str,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &GpuiApp) -> usize {
        self.rows.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let row = self.rows.get(ix.row)?.clone();
        let rows_state = self.rows_state.clone();

        let remove_button = Button::new(("remove-parameter", row.id))
            .small()
            .icon(IconName::Delete)
            .on_click(move |_ev, _window, cx| {
                rows_state.update(cx, |rows, _| {
                    rows.retain(|existing| existing.id != row.id);
                });
                cx.notify(rows_state.entity_id());
            });

        Some(
            ListItem::new(ix).px_0().child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(Input::new(&row.name_input).flex_grow())
                    .child(Select::new(&row.type_select).w(px(180.0)))
                    .child(remove_button),
            ),
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .p_3()
            .text_color(cx.theme().muted_foreground)
            .child("No parameters")
    }

    fn set_selected_index(
        &mut self,
        _: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
    }
}

pub(crate) fn build_method_dialog(
    dialog: Dialog,
    window: &mut Window,
    cx: &mut GpuiApp,
    app_entity: Entity<App>,
    connection_id: ConnectionId,
    existing_method_id: Option<MethodId>,
    existing: Option<Method>,
) -> Dialog {
    let dialog_hash = hash_key(
        &existing_method_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| format!("method-{connection_id}")),
    );
    let existing_name = existing
        .as_ref()
        .map(|method| method.name.clone())
        .unwrap_or_default();
    let existing_help = existing
        .as_ref()
        .and_then(|method| method.help.clone())
        .unwrap_or_default();
    let existing_return_type = existing
        .as_ref()
        .and_then(|method| method.signature.first().cloned())
        .unwrap_or_default();
    let existing_parameters = existing
        .as_ref()
        .map(|method| method.parameters.clone())
        .unwrap_or_default();

    let name_state = window.use_keyed_state(("method-name", dialog_hash), cx, |window, cx| {
        InputState::new(window, cx)
            .placeholder("system.ping")
            .default_value(existing_name)
    });
    let help_state = window.use_keyed_state(("method-help", dialog_hash), cx, |window, cx| {
        InputState::new(window, cx)
            .multi_line(true)
            .placeholder("Optional help text")
            .default_value(existing_help)
    });
    let return_type_state =
        window.use_keyed_state(("method-return-type", dialog_hash), cx, |window, cx| {
            InputState::new(window, cx)
                .placeholder("string")
                .default_value(existing_return_type)
        });
    let next_parameter_id =
        window.use_keyed_state(("method-parameter-next-id", dialog_hash), cx, |_, _| {
            let count = existing_parameters.len().max(1);
            u64::try_from(count).unwrap_or(1)
        });
    let parameter_rows =
        window.use_keyed_state(("method-parameter-rows", dialog_hash), cx, |window, cx| {
            existing_parameters
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    build_parameter_row(
                        u64::try_from(index).unwrap_or(0),
                        parameter.name.clone(),
                        parameter
                            .type_hint
                            .clone()
                            .unwrap_or_else(|| "string".to_string()),
                        window,
                        cx,
                    )
                })
                .collect::<Vec<_>>()
        });
    let parameter_list =
        window.use_keyed_state(("method-parameter-list", dialog_hash), cx, |window, cx| {
            ListState::new(
                ParameterListDelegate::new(parameter_rows.clone(), parameter_rows.read(cx).clone()),
                window,
                cx,
            )
            .selectable(false)
        });

    parameter_list.update(cx, |list, cx| {
        list.delegate_mut()
            .set_rows(parameter_rows.read(cx).clone());
        cx.notify();
    });

    let name_state_submit = name_state.clone();
    let help_state_submit = help_state.clone();
    let return_type_state_submit = return_type_state.clone();
    let parameter_rows_submit = parameter_rows.clone();

    let add_parameter_button = Button::new(("add-parameter", dialog_hash))
        .small()
        .icon(IconName::Plus)
        .label("Add")
        .on_click({
            let next_parameter_id = next_parameter_id.clone();
            let parameter_rows = parameter_rows.clone();
            let parameter_list = parameter_list.clone();
            move |_ev, window, cx| {
                let row_id = next_parameter_id.update(cx, |next_id, _| {
                    let current = *next_id;
                    *next_id += 1;
                    current
                });
                let row =
                    build_parameter_row(row_id, String::new(), "string".to_string(), window, cx);
                parameter_rows.update(cx, |rows, _| rows.push(row));
                parameter_list.update(cx, |list, cx| {
                    list.delegate_mut()
                        .set_rows(parameter_rows.read(cx).clone());
                    cx.notify();
                });
                cx.notify(parameter_rows.entity_id());
            }
        });

    dialog
        .title(if existing_method_id.is_some() {
            "Edit Method"
        } else {
            "Add Method"
        })
        .confirm()
        .on_ok(move |_event, window, cx| {
            let method = match build_manual_method(
                name_state_submit.read(cx).value().as_ref(),
                help_state_submit.read(cx).value().as_ref(),
                return_type_state_submit.read(cx).value().as_ref(),
                &parameter_rows_submit.read(cx),
                cx,
            ) {
                Ok(method) => method,
                Err(message) => {
                    window.push_notification(message, cx);
                    return false;
                }
            };

            let existing_method_id = existing_method_id;
            let result = app_entity.update(cx, |app, cx| {
                let result = if let Some(existing_method_id) = existing_method_id {
                    app.update_manual_method(&connection_id, existing_method_id, method)
                } else {
                    app.add_manual_method(&connection_id, method)
                };
                cx.notify();
                result
            });

            match result {
                Ok(()) => true,
                Err(message) => {
                    window.push_notification(message, cx);
                    false
                }
            }
        })
        .child(
            div().max_h(px(520.0)).overflow_y_scrollbar().child(
                v_flex()
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Method Name")
                            .child(Input::new(&name_state)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Help Text")
                            .child(Input::new(&help_state).h(px(90.0))),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Return Type")
                            .child(Input::new(&return_type_state)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child("Parameters")
                                    .child(add_parameter_button),
                            )
                            .child(
                                List::new(&parameter_list)
                                    .max_h(px(220.0))
                                    .scrollbar_visible(false),
                            ),
                    ),
            ),
        )
}

fn build_manual_method(
    name: &str,
    help: &str,
    return_type: &str,
    parameter_rows: &[ParameterEditorRow],
    cx: &GpuiApp,
) -> Result<Method, String> {
    let method_name = name.trim();
    if method_name.is_empty() {
        return Err("Method name is required.".to_string());
    }

    let parameters = parameter_rows
        .iter()
        .enumerate()
        .map(|(index, row)| Parameter {
            name: normalize_parameter_name(row.name_input.read(cx).value().as_ref(), index),
            type_hint: row.type_select.read(cx).selected_value().cloned(),
            required: true,
        })
        .collect::<Vec<_>>();

    let mut signature = Vec::new();
    let return_type = return_type.trim();
    if !return_type.is_empty() {
        signature.push(return_type.to_string());
        signature.extend(
            parameters
                .iter()
                .filter_map(|parameter| parameter.type_hint.clone()),
        );
    }

    Ok(Method {
        id: MethodId::new(),
        name: method_name.to_string(),
        signature,
        help: normalize_optional_text(help),
        parameters,
    })
}

fn build_parameter_row(
    id: u64,
    name: String,
    type_hint: String,
    window: &mut Window,
    cx: &mut GpuiApp,
) -> ParameterEditorRow {
    let options = parameter_type_items();
    let selected = options
        .iter()
        .position(|option| option == &type_hint)
        .map(IndexPath::new);

    let name_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("arg1")
            .default_value(name)
    });
    let type_select =
        cx.new(|cx| SelectState::new(SearchableVec::new(options), selected, window, cx));

    ParameterEditorRow {
        id,
        name_input,
        type_select,
    }
}

fn normalize_parameter_name(name: &str, index: usize) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        format!("arg{}", index + 1)
    } else {
        trimmed.to_string()
    }
}

fn normalize_optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn parameter_type_items() -> Vec<String> {
    PARAMETER_TYPE_OPTIONS
        .iter()
        .map(|value| (*value).to_string())
        .collect()
}
