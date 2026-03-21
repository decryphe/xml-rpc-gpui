use gpui::{Context, Div, ParentElement, SharedString, Styled, div};
use gpui_component::ActiveTheme;

pub trait AppUiHelpers {
    fn subtitle(&mut self, text: impl Into<SharedString>) -> Div;
}

impl<T> AppUiHelpers for Context<'_, T> {
    fn subtitle(&mut self, text: impl Into<SharedString>) -> Div {
        div()
            .text_sm()
            .text_color(self.theme().muted_foreground)
            .child(text.into())
    }
}
