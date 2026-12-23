# gemini

基于 Google AI Studio / Gemini API 文档实现的 Rust API SDK。

- 同步 HTTP（`ureq`），无 tokio 依赖
- API Key 鉴权：默认 `x-goog-api-key` 请求头，可切换 `?key=` 查询参数
- 默认 Base URL：`https://generativelanguage.googleapis.com/v1beta`
- 默认 Upload Base URL：`https://generativelanguage.googleapis.com/upload/v1beta`
- 自动重试 429/5xx/网络错误，指数退避（解析 `Retry-After` / `retry-after-ms`）
- SSE 流式支持：`streamGenerateContent?alt=sse`
- 错误结构化：`Error::Api(ApiError)` / `Error::Request(RequestError)`
- 同时编译为插件 `cdylib`：`src/chat/ffi.rs` 导出 `post_chat`，`src/utils/` 封装 SDK 与配置读取

官方文档：<https://aistudio.google.com/docs/get-started>

## 覆盖的 API

| 能力 | 方法 | 路径 |
| --- | --- | --- |
| Generate Content | `generate_content` | `POST /models/{model}:generateContent` |
| Stream Generate Content | `stream_generate_content` | `POST /models/{model}:streamGenerateContent?alt=sse` |
| Count Tokens | `count_tokens` | `POST /models/{model}:countTokens` |
| Embed Content | `embed_content` | `POST /models/{model}:embedContent` |
| Batch Embed Contents | `batch_embed_contents` | `POST /models/{model}:batchEmbedContents` |
| Models 列表/查询 | `list_models` / `get_model` | `GET /models`、`GET /models/{model}` |
| Files 上传/查询/列表/删除 | `upload_file` / `upload_file_resumable` / `get_file` / `list_files` / `delete_file` | `/upload/v1beta/files`、`/files` |
| Cached Contents | `create_cached_content` / `get_cached_content` / `list_cached_contents` / `update_cached_content` / `delete_cached_content` | `/cachedContents` |

带 `_with` 后缀的方法支持传入 `RequestOptions`（自定义请求头、查询参数）。

## 快速开始

```toml
[dependencies]
gemini = { path = "../gemini" }
```

### Generate Content（同步）

```rust
use gemini::{Client, GenerateContentRequest, GenerationConfig};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = GenerateContentRequest::new()
        .system_instruction("你是乐于助人的 AI 助手")
        .user("用一句话介绍 Rust")
        .generation_config(GenerationConfig::new().temperature(0.7));

    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("{}", response.text());
    Ok(())
}
```

### Stream Generate Content（SSE）

```rust
use gemini::{Client, GenerateContentRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = GenerateContentRequest::new().user("写一首短诗");

    let mut stream = client.stream_generate_content("gemini-2.5-flash", &request)?;
    while let Some(chunk) = stream.recv()? {
        print!("{}", chunk.text());
    }
    Ok(())
}
```

### 思考模式

```rust
use gemini::{Client, GenerateContentRequest, GenerationConfig, ThinkingConfig};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = GenerateContentRequest::new()
        .user("How many Rs are there in strawberry?")
        .generation_config(
            GenerationConfig::new().thinking_config(ThinkingConfig::budget(2048)),
        );
    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("thoughts: {}", response.thoughts());
    println!("answer: {}", response.text());
    Ok(())
}
```

### 工具调用

```rust
use serde_json::json;
use gemini::{
    Client, FunctionCallingConfig, FunctionDeclaration, GenerateContentRequest,
    GenerationConfig, Tool, ToolConfig,
};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let tool = Tool::function(
        FunctionDeclaration::new(
            "get_weather",
            json!({
                "type": "object",
                "properties": { "city": { "type": "string" } },
                "required": ["city"]
            }),
        )
        .with_description("查询指定城市天气"),
    );
    let request = GenerateContentRequest::new()
        .user("北京今天天气怎么样？")
        .tools(vec![tool])
        .tool_config(ToolConfig {
            function_calling_config: Some(FunctionCallingConfig::new("AUTO")),
            ..Default::default()
        })
        .generation_config(GenerationConfig::new().temperature(0.2));
    let response = client.generate_content("gemini-2.5-flash", &request)?;
    for call in response.function_calls() {
        println!("{} {:?}", call.name, call.args);
    }
    Ok(())
}
```

### 多模态输入

```rust
use gemini::{Client, Content, GenerateContentRequest, Part};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let content = Content::user_parts(vec![
        Part::text("这张图片里是什么？"),
        Part::file_data("image/jpeg", "https://example.com/image.jpg"),
    ]);
    let request = GenerateContentRequest::new().content(content);
    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("{}", response.text());
    Ok(())
}
```

### Embeddings

```rust
use gemini::{Client, Content, EmbedContentRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = EmbedContentRequest::new(Content::text("你好"))
        .task_type("RETRIEVAL_QUERY")
        .output_dimensionality(768);
    let response = client.embed_content("text-embedding-004", &request)?;
    println!("{} dimensions", response.embedding.values.len());
    Ok(())
}
```

### Files

```rust
use gemini::{Client, UploadFileRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = UploadFileRequest::path("input.pdf").display_name("示例文档");
    let file = client.upload_file(&request)?;
    println!("{} {:?}", file.name, file.uri);
    Ok(())
}
```

