use serde::{Deserialize, Serialize};

pub const CHAT_ROLE_DEVELOPER: &str = "developer";
pub const CHAT_ROLE_SYSTEM: &str = "system";
pub const CHAT_ROLE_USER: &str = "user";
pub const CHAT_ROLE_ASSISTANT: &str = "assistant";
pub const CHAT_ROLE_TOOL: &str = "tool";

pub const RESPONSE_FORMAT_TEXT: &str = "text";
pub const RESPONSE_FORMAT_JSON_OBJECT: &str = "json_object";
pub const RESPONSE_FORMAT_JSON_SCHEMA: &str = "json_schema";

pub const FINISH_REASON_STOP: &str = "stop";
pub const FINISH_REASON_LENGTH: &str = "length";
pub const FINISH_REASON_TOOL_CALLS: &str = "tool_calls";
pub const FINISH_REASON_CONTENT_FILTER: &str = "content_filter";
pub const FINISH_REASON_FUNCTION_CALL: &str = "function_call";

pub const CLIENT_REQUEST_HEADER: &str = "X-Client-Request-Id";
pub const REQUEST_ID_HEADER: &str = "x-request-id";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct PromptTokensDetail {
    #[serde(default)]
    pub cached_tokens: i64,
    #[serde(default)]
    pub audio_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CompletionTokensDetails {
    #[serde(default)]
    pub reasoning_tokens: i64,
    #[serde(default)]
    pub audio_tokens: i64,
    #[serde(default)]
    pub accepted_prediction_tokens: i64,
    #[serde(default)]
    pub rejected_prediction_tokens: i64,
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
