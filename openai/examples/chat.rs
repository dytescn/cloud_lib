use openai::{ChatCompletionRequest, Client};

fn main() -> Result<(), openai::Error> {
    let client = Client::from_env()?;
    let request = ChatCompletionRequest::new(
        std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4.1-mini".into()),
    )
    .system("你是乐于助人的 AI 助手")
    .user("用一句话介绍 Rust")
    .temperature(0.7);

    let response = client.create_chat_completion(&request)?;
    println!("{}", response.first_text().unwrap_or_default());
    Ok(())
}
