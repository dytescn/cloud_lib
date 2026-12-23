use gemini::{Client, GenerateContentRequest, McpServer, Tool};

fn main() -> Result<(), gemini::Error> {
    let client = Client::from_env()?;
    let server = McpServer::new("deepwiki", "https://mcp.deepwiki.com/mcp").header("X-Test", "1");
    let request = GenerateContentRequest::new()
        .user("查一下 mark3labs/mcp-go 这个仓库的结构")
        .tools(vec![Tool::mcp_server(server)]);

    let response = client.generate_content("gemini-2.5-flash", &request)?;
    println!("{}", response.text());
    Ok(())
}
