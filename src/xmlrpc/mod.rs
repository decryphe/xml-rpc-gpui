use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, str::FromStr};
use uuid::Uuid;

pub mod engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MethodId(Uuid);

impl MethodId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for MethodId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for MethodId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterType {
    String,
    Int,
    Boolean,
    Double,
    Array,
    Struct,
    DateTimeIso8601,
    Base64,
    Nil,
}

impl ParameterType {
    pub fn default_request_value(self) -> serde_json::Value {
        match self {
            Self::Int => serde_json::json!(0),
            Self::Boolean => serde_json::json!(false),
            Self::Double => serde_json::json!(0.0),
            Self::Array => serde_json::json!([]),
            Self::Struct => serde_json::json!({}),
            Self::Nil => serde_json::Value::Null,
            _ => serde_json::json!(""),
        }
    }

    pub fn default_input_value(self) -> String {
        match self {
            Self::Int => "0".to_string(),
            Self::Boolean => "false".to_string(),
            Self::Double => "0.0".to_string(),
            Self::Array => "[]".to_string(),
            Self::Struct => "{}".to_string(),
            Self::Nil => "null".to_string(),
            _ => String::new(),
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Int => "32-bit integer",
            Self::Boolean => "true or false",
            Self::Double => "Floating-point number",
            Self::Array => "JSON array, e.g. [1, 2]",
            Self::Struct => "JSON object, e.g. {\"key\": \"value\"}",
            Self::Base64 => "JSON byte array, e.g. [72, 105]",
            Self::DateTimeIso8601 => "ISO-8601 string",
            Self::Nil => "null",
            Self::String => "Value",
        }
    }

    pub fn supports_multiline(self) -> bool {
        matches!(self, Self::Array | Self::Struct | Self::Base64)
    }

    pub fn parse_input(self, raw: &str, label: &str) -> Result<dxr::Value, String> {
        match self {
            Self::Int => raw
                .parse::<i32>()
                .map(dxr::Value::Integer)
                .map_err(|_| format!("{label} must be a signed 32-bit integer.")),
            Self::Boolean => parse_bool_value(raw)
                .map(dxr::Value::Boolean)
                .ok_or_else(|| format!("{label} must be true or false.")),
            Self::Double => raw
                .parse::<f64>()
                .map(dxr::Value::Double)
                .map_err(|_| format!("{label} must be a floating-point number.")),
            Self::Array => parse_json_fragment(raw, "array", label),
            Self::Struct => parse_json_fragment(raw, "object", label),
            Self::Base64 => parse_base64_parameter(raw, label),
            Self::Nil => Ok(dxr::Value::Nil),
            Self::String | Self::DateTimeIso8601 => Ok(dxr::Value::String(raw.to_string())),
        }
    }

    pub fn format_value_for_input(self, value: &dxr::Value) -> String {
        match self {
            Self::Int => match value {
                dxr::Value::Integer(number) => number.to_string(),
                _ => value_to_json_text(value),
            },
            Self::Boolean => match value {
                dxr::Value::Boolean(boolean) => boolean.to_string(),
                _ => value_to_json_text(value),
            },
            Self::Double => match value {
                dxr::Value::Double(number) => number.to_string(),
                _ => value_to_json_text(value),
            },
            Self::Nil => "null".to_string(),
            Self::Array | Self::Struct | Self::Base64 => value_to_json_text(value),
            Self::String | Self::DateTimeIso8601 => match value {
                dxr::Value::String(text) => text.clone(),
                _ => value_to_json_text(value),
            },
        }
    }
}

