use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use base64::Engine;
use serde_json::json;
use volcengine::utils::chat::ChatMessageContentPart;
use volcengine::files::{UploadFileRequest, PURPOSE_USER_DATA};
use volcengine::images::ImagesStreamResponse;
use volcengine::multimodal_embeddings::{MultiModalEmbeddingRequest, MultimodalEmbeddingInput};
use volcengine::{
    ChatCompletionRequest, ChatCompletionStream, Client, ClientConfig, EmbeddingRequest,
    EmbeddingResponse, Error, FunctionDefinition, GenerateImagesRequest, McpRequireApproval,
    McpTool, McpToolApprovalFilter, McpToolChoice, MessageContent, RequestOptions, ResponsesInput,
    ResponsesInputItem, ResponsesRequest, ResponsesStream, Thinking, Tool, ToolChoice,
};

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
                other => {
                    // 测试服务器仅需少量状态码，使用通用显示。
                    let _ = other;
                    "500 Internal Server Error"
                }
            };
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nRetry-After: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.as_bytes().len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });
    (format!("http://{addr}/api/v3"), rx)
}

fn client_for(base_url: &str, retry_times: usize) -> Client {
    Client::with_config(
        ClientConfig::new("test-key")
            .with_base_url(base_url)
            .with_retry_times(retry_times)
            .with_timeout(Duration::from_secs(5)),
    )
}

const CHAT_RESPONSE: &str = r#"{
  "id": "chatcmpl-1",
  "object": "chat.completion",
  "created": 1700000000,
  "model": "test-model",
  "choices": [
    {
      "index": 0,
      "message": { "role": "assistant", "content": "你好", "reasoning_content": "思考中" },
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 3,
    "completion_tokens": 5,
    "total_tokens": 8,
    "prompt_tokens_details": { "cached_tokens": 1 },
    "completion_tokens_details": { "reasoning_tokens": 2 }
  }
}"#;

#[test]
fn chat_request_serialization() {
    let tool = Tool::function(
        FunctionDefinition::new(
            "get_weather",
            json!({"type": "object", "properties": {"city": {"type": "string"}}}),
        )
        .with_description("查询天气"),
    );
    let req = ChatCompletionRequest::new("test-model")
        .system("系统提示")
        .user(MessageContent::Parts(vec![
            ChatMessageContentPart::text("看图"),
            ChatMessageContentPart::image_url("https://example.com/a.png"),
        ]))
        .tools(vec![tool])
        .tool_choice(ToolChoice::auto())
        .thinking(Thinking::enabled())
        .temperature(0.5)
        .max_tokens(128)
        .stop("END");

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["model"], "test-model");
    assert_eq!(value["thinking"]["type"], "enabled");
    assert_eq!(value["tool_choice"], "auto");
    assert_eq!(value["tools"][0]["function"]["name"], "get_weather");
    assert_eq!(value["messages"][1]["content"][1]["type"], "image_url");
    assert_eq!(value["stop"][0], "END");
    assert!(value.get("top_p").is_none());
    assert!(value.get("stream").is_none());
}

