use std::{
    collections::BTreeMap,
    collections::HashMap,
    sync::mpsc::{Receiver, Sender},
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use dxr::Value;
use dxr_client::{Client, ClientBuilder, Url};

use crate::{
    model::ConnectionId,
    ui_state::ConnectionSummary,
    xmlrpc::{CallRecord, Method, Parameter},
};

#[derive(Debug, Clone)]
pub enum XmlRpcEvent {
    Connected {
        connection_id: ConnectionId,
        methods: Vec<Method>,
        warning: Option<String>,
    },
    Disconnected {
        connection_id: ConnectionId,
    },
    ConnectionError {
        connection_id: ConnectionId,
        message: String,
    },
    CallCompleted {
        connection_id: ConnectionId,
        response: Value,
        record: CallRecord,
    },
    CallFailed {
        connection_id: ConnectionId,
        record: CallRecord,
    },
}

pub struct XmlRpcRuntime {
    event_tx: Sender<XmlRpcEvent>,
    event_rx: Option<Receiver<XmlRpcEvent>>,
    connections: HashMap<ConnectionId, XmlRpcConnectionRuntime>,
    pump_started: bool,
}

impl XmlRpcRuntime {
    pub fn new() -> Self {
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        Self {
            event_tx,
            event_rx: Some(event_rx),
            connections: HashMap::new(),
            pump_started: false,
        }
    }

    pub fn pump_started(&self) -> bool {
        self.pump_started
    }

    pub fn mark_pump_started(&mut self) {
        self.pump_started = true;
    }

    pub fn take_event_rx(&mut self) -> Option<Receiver<XmlRpcEvent>> {
        self.event_rx.take()
    }

    pub fn connect(&mut self, connection: ConnectionSummary) {
        if self.connections.contains_key(&connection.id) {
            return;
        }

        let (command_tx, command_rx) = std::sync::mpsc::channel();
        let event_tx = self.event_tx.clone();
        let connection_id = connection.id;

        let connection_for_thread = connection.clone();
        let handle = thread::spawn(move || {
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(err) => {
                    let _ = event_tx.send(XmlRpcEvent::ConnectionError {
                        connection_id,
                        message: format!("Failed to start async runtime: {err}"),
                    });
                    return;
                }
            };

            let client = match build_client(&connection_for_thread) {
                Ok(client) => client,
                Err(message) => {
                    let _ = event_tx.send(XmlRpcEvent::ConnectionError {
                        connection_id,
                        message,
                    });
                    return;
                }
            };

            let (methods, warning) = match runtime.block_on(introspect_methods(&client)) {
                Ok(methods) => (methods, None),
                Err(message) => (Vec::new(), Some(message)),
            };

            let _ = event_tx.send(XmlRpcEvent::Connected {
                connection_id,
                methods,
                warning,
            });

            loop {
                match command_rx.recv() {
                    Ok(XmlRpcCommand::Disconnect) => {
                        let _ = event_tx.send(XmlRpcEvent::Disconnected {
                            connection_id,
                        });
                        break;
                    }
                    Ok(XmlRpcCommand::Call {
                        method,
                        args,
                    }) => {
                        let started_at = Instant::now();
                        let result =
                            runtime.block_on(client.call::<Vec<Value>, Value>(&method.name, args.clone()));
                        let request_body = value_to_display(&Value::Array(args.clone()));

                        match result {
                            Ok(response) => {
                                let record = CallRecord {
                                    method_name: method.name.clone(),
                                    method: Some(method.clone()),
                                    request_body,
                                    arguments_preview: summarize_args(&args),
                                    result_preview: Some(summarize_value(&response, 160)),
                                    error: None,
                                    timestamp: now_timestamp(),
                                    duration_ms: Some(started_at.elapsed().as_millis() as u64),
                                };
                                let _ = event_tx.send(XmlRpcEvent::CallCompleted {
                                    connection_id,
                                    response,
                                    record,
                                });
                            }
                            Err(err) => {
                                let record = CallRecord {
                                    method_name: method.name.clone(),
                                    method: Some(method.clone()),
                                    request_body,
                                    arguments_preview: summarize_args(&args),
                                    result_preview: None,
                                    error: Some(err.to_string()),
                                    timestamp: now_timestamp(),
                                    duration_ms: Some(started_at.elapsed().as_millis() as u64),
                                };
                                let _ = event_tx.send(XmlRpcEvent::CallFailed {
                                    connection_id,
                                    record,
                                });
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        self.connections.insert(
            connection.id,
            XmlRpcConnectionRuntime {
                command_tx,
                _thread_handle: Some(handle),
            },
        );
    }

    pub fn disconnect(&mut self, connection_id: &ConnectionId) {
        let Some(runtime) = self.connections.remove(connection_id) else {
            return;
        };
        let _ = runtime.command_tx.send(XmlRpcCommand::Disconnect);
    }

    pub fn call(
        &self,
        connection_id: &ConnectionId,
        method: Method,
        args: Vec<Value>,
    ) {
        let Some(runtime) = self.connections.get(connection_id) else {
            return;
        };
        let _ = runtime.command_tx.send(XmlRpcCommand::Call {
            method,
            args,
        });
    }
}

struct XmlRpcConnectionRuntime {
    command_tx: Sender<XmlRpcCommand>,
    _thread_handle: Option<thread::JoinHandle<()>>,
}

enum XmlRpcCommand {
    Disconnect,
    Call {
        method: Method,
        args: Vec<Value>,
    },
}

fn build_client(connection: &ConnectionSummary) -> Result<Client, String> {
    let url = Url::parse(&connection.endpoint)
        .map_err(|err| format!("Invalid XML-RPC endpoint '{}': {err}", connection.endpoint))?;
    let mut builder = ClientBuilder::new(url);
    if connection.use_basic_auth {
        let username = connection
            .username
            .clone()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "Basic auth requires a username.".to_string())?;
        builder = builder.basic_auth(username, connection.password.clone());
    }
    Ok(builder.build())
}

async fn introspect_methods(client: &Client) -> Result<Vec<Method>, String> {
    let method_names = client
        .call::<(), Vec<String>>("system.listMethods", ())
        .await
        .map_err(|err| format!("Connected, but introspection is unavailable: {err}"))?;

    let mut methods = Vec::new();
    for method_name in method_names {
        let help = client
            .call::<(&str,), String>("system.methodHelp", (method_name.as_str(),))
            .await
            .ok()
            .filter(|value| !value.trim().is_empty());

        let signature_value = client
            .call::<(&str,), Value>("system.methodSignature", (method_name.as_str(),))
            .await
            .ok();

        let signature = signature_value
            .as_ref()
            .map(parse_signature)
            .unwrap_or_default();
        let parameters = signature
            .iter()
            .skip(1)
            .enumerate()
            .map(|(index, type_hint)| Parameter {
                name: format!("arg{}", index + 1),
                type_hint: Some(type_hint.clone()),
                required: true,
            })
            .collect();

        methods.push(Method {
            id: super::MethodId::new(),
            name: method_name,
            signature,
            help,
            parameters,
        });
    }

    methods.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(methods)
}

fn parse_signature(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => {
            if let Some(first) = items.first() {
                match first {
                    Value::Array(signature) => {
                        signature.iter().filter_map(value_as_string).collect()
                    }
                    _ => items.iter().filter_map(value_as_string).collect(),
                }
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn value_as_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Integer(number) => Some(number.to_string()),
        Value::Boolean(value) => Some(value.to_string()),
        Value::Double(value) => Some(value.to_string()),
        _ => None,
    }
}

fn summarize_args(args: &[Value]) -> String {
    if args.is_empty() {
        "[]".to_string()
    } else {
        let preview = Value::Array(args.to_vec());
        summarize_value(&preview, 160)
    }
}

fn summarize_value(value: &Value, max_len: usize) -> String {
    let mut text = value_to_display(value);
    if text.len() > max_len {
        text.truncate(max_len);
        text.push_str("...");
    }
    text
}

fn value_to_display(value: &Value) -> String {
    serde_json::to_string(&value_to_json(value)).unwrap_or_else(|_| format!("{value:?}"))
}

fn value_to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Integer(number) => serde_json::Value::Number((*number).into()),
        Value::Boolean(boolean) => serde_json::Value::Bool(*boolean),
        Value::String(text) => serde_json::Value::String(text.clone()),
        Value::Double(number) => serde_json::Number::from_f64(*number)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(number.to_string())),
        Value::Base64(bytes) => serde_json::Value::Array(
            bytes
                .iter()
                .map(|byte| serde_json::Value::Number((*byte as u64).into()))
                .collect(),
        ),
        Value::DateTime(datetime) => serde_json::Value::String(datetime.to_string()),
        Value::Struct(fields) => serde_json::Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), value_to_json(value)))
                .collect(),
        ),
        Value::Array(items) => serde_json::Value::Array(items.iter().map(value_to_json).collect()),
        Value::Nil => serde_json::Value::Null,
    }
}

