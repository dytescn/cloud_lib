// src/utils/setting.rs
// Setting 配置表读取 + 对话参数组装

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use serde_json::Value;

use crate::utils::db::db_query;
use crate::utils::generative::{
    Content, GenerateContentRequest, GenerationConfig, ThinkingConfig,
};

// ============ SQL 转义 ============

pub(crate) fn esc(val: &str) -> String {
    format!("'{}'", val.replace('\'', "''"))
}

// ============ 从 database.so 读 setting ============

pub fn get_settings(keys: &[&str]) -> Result<HashMap<String, String>> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }

    let mut seen: HashSet<&str> = HashSet::with_capacity(keys.len());
    let mut key_list = String::with_capacity(keys.len() * 16);
    let mut first = true;
    for k in keys {
        if !seen.insert(*k) {
            continue;
        }
        if !first {
            key_list.push_str(", ");
        }
        key_list.push_str(&esc(k));
        first = false;
    }

    let sql = format!("SELECT key, value FROM setting WHERE key IN ({})", key_list);

    let rows = db_query(&sql)?;
    let mut map = HashMap::with_capacity(rows.len());

    for row in &rows {
        if let Some(obj) = row.as_object() {
            let key = obj.get("key").and_then(|v| v.as_str());
            let value = obj.get("value").and_then(|v| v.as_str());
            if let (Some(k), Some(v)) = (key, value) {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }

    Ok(map)
}

pub fn get_setting(key: &str) -> Result<Option<String>> {
    let sql = format!("SELECT value FROM setting WHERE key = {} LIMIT 1", esc(key));
    let rows = db_query(&sql)?;

    if let Some(row) = rows.first() {
        Ok(row
            .get("value")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()))
    } else {
        Ok(None)
    }
}