#[test]
fn chat_completion_mock_success() {
    let (base_url, rx) = spawn_server(vec![(200, "application/json", CHAT_RESPONSE.to_string())]);
    let client = client_for(&base_url, 0);
    let req = ChatCompletionRequest::new("test-model").user("你好");
    let resp = client.create_chat_completion(&req).unwrap();
    assert_eq!(resp.id, "chatcmpl-1");
    assert_eq!(resp.first_text(), Some("你好"));
    assert_eq!(
        resp.choices[0].message.reasoning_content.as_deref(),
        Some("思考中")
    );
    assert_eq!(resp.usage.total_tokens, 8);
    assert_eq!(resp.usage.prompt_tokens_details.cached_tokens, 1);

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/chat/completions HTTP/1.1"));
    assert!(headers.contains("Authorization: Bearer test-key"));
    assert!(headers.contains("X-Client-Request-Id: ark-rust-"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["model"], "test-model");
    assert!(sent.get("stream").is_none());
}

#[test]
fn chat_completion_mock_api_error() {
    let (base_url, _rx) = spawn_server(vec![(
        400,
        "application/json",
        r#"{"error":{"code":"InvalidParameter","message":"bad model","param":"model","type":"invalid_request_error"}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = ChatCompletionRequest::new("bad").user("你好");
    let err = client.create_chat_completion(&req).unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.http_status, 400);
            assert_eq!(api.code, "InvalidParameter");
            assert_eq!(api.message, "bad model");
            assert_eq!(api.param.as_deref(), Some("model"));
            assert!(!api.request_id.is_empty());
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn chat_completion_retries_429() {
    let (base_url, rx) = spawn_server(vec![
        (
            429,
            "application/json",
            r#"{"error":{"code":"RateLimit","message":"too many requests","type":"rate_limit"}}"#
                .to_string(),
        ),
        (200, "application/json", CHAT_RESPONSE.to_string()),
    ]);
    let client = client_for(&base_url, 1);
    let req = ChatCompletionRequest::new("test-model").user("你好");
    let resp = client.create_chat_completion(&req).unwrap();
    assert_eq!(resp.first_text(), Some("你好"));
    let first = rx.recv().unwrap();
    let second = rx.recv().unwrap();
    assert!(first.0.contains("X-Client-Request-Id:"));
    assert!(second.0.contains("X-Client-Request-Id:"));
}

#[test]
fn chat_completion_stream_mock() {
    let stream_body = concat!(
        "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"你\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"好\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"m\",\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":2,\"total_tokens\":3}}\n\n",
        "data: [DONE]\n\n"
    );
    let (base_url, rx) = spawn_server(vec![(200, "text/event-stream", stream_body.to_string())]);
    let client = client_for(&base_url, 0);
    let req = ChatCompletionRequest::new("test-model").user("你好");
    let mut stream = client.create_chat_completion_stream(&req).unwrap();
    let mut text = String::new();
    let mut usage = None;
    while let Some(chunk) = stream.recv().unwrap() {
        for choice in &chunk.choices {
            text.push_str(&choice.delta.content);
        }
        if chunk.usage.is_some() {
            usage = chunk.usage;
        }
    }
    assert_eq!(text, "你好");
    assert_eq!(usage.unwrap().total_tokens, 3);
    assert!(stream.is_finished());

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/chat/completions HTTP/1.1"));
    assert!(headers.contains("Accept: text/event-stream"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["stream"], true);
}

#[test]
fn chat_stream_from_reader_handles_error() {
    let body = "data: {\"error\":{\"code\":\"StreamError\",\"message\":\"boom\",\"type\":\"server_error\"}}\n\n";
    let mut stream = ChatCompletionStream::from_reader(Cursor::new(body.as_bytes().to_vec()));
    let err = stream.recv().unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.code, "StreamError");
            assert_eq!(api.message, "boom");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn embeddings_base64_decoding() {
    let bytes: Vec<u8> = [1.0f32, -2.5f32]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let json = json!({
        "id": "emb-1",
        "created": 1,
        "object": "list",
        "model": "m",
        "data": [{"object": "embedding", "index": 0, "embedding": encoded}],
        "usage": {"prompt_tokens": 2, "total_tokens": 2}
    });
    let resp: EmbeddingResponse = serde_json::from_value(json).unwrap();
    assert_eq!(resp.data[0].embedding, vec![1.0, -2.5]);
}

#[test]
fn embeddings_request_and_mock() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        r#"{"id":"e1","created":1,"object":"list","model":"m","data":[{"object":"embedding","index":0,"embedding":[0.1,0.2]}],"usage":{"prompt_tokens":2,"total_tokens":2}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = EmbeddingRequest::strings("m", vec!["你好", "世界"]).dimensions(2048);
    let resp = client.create_embeddings(&req).unwrap();
    assert_eq!(resp.data.len(), 1);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/embeddings HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input"][0], "你好");
    assert_eq!(sent["dimensions"], 2048);
}

#[test]
fn multimodal_embeddings_mock() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        r#"{"id":"me1","model":"m","created":1,"object":"list","data":{"object":"embedding","embedding":[1.0,2.0]},"usage":{"prompt_tokens":2,"total_tokens":2,"prompt_tokens_details":{"text_tokens":1,"image_tokens":1}}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = MultiModalEmbeddingRequest::new(
        "m",
        vec![
            MultimodalEmbeddingInput::text("hello"),
            MultimodalEmbeddingInput::image_url("https://example.com/a.jpg"),
        ],
    );
    let resp = client.create_multimodal_embeddings(&req).unwrap();
    assert_eq!(resp.data.embedding, vec![1.0, 2.0]);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/embeddings/multimodal HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input"][1]["type"], "image_url");
}

#[test]
fn images_mock_and_stream_parse() {
    let stream_body = concat!(
        "data: {\"type\":\"image_generation.partial_succeeded\",\"model\":\"m\",\"created\":1,\"image_index\":0,\"url\":\"https://img/1.png\",\"size\":\"1024x1024\"}\n\n",
        "data: {\"type\":\"image_generation.completed\",\"model\":\"m\",\"created\":1,\"image_index\":0,\"url\":\"https://img/2.png\",\"size\":\"1024x1024\"}\n\n",
        "data: [DONE]\n\n"
    );
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"model":"m","created":1,"data":[{"url":"https://img/a.png","size":"1024x1024"}],"usage":{"generated_images":1,"output_tokens":10,"total_tokens":10}}"#.to_string(),
        ),
        (200, "text/event-stream", stream_body.to_string()),
    ]);
    let client = client_for(&base_url, 0);
    let req = GenerateImagesRequest::new("m", "cat").size("1024x1024");
    let resp = client.generate_images(&req).unwrap();
    assert_eq!(resp.data[0].url.as_deref(), Some("https://img/a.png"));
    let (headers, _body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/images/generations HTTP/1.1"));

    let mut stream = client.generate_images_streaming(&req).unwrap();
    let mut items: Vec<ImagesStreamResponse> = Vec::new();
    while let Some(item) = stream.recv().unwrap() {
        items.push(item);
    }
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].kind, "image_generation.partial_succeeded");
    assert_eq!(items[1].url.as_deref(), Some("https://img/2.png"));
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.contains("Accept: text/event-stream"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["stream"], true);
}

