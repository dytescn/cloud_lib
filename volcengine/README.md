# volcengine

基于 `volcengine-go-sdk/service/arkruntime` 实现的火山引擎方舟（Ark）Rust API SDK。

- 同步 HTTP（`ureq`），无 tokio 依赖
- API Key 鉴权（`Authorization: Bearer <ARK_API_KEY>`）
- 默认 Base URL：`https://ark.cn-beijing.volces.com/api/v3`
- 自动重试 429/5xx/网络错误，指数退避（解析 `Retry-After` / `retry-after-ms`）
- SSE 流式支持：Chat Completions、Responses、Images、Bot
- 错误结构化：`Error::Api(ApiError)` / `Error::Request(RequestError)`
- 同时编译为插件 `cdylib`：`src/chat/ffi.rs` 导出 `post_chat`，`src/utils/` 封装 SDK 与配置读取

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

### Responses MCP

SDK 提供 MCP 工具定义、审批响应以及流式事件辅助方法。调用时需要通过 `RequestOptions::mcp_beta()` 添加 `ark-beta-mcp: true` 请求头。

```rust
use volcengine::{
    Client, McpRequireApproval, McpTool, McpToolApprovalFilter, RequestOptions,
    ResponsesInput, ResponsesInputItem, ResponsesRequest,
};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::from_env()?;
    let options = RequestOptions::new().mcp_beta();

    let tool = McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp")
        .server_description("test desc")
        .allowed_tool_names(vec!["read_file", "list_dir"])
        // 或使用 require_approval_never() / 过滤策略：
        .require_approval(McpRequireApproval::filter(
            McpToolApprovalFilter::new()
                .always(vec!["write_file"])
                .never(vec!["read_file"]),
        ));

    let req = ResponsesRequest::new(
        "doubao-seed-1-6",
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(tool.clone());

    let resp = client.create_responses_with(&req, &options)?;
    if let Some(approval) = resp.mcp_approval_request() {
        if let Some(id) = approval.id() {
            let next = ResponsesRequest::new(
                "doubao-seed-1-6",
                ResponsesInput::Items(vec![ResponsesInputItem::mcp_approval_response(id, true)]),
            )
            .mcp_tool(tool)
            .previous_response_id(resp.id.clone());
            let resp2 = client.create_responses_with(&next, &options)?;
            println!("{}", resp2.output_text());
        }
    }
    Ok(())
}
```

MCP 相关辅助入口：

- `McpTool::new(label, url)` / `server_description` / `allowed_tools` / `allowed_tool_names` / `allowed_tools_filter` / `header` / `require_approval` / `require_approval_always` / `require_approval_never`
- `McpRequireApproval::always()` / `never()` / `filter(...)`，以及 `McpToolApprovalFilter`
- `McpToolChoice::new(server_label).with_name(...)` + `ResponsesRequest::mcp_tool_choice`
- `ResponsesInputItem::mcp_approval_response(id, approve)` / `mcp_approval_response_with_reason(...)`
- `ResponseObject::mcp_approval_request()` / `mcp_approval_request_id()`
- `ResponseEvent::is_mcp_*` / `mcp_approval_request()`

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

## FFI 插件（post_chat）

本库同时作为云库插件使用，通过 cyctron 暴露 `post_chat`：

```http
POST http://127.0.0.1:44944/libvolcengine
Content-Type: application/libary
FFI-Symbol: chat
```

| 项 | 内容 |
| --- | --- |
| 端点 | `/libvolcengine` |
| 入口 | `post_chat`（`src/chat/ffi.rs`） |
| 配置前缀 | `volcengine_app_*` |
| 目录 | `src/chat/` FFI、`src/utils/` SDK 与 `setting/cjson/db/errcode` |

### 配置

`setup.json` 通过 `info_lib` 写入以下 `setting` key（全部必填，缺失返回 `500202`）：

| key | 说明 | 默认值 |
| --- | --- | --- |
| `volcengine_app_key` | API Key | 占位符，必须替换 |
| `volcengine_app_base_url` | API 基础地址 | `https://ark.cn-beijing.volces.com/api/v3` |
| `volcengine_app_model` | 默认模型 | `doubao-seed-1-6` |
| `volcengine_app_max_tokens` | 单次最大 token | `4096` |
| `volcengine_app_temperature` | 采样温度 | `0.7` |
| `volcengine_app_system_prompt` | system 提示词 | `你是一个乐于助人的中文 AI 助手。` |
| `volcengine_app_thinking` | 思考模式 | `disabled`（`enabled` / `disabled` / `auto`） |

### 请求

输入兼容纯文本 prompt 或 JSON 对象：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `prompt` | string | 单轮输入；`messages` 为空时作为 user 消息 |
| `messages` | array | 多轮消息 `{role, content}`；非空时优先于 `prompt` |
| `system` | string | 请求级 system；优先级：messages 中已有 system > 请求 system > setting |
| `model` | string | 覆盖 setting 中的默认模型 / 推理接入点 |
| `max_tokens` / `temperature` | number | 覆盖 setting |
| `thinking` | object / string | `{ "type": "enabled" \| "disabled" \| "auto" }` |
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
