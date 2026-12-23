// src/utils/deepseek.rs
// DeepSeek API 调用（Anthropic 兼容格式）
// 文档: https://api-docs.deepseek.com

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

// ============ 消息 ============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String, // "system" | "user" | "assistant"
    pub content: String,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: content.into(),
        }
    }
}

// ============ 思考模式 ============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thinking {
    #[serde(rename = "type")]
    pub kind: String, // "enabled" | "disabled"
}

impl Thinking {
    pub fn enabled() -> Self {
        Self {
            kind: "enabled".into(),
        }
    }
    pub fn disabled() -> Self {
        Self {
            kind: "disabled".into(),
        }
    }
}

// ============ 请求参数 ============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatParams {
    pub model: String,
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    pub temperature: f64,
    pub stream: bool,
    /// 停止序列，最多 4 个
    pub stop_sequences: Option<Vec<String>>,
    pub thinking: Thinking,
    /// 仅支持 "high" | "max"
    pub reasoning_effort: Option<String>,
}

// ============ URL 拼接 ============

/// DeepSeek Anthropic base_url 默认 https://api.deepseek.com/anthropic
/// 最终请求: {base_url}/v1/messages
pub fn build_api_url(base_url: &str) -> String {
    if base_url.ends_with("/v1/messages") || base_url.ends_with("/messages") {
        base_url.to_string()
    } else {
        format!("{}/v1/messages", base_url.trim_end_matches('/'))
    }
}

// ============ 响应 ============

/// Anthropic Messages 兼容响应中，本项目关心的字段。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatResult {
    pub content: String,
    pub id: Option<String>,
    pub model: Option<String>,
    pub stop_reason: Option<String>,
    pub usage: Option<Value>,
}

// ============ 响应解析（便于单元测试） ============

pub fn parse_chat_response(body: &str) -> Result<ChatResult> {
    let result: Value = serde_json::from_str(body).context("JSON 解析失败")?;

    let content = result["content"]
        .as_array()
        .context("API 响应中缺少 content 数组")?;

    let mut output = String::new();
    for item in content {
        if item["type"].as_str() == Some("text") {
            if let Some(text) = item["text"].as_str() {
                output.push_str(text);
            }
        }
    }

    if output.is_empty() {
        bail!("模型未返回文本内容: {}", serde_json::to_string(&result)?);
    }

    Ok(ChatResult {
        content: output,
        id: result.get("id").and_then(Value::as_str).map(str::to_string),
        model: result
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string),
        stop_reason: result
            .get("stop_reason")
            .and_then(Value::as_str)
            .map(str::to_string),
        usage: result.get("usage").cloned(),
    })
}

// ============ 调用 ============

/// 默认重试次数（仅对 429/5xx 与传输错误生效）。
pub const DEFAULT_RETRY_TIMES: usize = 2;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// 复用的 HTTP 客户端：`ureq::Agent` 内部维护 keep-alive 连接池。
fn http_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(30))
            .timeout_read(REQUEST_TIMEOUT)
            .timeout_write(REQUEST_TIMEOUT)
            .build()
    })
}

fn is_retryable_status(status: u16) -> bool {
    status == 408 || status == 429 || status >= 500
}

