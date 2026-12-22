use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};

use serde_json::Value;

use crate::error::{ApiError, Error};

#[derive(Debug, Clone, Default)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

/// 通用 SSE 事件读取器，按空行分隔事件并合并多行 `data:`。
pub struct SseReader {
    reader: BufReader<Box<dyn Read + Send + Sync>>,
    done: bool,
}

impl SseReader {
    pub fn new(reader: impl Read + Send + Sync + 'static) -> Self {
        Self {
            reader: BufReader::new(Box::new(reader)),
            done: false,
        }
    }

    pub fn from_boxed(reader: Box<dyn Read + Send + Sync>) -> Self {
        Self {
            reader: BufReader::new(reader),
            done: false,
        }
    }

    /// 读取下一个 SSE 事件；EOF 返回 `Ok(None)`。
    pub fn next_event(&mut self) -> Result<Option<SseEvent>, Error> {
        if self.done {
            return Ok(None);
        }
        let mut event = String::new();
        let mut data = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            let read = self.reader.read_line(&mut line)?;
            if read == 0 {
                self.done = true;
                if data.is_empty() && event.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(SseEvent {
                    event,
                    data: data.trim_end_matches('\n').to_string(),
                }));
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                if data.is_empty() && event.is_empty() {
                    continue;
                }
                return Ok(Some(SseEvent {
                    event,
                    data: data.trim_end_matches('\n').to_string(),
                }));
            }
            if trimmed.starts_with(':') {
                continue;
            }
            let (name, value) = match trimmed.split_once(':') {
                Some((name, value)) => (name, value.strip_prefix(' ').unwrap_or(value)),
                None => (trimmed, ""),
            };
            match name {
                "event" => event = value.to_string(),
                "data" => {
                    data.push_str(value);
                    data.push('\n');
                }
                _ => {}
            }
        }
    }
}

/// 检测流中的 `{"error": {...}}` 并把 HTTP 状态记为 200（流协议错误）。
pub(crate) fn extract_stream_error(
    data: &str,
    request_id: &str,
) -> Result<Option<ApiError>, Error> {
    if !data.trim_start().starts_with('{') {
        return Ok(None);
    }
    let value: Value = match serde_json::from_str(data) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let err_value = match value.get("error") {
        Some(v) if !v.is_null() => v,
        _ => return Ok(None),
    };
    let mut api_err: ApiError = serde_json::from_value(err_value.clone()).unwrap_or_default();
    if api_err.message.is_empty() {
        api_err.message = err_value.to_string();
    }
    if api_err.request_id.is_empty() {
        api_err.request_id = request_id.to_string();
    }
    if api_err.http_status == 0 {
        api_err.http_status = 500;
    }
    Ok(Some(api_err))
}

/// Responses SSE 事件。保留原始 `event` 名与已解析 JSON。
pub type ResponsesRawEvent = SseEvent;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventStreamData {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

use serde::{Deserialize, Serialize};
