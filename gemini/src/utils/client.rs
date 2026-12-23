use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::utils::cached_contents::{
    CachedContent, CreateCachedContentRequest, ListCachedContentsRequest,
    ListCachedContentsResponse, UpdateCachedContentRequest,
};
use crate::utils::embeddings::{
    BatchEmbedContentsRequest, BatchEmbedContentsResponse, EmbedContentRequest,
    EmbedContentResponse,
};
use crate::utils::error::{ApiError, Error, RequestError};
use crate::utils::files::{File, ListFilesRequest, ListFilesResponse, UploadFileRequest};
use crate::utils::generative::{
    CountTokensRequest, CountTokensResponse, GenerateContentRequest, GenerateContentResponse,
    GenerateContentStream,
};
use crate::utils::models::{ListModelsRequest, ListModelsResponse, Model};
use crate::utils::stream::SseReader;

pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const DEFAULT_UPLOAD_BASE_URL: &str = "https://generativelanguage.googleapis.com/upload/v1beta";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
pub const DEFAULT_RETRY_TIMES: usize = 2;
pub const DEFAULT_EMPTY_MESSAGES_LIMIT: usize = 300;
/// resumable 上传默认分片大小（8 MiB）。
pub const DEFAULT_RESUMABLE_CHUNK_SIZE: usize = 8 * 1024 * 1024;

