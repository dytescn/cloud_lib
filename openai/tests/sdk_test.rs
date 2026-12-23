use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use base64::Engine;
use openai::utils::chat::ChatMessageContentPart;
use openai::files::{UploadFileRequest, PURPOSE_BATCH};
use openai::{
    ChatCompletionRequest, ChatCompletionStream, Client, ClientConfig, CreateBatchRequest,
    EmbeddingRequest, EmbeddingResponse, Error, FileSource, FunctionDefinition,
    GenerateImagesRequest, ImageEditRequest, McpRequireApproval, McpTool, McpToolApprovalFilter,
    McpToolChoice, MessageContent, ModerationRequest, RequestOptions, ResponsesInput,
    ResponsesInputItem, ResponsesRequest, ResponsesStream, SpeechRequest, Tool, ToolChoice,
    TranscriptionRequest, TranslationRequest,
};
use openai::audio::{RESPONSE_FORMAT_TEXT, RESPONSE_FORMAT_VERBOSE_JSON, SPEECH_FORMAT_MP3};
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
    (format!("http://{addr}/v1"), rx)
}

fn client_for(base_url: &str, retry_times: usize) -> Client {
    Client::with_config(
        ClientConfig::new("sk-test")
            .with_base_url(base_url)
            .with_retry_times(retry_times)
            .with_timeout(Duration::from_secs(5)),
    )
}

const CHAT_RESPONSE: &str = r#"{
  "id": "chatcmpl-1",
  "object": "chat.completion",
  "created": 1700000000,
  "model": "gpt-test",
  "choices": [
    {
      "index": 0,
      "message": { "role": "assistant", "content": "你好", "refusal": null },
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
        .with_description("查询天气")
        .strict(true),
    );
    let req = ChatCompletionRequest::new("gpt-test")
        .system("系统提示")
        .user(MessageContent::Parts(vec![
            ChatMessageContentPart::text("看图"),
            ChatMessageContentPart::image_url("https://example.com/a.png"),
        ]))
        .tools(vec![tool])
        .tool_choice(ToolChoice::auto())
        .reasoning_effort("medium")
        .temperature(0.5)
        .max_completion_tokens(128)
        .stop("END");

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["model"], "gpt-test");
    assert_eq!(value["tool_choice"], "auto");
    assert_eq!(value["tools"][0]["function"]["name"], "get_weather");
    assert_eq!(value["tools"][0]["function"]["strict"], true);
    assert_eq!(value["messages"][1]["content"][1]["type"], "image_url");
    assert_eq!(value["stop"][0], "END");
    assert_eq!(value["reasoning_effort"], "medium");
    assert!(value.get("top_p").is_none());
    assert!(value.get("stream").is_none());
}