#[test]
fn file_upload_multipart_and_parsing() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        r#"{"object":"file","id":"file-1","purpose":"user_data","filename":"a.txt","bytes":5,"created_at":1,"expire_at":2,"status":"active"}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = UploadFileRequest::bytes("a.txt", b"hello".to_vec(), PURPOSE_USER_DATA);
    let meta = client.upload_file(&req).unwrap();
    assert_eq!(meta.id, "file-1");
    assert_eq!(meta.status, "active");

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/files HTTP/1.1"));
    assert!(headers.contains("Content-Type: multipart/form-data; boundary=ark-rust-"));
    assert!(body.contains("name=\"file\"; filename=\"a.txt\""));
    assert!(body.contains("hello"));
    assert!(body.contains("name=\"purpose\""));
    assert!(body.contains("user_data"));
}

#[test]
fn files_list_query_and_delete() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"object":"list","data":[],"first_id":"","last_id":"","has_more":false}"#
                .to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"object":"file","id":"file-1","deleted":true}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let req = volcengine::files::ListFilesRequest {
        purpose: Some("user_data".into()),
        after: None,
        limit: Some(10),
        order: Some("desc".into()),
    };
    let list = client.list_files(&req).unwrap();
    assert!(!list.has_more);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /api/v3/files?purpose=user_data&limit=10&order=desc HTTP/1.1"));

    let deleted = client.delete_file("file-1").unwrap();
    assert!(deleted.deleted);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("DELETE /api/v3/files/file-1 HTTP/1.1"));
}

