use volcengine::{ChatCompletionRequest, Client, Thinking};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::from_env()?;
    let request = ChatCompletionRequest::new(
        std::env::var("ARK_ENDPOINT_ID").unwrap_or_else(|_| "doubao-seed-1-6".into()),
    )
    .system("你是乐于助人的 AI 助手")
    .user("用一句话介绍火山引擎方舟")
    .thinking(Thinking::enabled());

    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
