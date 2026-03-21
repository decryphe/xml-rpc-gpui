use gpui::{
    App, Context, Entity, IntoElement, ParentElement, Styled, Task, Window, div,
    prelude::FluentBuilder,
};
use gpui_component::{
    ActiveTheme, IconName, IndexPath,
    label::Label,
    list::{ListDelegate, ListItem, ListState},
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    v_flex,
};

use crate::model::ConnectionId;
use crate::{app::App as XmlRpcApp, ui_helpers::AppUiHelpers, ui_state::ConnectionSummary};

pub(crate) struct ConnectionListDelegate {
    app: Entity<XmlRpcApp>,
    connections: Vec<ConnectionSummary>,
    selected_connection_id: Option<ConnectionId>,
}

impl ConnectionListDelegate {
    pub(crate) fn new(
        app: Entity<XmlRpcApp>,
        connections: Vec<ConnectionSummary>,
        selected_connection_id: Option<ConnectionId>,
    ) -> Self {
        Self {
            app,
            connections,
            selected_connection_id,
        }
    }

    pub(crate) fn update_connections(
        &mut self,
        connections: Vec<ConnectionSummary>,
        selected_connection_id: Option<ConnectionId>,
    ) {
        self.connections = connections;
        self.selected_connection_id = selected_connection_id;
    }

    pub(crate) fn selected_index(&self) -> Option<IndexPath> {
        let selected_connection_id = self.selected_connection_id.as_ref()?;

        self.connections
            .iter()
            .position(|connection| &connection.id == selected_connection_id)
            .map(IndexPath::new)
    }
}

impl ListDelegate for ConnectionListDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        _: &str,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.connections.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let connection = self.connections.get(ix.row)?.clone();
        let connection_id = connection.id;
        let app = self.app.clone();
        let is_connected = connection.is_connected;

        let content = v_flex()
            .w_full()
            .child(
                Label::new(connection.name)
                    .when(is_connected, |item| item.text_color(cx.theme().green))
                    .truncate()
                    .flex_grow(),
            )
            .child(cx.subtitle(connection.endpoint).truncate().flex_grow());

        let content = content.context_menu({
            let app = app.clone();
            move |menu: PopupMenu, _window, _cx| {
                let edit_item = PopupMenuItem::new("Edit")
                    .icon(IconName::Inspector)
                    .on_click({
                        let app = app.clone();
                        move |_ev, window, cx| {
                            let app = app.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = app.update(cx, |app, cx| {
                                    app.select_connection(connection_id);
                                    app.open_edit_connection_dialog(window, cx);
                                });
                            });
                        }
                    });

                let connect_disconnect_item = PopupMenuItem::new(if is_connected {
                    "Disconnect"
                } else {
                    "Connect"
                })
                .icon(if is_connected {
                    IconName::CircleX
                } else {
                    IconName::Globe
                })
                .on_click({
                    let app = app.clone();
                    move |_ev, window, cx| {
                        let app = app.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = app.update(cx, |app, cx| {
                                app.select_connection(connection_id);
                                if is_connected {
                                    app.disconnect_selected(window, cx);
                                } else {
                                    app.connect_selected(window, cx);
                                }
                                cx.notify();
                            });
                        });
                    }
                });

                let delete_item = PopupMenuItem::new("Delete")
                    .icon(IconName::Delete)
                    .on_click({
                        let app = app.clone();
                        move |_ev, window, cx| {
                            let app = app.clone();
                            window.defer(cx, move |_window, cx| {
                                let _ = app.update(cx, |app, cx| {
                                    app.remove_connection(&connection_id);
                                    cx.notify();
                                });
                            });
                        }
                    });

                menu.item(edit_item)
                    .item(connect_disconnect_item)
                    .item(PopupMenuItem::separator())
                    .item(delete_item)
            }
        });

        Some(
            ListItem::new(ix)
                .child(content)
                .on_click(move |event, window, cx| {
                    let app = app.clone();
                    let double_click = event.click_count() == 2;
                    window.defer(cx, move |window, cx| {
                        let _ = app.update(cx, |app, cx| {
                            app.select_connection(connection_id);
                            if double_click {
                                if is_connected {
                                    app.disconnect_selected(window, cx);
                                } else {
                                    app.connect_selected(window, cx);
                                }
                            }
                            cx.notify();
                        });
                    });
                }),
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
            .child("No connections yet")
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_connection_id = ix
            .and_then(|ix| self.connections.get(ix.row))
            .map(|connection| connection.id);

        if let Some(connection_id) = self.selected_connection_id {
            let app = self.app.clone();
            window.defer(cx, move |_window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.select_connection(connection_id);
                    cx.notify();
                });
            });
        }
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(connection_id) = self.selected_connection_id {
            let app = self.app.clone();
            window.defer(cx, move |_window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.select_connection(connection_id);
                    cx.notify();
                });
            });
        }
    }
}
