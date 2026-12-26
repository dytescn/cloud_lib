//! 唯一对外 FFI 入口：`chat_t2t`。
//!
//! 调用约定：
//! `int chat_t2t(const char *json_in, char *json_out);`
//! `json_out` 由调用方提供 1 MiB 缓冲区。
//!
//! 调用流程：
//! 1. 读取 `info.db.setting.ai_supplier`（插件 uuid），未设置直接返回错误；
//! 2. 通过 `plugin_lib` 按 uuid 读取插件信息（name / install_path）；
//! 3. 加载插件动态库，把请求原样转给插件的 `post_chat`，返回插件响应。

use std::os::raw::{c_char, c_int};

use crate::utils::errcode::{
    self, ERR_CHAT_REQUEST_FAILED, ERR_SETTING_DB, ERR_SETTING_MISSING_KEY,
};
use crate::utils::json::{read_input, write_error, write_text};
use crate::utils::plugin;
use crate::utils::setting::Settings;
use crate::utils::supplier::Supplier;

const DEEPSEEK_UUID: &str = "c39f6e4d-042a-4b3e-bc8d-2a7c3336736c";
const SILICONFLOW_UUID: &str = "c8b1acac-2b36-463b-84f7-c2170d31ab63";
const LOCAL_AI_UUID: &str = "b3a6f2d1-7c4e-4a8b-9d2f-1e6c5a0b8f34";

fn is_uuid(value: &str) -> bool {
    value.len() == 36 && value.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// 解析当前供应商插件 uuid。
///
/// `ai_supplier` 可能是插件 uuid，也可能是 `siliconflow_t2t:<模型配置 id>` /
/// `deepseek` 这样的供应商代码；设置页切换模型时会同步写入
/// `ai_supplier_plugin_uuid`，优先使用它。
fn resolve_plugin_uuid(settings: &Settings) -> Option<String> {
    if let Some(uuid) = settings.get("ai_supplier_plugin_uuid") {
        let uuid = uuid.trim();
        if is_uuid(uuid) {
            return Some(uuid.to_string());
        }
    }
    let raw = settings.get("ai_supplier")?.trim();
    if is_uuid(raw) {
        return Some(raw.to_string());
    }
    let code = raw.split(':').next().unwrap_or(raw).trim();
    match Supplier::from_exact_code(code) {
        Some(Supplier::Deepseek) => Some(DEEPSEEK_UUID.to_string()),
        Some(Supplier::SiliconFlow) => Some(SILICONFLOW_UUID.to_string()),
        Some(Supplier::LocalAi) => Some(LOCAL_AI_UUID.to_string()),
        None => None,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn chat_t2t(json_in: *const c_char, json_out: *mut c_char) -> c_int {
    let request = match read_input(json_in) {
        Ok(request) => request,
        Err(code) => return write_error(json_out, code, errcode::default_message(code)),
    };

    let settings = match Settings::load() {
        Ok(settings) => settings,
        Err(error) => {
            return write_error(
                json_out,
                ERR_SETTING_DB,
                &format!("读取 info.db.setting 失败: {:#}", error),
            )
        }
    };

    let uuid = match resolve_plugin_uuid(&settings) {
        Some(uuid) => uuid,
        None => {
            return write_error(
                json_out,
                ERR_SETTING_MISSING_KEY,
                "未设置 ai_supplier（插件 uuid）",
            )
        }
    };

    let info = match plugin::info(&uuid) {
        Ok(info) => info,
        Err(error) => {
            return write_error(
                json_out,
                ERR_CHAT_REQUEST_FAILED,
                &format!("读取插件信息失败: {:#}", error),
            )
        }
    };

    match plugin::call_chat(&info, &request) {
        Ok(response) => write_text(json_out, &response),
        Err(error) => write_error(
            json_out,
            ERR_CHAT_REQUEST_FAILED,
            &format!("调用插件失败: {:#}", error),
        ),
    }
}
