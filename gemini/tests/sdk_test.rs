use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use gemini::{
    BatchEmbedContentsRequest, Client, ClientConfig, Content, CountTokensRequest,
    CreateCachedContentRequest, EmbedContentRequest, Error, FunctionCallingConfig,
    FunctionDeclaration, GenerateContentRequest, GenerateContentStream, GenerationConfig,
    ListFilesRequest, ListModelsRequest, McpServer, Part, SafetySetting, ThinkingConfig, Tool,
    ToolConfig, UploadFileRequest,
};
use serde_json::json;

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_http_request(stream: &mut TcpStream) -> (String, String) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        let n = match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&buf[..pos]).to_string();
            let content_len = headers
                .lines()
                .find_map(|line| {
                    let lower = line.to_ascii_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while buf.len() < pos + 4 + content_len {
                let n = match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) => break,
                };
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = String::from_utf8_lossy(&buf[pos + 4..]).to_string();
            return (headers, body);
        }
    }
    (String::new(), String::new())
}

fn spawn_server(
    responses: Vec<(u16, &'static str, String)>,
) -> (String, mpsc::Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for (status, content_type, body) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_http_request(&mut stream);
            tx.send(req).ok();
            let status_line = match status {
                200 => "200 OK",
                400 => "400 Bad Request",
                429 => "429 Too Many Requests",
                500 => "500 Internal Server Error",
                _ => "500 Internal Server Error",
            };
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nx-request-id: req_test\r\nRetry-After: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.as_bytes().len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });
    (format!("http://{addr}/v1beta"), rx)
}

fn spawn_upload_server(
    responses: Vec<(u16, Vec<(String, String)>, String)>,
) -> (String, mpsc::Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for (status, headers, body) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_http_request(&mut stream);
            tx.send(req).ok();
            let status_line = match status {
                200 => "200 OK",
                308 => "308 Resume Incomplete",
                400 => "400 Bad Request",
                429 => "429 Too Many Requests",
                500 => "500 Internal Server Error",
                _ => "500 Internal Server Error",
            };
            let mut resp = format!(
                "HTTP/1.1 {status_line}\r\nx-request-id: req_test\r\nContent-Length: {}\r\nConnection: close\r\n",
                body.as_bytes().len()
            );
            for (key, value) in headers {
                resp.push_str(&format!(
                    "{key}: {}\r\n",
                    value.replace("{BASE}", &format!("http://{addr}"))
                ));
            }
            resp.push_str("\r\n");
            resp.push_str(&body);
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });
    (format!("http://{addr}/v1beta"), rx)
}

fn client_for(base_url: &str, retry_times: usize) -> Client {
    let upload_base = base_url.replace("/v1beta", "/upload/v1beta");
    Client::with_config(
        ClientConfig::new("test-key")
            .with_base_url(base_url)
            .with_upload_base_url(upload_base)
            .with_retry_times(retry_times)
            .with_timeout(Duration::from_secs(5)),
    )
}

const GENERATE_RESPONSE: &str = r#"{
  "candidates": [
    {
      "index": 0,
      "content": {
        "role": "model",
        "parts": [
          { "thought": true, "text": "思考中" },
          { "text": "答案是 42" },
          { "functionCall": { "name": "get_weather", "args": { "city": "北京" } } }
        ]
      },
      "finishReason": "STOP",
      "safetyRatings": [
        { "category": "HARM_CATEGORY_HATE_SPEECH", "probability": "NEGLIGIBLE" }
      ]
    }
  ],
  "usageMetadata": {
    "promptTokenCount": 3,
    "candidatesTokenCount": 5,
    "thoughtsTokenCount": 2,
    "totalTokenCount": 10
  },
  "modelVersion": "gemini-2.5-flash",
  "responseId": "resp_1"
}"#;

