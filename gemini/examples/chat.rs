use gemini::{Client, GenerateContentRequest, GenerationConfig};

fn main() -> Result<(), gemini::Error> {
    let client = Client::from_env()?;
    let request = GenerateContentRequest::new()
        .system_instruction("你是乐于助人的 AI 助手")
        .user("用一句话介绍 Rust")
        .generation_config(GenerationConfig::new().temperature(0.7));

    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("{}", response.text());
    Ok(())
}
