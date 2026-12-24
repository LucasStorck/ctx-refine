use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub enum MessageKind {
    Text(String),
    ToolCall {
        #[allow(dead_code, reason = "será lido pelo pruner")]
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        #[allow(dead_code, reason = "será lido pelo pruner")]
        call_id: String,
        output: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone)]
pub struct SessionMessage {
    pub role: Role,
    pub kind: MessageKind,
}

impl SessionMessage {
    pub fn estimated_tokens(&self) -> usize {
        let chars = match &self.kind {
            MessageKind::Text(text) => text.chars().count(),
            MessageKind::ToolCall { name, input, .. } => {
                name.chars().count() + input.to_string().chars().count()
            }
            MessageKind::ToolResult { output, .. } => output.chars().count(),
        };
        chars.div_ceil(4)
    }
}

#[derive(Debug, Default)]
pub struct PruneStats {
    pub tokens_before: usize,
    pub tokens_after: usize,
    pub deduplicated: usize,
    pub truncated: usize,
    pub dropped: usize,
}
