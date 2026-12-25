pub mod clean;
pub mod stats;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::model::PruneStats;
use crate::parser::{self, ParsedSession};

fn read_text(path: &Path) -> Result<String> {
  let bytes = fs::read(path).with_context(|| format!("não consegui ler {}", path.display()))?;
  // Troca bytes inválidos por `�` em vez de recusar o arquivo inteiro.
  Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_session(text: &str, path: &Path) -> Result<ParsedSession> {
  let session = parser::parse(text);
  if session.messages.is_empty() {
    bail!("nenhuma mensagem encontrada em {}", path.display());
  }
  Ok(session)
}

fn prune_report(pruned: &PruneStats) -> String {
  [
    format!(
      "Depois da poda:          {} (redução de {:.1}%)",
      pruned.tokens_after,
      pruned.reduction_percent()
    ),
    format!("  repetidos:             {}", pruned.deduplicated),
    format!("  truncados:             {}", pruned.truncated),
    format!("  descartados:           {}", pruned.dropped),
  ]
  .join("\n")
}

fn warn_invalid_entries(session: &ParsedSession) {
  if session.invalid_lines > 0 {
    eprintln!("aviso: {} linha(s) inválida(s)", session.invalid_lines);
  }
  if session.invalid_blocks > 0 {
    eprintln!("aviso: {} bloco(s) inválido(s)", session.invalid_blocks);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn byte_invalido_nao_impede_a_leitura() {
    let name = format!("ctx-refine-utf8-{}.jsonl", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::write(
      &path,
      b"{\"type\":\"user\",\"message\":{\"content\":\"oi\"}}\n\xff\xfe\n",
    )
    .unwrap();

    let text = read_text(&path);
    fs::remove_file(&path).unwrap();
    let session = parse_session(&text.unwrap(), &path).unwrap();

    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.invalid_lines, 1);
  }
}