#[test]
fn chat_completion_mock_success() {
    let (base_url, rx) = spawn_server(vec![(200, "application/json", CHAT_RESPONSE.to_string())]);
    let client = client_for(&base_url, 0);
    let req = ChatCompletionRequest::new("gpt-test").user("你好");
    let resp = client.create_chat_completion(&req).unwrap();
    assert_eq!(resp.id, "chatcmpl-1");
    assert_eq!(resp.first_text(), Some("你好"));
    let usage = resp.usage.unwrap();
    assert_eq!(usage.total_tokens, 8);
    assert_eq!(usage.prompt_tokens_details.cached_tokens, 1);
    assert_eq!(usage.completion_tokens_details.reasoning_tokens, 2);

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1"));
    assert!(headers.contains("Authorization: Bearer sk-test"));
    assert!(headers.contains("X-Client-Request-Id: openai-rust-"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["model"], "gpt-test");
    assert!(sent.get("stream").is_none());
}

#[test]
fn chat_completion_mock_api_error() {
    let (base_url, _rx) = spawn_server(vec![(
        400,
        "application/json",
        r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","param":null,"code":"invalid_api_key"}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = ChatCompletionRequest::new("gpt-test").user("你好");
    let err = client.create_chat_completion(&req).unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.http_status, 400);
            assert_eq!(api.code.as_deref(), Some("invalid_api_key"));
            assert_eq!(api.message, "Incorrect API key provided");
            assert_eq!(api.kind, "invalid_request_error");
            assert_eq!(api.request_id, "req_test");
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
            r#"{"error":{"message":"Rate limit reached","type":"requests","param":null,"code":"rate_limit_exceeded"}}"#.to_string(),
        ),
        (200, "application/json", CHAT_RESPONSE.to_string()),
    ]);
    let client = client_for(&base_url, 1);
    let req = ChatCompletionRequest::new("gpt-test").user("你好");
    let resp = client.create_chat_completion(&req).unwrap();
    assert_eq!(resp.first_text(), Some("你好"));
    let _ = rx.recv().unwrap();
    let _ = rx.recv().unwrap();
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
    let req = ChatCompletionRequest::new("gpt-test").user("你好");
    let mut stream = client.create_chat_completion_stream(&req).unwrap();
    let mut text = String::new();
    let mut total = 0;
    while let Some(chunk) = stream.recv().unwrap() {
        for choice in &chunk.choices {
            if let Some(content) = &choice.delta.content {
                text.push_str(content);
            }
        }
        if let Some(usage) = &chunk.usage {
            total = usage.total_tokens;
        }
    }
    assert_eq!(text, "你好");
    assert_eq!(total, 3);
    assert!(stream.is_finished());

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1"));
    assert!(headers.contains("Accept: text/event-stream"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["stream"], true);
}

#[test]
fn chat_stream_from_reader_handles_error() {
    let body =
        "data: {\"error\":{\"message\":\"boom\",\"type\":\"server_error\",\"param\":null,\"code\":\"stream_error\"}}\n\n";
    let mut stream = ChatCompletionStream::from_reader(Cursor::new(body.as_bytes().to_vec()));
    let err = stream.recv().unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.code.as_deref(), Some("stream_error"));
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
        "object": "list",
        "model": "text-embedding-3-small",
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
        r#"{"object":"list","data":[{"object":"embedding","index":0,"embedding":[0.1,0.2]}],"model":"m","usage":{"prompt_tokens":2,"total_tokens":2}}"#.to_string(),
    )]);
    let client = client_for(&base_url, 0);
    let req = EmbeddingRequest::strings("m", vec!["你好", "世界"]).dimensions(1024);
    let resp = client.create_embeddings(&req).unwrap();
    assert_eq!(resp.data.len(), 1);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/embeddings HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input"][0], "你好");
    assert_eq!(sent["dimensions"], 1024);
}

#[test]
fn audio_speech_transcription_and_translation_mock() {
    let (base_url, rx) = spawn_server(vec![
        (200, "audio/mpeg", "ID3-fake-mp3".to_string()),
        (
            200,
            "application/json",
            r#"{"text":"你好 世界","task":"transcribe","language":"chinese","duration":1.5,"segments":[{"id":0,"seek":0,"start":0.0,"end":1.5,"text":"你好 世界"}],"words":[{"word":"你好","start":0.0,"end":0.5}]}"#.to_string(),
        ),
        (200, "text/plain", "hello world".to_string()),
    ]);
    let client = client_for(&base_url, 0);

    let speech = SpeechRequest::new("tts-1", "你好", "alloy")
        .instructions("温柔地朗读")
        .response_format(SPEECH_FORMAT_MP3)
        .speed(1.25);
    let audio = client.create_speech(&speech).unwrap();
    assert_eq!(audio, b"ID3-fake-mp3");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/audio/speech HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["model"], "tts-1");
    assert_eq!(sent["voice"], "alloy");
    assert_eq!(sent["instructions"], "温柔地朗读");
    assert_eq!(sent["response_format"], "mp3");

    let transcription = TranscriptionRequest::bytes("whisper-1", "a.mp3", b"mp3".to_vec())
        .language("zh")
        .prompt("提示")
        .response_format(RESPONSE_FORMAT_VERBOSE_JSON)
        .temperature(0.0)
        .timestamp_granularity("segment")
        .timestamp_granularity("word");
    let resp = client.create_transcription(&transcription).unwrap();
    assert_eq!(resp.text, "你好 世界");
    assert_eq!(resp.language.as_deref(), Some("chinese"));
    assert_eq!(resp.segments.as_ref().unwrap()[0].text, "你好 世界");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/audio/transcriptions HTTP/1.1"));
    assert!(headers.contains("Content-Type: multipart/form-data; boundary=openai-rust-"));
    assert!(body.contains("name=\"file\"; filename=\"a.mp3\""));
    assert!(body.contains("name=\"model\""));
    assert!(body.contains("whisper-1"));
    assert!(body.contains("name=\"language\""));
    assert!(body.contains("name=\"timestamp_granularities[]\""));
    assert!(body.contains("word"));

    let translation = TranslationRequest::bytes("whisper-1", "b.mp3", b"mp3".to_vec())
        .prompt("翻译")
        .response_format(RESPONSE_FORMAT_TEXT);
    let resp = client.create_translation(&translation).unwrap();
    assert_eq!(resp.text, "hello world");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/audio/translations HTTP/1.1"));
    assert!(body.contains("name=\"file\"; filename=\"b.mp3\""));
    assert!(body.contains("name=\"model\""));
    assert!(body.contains("whisper-1"));
    assert!(body.contains("name=\"response_format\""));
    assert!(body.contains("text"));
}

