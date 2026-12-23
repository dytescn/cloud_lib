use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::utils::bot::{
    BotChatCompletionRequest, BotChatCompletionResponse, BotChatCompletionStream,
};
use crate::utils::chat::{
    ChatCompletionRequest, ChatCompletionResponse, ChatCompletionStream,
    ChatCompletionStreamResponse,
};
use crate::utils::common::{ARK_BETA_MCP_HEADER, CLIENT_REQUEST_HEADER, PROJECT_NAME_HEADER};
use crate::utils::content_generation::{
    CreateContentGenerationTaskRequest, CreateContentGenerationTaskResponse,
    DeleteContentGenerationTaskRequest, GetContentGenerationTaskRequest,
    GetContentGenerationTaskResponse, ListContentGenerationTasksRequest,
    ListContentGenerationTasksResponse,
};
use crate::utils::context::{
    ContextChatCompletionRequest, CreateContextRequest, CreateContextResponse,
};
use crate::utils::embeddings::{EmbeddingRequest, EmbeddingResponse};
use crate::utils::error::{ApiError, Error, RequestError};
use crate::utils::files::{
    DeleteFileResponse, FileMeta, ListFilesRequest, ListFilesResponse, UploadFileRequest,
};
use crate::utils::images::{
    GenerateImagesRequest, ImageGenerationStream, ImagesResponse, ImagesStreamResponse,
};
use crate::utils::multimodal_embeddings::{
    MultiModalEmbeddingRequest, MultimodalEmbeddingResponse,
};
use crate::utils::responses::{
    GetResponseRequest, ListInputItemsRequest, ListInputItemsResponse, ResponseEvent,
    ResponseObject, ResponsesRequest, ResponsesStream,
};
use crate::utils::stream::SseReader;
use crate::utils::tokenization::{TokenizationRequest, TokenizationResponse};

pub const DEFAULT_BASE_URL: &str = "https://ark.cn-beijing.volces.com/api/v3";
pub const DEFAULT_REGION: &str = "cn-beijing";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
pub const DEFAULT_RETRY_TIMES: usize = 2;
pub const DEFAULT_EMPTY_MESSAGES_LIMIT: usize = 300;

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub api_key: String,
    pub base_url: String,
    pub region: String,
    pub timeout: Duration,
    pub retry_times: usize,
    pub empty_messages_limit: usize,
    pub default_headers: BTreeMap<String, String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            base_url: DEFAULT_BASE_URL.to_string(),
            region: DEFAULT_REGION.to_string(),
            timeout: DEFAULT_TIMEOUT,
            retry_times: DEFAULT_RETRY_TIMES,
            empty_messages_limit: DEFAULT_EMPTY_MESSAGES_LIMIT,
            default_headers: BTreeMap::new(),
        }
    }
}

impl ClientConfig {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            ..Default::default()
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_retry_times(mut self, retry_times: usize) -> Self {
        self.retry_times = retry_times;
        self
    }

    pub fn with_empty_messages_limit(mut self, limit: usize) -> Self {
        self.empty_messages_limit = limit;
        self
    }

    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.default_headers.insert(key.into(), value.into());
        self
    }
}

/// 单次请求的可选配置（自定义头、查询参数、项目名）。
#[derive(Debug, Clone, Default)]
pub struct RequestOptions {
    pub headers: BTreeMap<String, String>,
    pub project_name: Option<String>,
    pub query: Vec<(String, String)>,
}

impl RequestOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }

    pub fn project_name(mut self, project_name: impl Into<String>) -> Self {
        self.project_name = Some(project_name.into());
        self
    }

    pub fn query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((key.into(), value.into()));
        self
    }

    /// 启用方舟 Responses MCP beta 能力（添加 `ark-beta-mcp: true` 请求头）。
    pub fn mcp_beta(self) -> Self {
        self.header(ARK_BETA_MCP_HEADER, "true")
    }
}

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    config: ClientConfig,
}

