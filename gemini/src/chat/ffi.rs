// src/chat/ffi.rs
use std::os::raw::{c_char, c_int};

use crate::utils::cjson::{read_text, write_error_json, write_text};
use crate::utils::client::{Client, ClientConfig};
use crate::utils::error::Error;
use crate::utils::errcode::{
    self, ERR_CHAT_API_ERROR, ERR_CHAT_EMPTY_RESPONSE, ERR_CHAT_PROMPT_REQUIRED,
    ERR_CHAT_REQUEST_FAILED, ERR_CHAT_RESPONSE_PARSE, ERR_SETTING_KEY_MISSING,
};
use crate::utils::setting::{build_generate_request, load_chat_config_sync, parse_chat_input};

macro_rules! step {
    ($tag:expr, $($arg:tt)*) => {
        eprintln!("[post_chat][{}] {}", $tag, format!($($arg)*));
    };
}

fn error_code(error: &Error) -> i32 {
    match error {
        Error::Api(_) => ERR_CHAT_API_ERROR,
        Error::Json(_) => ERR_CHAT_RESPONSE_PARSE,
        _ => ERR_CHAT_REQUEST_FAILED,
    }
}

/// 对外 FFI 入口。
///
/// 输入兼容两种形式：
/// - 纯文本 prompt（旧行为）；
/// - JSON 请求对象：`{prompt?, messages?, system?, model?, max_tokens?,
///   temperature?, thinking?}`，缺省字段回落到设置。
#[no_mangle]
pub extern "C" fn post_chat(json_in: *const c_char, json_out: *mut c_char) -> c_int {
    let raw = match read_text(json_in) {
        Ok(text) => text,
        Err(code) => return write_error_json(json_out, code, errcode::default_message(code)),
    };
    let input = match parse_chat_input(&raw) {
        Ok(input) => input,
        Err(error) => {
            return write_error_json(json_out, ERR_CHAT_PROMPT_REQUIRED, &error.to_string());
        }
    };

    let cfg = match load_chat_config_sync() {
        Ok(cfg) => cfg,
        Err(error) => {
            step!("setting", "读取失败: {:#}", error);
            return write_error_json(
                json_out,
                ERR_SETTING_KEY_MISSING,
                &format!("配置读取失败: {:#}", error),
            );
        }
    };

    let model = input.model.clone().unwrap_or_else(|| cfg.model.clone());
    let request = build_generate_request(&cfg, &input);

    step!(
        "chat",
        "messages={}, model={}, prompt 长度 {}",
        request.contents.len(),
        model,
        input.prompt.len()
    );

    let client = Client::with_config(
        ClientConfig::new(cfg.api_key.clone()).with_base_url(cfg.base_url.clone()),
    );
    match client.generate_content(&model, &request) {
        Ok(response) => {
            let text = response.text();
            if text.trim().is_empty() {
                let msg = format!(
                    "{}: 模型未返回文本内容",
                    errcode::default_message(ERR_CHAT_EMPTY_RESPONSE)
                );
                step!("chat", "失败: {}", msg);
                write_error_json(json_out, ERR_CHAT_EMPTY_RESPONSE, &msg)
            } else {
                step!("chat", "成功，回复长度 {}", text.len());
                write_text(json_out, &text)
            }
        }
        Err(error) => {
            let code = error_code(&error);
            step!("chat", "失败: {:?}", error);
            let msg = format!("{}: {}", errcode::default_message(code), error);
            write_error_json(json_out, code, &msg)
        }
    }
}
