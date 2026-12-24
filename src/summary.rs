use crate::model::{MessageKind, Role, SessionMessage};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SessionSummary {
    pub user_texts: usize,
    pub assistant_texts: usize,
    pub tool_calls: usize,
    pub tool_results: usize,
    pub failed_results: usize,
    pub total_tokens: usize,
    pub result_tokens: usize,
}

impl SessionSummary {
    pub fn from_messages(messages: &[SessionMessage]) -> Self {
        let mut summary = Self::default();
        for message in messages {
            summary.add(message);
        }
        summary
    }

    fn add(&mut self, message: &SessionMessage) {
        let tokens = message.estimated_tokens();
        self.total_tokens += tokens;

        match &message.kind {
            MessageKind::Text(_) => match message.role {
                Role::User => self.user_texts += 1,
                Role::Assistant => self.assistant_texts += 1,
            },
            MessageKind::ToolCall { .. } => self.tool_calls += 1,
            MessageKind::ToolResult { is_error, .. } => {
                self.tool_results += 1;
                self.failed_results += usize::from(*is_error);
                self.result_tokens += tokens;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: Role, kind: MessageKind) -> SessionMessage {
        SessionMessage { role, kind }
    }

    fn result(output: &str, is_error: bool) -> SessionMessage {
        message(
            Role::User,
            MessageKind::ToolResult {
                call_id: "t1".to_string(),
                output: output.to_string(),
                is_error,
            },
        )
    }

    #[test]
    fn conta_cada_tipo_de_mensagem() {
        let messages = [
            message(Role::User, MessageKind::Text("a".repeat(4))),
            message(Role::Assistant, MessageKind::Text("b".repeat(8))),
            result(&"c".repeat(12), false),
            result(&"d".repeat(16), true),
        ];

        assert_eq!(
            SessionSummary::from_messages(&messages),
            SessionSummary {
                user_texts: 1,
                assistant_texts: 1,
                tool_calls: 0,
                tool_results: 2,
                failed_results: 1,
                total_tokens: 10,
                result_tokens: 7,
            }
        );
    }
}
