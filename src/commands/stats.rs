use std::path::Path;

use anyhow::Result;

use super::{parse_session, prune_report, read_text, warn_invalid_entries};
use crate::model::PruneStats;
use crate::prune::prune;
use crate::summary::SessionSummary;

pub fn run(path: &Path) -> Result<()> {
  let mut session = parse_session(&read_text(path)?, path)?;
  let summary = SessionSummary::from_messages(&session.messages);
  let pruned = prune(&mut session.messages);

  println!("{}", render(&summary, &pruned));
  warn_invalid_entries(&session);
  Ok(())
}

fn render(summary: &SessionSummary, pruned: &PruneStats) -> String {
  [
    format!("Textos do usuário:       {}", summary.user_texts),
    format!("Textos do assistente:    {}", summary.assistant_texts),
    format!("Chamadas de ferramenta:  {}", summary.tool_calls),
    format!(
      "Resultados:              {} ({} com erro)",
      summary.tool_results, summary.failed_results
    ),
    format!("Tokens (estimativa):     {}", summary.total_tokens),
    format!("  só em resultados:      {}", summary.result_tokens),
    String::new(),
    prune_report(pruned),
  ]
  .join("\n")
}