/// 解析 `Retry-After`（秒，支持小数）与 `retry-after-ms`，上限 30s。
fn parse_retry_after(response: &ureq::Response) -> Option<Duration> {
    let header = |name: &str| {
        response
            .header(name)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    if let Some(ms) = header("retry-after-ms").and_then(|value| value.parse::<f64>().ok()) {
        if ms.is_finite() && ms >= 0.0 {
            return Some(Duration::from_millis(ms.min(30_000.0) as u64));
        }
    }
    if let Some(secs) = header("retry-after").and_then(|value| value.parse::<f64>().ok()) {
        if secs.is_finite() && secs >= 0.0 {
            return Some(Duration::from_secs_f64(secs.min(30.0)));
        }
    }
    None
}

fn retry_backoff(attempt: usize) -> Duration {
    Duration::from_millis((500u64 << attempt.min(4)).min(8_000))
}

/// 调用 DeepSeek Chat API（Anthropic 兼容格式）
pub fn deepseek_chat(api_key: &str, base_url: &str, params: &ChatParams) -> Result<ChatResult> {
    deepseek_chat_with_retry_times(api_key, base_url, params, DEFAULT_RETRY_TIMES)
}

/// 调用 DeepSeek Chat API，并指定可重试次数。
pub fn deepseek_chat_with_retry_times(
    api_key: &str,
    base_url: &str,
    params: &ChatParams,
    retry_times: usize,
) -> Result<ChatResult> {
    if api_key.is_empty() {
        bail!("api_key 为空");
    }
    if params.model.is_empty() {
        bail!("model 为空");
    }
    if params.messages.is_empty() {
        bail!("messages 为空");
    }

    let api_url = build_api_url(base_url);

    // ============ 组装请求体 ============
    let mut request_body = json!({
        "model": params.model,
        "messages": params.messages,
        "max_tokens": params.max_tokens,
        "temperature": params.temperature,
        "stream": params.stream,
        "thinking": { "type": params.thinking.kind }
    });

    // 可选：stop_sequences
    if let Some(stops) = &params.stop_sequences {
        if !stops.is_empty() {
            request_body["stop_sequences"] = json!(stops);
        }
    }

    // 可选：reasoning_effort（放进 output_config）
    if let Some(effort) = &params.reasoning_effort {
        if !effort.is_empty() {
            request_body["output_config"] = json!({ "effort": effort });
        }
    }

    let payload = serde_json::to_vec(&request_body).context("请求体序列化失败")?;
    let agent = http_agent();

    // ============ 发送请求（复用连接 + 重试） ============
    let mut attempt = 0usize;
    let response = loop {
        let result = agent
            .post(&api_url)
            .set("x-api-key", api_key)
            .set("anthropic-version", "2023-06-01")
            .set("Content-Type", "application/json")
            .send_bytes(&payload);
        match result {
            Ok(r) => break r,
            Err(ureq::Error::Status(code, r)) => {
                let retry_after = parse_retry_after(&r);
                let retryable = is_retryable_status(code);
                let body = r.into_string().unwrap_or_default();
                if retryable && attempt < retry_times {
                    std::thread::sleep(retry_after.unwrap_or_else(|| retry_backoff(attempt)));
                    attempt += 1;
                    continue;
                }
                bail!("API 请求失败\n状态码: {}\n响应: {}", code, body);
            }
            Err(ureq::Error::Transport(transport)) => {
                let retryable = transport.kind() != ureq::ErrorKind::InvalidUrl;
                if retryable && attempt < retry_times {
                    std::thread::sleep(retry_backoff(attempt));
                    attempt += 1;
                    continue;
                }
                bail!("API 请求发送失败: {}", transport);
            }
        }
    };

    let body = response.into_string().context("读取 API 响应失败")?;
    parse_chat_response(&body)
}

// ============ 测试 ============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_api_url_with_base() {
        assert_eq!(
            build_api_url("https://api.deepseek.com/anthropic"),
            "https://api.deepseek.com/anthropic/v1/messages"
        );
    }

    #[test]
    fn test_build_api_url_with_trailing_slash() {
        assert_eq!(
            build_api_url("https://api.deepseek.com/anthropic/"),
            "https://api.deepseek.com/anthropic/v1/messages"
        );
    }

    #[test]
    fn test_build_api_url_already_full() {
        assert_eq!(
            build_api_url("https://api.deepseek.com/anthropic/v1/messages"),
            "https://api.deepseek.com/anthropic/v1/messages"
        );
    }

    #[test]
    fn test_build_api_url_short() {
        assert_eq!(
            build_api_url("https://api.deepseek.com/anthropic/messages"),
            "https://api.deepseek.com/anthropic/messages"
        );
    }

    #[test]
    fn test_message_helpers() {
        let s = Message::system("sys");
        assert_eq!(s.role, "system");
        assert_eq!(s.content, "sys");

        let u = Message::user("hi");
        assert_eq!(u.role, "user");

        let a = Message::assistant("ok");
        assert_eq!(a.role, "assistant");
    }

    #[test]
    fn test_thinking_helpers() {
        assert_eq!(Thinking::enabled().kind, "enabled");
        assert_eq!(Thinking::disabled().kind, "disabled");
    }
}
