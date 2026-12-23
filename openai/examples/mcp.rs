use openai::{Client, McpTool, ResponsesInput, ResponsesInputItem, ResponsesRequest};

fn main() -> Result<(), openai::Error> {
    let client = Client::from_env()?;
    let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4.1".into());

    let tool =
        McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp").server_description("test desc");

    let request = ResponsesRequest::new(
        model.clone(),
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(tool.clone());

    let response = client.create_responses(&request)?;
    println!("response id: {}", response.id);

    if let Some(approval) = response.mcp_approval_request() {
        println!(
            "approval request id={:?} server={} tool={} arguments={}",
            approval.id(),
            approval.server_label,
            approval.name,
            approval.arguments
        );
        if let Some(approval_id) = approval.id() {
            let approval_request = ResponsesRequest::new(
                model,
                ResponsesInput::Items(vec![ResponsesInputItem::mcp_approval_response(
                    approval_id,
                    true,
                )]),
            )
            .mcp_tool(tool)
            .previous_response_id(response.id.clone());
            let response2 = client.create_responses(&approval_request)?;
            println!("{}", response2.output_text());
        }
    }

    Ok(())
}
