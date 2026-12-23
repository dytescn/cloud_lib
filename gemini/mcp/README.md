# gemini MCP FFI

本目录记录 `gemini` 插件动态库（`gemini.dll` / `libgemini.so` / `libgemini.dylib`）对外暴露的 MCP 相关 FFI 接口。

## 约定

- 调用约定：`int (*)(const char *json_in, char *json_out)`
- 输入：NUL 结尾的 UTF-8 JSON
- 输出：调用方提供 1 MiB 缓冲区（含结尾 NUL）
- 返回值：`0` 已写入；`-1` 输出指针为空；`-2` 缓冲区不足
- 响应：`{"code":0,"msg":"success","data":{...}}`；失败时为 `{"code":<错误码>,"msg":"<原因>","data":{}}`

## 接口记录

当前 `gemini` crate 已提供 Rust API SDK 与 MCP 工具模型；对应的 C ABI FFI 入口将在本目录补充记录。

相关 Rust API 入口：

- `Client::generate_content` / `Client::stream_generate_content`
- `Tool::mcp_server` / `Tool::mcp_servers`
- `McpServer::new(name, url)` / `McpServer::header(key, value)`
- `StreamableHttpTransport`

Gemini GenerateContent MCP 工具示例：

```json
{
  "contents": [
    { "role": "user", "parts": [{ "text": "查询 deepwiki 上某个仓库的结构" }] }
  ],
  "tools": [
    {
      "mcpServers": [
        {
          "name": "deepwiki",
          "streamableHttpTransport": {
            "url": "https://mcp.deepwiki.com/mcp",
            "headers": {}
          }
        }
      ]
    }
  ]
}
```

参考文档：<https://aistudio.google.com/docs/get-started>