pub fn json_to_params(input: &str) -> Result<Vec<Value>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let json: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|err| format!("Invalid JSON request body: {err}"))?;

    match json {
        serde_json::Value::Array(items) => items.into_iter().map(json_to_value).collect(),
        other => Ok(vec![json_to_value(other)?]),
    }
}

fn json_to_value(value: serde_json::Value) -> Result<Value, String> {
    match value {
        serde_json::Value::Null => Ok(Value::Nil),
        serde_json::Value::Bool(boolean) => Ok(Value::Boolean(boolean)),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                let integer = i32::try_from(integer).map_err(|_| {
                    "XML-RPC integers must fit into signed 32-bit range.".to_string()
                })?;
                Ok(Value::Integer(integer))
            } else if let Some(float) = number.as_f64() {
                Ok(Value::Double(float))
            } else {
                Err("Unsupported JSON number.".to_string())
            }
        }
        serde_json::Value::String(text) => Ok(Value::String(text)),
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(json_to_value)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        serde_json::Value::Object(fields) => fields
            .into_iter()
            .map(|(key, value)| json_to_value(value).map(|value| (key, value)))
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(Value::Struct),
    }
}

pub fn value_to_pretty_json(value: &Value) -> String {
    value_to_display(value)
}

pub fn value_to_pretty_xml(value: &Value) -> String {
    dxr::MethodResponse {
        value: value.clone(),
    }
    .to_xml()
    .unwrap_or_else(|_| value_to_display(value))
}

fn now_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}
