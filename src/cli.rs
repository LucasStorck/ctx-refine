use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::commands;

#[derive(Parser)]
#[command(version, about = "Refina sessões longas de IA")]
pub struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Subcommand)]
enum Command {
  /// Mostra a contagem de mensagens e tokens de uma sessão
  Stats { session: PathBuf },
  /// Cria uma cópia da sessão sem o ruído; o original não muda
  Clean {
    session: PathBuf,
    /// Onde gravar a cópia [padrão: ao lado do original]
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Só mostra o que seria cortado
    #[arg(long)]
    dry_run: bool,
  },
}

impl Cli {
  pub fn run(self) -> Result<()> {
    match self.command {
      Command::Stats { session } => commands::stats::run(&session),
      Command::Clean {
        session,
        output,
        dry_run,
      } => commands::clean::run(&session, output, dry_run),
    }
  }
}
