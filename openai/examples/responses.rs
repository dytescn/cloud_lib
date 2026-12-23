use openai::{Client, ResponsesInput, ResponsesInputItem, ResponsesRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::from_env()?;
    let request = ResponsesRequest::new(
        std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4.1".into()),
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("总结一下 Rust 的优势")]),
    );
    let response = client.create_responses(&request)?;
    println!("{}", response.output_text());
    Ok(())
}
