//! OpenAI API SDK & FFI plugin for Rust.
//!
//! 基于 <https://developers.openai.com/zh-Hans/api/docs> 实现，采用同步 `ureq`
//! HTTP 客户端，覆盖常用 OpenAI API：
//!
//! - Chat Completions（同步 / SSE 流式、工具调用、视觉、音频、推理参数）
//! - Responses API（同步 / SSE 流式、工具、MCP、输入项列表）
//! - Embeddings
//! - Images（生成 / 编辑）
//! - Files（上传 / 查询 / 内容下载 / 列表 / 删除）
//! - Batch
//! - Moderations
//! - Audio（文本转语音 / 转写 / 翻译）
//! - Models
//!
//! 模块划分：
//! - [`chat`]：对外 C ABI FFI 入口（`post_chat`）；
//! - [`utils`]：SDK 客户端与配置读取、JSON 辅助、错误码。
//!
//! 默认 Base URL 为 `https://api.openai.com/v1`。

pub mod chat;
pub mod utils;

pub use utils::{audio, batch, client, common, embeddings, error, files, images, moderations, responses, stream};

pub use utils::client::{Client, ClientConfig, RequestOptions};
pub use utils::error::{ApiError, Error, RequestError};

pub use utils::audio::{
    SpeechRequest, TranscriptionRequest, TranscriptionResponse, TranscriptionSegment,
    TranscriptionWord, TranslationRequest,
};
pub use utils::batch::{
    Batch, BatchRequestCounts, CreateBatchRequest, ListBatchesRequest, ListBatchesResponse,
};
pub use utils::chat::{
    ChatCompletionChoice, ChatCompletionRequest, ChatCompletionResponse, ChatCompletionStream,
    ChatCompletionStreamChoice, ChatCompletionStreamChoiceDelta, ChatCompletionStreamResponse,
    ChatMessage, ChatMessageContent, ChatMessageContentPart, FunctionCall, FunctionDefinition,
    MessageContent, ResponseFormat, ResponseFormatJsonSchema, StreamOptions, Tool, ToolCall,
    ToolChoice,
};
pub use utils::common::{CompletionTokensDetails, PromptTokensDetail, Usage};
pub use utils::embeddings::{Embedding, EmbeddingInput, EmbeddingRequest, EmbeddingResponse};
pub use utils::files::{
    DeleteFileResponse, FileMeta, FileSource, ListFilesRequest, ListFilesResponse,
    UploadFileRequest,
};
pub use utils::images::{GenerateImagesRequest, Image, ImageEditRequest, ImagesResponse, ImagesUsage};
pub use utils::moderations::{ModerationInput, ModerationRequest, ModerationResponse, ModerationResult};
pub use utils::responses::{
    function_tool, GetResponseRequest, ListInputItemsRequest, ListInputItemsResponse,
    McpAllowedTools, McpAllowedToolsFilter, McpApprovalRequest, McpApprovalResponse,
    McpRequireApproval, McpTool, McpToolApprovalFilter, McpToolApprovalFilterItem, McpToolChoice,
    OutputContentItem, OutputItem, ResponseEvent, ResponseObject, ResponsesInput,
    ResponsesInputItem, ResponsesRequest, ResponsesStream, ResponsesUsage,
};