impl Client {
    /// 使用 API Key 创建客户端。
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_config(ClientConfig::new(api_key))
    }

    /// 从环境变量 `ARK_API_KEY` 创建客户端。
    pub fn from_env() -> Result<Self, Error> {
        let api_key = std::env::var("ARK_API_KEY")
            .map_err(|_| Error::InvalidRequest("ARK_API_KEY is not set".into()))?;
        Ok(Self::new(api_key))
    }

    pub fn with_config(config: ClientConfig) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(config.timeout.min(Duration::from_secs(30)))
            .timeout_read(config.timeout)
            .timeout_write(config.timeout)
            .build();
        Self {
            agent,
            config: ClientConfig {
                base_url: config.base_url.trim_end_matches('/').to_string(),
                ..config
            },
        }
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    // ======================== Chat Completions ========================

    pub fn create_chat_completion(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, Error> {
        self.create_chat_completion_with(request, &RequestOptions::default())
    }

    pub fn create_chat_completion_with(
        &self,
        request: &ChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<ChatCompletionResponse, Error> {
        if request.stream == Some(true) {
            return Err(Error::InvalidRequest(
                "streaming is not supported with this method, please use create_chat_completion_stream".into(),
            ));
        }
        self.post_json("/chat/completions", request, options)
    }

    pub fn create_chat_completion_stream(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<ChatCompletionStream, Error> {
        self.create_chat_completion_stream_with(request, &RequestOptions::default())
    }

    pub fn create_chat_completion_stream_with(
        &self,
        request: &ChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<ChatCompletionStream, Error> {
        let bytes = to_stream_body(request)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            "/chat/completions",
            Some(&bytes),
            Some("application/json"),
            options,
            &[],
        )?;
        Ok(ChatCompletionStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    // ======================== Embeddings ========================

    pub fn create_embeddings(
        &self,
        request: &EmbeddingRequest,
    ) -> Result<EmbeddingResponse, Error> {
        self.create_embeddings_with(request, &RequestOptions::default())
    }

    pub fn create_embeddings_with(
        &self,
        request: &EmbeddingRequest,
        options: &RequestOptions,
    ) -> Result<EmbeddingResponse, Error> {
        self.post_json("/embeddings", request, options)
    }

    pub fn create_multimodal_embeddings(
        &self,
        request: &MultiModalEmbeddingRequest,
    ) -> Result<MultimodalEmbeddingResponse, Error> {
        self.create_multimodal_embeddings_with(request, &RequestOptions::default())
    }

    pub fn create_multimodal_embeddings_with(
        &self,
        request: &MultiModalEmbeddingRequest,
        options: &RequestOptions,
    ) -> Result<MultimodalEmbeddingResponse, Error> {
        request.validate()?;
        self.post_json("/embeddings/multimodal", request, options)
    }

    // ======================== Images ========================

    pub fn generate_images(
        &self,
        request: &GenerateImagesRequest,
    ) -> Result<ImagesResponse, Error> {
        self.generate_images_with(request, &RequestOptions::default())
    }

    pub fn generate_images_with(
        &self,
        request: &GenerateImagesRequest,
        options: &RequestOptions,
    ) -> Result<ImagesResponse, Error> {
        self.post_json("/images/generations", request, options)
    }

    pub fn generate_images_streaming(
        &self,
        request: &GenerateImagesRequest,
    ) -> Result<ImageGenerationStream, Error> {
        self.generate_images_streaming_with(request, &RequestOptions::default())
    }

    pub fn generate_images_streaming_with(
        &self,
        request: &GenerateImagesRequest,
        options: &RequestOptions,
    ) -> Result<ImageGenerationStream, Error> {
        let bytes = to_stream_body(request)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            "/images/generations",
            Some(&bytes),
            Some("application/json"),
            options,
            &[],
        )?;
        Ok(ImageGenerationStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    // ======================== Files ========================

    pub fn upload_file(&self, request: &UploadFileRequest) -> Result<FileMeta, Error> {
        self.upload_file_with(request, &RequestOptions::default())
    }

    pub fn upload_file_with(
        &self,
        request: &UploadFileRequest,
        options: &RequestOptions,
    ) -> Result<FileMeta, Error> {
        if request.file.is_none() && request.url.as_deref().unwrap_or("").is_empty() {
            return Err(Error::InvalidRequest(
                "upload file requires file or url".into(),
            ));
        }
        if request.purpose.is_empty() {
            return Err(Error::InvalidRequest("purpose is required".into()));
        }
        let boundary = format!("ark-rust-{}", next_request_id());
        let body = build_multipart(request, &boundary)?;
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let resp = self.execute(
            "POST",
            "/files",
            Some(&body),
            Some(&content_type),
            options,
            false,
            &[],
        )?;
        parse_json_response(resp)
    }

    pub fn retrieve_file(&self, file_id: &str) -> Result<FileMeta, Error> {
        self.retrieve_file_with(file_id, &RequestOptions::default())
    }

    pub fn retrieve_file_with(
        &self,
        file_id: &str,
        options: &RequestOptions,
    ) -> Result<FileMeta, Error> {
        if file_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required file_id parameter".into(),
            ));
        }
        let path = format!("/files/{}", encode_path_segment(file_id));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    pub fn list_files(&self, request: &ListFilesRequest) -> Result<ListFilesResponse, Error> {
        self.list_files_with(request, &RequestOptions::default())
    }

    pub fn list_files_with(
        &self,
        request: &ListFilesRequest,
        options: &RequestOptions,
    ) -> Result<ListFilesResponse, Error> {
        let mut query = Vec::new();
        if let Some(purpose) = &request.purpose {
            query.push(("purpose".to_string(), purpose.clone()));
        }
        if let Some(after) = &request.after {
            query.push(("after".to_string(), after.clone()));
        }
        if let Some(limit) = request.limit {
            query.push(("limit".to_string(), limit.to_string()));
        }
        if let Some(order) = &request.order {
            query.push(("order".to_string(), order.clone()));
        }
        let resp = self.execute("GET", "/files", None, None, options, false, &query)?;
        parse_json_response(resp)
    }

    pub fn delete_file(&self, file_id: &str) -> Result<DeleteFileResponse, Error> {
        self.delete_file_with(file_id, &RequestOptions::default())
    }

    pub fn delete_file_with(
        &self,
        file_id: &str,
        options: &RequestOptions,
    ) -> Result<DeleteFileResponse, Error> {
        if file_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required file_id parameter".into(),
            ));
        }
        let path = format!("/files/{}", encode_path_segment(file_id));
        let resp = self.execute("DELETE", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    // ======================== Responses ========================

    pub fn create_responses(&self, request: &ResponsesRequest) -> Result<ResponseObject, Error> {
        self.create_responses_with(request, &RequestOptions::default())
    }

    pub fn create_responses_with(
        &self,
        request: &ResponsesRequest,
        options: &RequestOptions,
    ) -> Result<ResponseObject, Error> {
        self.post_json("/responses", request, options)
    }

    pub fn create_responses_stream(
        &self,
        request: &ResponsesRequest,
    ) -> Result<ResponsesStream, Error> {
        self.create_responses_stream_with(request, &RequestOptions::default())
    }

    pub fn create_responses_stream_with(
        &self,
        request: &ResponsesRequest,
        options: &RequestOptions,
    ) -> Result<ResponsesStream, Error> {
        let bytes = to_stream_body(request)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            "/responses",
            Some(&bytes),
            Some("application/json"),
            options,
            &[],
        )?;
        Ok(ResponsesStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    pub fn get_responses(
        &self,
        response_id: &str,
        query: Option<&GetResponseRequest>,
    ) -> Result<ResponseObject, Error> {
        self.get_responses_with(response_id, query, &RequestOptions::default())
    }

    pub fn get_responses_with(
        &self,
        response_id: &str,
        query: Option<&GetResponseRequest>,
        options: &RequestOptions,
    ) -> Result<ResponseObject, Error> {
        if response_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required response_id parameter".into(),
            ));
        }
        let path = format!("/responses/{}", encode_path_segment(response_id));
        let mut pairs = Vec::new();
        if let Some(query) = query {
            for include in &query.include {
                pairs.push(("include".to_string(), include.clone()));
            }
        }
        let resp = self.execute("GET", &path, None, None, options, false, &pairs)?;
        parse_json_response(resp)
    }

    pub fn delete_response(&self, response_id: &str) -> Result<(), Error> {
        self.delete_response_with(response_id, &RequestOptions::default())
    }

    pub fn delete_response_with(
        &self,
        response_id: &str,
        options: &RequestOptions,
    ) -> Result<(), Error> {
        if response_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required response_id parameter".into(),
            ));
        }
        let path = format!("/responses/{}", encode_path_segment(response_id));
        let resp = self.execute("DELETE", &path, None, None, options, false, &[])?;
        drop(resp);
        Ok(())
    }

    pub fn list_response_input_items(
        &self,
        response_id: &str,
        query: Option<&ListInputItemsRequest>,
    ) -> Result<ListInputItemsResponse, Error> {
        self.list_response_input_items_with(response_id, query, &RequestOptions::default())
    }

    pub fn list_response_input_items_with(
        &self,
        response_id: &str,
        query: Option<&ListInputItemsRequest>,
        options: &RequestOptions,
    ) -> Result<ListInputItemsResponse, Error> {
        if response_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required response_id parameter".into(),
            ));
        }
        let path = format!(
            "/responses/{}/input_items",
            encode_path_segment(response_id)
        );
        let mut pairs = Vec::new();
        if let Some(query) = query {
            if let Some(after) = &query.after {
                pairs.push(("after".to_string(), after.clone()));
            }
            if let Some(before) = &query.before {
                pairs.push(("before".to_string(), before.clone()));
            }
            if let Some(limit) = query.limit {
                pairs.push(("limit".to_string(), limit.to_string()));
            }
            if let Some(order) = &query.order {
                pairs.push(("order".to_string(), order.clone()));
            }
            for include in &query.include {
                pairs.push(("include".to_string(), include.clone()));
            }
        }
        let resp = self.execute("GET", &path, None, None, options, false, &pairs)?;
        parse_json_response(resp)
    }

    // ======================== Batch ========================

    pub fn create_batch_chat_completion(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, Error> {
        self.create_batch_chat_completion_with(request, &RequestOptions::default())
    }

    pub fn create_batch_chat_completion_with(
        &self,
        request: &ChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<ChatCompletionResponse, Error> {
        if request.stream == Some(true) {
            return Err(Error::InvalidRequest(
                "streaming is not supported with this method".into(),
            ));
        }
        self.post_json("/batch/chat/completions", request, options)
    }

    pub fn create_batch_embeddings(
        &self,
        request: &EmbeddingRequest,
    ) -> Result<EmbeddingResponse, Error> {
        self.create_batch_embeddings_with(request, &RequestOptions::default())
    }

    pub fn create_batch_embeddings_with(
        &self,
        request: &EmbeddingRequest,
        options: &RequestOptions,
    ) -> Result<EmbeddingResponse, Error> {
        self.post_json("/batch/embeddings", request, options)
    }

    pub fn create_batch_multimodal_embeddings(
        &self,
        request: &MultiModalEmbeddingRequest,
    ) -> Result<MultimodalEmbeddingResponse, Error> {
        self.create_batch_multimodal_embeddings_with(request, &RequestOptions::default())
    }

    pub fn create_batch_multimodal_embeddings_with(
        &self,
        request: &MultiModalEmbeddingRequest,
        options: &RequestOptions,
    ) -> Result<MultimodalEmbeddingResponse, Error> {
        request.validate()?;
        self.post_json("/batch/embeddings/multimodal", request, options)
    }

    // ======================== Tokenization ========================

    pub fn create_tokenization(
        &self,
        request: &TokenizationRequest,
    ) -> Result<TokenizationResponse, Error> {
        self.create_tokenization_with(request, &RequestOptions::default())
    }

    pub fn create_tokenization_with(
        &self,
        request: &TokenizationRequest,
        options: &RequestOptions,
    ) -> Result<TokenizationResponse, Error> {
        self.post_json("/tokenization", request, options)
    }

    // ======================== Context ========================

    pub fn create_context(
        &self,
        request: &CreateContextRequest,
    ) -> Result<CreateContextResponse, Error> {
        self.create_context_with(request, &RequestOptions::default())
    }

    pub fn create_context_with(
        &self,
        request: &CreateContextRequest,
        options: &RequestOptions,
    ) -> Result<CreateContextResponse, Error> {
        self.post_json("/context/create", request, options)
    }

    pub fn create_context_chat_completion(
        &self,
        request: &ContextChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, Error> {
        self.create_context_chat_completion_with(request, &RequestOptions::default())
    }

    pub fn create_context_chat_completion_with(
        &self,
        request: &ContextChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<ChatCompletionResponse, Error> {
        if request.stream == Some(true) {
            return Err(Error::InvalidRequest(
                "streaming is not supported with this method, please use create_context_chat_completion_stream".into(),
            ));
        }
        self.post_json("/context/chat/completions", request, options)
    }

    pub fn create_context_chat_completion_stream(
        &self,
        request: &ContextChatCompletionRequest,
    ) -> Result<ChatCompletionStream, Error> {
        self.create_context_chat_completion_stream_with(request, &RequestOptions::default())
    }

    pub fn create_context_chat_completion_stream_with(
        &self,
        request: &ContextChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<ChatCompletionStream, Error> {
        let bytes = to_stream_body(request)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            "/context/chat/completions",
            Some(&bytes),
            Some("application/json"),
            options,
            &[],
        )?;
        Ok(ChatCompletionStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    // ======================== Content Generation ========================

    pub fn create_content_generation_task(
        &self,
        request: &CreateContentGenerationTaskRequest,
    ) -> Result<CreateContentGenerationTaskResponse, Error> {
        self.create_content_generation_task_with(request, &RequestOptions::default())
    }

    pub fn create_content_generation_task_with(
        &self,
        request: &CreateContentGenerationTaskRequest,
        options: &RequestOptions,
    ) -> Result<CreateContentGenerationTaskResponse, Error> {
        self.post_json("/contents/generations/tasks", request, options)
    }

    pub fn get_content_generation_task(
        &self,
        request_or_id: impl Into<GetContentGenerationTaskRequest>,
    ) -> Result<GetContentGenerationTaskResponse, Error> {
        self.get_content_generation_task_with(request_or_id, &RequestOptions::default())
    }

    pub fn get_content_generation_task_with(
        &self,
        request_or_id: impl Into<GetContentGenerationTaskRequest>,
        options: &RequestOptions,
    ) -> Result<GetContentGenerationTaskResponse, Error> {
        let id = request_or_id.into().id;
        if id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required content generation task id".into(),
            ));
        }
        let path = format!("/contents/generations/tasks/{}", encode_path_segment(&id));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    pub fn delete_content_generation_task(
        &self,
        request_or_id: impl Into<DeleteContentGenerationTaskRequest>,
    ) -> Result<(), Error> {
        self.delete_content_generation_task_with(request_or_id, &RequestOptions::default())
    }

    pub fn delete_content_generation_task_with(
        &self,
        request_or_id: impl Into<DeleteContentGenerationTaskRequest>,
        options: &RequestOptions,
    ) -> Result<(), Error> {
        let id = request_or_id.into().id;
        if id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required content generation task id".into(),
            ));
        }
        let path = format!("/contents/generations/tasks/{}", encode_path_segment(&id));
        let resp = self.execute("DELETE", &path, None, None, options, false, &[])?;
        drop(resp);
        Ok(())
    }

    pub fn list_content_generation_tasks(
        &self,
        request: &ListContentGenerationTasksRequest,
    ) -> Result<ListContentGenerationTasksResponse, Error> {
        self.list_content_generation_tasks_with(request, &RequestOptions::default())
    }

    pub fn list_content_generation_tasks_with(
        &self,
        request: &ListContentGenerationTasksRequest,
        options: &RequestOptions,
    ) -> Result<ListContentGenerationTasksResponse, Error> {
        let mut pairs = Vec::new();
        if let Some(page_num) = request.page_num {
            if page_num > 0 {
                pairs.push(("page_num".to_string(), page_num.to_string()));
            }
        }
        if let Some(page_size) = request.page_size {
            if page_size > 0 {
                pairs.push(("page_size".to_string(), page_size.to_string()));
            }
        }
        if let Some(filter) = &request.filter {
            if let Some(status) = &filter.status {
                if !status.is_empty() {
                    pairs.push(("filter.status".to_string(), status.clone()));
                }
            }
            if let Some(model) = &filter.model {
                if !model.is_empty() {
                    pairs.push(("filter.model".to_string(), model.clone()));
                }
            }
            if let Some(service_tier) = &filter.service_tier {
                if !service_tier.is_empty() {
                    pairs.push(("filter.service_tier".to_string(), service_tier.clone()));
                }
            }
            for task_id in &filter.task_ids {
                pairs.push(("filter.task_ids".to_string(), task_id.clone()));
            }
        }
        let resp = self.execute(
            "GET",
            "/contents/generations/tasks",
            None,
            None,
            options,
            false,
            &pairs,
        )?;
        parse_json_response(resp)
    }

    // ======================== Bot ========================

    pub fn create_bot_chat_completion(
        &self,
        request: &BotChatCompletionRequest,
    ) -> Result<BotChatCompletionResponse, Error> {
        self.create_bot_chat_completion_with(request, &RequestOptions::default())
    }

    pub fn create_bot_chat_completion_with(
        &self,
        request: &BotChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<BotChatCompletionResponse, Error> {
        if request.stream == Some(true) {
            return Err(Error::InvalidRequest(
                "streaming is not supported with this method, please use create_bot_chat_completion_stream".into(),
            ));
        }
        let mut body = request.clone();
        if !body.bot_id.is_empty() {
            body.model = body.bot_id.clone();
        }
        self.post_json("/bots/chat/completions", &body, options)
    }

    pub fn create_bot_chat_completion_stream(
        &self,
        request: &BotChatCompletionRequest,
    ) -> Result<BotChatCompletionStream, Error> {
        self.create_bot_chat_completion_stream_with(request, &RequestOptions::default())
    }

    pub fn create_bot_chat_completion_stream_with(
        &self,
        request: &BotChatCompletionRequest,
        options: &RequestOptions,
    ) -> Result<BotChatCompletionStream, Error> {
        let mut value = serde_json::to_value(request)?;
        if let Some(object) = value.as_object_mut() {
            let bot_id = object
                .get("bot_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if !bot_id.is_empty() {
                object.insert("model".to_string(), Value::String(bot_id));
            }
            object.insert("stream".to_string(), Value::Bool(true));
        }
        let bytes = serde_json::to_vec(&value)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            "/bots/chat/completions",
            Some(&bytes),
            Some("application/json"),
            options,
            &[],
        )?;
        Ok(BotChatCompletionStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    // ======================== Internal HTTP ========================

    fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        options: &RequestOptions,
    ) -> Result<T, Error> {
        let bytes = serde_json::to_vec(body)?;
        let resp = self.execute(
            "POST",
            path,
            Some(&bytes),
            Some("application/json"),
            options,
            false,
            &[],
        )?;
        parse_json_response(resp)
    }

    fn execute_stream(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        content_type: Option<&str>,
        options: &RequestOptions,
        extra_query: &[(String, String)],
    ) -> Result<(SseReader, String), Error> {
        let resp = self.execute(method, path, body, content_type, options, true, extra_query)?;
        let request_id = resp
            .header(CLIENT_REQUEST_HEADER)
            .map(str::to_string)
            .unwrap_or_default();
        let reader = resp.into_reader();
        Ok((SseReader::from_boxed(reader), request_id))
    }

    fn execute(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        content_type: Option<&str>,
        options: &RequestOptions,
        stream: bool,
        extra_query: &[(String, String)],
    ) -> Result<ureq::Response, Error> {
        if self.config.api_key.is_empty() {
            return Err(Error::InvalidRequest("api_key is empty".into()));
        }
        let url = self.build_url(path, options, extra_query);
        let mut attempt = 0usize;
        loop {
            let request_id = next_request_id();
            let mut request = self.agent.request(method, &url);

            request = request.set(CLIENT_REQUEST_HEADER, &request_id);
            request = request.set("Authorization", &format!("Bearer {}", self.config.api_key));
            if let Some(project_name) = &options.project_name {
                request = request.set(PROJECT_NAME_HEADER, project_name);
            }
            for (key, value) in &self.config.default_headers {
                request = request.set(key, value);
            }
            for (key, value) in &options.headers {
                request = request.set(key, value);
            }
            if stream {
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("accept"))
                {
                    request = request.set("Accept", "text/event-stream");
                }
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("cache-control"))
                {
                    request = request.set("Cache-Control", "no-cache");
                }
            } else if !options
                .headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("accept"))
            {
                request = request.set("Accept", "application/json");
            }
            if let Some(content_type) = content_type {
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("content-type"))
                {
                    request = request.set("Content-Type", content_type);
                }
            }

            let result = match body {
                Some(bytes) => request.send_bytes(bytes),
                None => request.call(),
            };

            match result {
                Ok(response) => {
                    let status = response.status();
                    if (200..400).contains(&status) {
                        return Ok(response);
                    }
                    let retry_after = parse_retry_after(&response);
                    let err = parse_http_error(response, status, &request_id);
                    if !err.is_retryable() || attempt >= self.config.retry_times {
                        return Err(err);
                    }
                    std::thread::sleep(retry_after.unwrap_or_else(|| retry_backoff(attempt)));
                }
                Err(ureq::Error::Status(status, response)) => {
                    let retry_after = parse_retry_after(&response);
                    let err = parse_http_error(response, status, &request_id);
                    if !err.is_retryable() || attempt >= self.config.retry_times {
                        return Err(err);
                    }
                    std::thread::sleep(retry_after.unwrap_or_else(|| retry_backoff(attempt)));
                }
                Err(ureq::Error::Transport(transport)) => {
                    let err = Error::Request(RequestError {
                        http_status: 0,
                        message: transport.to_string(),
                        request_id: request_id.clone(),
                    });
                    if attempt >= self.config.retry_times {
                        return Err(err);
                    }
                    std::thread::sleep(retry_backoff(attempt));
                }
            }

            attempt += 1;
        }
    }

    fn build_url(
        &self,
        path: &str,
        options: &RequestOptions,
        extra_query: &[(String, String)],
    ) -> String {
        let mut url = format!(
            "{}/{}",
            self.config.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );
        let mut pairs: Vec<(String, String)> = options.query.clone();
        pairs.extend_from_slice(extra_query);
        if !pairs.is_empty() {
            let query = pairs
                .iter()
                .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
                .collect::<Vec<_>>()
                .join("&");
            url.push('?');
            url.push_str(&query);
        }
        url
    }
}

