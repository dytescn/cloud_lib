use gemini::{Client, Content, EmbedContentRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::from_env()?;
    let request = EmbedContentRequest::new(Content::text("你好"))
        .task_type("RETRIEVAL_QUERY")
        .output_dimensionality(768);
    let response = client.embed_content("text-embedding-004", &request)?;
    println!("{} dimensions", response.embedding.values.len());
    Ok(())
}
