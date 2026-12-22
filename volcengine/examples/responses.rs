use volcengine::{Client, ResponsesInput, ResponsesInputItem, ResponsesRequest};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::from_env()?;
    let request = ResponsesRequest::new(
        std::env::var("ARK_ENDPOINT_ID").unwrap_or_else(|_| "doubao-seed-1-6".into()),
        ResponsesInput::Items(vec![ResponsesInputItem::user_text("总结一下 Rust 的优势")]),
    );
    let response = client.create_responses(&request)?;
    println!("{}", response.output_text());
    Ok(())
}