impl FromStr for ParameterType {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(match value.trim().to_ascii_lowercase().as_str() {
            "i4" | "integer" | "int" => Self::Int,
            "bool" | "boolean" => Self::Boolean,
            "double" => Self::Double,
            "array" => Self::Array,
            "struct" => Self::Struct,
            "base64" => Self::Base64,
            "datetime.iso8601" => Self::DateTimeIso8601,
            "nil" => Self::Nil,
            _ => Self::String,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Method {
    #[serde(skip, default = "MethodId::new")]
    pub id: MethodId,
    pub name: String,
    pub signature: Vec<String>,
    pub help: Option<String>,
    pub parameters: Vec<Parameter>,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parameters = self
            .parameters
            .iter()
            .map(|parameter| parameter.name.trim())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();

        write!(f, "{}({})", self.name, parameters.join(", "))
    }
}

impl Method {
    pub fn same_shape_as(&self, other: &Self) -> bool {
        self.name == other.name
            && self.signature == other.signature
            && self.parameters == other.parameters
    }

    pub fn request_template(&self) -> String {
        let values = self
            .parameters
            .iter()
            .map(Parameter::default_request_value)
            .collect::<Vec<_>>();
        serde_json::to_string(&serde_json::Value::Array(values)).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn parameter_input_values_from_request(&self, request_body: &str) -> Vec<String> {
        let parsed = engine::json_to_params(request_body).ok();
        self.parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| {
                parsed
                    .as_ref()
                    .and_then(|items| items.get(index))
                    .map(|value| parameter.format_value_for_input(value))
                    .unwrap_or_else(|| parameter.default_input_value())
            })
            .collect()
    }

    pub fn params_from_input_values(&self, raw_values: &[String]) -> Result<Vec<dxr::Value>, String> {
        let mut args = Vec::with_capacity(self.parameters.len());

        for (index, parameter) in self.parameters.iter().enumerate() {
            let raw = raw_values.get(index).ok_or_else(|| {
                format!("Missing editor state for parameter '{}'.", parameter.name)
            })?;
            let trimmed = raw.trim();

            if trimmed.is_empty() && !parameter.required {
                continue;
            }

            args.push(parameter.parse_input_value(trimmed)?);
        }

        Ok(args)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub type_hint: Option<String>,
    pub required: bool,
}

impl Parameter {
    pub fn parameter_type(&self) -> ParameterType {
        self.type_hint
            .as_deref()
            .unwrap_or("string")
            .parse()
            .unwrap_or(ParameterType::String)
    }

    pub fn display_type_name(&self) -> &str {
        self.type_hint.as_deref().unwrap_or("string")
    }

    pub fn input_label(&self) -> String {
        if self.required {
            self.name.clone()
        } else {
            format!("{} (optional)", self.name)
        }
    }

    pub fn default_request_value(&self) -> serde_json::Value {
        self.parameter_type().default_request_value()
    }

    pub fn default_input_value(&self) -> String {
        self.parameter_type().default_input_value()
    }

    pub fn input_placeholder(&self) -> &'static str {
        self.parameter_type().placeholder()
    }

    pub fn supports_multiline_input(&self) -> bool {
        self.parameter_type().supports_multiline()
    }

    pub fn parse_input_value(&self, raw: &str) -> Result<dxr::Value, String> {
        let label = if self.name.trim().is_empty() {
            "parameter".to_string()
        } else {
            format!("parameter '{}'", self.name)
        };
        self.parameter_type().parse_input(raw, &label)
    }

    pub fn format_value_for_input(&self, value: &dxr::Value) -> String {
        self.parameter_type().format_value_for_input(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallRecord {
    pub method_name: String,
    #[serde(default)]
    pub method: Option<Method>,
    pub request_body: String,
    pub arguments_preview: String,
    pub result_preview: Option<String>,
    pub error: Option<String>,
    pub timestamp: i64,
    pub duration_ms: Option<u64>,
}

impl CallRecord {
    pub fn matches_command(&self, other: &Self) -> bool {
        self.method_name == other.method_name && self.request_body == other.request_body
    }
}

pub fn request_body_from_params(params: &[dxr::Value]) -> String {
    let json = serde_json::Value::Array(params.iter().map(value_to_json).collect());
    serde_json::to_string(&json).unwrap_or_else(|_| "[]".to_string())
}

fn parse_bool_value(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn parse_json_fragment(raw: &str, expected: &str, label: &str) -> Result<dxr::Value, String> {
    let json: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("{label} must be valid JSON: {err}"))?;

    let matches_expected = matches!(
        (expected, &json),
        ("array", serde_json::Value::Array(_)) | ("object", serde_json::Value::Object(_))
    );
    if !matches_expected {
        return Err(format!("{label} must be a JSON {expected}."));
    }

    json_to_value(json)
}

fn parse_base64_parameter(raw: &str, label: &str) -> Result<dxr::Value, String> {
    let json: serde_json::Value = serde_json::from_str(raw)
        .map_err(|err| format!("{label} must be a JSON byte array: {err}"))?;
    let serde_json::Value::Array(items) = json else {
        return Err(format!("{label} must be a JSON byte array."));
    };

    let mut bytes = Vec::with_capacity(items.len());
    for item in items {
        let Some(number) = item.as_u64() else {
            return Err(format!("{label} must contain only byte values."));
        };
        let byte = u8::try_from(number)
            .map_err(|_| format!("{label} must contain only byte values."))?;
        bytes.push(byte);
    }

    Ok(dxr::Value::Base64(bytes))
}

fn json_to_value(value: serde_json::Value) -> Result<dxr::Value, String> {
    match value {
        serde_json::Value::Null => Ok(dxr::Value::Nil),
        serde_json::Value::Bool(boolean) => Ok(dxr::Value::Boolean(boolean)),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                let integer = i32::try_from(integer).map_err(|_| {
                    "XML-RPC integers must fit into signed 32-bit range.".to_string()
                })?;
                Ok(dxr::Value::Integer(integer))
            } else if let Some(float) = number.as_f64() {
                Ok(dxr::Value::Double(float))
            } else {
                Err("Unsupported JSON number.".to_string())
            }
        }
        serde_json::Value::String(text) => Ok(dxr::Value::String(text)),
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(json_to_value)
            .collect::<Result<Vec<_>, _>>()
            .map(dxr::Value::Array),
        serde_json::Value::Object(fields) => fields
            .into_iter()
            .map(|(key, value)| json_to_value(value).map(|value| (key, value)))
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(dxr::Value::Struct),
    }
}

fn value_to_json_text(value: &dxr::Value) -> String {
    serde_json::to_string(&value_to_json(value)).unwrap_or_else(|_| format!("{value:?}"))
}

fn value_to_json(value: &dxr::Value) -> serde_json::Value {
    match value {
        dxr::Value::Integer(number) => serde_json::Value::Number((*number).into()),
        dxr::Value::Boolean(boolean) => serde_json::Value::Bool(*boolean),
        dxr::Value::String(text) => serde_json::Value::String(text.clone()),
        dxr::Value::Double(number) => serde_json::Number::from_f64(*number)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(number.to_string())),
        dxr::Value::Base64(bytes) => serde_json::Value::Array(
            bytes
                .iter()
                .map(|byte| serde_json::Value::Number((*byte as u64).into()))
                .collect(),
        ),
        dxr::Value::DateTime(datetime) => serde_json::Value::String(datetime.to_string()),
        dxr::Value::Struct(fields) => serde_json::Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), value_to_json(value)))
                .collect(),
        ),
        dxr::Value::Array(items) => serde_json::Value::Array(items.iter().map(value_to_json).collect()),
        dxr::Value::Nil => serde_json::Value::Null,
    }
}
