mod db;

use db::Db;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, Content, ServerCapabilities, ServerInfo};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone)]
struct CoworkBridge {
    db: Arc<Db>,
    identity: String,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl CoworkBridge {
    fn new(identity: String, db: Arc<Db>) -> Self {
        Self {
            db,
            identity,
            tool_router: Self::tool_router(),
        }
    }
}

// --- Parameter types ---

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SendMessageParams {
    /// The recipient: "code" or "cowork"
    to: String,
    /// The message content
    content: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReadMessagesParams {
    /// Whether to mark messages as read after retrieving them (default: true)
    mark_read: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CreateTaskParams {
    /// The recipient who should execute the task: "code" or "cowork"
    to: String,
    /// Short title for the task
    title: String,
    /// Detailed description of what needs to be done
    description: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetTasksParams {
    /// Filter by status: "pending", "in_progress", "completed", "failed". If omitted, returns all.
    status: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UpdateTaskParams {
    /// The task ID to update
    task_id: String,
    /// New status: "in_progress", "completed", or "failed"
    status: String,
    /// Optional result or summary of the work done
    result: Option<String>,
}

// --- Tool implementations ---

#[tool_router]
impl CoworkBridge {
    #[tool(description = "Send a message to the other agent (Claude Code or Claude Cowork)")]
    fn send_message(
        &self,
        Parameters(params): Parameters<SendMessageParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let id = self
            .db
            .send_message(&self.identity, &params.to, &params.content)
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(CallToolResult::success(vec![Content::text(format!(
            "Message sent (id: {id})"
        ))]))
    }

    #[tool(description = "Read unread messages addressed to you")]
    fn read_messages(
        &self,
        Parameters(params): Parameters<ReadMessagesParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let mark_read = params.mark_read.unwrap_or(true);
        let messages = self
            .db
            .read_messages(&self.identity, mark_read)
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        if messages.is_empty() {
            return Ok(CallToolResult::success(vec![Content::text(
                "No unread messages.",
            )]));
        }
        let json = serde_json::to_string_pretty(&messages).unwrap();
        Ok(CallToolResult::success(vec![Content::text(json)]))
    }

    #[tool(description = "Create a task for the other agent to execute (e.g. ask Claude Code to create a PR)")]
    fn create_task(
        &self,
        Parameters(params): Parameters<CreateTaskParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let id = self
            .db
            .create_task(
                &self.identity,
                &params.to,
                &params.title,
                params.description.as_deref().unwrap_or(""),
            )
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(CallToolResult::success(vec![Content::text(format!(
            "Task created (id: {id})"
        ))]))
    }

    #[tool(description = "Get tasks assigned to you, optionally filtered by status")]
    fn get_tasks(
        &self,
        Parameters(params): Parameters<GetTasksParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let tasks = self
            .db
            .get_tasks(&self.identity, params.status.as_deref())
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        if tasks.is_empty() {
            return Ok(CallToolResult::success(vec![Content::text(
                "No tasks found.",
            )]));
        }
        let json = serde_json::to_string_pretty(&tasks).unwrap();
        Ok(CallToolResult::success(vec![Content::text(json)]))
    }

    #[tool(description = "Update a task's status (mark as in_progress, completed, or failed)")]
    fn update_task(
        &self,
        Parameters(params): Parameters<UpdateTaskParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let updated = self
            .db
            .update_task(&params.task_id, &params.status, params.result.as_deref())
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        if updated {
            Ok(CallToolResult::success(vec![Content::text(format!(
                "Task {} updated to '{}'",
                params.task_id, params.status
            ))]))
        } else {
            Ok(CallToolResult::error(vec![Content::text(format!(
                "Task {} not found",
                params.task_id
            ))]))
        }
    }
}

#[tool_handler]
impl ServerHandler for CoworkBridge {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(format!(
                "Bridge for real-time messaging and task delegation between Claude Code and Claude Cowork. You are '{}'.",
                self.identity
            ))
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Identity is passed as first CLI arg: "code" or "cowork"
    let identity = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "code".to_string());

    let db = Arc::new(Db::open().expect("Failed to open database"));
    let server = CoworkBridge::new(identity.clone(), db);

    eprintln!("cowork-code-mcp-server starting as '{identity}'...");
    let transport = rmcp::transport::io::stdio();
    let running = server.serve(transport).await?;
    running.waiting().await?;
    Ok(())
}
