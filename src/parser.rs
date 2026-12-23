use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;

use crate::model::{MessageKind, Role, SessionMessage};

/// Inícios de textos que o Claude Code grava como se fossem do usuário.
/// É uma lista fechada: outras tags, como `<pasted_content>`, são do usuário.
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
    /// Cada bloco é convertido depois, para um inválido não descartar os outros.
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
        /// Pode faltar ou vir como `null`.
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

pub fn parse_file(path: &Path) -> Result<ParsedSession> {
    let bytes = fs::read(path).with_context(|| format!("não consegui ler {}", path.display()))?;
    // Troca bytes inválidos por `�` em vez de recusar o arquivo inteiro.
    let session = parse(&String::from_utf8_lossy(&bytes));
    if session.messages.is_empty() {
        bail!("nenhuma mensagem encontrada em {}", path.display());
    }
    Ok(session)
}

fn parse(text: &str) -> ParsedSession {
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

fn result_text(content: &Value) -> String {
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
    fn le_sessao_normal() {
        let session = parse(include_str!("../exemplos/sessao.jsonl"));

        assert_eq!(session.messages.len(), 5);
        assert_eq!(session.invalid_lines, 0);
        assert_eq!(session.invalid_blocks, 0);
        assert_eq!(session.messages[0].role, Role::User);

        let MessageKind::ToolCall { id, name, input } = &session.messages[2].kind else {
            panic!("esperava uma chamada de ferramenta");
        };
        assert_eq!(id, "t1");
        assert_eq!(name, "Bash");
        assert_eq!(input["command"], "cargo test");

        let MessageKind::ToolResult {
            call_id, is_error, ..
        } = &session.messages[3].kind
        else {
            panic!("esperava um resultado");
        };
        assert_eq!(call_id, "t1");
        assert!(is_error);
    }

    #[test]
    fn ignora_tipo_desconhecido_e_conta_linha_invalida() {
        let text = r#"{"type":"user","message":{"content":"oi"}}
{"type":"novidade","message":{"content":[{"type":"text","text":"duplicado"}]}}
{quebrada"#;

        let session = parse(text);

        assert_eq!(texts(&session), ["oi"]);
        assert_eq!(session.invalid_lines, 1);
    }

    #[test]
    fn aceita_conteudo_em_texto_e_em_lista() {
        let text = r#"{"type":"user","message":{"content":"direto"}}
{"type":"user","message":{"content":[{"type":"text","text":"em lista"}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a"},{"type":"image"},{"type":"text","text":"b"}]}]}}"#;

        let session = parse(text);

        assert_eq!(texts(&session), ["direto", "em lista"]);
        assert!(matches!(
            &session.messages[2].kind,
            MessageKind::ToolResult { output, .. } if output == "a\nb"
        ));
    }

    #[test]
    fn pula_entradas_que_nao_sao_da_conversa() {
        let text = r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}
{"type":"assistant","isSidechain":true,"message":{"content":"subagente"}}
{"type":"user","isCompactSummary":true,"message":{"content":"resumo"}}
{"type":"user","isMeta":false,"message":{"content":"oi"}}"#;

        let session = parse(text);

        assert_eq!(texts(&session), ["oi"]);
        assert_eq!(session.invalid_lines, 0);
    }

    #[test]
    fn pula_texto_automatico_mas_mantem_o_do_usuario() {
        let text = r#"{"type":"user","message":{"content":"<command-name>/clear</command-name>"}}
{"type":"user","message":{"content":"<local-command-stdout>ok</local-command-stdout>"}}
{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}
{"type":"user","message":{"content":"<pasted_content>log</pasted_content>"}}
{"type":"assistant","message":{"content":"<command-name> é uma tag"}}"#;

        let session = parse(text);

        assert_eq!(
            texts(&session),
            [
                "<pasted_content>log</pasted_content>",
                "<command-name> é uma tag"
            ]
        );
    }

    #[test]
    fn bloco_invalido_nao_descarta_os_outros() {
        let text = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"importante"},{"type":"tool_use","name":"X"}]}}"#;

        let session = parse(text);

        assert_eq!(texts(&session), ["importante"]);
        assert_eq!(session.invalid_blocks, 1);
        assert_eq!(session.invalid_lines, 0);
    }

    #[test]
    fn is_error_nulo_ou_ausente_nao_e_erro() {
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
    fn arquivo_vazio_nao_tem_mensagens() {
        let session = parse("");

        assert!(session.messages.is_empty());
        assert_eq!(session.invalid_lines, 0);
    }

    #[test]
    fn byte_invalido_nao_impede_a_leitura() {
        let name = format!("ctx-refine-utf8-{}.jsonl", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::write(
            &path,
            b"{\"type\":\"user\",\"message\":{\"content\":\"oi\"}}\n\xff\xfe\n",
        )
        .unwrap();

        let result = parse_file(&path);
        fs::remove_file(&path).unwrap();
        let session = result.unwrap();

        assert_eq!(texts(&session), ["oi"]);
        assert_eq!(session.invalid_lines, 1);
    }
}