#[test]
fn generate_content_request_serialization() {
    let tool_fn = Tool::function(
        FunctionDeclaration::new(
            "get_weather",
            json!({"type": "object", "properties": {"city": {"type": "string"}}}),
        )
        .with_description("查询天气"),
    );
    let mcp_tool = Tool::mcp_server(
        McpServer::new("deepwiki", "https://mcp.deepwiki.com/mcp").header("X-Test", "1"),
    );
    let req = GenerateContentRequest::new()
        .system_instruction("系统提示")
        .user("你好")
        .model("你好呀")
        .tools(vec![tool_fn, Tool::google_search(), mcp_tool])
        .tool_config(ToolConfig {
            function_calling_config: Some(
                FunctionCallingConfig::new("ANY").allowed(vec!["get_weather"]),
            ),
            ..Default::default()
        })
        .safety_settings(vec![SafetySetting {
            category: "HARM_CATEGORY_HATE_SPEECH".into(),
            threshold: "BLOCK_ONLY_HIGH".into(),
            ..Default::default()
        }])
        .generation_config(
            GenerationConfig::new()
                .temperature(0.5)
                .max_output_tokens(256)
                .response_mime_type("application/json")
                .thinking_config(ThinkingConfig::budget(1024)),
        );

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["systemInstruction"]["parts"][0]["text"], "系统提示");
    assert_eq!(value["contents"][0]["role"], "user");
    assert_eq!(value["contents"][1]["role"], "model");
    assert_eq!(
        value["tools"][0]["functionDeclarations"][0]["name"],
        "get_weather"
    );
    assert_eq!(value["tools"][1]["googleSearch"], json!({}));
    assert_eq!(value["tools"][2]["mcpServers"][0]["name"], "deepwiki");
    assert_eq!(
        value["tools"][2]["mcpServers"][0]["streamableHttpTransport"]["url"],
        "https://mcp.deepwiki.com/mcp"
    );
    assert_eq!(
        value["tools"][2]["mcpServers"][0]["streamableHttpTransport"]["headers"]["X-Test"],
        "1"
    );
    assert_eq!(value["toolConfig"]["functionCallingConfig"]["mode"], "ANY");
    assert_eq!(
        value["toolConfig"]["functionCallingConfig"]["allowedFunctionNames"][0],
        "get_weather"
    );
    assert_eq!(value["generationConfig"]["temperature"], 0.5);
    assert_eq!(value["generationConfig"]["maxOutputTokens"], 256);
    assert_eq!(
        value["generationConfig"]["responseMimeType"],
        "application/json"
    );
    assert_eq!(
        value["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        1024
    );
    assert_eq!(
        value["safetySettings"][0]["category"],
        "HARM_CATEGORY_HATE_SPEECH"
    );
}

#[test]
fn generate_content_mock_success() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        GENERATE_RESPONSE.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = GenerateContentRequest::new().user("你好");
    let resp = client
        .generate_content("models/gemini-2.5-flash", &req)
        .unwrap();
    assert_eq!(resp.text(), "答案是 42");
    assert_eq!(resp.thoughts(), "思考中");
    assert_eq!(resp.function_calls().len(), 1);
    assert_eq!(resp.function_calls()[0].name, "get_weather");
    assert_eq!(resp.model_version.as_deref(), Some("gemini-2.5-flash"));
    assert_eq!(resp.usage_metadata.as_ref().unwrap().total_token_count, 10);

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1beta/models/gemini-2.5-flash:generateContent HTTP/1.1"));
    assert!(headers.contains("x-goog-api-key: test-key"));
    assert!(!headers.contains("key=test-key"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["contents"][0]["parts"][0]["text"], "你好");
}

#[test]
fn api_key_query_auth_mock() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        GENERATE_RESPONSE.to_string(),
    )]);
    let upload_base = base_url.replace("/v1beta", "/upload/v1beta");
    let client = Client::with_config(
        ClientConfig::new("test-key")
            .with_base_url(&base_url)
            .with_upload_base_url(upload_base)
            .with_api_key_query(true)
            .with_retry_times(0),
    );
    let req = GenerateContentRequest::new().user("你好");
    let _ = client.generate_content("gemini-2.5-flash", &req).unwrap();
    let (headers, _) = rx.recv().unwrap();
    assert!(headers
        .starts_with("POST /v1beta/models/gemini-2.5-flash:generateContent?key=test-key HTTP/1.1"));
    assert!(!headers.contains("x-goog-api-key"));
}

