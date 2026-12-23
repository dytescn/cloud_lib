//! Volcengine Ark Runtime Rust SDK & FFI plugin.
//!
//! 基于 `volcengine-go-sdk/service/arkruntime` 的接口与数据模型实现，采用同步
//! `ureq` HTTP 客户端，覆盖方舟平台常用 API：
//!
//! - Chat Completions（同步 / SSE 流式、工具调用、视觉、思考模式）
//! - Embeddings / 多模态向量
//! - 图片生成（同步 / 流式）
//! - Files API（上传 / 查询 / 列表 / 删除）
//! - Responses API（创建 / 流式 / 查询 / 删除 / 输入项列表）
//! - Batch Chat / Embeddings
//! - Tokenization
//! - Context 缓存对话
//! - 内容生成任务（视频等异步任务）
//! - Bot Chat Completions
//!
//! 模块划分：
//! - [`chat`]：对外 C ABI FFI 入口（`post_chat`）；
//! - [`utils`]：SDK 客户端与配置读取、JSON 辅助、错误码。
//!
//! 默认 Base URL 为 `https://ark.cn-beijing.volces.com/api/v3`。

pub mod chat;
pub mod utils;

pub use utils::{
    bot, client, common, content_generation, context, embeddings, error, files, images,
    multimodal_embeddings, responses, stream, tokenization,
};

pub use utils::client::{Client, ClientConfig, RequestOptions};
pub use utils::error::{ApiError, Error, RequestError};

pub use utils::chat::{
    ChatCompletionChoice, ChatCompletionRequest, ChatCompletionResponse, ChatCompletionStream,
    ChatCompletionStreamChoice, ChatCompletionStreamResponse, ChatMessage, ChatMessageContent,
    ChatMessageContentPart, FunctionCall, FunctionDefinition, MessageContent, ResponseFormat,
    StreamOptions, Tool, ToolCall, ToolChoice,
};
pub use utils::common::{CompletionTokensDetails, PromptTokensDetail, Thinking, Usage};
pub use utils::embeddings::{Embedding, EmbeddingInput, EmbeddingRequest, EmbeddingResponse};
pub use utils::images::{
    GenerateImagesRequest, GenerateImagesUsage, Image, ImageGenerationStream, ImagesResponse,
    ImagesStreamResponse,
};
pub use utils::responses::{
    ListInputItemsRequest, ListInputItemsResponse, McpAllowedTools, McpAllowedToolsFilter,
    McpApprovalRequest, McpApprovalResponse, McpRequireApproval, McpTool, McpToolApprovalFilter,
    McpToolApprovalFilterItem, McpToolChoice, OutputContentItem, OutputItem, ResponseEvent,
    ResponseObject, ResponsesInput, ResponsesInputItem, ResponsesRequest, ResponsesStream,
    ResponsesUsage,
};
