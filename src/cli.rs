use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::commands;

#[derive(Parser)]
#[command(version, about = "Removes noise from long AI coding sessions")]
pub struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Subcommand)]
enum Command {
  /// Show message and token counts for a session
  Stats { session: PathBuf },
  /// Create a copy of a session without the noise; the original is not changed
  Clean {
    session: PathBuf,
    /// Where to write the copy [default: next to the original]
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Only show what would be removed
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