#[test]
fn generate_content_mock_api_error() {
    let (base_url, _rx) = spawn_server(vec![(
        400,
        "application/json",
        r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = GenerateContentRequest::new().user("你好");
    let err = client
        .generate_content("gemini-2.5-flash", &req)
        .unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.http_status, 400);
            assert_eq!(api.code.as_deref(), Some("400"));
            assert_eq!(api.status, "INVALID_ARGUMENT");
            assert!(api.message.contains("API key not valid"));
            assert_eq!(api.request_id, "req_test");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn generate_content_retries_429() {
    let (base_url, rx) = spawn_server(vec![
        (
            429,
            "application/json",
            r#"{"error":{"code":429,"message":"quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#
                .to_string(),
        ),
        (200, "application/json", GENERATE_RESPONSE.to_string()),
    ]);
    let client = client_for(&base_url, 1);
    let req = GenerateContentRequest::new().user("你好");
    let resp = client.generate_content("gemini-2.5-flash", &req).unwrap();
    assert_eq!(resp.text(), "答案是 42");
    let _ = rx.recv().unwrap();
    let _ = rx.recv().unwrap();
}

#[test]
fn stream_generate_content_mock() {
    let stream_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"你\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"好\"}]}}],\"usageMetadata\":{\"promptTokenCount\":1,\"candidatesTokenCount\":2,\"totalTokenCount\":3}}\n\n"
    );
    let (base_url, rx) = spawn_server(vec![(200, "text/event-stream", stream_body.to_string())]);
    let client = client_for(&base_url, 0);
    let req = GenerateContentRequest::new().user("你好");
    let mut stream = client
        .stream_generate_content("gemini-2.5-flash", &req)
        .unwrap();
    let mut text = String::new();
    let mut total = 0;
    while let Some(chunk) = stream.recv().unwrap() {
        text.push_str(&chunk.text());
        if let Some(usage) = &chunk.usage_metadata {
            total = usage.total_token_count;
        }
    }
    assert_eq!(text, "你好");
    assert_eq!(total, 3);
    assert!(stream.is_finished());

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with(
        "POST /v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse HTTP/1.1"
    ));
    assert!(headers.contains("Accept: text/event-stream"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["contents"][0]["parts"][0]["text"], "你好");
}

#[test]
fn stream_from_reader_handles_error() {
    let body = "data: {\"error\":{\"code\":500,\"message\":\"boom\",\"status\":\"INTERNAL\"}}\n\n";
    let mut stream = GenerateContentStream::from_reader(Cursor::new(body.as_bytes().to_vec()));
    match stream.recv().unwrap_err() {
        Error::Api(api) => {
            assert_eq!(api.code.as_deref(), Some("500"));
            assert_eq!(api.status, "INTERNAL");
            assert_eq!(api.message, "boom");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn count_tokens_mock() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        r#"{"totalTokens":3,"promptTokensDetails":[{"modality":"TEXT","tokenCount":3}]}"#
            .to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = CountTokensRequest::new().user("你好");
    let resp = client.count_tokens("gemini-2.5-flash", &req).unwrap();
    assert_eq!(resp.total_tokens, 3);
    assert_eq!(resp.prompt_tokens_details[0].token_count, Some(3));
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1beta/models/gemini-2.5-flash:countTokens HTTP/1.1"));
}

#[test]
fn embeddings_mock() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"embedding":{"values":[0.1,0.2,0.3]},"usageMetadata":{"promptTokenCount":1,"totalTokenCount":1},"modelVersion":"text-embedding-004"}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"embeddings":[{"values":[0.1]},{"values":[0.2]}]}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let req = EmbedContentRequest::new(Content::text("你好"))
        .task_type("RETRIEVAL_QUERY")
        .output_dimensionality(3);
    let resp = client.embed_content("text-embedding-004", &req).unwrap();
    assert_eq!(resp.embedding.values, vec![0.1, 0.2, 0.3]);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1beta/models/text-embedding-004:embedContent HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["content"]["parts"][0]["text"], "你好");
    assert_eq!(sent["taskType"], "RETRIEVAL_QUERY");
    assert_eq!(sent["outputDimensionality"], 3);

    let batch = BatchEmbedContentsRequest::new(vec![
        EmbedContentRequest::text("a").model("models/text-embedding-004"),
        EmbedContentRequest::text("b").model("models/text-embedding-004"),
    ]);
    let resp = client
        .batch_embed_contents("text-embedding-004", &batch)
        .unwrap();
    assert_eq!(resp.embeddings.len(), 2);
    let (headers, body) = rx.recv().unwrap();
    assert!(
        headers.starts_with("POST /v1beta/models/text-embedding-004:batchEmbedContents HTTP/1.1")
    );
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["requests"].as_array().unwrap().len(), 2);
}

