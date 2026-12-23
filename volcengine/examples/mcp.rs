use volcengine::{
    Client, McpTool, RequestOptions, ResponsesInput, ResponsesInputItem, ResponsesRequest,
};

fn main() -> Result<(), volcengine::Error> {
    let client = Client::from_env()?;
    let model = std::env::var("ARK_ENDPOINT_ID").unwrap_or_else(|_| "doubao-seed-1-6".into());
    let options = RequestOptions::new().mcp_beta();

    let tool =
        McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp").server_description("test desc");

    // 第 1 轮：调用 MCP 工具，可能返回 mcp_approval_request 等待审批。
    let request = ResponsesRequest::new(
        model.clone(),
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(tool.clone());

    let response = client.create_responses_with(&request, &options)?;
    println!("response id: {}", response.id);

    if let Some(approval) = response.mcp_approval_request() {
        println!(
            "approval request id={:?} server={} tool={} arguments={}",
            approval.id(),
            approval.server_label,
            approval.name,
            approval.arguments
        );

        // 第 2 轮：回传审批结果。
        if let Some(approval_id) = approval.id() {
            let approval_request = ResponsesRequest::new(
                model.clone(),
                ResponsesInput::Items(vec![ResponsesInputItem::mcp_approval_response(
                    approval_id,
                    true,
                )]),
            )
            .mcp_tool(tool.clone())
            .previous_response_id(response.id.clone());

            let response2 = client.create_responses_with(&approval_request, &options)?;
            println!("{}", response2.output_text());
        }
    }

    // 不需要审批时可以直接设置 require_approval = "never"。
    let no_approval_tool = McpTool::new("deepwiki", "https://mcp.deepwiki.com/mcp")
        .server_description("test desc")
        .require_approval_never();
    let request3 = ResponsesRequest::new(
        model,
        ResponsesInput::Items(vec![ResponsesInputItem::user_text(
            "查一下 mark3labs/mcp-go 这个仓库的结构",
        )]),
    )
    .mcp_tool(no_approval_tool);

    let response3 = client.create_responses_with(&request3, &options)?;
    println!("{}", response3.output_text());

    Ok(())
}
