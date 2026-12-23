use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

fn deserialize_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        other => Some(other.to_string()),
    })
}

fn deserialize_null_default_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value: serde_json::Value = Deserialize::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
}

/// OpenAI API 返回的业务错误。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ApiError {
    #[serde(default, deserialize_with = "deserialize_null_default_string")]
    pub message: String,
    #[serde(
        rename = "type",
        default,
        deserialize_with = "deserialize_null_default_string"
    )]
    pub kind: String,
    #[serde(default)]
    pub param: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub code: Option<String>,
    #[serde(default)]
    pub http_status: u16,
    #[serde(default)]
    pub request_id: String,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OpenAI API error (status={}, type={}): {}",
            self.http_status, self.kind, self.message
        )?;
        if let Some(code) = &self.code {
            if !code.is_empty() {
                write!(f, " [code={}]", code)?;
            }
        }
        if let Some(param) = &self.param {
            if !param.is_empty() {
                write!(f, " [param={}]", param)?;
            }
        }
        if !self.request_id.is_empty() {
            write!(f, " [request_id={}]", self.request_id)?;
        }
        Ok(())
    }
}

impl std::error::Error for ApiError {}

/// 网络、序列化或非业务响应错误。
#[derive(Debug, Clone)]
pub struct RequestError {
    pub http_status: u16,
    pub message: String,
    pub request_id: String,
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OpenAI request error (status={}): {}",
            self.http_status, self.message
        )?;
        if !self.request_id.is_empty() {
            write!(f, " [request_id={}]", self.request_id)?;
        }
        Ok(())
    }
}

impl std::error::Error for RequestError {}

#[derive(Debug)]
pub enum Error {
    Api(ApiError),
    Request(RequestError),
    Json(serde_json::Error),
    Io(std::io::Error),
    InvalidRequest(String),
}

impl Error {
    pub fn is_retryable(&self) -> bool {
        match self {
            Error::Api(e) => e.http_status == 409 || e.http_status == 429 || e.http_status >= 500,
            Error::Request(e) => {
                e.http_status == 0
                    || e.http_status == 409
                    || e.http_status == 429
                    || e.http_status >= 500
            }
            _ => false,
        }
    }

    pub fn request_id(&self) -> &str {
        match self {
            Error::Api(e) => &e.request_id,
            Error::Request(e) => &e.request_id,
            _ => "",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Api(e) => write!(f, "{}", e),
            Error::Request(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "JSON error: {}", e),
            Error::Io(e) => write!(f, "IO error: {}", e),
            Error::InvalidRequest(msg) => write!(f, "invalid request: {}", msg),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Api(e) => Some(e),
            Error::Request(e) => Some(e),
            Error::Json(e) => Some(e),
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}