#[test]
fn models_mock() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"models":[{"name":"models/gemini-2.5-flash","displayName":"Gemini 2.5 Flash","supportedGenerationMethods":["generateContent","countTokens"],"inputTokenLimit":1048576,"outputTokenLimit":65536}],"nextPageToken":"tok"}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"name":"models/gemini-2.5-flash","displayName":"Gemini 2.5 Flash","inputTokenLimit":1048576}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let list = client
        .list_models(&ListModelsRequest {
            page_size: Some(10),
            page_token: None,
        })
        .unwrap();
    assert_eq!(list.models[0].name, "models/gemini-2.5-flash");
    assert_eq!(list.next_page_token.as_deref(), Some("tok"));
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/models?pageSize=10 HTTP/1.1"));

    let model = client.get_model("models/gemini-2.5-flash").unwrap();
    assert_eq!(model.display_name.as_deref(), Some("Gemini 2.5 Flash"));
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/models/gemini-2.5-flash HTTP/1.1"));
}

#[test]
fn resumable_upload_mock() {
    let file_json = r#"{"file":{"name":"files/big","displayName":"big.bin","mimeType":"application/octet-stream","sizeBytes":"300000","state":"ACTIVE"}}"#;
    let (base_url, rx) = spawn_upload_server(vec![
        (
            200,
            vec![(
                "X-Goog-Upload-URL".to_string(),
                "{BASE}/upload/session/abc".to_string(),
            )],
            "{}".to_string(),
        ),
        (
            308,
            vec![(
                "X-Goog-Upload-Size-Received".to_string(),
                "262144".to_string(),
            )],
            String::new(),
        ),
        (200, vec![], file_json.to_string()),
    ]);
    let client = client_for(&base_url, 0);
    let data = vec![b'a'; 300_000];
    let req = UploadFileRequest::bytes("big.bin", data)
        .display_name("大文件")
        .chunk_size(256 * 1024);
    let file = client.upload_file_resumable(&req).unwrap();
    assert_eq!(file.name, "files/big");

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /upload/v1beta/files?uploadType=resumable HTTP/1.1"));
    assert!(headers.contains("X-Goog-Upload-Protocol: resumable"));
    assert!(headers.contains("X-Goog-Upload-Command: start"));
    assert!(headers.contains("X-Goog-Upload-Header-Content-Length: 300000"));
    assert!(headers.contains("X-Goog-Upload-Header-Content-Type: application/octet-stream"));
    assert!(body.contains("\"displayName\":\"大文件\""));

    // 第一片：256 KiB，非 finalize。
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("PUT /upload/session/abc HTTP/1.1"));
    assert!(headers.contains("X-Goog-Upload-Offset: 0"));
    assert!(headers.contains("X-Goog-Upload-Command: upload"));
    assert!(!headers.to_ascii_lowercase().contains("upload, finalize"));
    assert_eq!(body.len(), 262_144);

    // 第二片：剩余 37856 字节，finalize。
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("PUT /upload/session/abc HTTP/1.1"));
    assert!(headers.contains("X-Goog-Upload-Offset: 262144"));
    assert!(headers.contains("X-Goog-Upload-Command: upload, finalize"));
    assert_eq!(body.len(), 300_000 - 262_144);
}

