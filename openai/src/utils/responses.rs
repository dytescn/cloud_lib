use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Responses API 输入：纯文本字符串，或消息/工具项数组。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ResponsesInput {
    Text(String),
    Items(Vec<ResponsesInputItem>),
}

impl Default for ResponsesInput {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

impl From<String> for ResponsesInput {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for ResponsesInput {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<Vec<ResponsesInputItem>> for ResponsesInput {
    fn from(value: Vec<ResponsesInputItem>) -> Self {
        Self::Items(value)
    }
}

impl ResponsesInput {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub fn items(items: Vec<ResponsesInputItem>) -> Self {
        Self::Items(items)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ResponsesInputItem {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approve: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_label: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ResponsesInputItem {
    pub fn message(role: impl Into<String>, content: impl Into<Value>) -> Self {
        Self {
            kind: Some("message".into()),
            role: Some(role.into()),
            content: Some(content.into()),
            ..Default::default()
        }
    }

    pub fn user_text(text: impl Into<String>) -> Self {
        Self::message(
            "user",
            serde_json::json!([{ "type": "input_text", "text": text.into() }]),
        )
    }

    pub fn user_image_url(url: impl Into<String>) -> Self {
        Self::message(
            "user",
            serde_json::json!([{ "type": "input_image", "image_url": url.into() }]),
        )
    }

    pub fn function_call_output(call_id: impl Into<String>, output: impl Into<Value>) -> Self {
        Self {
            kind: Some("function_call_output".into()),
            call_id: Some(call_id.into()),
            output: Some(output.into()),
            ..Default::default()
        }
    }

    pub fn mcp_approval_response(approval_request_id: impl Into<String>, approve: bool) -> Self {
        Self {
            kind: Some("mcp_approval_response".into()),
            approval_request_id: Some(approval_request_id.into()),
            approve: Some(approve),
            ..Default::default()
        }
    }

    pub fn mcp_approval_response_with_reason(
        approval_request_id: impl Into<String>,
        approve: bool,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            kind: Some("mcp_approval_response".into()),
            approval_request_id: Some(approval_request_id.into()),
            approve: Some(approve),
            reason: Some(reason.into()),
            ..Default::default()
        }
    }
}

/// 构造 Responses 的 function 工具定义（JSON 为扁平结构）。
pub fn function_tool(
    name: impl Into<String>,
    description: Option<&str>,
    parameters: Value,
) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("type".into(), Value::String("function".into()));
    obj.insert("name".into(), Value::String(name.into()));
    if let Some(description) = description {
        obj.insert("description".into(), Value::String(description.to_string()));
    }
    obj.insert("parameters".into(), parameters);
    Value::Object(obj)
}

pub const MCP_TOOL_TYPE: &str = "mcp";
pub const MCP_APPROVAL_MODE_ALWAYS: &str = "always";
pub const MCP_APPROVAL_MODE_NEVER: &str = "never";
pub const RESPONSES_ITEM_MCP_APPROVAL_REQUEST: &str = "mcp_approval_request";
pub const RESPONSES_ITEM_MCP_APPROVAL_RESPONSE: &str = "mcp_approval_response";

fn default_mcp_type() -> String {
    MCP_TOOL_TYPE.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum McpAllowedTools {
    List(Vec<String>),
    Filter(McpAllowedToolsFilter),
}

impl McpAllowedTools {
    pub fn list(tool_names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::List(tool_names.into_iter().map(Into::into).collect())
    }

    pub fn filter(tool_names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Filter(McpAllowedToolsFilter {
            tool_names: tool_names.into_iter().map(Into::into).collect(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct McpAllowedToolsFilter {
    #[serde(default)]
    pub tool_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct McpToolApprovalFilterItem {
    #[serde(default)]
    pub tool_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct McpToolApprovalFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always: Option<McpToolApprovalFilterItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub never: Option<McpToolApprovalFilterItem>,
}

impl McpToolApprovalFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn always(mut self, tool_names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.always = Some(McpToolApprovalFilterItem {
            tool_names: tool_names.into_iter().map(Into::into).collect(),
        });
        self
    }

    pub fn never(mut self, tool_names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.never = Some(McpToolApprovalFilterItem {
            tool_names: tool_names.into_iter().map(Into::into).collect(),
        });
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum McpRequireApproval {
    Mode(String),
    Filter(McpToolApprovalFilter),
}

impl McpRequireApproval {
    pub fn always() -> Self {
        Self::Mode(MCP_APPROVAL_MODE_ALWAYS.into())
    }

    pub fn never() -> Self {
        Self::Mode(MCP_APPROVAL_MODE_NEVER.into())
    }

    pub fn filter(filter: McpToolApprovalFilter) -> Self {
        Self::Filter(filter)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTool {
    #[serde(rename = "type", default = "default_mcp_type")]
    pub kind: String,
    pub server_label: String,
    pub server_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<McpAllowedTools>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_approval: Option<McpRequireApproval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_description: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for McpTool {
    fn default() -> Self {
        Self {
            kind: default_mcp_type(),
            server_label: String::new(),
            server_url: String::new(),
            allowed_tools: None,
            headers: BTreeMap::new(),
            require_approval: None,
            server_description: None,
            extra: BTreeMap::new(),
        }
    }
}

impl McpTool {
    pub fn new(server_label: impl Into<String>, server_url: impl Into<String>) -> Self {
        Self {
            server_label: server_label.into(),
            server_url: server_url.into(),
            ..Default::default()
        }
    }

    pub fn server_description(mut self, description: impl Into<String>) -> Self {
        self.server_description = Some(description.into());
        self
    }

    pub fn allowed_tools(mut self, allowed_tools: McpAllowedTools) -> Self {
        self.allowed_tools = Some(allowed_tools);
        self
    }

    pub fn allowed_tool_names(
        self,
        tool_names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowed_tools(McpAllowedTools::list(tool_names))
    }

    pub fn allowed_tools_filter(
        self,
        tool_names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowed_tools(McpAllowedTools::filter(tool_names))
    }

    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }

    pub fn headers(mut self, headers: BTreeMap<String, String>) -> Self {
        self.headers = headers;
        self
    }

    pub fn require_approval(mut self, require_approval: McpRequireApproval) -> Self {
        self.require_approval = Some(require_approval);
        self
    }

    pub fn require_approval_always(self) -> Self {
        self.require_approval(McpRequireApproval::always())
    }

    pub fn require_approval_never(self) -> Self {
        self.require_approval(McpRequireApproval::never())
    }

    pub fn to_value(&self) -> Result<Value, serde_json::Error> {
        serde_json::to_value(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolChoice {
    #[serde(rename = "type", default = "default_mcp_type")]
    pub kind: String,
    pub server_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Default for McpToolChoice {
    fn default() -> Self {
        Self {
            kind: default_mcp_type(),
            server_label: String::new(),
            name: None,
        }
    }
}

impl McpToolChoice {
    pub fn new(server_label: impl Into<String>) -> Self {
        Self {
            server_label: server_label.into(),
            ..Default::default()
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn to_value(&self) -> Result<Value, serde_json::Error> {
        serde_json::to_value(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct McpApprovalRequest {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub server_label: String,
    #[serde(default)]
    pub arguments: String,
    #[serde(default)]
    pub name: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl McpApprovalRequest {
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref().filter(|id| !id.is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct McpApprovalResponse {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub approve: bool,
    #[serde(default)]
    pub approval_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl From<McpApprovalResponse> for ResponsesInputItem {
    fn from(value: McpApprovalResponse) -> Self {
        Self {
            kind: Some(if value.kind.is_empty() {
                RESPONSES_ITEM_MCP_APPROVAL_RESPONSE.into()
            } else {
                value.kind
            }),
            id: value.id,
            approval_request_id: Some(value.approval_request_id),
            approve: Some(value.approve),
            reason: value.reason,
            extra: value.extra,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResponsesRequest {
    pub model: String,
    #[serde(default)]
    pub input: ResponsesInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_response_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tool_calls: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub truncation: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_identifier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ResponsesRequest {
    pub fn new(model: impl Into<String>, input: impl Into<ResponsesInput>) -> Self {
        Self {
            model: model.into(),
            input: input.into(),
            ..Default::default()
        }
    }

    pub fn instructions(mut self, instructions: impl Into<String>) -> Self {
        self.instructions = Some(instructions.into());
        self
    }

    pub fn reasoning(mut self, reasoning: Value) -> Self {
        self.reasoning = Some(reasoning);
        self
    }

    pub fn text(mut self, text: Value) -> Self {
        self.text = Some(text);
        self
    }

    pub fn tools(mut self, tools: Vec<Value>) -> Self {
        self.tools = tools;
        self
    }

    pub fn tool_choice_value(mut self, tool_choice: Value) -> Self {
        self.tool_choice = Some(tool_choice);
        self
    }

    pub fn mcp_tool(mut self, tool: McpTool) -> Self {
        if let Ok(value) = serde_json::to_value(tool) {
            self.tools.push(value);
        }
        self
    }

    pub fn mcp_tools(mut self, tools: Vec<McpTool>) -> Self {
        for tool in tools {
            if let Ok(value) = serde_json::to_value(tool) {
                self.tools.push(value);
            }
        }
        self
    }

    pub fn mcp_tool_choice(mut self, choice: McpToolChoice) -> Self {
        if let Ok(value) = serde_json::to_value(choice) {
            self.tool_choice = Some(value);
        }
        self
    }

    pub fn max_output_tokens(mut self, tokens: i64) -> Self {
        self.max_output_tokens = Some(tokens);
        self
    }

    pub fn previous_response_id(mut self, id: impl Into<String>) -> Self {
        self.previous_response_id = Some(id.into());
        self
    }

    pub fn temperature(mut self, value: f64) -> Self {
        self.temperature = Some(value);
        self
    }

    pub fn store(mut self, store: bool) -> Self {
        self.store = Some(store);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ResponsesInputTokensDetails {
    #[serde(default)]
    pub cached_tokens: i64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ResponsesOutputTokensDetails {
    #[serde(default)]
    pub reasoning_tokens: i64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ResponsesUsage {
    #[serde(default)]
    pub input_tokens: i64,
    #[serde(default)]
    pub output_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens_details: Option<ResponsesInputTokensDetails>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens_details: Option<ResponsesOutputTokensDetails>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct OutputContentItem {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OutputItem {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub content: Vec<OutputContentItem>,
    #[serde(default)]
    pub summary: Vec<Value>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub arguments: String,
    #[serde(default)]
    pub call_id: String,
    #[serde(default)]
    pub server_label: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl OutputItem {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for item in &self.content {
            out.push_str(&item.text);
        }
        out
    }

    pub fn is_mcp_approval_request(&self) -> bool {
        self.kind == RESPONSES_ITEM_MCP_APPROVAL_REQUEST
    }

    pub fn as_mcp_approval_request(&self) -> Option<McpApprovalRequest> {
        if !self.is_mcp_approval_request() {
            return None;
        }
        let id = if self.id.is_empty() {
            None
        } else {
            Some(self.id.clone())
        };
        Some(McpApprovalRequest {
            kind: self.kind.clone(),
            id,
            server_label: self.server_label.clone(),
            arguments: self.arguments.clone(),
            name: self.name.clone(),
            extra: self.extra.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResponseObject {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "object", default)]
    pub object: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub output: Vec<OutputItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_response_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ResponsesUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete_details: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tool_calls: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_identifier: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ResponseObject {
    pub fn output_text(&self) -> String {
        let mut out = String::new();
        for item in &self.output {
            if item.kind == "message" || item.kind.is_empty() {
                for content in &item.content {
                    if content.kind == "output_text" || content.kind.is_empty() {
                        out.push_str(&content.text);
                    }
                }
            }
        }
        out
    }

    pub fn mcp_approval_request_id(&self) -> Option<String> {
        self.output
            .iter()
            .rev()
            .find(|item| item.is_mcp_approval_request())
            .and_then(|item| {
                if item.id.is_empty() {
                    None
                } else {
                    Some(item.id.clone())
                }
            })
    }

    pub fn mcp_approval_request(&self) -> Option<McpApprovalRequest> {
        self.output
            .iter()
            .rev()
            .find_map(OutputItem::as_mcp_approval_request)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GetResponseRequest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_after: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_obfuscation: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListInputItemsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListInputItemsResponse {
    #[serde(rename = "object", default)]
    pub object: String,
    #[serde(default)]
    pub data: Vec<Value>,
    #[serde(default)]
    pub first_id: String,
    #[serde(default)]
    pub last_id: String,
    #[serde(default)]
    pub has_more: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResponseEvent {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence_number: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_index: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_index: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ResponseObject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ResponseEvent {
    pub fn is_delta(&self) -> bool {
        self.delta.is_some()
    }

    pub fn is_output_text_delta(&self) -> bool {
        self.kind == "response.output_text.delta"
    }

    pub fn is_reasoning_text_delta(&self) -> bool {
        self.kind == "response.reasoning_summary_text.delta"
            || self.kind == "response.reasoning_text.delta"
    }

    pub fn is_completed(&self) -> bool {
        self.kind == "response.completed"
    }

    pub fn is_failed(&self) -> bool {
        self.kind == "response.failed"
    }

    pub fn is_output_item_done(&self) -> bool {
        self.kind == "response.output_item.done"
    }

    pub fn is_mcp_approval_request(&self) -> bool {
        self.kind == "response.mcp_approval_request" || self.kind == "response_mcp_approval_request"
    }

    pub fn is_mcp_list_tools_in_progress(&self) -> bool {
        self.kind == "response.mcp_list_tools.in_progress"
    }

    pub fn is_mcp_list_tools_completed(&self) -> bool {
        self.kind == "response.mcp_list_tools.completed"
    }

    pub fn is_mcp_list_tools_failed(&self) -> bool {
        self.kind == "response.mcp_list_tools.failed"
    }

    pub fn is_mcp_call_in_progress(&self) -> bool {
        self.kind == "response.mcp_call.in_progress"
    }

    pub fn is_mcp_call_arguments_delta(&self) -> bool {
        self.kind == "response.mcp_call_arguments.delta"
    }

    pub fn is_mcp_call_arguments_done(&self) -> bool {
        self.kind == "response.mcp_call_arguments.done"
    }

    pub fn is_mcp_call_completed(&self) -> bool {
        self.kind == "response.mcp_call.completed"
    }

    pub fn is_mcp_call_failed(&self) -> bool {
        self.kind == "response.mcp_call.failed"
    }

    pub fn mcp_approval_request(&self) -> Option<McpApprovalRequest> {
        if let Some(value) = self.extra.get("function_mcp_approval_request") {
            if let Ok(mut parsed) = serde_json::from_value::<McpApprovalRequest>(value.clone()) {
                if parsed.kind.is_empty() {
                    parsed.kind = RESPONSES_ITEM_MCP_APPROVAL_REQUEST.into();
                }
                return Some(parsed);
            }
        }
        if let Some(item) = &self.item {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == RESPONSES_ITEM_MCP_APPROVAL_REQUEST || self.is_mcp_approval_request() {
                if let Ok(mut parsed) = serde_json::from_value::<McpApprovalRequest>(item.clone()) {
                    if parsed.kind.is_empty() {
                        parsed.kind = RESPONSES_ITEM_MCP_APPROVAL_REQUEST.into();
                    }
                    return Some(parsed);
                }
            }
        }
        None
    }
}

pub struct ResponsesStream {
    inner: crate::utils::stream::SseReader,
    done: bool,
    empty_messages_limit: usize,
    pub request_id: String,
}

impl ResponsesStream {
    pub(crate) fn new(
        reader: crate::utils::stream::SseReader,
        empty_messages_limit: usize,
        request_id: String,
    ) -> Self {
        Self {
            inner: reader,
            done: false,
            empty_messages_limit,
            request_id,
        }
    }

    pub fn from_reader(reader: impl std::io::Read + Send + Sync + 'static) -> Self {
        Self::new(crate::utils::stream::SseReader::new(reader), 300, String::new())
    }

    pub fn is_finished(&self) -> bool {
        self.done
    }

    pub fn recv(&mut self) -> Result<Option<ResponseEvent>, crate::Error> {
        if self.done {
            return Ok(None);
        }
        let mut empty = 0usize;
        loop {
            let event = match self.inner.next_event()? {
                Some(event) => event,
                None => {
                    self.done = true;
                    return Ok(None);
                }
            };
            let data = event.data.trim();
            if data.is_empty() {
                empty += 1;
                if empty > self.empty_messages_limit {
                    return Err(crate::Error::InvalidRequest(
                        "stream has sent too many empty messages".into(),
                    ));
                }
                continue;
            }
            if data == "[DONE]" {
                self.done = true;
                return Ok(None);
            }
            if let Some(api_err) = crate::utils::stream::extract_stream_error(data, &self.request_id)? {
                self.done = true;
                return Err(crate::Error::Api(api_err));
            }
            let mut parsed: ResponseEvent = serde_json::from_str(data)?;
            if parsed.kind.is_empty() && !event.event.is_empty() {
                parsed.kind = event.event;
            }
            return Ok(Some(parsed));
        }
    }
}

impl Iterator for ResponsesStream {
    type Item = Result<ResponseEvent, crate::Error>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.recv() {
            Ok(Some(event)) => Some(Ok(event)),
            Ok(None) => None,
            Err(err) => {
                self.done = true;
                Some(Err(err))
            }
        }
    }
}