fn parse_json_response<T: DeserializeOwned>(response: ureq::Response) -> Result<T, Error> {
    let bytes = read_response_bytes(response)?;
    serde_json::from_slice(&bytes).map_err(Error::Json)
}

fn read_response_body(response: ureq::Response) -> Result<String, Error> {
    let bytes = read_response_bytes(response)?;
    String::from_utf8(bytes).map_err(|err| {
        Error::Request(RequestError {
            http_status: 0,
            message: format!("response body is not valid UTF-8: {err}"),
            request_id: String::new(),
        })
    })
}

fn read_response_bytes(response: ureq::Response) -> Result<Vec<u8>, Error> {
    let mut reader = response.into_reader();
    let mut body = Vec::new();
    reader.read_to_end(&mut body)?;
    Ok(body)
}

fn parse_http_error(response: ureq::Response, status: u16, fallback_request_id: &str) -> Error {
    let request_id = response
        .header(CLIENT_REQUEST_HEADER)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_request_id)
        .to_string();
    let status_text = response.status_text().to_string();
    let body = read_response_body(response).unwrap_or_default();
    if let Ok(value) = serde_json::from_str::<Value>(&body) {
        if let Some(error_value) = value.get("error") {
            if !error_value.is_null() {
                let mut api_err: ApiError =
                    serde_json::from_value(error_value.clone()).unwrap_or_default();
                if api_err.message.is_empty() {
                    api_err.message = error_value.to_string();
                }
                api_err.http_status = status;
                if api_err.request_id.is_empty() {
                    api_err.request_id = request_id;
                }
                return Error::Api(api_err);
            }
        }
    }
    let message = if body.trim().is_empty() {
        status_text
    } else {
        body
    };
    Error::Request(RequestError {
        http_status: status,
        message,
        request_id,
    })
}

