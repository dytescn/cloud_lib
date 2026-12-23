// tests/setting_test.rs —— Volcengine 配置与请求组装测试
use std::collections::HashMap;

use volcengine::utils::setting::{
    build_chat_config, build_chat_request, parse_chat_input, ChatConfig,
};

fn sample_map() -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (key, value) in [
        ("volcengine_app_key", "sk-test"),
        (
            "volcengine_app_base_url",
            "https://ark.cn-beijing.volces.com/api/v3",
        ),
        ("volcengine_app_model", "doubao-seed-1-6"),
        ("volcengine_app_max_tokens", "4096"),
        ("volcengine_app_temperature", "0.7"),
        ("volcengine_app_system_prompt", "你是助手"),
        ("volcengine_app_thinking", "disabled"),
    ] {
        m.insert(key.to_string(), value.to_string());
    }
    m
}

#[test]
fn test_build_chat_config_full() {
    let cfg = build_chat_config(&sample_map()).expect("配置解析失败");
    assert_eq!(cfg.api_key, "sk-test");
    assert_eq!(cfg.model, "doubao-seed-1-6");
    assert_eq!(cfg.max_tokens, 4096);
    assert_eq!(cfg.temperature, 0.7);
    assert_eq!(cfg.system_prompt.as_deref(), Some("你是助手"));
    assert_eq!(cfg.thinking, "disabled");
}

#[test]
fn test_build_chat_config_requires_every_field() {
    for key in [
        "volcengine_app_key",
        "volcengine_app_base_url",
        "volcengine_app_model",
        "volcengine_app_max_tokens",
        "volcengine_app_temperature",
        "volcengine_app_system_prompt",
        "volcengine_app_thinking",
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

    let raw = r#"{"prompt":"问题","system":"系统","model":"m","max_tokens":128,"temperature":0.2,"thinking":{"type":"enabled"},"reasoning_effort":"high"}"#;
    let input = parse_chat_input(raw).unwrap();
    assert_eq!(input.prompt, "问题");
    assert_eq!(input.system.as_deref(), Some("系统"));
    assert_eq!(input.model.as_deref(), Some("m"));
    assert_eq!(input.max_tokens, Some(128));
    assert_eq!(input.temperature, Some(0.2));
    assert_eq!(input.thinking.as_deref(), Some("enabled"));
    assert_eq!(input.reasoning_effort.as_deref(), Some("high"));

    let raw = r#"{"messages":[{"role":"system","content":"系统"},{"role":"user","content":"你好"}]}"#;
    let input = parse_chat_input(raw).unwrap();
    assert_eq!(input.messages.len(), 2);

    assert!(parse_chat_input("   ").is_err());
    assert!(parse_chat_input("{}").is_err());
}

#[test]
fn test_build_chat_request_maps_fields() {
    let cfg = ChatConfig {
        api_key: "k".into(),
        base_url: "u".into(),
        model: "doubao-seed-1-6".into(),
        max_tokens: 100,
        temperature: 0.5,
        system_prompt: Some("设置系统".into()),
        thinking: "disabled".into(),
    };

    let input = parse_chat_input(
        r#"{"messages":[{"role":"user","content":"你好"},{"role":"assistant","content":"在"},{"role":"user","content":"再见"}]}"#,
    )
    .unwrap();
    let req = build_chat_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["model"], "doubao-seed-1-6");
    assert_eq!(value["max_tokens"], 100);
    assert_eq!(value["temperature"], 0.5);
    assert_eq!(value["thinking"]["type"], "disabled");
    assert_eq!(value["messages"][0]["role"], "system");
    assert_eq!(value["messages"][0]["content"], "设置系统");
    assert_eq!(value["messages"][1]["role"], "user");

    let input = parse_chat_input(
        r#"{"messages":[{"role":"system","content":"消息系统"},{"role":"user","content":"你好"}],"system":"请求系统"}"#,
    )
    .unwrap();
    let req = build_chat_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["messages"][0]["content"], "消息系统");

    let input = parse_chat_input(
        r#"{"prompt":"你好","system":"请求系统","model":"x","max_tokens":9,"temperature":0.1,"thinking":"enabled","reasoning_effort":"high"}"#,
    )
    .unwrap();
    let req = build_chat_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["model"], "x");
    assert_eq!(value["max_tokens"], 9);
    assert_eq!(value["thinking"]["type"], "enabled");
    assert_eq!(value["reasoning_effort"], "high");
    assert_eq!(value["messages"][0]["content"], "请求系统");
    assert_eq!(value["messages"][1]["content"], "你好");

    let input = parse_chat_input("你好").unwrap();
    let req = build_chat_request(&cfg, &input);
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["messages"].as_array().unwrap().len(), 2);
}
