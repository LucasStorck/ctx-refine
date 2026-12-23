mod model;
mod parser;

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Parser, Subcommand};

use model::{MessageKind, Role};

#[derive(Parser)]
#[command(version, about = "Refina sessões longas de IA")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Mostra a contagem de mensagens e tokens de uma sessão
    Stats { session: PathBuf },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Stats { session } => stats(&session),
    }
}

fn stats(path: &Path) -> Result<()> {
    let session = parser::parse_file(path)?;

    let (mut user, mut assistant, mut calls, mut results, mut errors) = (0, 0, 0, 0, 0);
    let mut total_tokens = 0;
    let mut result_tokens = 0;

    for message in &session.messages {
        let tokens = message.estimated_tokens();
        total_tokens += tokens;

        match &message.kind {
            MessageKind::Text(_) if message.role == Role::User => user += 1,
            MessageKind::Text(_) => assistant += 1,
            MessageKind::ToolCall { .. } => calls += 1,
            MessageKind::ToolResult { is_error, .. } => {
                results += 1;
                result_tokens += tokens;
                if *is_error {
                    errors += 1;
                }
            }
        }
    }

    println!("Textos do usuário:       {user}");
    println!("Textos do assistente:    {assistant}");
    println!("Chamadas de ferramenta:  {calls}");
    println!("Resultados:              {results} ({errors} com erro)");
    println!("Tokens (estimativa):     {total_tokens}");
    println!("  só em resultados:      {result_tokens}");

    if session.invalid_lines > 0 {
        eprintln!("aviso: {} linha(s) inválida(s)", session.invalid_lines);
    }
    if session.invalid_blocks > 0 {
        eprintln!("aviso: {} bloco(s) inválido(s)", session.invalid_blocks);
    }
    Ok(())
}
