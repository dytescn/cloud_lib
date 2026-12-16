// src/chat/ffi.rs
use std::os::raw::{c_char, c_int};

use serde_json::Value;

use crate::utils::cjson::{read_text, write_error_json, write_text};
use crate::utils::errcode::{
    self, ERR_CHAT_PROMPT_REQUIRED, ERR_CHAT_REQUEST_FAILED, ERR_SETTING_KEY_MISSING,
};
use crate::utils::setting::{build_params_from_config, load_chat_config_sync};
use crate::utils::siliconflow::{siliconflow_chat, Message, Thinking};

macro_rules! step {
    ($tag:expr, $($arg:tt)*) => {
        eprintln!("[post_chat][{}] {}", $tag, format!($($arg)*));
    };
}

fn parse_messages(value: &Value) -> Vec<Message> {
    value
        .get("messages")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let role = item.get("role").and_then(Value::as_str)?.trim();
                    if role.is_empty() {
                        return None;
                    }
                    let content = match item.get("content") {
                        Some(Value::String(text)) => text.clone(),
                        Some(other) => other.to_string(),
                        None => String::new(),
                    };
                    Some(Message {
                        role: role.to_string(),
                        content,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn thinking_kind(value: &Value) -> Option<String> {
    let thinking = value.get("thinking")?;
    if let Some(text) = thinking.as_str() {
        let text = text.trim();
        return (!text.is_empty()).then(|| text.to_string());
    }
    thinking
        .get("type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// 对外 FFI 入口。
///
/// 输入兼容两种形式：
/// - 纯文本 prompt（旧行为）；
/// - JSON 请求对象：`{prompt?, messages?, system?, model?, max_tokens?,
///   temperature?, top_p?, top_k?/topk?, thinking?}`，缺省字段回落到设置。
#[no_mangle]
pub extern "C" fn post_chat(json_in: *const c_char, json_out: *mut c_char) -> c_int {
    let raw = match read_text(json_in) {
        Ok(text) => text,
        Err(code) => return write_error_json(json_out, code, errcode::default_message(code)),
    };
    if raw.trim().is_empty() {
        return write_error_json(json_out, ERR_CHAT_PROMPT_REQUIRED, "prompt 不能为空");
    }

    let parsed_json: Option<Value> = serde_json::from_str(&raw).ok();
    let (parsed, raw_prompt): (Option<Value>, Option<String>) = match parsed_json {
        Some(value) if value.is_object() => (Some(value), None),
        Some(Value::String(text)) => (None, Some(text)),
        _ => (None, None),
    };

    let prompt = parsed
        .as_ref()
        .and_then(|value| value.get("prompt"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or(raw_prompt)
        .unwrap_or_else(|| raw.clone());
    let messages = parsed.as_ref().map(parse_messages).unwrap_or_default();
    if prompt.trim().is_empty() && messages.is_empty() {
        return write_error_json(json_out, ERR_CHAT_PROMPT_REQUIRED, "prompt 不能为空");
    }

    let cfg = match load_chat_config_sync() {
        Ok(cfg) => cfg,
        Err(error) => {
            step!("setting", "读取失败: {:#}", error);
            return write_error_json(
                json_out,
                ERR_SETTING_KEY_MISSING,
                &format!("配置读取失败: {:#}", error),
            );
        }
    };

    let mut params = build_params_from_config(&cfg, prompt.trim().to_string());
    if !messages.is_empty() {
        params.messages = messages;
    }
    if let Some(value) = parsed.as_ref() {
        if let Some(system) = value
            .get("system")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            if !params.messages.iter().any(|item| item.role == "system") {
                params.messages.insert(0, Message::system(system));
            }
        }
        if let Some(model) = value
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            params.model = model.to_string();
        }
        if let Some(max_tokens) = value.get("max_tokens").and_then(Value::as_u64) {
            params.max_tokens = max_tokens as u32;
        }
        if let Some(temperature) = value.get("temperature").and_then(Value::as_f64) {
            params.temperature = temperature;
        }
        if let Some(top_p) = value.get("top_p").and_then(Value::as_f64) {
            params.top_p = top_p;
        }
        if let Some(top_k) = value
            .get("top_k")
            .or_else(|| value.get("topk"))
            .and_then(Value::as_u64)
        {
            params.top_k = top_k as u32;
        }
        if let Some(kind) = thinking_kind(value) {
            params.thinking = Thinking { kind };
        }
    }

    step!(
        "chat",
        "messages={}, model={}, prompt 长度 {}",
        params.messages.len(),
        params.model,
        prompt.len()
    );

    match siliconflow_chat(&cfg.api_key, &cfg.base_url, &params) {
        Ok(result) => {
            step!("chat", "成功，回复长度 {}", result.content.len());
            write_text(json_out, &result.content)
        }
        Err(error) => {
            step!("chat", "失败: {:?}", error);
            let msg = format!(
                "{}: {:#}",
                errcode::default_message(ERR_CHAT_REQUEST_FAILED),
                error
            );
            write_error_json(json_out, ERR_CHAT_REQUEST_FAILED, &msg)
        }
    }
}