/// 解析 `Retry-After`（秒，支持小数）与 `retry-after-ms` 响应头，上限 30s。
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

/// 把请求序列化为带 `stream: true` 的 JSON body，避免深拷贝整个请求结构。
fn to_stream_body<T: Serialize>(request: &T) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(request)?;
    if let Some(object) = value.as_object_mut() {
        object.insert("stream".to_string(), Value::Bool(true));
    }
    Ok(serde_json::to_vec(&value)?)
}

fn retry_backoff(attempt: usize) -> Duration {
    let base_ms = 500u64.saturating_mul(1u64 << (attempt + 1).min(5));
    let capped = base_ms.min(8_000);
    let jitter = 75
        + (next_request_id()
            .bytes()
            .fold(0u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64))
            % 26);
    Duration::from_millis(capped * jitter / 100)
}

fn next_request_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let counter = REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("ark-rust-{:x}-{:x}", now, counter)
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

fn encode_path_segment(value: &str) -> String {
    percent_encode(value)
}

fn build_multipart(request: &UploadFileRequest, boundary: &str) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();

    fn push_text(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }

    if let Some(file) = &request.file {
        let (file_name, data) = file.read()?;
        let safe_name = file_name.replace('"', "\\\"");
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\r\n");
    }
    if !request.purpose.is_empty() {
        push_text(&mut body, boundary, "purpose", &request.purpose);
    }
    if let Some(expire_at) = request.expire_at {
        push_text(&mut body, boundary, "expire_at", &expire_at.to_string());
    }
    if let Some(url) = &request.url {
        push_text(&mut body, boundary, "url", url);
    }
    if let Some(configs) = &request.preprocess_configs {
        if let Some(video) = &configs.video {
            if let Some(fps) = video.fps {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][fps]",
                    &fps.to_string(),
                );
            }
            if let Some(model) = &video.model {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][model]",
                    model,
                );
            }
            if let Some(value) = video.max_video_tokens {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][max_video_tokens]",
                    &value.to_string(),
                );
            }
            if let Some(value) = video.min_frame_tokens {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][min_frame_tokens]",
                    &value.to_string(),
                );
            }
            if let Some(value) = video.max_frame_tokens {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][max_frame_tokens]",
                    &value.to_string(),
                );
            }
            if let Some(value) = video.min_frames {
                push_text(
                    &mut body,
                    boundary,
                    "preprocess_configs[video][min_frames]",
                    &value.to_string(),
                );
            }
        }
    }
    if let Some(tos) = &request.tos {
        if let Some(bucket) = &tos.bucket {
            push_text(&mut body, boundary, "tos[bucket]", bucket);
        }
        if let Some(prefix) = &tos.prefix {
            push_text(&mut body, boundary, "tos[prefix]", prefix);
        }
        if let Some(object_key) = &tos.object_key {
            push_text(&mut body, boundary, "tos[object_key]", object_key);
        }
    }

    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}

impl From<String> for GetContentGenerationTaskRequest {
    fn from(value: String) -> Self {
        Self { id: value }
    }
}

impl From<&str> for GetContentGenerationTaskRequest {
    fn from(value: &str) -> Self {
        Self {
            id: value.to_string(),
        }
    }
}

impl From<String> for DeleteContentGenerationTaskRequest {
    fn from(value: String) -> Self {
        Self { id: value }
    }
}

impl From<&str> for DeleteContentGenerationTaskRequest {
    fn from(value: &str) -> Self {
        Self {
            id: value.to_string(),
        }
    }
}

// 确保类型在模块中被使用（供下游按类型推断）。
#[allow(dead_code)]
fn _assert_types(
    _: Option<ChatCompletionStreamResponse>,
    _: Option<ImagesStreamResponse>,
    _: Option<ResponseEvent>,
) {
}