pub fn get_setting_or(key: &str, default: &str) -> String {
    match get_setting(key) {
        Ok(Some(v)) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

pub fn get_setting_number(key: &str, default: f64) -> f64 {
    get_setting(key)
        .ok()
        .flatten()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(default)
}

pub fn get_setting_bool(key: &str, default: bool) -> bool {
    get_setting(key)
        .ok()
        .flatten()
        .map(|v| v == "true" || v == "1")
        .unwrap_or(default)
}

// ============ 纯函数 ============

pub fn resolve_or(value: Option<String>, default: &str) -> String {
    match value {
        Some(v) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

pub fn resolve_number(value: Option<String>, default: f64) -> f64 {
    value.and_then(|v| v.parse::<f64>().ok()).unwrap_or(default)
}

pub fn resolve_bool(value: Option<String>, default: bool) -> bool {
    value.map(|v| v == "true" || v == "1").unwrap_or(default)
}

pub fn map_or(map: &HashMap<String, String>, key: &str, default: &str) -> String {
    match map.get(key) {
        Some(v) if !v.is_empty() => v.clone(),
        _ => default.to_string(),
    }
}

pub fn map_number(map: &HashMap<String, String>, key: &str, default: f64) -> f64 {
    map.get(key)
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(default)
}

pub fn map_bool(map: &HashMap<String, String>, key: &str, default: bool) -> bool {
    map.get(key)
        .map(|v| v == "true" || v == "1")
        .unwrap_or(default)
}

// ============ 对话配置 ============

pub const CHAT_SETTING_KEYS: &[&str] = &[
    "gemini_app_key",
    "gemini_app_base_url",
    "gemini_app_model",
    "gemini_app_max_tokens",
    "gemini_app_temperature",
    "gemini_app_system_prompt",
    "gemini_app_thinking",
];

#[derive(Debug, Clone)]
pub struct ChatConfig {
    pub api_key: String,
    pub base_url: String,
    pub model: String,
    pub max_tokens: u32,
    pub temperature: f64,
    pub system_prompt: Option<String>,
    /// "enabled" | "disabled"
    pub thinking: String,
}

pub fn load_chat_config_sync() -> Result<ChatConfig> {
    let map = get_settings(CHAT_SETTING_KEYS)?;
    build_chat_config(&map)
}

/// 读取必填配置项；缺失或为空时报错，不使用默认值。
fn required(map: &HashMap<String, String>, key: &str) -> Result<String> {
    map.get(key)
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("缺少配置 {}", key))
}

fn required_number(map: &HashMap<String, String>, key: &str) -> Result<f64> {
    let value = required(map, key)?;
    value
        .parse::<f64>()
        .map_err(|_| anyhow::anyhow!("配置 {} 不是有效数字: {}", key, value))
}

fn required_u32(map: &HashMap<String, String>, key: &str) -> Result<u32> {
    let value = required_number(map, key)?;
    if !(0.0..=u32::MAX as f64).contains(&value) {
        anyhow::bail!("配置 {} 超出范围: {}", key, value);
    }
    Ok(value as u32)
}

pub fn build_chat_config(map: &HashMap<String, String>) -> Result<ChatConfig> {
    Ok(ChatConfig {
        api_key: required(map, "gemini_app_key")?,
        base_url: required(map, "gemini_app_base_url")?,
        model: required(map, "gemini_app_model")?,
        max_tokens: required_u32(map, "gemini_app_max_tokens")?,
        temperature: required_number(map, "gemini_app_temperature")?,
        system_prompt: Some(required(map, "gemini_app_system_prompt")?),
        thinking: required(map, "gemini_app_thinking")?,
    })
}

// ============ chat FFI 请求解析与组装 ============

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessageInput {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChatInput {
    pub prompt: String,
    pub messages: Vec<ChatMessageInput>,
    pub system: Option<String>,
    pub model: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub thinking: Option<String>,
}

fn parse_messages(value: &Value) -> Vec<ChatMessageInput> {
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
                    Some(ChatMessageInput {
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

/// 解析 FFI 输入，兼容纯文本 prompt 与 JSON 请求对象。
pub fn parse_chat_input(raw: &str) -> Result<ChatInput> {
    if raw.trim().is_empty() {
        anyhow::bail!("prompt 不能为空");
    }

    let parsed_json: Option<Value> = serde_json::from_str(raw).ok();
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
        .unwrap_or_else(|| {
            if parsed.is_none() {
                raw.to_string()
            } else {
                String::new()
            }
        });
    let messages = parsed.as_ref().map(parse_messages).unwrap_or_default();
    if prompt.trim().is_empty() && messages.is_empty() {
        anyhow::bail!("prompt 不能为空");
    }

    let non_empty = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };

    Ok(ChatInput {
        prompt: prompt.trim().to_string(),
        messages,
        system: parsed.as_ref().and_then(|value| non_empty(value.get("system"))),
        model: parsed.as_ref().and_then(|value| non_empty(value.get("model"))),
        max_tokens: parsed
            .as_ref()
            .and_then(|value| value.get("max_tokens"))
            .and_then(Value::as_u64)
            .map(|value| value as u32),
        temperature: parsed
            .as_ref()
            .and_then(|value| value.get("temperature"))
            .and_then(Value::as_f64),
        thinking: parsed.as_ref().and_then(thinking_kind),
    })
}

/// 根据 ChatConfig + 请求参数组装 GenerateContentRequest。
pub fn build_generate_request(cfg: &ChatConfig, input: &ChatInput) -> GenerateContentRequest {
    let source: Vec<ChatMessageInput> = if !input.messages.is_empty() {
        input.messages.clone()
    } else {
        vec![ChatMessageInput {
            role: "user".to_string(),
            content: input.prompt.clone(),
        }]
    };

    let mut contents = Vec::new();
    let mut system_parts = Vec::new();
    for message in &source {
        match message.role.as_str() {
            "system" => system_parts.push(message.content.clone()),
            "assistant" | "model" => contents.push(Content::model_text(message.content.clone())),
            _ => contents.push(Content::user_text(message.content.clone())),
        }
    }

    // system 优先级：messages 中的 system > 请求 system > setting 的 system_prompt。
    let system_text = if !system_parts.is_empty() {
        Some(system_parts.join("\n"))
    } else if let Some(system) = input.system.clone() {
        Some(system)
    } else {
        cfg.system_prompt.clone()
    };

    let temperature = input.temperature.unwrap_or(cfg.temperature);
    let max_tokens = input.max_tokens.unwrap_or(cfg.max_tokens);
    let thinking = input
        .thinking
        .clone()
        .unwrap_or_else(|| cfg.thinking.clone());
    let thinking_config = match thinking.as_str() {
        "enabled" => Some(ThinkingConfig::enabled()),
        "disabled" => Some(ThinkingConfig {
            include_thoughts: None,
            thinking_budget: Some(0),
            thinking_level: None,
        }),
        _ => None,
    };

    let mut generation_config = GenerationConfig::new()
        .temperature(temperature)
        .max_output_tokens(max_tokens as i64);
    if let Some(config) = thinking_config {
        generation_config = generation_config.thinking_config(config);
    }

    let mut request = GenerateContentRequest::new()
        .contents(contents)
        .generation_config(generation_config);
    if let Some(system) = system_text {
        if !system.trim().is_empty() {
            request = request.system_instruction(system);
        }
    }
    request
}