大文件可使用 resumable upload（分片续传）：

```rust
use gemini::{Client, UploadFileRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = UploadFileRequest::path("big-video.mp4")
        .display_name("示例视频")
        .chunk_size(8 * 1024 * 1024);
    let file = client.upload_file_resumable(&request)?;
    println!("{} {:?}", file.name, file.uri);
    Ok(())
}
```

### Cached Contents

```rust
use gemini::{Client, Content, CreateCachedContentRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let request = CreateCachedContentRequest::new(
        "models/gemini-2.5-flash",
        vec![Content::user_text("需要缓存的长文本内容")],
    )
    .ttl("3600s");
    let cached = client.create_cached_content(&request)?;
    println!("{}", cached.name);
    Ok(())
}
```

### MCP 工具

```rust
use gemini::{Client, GenerateContentRequest, McpServer, Tool};

fn main() -> Result<(), gemini::Error> {
    let client = Client::new(std::env::var("GEMINI_API_KEY").unwrap());
    let server = McpServer::new("deepwiki", "https://mcp.deepwiki.com/mcp")
        .header("X-Test", "1");
    let request = GenerateContentRequest::new()
        .user("查一下 mark3labs/mcp-go 这个仓库的结构")
        .tools(vec![Tool::mcp_server(server)]);
    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("{}", response.text());
    Ok(())
}
```

## 错误处理

```rust
use gemini::Error;

fn log_error(err: Error) {
    match err {
        Error::Api(api) => {
            eprintln!(
                "status={} code={:?} status_text={} request_id={} message={}",
                api.http_status, api.code, api.status, api.request_id, api.message
            );
        }
        Error::Request(req) => {
            eprintln!(
                "status={} request_id={} message={}",
                req.http_status, req.request_id, req.message
            );
        }
        other => eprintln!("{other}"),
    }
}
```

## 配置

```rust
use std::time::Duration;
use gemini::{Client, ClientConfig};

let client = Client::with_config(
    ClientConfig::new("your-api-key")
        .with_base_url("https://generativelanguage.googleapis.com/v1beta")
        .with_upload_base_url("https://generativelanguage.googleapis.com/upload/v1beta")
        .with_timeout(Duration::from_secs(300))
        .with_retry_times(2)
        .with_api_key_query(false)
        .with_header("X-Custom-Header", "value"),
);
```

## 说明与限制

- 当前实现未覆盖 Live API（WebSocket）、Batch API、Tuning API 等较新/流式专用能力。
- Files API 支持 `uploadType=multipart` 与 `uploadType=resumable`（`upload_file_resumable`，默认 8 MiB 分片、256 KiB 对齐，支持 308 续传）。

## FFI 插件（post_chat）

本库同时作为云库插件使用，通过 cyctron 暴露 `post_chat`：

```http
POST http://127.0.0.1:44944/libgemini
Content-Type: application/libary
FFI-Symbol: chat
```

| 项 | 内容 |
| --- | --- |
| 端点 | `/libgemini` |
| 入口 | `post_chat`（`src/chat/ffi.rs`） |
| 配置前缀 | `gemini_app_*` |
| 目录 | `src/chat/` FFI、`src/utils/` SDK 与 `setting/cjson/db/errcode` |

### 配置

`setup.json` 通过 `info_lib` 写入以下 `setting` key（全部必填，缺失返回 `500202`）：

| key | 说明 | 默认值 |
| --- | --- | --- |
| `gemini_app_key` | API Key | 占位符，必须替换 |
| `gemini_app_base_url` | API 基础地址 | `https://generativelanguage.googleapis.com/v1beta` |
| `gemini_app_model` | 默认模型 | `gemini-2.5-flash` |
| `gemini_app_max_tokens` | 单次最大 token | `4096` |
| `gemini_app_temperature` | 采样温度 | `0.7` |
| `gemini_app_system_prompt` | system 提示词 | `你是一个乐于助人的中文 AI 助手。` |
| `gemini_app_thinking` | 思考模式 | `disabled` |

### 请求

输入兼容纯文本 prompt 或 JSON 对象：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `prompt` | string | 单轮输入；`messages` 为空时作为 user 消息 |
| `messages` | array | 多轮消息 `{role, content}`；非空时优先于 `prompt`（`assistant` 映射为 `model`） |
| `system` | string | 请求级 system；优先级：messages 中 system > 请求 system > setting |
| `model` | string | 覆盖 setting 中的默认模型 |
| `max_tokens` / `temperature` | number | 覆盖 setting |
| `thinking` | object / string | `{ "type": "enabled" \| "disabled" }` |

### 响应

- 成功：`json_out` 写入模型回复文本，返回 `0`；
- 失败：`json_out` 写入 `{code,msg,data}` 错误 JSON，返回值即业务错误码。

| 码 | 含义 |
| --- | --- |
| `400102` | `prompt` / `messages` 没有有效内容 |
| `500101` | 请求失败（网络/传输错误） |
| `500102` | 上游 API 返回错误 |
| `500103` | 上游响应解析失败 |
| `500104` | 上游返回空内容 |
| `500202` | 配置读取失败 |
| `500900` | `json_out` 为空 |
| `500901` | 响应超过 1 MiB |

## 测试

```bash
cargo test
```
