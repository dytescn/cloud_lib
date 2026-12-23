// tests/setting_test.rs —— Gemini 配置与请求组装测试
use std::collections::HashMap;

use gemini::utils::setting::{
    build_chat_config, build_generate_request, parse_chat_input, ChatConfig, ChatMessageInput,
};

fn sample_map() -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (key, value) in [
        ("gemini_app_key", "sk-test"),
        (
            "gemini_app_base_url",
            "https://generativelanguage.googleapis.com/v1beta",
        ),
        ("gemini_app_model", "gemini-2.5-flash"),
        ("gemini_app_max_tokens", "4096"),
        ("gemini_app_temperature", "0.7"),
        ("gemini_app_system_prompt", "你是助手"),
        ("gemini_app_thinking", "disabled"),
    ] {
        m.insert(key.to_string(), value.to_string());
    }
    m
}

#[test]
fn test_build_chat_config_full() {
    let cfg = build_chat_config(&sample_map()).expect("配置解析失败");
    assert_eq!(cfg.api_key, "sk-test");
    assert_eq!(cfg.model, "gemini-2.5-flash");
    assert_eq!(cfg.max_tokens, 4096);
    assert_eq!(cfg.temperature, 0.7);
    assert_eq!(cfg.system_prompt.as_deref(), Some("你是助手"));
    assert_eq!(cfg.thinking, "disabled");
}

#[test]
fn test_build_chat_config_requires_every_field() {
    for key in [
        "gemini_app_key",
        "gemini_app_base_url",
        "gemini_app_model",
        "gemini_app_max_tokens",
        "gemini_app_temperature",
        "gemini_app_system_prompt",
        "gemini_app_thinking",
    ] {
        let mut missing = sample_map();
        missing.remove(key);
        assert!(build_chat_config(&missing).is_err(), "{key} 缺失时应报错");
    }
}

#[test]
fn test_parse_chat_input_plain_text_and_json() {
    let input = parse_chat_input("你好").unwrap();
    assert_eq!(input.prompt, "你好");
    assert!(input.messages.is_empty());

    let raw = r#"{"prompt":"问题","system":"系统","model":"m","max_tokens":128,"temperature":0.2,"thinking":{"type":"enabled"}}"#;
    let input = parse_chat_input(raw).unwrap();
    assert_eq!(input.prompt, "问题");
    assert_eq!(input.system.as_deref(), Some("系统"));
    assert_eq!(input.model.as_deref(), Some("m"));
    assert_eq!(input.max_tokens, Some(128));
    assert_eq!(input.temperature, Some(0.2));
    assert_eq!(input.thinking.as_deref(), Some("enabled"));

    let raw = r#"{"messages":[{"role":"system","content":"系统"},{"role":"user","content":"你好"}]}"#;
    let input = parse_chat_input(raw).unwrap();
    assert_eq!(input.messages.len(), 2);
    assert_eq!(input.messages[0].role, "system");

    assert!(parse_chat_input("   ").is_err());
    assert!(parse_chat_input("{}").is_err());
}

#[test]
fn test_build_generate_request_maps_fields() {
    let cfg = ChatConfig {
        api_key: "k".into(),
        base_url: "u".into(),
        model: "gemini-2.5-flash".into(),
        max_tokens: 100,
        temperature: 0.5,
        system_prompt: Some("设置系统".into()),
        thinking: "disabled".into(),
    };
    let input = parse_chat_input(
        r#"{"messages":[{"role":"user","content":"你好"},{"role":"assistant","content":"在"},{"role":"user","content":"再见"}]}"#,
    )
    .unwrap();
    let req = build_generate_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["systemInstruction"]["parts"][0]["text"], "设置系统");
    assert_eq!(value["contents"][0]["role"], "user");
    assert_eq!(value["contents"][1]["role"], "model");
    assert_eq!(value["contents"][2]["role"], "user");
    assert_eq!(value["generationConfig"]["temperature"], 0.5);
    assert_eq!(value["generationConfig"]["maxOutputTokens"], 100);
    assert_eq!(
        value["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        0
    );

    let input = parse_chat_input(
        r#"{"messages":[{"role":"system","content":"消息系统"},{"role":"user","content":"你好"}],"system":"请求系统","thinking":"enabled"}"#,
    )
    .unwrap();
    let req = build_generate_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["systemInstruction"]["parts"][0]["text"], "消息系统");
    assert_eq!(
        value["generationConfig"]["thinkingConfig"]["includeThoughts"],
        true
    );

    let input = parse_chat_input(r#"{"prompt":"你好","system":"请求系统","model":"x","max_tokens":9,"temperature":0.1}"#).unwrap();
    let req = build_generate_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["systemInstruction"]["parts"][0]["text"], "请求系统");
    assert_eq!(value["contents"][0]["parts"][0]["text"], "你好");
    assert_eq!(value["generationConfig"]["maxOutputTokens"], 9);

    let input = parse_chat_input("你好").unwrap();
    let req = build_generate_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["contents"][0]["role"], "user");
    assert_eq!(value["contents"][0]["parts"][0]["text"], "你好");
}

#[test]
fn test_chat_message_input_helper() {
    let message = ChatMessageInput {
        role: "user".into(),
        content: "hi".into(),
    };
    assert_eq!(message.role, "user");
}
