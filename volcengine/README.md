# volcengine

基于 `volcengine-go-sdk/service/arkruntime` 实现的火山引擎方舟（Ark）Rust API SDK。

- 同步 HTTP（`ureq`），无 tokio 依赖
- API Key 鉴权（`Authorization: Bearer <ARK_API_KEY>`）
- 默认 Base URL：`https://ark.cn-beijing.volces.com/api/v3`
- 自动重试 429/5xx/网络错误，指数退避
- SSE 流式支持：Chat Completions、Responses、Images、Bot
- 错误结构化：`Error::Api(ApiError)` / `Error::Request(RequestError)`

## 覆盖的 API

| 能力 | 方法 | 路径 |
| --- | --- | --- |
| Chat Completions（同步） | `create_chat_completion` | `POST /chat/completions` |
| Chat Completions（流式） | `create_chat_completion_stream` | `POST /chat/completions` (`stream=true`) |
| Embeddings | `create_embeddings` | `POST /embeddings` |
| 多模态 Embeddings | `create_multimodal_embeddings` | `POST /embeddings/multimodal` |
| 图片生成（同步） | `generate_images` | `POST /images/generations` |
| 图片生成（流式） | `generate_images_streaming` | `POST /images/generations` (`stream=true`) |
| Files 上传 | `upload_file` | `POST /files` |
| Files 查询/列表/删除 | `retrieve_file` / `list_files` / `delete_file` | `GET/DELETE /files/{id}`、`GET /files` |
| Responses（同步/流式） | `create_responses` / `create_responses_stream` | `POST /responses` |
| Responses 查询/删除/输入项 | `get_responses` / `delete_response` / `list_response_input_items` | `GET/DELETE /responses/{id}`、`GET /responses/{id}/input_items` |
| Batch | `create_batch_chat_completion` / `create_batch_embeddings` / `create_batch_multimodal_embeddings` | `POST /batch/...` |
| Tokenization | `create_tokenization` | `POST /tokenization` |
| Context 缓存对话 | `create_context` / `create_context_chat_completion` / `create_context_chat_completion_stream` | `POST /context/...` |
| 内容生成任务 | `create_content_generation_task` / `get_content_generation_task` / `delete_content_generation_task` / `list_content_generation_tasks` | `POST/GET/DELETE /contents/generations/tasks` |
| Bot Chat | `create_bot_chat_completion` / `create_bot_chat_completion_stream` | `POST /bots/chat/completions` |

带 `_with` 后缀的方法支持传入 `RequestOptions`（自定义请求头、`X-Project-Name`、查询参数）。

## 快速开始

```toml
[dependencies]
volcengine = { path = "../volcengine" }
```

### Chat Completions（同步）

```rust
use volcengine::{ChatCompletionRequest, Client, Thinking};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let request = ChatCompletionRequest::new("doubao-seed-1-6")
        .system("你是乐于助人的 AI 助手")
        .user("用一句话介绍火山引擎方舟")
        .thinking(Thinking::enabled())
        .temperature(0.7);

    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
```

### Chat Completions（SSE 流式）

```rust
use volcengine::{ChatCompletionRequest, Client};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let request = ChatCompletionRequest::new("doubao-seed-1-6").user("写一首短诗");

    let mut stream = client.create_chat_completion_stream(&request)?;
    while let Some(chunk) = stream.recv()? {
        for choice in chunk.choices {
            if let Some(reasoning) = choice.delta.reasoning_content {
                print!("{reasoning}");
            }
            print!("{}", choice.delta.content);
        }
    }
    Ok(())
}
```

### 工具调用

```rust
use serde_json::json;
use volcengine::{ChatCompletionRequest, Client, FunctionDefinition, Tool, ToolChoice};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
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
    let request = ChatCompletionRequest::new("doubao-seed-1-6")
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
use volcengine::{ChatCompletionRequest, ChatMessageContentPart, Client, MessageContent};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let content = MessageContent::Parts(vec![
        ChatMessageContentPart::text("这张图片里是什么？"),
        ChatMessageContentPart::image_url("https://example.com/image.jpg"),
    ]);
    let request = ChatCompletionRequest::new("doubao-seed-1-6").user(content);
    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
```

### Embeddings

```rust
use volcengine::{Client, EmbeddingRequest};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let request = EmbeddingRequest::strings("doubao-embedding-large", vec!["你好", "世界"]);
    let response = client.create_embeddings(&request)?;
    println!("{} vectors", response.data.len());
    Ok(())
}
```

支持 `encoding_format("base64")`：SDK 会自动把 base64 解码为 `Vec<f32>`。

### Images

```rust
use volcengine::{Client, GenerateImagesRequest};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let request = GenerateImagesRequest::new("doubao-seedream-4-0-250828", "一只在雪地里的柴犬")
        .size("1024x1024")
        .response_format("url");
    let response = client.generate_images(&request)?;
    println!("{:?}", response.data.first().and_then(|img| img.url.as_ref()));
    Ok(())
}
```

### Files

```rust
use std::env;
use volcengine::{files::{UploadFileRequest, PURPOSE_USER_DATA}, Client};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(env::var("ARK_API_KEY").unwrap());
    let request = UploadFileRequest::path("input.pdf", PURPOSE_USER_DATA);
    let meta = client.upload_file(&request)?;
    println!("{} {}", meta.id, meta.status);
    Ok(())
}
```

### Responses

```rust
use volcengine::{
    responses::function_tool,
    Client, ResponsesInput, ResponsesInputItem, ResponsesRequest,
};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::new(std::env::var("ARK_API_KEY").unwrap());
    let request = ResponsesRequest::new(
        "doubao-seed-1-6",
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
        if event.is_reasoning_text_delta() {
            print!("{}", event.delta.unwrap_or_default());
        }
    }
    Ok(())
}
```

## 错误处理

```rust
use volcengine::{Client, Error};

fn log_error(err: Error) {
    match err {
        Error::Api(api) => {
            eprintln!(
                "status={} code={} request_id={} message={}",
                api.http_status, api.code, api.request_id, api.message
            );
        }
        Error::Request(req) => {
            eprintln!("status={} request_id={} message={}", req.http_status, req.request_id, req.message);
        }
        other => eprintln!("{other}"),
    }
}
```

## 配置

```rust
use std::time::Duration;
use volcengine::{Client, ClientConfig};

let client = Client::with_config(
    ClientConfig::new("your-api-key")
        .with_base_url("https://ark.cn-beijing.volces.com/api/v3")
        .with_timeout(Duration::from_secs(300))
        .with_retry_times(2)
        .with_header("X-Custom-Header", "value"),
);
```

## 说明与限制

- 当前实现采用 API Key 鉴权；AK/SK（IAM）自动换取 STS Token 的流程未包含。
- `Responses` 请求/响应使用常用字段 + `extra` 透传，未逐一移植 Go SDK 中全部 protobuf 生成类型；`file://` 本地文件自动上传预处理未实现，建议先通过 `upload_file` 获取 `file_id` 再传入。
- `Embeddings` / 多模态 `multi_embedding` 的压缩 payload 保留原 JSON 值，建议使用 float/base64 格式。

## 测试

```bash
cargo test
```
