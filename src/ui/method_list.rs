use gpui::{App, Context, Entity, IntoElement, ParentElement, Styled, Task, Window, div};
use gpui_component::{
    ActiveTheme, IconName, IndexPath,
    label::Label,
    list::{ListDelegate, ListItem, ListState},
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
};

use crate::{
    app::App as XmlRpcApp,
    model::ConnectionId,
    xmlrpc::{Method, MethodId},
};

#[derive(Clone)]
struct MethodListSection {
    title: &'static str,
    methods: Vec<Method>,
    editable: bool,
}

pub(crate) struct MethodListDelegate {
    app: Entity<XmlRpcApp>,
    connection_id: ConnectionId,
    all_sections: [MethodListSection; 2],
    filtered_sections: [MethodListSection; 2],
    selected_method_id: Option<MethodId>,
    query: String,
    empty_message: &'static str,
}

impl MethodListDelegate {
    pub(crate) fn new(
        app: Entity<XmlRpcApp>,
        connection_id: ConnectionId,
        manual_methods: Vec<Method>,
        introspected_methods: Vec<Method>,
        selected_method_id: Option<MethodId>,
        connected: bool,
    ) -> Self {
        let all_sections = [
            MethodListSection {
                title: "Manually Added",
                methods: manual_methods,
                editable: true,
            },
            MethodListSection {
                title: "Introspected",
                methods: introspected_methods,
                editable: false,
            },
        ];

        let mut delegate = Self {
            app,
            connection_id,
            filtered_sections: all_sections.clone(),
            all_sections,
            selected_method_id,
            query: String::new(),
            empty_message: method_list_empty_message(connected),
        };
        delegate.apply_filter();
        delegate
    }

    pub(crate) fn update_connection(
        &mut self,
        connection_id: ConnectionId,
        manual_methods: Vec<Method>,
        introspected_methods: Vec<Method>,
        selected_method_id: Option<MethodId>,
        connected: bool,
    ) {
        self.connection_id = connection_id;
        self.all_sections = [
            MethodListSection {
                title: "Manually Added",
                methods: manual_methods,
                editable: true,
            },
            MethodListSection {
                title: "Introspected",
                methods: introspected_methods,
                editable: false,
            },
        ];
        self.selected_method_id = selected_method_id;
        self.empty_message = method_list_empty_message(connected);
        self.apply_filter();
    }

    pub(crate) fn selected_index(&self) -> Option<IndexPath> {
        let selected_method_id = self.selected_method_id?;

        for (section_ix, section) in self.filtered_sections.iter().enumerate() {
            for (row_ix, method) in section.methods.iter().enumerate() {
                if method.id == selected_method_id {
                    return Some(IndexPath::new(row_ix).section(section_ix));
                }
            }
        }

        None
    }

    fn apply_filter(&mut self) {
        let query = self.query.to_ascii_lowercase();
        self.filtered_sections = self.all_sections.clone().map(|mut section| {
            if !query.is_empty() {
                section
                    .methods
                    .retain(|method| method.name.to_ascii_lowercase().contains(&query));
            }
            section
        });
    }

    fn method_at(&self, ix: IndexPath) -> Option<(&Method, bool)> {
        let section = self.filtered_sections.get(ix.section)?;
        let method = section.methods.get(ix.row)?;
        Some((method, section.editable))
    }
}

impl ListDelegate for MethodListDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.trim().to_string();
        self.apply_filter();
        cx.notify();
        Task::ready(())
    }

    fn sections_count(&self, _: &App) -> usize {
        self.filtered_sections.len()
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        self.filtered_sections
            .get(section)
            .map(|section| section.methods.len())
            .unwrap_or(0)
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let (method, editable) = self.method_at(ix)?;
        let method = method.clone();
        let method_id = method.id;
        let title = method.to_string();

        let app = self.app.clone();
        let content = div()
            .w_full()
            .child(Label::new(title).truncate().text_ellipsis().flex_grow())
            .context_menu({
                let app = app.clone();
                let connection_id = self.connection_id;
                let edit_id = method_id;
                move |menu: PopupMenu, _window, _cx| {
                    if editable {
                        menu.item(
                            PopupMenuItem::new("Edit")
                                .icon(IconName::Inspector)
                                .on_click({
                                    let app = app.clone();
                                    move |_ev, window, cx| {
                                        let app = app.clone();
                                        window.defer(cx, move |window, cx| {
                                            let _ = app.update(cx, |app, cx| {
                                                app.select_connection(connection_id);
                                                app.open_edit_method_dialog(window, cx, edit_id);
                                            });
                                        });
                                    }
                                }),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new("Delete")
                                .icon(IconName::Delete)
                                .on_click({
                                    let app = app.clone();
                                    move |_ev, window, cx| {
                                        let app = app.clone();
                                        window.defer(cx, move |_window, cx| {
                                            let _ = app.update(cx, |app, cx| {
                                                let _ = app.remove_manual_method(&connection_id, edit_id);
                                                cx.notify();
                                            });
                                        });
                                    }
                                }),
                        )
                    } else {
                        menu
                    }
                }
            });

        let item = ListItem::new(ix)
            .child(content)
            .on_click(move |_event, window, cx| {
                let app = app.clone();
                window.defer(cx, move |_window, cx| {
                    let _ = app.update(cx, |app, cx| {
                        app.select_method(method_id);
                        cx.notify();
                    });
                });
            });

        Some(item)
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let section = self.filtered_sections.get(section)?;
        if section.methods.is_empty() {
            return None;
        }

        Some(
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(section.title),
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
            .child(self.empty_message)
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        let method_id = ix
            .and_then(|ix| self.method_at(ix))
            .map(|(method, _editable)| method.id);

        self.selected_method_id = method_id;

        if let Some(method_id) = method_id {
            let app = self.app.clone();
            window.defer(cx, move |_window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.select_method(method_id);
                    cx.notify();
                });
            });
        }
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(method_id) = self.selected_method_id {
            let app = self.app.clone();
            window.defer(cx, move |_window, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.select_method(method_id);
                    cx.notify();
                });
            });
        }
    }
}

fn method_list_empty_message(connected: bool) -> &'static str {
    if connected {
        "No methods found. Add one manually or use introspection when available."
    } else {
        "Connect to load methods or add one manually."
    }
}
