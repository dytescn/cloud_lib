use openai::{ChatCompletionRequest, Client};

fn main() -> Result<(), openai::Error> {
    let client = Client::from_env()?;
    let request = ChatCompletionRequest::new(
        std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4.1-mini".into()),
    )
    .user("请写一首关于秋天的短诗");

    let mut stream = client.create_chat_completion_stream(&request)?;
    while let Some(chunk) = stream.recv()? {
        for choice in chunk.choices {
            if let Some(content) = choice.delta.content {
                print!("{content}");
            }
        }
    }
    println!();
    Ok(())
}
