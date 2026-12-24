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
}

impl Cli {
    pub fn run(self) -> Result<()> {
        match self.command {
            Command::Stats { session } => commands::stats::run(&session),
        }
    }
}
