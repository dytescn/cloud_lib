use volcengine::{ChatCompletionRequest, Client};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::from_env()?;
    let request = ChatCompletionRequest::new(
        std::env::var("ARK_ENDPOINT_ID").unwrap_or_else(|_| "doubao-seed-1-6".into()),
    )
    .user("请写一首关于秋天的短诗");

    let mut stream = client.create_chat_completion_stream(&request)?;
    while let Some(chunk) = stream.recv()? {
        for choice in chunk.choices {
            if let Some(reasoning) = choice.delta.reasoning_content {
                print!("{reasoning}");
            }
            print!("{}", choice.delta.content);
        }
    }
    println!();
    Ok(())
}
