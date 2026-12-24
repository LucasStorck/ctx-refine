use std::path::Path;

use anyhow::Result;

use super::{load_session, warn_invalid_entries};
use crate::model::PruneStats;
use crate::prune::prune;
use crate::summary::SessionSummary;

pub fn run(path: &Path) -> Result<()> {
    let mut session = load_session(path)?;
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
