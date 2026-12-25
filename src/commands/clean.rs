use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use uuid::Uuid;

use super::{parse_session, prune_report, read_text, warn_invalid_entries};
use crate::prune::prune;
use crate::rewrite::rewrite;

pub fn run(path: &Path, output: Option<PathBuf>, dry_run: bool) -> Result<()> {
  let old_id = session_id(path)?;
  let text = read_text(path)?;
  let mut session = parse_session(&text, path)?;
  let pruned = prune(&mut session.messages);

  println!("Antes da poda:           {}", pruned.tokens_before);
  println!("{}", prune_report(&pruned));
  warn_invalid_entries(&session);

  if !pruned.changed() {
    println!("\nNada para limpar: nenhuma cópia foi criada.");
    return Ok(());
  }
  if dry_run {
    return Ok(());
  }

  let new_id = Uuid::new_v4().to_string();
  let target = output.unwrap_or_else(|| path.with_file_name(format!("{new_id}.jsonl")));
  let clean = rewrite(&text, &session.messages, old_id, &new_id);
  write_copy(path, &target, &clean)?;

  println!("\nCópia limpa: {}", target.display());
  println!("Para continuar, na pasta do projeto: claude --resume {new_id}");
  eprintln!("aviso: a cópia pode conter senhas e dados pessoais; não compartilhe");
  Ok(())
}

/// O Claude Code usa o ID da sessão como nome do arquivo.
fn session_id(path: &Path) -> Result<&str> {
  path
    .file_stem()
    .and_then(|stem| stem.to_str())
    .filter(|stem| Uuid::parse_str(stem).is_ok())
    .with_context(|| format!("o nome de {} não é um ID de sessão", path.display()))
}

/// Nunca sobrescreve, e não deixa um arquivo pela metade se algo falhar.
fn write_copy(original: &Path, target: &Path, text: &str) -> Result<()> {
  let permissions = fs::metadata(original)?.permissions();
  let mut file =
    File::create_new(target).with_context(|| format!("não consegui criar {}", target.display()))?;

  let written = file
    .set_permissions(permissions)
    .and_then(|()| file.write_all(text.as_bytes()));
  if written.is_err() {
    let _ = fs::remove_file(target);
  }
  written.with_context(|| format!("não consegui gravar {}", target.display()))
}
