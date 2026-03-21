use crate::{
    model::{ConnectionId, HistoryRecordMode},
    xmlrpc::{CallRecord, Method, MethodId},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUiState {
    pub active_section: AppSection,
    pub connections_view: ConnectionsViewState,
}

impl Default for AppUiState {
    fn default() -> Self {
        Self {
            active_section: AppSection::Connections,
            connections_view: ConnectionsViewState::default(),
        }
    }
}

impl AppUiState {
    pub fn set_section(&mut self, section: AppSection) {
        self.active_section = section;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppSection {
    Connections,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionsViewState {
    pub connections: Vec<ConnectionSummary>,
    pub selected_connection_id: Option<ConnectionId>,
    pub selected_method_id: Option<MethodId>,
    pub request_body: String,
    pub response_body: String,
    pub request_in_flight: bool,
    pub last_request_method_id: Option<MethodId>,
    pub request_body_needs_sync: bool,
}

impl Default for ConnectionsViewState {
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            selected_connection_id: None,
            selected_method_id: None,
            request_body: String::new(),
            response_body: String::new(),
            request_in_flight: false,
            last_request_method_id: None,
            request_body_needs_sync: false,
        }
    }
}

impl ConnectionsViewState {
    pub fn select_connection(&mut self, connection_id: ConnectionId) {
        self.selected_connection_id = Some(connection_id);
        self.selected_method_id = None;
        self.request_body.clear();
        self.response_body.clear();
        self.request_in_flight = false;
        self.last_request_method_id = None;
        self.request_body_needs_sync = true;
    }

    pub fn clear_selection(&mut self) {
        self.selected_connection_id = None;
        self.selected_method_id = None;
        self.request_body.clear();
        self.response_body.clear();
        self.request_in_flight = false;
        self.last_request_method_id = None;
        self.request_body_needs_sync = false;
    }

    pub fn select_method_with_request(&mut self, method_id: MethodId, request_body: String) {
        self.selected_method_id = Some(method_id);
        self.request_body = request_body;
        self.last_request_method_id = Some(method_id);
        self.request_body_needs_sync = true;
    }

    pub fn set_selected_method(&mut self, method_id: Option<MethodId>) {
        self.selected_method_id = method_id;
    }

    pub fn sync_request_body(&mut self, request_body: String) {
        self.request_body = request_body;
        self.request_body_needs_sync = true;
    }

    pub fn start_request(&mut self, request_body: String, response_body: String) {
        self.request_body = request_body;
        self.request_in_flight = true;
        self.response_body = response_body;
    }

    pub fn finish_request(&mut self, response_body: String) {
        self.request_in_flight = false;
        self.response_body = response_body;
    }

    pub fn set_response_body(&mut self, response_body: String) {
        self.response_body = response_body;
    }

    pub fn recall_request(
        &mut self,
        method_id: Option<MethodId>,
        request_body: String,
        response_body: String,
    ) {
        if let Some(method_id) = method_id {
            self.selected_method_id = Some(method_id);
            self.last_request_method_id = Some(method_id);
        }
        self.request_body = request_body;
        self.request_body_needs_sync = true;
        self.response_body = response_body;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ConnectionSummary {
    pub id: ConnectionId,
    pub name: String,
    pub endpoint: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub use_basic_auth: bool,
    #[serde(skip, default)]
    pub is_connected: bool,
    pub manual_methods: Vec<Method>,
    #[serde(skip, default)]
    pub introspected_methods: Vec<Method>,
    pub call_history: Vec<CallRecord>,
}

impl Default for ConnectionSummary {
    fn default() -> Self {
        Self {
            id: ConnectionId::default(),
            name: String::new(),
            endpoint: "http://localhost:8080/RPC2".to_string(),
            username: None,
            password: None,
            use_basic_auth: false,
            is_connected: false,
            manual_methods: Vec::new(),
            introspected_methods: Vec::new(),
            call_history: Vec::new(),
        }
    }
}

impl ConnectionSummary {
    pub fn mark_connected(&mut self, methods: Vec<Method>) {
        self.is_connected = true;
        self.introspected_methods = methods;
    }

    pub fn mark_disconnected(&mut self) {
        self.is_connected = false;
    }

    pub fn record_call(
        &mut self,
        record: CallRecord,
        limit: usize,
        record_mode: HistoryRecordMode,
    ) {
        match record_mode {
            HistoryRecordMode::RecordEveryCall => self.call_history.insert(0, record),
            HistoryRecordMode::RecentCommands => {
                if let Some(index) = self
                    .call_history
                    .iter()
                    .position(|existing| existing.matches_command(&record))
                {
                    self.call_history.remove(index);
                }
                self.call_history.insert(0, record);
            }
        }
        self.call_history.truncate(limit);
    }

    pub fn clear_call_history(&mut self) {
        self.call_history.clear();
    }

    pub fn remove_call_record(&mut self, record: &CallRecord) -> bool {
        let original_len = self.call_history.len();
        self.call_history.retain(|entry| entry != record);
        self.call_history.len() != original_len
    }
}