#[test]
fn responses_mock_and_stream_parse() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"resp_1","object":"response","created_at":1,"status":"completed","model":"m","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"答案"}]}],"usage":{"input_tokens":1,"output_tokens":2,"total_tokens":3}}"#.to_string(),
        ),
        (
            200,
            "text/event-stream",
            concat!(
                "event: response.output_text.delta\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"答案是\",\"sequence_number\":1}\n\n",
                "event: response.completed\n",
                "data: {\"type\":\"response.completed\",\"sequence_number\":2,\"response\":{\"id\":\"resp_2\",\"object\":\"response\",\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"答案是 42\"}]}]}}\n\n"
            )
            .to_string(),
        ),
        (
            200,
            "text/event-stream",
            concat!(
                "event: response.output_text.delta\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\n",
                "event: response.completed\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"object\":\"response\",\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"hi\"}]}]}}\n\n"
            )
            .to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let req = ResponsesRequest::new(
        "m",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("问题")]),
    );
    let resp = client.create_responses(&req).unwrap();
    assert_eq!(resp.id, "resp_1");
    assert_eq!(resp.output_text(), "答案");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/responses HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input"][0]["role"], "user");

    let mut stream = client.create_responses_stream(&req).unwrap();
    let mut deltas = String::new();
    let mut final_text = String::new();
    while let Some(event) = stream.recv().unwrap() {
        if event.is_output_text_delta() {
            deltas.push_str(event.delta.as_deref().unwrap_or(""));
        }
        if event.is_completed() {
            if let Some(resp) = &event.response {
                final_text = resp.output_text();
            }
        }
    }
    assert_eq!(deltas, "答案是");
    assert_eq!(final_text, "答案是 42");

    // 测试 ResponsesStream::from_reader
    let raw = concat!(
        "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\n",
        "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"object\":\"response\",\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"hi\"}]}]}}\n\n"
    );
    let mut from_reader = ResponsesStream::from_reader(Cursor::new(raw.as_bytes().to_vec()));
    let mut count = 0;
    while let Some(_ev) = from_reader.recv().unwrap() {
        count += 1;
    }
    assert_eq!(count, 2);
}

#[test]
fn context_content_generation_and_tokenization_mock() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"ctx-1","mode":"session","model":"m","usage":{"prompt_tokens":1,"total_tokens":1}}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"id":"task-1","status":"queued"}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"total":0,"items":[]}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"id":"t1","created":1,"model":"m","object":"list","data":[{"index":0,"object":"tokenization","total_tokens":2,"token_ids":[1,2],"offset_mapping":[[0,1],[1,2]]}]}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);

    let ctx_req = volcengine::context::CreateContextRequest::new(
        "m",
        "session",
        vec![volcengine::ChatMessage::user("hi")],
    );
    let ctx = client.create_context(&ctx_req).unwrap();
    assert_eq!(ctx.id, "ctx-1");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/context/create HTTP/1.1"));

    let task_req = volcengine::content_generation::CreateContentGenerationTaskRequest::new(
        "m",
        vec![volcengine::content_generation::CreateContentGenerationContentItem::text("hello")],
    );
    let task = client.create_content_generation_task(&task_req).unwrap();
    assert_eq!(task.id, "task-1");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/contents/generations/tasks HTTP/1.1"));

    let list_req = volcengine::content_generation::ListContentGenerationTasksRequest {
        page_num: Some(1),
        page_size: Some(10),
        filter: Some(
            volcengine::content_generation::ListContentGenerationTasksFilter {
                status: Some("succeeded".into()),
                task_ids: vec!["task-1".into(), "task-2".into()],
                model: None,
                service_tier: None,
            },
        ),
    };
    let list = client.list_content_generation_tasks(&list_req).unwrap();
    assert_eq!(list.total, 0);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with(
        "GET /api/v3/contents/generations/tasks?page_num=1&page_size=10&filter.status=succeeded&filter.task_ids=task-1&filter.task_ids=task-2 HTTP/1.1"
    ));

    let tok_req = volcengine::tokenization::TokenizationRequest::strings("m", vec!["hello"]);
    let tok = client.create_tokenization(&tok_req).unwrap();
    assert_eq!(tok.data[0].token_ids, vec![1, 2]);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/tokenization HTTP/1.1"));
}

