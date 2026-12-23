# openai

基于 OpenAI 官方 API 文档实现的 Rust API SDK。

- 同步 HTTP（`ureq`），无 tokio 依赖
- API Key 鉴权（`Authorization: Bearer <OPENAI_API_KEY>`）
- 默认 Base URL：`https://api.openai.com/v1`
- 自动重试 409/429/5xx/网络错误，指数退避（解析 `Retry-After` / `retry-after-ms`）
- SSE 流式支持：Chat Completions、Responses
- 错误结构化：`Error::Api(ApiError)` / `Error::Request(RequestError)`
- 同时编译为插件 `cdylib`：`src/chat/ffi.rs` 导出 `post_chat`，`src/utils/` 封装 SDK 与配置读取

官方文档：<https://developers.openai.com/zh-Hans/api/docs>

## 覆盖的 API

| 能力 | 方法 | 路径 |
| --- | --- | --- |
| Chat Completions（同步） | `create_chat_completion` | `POST /chat/completions` |
| Chat Completions（流式） | `create_chat_completion_stream` | `POST /chat/completions` (`stream=true`) |
| Responses（同步/流式） | `create_responses` / `create_responses_stream` | `POST /responses` |
| Responses 查询/删除/输入项 | `get_responses` / `delete_response` / `list_response_input_items` | `GET/DELETE /responses/{id}`、`GET /responses/{id}/input_items` |
| Embeddings | `create_embeddings` | `POST /embeddings` |
| 图片生成 | `generate_images` | `POST /images/generations` |
| 图片编辑 | `edit_image` | `POST /images/edits` |
| Files 上传/查询/内容/列表/删除 | `upload_file` / `retrieve_file` / `retrieve_file_content` / `list_files` / `delete_file` | `/files` |
| Batch | `create_batch` / `retrieve_batch` / `list_batches` / `cancel_batch` | `/batches` |
| Moderations | `create_moderation` | `POST /moderations` |
| Audio 文本转语音 | `create_speech` | `POST /audio/speech` |
| Audio 转写 | `create_transcription` | `POST /audio/transcriptions` |
| Audio 翻译 | `create_translation` | `POST /audio/translations` |
| Models | `list_models` / `retrieve_model` | `/models` |

带 `_with` 后缀的方法支持传入 `RequestOptions`（自定义请求头、查询参数）。

## 快速开始

```toml
[dependencies]
openai = { path = "../openai" }
```

### Chat Completions（同步）

```rust
use openai::{ChatCompletionRequest, Client};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = ChatCompletionRequest::new("gpt-4.1-mini")
        .system("你是乐于助人的 AI 助手")
        .user("用一句话介绍 Rust")
        .temperature(0.7);

    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
```

### Chat Completions（SSE 流式）

```rust
use openai::{ChatCompletionRequest, Client};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = ChatCompletionRequest::new("gpt-4.1-mini").user("写一首短诗");

    let mut stream = client.create_chat_completion_stream(&request)?;
    while let Some(chunk) = stream.recv()? {
        for choice in chunk.choices {
            if let Some(content) = choice.delta.content {
                print!("{content}");
            }
        }
    }
    Ok(())
}
```

### 工具调用

```rust
use serde_json::json;
use openai::{ChatCompletionRequest, Client, FunctionDefinition, Tool, ToolChoice};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let tool = Tool::function(
        FunctionDefinition::new(
            "get_weather",
            json!({
                "type": "object",
                "properties": { "city": { "type": "string" } },
                "required": ["city"]
            }),
        )
        .with_description("查询指定城市天气"),
    );
    let request = ChatCompletionRequest::new("gpt-4.1-mini")
        .user("北京今天天气怎么样？")
        .tools(vec![tool])
        .tool_choice(ToolChoice::auto());
    let response = client.create_chat_completion(&request)?;
    if let Some(choice) = response.choices.first() {
        println!("{:?}", choice.message.tool_calls);
    }
    Ok(())
}
```

### 视觉输入

```rust
use openai::{ChatCompletionRequest, ChatMessageContentPart, Client, MessageContent};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let content = MessageContent::Parts(vec![
        ChatMessageContentPart::text("这张图片里是什么？"),
        ChatMessageContentPart::image_url("https://example.com/image.jpg"),
    ]);
    let request = ChatCompletionRequest::new("gpt-4.1-mini").user(content);
    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
```

### Embeddings

```rust
use openai::{Client, EmbeddingRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = EmbeddingRequest::strings("text-embedding-3-small", vec!["你好", "世界"]);
    let response = client.create_embeddings(&request)?;
    println!("{} vectors", response.data.len());
    Ok(())
}
```

支持 `encoding_format("base64")`：SDK 会自动把 base64 解码为 `Vec<f32>`。

### Images

```rust
use openai::{Client, GenerateImagesRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = GenerateImagesRequest::new("gpt-image-1", "一只在雪地里的柴犬")
        .size("1024x1024")
        .quality("high");
    let response = client.generate_images(&request)?;
    println!("{:?}", response.data.first().and_then(|img| img.b64_json.as_ref()));
    Ok(())
}
```

图片编辑（multipart）：

```rust
use openai::{Client, FileSource, ImageEditRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = ImageEditRequest::new(FileSource::path("input.png"), "把背景换成沙滩")
        .model("gpt-image-1")
        .size("1024x1024");
    let response = client.edit_image(&request)?;
    println!("{}", response.data.len());
    Ok(())
}
```

### Files

```rust
use openai::{Client, UploadFileRequest, files::PURPOSE_BATCH};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = UploadFileRequest::path("batch.jsonl", PURPOSE_BATCH);
    let meta = client.upload_file(&request)?;
    println!("{} {}", meta.id, meta.filename);
    Ok(())
}
```

