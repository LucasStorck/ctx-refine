use serde::Deserialize;
use serde_json::Value;

use crate::model::{MessageKind, Role, SessionMessage};

/// Starts of texts that Claude Code records as if the user wrote them.
/// This is a closed list: other tags, such as `<pasted_content>`, are from the user.
const HARNESS_PREFIXES: [&str; 9] = [
  "<command-name>",
  "<command-message>",
  "<command-args>",
  "<local-command-",
  "<bash-input>",
  "<bash-stdout>",
  "<bash-stderr>",
  "<task-notification>",
  "[Request interrupted by user",
];

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Entry {
  User(RawEntry),
  Assistant(RawEntry),
  #[serde(other)]
  Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
  message: RawMessage,
  #[serde(default)]
  is_meta: bool,
  #[serde(default)]
  is_sidechain: bool,
  #[serde(default)]
  is_compact_summary: bool,
}

impl RawEntry {
  fn should_skip(&self) -> bool {
    self.is_meta || self.is_sidechain || self.is_compact_summary
  }
}

#[derive(Deserialize)]
struct RawMessage {
  content: Content,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
  Text(String),
  /// Each block is converted later, so an invalid one does not discard the others.
  Blocks(Vec<Value>),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Block {
  Text {
    text: String,
  },
  ToolUse {
    id: String,
    name: String,
    input: Value,
  },
  ToolResult {
    tool_use_id: String,
    #[serde(default)]
    content: Value,
    /// Can be missing or `null`.
    is_error: Option<bool>,
  },
  #[serde(other)]
  Other,
}

#[derive(Default)]
pub struct ParsedSession {
  pub messages: Vec<SessionMessage>,
  pub invalid_lines: usize,
  pub invalid_blocks: usize,
}

pub fn parse(text: &str) -> ParsedSession {
  let mut session = ParsedSession::default();

  for line in text.lines().filter(|line| !line.trim().is_empty()) {
    let (role, entry) = match serde_json::from_str::<Entry>(line) {
      Ok(Entry::User(entry)) => (Role::User, entry),
      Ok(Entry::Assistant(entry)) => (Role::Assistant, entry),
      Ok(Entry::Other) => continue,
      Err(_) => {
        session.invalid_lines += 1;
        continue;
      }
    };
    if !entry.should_skip() {
      add_messages(role, entry.message, &mut session);
    }
  }

  session
}

fn add_messages(role: Role, raw: RawMessage, session: &mut ParsedSession) {
  let blocks = match raw.content {
    Content::Text(text) => {
      add_block(role, Block::Text { text }, session);
      return;
    }
    Content::Blocks(blocks) => blocks,
  };

  for value in blocks {
    match serde_json::from_value(value) {
      Ok(block) => add_block(role, block, session),
      Err(_) => session.invalid_blocks += 1,
    }
  }
}

fn add_block(role: Role, block: Block, session: &mut ParsedSession) {
  let kind = match block {
    Block::Text { text } if role == Role::User && is_harness_text(&text) => return,
    Block::Text { text } => MessageKind::Text(text),
    Block::ToolUse { id, name, input } => MessageKind::ToolCall { id, name, input },
    Block::ToolResult {
      tool_use_id,
      content,
      is_error,
    } => MessageKind::ToolResult {
      call_id: tool_use_id,
      output: result_text(&content),
      is_error: is_error.unwrap_or(false),
    },
    Block::Other => return,
  };
  session.messages.push(SessionMessage { role, kind });
}

fn is_harness_text(text: &str) -> bool {
  let text = text.trim_start();
  HARNESS_PREFIXES
    .iter()
    .any(|prefix| text.starts_with(prefix))
}

pub(crate) fn result_text(content: &Value) -> String {
  match content {
    Value::String(text) => text.clone(),
    Value::Array(items) => items
      .iter()
      .filter_map(|item| item["text"].as_str())
      .collect::<Vec<_>>()
      .join("\n"),
    _ => String::new(),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn texts(session: &ParsedSession) -> Vec<&str> {
    session
      .messages
      .iter()
      .filter_map(|message| match &message.kind {
        MessageKind::Text(text) => Some(text.as_str()),
        _ => None,
      })
      .collect()
  }

  #[test]
  fn reads_a_normal_session() {
    let session = parse(include_str!("../examples/session.jsonl"));

    assert_eq!(session.messages.len(), 5);
    assert_eq!(session.invalid_lines, 0);
    assert_eq!(session.invalid_blocks, 0);
    assert_eq!(session.messages[0].role, Role::User);

    let MessageKind::ToolCall { id, name, input } = &session.messages[2].kind else {
      panic!("expected a tool call");
    };
    assert_eq!(id, "t1");
    assert_eq!(name, "Bash");
    assert_eq!(input["command"], "cargo test");

    let MessageKind::ToolResult {
      call_id, is_error, ..
    } = &session.messages[3].kind
    else {
      panic!("expected a tool result");
    };
    assert_eq!(call_id, "t1");
    assert!(is_error);
  }

  #[test]
  fn ignores_unknown_types_and_counts_invalid_lines() {
    let text = r#"{"type":"user","message":{"content":"hi"}}
{"type":"something-new","message":{"content":[{"type":"text","text":"duplicate"}]}}
{broken"#;

    let session = parse(text);

    assert_eq!(texts(&session), ["hi"]);
    assert_eq!(session.invalid_lines, 1);
  }

  #[test]
  fn accepts_text_and_list_content() {
    let text = r#"{"type":"user","message":{"content":"plain"}}
{"type":"user","message":{"content":[{"type":"text","text":"in a list"}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a"},{"type":"image"},{"type":"text","text":"b"}]}]}}"#;

    let session = parse(text);

    assert_eq!(texts(&session), ["plain", "in a list"]);
    assert!(matches!(
        &session.messages[2].kind,
        MessageKind::ToolResult { output, .. } if output == "a\nb"
    ));
  }

  #[test]
  fn skips_entries_outside_the_conversation() {
    let text = r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}
{"type":"assistant","isSidechain":true,"message":{"content":"subagent"}}
{"type":"user","isCompactSummary":true,"message":{"content":"summary"}}
{"type":"user","isMeta":false,"message":{"content":"hi"}}"#;

    let session = parse(text);

    assert_eq!(texts(&session), ["hi"]);
    assert_eq!(session.invalid_lines, 0);
  }

  #[test]
  fn skips_harness_text_but_keeps_user_text() {
    let text = r#"{"type":"user","message":{"content":"<command-name>/clear</command-name>"}}
{"type":"user","message":{"content":"<local-command-stdout>ok</local-command-stdout>"}}
{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}
{"type":"user","message":{"content":"<pasted_content>log</pasted_content>"}}
{"type":"assistant","message":{"content":"<command-name> is a tag"}}"#;

    let session = parse(text);

    assert_eq!(
      texts(&session),
      [
        "<pasted_content>log</pasted_content>",
        "<command-name> is a tag"
      ]
    );
  }

  #[test]
  fn invalid_block_does_not_discard_the_others() {
    let text = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"important"},{"type":"tool_use","name":"X"}]}}"#;

    let session = parse(text);

    assert_eq!(texts(&session), ["important"]);
    assert_eq!(session.invalid_blocks, 1);
    assert_eq!(session.invalid_lines, 0);
  }

  #[test]
  fn null_or_missing_is_error_is_not_an_error() {
    let text = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"x","is_error":null},{"type":"tool_result","tool_use_id":"t2","content":"y"}]}}"#;

    let session = parse(text);

    assert_eq!(session.messages.len(), 2);
    assert!(session.messages.iter().all(|message| matches!(
      message.kind,
      MessageKind::ToolResult {
        is_error: false,
        ..
      }
    )));
  }

  #[test]
  fn empty_file_has_no_messages() {
    let session = parse("");

    assert!(session.messages.is_empty());
    assert_eq!(session.invalid_lines, 0);
  }
}