#[test]
fn images_mock_and_edit_multipart() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"created":1,"data":[{"url":"https://img/a.png","revised_prompt":"cat"}],"usage":{"input_tokens":1,"output_tokens":2,"total_tokens":3}}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"created":2,"data":[{"b64_json":"aGVsbG8="}],"size":"1024x1024"}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let req = GenerateImagesRequest::new("gpt-image-1", "cat")
        .size("1024x1024")
        .n(1);
    let resp = client.generate_images(&req).unwrap();
    assert_eq!(resp.data[0].url.as_deref(), Some("https://img/a.png"));
    let (headers, _body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/images/generations HTTP/1.1"));

    let edit = ImageEditRequest::new(FileSource::bytes("a.png", b"png".to_vec()), "cat")
        .model("gpt-image-1")
        .size("1024x1024");
    let resp = client.edit_image(&edit).unwrap();
    assert_eq!(resp.data[0].b64_json.as_deref(), Some("aGVsbG8="));
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/images/edits HTTP/1.1"));
    assert!(headers.contains("Content-Type: multipart/form-data; boundary=openai-rust-"));
    assert!(body.contains("name=\"image\"; filename=\"a.png\""));
    assert!(body.contains("name=\"prompt\""));
    assert!(body.contains("cat"));
}

#[test]
fn file_upload_content_and_parsing() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"file-1","object":"file","bytes":5,"created_at":1,"filename":"a.jsonl","purpose":"batch","status":"processed"}"#.to_string(),
        ),
        (200, "text/plain", "hello".to_string()),
    ]);
    let client = client_for(&base_url, 0);
    let req = UploadFileRequest::bytes("a.jsonl", b"hello".to_vec(), PURPOSE_BATCH);
    let meta = client.upload_file(&req).unwrap();
    assert_eq!(meta.id, "file-1");
    assert_eq!(meta.filename, "a.jsonl");

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/files HTTP/1.1"));
    assert!(headers.contains("Content-Type: multipart/form-data; boundary=openai-rust-"));
    assert!(body.contains("name=\"file\"; filename=\"a.jsonl\""));
    assert!(body.contains("hello"));
    assert!(body.contains("name=\"purpose\""));
    assert!(body.contains("batch"));

    let content = client.retrieve_file_content("file-1").unwrap();
    assert_eq!(content, b"hello");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1/files/file-1/content HTTP/1.1"));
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
    let req = openai::ListFilesRequest {
        purpose: Some("batch".into()),
        after: None,
        limit: Some(10),
        order: Some("desc".into()),
    };
    let list = client.list_files(&req).unwrap();
    assert!(!list.has_more);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1/files?purpose=batch&limit=10&order=desc HTTP/1.1"));

    let deleted = client.delete_file("file-1").unwrap();
    assert!(deleted.deleted);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("DELETE /v1/files/file-1 HTTP/1.1"));
}

#[test]
fn responses_mock_and_stream_parse() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"resp_1","object":"response","created_at":1,"status":"completed","model":"gpt-4.1","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"答案"}]}],"usage":{"input_tokens":1,"output_tokens":2,"total_tokens":3}}"#.to_string(),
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
    ]);
    let client = client_for(&base_url, 0);
    let req = ResponsesRequest::new(
        "gpt-4.1",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("问题")]),
    );
    let resp = client.create_responses(&req).unwrap();
    assert_eq!(resp.id, "resp_1");
    assert_eq!(resp.output_text(), "答案");
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/responses HTTP/1.1"));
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
            if let Some(response) = &event.response {
                final_text = response.output_text();
            }
        }
    }
    assert_eq!(deltas, "答案是");
    assert_eq!(final_text, "答案是 42");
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
        "gpt-4.1",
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
    let tool =
        McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp").server_description("test desc");
    let req = ResponsesRequest::new(
        "gpt-4.1",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("查询仓库结构")]),
    )
    .mcp_tool(tool);
    let resp = client.create_responses(&req).unwrap();
    assert_eq!(resp.mcp_approval_request_id().as_deref(), Some("req_1"));
    let approval = resp.mcp_approval_request().unwrap();
    assert_eq!(approval.server_label, "deepwiki");
    assert_eq!(approval.name, "read_file");
    assert!(approval.arguments.contains("README.md"));

    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/responses HTTP/1.1"));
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

