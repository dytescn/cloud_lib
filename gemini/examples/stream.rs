use gemini::{Client, GenerateContentRequest};

fn main() -> Result<(), gemini::Error> {
    let client = Client::from_env()?;
    let request = GenerateContentRequest::new().user("请写一首关于秋天的短诗");

    let mut stream = client.stream_generate_content("gemini-2.5-flash", &request)?;
    while let Some(chunk) = stream.recv()? {
        print!("{}", chunk.text());
    }
    println!();
    Ok(())
}