### Batch

```rust
use openai::{Client, CreateBatchRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = CreateBatchRequest::new("file-abc", "/v1/chat/completions");
    let batch = client.create_batch(&request)?;
    println!("{} {}", batch.id, batch.status);
    Ok(())
}
```

### Audio

```rust
use openai::{Client, SpeechRequest, TranscriptionRequest, TranslationRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());

    // 文本转语音（返回音频字节，如 mp3）
    let speech = SpeechRequest::new("tts-1", "你好，欢迎使用 OpenAI", "alloy")
        .response_format("mp3");
    let audio = client.create_speech(&speech)?;
    std::fs::write("hello.mp3", audio)?;

    // 语音转写（multipart 上传）
    let req = TranscriptionRequest::bytes("whisper-1", "hello.mp3", std::fs::read("hello.mp3")?)
        .language("zh")
        .response_format("verbose_json");
    let transcript = client.create_transcription(&req)?;
    println!("{}", transcript.text);

    // 语音翻译为英文
    let req = TranslationRequest::bytes("whisper-1", "hello.mp3", std::fs::read("hello.mp3")?);
    let translated = client.create_translation(&req)?;
    println!("{}", translated.text);
    Ok(())
}
```

### Responses

```rust
use openai::{
    function_tool, Client, ResponsesInput, ResponsesInputItem, ResponsesRequest,
};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let request = ResponsesRequest::new(
        "gpt-4.1",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("总结一下 Rust 的优势")]),
    )
    .tools(vec![function_tool(
        "get_weather",
        Some("查询天气"),
        serde_json::json!({"type": "object", "properties": {"city": {"type": "string"}}}),
    )]);

    let mut stream = client.create_responses_stream(&request)?;
    while let Some(event) = stream.recv()? {
        if event.is_output_text_delta() {
            print!("{}", event.delta.unwrap_or_default());
        }
    }
    Ok(())
}
```

### Responses MCP

```rust
use openai::{
    Client, McpRequireApproval, McpTool, McpToolApprovalFilter,
    ResponsesInput, ResponsesInputItem, ResponsesRequest,
};

fn main() -> Result<(), openai::Error> {
    let client = Client::new(std::env::var("OPENAI_API_KEY").unwrap());
    let tool = McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp")
        .server_description("test desc")
        .allowed_tool_names(vec!["read_file", "list_dir"])
        .require_approval(McpRequireApproval::filter(
            McpToolApprovalFilter::new()
                .always(vec!["write_file"])
                .never(vec!["read_file"]),
        ));

    let req = ResponsesRequest::new(
        "gpt-4.1",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(tool.clone());

    let resp = client.create_responses(&req)?;
    if let Some(approval) = resp.mcp_approval_request() {
        if let Some(id) = approval.id() {
            let next = ResponsesRequest::new(
                "gpt-4.1",
                ResponsesInput::Items(vec![ResponsesInputItem::mcp_approval_response(id, true)]),
            )
            .mcp_tool(tool)
            .previous_response_id(resp.id.clone());
            let resp2 = client.create_responses(&next)?;
            println!("{}", resp2.output_text());
        }
    }
    Ok(())
}
```

## 错误处理

```rust
use openai::Error;

fn log_error(err: Error) {
    match err {
        Error::Api(api) => {
            eprintln!(
                "status={} code={:?} request_id={} message={}",
                api.http_status, api.code, api.request_id, api.message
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
use openai::{Client, ClientConfig};

let client = Client::with_config(
    ClientConfig::new("your-api-key")
        .with_base_url("https://api.openai.com/v1")
        .with_organization("org_xxx")
        .with_project("proj_xxx")
        .with_timeout(Duration::from_secs(300))
        .with_retry_times(2)
        .with_header("X-Custom-Header", "value"),
);
```

## FFI 插件（post_chat）

本库同时作为云库插件使用，通过 cyctron 暴露 `post_chat`：

```http
POST http://127.0.0.1:44944/libopenai
Content-Type: application/libary
FFI-Symbol: chat
```

| 项 | 内容 |
| --- | --- |
| 端点 | `/libopenai` |
| 入口 | `post_chat`（`src/chat/ffi.rs`） |
| 配置前缀 | `openai_app_*` |
| 目录 | `src/chat/` FFI、`src/utils/` SDK 与 `setting/cjson/db/errcode` |

### 配置

`setup.json` 通过 `info_lib` 写入以下 `setting` key（全部必填，缺失返回 `500202`）：

| key | 说明 | 默认值 |
| --- | --- | --- |
| `openai_app_key` | API Key | 占位符，必须替换 |
| `openai_app_base_url` | API 基础地址 | `https://api.openai.com/v1` |
| `openai_app_model` | 默认模型 | `gpt-4.1-mini` |
| `openai_app_max_tokens` | 单次最大 token | `4096` |
| `openai_app_temperature` | 采样温度 | `0.7` |
| `openai_app_system_prompt` | system 提示词 | `你是一个乐于助人的中文 AI 助手。` |

### 请求

输入兼容纯文本 prompt 或 JSON 对象：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `prompt` | string | 单轮输入；`messages` 为空时作为 user 消息 |
| `messages` | array | 多轮消息 `{role, content}`；非空时优先于 `prompt` |
| `system` | string | 请求级 system；优先级：messages 中已有 system > 请求 system > setting |
| `model` | string | 覆盖 setting 中的默认模型 |
| `max_tokens` / `temperature` | number | 覆盖 setting |
| `reasoning_effort` | string | 推理强度（透传给 Chat Completions） |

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
