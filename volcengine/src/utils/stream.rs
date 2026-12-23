use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};

use serde_json::Value;

use crate::utils::error::{ApiError, Error};

#[derive(Debug, Clone, Default)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

/// 通用 SSE 事件读取器，按空行分隔事件并合并多行 `data:`。
/// 兼容 UTF-8 BOM、CRLF/LF、注释行与多行 `data:`。
pub struct SseReader {
    reader: BufReader<Box<dyn Read + Send + Sync>>,
    done: bool,
    first_line: bool,
}

impl SseReader {
    pub fn new(reader: impl Read + Send + Sync + 'static) -> Self {
        Self::from_boxed(Box::new(reader))
    }

    pub fn from_boxed(reader: Box<dyn Read + Send + Sync>) -> Self {
        Self {
            reader: BufReader::new(reader),
            done: false,
            first_line: true,
        }
    }

    /// 读取下一个 SSE 事件；EOF 返回 `Ok(None)`。
    pub fn next_event(&mut self) -> Result<Option<SseEvent>, Error> {
        if self.done {
            return Ok(None);
        }
        let mut event = String::new();
        let mut data = String::new();
        let mut has_data = false;
        let mut line = String::new();
        loop {
            line.clear();
            let read = self.reader.read_line(&mut line)?;
            if read == 0 {
                self.done = true;
                if !has_data && event.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(SseEvent { event, data }));
            }
            let mut trimmed = line.trim_end_matches(['\r', '\n']);
            if self.first_line {
                self.first_line = false;
                if let Some(stripped) = trimmed.strip_prefix('\u{feff}') {
                    trimmed = stripped;
                }
            }
            if trimmed.is_empty() {
                if !has_data && event.is_empty() {
                    continue;
                }
                return Ok(Some(SseEvent { event, data }));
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
                    if has_data {
                        data.push('\n');
                    }
                    data.push_str(value);
                    has_data = true;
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
