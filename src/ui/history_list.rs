use gpui::{App, Context, Entity, IntoElement, ParentElement, Styled, Task, Window, div, px};
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    list::{ListDelegate, ListItem, ListState},
    v_flex,
};

use crate::{app::App as XmlRpcApp, ui_helpers::AppUiHelpers, xmlrpc::CallRecord};

pub(crate) struct HistoryListDelegate {
    app: Entity<XmlRpcApp>,
    entries: Vec<CallRecord>,
    filtered_entries: Vec<CallRecord>,
    query: String,
}

impl HistoryListDelegate {
    pub(crate) fn new(app: Entity<XmlRpcApp>, entries: Vec<CallRecord>) -> Self {
        let mut delegate = Self {
            app,
            filtered_entries: entries.clone(),
            entries,
            query: String::new(),
        };
        delegate.apply_filter();
        delegate
    }

    pub(crate) fn update_entries(&mut self, entries: Vec<CallRecord>) {
        self.entries = entries;
        self.apply_filter();
    }

    fn apply_filter(&mut self) {
        let query = self.query.trim().to_ascii_lowercase();
        self.filtered_entries = self
            .entries
            .iter()
            .filter(|entry| query.is_empty() || history_search_text(entry).contains(&query))
            .cloned()
            .collect();
    }
}

impl ListDelegate for HistoryListDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.to_string();
        self.apply_filter();
        cx.notify();
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.filtered_entries.len()
    }

    fn render_item(
        &mut self,
        ix: gpui_component::IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let entry = self.filtered_entries.get(ix.row)?.clone();
        let app = self.app.clone();
        let call_signature = format!(
            "{}({})",
            entry.method_name,
            history_arguments(&entry.arguments_preview)
        );

        let entry_for_row = entry.clone();
        let entry_for_recall = entry.clone();
        let entry_for_delete = entry.clone();
        let on_recall = move |_ev: &gpui::ClickEvent, _window: &mut Window, cx: &mut App| {
            let _ = app.update(cx, |app, cx| {
                app.recall_history_entry(&entry_for_recall);
                cx.notify();
            });
        };
        let app_for_delete = self.app.clone();
        let on_delete = move |_ev: &gpui::ClickEvent, _window: &mut Window, cx: &mut App| {
            let _ = app_for_delete.update(cx, |app, cx| {
                app.delete_history_entry(&entry_for_delete);
                cx.notify();
            });
        };

        let mut item = v_flex().gap_1().child(
            h_flex()
                .w_full()
                .gap_2()
                .child(div().flex_grow().min_w(px(180.0)).child(call_signature))
                .children(
                    entry
                        .duration_ms
                        .map(|duration_ms| {
                            cx.subtitle(format!("{duration_ms} ms")).into_any_element()
                        })
                        .into_iter(),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(("history-recall", ix.row))
                                .small()
                                .label("Recall")
                                .on_click(on_recall),
                        )
                        .child(
                            Button::new(("history-delete", ix.row))
                                .ghost()
                                .small()
                                .label("Delete")
                                .on_click(on_delete),
                        ),
                ),
        );
        if let Some(error) = entry.error.clone() {
            item = item.child(cx.subtitle(error).text_color(cx.theme().danger));
        }
        if let Some(result) = entry.result_preview.clone() {
            item = item.child(cx.subtitle(result));
        }

        Some(ListItem::new(ix).child(item).on_click({
            let app = self.app.clone();
            move |event, window, cx| {
                if event.click_count() != 2 {
                    return;
                }

                let app = app.clone();
                let entry = entry_for_row.clone();
                window.defer(cx, move |window, cx| {
                    let _ = app.update(cx, |app, cx| {
                        app.recall_and_execute_history_entry(&entry, window, cx);
                        cx.notify();
                    });
                });
            }
        }))
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        let message = if self.entries.is_empty() {
            "No call history yet."
        } else {
            "No history entries match the current search."
        };

        div()
            .size_full()
            .p_3()
            .text_color(cx.theme().muted_foreground)
            .child(message)
    }

    fn set_selected_index(
        &mut self,
        _: Option<gpui_component::IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
    }
}

fn history_search_text(entry: &CallRecord) -> String {
    [
        entry.method_name.as_str(),
        entry.arguments_preview.as_str(),
        entry.request_body.as_str(),
        entry.result_preview.as_deref().unwrap_or_default(),
        entry.error.as_deref().unwrap_or_default(),
    ]
    .join("\n")
    .to_ascii_lowercase()
}

fn history_arguments(arguments_preview: &str) -> String {
    arguments_preview
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .map(|value| value.trim().to_string())
        .unwrap_or_else(|| arguments_preview.trim().to_string())
}
