use crate::model::{MessageKind, PruneStats, SessionMessage};
use std::collections::HashSet;

const MIN_DEDUP_CHARS: usize = 200;
const MAX_LINES: usize = 80;
const HEAD_LINES: usize = 20;
const TAIL_LINES: usize = 40;
const MAX_BYTES: usize = 8 * 1024;

const DEDUPLICATE_MARKER: &str = "[output omitted: identical to a later one]";

pub fn prune(messages: &mut [SessionMessage]) -> PruneStats {
    let mut stats = PruneStats {
        tokens_before: total_tokens(messages),
        ..Default::default()
    };

    stats.deduplicated = deduplicate(messages);

    for output in tool_outputs(messages) {
        if let Some(shorter) = truncate(output) {
            *output = shorter;
            stats.truncated += 1;
        }
        if let Some(marker) = omit_oversized(output) {
            *output = marker;
            stats.dropped += 1;
        }
    }

    stats.tokens_after = total_tokens(messages);
    stats
}

fn total_tokens(messages: &[SessionMessage]) -> usize {
    messages.iter().map(SessionMessage::estimated_tokens).sum()
}

fn tool_outputs(messages: &mut [SessionMessage]) -> impl DoubleEndedIterator<Item = &mut String> {
    messages
        .iter_mut()
        .filter_map(|message| match &mut message.kind {
            MessageKind::ToolResult { output, .. } => Some(output),
            _ => None,
        })
}

/// Percorre de trás para frente: a primeira vez que um texto aparece é a
/// ocorrência mais recente, que deve ficar.
fn deduplicate(messages: &mut [SessionMessage]) -> usize {
    let mut seen = HashSet::new();
    let mut count = 0;

    for output in tool_outputs(messages).rev() {
        let key = output.trim().to_string();
        if key.chars().count() < MIN_DEDUP_CHARS {
            continue;
        }

        if !seen.insert(key) {
            *output = DEDUPLICATE_MARKER.to_string();
            count += 1;
        }
    }

    count
}

/// Devolve `None` quando não vale a pena cortar.
fn truncate(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= MAX_LINES {
        return None;
    }

    let omitted = lines.len() - HEAD_LINES - TAIL_LINES;
    let marker = format!("[...omitted {omitted} lines...]");

    let mut kept = lines[..HEAD_LINES].to_vec();
    kept.push(&marker);
    kept.extend(&lines[lines.len() - TAIL_LINES..]);
    let shorter = kept.join("\n");
    (shorter.chars().count() < text.chars().count()).then_some(shorter)
}

fn omit_oversized(text: &str) -> Option<String> {
    (text.len() > MAX_BYTES).then(|| format!("[output omitted: too long ({} bytes)]", text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Role;

    fn numbered_lines(count: usize) -> String {
        (1..=count)
            .map(|n| format!("linha {n}"))
            .collect::<Vec<String>>()
            .join("\n")
    }

    #[test]
    fn trunca_somente_acima_do_limite() {
        assert_eq!(truncate(&numbered_lines(79)), None);
        assert_eq!(truncate(&numbered_lines(80)), None);

        let text = truncate(&numbered_lines(81)).unwrap();
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(lines.len(), 61);
        assert_eq!(lines[19], "linha 20");
        assert_eq!(lines[20], "[...omitted 21 lines...]");
        assert_eq!(lines[21], "linha 42");
        assert_eq!(lines[60], "linha 81");
    }

    fn result(output: &str) -> SessionMessage {
        SessionMessage {
            role: Role::User,
            kind: MessageKind::ToolResult {
                call_id: "t1".to_string(),
                output: output.to_string(),
                is_error: false,
            },
        }
    }

    fn output(message: &SessionMessage) -> &str {
        match &message.kind {
            MessageKind::ToolResult { output, .. } => output,
            _ => panic!("esperava um resultado"),
        }
    }

    #[test]
    fn nao_trunca_se_o_texto_ficaria_maior() {
        let mut messages = [result(&"\n".repeat(81))];

        let stats = prune(&mut messages);

        assert_eq!(stats.truncated, 0);
        assert!(stats.tokens_after <= stats.tokens_before);
    }

    #[test]
    fn mantem_so_a_ultima_saida_repetida() {
        let text = "x".repeat(MIN_DEDUP_CHARS);
        let with_spaces = format!("{text}\n");
        let mut messages = [result(&with_spaces), result("outra"), result(&text)];

        let stats = prune(&mut messages);

        assert_eq!(output(&messages[0]), DEDUPLICATE_MARKER);
        assert_eq!(output(&messages[1]), "outra");
        assert_eq!(output(&messages[2]), text);
        assert_eq!(stats.deduplicated, 1);
    }

    #[test]
    fn nao_deduplica_saida_curta() {
        let text = "x".repeat(MIN_DEDUP_CHARS - 1);
        let mut messages = [result(&text), result(&text)];

        assert_eq!(prune(&mut messages).deduplicated, 0);
        assert_eq!(output(&messages[0]), text);
    }

    #[test]
    fn descarta_somente_acima_do_tamanho_maximo() {
        let mut messages = [
            result(&"x".repeat(MAX_BYTES)),
            result(&"y".repeat(MAX_BYTES + 1)),
        ];

        let stats = prune(&mut messages);

        assert_eq!(output(&messages[0]).len(), MAX_BYTES);
        assert_eq!(
            output(&messages[1]),
            "[output omitted: too long (8193 bytes)]"
        );
        assert_eq!(stats.dropped, 1);
    }

    #[test]
    fn nao_altera_texto_do_usuario() {
        let text = numbered_lines(500);
        let mut messages = [SessionMessage {
            role: Role::User,
            kind: MessageKind::Text(text.clone()),
        }];

        let stats = prune(&mut messages);

        assert!(matches!(&messages[0].kind, MessageKind::Text(t) if *t == text));
        assert_eq!(stats.tokens_before, stats.tokens_after);
    }

    #[test]
    fn podar_de_novo_nao_muda_nada() {
        let long = numbered_lines(500);
        let mut messages = [
            result(&long),
            result(&long),
            result(&"x".repeat(MAX_BYTES + 1)),
        ];

        let first = prune(&mut messages);
        let second = prune(&mut messages);

        assert!(first.tokens_after < first.tokens_before);
        assert_eq!(second.tokens_before, second.tokens_after);
        assert_eq!(
            (second.deduplicated, second.truncated, second.dropped),
            (0, 0, 0)
        );
    }
}
