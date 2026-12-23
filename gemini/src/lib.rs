//! Google Gemini API SDK & FFI plugin for Rust.
//!
//! 基于 <https://aistudio.google.com/docs/get-started> 与 Generative Language
//! REST API 实现，采用同步 `ureq` HTTP 客户端，覆盖常用 API：
//!
//! - Generate Content（同步 / SSE 流式、工具调用、思考模式、多模态输入、MCP 工具）
//! - Count Tokens
//! - Embeddings（embedContent / batchEmbedContents）
//! - Models（列表 / 查询）
//! - Files API（multipart 上传 / resumable 分片上传 / 查询 / 列表 / 删除）
//! - Cached Contents（创建 / 查询 / 列表 / 更新 / 删除）
//!
//! 模块划分：
//! - [`chat`]：对外 C ABI FFI 入口（`post_chat`）；
//! - [`utils`]：SDK 客户端与配置读取、JSON 辅助、错误码。
//!
//! 默认 Base URL 为 `https://generativelanguage.googleapis.com/v1beta`。

pub mod chat;
pub mod utils;

pub use utils::{cached_contents, client, embeddings, error, files, generative, models, stream};

pub use utils::client::{Client, ClientConfig, RequestOptions};
pub use utils::error::{ApiError, Error, RequestError};

pub use utils::cached_contents::{
    CachedContent, CreateCachedContentRequest, ListCachedContentsRequest,
    ListCachedContentsResponse, UpdateCachedContentRequest,
};
pub use utils::embeddings::{
    BatchEmbedContentsRequest, BatchEmbedContentsResponse, ContentEmbedding, EmbedContentRequest,
    EmbedContentResponse, EmbedContentUsageMetadata,
};
pub use utils::files::{File, FileSource, ListFilesRequest, ListFilesResponse, UploadFileRequest};
pub use utils::generative::{
    Blob, Candidate, CodeExecutionResult, Content, CountTokensRequest, CountTokensResponse,
    ExecutableCode, FileData, FunctionCall, FunctionCallingConfig, FunctionDeclaration,
    FunctionResponse, GenerateContentRequest, GenerateContentResponse, GenerateContentStream,
    GenerationConfig, McpServer, Part, PromptFeedback, SafetyRating, SafetySetting,
    StreamableHttpTransport, ThinkingConfig, TokenCountDetails, Tool, ToolConfig, UsageMetadata,
};
pub use utils::models::{ListModelsRequest, ListModelsResponse, Model};
