// tests/siliconflow_test.rs
use anyhow::Result;

use siliconflow_t2t::utils::setting::{build_params_from_config, load_chat_config_sync};
use siliconflow_t2t::utils::siliconflow::{build_api_url, parse_chat_response, siliconflow_chat};

// ============ 真实 API 调用（需运行目录的 database/info.db 与网络） ============

#[test]
#[ignore = "需要运行目录的 database/info.db 与 SiliconFlow 网络"]
fn test_siliconflow_chat() -> Result<()> {
    let cfg = load_chat_config_sync()?;
    let params = build_params_from_config(&cfg, "你好，请介绍一下 Rust 语言。".to_string());
    let response = siliconflow_chat(&cfg.api_key, &cfg.base_url, &params)?;

    println!("AI 回复：{}", response.content);
    println!("响应 id：{:?}", response.id);
    assert!(!response.content.is_empty(), "AI 返回的内容不能为空");
    assert!(response.id.is_some(), "响应应包含 id");
    assert_eq!(response.model.as_deref(), Some(cfg.model.as_str()));

    Ok(())
}

// ============ URL 拼接（纯函数，不需要网络） ============

#[test]
fn test_build_api_url_with_base() {
    assert_eq!(
        build_api_url("https://api.siliconflow.cn/v1"),
        "https://api.siliconflow.cn/v1/messages"
    );
}

#[test]
fn test_build_api_url_with_trailing_slash() {
    assert_eq!(
        build_api_url("https://api.siliconflow.cn/v1/"),
        "https://api.siliconflow.cn/v1/messages"
    );
}

#[test]
fn test_build_api_url_already_full() {
    assert_eq!(
        build_api_url("https://api.siliconflow.cn/v1/messages"),
        "https://api.siliconflow.cn/v1/messages"
    );
}

#[test]
fn test_build_api_url_empty() {
    assert_eq!(build_api_url(""), "/messages");
}

// ============ 响应解析（纯函数） ============

#[test]
fn test_parse_chat_response_with_id() {
    let body = r#"{
        "id": "msg_123",
        "type": "message",
        "role": "assistant",
        "model": "deepseek-ai/DeepSeek-V4-Flash",
        "content": [
            {"type": "thinking", "thinking": "先想一想", "signature": "s"},
            {"type": "text", "text": "你好"}
        ],
        "stop_reason": "end_turn",
        "stop_sequence": null,
        "usage": {"input_tokens": 6, "output_tokens": 2}
    }"#;

    let result = parse_chat_response(body).expect("解析失败");
    assert_eq!(result.content, "你好");
    assert_eq!(result.id.as_deref(), Some("msg_123"));
    assert_eq!(
        result.model.as_deref(),
        Some("deepseek-ai/DeepSeek-V4-Flash")
    );
    assert_eq!(result.stop_reason.as_deref(), Some("end_turn"));
    assert!(result.usage.is_some());
}

#[test]
fn test_parse_chat_response_without_id() {
    let body = r#"{
        "content": [{"type": "text", "text": "ok"}]
    }"#;

    let result = parse_chat_response(body).expect("解析失败");
    assert_eq!(result.content, "ok");
    assert!(result.id.is_none());
    assert!(result.usage.is_none());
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

use siliconflow_t2t::utils::siliconflow::{
    siliconflow_chat_with_retry_times, ChatParams, Message, Thinking,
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
        if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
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

const CHAT_BODY: &str =
    r#"{"id":"msg_1","model":"deepseek-ai/DeepSeek-V4-Flash","content":[{"type":"text","text":"你好"}],"stop_reason":"end_turn"}"#;

fn sample_params() -> ChatParams {
    ChatParams {
        model: "deepseek-ai/DeepSeek-V4-Flash".to_string(),
        messages: vec![Message::user("hi")],
        max_tokens: 16,
        temperature: 0.0,
        top_p: 1.0,
        top_k: 1,
        stream: false,
        thinking: Thinking {
            kind: "disabled".to_string(),
        },
    }
}

#[test]
fn test_siliconflow_chat_retries_and_reuses_connection() -> Result<()> {
    let (base_url, rx) = spawn_keepalive_server(vec![
        (503, r#"{"error":"unavailable"}"#.to_string()),
        (200, CHAT_BODY.to_string()),
        (200, CHAT_BODY.to_string()),
    ]);
    let params = sample_params();
    let result = siliconflow_chat_with_retry_times("k", &base_url, &params, 1)?;
    assert_eq!(result.content, "你好");
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /messages HTTP/1.1"));
    assert!(headers.contains("Authorization: Bearer k"));
    // 第二次调用应复用同一个 keep-alive 连接。
    let result = siliconflow_chat("k", &base_url, &params)?;
    assert_eq!(result.content, "你好");
    Ok(())
}

#[test]
fn test_siliconflow_chat_does_not_retry_4xx() {
    let (base_url, rx) = spawn_keepalive_server(vec![(400, r#"{"error":"bad"}"#.to_string())]);
    let params = sample_params();
    let err = siliconflow_chat_with_retry_times("k", &base_url, &params, 2).unwrap_err();
    assert!(format!("{err:#}").contains("状态码: 400"));
    let (headers, _) = rx.recv().unwrap();
    assert!(headers.starts_with("POST /messages HTTP/1.1"));
}