pub const CLIENT_REQUEST_HEADER: &str = "X-Client-Request-Id";
pub const REQUEST_ID_HEADER: &str = "x-request-id";

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub api_key: String,
    pub base_url: String,
    pub upload_base_url: String,
    pub user_project: Option<String>,
    pub api_key_query: bool,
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
            upload_base_url: DEFAULT_UPLOAD_BASE_URL.to_string(),
            user_project: None,
            api_key_query: false,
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

    pub fn with_upload_base_url(mut self, upload_base_url: impl Into<String>) -> Self {
        self.upload_base_url = upload_base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_user_project(mut self, user_project: impl Into<String>) -> Self {
        self.user_project = Some(user_project.into());
        self
    }

    /// 使用 `?key=<API_KEY>` 查询参数鉴权（默认使用 `x-goog-api-key` 请求头）。
    pub fn with_api_key_query(mut self, enabled: bool) -> Self {
        self.api_key_query = enabled;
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

    /// 从环境变量 `GEMINI_API_KEY`（或 `GOOGLE_API_KEY`）创建客户端。
    pub fn from_env() -> Result<Self, Error> {
        let api_key = std::env::var("GEMINI_API_KEY")
            .or_else(|_| std::env::var("GOOGLE_API_KEY"))
            .map_err(|_| Error::InvalidRequest("GEMINI_API_KEY is not set".into()))?;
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
                upload_base_url: config.upload_base_url.trim_end_matches('/').to_string(),
                ..config
            },
        }
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    // ======================== Generate Content ========================

    pub fn generate_content(
        &self,
        model: &str,
        request: &GenerateContentRequest,
    ) -> Result<GenerateContentResponse, Error> {
        self.generate_content_with(model, request, &RequestOptions::default())
    }

    pub fn generate_content_with(
        &self,
        model: &str,
        request: &GenerateContentRequest,
        options: &RequestOptions,
    ) -> Result<GenerateContentResponse, Error> {
        let path = format!(
            "/models/{}:generateContent",
            encode_path_segment(&normalize_model(model))
        );
        self.post_json(&path, request, options)
    }

    pub fn stream_generate_content(
        &self,
        model: &str,
        request: &GenerateContentRequest,
    ) -> Result<GenerateContentStream, Error> {
        self.stream_generate_content_with(model, request, &RequestOptions::default())
    }

    pub fn stream_generate_content_with(
        &self,
        model: &str,
        request: &GenerateContentRequest,
        options: &RequestOptions,
    ) -> Result<GenerateContentStream, Error> {
        let path = format!(
            "/models/{}:streamGenerateContent",
            encode_path_segment(&normalize_model(model))
        );
        let bytes = to_stream_body(request)?;
        let (reader, request_id) = self.execute_stream(
            "POST",
            &path,
            Some(&bytes),
            Some("application/json"),
            options,
            &[("alt".to_string(), "sse".to_string())],
        )?;
        Ok(GenerateContentStream::new(
            reader,
            self.config.empty_messages_limit,
            request_id,
        ))
    }

    pub fn count_tokens(
        &self,
        model: &str,
        request: &CountTokensRequest,
    ) -> Result<CountTokensResponse, Error> {
        self.count_tokens_with(model, request, &RequestOptions::default())
    }

    pub fn count_tokens_with(
        &self,
        model: &str,
        request: &CountTokensRequest,
        options: &RequestOptions,
    ) -> Result<CountTokensResponse, Error> {
        let path = format!(
            "/models/{}:countTokens",
            encode_path_segment(&normalize_model(model))
        );
        self.post_json(&path, request, options)
    }

    // ======================== Embeddings ========================

    pub fn embed_content(
        &self,
        model: &str,
        request: &EmbedContentRequest,
    ) -> Result<EmbedContentResponse, Error> {
        self.embed_content_with(model, request, &RequestOptions::default())
    }

    pub fn embed_content_with(
        &self,
        model: &str,
        request: &EmbedContentRequest,
        options: &RequestOptions,
    ) -> Result<EmbedContentResponse, Error> {
        let path = format!(
            "/models/{}:embedContent",
            encode_path_segment(&normalize_model(model))
        );
        self.post_json(&path, request, options)
    }

    pub fn batch_embed_contents(
        &self,
        model: &str,
        request: &BatchEmbedContentsRequest,
    ) -> Result<BatchEmbedContentsResponse, Error> {
        self.batch_embed_contents_with(model, request, &RequestOptions::default())
    }

    pub fn batch_embed_contents_with(
        &self,
        model: &str,
        request: &BatchEmbedContentsRequest,
        options: &RequestOptions,
    ) -> Result<BatchEmbedContentsResponse, Error> {
        let path = format!(
            "/models/{}:batchEmbedContents",
            encode_path_segment(&normalize_model(model))
        );
        self.post_json(&path, request, options)
    }

    // ======================== Models ========================

    pub fn list_models(&self, request: &ListModelsRequest) -> Result<ListModelsResponse, Error> {
        self.list_models_with(request, &RequestOptions::default())
    }

    pub fn list_models_with(
        &self,
        request: &ListModelsRequest,
        options: &RequestOptions,
    ) -> Result<ListModelsResponse, Error> {
        let mut query = Vec::new();
        if let Some(page_size) = request.page_size {
            query.push(("pageSize".to_string(), page_size.to_string()));
        }
        if let Some(page_token) = &request.page_token {
            query.push(("pageToken".to_string(), page_token.clone()));
        }
        let resp = self.execute("GET", "/models", None, None, options, false, &query)?;
        parse_json_response(resp)
    }

    pub fn get_model(&self, model: &str) -> Result<Model, Error> {
        self.get_model_with(model, &RequestOptions::default())
    }

    pub fn get_model_with(&self, model: &str, options: &RequestOptions) -> Result<Model, Error> {
        if model.trim().is_empty() {
            return Err(Error::InvalidRequest("model is empty".into()));
        }
        let path = format!("/models/{}", encode_path_segment(&normalize_model(model)));
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    // ======================== Files ========================

    pub fn upload_file(&self, request: &UploadFileRequest) -> Result<File, Error> {
        self.upload_file_with(request, &RequestOptions::default())
    }

    pub fn upload_file_with(
        &self,
        request: &UploadFileRequest,
        options: &RequestOptions,
    ) -> Result<File, Error> {
        let file = request
            .file
            .as_ref()
            .ok_or_else(|| Error::InvalidRequest("upload file requires file".into()))?;
        let (file_name, data) = file.read()?;
        let mime_type = request
            .mime_type
            .clone()
            .unwrap_or_else(|| guess_mime_type(&file_name).to_string());
        let display_name = request
            .display_name
            .clone()
            .unwrap_or_else(|| file_name.clone());
        let boundary = format!("gemini-rust-{}", next_request_id());
        let body =
            build_file_upload_multipart(&file_name, &data, &mime_type, &display_name, &boundary);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let resp = self.execute_upload(
            "POST",
            "/files",
            Some(&body),
            Some(&content_type),
            options,
            false,
            &[("uploadType".to_string(), "multipart".to_string())],
        )?;
        let value: Value = parse_json_response(resp)?;
        if let Some(file) = value.get("file") {
            Ok(serde_json::from_value(file.clone())?)
        } else {
            Ok(serde_json::from_value(value)?)
        }
    }

    pub fn get_file(&self, name: &str) -> Result<File, Error> {
        self.get_file_with(name, &RequestOptions::default())
    }

    /// 使用 resumable upload 协议上传文件（适合大文件，可分片续传）。
    pub fn upload_file_resumable(&self, request: &UploadFileRequest) -> Result<File, Error> {
        self.upload_file_resumable_with(request, &RequestOptions::default())
    }

    /// 使用 resumable upload 协议上传文件，支持自定义请求选项与分片大小。
    pub fn upload_file_resumable_with(
        &self,
        request: &UploadFileRequest,
        options: &RequestOptions,
    ) -> Result<File, Error> {
        let file = request
            .file
            .as_ref()
            .ok_or_else(|| Error::InvalidRequest("upload file requires file".into()))?;
        let (file_name, data) = file.read()?;
        let mime_type = request
            .mime_type
            .clone()
            .unwrap_or_else(|| guess_mime_type(&file_name).to_string());
        let display_name = request
            .display_name
            .clone()
            .unwrap_or_else(|| file_name.clone());
        let total = data.len();
        // Gemini 要求分片大小为 256 KiB 的整数倍（最后一片除外）。
        let chunk_size = request
            .chunk_size
            .unwrap_or(DEFAULT_RESUMABLE_CHUNK_SIZE)
            .max(256 * 1024);
        let chunk_size = chunk_size / (256 * 1024) * (256 * 1024);

        let metadata = serde_json::json!({
            "file": {
                "displayName": display_name
            }
        });
        let body = serde_json::to_vec(&metadata)?;
        let mut start_options = options.clone();
        start_options.headers.insert(
            "X-Goog-Upload-Protocol".to_string(),
            "resumable".to_string(),
        );
        start_options
            .headers
            .insert("X-Goog-Upload-Command".to_string(), "start".to_string());
        start_options.headers.insert(
            "X-Goog-Upload-Header-Content-Type".to_string(),
            mime_type.clone(),
        );
        start_options.headers.insert(
            "X-Goog-Upload-Header-Content-Length".to_string(),
            total.to_string(),
        );
        let resp = self.execute_upload(
            "POST",
            "/files",
            Some(&body),
            Some("application/json"),
            &start_options,
            false,
            &[("uploadType".to_string(), "resumable".to_string())],
        )?;
        let upload_url = resp
            .header("X-Goog-Upload-URL")
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .ok_or_else(|| {
                Error::InvalidRequest("resumable upload response is missing X-Goog-Upload-URL".into())
            })?;

        let mut offset = 0usize;
        loop {
            let end = (offset + chunk_size).min(total);
            let is_final = end >= total;
            let command = if is_final {
                "upload, finalize"
            } else {
                "upload"
            };
            let mut chunk_options = RequestOptions {
                headers: options.headers.clone(),
                query: options.query.clone(),
            };
            chunk_options
                .headers
                .insert("X-Goog-Upload-Offset".to_string(), offset.to_string());
            chunk_options
                .headers
                .insert("X-Goog-Upload-Command".to_string(), command.to_string());
            let resp = self.execute_url(
                "PUT",
                &upload_url,
                Some(&data[offset..end]),
                Some(&mime_type),
                &chunk_options,
                false,
            )?;
            let status = resp.status();
            if status == 308 {
                // 续传：按服务端已接收字节数推进，避免原地打转。
                let received = resp
                    .header("X-Goog-Upload-Size-Received")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(end);
                if received <= offset && !(is_final && offset >= total) {
                    return Err(Error::InvalidRequest(format!(
                        "resumable upload made no progress at offset {offset}"
                    )));
                }
                if received > total {
                    return Err(Error::InvalidRequest(format!(
                        "resumable upload received {received} > total {total}"
                    )));
                }
                offset = received;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(Error::InvalidRequest(format!(
                    "unexpected resumable upload status: {status}"
                )));
            }
            let value: Value = parse_json_response(resp)?;
            return if let Some(file) = value.get("file") {
                Ok(serde_json::from_value(file.clone())?)
            } else {
                Ok(serde_json::from_value(value)?)
            };
        }
    }

    pub fn get_file_with(&self, name: &str, options: &RequestOptions) -> Result<File, Error> {
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest("file name is empty".into()));
        }
        let path = format!(
            "/files/{}",
            encode_path_segment(&normalize_resource(name, "files/"))
        );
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
        if let Some(page_size) = request.page_size {
            query.push(("pageSize".to_string(), page_size.to_string()));
        }
        if let Some(page_token) = &request.page_token {
            query.push(("pageToken".to_string(), page_token.clone()));
        }
        let resp = self.execute("GET", "/files", None, None, options, false, &query)?;
        parse_json_response(resp)
    }

    pub fn delete_file(&self, name: &str) -> Result<(), Error> {
        self.delete_file_with(name, &RequestOptions::default())
    }

    pub fn delete_file_with(&self, name: &str, options: &RequestOptions) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest("file name is empty".into()));
        }
        let path = format!(
            "/files/{}",
            encode_path_segment(&normalize_resource(name, "files/"))
        );
        let resp = self.execute("DELETE", &path, None, None, options, false, &[])?;
        drop(resp);
        Ok(())
    }

    // ======================== Cached Contents ========================

    pub fn create_cached_content(
        &self,
        request: &CreateCachedContentRequest,
    ) -> Result<CachedContent, Error> {
        self.create_cached_content_with(request, &RequestOptions::default())
    }

    pub fn create_cached_content_with(
        &self,
        request: &CreateCachedContentRequest,
        options: &RequestOptions,
    ) -> Result<CachedContent, Error> {
        self.post_json("/cachedContents", request, options)
    }

    pub fn get_cached_content(&self, name: &str) -> Result<CachedContent, Error> {
        self.get_cached_content_with(name, &RequestOptions::default())
    }

    pub fn get_cached_content_with(
        &self,
        name: &str,
        options: &RequestOptions,
    ) -> Result<CachedContent, Error> {
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest("cached content name is empty".into()));
        }
        let path = format!(
            "/cachedContents/{}",
            encode_path_segment(&normalize_resource(name, "cachedContents/"))
        );
        let resp = self.execute("GET", &path, None, None, options, false, &[])?;
        parse_json_response(resp)
    }

    pub fn list_cached_contents(
        &self,
        request: &ListCachedContentsRequest,
    ) -> Result<ListCachedContentsResponse, Error> {
        self.list_cached_contents_with(request, &RequestOptions::default())
    }

    pub fn list_cached_contents_with(
        &self,
        request: &ListCachedContentsRequest,
        options: &RequestOptions,
    ) -> Result<ListCachedContentsResponse, Error> {
        let mut query = Vec::new();
        if let Some(page_size) = request.page_size {
            query.push(("pageSize".to_string(), page_size.to_string()));
        }
        if let Some(page_token) = &request.page_token {
            query.push(("pageToken".to_string(), page_token.clone()));
        }
        let resp = self.execute("GET", "/cachedContents", None, None, options, false, &query)?;
        parse_json_response(resp)
    }

    pub fn delete_cached_content(&self, name: &str) -> Result<(), Error> {
        self.delete_cached_content_with(name, &RequestOptions::default())
    }

    pub fn delete_cached_content_with(
        &self,
        name: &str,
        options: &RequestOptions,
    ) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest("cached content name is empty".into()));
        }
        let path = format!(
            "/cachedContents/{}",
            encode_path_segment(&normalize_resource(name, "cachedContents/"))
        );
        let resp = self.execute("DELETE", &path, None, None, options, false, &[])?;
        drop(resp);
        Ok(())
    }

    pub fn update_cached_content(
        &self,
        name: &str,
        request: &UpdateCachedContentRequest,
    ) -> Result<CachedContent, Error> {
        self.update_cached_content_with(name, request, &RequestOptions::default())
    }

    pub fn update_cached_content_with(
        &self,
        name: &str,
        request: &UpdateCachedContentRequest,
        options: &RequestOptions,
    ) -> Result<CachedContent, Error> {
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest("cached content name is empty".into()));
        }
        let path = format!(
            "/cachedContents/{}",
            encode_path_segment(&normalize_resource(name, "cachedContents/"))
        );
        let mut query = Vec::new();
        if request.ttl.is_some() {
            query.push(("updateMask".to_string(), "ttl".to_string()));
        } else if request.expire_time.is_some() {
            query.push(("updateMask".to_string(), "expireTime".to_string()));
        }
        let bytes = serde_json::to_vec(request)?;
        let resp = self.execute(
            "PATCH",
            &path,
            Some(&bytes),
            Some("application/json"),
            options,
            false,
            &query,
        )?;
        parse_json_response(resp)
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
        self.execute_inner(
            &self.config.base_url,
            method,
            path,
            body,
            content_type,
            options,
            stream,
            extra_query,
        )
    }

    fn execute_upload(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        content_type: Option<&str>,
        options: &RequestOptions,
        stream: bool,
        extra_query: &[(String, String)],
    ) -> Result<ureq::Response, Error> {
        self.execute_inner(
            &self.config.upload_base_url,
            method,
            path,
            body,
            content_type,
            options,
            stream,
            extra_query,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_inner(
        &self,
        base_url: &str,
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
        let url = self.build_url(base_url, path, options, extra_query);
        self.execute_url(method, &url, body, content_type, options, stream)
    }

    fn execute_url(
        &self,
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        content_type: Option<&str>,
        options: &RequestOptions,
        stream: bool,
    ) -> Result<ureq::Response, Error> {
        let mut attempt = 0usize;
        loop {
            let generated_request_id = next_request_id();
            let mut request = self.agent.request(method, url);

            request = request.set(CLIENT_REQUEST_HEADER, &generated_request_id);
            if !self.config.api_key_query {
                request = request.set("x-goog-api-key", &self.config.api_key);
            }
            if let Some(user_project) = &self.config.user_project {
                if !options
                    .headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("x-goog-user-project"))
                {
                    request = request.set("x-goog-user-project", user_project);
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
        base_url: &str,
        path: &str,
        options: &RequestOptions,
        extra_query: &[(String, String)],
    ) -> String {
        let mut url = format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );
        let mut pairs: Vec<(String, String)> = options.query.clone();
        pairs.extend_from_slice(extra_query);
        if self.config.api_key_query {
            pairs.push(("key".to_string(), self.config.api_key.clone()));
        }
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

fn normalize_model(model: &str) -> String {
    let model = model.trim();
    model.strip_prefix("models/").unwrap_or(model).to_string()
}

fn normalize_resource<'a>(name: &'a str, prefix: &str) -> &'a str {
    let name = name.trim();
    name.strip_prefix(prefix).unwrap_or(name)
}

fn parse_json_response<T: DeserializeOwned>(response: ureq::Response) -> Result<T, Error> {
    let bytes = read_response_bytes(response)?;
    serde_json::from_slice(&bytes).map_err(Error::Json)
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
    let body = read_response_bytes(response)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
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
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.subsec_nanos() as u64)
        .unwrap_or(0)
        .wrapping_add(
            REQUEST_COUNTER
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15),
        );
    let jitter = 75 + (seed % 26);
    Duration::from_millis(capped * jitter / 100)
}

fn next_request_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let counter = REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("gemini-rust-{:x}-{:x}", now, counter)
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

fn guess_mime_type(file_name: &str) -> &'static str {
    let lower = file_name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "jsonl" => "application/jsonl",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

fn escape_filename(name: &str) -> String {
    name.replace('"', "\\\"")
}

fn build_file_upload_multipart(
    file_name: &str,
    data: &[u8],
    mime_type: &str,
    display_name: &str,
    boundary: &str,
) -> Vec<u8> {
    let mut body = Vec::new();

    let metadata = serde_json::json!({
        "file": {
            "displayName": display_name
        }
    })
    .to_string();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"metadata\"\r\n");
    body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
    body.extend_from_slice(metadata.as_bytes());
    body.extend_from_slice(b"\r\n");

    let safe_name = escape_filename(file_name);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(format!("Content-Type: {mime_type}\r\n\r\n").as_bytes());
    body.extend_from_slice(data);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}
