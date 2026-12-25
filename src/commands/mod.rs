pub mod clean;
pub mod stats;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::model::PruneStats;
use crate::parser::{self, ParsedSession};

fn read_text(path: &Path) -> Result<String> {
  let bytes = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
  // Replaces invalid bytes with `�` instead of refusing the whole file.
  Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_session(text: &str, path: &Path) -> Result<ParsedSession> {
  let session = parser::parse(text);
  if session.messages.is_empty() {
    bail!("no messages found in {}", path.display());
  }
  Ok(session)
}

fn prune_report(pruned: &PruneStats) -> String {
  [
    format!(
      "After pruning:           {} ({:.1}% smaller)",
      pruned.tokens_after,
      pruned.reduction_percent()
    ),
    format!("  repeated:              {}", pruned.deduplicated),
    format!("  truncated:             {}", pruned.truncated),
    format!("  dropped:               {}", pruned.dropped),
  ]
  .join("\n")
}

fn warn_invalid_entries(session: &ParsedSession) {
  if session.invalid_lines > 0 {
    eprintln!("warning: {} invalid line(s)", session.invalid_lines);
  }
  if session.invalid_blocks > 0 {
    eprintln!("warning: {} invalid block(s)", session.invalid_blocks);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn invalid_byte_does_not_prevent_reading() {
    let name = format!("ctx-refine-utf8-{}.jsonl", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::write(
      &path,
      b"{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n\xff\xfe\n",
    )
    .unwrap();

    let text = read_text(&path);
    fs::remove_file(&path).unwrap();
    let session = parse_session(&text.unwrap(), &path).unwrap();

    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.invalid_lines, 1);
  }
}
