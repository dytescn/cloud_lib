use serde::{Deserialize, Serialize};

pub const CHAT_ROLE_SYSTEM: &str = "system";
pub const CHAT_ROLE_USER: &str = "user";
pub const CHAT_ROLE_ASSISTANT: &str = "assistant";
pub const CHAT_ROLE_TOOL: &str = "tool";

pub const THINKING_ENABLED: &str = "enabled";
pub const THINKING_DISABLED: &str = "disabled";
pub const THINKING_AUTO: &str = "auto";

pub const RESPONSE_FORMAT_TEXT: &str = "text";
pub const RESPONSE_FORMAT_JSON_OBJECT: &str = "json_object";
pub const RESPONSE_FORMAT_JSON_SCHEMA: &str = "json_schema";

pub const FINISH_REASON_STOP: &str = "stop";
pub const FINISH_REASON_LENGTH: &str = "length";
pub const FINISH_REASON_FUNCTION_CALL: &str = "function_call";
pub const FINISH_REASON_TOOL_CALLS: &str = "tool_calls";
pub const FINISH_REASON_CONTENT_FILTER: &str = "content_filter";

pub const CLIENT_REQUEST_HEADER: &str = "X-Client-Request-Id";
pub const RETRY_AFTER_HEADER: &str = "Retry-After";
pub const PROJECT_NAME_HEADER: &str = "X-Project-Name";
/// 方舟 Responses MCP 功能的 beta 请求头。
pub const ARK_BETA_MCP_HEADER: &str = "ark-beta-mcp";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct PromptTokensDetail {
    #[serde(default)]
    pub cached_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioned_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_cached_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CompletionTokensDetails {
    #[serde(default)]
    pub reasoning_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioned_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub completion_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub prompt_tokens_details: PromptTokensDetail,
    #[serde(default)]
    pub completion_tokens_details: CompletionTokensDetails,
}

/// 聊天/Responses 的思考模式开关。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Thinking {
    #[serde(rename = "type")]
    pub kind: String,
}

impl Thinking {
    pub fn new(kind: impl Into<String>) -> Self {
        Self { kind: kind.into() }
    }

    pub fn enabled() -> Self {
        Self::new(THINKING_ENABLED)
    }

    pub fn disabled() -> Self {
        Self::new(THINKING_DISABLED)
    }

    pub fn auto() -> Self {
        Self::new(THINKING_AUTO)
    }
}

impl Default for Thinking {
    fn default() -> Self {
        Self::disabled()
    }
}
