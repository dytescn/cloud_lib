# volcengine MCP FFI

本目录记录 `volcengine` 插件动态库（`volcengine.dll` / `libvolcengine.so` / `libvolcengine.dylib`）对外暴露的 MCP 相关 FFI 接口。

## 约定

- 调用约定：`int (*)(const char *json_in, char *json_out)`
- 输入：NUL 结尾的 UTF-8 JSON
- 输出：调用方提供 1 MiB 缓冲区（含结尾 NUL）
- 返回值：`0` 已写入；`-1` 输出指针为空；`-2` 缓冲区不足
- 响应：`{"code":0,"msg":"success","data":{...}}`；失败时为 `{"code":<错误码>,"msg":"<原因>","data":{}}`

## 接口记录

当前 `volcengine` crate 已提供 Rust API SDK 与 MCP 相关模型；对应的 C ABI FFI 入口将在本目录补充记录。

相关 Rust API 入口：

- `Client::create_responses` / `Client::create_responses_stream`
- `McpTool`、`McpToolChoice`
- `ResponsesInputItem::mcp_approval_response`
- `ResponseObject::mcp_approval_request` / `mcp_approval_request_id`
- `ResponseEvent::mcp_approval_request` 与 `is_mcp_*`

调用 MCP 时需通过 `RequestOptions::mcp_beta()` 添加 `ark-beta-mcp: true` 请求头。
