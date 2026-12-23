# deepseek

DeepSeek 文本对话插件。Rust `cdylib`，通过 cyctron 的 `/libdeepseek` 端点导出
`post_chat`，使用 DeepSeek 的 Anthropic 兼容接口。

## 包信息

| 项 | 内容 |
| --- | --- |
| 包名 | `deepseek` |
| uuid | `c39f6e4d-042a-4b3e-bc8d-2a7c3336736c` |
| 类型 | `sys` |
| 端点 | `/libdeepseek` |
| 入口 | `post_chat` |
| 依赖 | `info_lib` |
| 配置前缀 | `deepseek_app_*` |

## 配置

`setup.json` 通过 `info_lib` 写入以下 `setting` key：

| key | 说明 | 默认值 |
| --- | --- | --- |
| `deepseek_app_key` | API Key | 占位符，必须替换 |
| `deepseek_app_base_url` | Anthropic 兼容端点 | `https://api.deepseek.com/anthropic` |
| `deepseek_app_model` | 默认模型 | `deepseek-flash` |
| `deepseek_app_max_tokens` | 单次最大 token | `4096` |
| `deepseek_app_temperature` | 采样温度 | `0.7` |
| `deepseek_app_system_prompt` | system 提示词 | `你是一个乐于助人的中文 AI 助手。` |
| `deepseek_app_thinking` | 思考模式 | `disabled` |
| `deepseek_app_reasoning_effort` | 推理强度 | `high` |

> `system` 优先级：请求 `system` > `deepseek_app_system_prompt`；
> `messages` 首条已经是 system 时不重复插入。

## 请求

```http
POST http://127.0.0.1:44944/libdeepseek
Content-Type: application/libary
FFI-Symbol: chat
```

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `prompt` | string | 单轮输入；`messages` 为空时作为 user 消息 |
| `messages` | array | 多轮消息：`{role, content}`；非空时优先于 `prompt` |
| `system` | string | 请求级 system；未传时回落 `deepseek_app_system_prompt` |
| `model` | string | 覆盖 setting 中的模型 |
| `max_tokens` | number | 覆盖 setting |
| `temperature` | number | 覆盖 setting |
| `thinking` | object | `{ "type": "enabled" \| "disabled" }` |
| `reasoning_effort` | string | `high` / `max` |
| `session_id` | string | 业务会话标识；仅回显 |

统一规则：

1. `messages` 非空时使用 `messages`，忽略 `prompt`；
2. `messages` 为空时回落 `prompt`，自动构造一条 user 消息；
3. 两者都没有有效内容时返回 `400102`。

## 响应

```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "content": "模型回复",
    "id": "msg_xxx",
    "model": "deepseek-flash",
    "stop_reason": "end_turn",
    "usage": {},
    "session_id": null
  }
}
```

供应商未返回的字段输出 `null`。与 `siliconflow_t2t` 保持同一响应结构。

## 错误码

| 码 | 含义 |
| --- | --- |
| `400101` | 请求 JSON 解析失败 |
| `400102` | `prompt` / `messages` 没有有效内容 |
| `500100` | 运行时创建失败 |
| `500101` | 读取配置或调用 DeepSeek 失败 |
| `500102` | 上游 API 返回错误 |
| `500103` | 上游响应解析失败 |
| `500104` | 上游返回空内容 |
| `500900` | `json_out` 为空 |
| `500901` | 响应超过 1 MiB |

## 构建与测试

```bash
cargo build --release
cargo test
```

HTTP 调用复用全局 `ureq::Agent`（keep-alive 连接池），并对 429/5xx 与网络错误自动重试（支持 `Retry-After` 响应头，默认重试 2 次）。

发布产物与版本由 `dytes.json` 管理；真实调用需要在 `info.db` 中配置
`deepseek_app_key`，并启动 cyctron。

## API 文档

- [统一调用协议](docs/protocol.md)
- [Chat Completions API](docs/create-chat-completion.md)
- [图像理解](docs/vision.md)
- [思考模式](docs/thinking_mode.md)
- [多轮对话](docs/multi_round_chat.md)
- [对话前缀续写](docs/chat_prefix_completion.md)
- [FIM 补全](docs/fim_completion.md)
- [JSON Output](docs/json_mode.md)
- [Tool Calls](docs/tool_calls.md)
- [Files API](docs/files_api.md)
- [文档索引与来源](docs/README.md)
