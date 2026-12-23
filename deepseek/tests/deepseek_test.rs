// tests/deepseek_test.rs —— DeepSeek URL 拼接与响应解析测试
use anyhow::Result;

use deepseek::utils::deepseek::{build_api_url, parse_chat_response};

// ============ URL 拼接（纯函数，不需要网络） ============

#[test]
fn test_build_api_url_with_base() {
    assert_eq!(
        build_api_url("https://api.deepseek.com/anthropic"),
        "https://api.deepseek.com/anthropic/v1/messages"
    );
}

#[test]
fn test_build_api_url_with_trailing_slash() {
    assert_eq!(
        build_api_url("https://api.deepseek.com/anthropic/"),
        "https://api.deepseek.com/anthropic/v1/messages"
    );
}

#[test]
fn test_build_api_url_already_full() {
    assert_eq!(
        build_api_url("https://api.deepseek.com/anthropic/v1/messages"),
        "https://api.deepseek.com/anthropic/v1/messages"
    );
}

#[test]
fn test_build_api_url_short() {
    assert_eq!(
        build_api_url("https://api.deepseek.com/anthropic/messages"),
        "https://api.deepseek.com/anthropic/messages"
    );
}

// ============ 响应解析（纯函数） ============

#[test]
fn test_parse_chat_response_with_metadata() -> Result<()> {
    let body = r#"{
        "id": "msg_123",
        "type": "message",
        "role": "assistant",
        "model": "deepseek-flash",
        "content": [
            {"type": "thinking", "thinking": "先想一想"},
            {"type": "text", "text": "你好"}
        ],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 6, "output_tokens": 2}
    }"#;

    let result = parse_chat_response(body)?;
    assert_eq!(result.content, "你好");
    assert_eq!(result.id.as_deref(), Some("msg_123"));
    assert_eq!(result.model.as_deref(), Some("deepseek-flash"));
    assert_eq!(result.stop_reason.as_deref(), Some("end_turn"));
    assert!(result.usage.is_some());
    Ok(())
}

#[test]
fn test_parse_chat_response_without_metadata() -> Result<()> {
    let body = r#"{ "content": [{"type": "text", "text": "ok"}] }"#;
    let result = parse_chat_response(body)?;
    assert_eq!(result.content, "ok");
    assert!(result.id.is_none());
    assert!(result.model.is_none());
    assert!(result.usage.is_none());
    Ok(())
}

#[test]
fn test_parse_chat_response_empty_text_fails() {
    let body = r#"{
        "id": "msg_empty",
        "content": [{"type": "thinking", "thinking": "只有思考"}]
    }"#;
    assert!(parse_chat_response(body).is_err());
}

// ============ HTTP 重试与连接复用（本地 mock server） ============

use deepseek::utils::deepseek::{
    deepseek_chat, deepseek_chat_with_retry_times, ChatParams, Message, Thinking,
};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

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
        if let Some(pos) = buf
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        {
            let headers = String::from_utf8_lossy(&buf[..pos]).to_string();
            let content_len = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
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

fn spawn_keepalive_server(
    responses: Vec<(u16, String)>,
) -> (String, mpsc::Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // 只接受一个连接：若客户端没有复用连接，第二个请求会超时失败。
        let (mut stream, _) = listener.accept().unwrap();
        for (status, body) in responses {
            let req = read_http_request(&mut stream);
            if req.0.is_empty() {
                break;
            }
            tx.send(req).ok();
            let resp = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\nRetry-After: 0\r\n\r\n{}",
                body.as_bytes().len(),
                body
            );
            if stream.write_all(resp.as_bytes()).is_err() {
                break;
            }
            let _ = stream.flush();
        }
    });
    (format!("http://{addr}"), rx)
}

const CHAT_BODY: &str = r#"{"id":"msg_1","model":"deepseek-chat","content":[{"type":"text","text":"你好"}],"stop_reason":"end_turn"}"#;

fn sample_params() -> ChatParams {
    ChatParams {
        model: "deepseek-chat".to_string(),
        messages: vec![Message::user("hi")],
        max_tokens: 16,
        temperature: 0.0,
        stream: false,
        stop_sequences: None,
        thinking: Thinking::disabled(),
        reasoning_effort: None,
    }
}

#[test]
fn test_deepseek_chat_retries_and_reuses_connection() -> Result<()> {
    let (base_url, rx) = spawn_keepalive_server(vec![
        (429, r#"{"error":"rate limited"}"#.to_string()),
        (200, CHAT_BODY.to_string()),
        (200, CHAT_BODY.to_string()),
    ]);
    let params = sample_params();
    let result = deepseek_chat_with_retry_times("k", &base_url, &params, 1)?;
    assert_eq!(result.content, "你好");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/messages HTTP/1.1"));
    assert!(headers.contains("x-api-key: k"));
    // 第二次调用应复用同一个 keep-alive 连接。
    let result = deepseek_chat("k", &base_url, &params)?;
    assert_eq!(result.content, "你好");
    Ok(())
}

#[test]
fn test_deepseek_chat_does_not_retry_4xx() {
    let (base_url, rx) = spawn_keepalive_server(vec![(400, r#"{"error":"bad"}"#.to_string())]);
    let params = sample_params();
    let err = deepseek_chat_with_retry_times("k", &base_url, &params, 2).unwrap_err();
    assert!(format!("{err:#}").contains("状态码: 400"));
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /v1/messages HTTP/1.1"));
}