#[test]
fn bot_chat_mock() {
    let (base_url, rx) = spawn_server(vec![(
        200,
        "application/json",
        r#"{"id":"botc1","object":"chat.completion","created":1,"model":"bot-1","choices":[{"index":0,"message":{"role":"assistant","content":"hi"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2},"bot_usage":{"prompt_tokens":"1"}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = volcengine::bot::BotChatCompletionRequest::new(
        "bot-1",
        vec![volcengine::ChatMessage::user("hello")],
    );
    let resp = client.create_bot_chat_completion(&req).unwrap();
    assert_eq!(resp.completion.first_text(), Some("hi"));
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /api/v3/bots/chat/completions HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["model"], "bot-1");
    assert_eq!(sent["bot_id"], "bot-1");
}

#[test]
fn invalid_requests_are_rejected_locally() {
    let client = Client::new("test-key");
    let mut req = ChatCompletionRequest::new("m").user("hi");
    req.stream = Some(true);
    match client.create_chat_completion(&req).unwrap_err() {
        Error::InvalidRequest(msg) => assert!(msg.contains("stream")),
        other => panic!("unexpected error: {other:?}"),
    }

    let mm = MultiModalEmbeddingRequest::new("m", vec![]);
    match client.create_multimodal_embeddings(&mm).unwrap_err() {
        Error::InvalidRequest(msg) => assert!(msg.contains("input")),
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn mcp_tool_and_approval_serialization() {
    let tool = McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp")
        .server_description("test desc")
        .allowed_tool_names(vec!["read_file", "list_dir"])
        .header("X-Test", "1")
        .require_approval_never();
    let value = serde_json::to_value(&tool).unwrap();
    assert_eq!(value["type"], "mcp");
    assert_eq!(value["server_label"], "deepwiki");
    assert_eq!(value["server_url"], "https://mcp.deepwiki.com/mcp");
    assert_eq!(value["server_description"], "test desc");
    assert_eq!(value["allowed_tools"][0], "read_file");
    assert_eq!(value["headers"]["X-Test"], "1");
    assert_eq!(value["require_approval"], "never");

    let filtered = McpTool::new("x", "https://example.com/mcp")
        .allowed_tools_filter(vec!["read_file"])
        .require_approval(McpRequireApproval::filter(
            McpToolApprovalFilter::new()
                .always(vec!["write_file"])
                .never(vec!["read_file"]),
        ));
    let value = serde_json::to_value(filtered).unwrap();
    assert_eq!(value["allowed_tools"]["tool_names"][0], "read_file");
    assert_eq!(
        value["require_approval"]["always"]["tool_names"][0],
        "write_file"
    );
    assert_eq!(
        value["require_approval"]["never"]["tool_names"][0],
        "read_file"
    );

    let item = ResponsesInputItem::mcp_approval_response_with_reason("req_1", true, "ok");
    let value = serde_json::to_value(item).unwrap();
    assert_eq!(value["type"], "mcp_approval_response");
    assert_eq!(value["approval_request_id"], "req_1");
    assert_eq!(value["approve"], true);
    assert_eq!(value["reason"], "ok");

    let choice = McpToolChoice::new("deepwiki").with_name("read_file");
    let value = serde_json::to_value(choice).unwrap();
    assert_eq!(value["type"], "mcp");
    assert_eq!(value["server_label"], "deepwiki");
    assert_eq!(value["name"], "read_file");

    let req = ResponsesRequest::new(
        "m",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("hello")]),
    )
    .mcp_tool(tool)
    .mcp_tool_choice(McpToolChoice::new("deepwiki"));
    let value = serde_json::to_value(req).unwrap();
    assert_eq!(value["tools"][0]["type"], "mcp");
    assert_eq!(value["tool_choice"]["server_label"], "deepwiki");
}

#[test]
fn mcp_responses_mock_and_stream_events() {
    let resp_body = r#"{
      "id": "resp_mcp",
      "object": "response",
      "status": "completed",
      "output": [
        {
          "type": "message",
          "role": "assistant",
          "content": [{ "type": "output_text", "text": "需要审批" }]
        },
        {
          "type": "mcp_approval_request",
          "id": "req_1",
          "server_label": "deepwiki",
          "name": "read_file",
          "arguments": "{\"path\":\"README.md\"}"
        }
      ]
    }"#;
    let (base_url, rx) = spawn_server(vec![(200, "application/json", resp_body.to_string())]);
    let client = client_for(&base_url, 0);
    let options = RequestOptions::new().mcp_beta();
    let tool =
        McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp").server_description("test desc");
    let req = ResponsesRequest::new(
        "doubao-seed-1-6",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(tool);

    let resp = client.create_responses_with(&req, &options).unwrap();
    assert_eq!(resp.mcp_approval_request_id().as_deref(), Some("req_1"));
    let approval = resp.mcp_approval_request().unwrap();
    assert_eq!(approval.server_label, "deepwiki");
    assert_eq!(approval.name, "read_file");
    assert!(approval.arguments.contains("README.md"));

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.contains("ark-beta-mcp: true"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["tools"][0]["type"], "mcp");
    assert_eq!(
        sent["tools"][0]["server_url"],
        "https://mcp.deepwiki.com/mcp"
    );

    let raw = r#"event: response.mcp_list_tools.in_progress
data: {"type":"response.mcp_list_tools.in_progress","sequence_number":1}

event: response.output_item.done
data: {"type":"response.output_item.done","item":{"type":"mcp_approval_request","id":"req_2","server_label":"deepwiki","name":"read_file","arguments":"{}"}}

event: response_mcp_approval_request
data: {"type":"response_mcp_approval_request","function_mcp_approval_request":{"type":"mcp_approval_request","id":"req_3","server_label":"deepwiki","name":"write_file","arguments":"{}"}}

event: response.mcp_call_arguments.delta
data: {"type":"response.mcp_call_arguments.delta","delta":"{\"path\":"}

event: response.mcp_call.completed
data: {"type":"response.mcp_call.completed"}

event: response.mcp_list_tools.completed
data: {"type":"response.mcp_list_tools.completed"}
"#;
    let mut stream = ResponsesStream::from_reader(Cursor::new(raw.as_bytes().to_vec()));
    let mut events = Vec::new();
    while let Some(event) = stream.recv().unwrap() {
        events.push(event);
    }
    assert!(events[0].is_mcp_list_tools_in_progress());
    assert!(events[1].is_output_item_done());
    assert_eq!(
        events[1].mcp_approval_request().unwrap().id().as_deref(),
        Some("req_2")
    );
    assert!(events[2].is_mcp_approval_request());
    let approval_event = events[2].mcp_approval_request().unwrap();
    assert_eq!(approval_event.id().as_deref(), Some("req_3"));
    assert_eq!(approval_event.name, "write_file");
    assert!(events[3].is_mcp_call_arguments_delta());
    assert_eq!(events[3].delta.as_deref(), Some("{\"path\":"));
    assert!(events[4].is_mcp_call_completed());
    assert!(events[5].is_mcp_list_tools_completed());
}