#[test]
fn files_mock() {
    let file_json = r#"{"file":{"name":"files/abc","displayName":"a.txt","mimeType":"text/plain","sizeBytes":"5","uri":"https://generativelanguage.googleapis.com/v1beta/files/abc","state":"ACTIVE"}}"#;
    let (base_url, rx) = spawn_server(vec![
        (200, "application/json", file_json.to_string()),
        (
            200,
            "application/json",
            r#"{"name":"files/abc","displayName":"a.txt","mimeType":"text/plain","state":"ACTIVE"}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"files":[{"name":"files/abc","displayName":"a.txt"}],"nextPageToken":"tok"}"#.to_string(),
        ),
        (200, "application/json", "{}".to_string()),
    ]);
    let client = client_for(&base_url, 0);
    let upload = UploadFileRequest::bytes("a.txt", b"hello".to_vec()).display_name("示例文本");
    let file = client.upload_file(&upload).unwrap();
    assert_eq!(file.name, "files/abc");
    assert_eq!(file.mime_type.as_deref(), Some("text/plain"));

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /upload/v1beta/files?uploadType=multipart HTTP/1.1"));
    assert!(headers.contains("Content-Type: multipart/form-data; boundary=gemini-rust-"));
    assert!(body.contains("name=\"metadata\""));
    assert!(body.contains("\"displayName\":\"示例文本\""));
    assert!(body.contains("name=\"file\"; filename=\"a.txt\""));
    assert!(body.contains("Content-Type: text/plain"));
    assert!(body.contains("hello"));

    let fetched = client.get_file("files/abc").unwrap();
    assert_eq!(fetched.name, "files/abc");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/files/abc HTTP/1.1"));

    let list = client
        .list_files(&ListFilesRequest {
            page_size: Some(5),
            page_token: Some("tok".into()),
        })
        .unwrap();
    assert_eq!(list.files.len(), 1);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/files?pageSize=5&pageToken=tok HTTP/1.1"));

    client.delete_file("files/abc").unwrap();
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("DELETE /v1beta/files/abc HTTP/1.1"));
}

#[test]
fn cached_contents_mock() {
    let cached_json = r#"{"name":"cachedContents/abc","model":"models/gemini-2.5-flash","displayName":"测试缓存","ttl":"3600s","createTime":"2025-01-01T00:00:00Z"}"#;
    let (base_url, rx) = spawn_server(vec![
        (200, "application/json", cached_json.to_string()),
        (200, "application/json", cached_json.to_string()),
        (
            200,
            "application/json",
            r#"{"cachedContents":[{"name":"cachedContents/abc","model":"models/gemini-2.5-flash"}],"nextPageToken":"tok"}"#.to_string(),
        ),
        (200, "application/json", cached_json.to_string()),
        (200, "application/json", "{}".to_string()),
    ]);
    let client = client_for(&base_url, 0);
    let req = CreateCachedContentRequest::new(
        "models/gemini-2.5-flash",
        vec![Content::user_text("缓存内容")],
    )
    .ttl("3600s")
    .display_name("测试缓存");
    let created = client.create_cached_content(&req).unwrap();
    assert_eq!(created.name, "cachedContents/abc");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1beta/cachedContents HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["model"], "models/gemini-2.5-flash");
    assert_eq!(sent["ttl"], "3600s");

    let got = client.get_cached_content("cachedContents/abc").unwrap();
    assert_eq!(got.name, "cachedContents/abc");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/cachedContents/abc HTTP/1.1"));

    let list = client.list_cached_contents(&Default::default()).unwrap();
    assert_eq!(list.cached_contents.len(), 1);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1beta/cachedContents HTTP/1.1"));

    let updated = client
        .update_cached_content(
            "cachedContents/abc",
            &gemini::UpdateCachedContentRequest {
                ttl: Some("7200s".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.name, "cachedContents/abc");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("PATCH /v1beta/cachedContents/abc?updateMask=ttl HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["ttl"], "7200s");

    client.delete_cached_content("cachedContents/abc").unwrap();
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("DELETE /v1beta/cachedContents/abc HTTP/1.1"));
}

#[test]
fn inline_data_and_mcp_helpers() {
    let part = Part::inline_data_bytes("image/png", &[1, 2, 3]);
    let value = serde_json::to_value(&part).unwrap();
    assert_eq!(value["inlineData"]["mimeType"], "image/png");
    assert_eq!(value["inlineData"]["data"], "AQID");

    let content = Content::user_parts(vec![
        Part::text("看图"),
        Part::inline_data("image/png", "AQID"),
    ]);
    let value = serde_json::to_value(&content).unwrap();
    assert_eq!(value["role"], "user");
    assert_eq!(value["parts"][1]["inlineData"]["data"], "AQID");

    let req = GenerateContentRequest::new().user("hi");
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["contents"][0]["role"], "user");
}
