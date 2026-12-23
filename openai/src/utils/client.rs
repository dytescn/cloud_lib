use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::utils::audio::{
    SpeechRequest, TranscriptionRequest, TranscriptionResponse, TranslationRequest,
};
use crate::utils::batch::{Batch, CreateBatchRequest, ListBatchesRequest, ListBatchesResponse};
use crate::utils::chat::{ChatCompletionRequest, ChatCompletionResponse, ChatCompletionStream};
use crate::utils::common::{CLIENT_REQUEST_HEADER, REQUEST_ID_HEADER};
use crate::utils::embeddings::{EmbeddingRequest, EmbeddingResponse};
use crate::utils::error::{ApiError, Error, RequestError};
use crate::utils::files::{
    DeleteFileResponse, FileMeta, ListFilesRequest, ListFilesResponse, UploadFileRequest,
};
use crate::utils::images::{GenerateImagesRequest, ImageEditRequest, ImagesResponse};
use crate::utils::moderations::{ModerationRequest, ModerationResponse};
use crate::utils::responses::{
    GetResponseRequest, ListInputItemsRequest, ListInputItemsResponse, ResponseObject,
    ResponsesRequest, ResponsesStream,
};
use crate::utils::stream::SseReader;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
pub const DEFAULT_RETRY_TIMES: usize = 2;
pub const DEFAULT_EMPTY_MESSAGES_LIMIT: usize = 300;

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub api_key: String,
    pub base_url: String,
    pub organization: Option<String>,
    pub project: Option<String>,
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
            organization: None,
            project: None,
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

    pub fn with_organization(mut self, organization: impl Into<String>) -> Self {
        self.organization = Some(organization.into());
        self
    }

    pub fn with_project(mut self, project: impl Into<String>) -> Self {
        self.project = Some(project.into());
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

#[derive(Debug, Clone, Default)]
pub struct RequestOptions {
    pub headers: BTreeMap<String, String>,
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

    pub fn query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((key.into(), value.into()));
        self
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

    /// 从环境变量 `OPENAI_API_KEY` 创建客户端。
    pub fn from_env() -> Result<Self, Error> {
        let api_key = std::env::var("OPENAI_API_KEY")
            .map_err(|_| Error::InvalidRequest("OPENAI_API_KEY is not set".into()))?;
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

    pub fn edit_image(&self, request: &ImageEditRequest) -> Result<ImagesResponse, Error> {
        self.edit_image_with(request, &RequestOptions::default())
    }

    pub fn edit_image_with(
        &self,
        request: &ImageEditRequest,
        options: &RequestOptions,
    ) -> Result<ImagesResponse, Error> {
        let boundary = format!("openai-rust-{}", next_request_id());
        let body = build_image_edit_multipart(request, &boundary)?;
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let resp = self.execute(
            "POST",
            "/images/edits",
            Some(&body),
            Some(&content_type),
            options,
            false,
            &[],
        )?;
        parse_json_response(resp)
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
        if request.file.is_none() {
            return Err(Error::InvalidRequest("upload file requires file".into()));
        }
        if request.purpose.is_empty() {
            return Err(Error::InvalidRequest("purpose is required".into()));
        }
        let boundary = format!("openai-rust-{}", next_request_id());
        let body = build_file_upload_multipart(request, &boundary)?;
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

    /// 下载文件内容（`GET /files/{id}/content`）。
    pub fn retrieve_file_content(&self, file_id: &str) -> Result<Vec<u8>, Error> {
        self.retrieve_file_content_with(file_id, &RequestOptions::default())
    }

    pub fn retrieve_file_content_with(
        &self,
        file_id: &str,
        options: &RequestOptions,
    ) -> Result<Vec<u8>, Error> {
        if file_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required file_id parameter".into(),
            ));
        }
        let path = format!("/files/{}/content", encode_path_segment(file_id));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        let mut reader = resp.into_reader();
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(bytes)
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
            if let Some(stream) = query.stream {
                pairs.push(("stream".to_string(), stream.to_string()));
            }
            if let Some(starting_after) = query.starting_after {
                pairs.push(("starting_after".to_string(), starting_after.to_string()));
            }
            if let Some(include_obfuscation) = query.include_obfuscation {
                pairs.push((
                    "include_obfuscation".to_string(),
                    include_obfuscation.to_string(),
                ));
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

    pub fn create_batch(&self, request: &CreateBatchRequest) -> Result<Batch, Error> {
        self.create_batch_with(request, &RequestOptions::default())
    }

    pub fn create_batch_with(
        &self,
        request: &CreateBatchRequest,
        options: &RequestOptions,
    ) -> Result<Batch, Error> {
        self.post_json("/batches", request, options)
    }

    pub fn retrieve_batch(&self, batch_id: &str) -> Result<Batch, Error> {
        self.retrieve_batch_with(batch_id, &RequestOptions::default())
    }

    pub fn retrieve_batch_with(
        &self,
        batch_id: &str,
        options: &RequestOptions,
    ) -> Result<Batch, Error> {
        if batch_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required batch_id parameter".into(),
            ));
        }
        let path = format!("/batches/{}", encode_path_segment(batch_id));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    pub fn list_batches(&self, request: &ListBatchesRequest) -> Result<ListBatchesResponse, Error> {
        self.list_batches_with(request, &RequestOptions::default())
    }

    pub fn list_batches_with(
        &self,
        request: &ListBatchesRequest,
        options: &RequestOptions,
    ) -> Result<ListBatchesResponse, Error> {
        let mut pairs = Vec::new();
        if let Some(after) = &request.after {
            pairs.push(("after".to_string(), after.clone()));
        }
        if let Some(limit) = request.limit {
            pairs.push(("limit".to_string(), limit.to_string()));
        }
        let resp = self.execute("GET", "/batches", None, None, options, false, &pairs)?;
        parse_json_response(resp)
    }

    pub fn cancel_batch(&self, batch_id: &str) -> Result<Batch, Error> {
        self.cancel_batch_with(batch_id, &RequestOptions::default())
    }

    pub fn cancel_batch_with(
        &self,
        batch_id: &str,
        options: &RequestOptions,
    ) -> Result<Batch, Error> {
        if batch_id.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required batch_id parameter".into(),
            ));
        }
        let path = format!("/batches/{}/cancel", encode_path_segment(batch_id));
        let body = b"{}";
        let resp = self.execute(
            "POST",
            &path,
            Some(body),
            Some("application/json"),
            options,
            false,
            &[],
        )?;
        parse_json_response(resp)
    }

    // ======================== Moderations ========================

    pub fn create_moderation(
        &self,
        request: &ModerationRequest,
    ) -> Result<ModerationResponse, Error> {
        self.create_moderation_with(request, &RequestOptions::default())
    }

    pub fn create_moderation_with(
        &self,
        request: &ModerationRequest,
        options: &RequestOptions,
    ) -> Result<ModerationResponse, Error> {
        self.post_json("/moderations", request, options)
    }

    // ======================== Models ========================

    pub fn list_models(&self) -> Result<Value, Error> {
        self.list_models_with(&RequestOptions::default())
    }

    pub fn list_models_with(&self, options: &RequestOptions) -> Result<Value, Error> {
        let resp = self.execute("GET", "/models", None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    pub fn retrieve_model(&self, model: &str) -> Result<Value, Error> {
        self.retrieve_model_with(model, &RequestOptions::default())
    }

    pub fn retrieve_model_with(
        &self,
        model: &str,
        options: &RequestOptions,
    ) -> Result<Value, Error> {
        if model.is_empty() {
            return Err(Error::InvalidRequest(
                "missing required model parameter".into(),
            ));
        }
        let path = format!("/models/{}", encode_path_segment(model));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    // ======================== Audio ========================

    /// 文本转语音：返回音频字节（请求失败时返回 API 错误）。
    pub fn create_speech(&self, request: &SpeechRequest) -> Result<Vec<u8>, Error> {
        self.create_speech_with(request, &RequestOptions::default())
    }

    pub fn create_speech_with(
        &self,
        request: &SpeechRequest,
        options: &RequestOptions,
    ) -> Result<Vec<u8>, Error> {
        if request.model.is_empty() {
            return Err(Error::InvalidRequest("model is required".into()));
        }
        if request.input.is_empty() {
            return Err(Error::InvalidRequest("input is required".into()));
        }
        if request.voice.is_empty() {
            return Err(Error::InvalidRequest("voice is required".into()));
        }
        let bytes = serde_json::to_vec(request)?;
        let resp = self.execute(
            "POST",
            "/audio/speech",
            Some(&bytes),
            Some("application/json"),
            options,
            false,
            &[],
        )?;
        read_response_bytes(resp)
    }

    pub fn create_transcription(
        &self,
        request: &TranscriptionRequest,
    ) -> Result<TranscriptionResponse, Error> {
        self.create_transcription_with(request, &RequestOptions::default())
    }

    pub fn create_transcription_with(
        &self,
        request: &TranscriptionRequest,
        options: &RequestOptions,
    ) -> Result<TranscriptionResponse, Error> {
        if request.file.is_none() {
            return Err(Error::InvalidRequest(
                "transcription requires file".into(),
            ));
        }
        if request.model.is_empty() {
            return Err(Error::InvalidRequest("model is required".into()));
        }
        let boundary = format!("openai-rust-{}", next_request_id());
        let body = build_transcription_multipart(request, &boundary)?;
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let resp = self.execute(
            "POST",
            "/audio/transcriptions",
            Some(&body),
            Some(&content_type),
            options,
            false,
            &[],
        )?;
        let raw = read_response_bytes(resp)?;
        TranscriptionResponse::from_body(&raw)
    }

    pub fn create_translation(
        &self,
        request: &TranslationRequest,
    ) -> Result<TranscriptionResponse, Error> {
        self.create_translation_with(request, &RequestOptions::default())
    }

    pub fn create_translation_with(
        &self,
        request: &TranslationRequest,
        options: &RequestOptions,
    ) -> Result<TranscriptionResponse, Error> {
        if request.file.is_none() {
            return Err(Error::InvalidRequest("translation requires file".into()));
        }
        if request.model.is_empty() {
            return Err(Error::InvalidRequest("model is required".into()));
        }
        let boundary = format!("openai-rust-{}", next_request_id());
        let body = build_translation_multipart(request, &boundary)?;
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let resp = self.execute(
            "POST",
            "/audio/translations",
            Some(&body),
            Some(&content_type),
            options,
            false,
            &[],
        )?;
        let raw = read_response_bytes(resp)?;
        TranscriptionResponse::from_body(&raw)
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
            .header(REQUEST_ID_HEADER)
            .or_else(|| resp.header(CLIENT_REQUEST_HEADER))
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
            let generated_request_id = next_request_id();
            let mut request = self.agent.request(method, &url);

            request = request.set(CLIENT_REQUEST_HEADER, &generated_request_id);
            request = request.set("Authorization", &format!("Bearer {}", self.config.api_key));
            if let Some(organization) = &self.config.organization {
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("openai-organization"))
                {
                    request = request.set("OpenAI-Organization", organization);
                }
            }
            if let Some(project) = &self.config.project {
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("openai-project"))
                {
                    request = request.set("OpenAI-Project", project);
                }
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
                    let err = parse_http_error(response, status, &generated_request_id);
                    if !err.is_retryable() || attempt >= self.config.retry_times {
                        return Err(err);
                    }
                    std::thread::sleep(retry_after.unwrap_or_else(|| retry_backoff(attempt)));
                }
                Err(ureq::Error::Status(status, response)) => {
                    let retry_after = parse_retry_after(&response);
                    let err = parse_http_error(response, status, &generated_request_id);
                    if !err.is_retryable() || attempt >= self.config.retry_times {
                        return Err(err);
                    }
                    std::thread::sleep(retry_after.unwrap_or_else(|| retry_backoff(attempt)));
                }
                Err(ureq::Error::Transport(transport)) => {
                    let err = Error::Request(RequestError {
                        http_status: 0,
                        message: transport.to_string(),
                        request_id: generated_request_id.clone(),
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
        .header(REQUEST_ID_HEADER)
        .or_else(|| response.header(CLIENT_REQUEST_HEADER))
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

/// 把请求序列化为带 `stream: true` 的 JSON body，避免深拷贝整个请求结构。
fn to_stream_body<T: Serialize>(request: &T) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(request)?;
    if let Some(object) = value.as_object_mut() {
        object.insert("stream".to_string(), Value::Bool(true));
    }
    Ok(serde_json::to_vec(&value)?)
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
    format!("openai-rust-{:x}-{:x}", now, counter)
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

fn escape_filename(name: &str) -> String {
    name.replace('"', "\\\"")
}

fn push_text_field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(value.as_bytes());
    body.extend_from_slice(b"\r\n");
}

fn push_file_part(
    body: &mut Vec<u8>,
    boundary: &str,
    field_name: &str,
    file_name: &str,
    data: &[u8],
) {
    let safe_name = escape_filename(file_name);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{safe_name}\"\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(data);
    body.extend_from_slice(b"\r\n");
}

fn build_transcription_multipart(
    request: &TranscriptionRequest,
    boundary: &str,
) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    if let Some(file) = &request.file {
        let (file_name, data) = file.read()?;
        push_file_part(&mut body, boundary, "file", &file_name, &data);
    }
    push_text_field(&mut body, boundary, "model", &request.model);
    if let Some(value) = &request.language {
        push_text_field(&mut body, boundary, "language", value);
    }
    if let Some(value) = &request.prompt {
        push_text_field(&mut body, boundary, "prompt", value);
    }
    if let Some(value) = &request.response_format {
        push_text_field(&mut body, boundary, "response_format", value);
    }
    if let Some(value) = request.temperature {
        push_text_field(&mut body, boundary, "temperature", &value.to_string());
    }
    for granularity in &request.timestamp_granularities {
        push_text_field(
            &mut body,
            boundary,
            "timestamp_granularities[]",
            granularity,
        );
    }
    for (key, value) in &request.extra_fields {
        push_text_field(&mut body, boundary, key, value);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}

fn build_translation_multipart(
    request: &TranslationRequest,
    boundary: &str,
) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    if let Some(file) = &request.file {
        let (file_name, data) = file.read()?;
        push_file_part(&mut body, boundary, "file", &file_name, &data);
    }
    push_text_field(&mut body, boundary, "model", &request.model);
    if let Some(value) = &request.prompt {
        push_text_field(&mut body, boundary, "prompt", value);
    }
    if let Some(value) = &request.response_format {
        push_text_field(&mut body, boundary, "response_format", value);
    }
    if let Some(value) = request.temperature {
        push_text_field(&mut body, boundary, "temperature", &value.to_string());
    }
    for (key, value) in &request.extra_fields {
        push_text_field(&mut body, boundary, key, value);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}

fn build_file_upload_multipart(
    request: &UploadFileRequest,
    boundary: &str,
) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    if let Some(file) = &request.file {
        let (file_name, data) = file.read()?;
        push_file_part(&mut body, boundary, "file", &file_name, &data);
    }
    push_text_field(&mut body, boundary, "purpose", &request.purpose);
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}

fn build_image_edit_multipart(
    request: &ImageEditRequest,
    boundary: &str,
) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    let mut has_image = false;
    if let Some(image) = &request.image {
        let (file_name, data) = image.read()?;
        push_file_part(&mut body, boundary, "image", &file_name, &data);
        has_image = true;
    }
    for image in &request.images {
        let (file_name, data) = image.read()?;
        push_file_part(&mut body, boundary, "image[]", &file_name, &data);
        has_image = true;
    }
    if !has_image {
        return Err(Error::InvalidRequest(
            "image edit requires at least one image".into(),
        ));
    }
    if let Some(mask) = &request.mask {
        let (file_name, data) = mask.read()?;
        push_file_part(&mut body, boundary, "mask", &file_name, &data);
    }
    push_text_field(&mut body, boundary, "prompt", &request.prompt);
    if let Some(value) = &request.model {
        push_text_field(&mut body, boundary, "model", value);
    }
    if let Some(value) = request.n {
        push_text_field(&mut body, boundary, "n", &value.to_string());
    }
    if let Some(value) = &request.size {
        push_text_field(&mut body, boundary, "size", value);
    }
    if let Some(value) = &request.quality {
        push_text_field(&mut body, boundary, "quality", value);
    }
    if let Some(value) = &request.response_format {
        push_text_field(&mut body, boundary, "response_format", value);
    }
    if let Some(value) = &request.background {
        push_text_field(&mut body, boundary, "background", value);
    }
    if let Some(value) = &request.output_format {
        push_text_field(&mut body, boundary, "output_format", value);
    }
    if let Some(value) = request.output_compression {
        push_text_field(
            &mut body,
            boundary,
            "output_compression",
            &value.to_string(),
        );
    }
    if let Some(value) = &request.user {
        push_text_field(&mut body, boundary, "user", value);
    }
    if let Some(value) = &request.input_fidelity {
        push_text_field(&mut body, boundary, "input_fidelity", value);
    }
    if let Some(value) = request.stream {
        push_text_field(&mut body, boundary, "stream", &value.to_string());
    }
    if let Some(value) = request.partial_images {
        push_text_field(&mut body, boundary, "partial_images", &value.to_string());
    }
    for (key, value) in &request.extra {
        push_text_field(&mut body, boundary, key, value);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}
