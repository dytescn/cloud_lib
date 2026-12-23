# openai MCP FFI

本目录记录 `openai` 插件动态库（`openai.dll` / `libopenai.so` / `libopenai.dylib`）对外暴露的 MCP 相关 FFI 接口。

## 约定

- 调用约定：`int (*)(const char *json_in, char *json_out)`
- 输入：NUL 结尾的 UTF-8 JSON
- 输出：调用方提供 1 MiB 缓冲区（含结尾 NUL）
- 返回值：`0` 已写入；`-1` 输出指针为空；`-2` 缓冲区不足
- 响应：`{"code":0,"msg":"success","data":{...}}`；失败时为 `{"code":<错误码>,"msg":"<原因>","data":{}}`

## 接口记录

当前 `openai` crate 已提供 Rust API SDK 与 MCP 相关模型；对应的 C ABI FFI 入口将在本目录补充记录。

相关 Rust API 入口：

- `Client::create_responses` / `Client::create_responses_stream`
- `McpTool`、`McpToolChoice`
- `ResponsesInputItem::mcp_approval_response`
- `ResponseObject::mcp_approval_request` / `mcp_approval_request_id`
- `ResponseEvent::mcp_approval_request` 与 `is_mcp_*`

OpenAI Responses MCP 工具示例：

```json
{
  "model": "gpt-4.1",
  "input": "查询 deepwiki 上某个仓库的结构",
  "tools": [
    {
      "type": "mcp",
      "server_label": "deepwiki",
      "server_url": "https://mcp.deepwiki.com/mcp",
      "require_approval": "never"
    }
  ]
}
```

参考文档：<https://developers.openai.com/zh-Hans/api/docs/guides/tools-connectors-mcp>
