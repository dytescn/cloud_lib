//! Volcengine Ark Runtime Rust SDK.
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
//! 默认 Base URL 为 `https://ark.cn-beijing.volces.com/api/v3`。

pub mod bot;
pub mod chat;
pub mod client;
pub mod common;
pub mod content_generation;
pub mod context;
pub mod embeddings;
pub mod error;
pub mod files;
pub mod images;
pub mod multimodal_embeddings;
pub mod responses;
pub mod stream;
pub mod tokenization;

pub use client::{Client, ClientConfig, RequestOptions};
pub use error::{ApiError, Error, RequestError};

pub use chat::{
    ChatCompletionChoice, ChatCompletionRequest, ChatCompletionResponse, ChatCompletionStream,
    ChatCompletionStreamChoice, ChatCompletionStreamResponse, ChatMessage, ChatMessageContent,
    ChatMessageContentPart, FunctionCall, FunctionDefinition, MessageContent, ResponseFormat,
    StreamOptions, Tool, ToolCall, ToolChoice,
};
pub use common::{CompletionTokensDetails, PromptTokensDetail, Thinking, Usage};
pub use embeddings::{Embedding, EmbeddingInput, EmbeddingRequest, EmbeddingResponse};
pub use images::{
    GenerateImagesRequest, GenerateImagesUsage, Image, ImageGenerationStream, ImagesResponse,
    ImagesStreamResponse,
};
pub use responses::{
    ListInputItemsRequest, ListInputItemsResponse, OutputContentItem, OutputItem, ResponseEvent,
    ResponseObject, ResponsesInput, ResponsesInputItem, ResponsesRequest, ResponsesStream,
    ResponsesUsage,
};
