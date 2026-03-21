use gpui::{App as GpuiApp, Entity, ParentElement, Styled, Window, div, px};
use gpui_component::{
    dialog::Dialog,
    h_flex,
    input::{Input, InputState},
    scroll::ScrollableElement,
    switch::Switch,
    v_flex,
    WindowExt,
};

use crate::{
    app::{App, hash_key},
    model::ConnectionDraft,
    ui_state::ConnectionSummary,
};

pub(crate) fn build_connection_dialog(
    dialog: Dialog,
    window: &mut Window,
    cx: &mut GpuiApp,
    app_entity: Entity<App>,
    existing: Option<ConnectionSummary>,
) -> Dialog {
    let existing_id = existing.as_ref().map(|connection| connection.id);
    let dialog_hash = hash_key(
        &existing_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "new-connection".to_string()),
    );
    let existing_name = existing
        .as_ref()
        .map(|connection| connection.name.clone())
        .unwrap_or_default();
    let existing_endpoint = existing
        .as_ref()
        .map(|connection| connection.endpoint.clone())
        .unwrap_or_else(|| "http://localhost:8080/RPC2".to_string());
    let existing_username = existing
        .as_ref()
        .and_then(|connection| connection.username.clone())
        .unwrap_or_default();
    let existing_password = existing
        .as_ref()
        .and_then(|connection| connection.password.clone())
        .unwrap_or_default();
    let existing_basic_auth = existing
        .as_ref()
        .map(|connection| connection.use_basic_auth)
        .unwrap_or(false);

    let name_state = window.use_keyed_state(("connection-name", dialog_hash), cx, |window, cx| {
        InputState::new(window, cx).default_value(existing_name)
    });
    let endpoint_state =
        window.use_keyed_state(("connection-endpoint", dialog_hash), cx, |window, cx| {
            InputState::new(window, cx)
                .placeholder("https://server.example/RPC2")
                .default_value(existing_endpoint)
        });
    let username_state =
        window.use_keyed_state(("connection-username", dialog_hash), cx, |window, cx| {
            InputState::new(window, cx).default_value(existing_username)
        });
    let password_state =
        window.use_keyed_state(("connection-password", dialog_hash), cx, |window, cx| {
            InputState::new(window, cx).default_value(existing_password)
        });
    let basic_auth_state =
        window.use_keyed_state(("connection-basic-auth", dialog_hash), cx, |_, _| {
            existing_basic_auth
        });

    let name_state_submit = name_state.clone();
    let endpoint_state_submit = endpoint_state.clone();
    let username_state_submit = username_state.clone();
    let password_state_submit = password_state.clone();
    let basic_auth_state_submit = basic_auth_state.clone();

    dialog
        .title(if existing_id.is_some() {
            "Edit Connection"
        } else {
            "Create Connection"
        })
        .confirm()
        .on_ok(move |_event, window, cx| {
            let draft = ConnectionDraft {
                name: name_state_submit.read(cx).value().to_string(),
                endpoint: endpoint_state_submit.read(cx).value().to_string(),
                username: username_state_submit.read(cx).value().to_string(),
                password: password_state_submit.read(cx).value().to_string(),
                use_basic_auth: *basic_auth_state_submit.read(cx),
            };

            if let Err(message) = draft.validate() {
                window.push_notification(message, cx);
                return false;
            }

            let existing_id = existing_id.clone();
            let _ = app_entity.update(cx, |app, cx| {
                app.upsert_connection_from_draft(existing_id, draft);
                cx.notify();
            });
            true
        })
        .child(
            div().max_h(px(420.0)).overflow_y_scrollbar().child(
                v_flex()
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Name")
                            .child(Input::new(&name_state)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Endpoint")
                            .child(Input::new(&endpoint_state)),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child("Use Basic Auth")
                            .child(
                                Switch::new(("connection-basic-auth", dialog_hash))
                                    .checked(*basic_auth_state.read(cx))
                                    .on_click({
                                        let basic_auth_state = basic_auth_state.clone();
                                        move |checked, _, cx| {
                                            let _ = basic_auth_state.update(cx, |state, _| {
                                                *state = *checked;
                                            });
                                        }
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Username")
                            .child(Input::new(&username_state)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child("Password")
                            .child(Input::new(&password_state)),
                    ),
            ),
        )
}
