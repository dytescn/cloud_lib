// tests/ffi_test.rs —— FFI 入口的基础错误路径测试（不依赖数据库/网络）
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use volcengine::chat::ffi::post_chat;

fn call(input: Option<&str>) -> (i32, String) {
    let mut out = vec![0u8; 4096];
    let input_c = match input {
        Some(text) => Some(CString::new(text).unwrap()),
        None => None,
    };
    let code = post_chat(
        input_c
            .as_ref()
            .map(|s| s.as_ptr())
            .unwrap_or(std::ptr::null()),
        out.as_mut_ptr() as *mut c_char,
    );
    let body = unsafe { CStr::from_ptr(out.as_ptr() as *const c_char) }
        .to_str()
        .unwrap()
        .to_string();
    (code, body)
}

#[test]
fn null_input_returns_json_in_null() {
    let (code, body) = call(None);
    assert_eq!(code, 400001);
    assert!(body.contains("\"code\":400001"));
}

#[test]
fn empty_or_missing_prompt_returns_prompt_required() {
    let (code, _) = call(Some("   "));
    assert_eq!(code, 400102);

    let (code, _) = call(Some("{}"));
    assert_eq!(code, 400102);

    let (code, _) = call(Some(r#"{"messages":[]}"#));
    assert_eq!(code, 400102);
}
