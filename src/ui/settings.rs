use gpui::{ClickEvent, Context, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_component::{
    ActiveTheme,
    badge::Badge,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    select::Select,
    switch::Switch,
    v_flex,
};

use crate::app::App;

pub(crate) fn render_settings_page(
    app: &mut App,
    window: &mut Window,
    cx: &mut Context<App>,
) -> impl IntoElement {
    app.ensure_settings_controls(window, cx);

    let controls = app.settings_controls();
    let runtime = app.settings_runtime();
    let language_select = controls
        .language_select
        .as_ref()
        .expect("settings controls not initialized");
    let theme_select = controls
        .theme_select
        .as_ref()
        .expect("settings controls not initialized");
    let response_limit_input = controls
        .response_limit_input
        .as_ref()
        .expect("settings controls not initialized");
    let timeout_input = controls
        .timeout_input
        .as_ref()
        .expect("settings controls not initialized");
    let response_format_select = controls
        .response_format_select
        .as_ref()
        .expect("settings controls not initialized");
    let history_record_mode_select = controls
        .history_record_mode_select
        .as_ref()
        .expect("settings controls not initialized");

    v_flex().size_full().child(
        div()
            .p_6()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child("Settings")
                    .child(
                        Button::new("reset-settings")
                            .ghost()
                            .label("Reset to Defaults")
                            .on_click(cx.listener(|app, _ev: &ClickEvent, window, cx| {
                                app.reset_settings(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(div().h(px(16.0)))
            .child(
                v_flex()
                    .gap_4()
                    .child(render_settings_section("General"))
                    .child(render_settings_row(cx, "Language", Select::new(language_select)))
                    .child(render_settings_row(
                        cx,
                        "Pretty Print Responses",
                        Switch::new("pretty-print-responses")
                            .checked(runtime.pretty_print_responses)
                            .on_click(cx.listener(|app, checked: &bool, _window, cx| {
                                app.set_pretty_print_responses(*checked);
                                cx.notify();
                            })),
                    )),
            )
            .child(
                v_flex()
                    .gap_4()
                    .child(render_settings_section("Appearance"))
                    .child(render_settings_row(cx, "Theme", Select::new(theme_select))),
            )
            .child(
                v_flex()
                    .gap_4()
                    .child(render_settings_section("Advanced"))
                    .child(render_settings_row(
                        cx,
                        "Default Response Format",
                        div().w(px(180.0)).child(Select::new(response_format_select)),
                    ))
                    .child(render_settings_row(
                        cx,
                        "History Recording",
                        div()
                            .w(px(180.0))
                            .child(Select::new(history_record_mode_select)),
                    ))
                    .child(render_settings_row(
                        cx,
                        "Response Display Limit",
                        div().w(px(200.0)).child(Input::new(response_limit_input)),
                    ))
                    .child(render_settings_row(
                        cx,
                        "Request Timeout",
                        div().w(px(200.0)).child(Input::new(timeout_input)),
                    )),
            ),
    )
}

fn render_settings_section(title: &str) -> impl IntoElement {
    h_flex()
        .justify_between()
        .items_center()
        .child(title.to_string())
        .child(Badge::new().dot())
}

fn render_settings_row(
    cx: &mut Context<App>,
    label: &str,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .justify_between()
        .items_center()
        .child(div().text_color(cx.theme().foreground).child(label.to_string()))
        .child(div().w(px(280.0)).child(control))
}