event: response.mcp_approval_request
data: {"type":"response.mcp_approval_request","function_mcp_approval_request":{"type":"mcp_approval_request","id":"req_3","server_label":"deepwiki","name":"write_file","arguments":"{}"}}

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
    assert_eq!(
        events[2].mcp_approval_request().unwrap().id().as_deref(),
        Some("req_3")
    );
    assert!(events[3].is_mcp_call_arguments_delta());
    assert_eq!(events[3].delta.as_deref(), Some("{\"path\":"));
    assert!(events[4].is_mcp_call_completed());
    assert!(events[5].is_mcp_list_tools_completed());
}

#[test]
fn batch_mock() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"batch_1","object":"batch","endpoint":"/v1/chat/completions","input_file_id":"file-1","completion_window":"24h","status":"validating","created_at":1,"request_counts":{"total":1,"completed":0,"failed":0}}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"id":"batch_1","object":"batch","status":"cancelling"}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"object":"list","data":[],"first_id":"","last_id":"","has_more":false}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let req = CreateBatchRequest::new("file-1", "/v1/chat/completions");
    let batch = client.create_batch(&req).unwrap();
    assert_eq!(batch.id, "batch_1");
    assert_eq!(batch.request_counts.unwrap().total, 1);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/batches HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input_file_id"], "file-1");
    assert_eq!(sent["completion_window"], "24h");

    let cancelled = client.cancel_batch("batch_1").unwrap();
    assert_eq!(cancelled.status, "cancelling");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/batches/batch_1/cancel HTTP/1.1"));

    let list = client.list_batches(&Default::default()).unwrap();
    assert!(!list.has_more);
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1/batches HTTP/1.1"));
}

#[test]
fn moderation_and_models_mock() {
    let (base_url, rx) = spawn_server(vec![
        (
            200,
            "application/json",
            r#"{"id":"modr-1","model":"omni-moderation-latest","results":[{"flagged":false,"categories":{"violence":false},"category_scores":{"violence":0.001}}]}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"object":"list","data":[{"id":"gpt-4.1","object":"model"}]}"#.to_string(),
        ),
        (
            200,
            "application/json",
            r#"{"id":"gpt-4.1","object":"model"}"#.to_string(),
        ),
    ]);
    let client = client_for(&base_url, 0);
    let resp = client
        .create_moderation(&ModerationRequest::text("hello"))
        .unwrap();
    assert_eq!(resp.id, "modr-1");
    assert!(!resp.results[0].flagged);
    let (headers, body) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/moderations HTTP/1.1"));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["input"], "hello");

    let models = client.list_models().unwrap();
    assert_eq!(models["data"][0]["id"], "gpt-4.1");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1/models HTTP/1.1"));

    let model = client.retrieve_model("gpt-4.1").unwrap();
    assert_eq!(model["id"], "gpt-4.1");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("GET /v1/models/gpt-4.1 HTTP/1.1"));
}

#[test]
fn invalid_requests_are_rejected_locally() {
    let client = Client::new("sk-test");
    let mut req = ChatCompletionRequest::new("m").user("hi");
    req.stream = Some(true);
    match client.create_chat_completion(&req).unwrap_err() {
        Error::InvalidRequest(msg) => assert!(msg.contains("stream")),
        other => panic!("unexpected error: {other:?}"),
    }

    let edit = ImageEditRequest::default();
    match client.edit_image(&edit).unwrap_err() {
        Error::InvalidRequest(msg) => assert!(msg.contains("image")),
        other => panic!("unexpected error: {other:?}"),
    }

    let options = RequestOptions::new().header("X-Test", "1");
    assert_eq!(options.headers["X-Test"], "1");
}
