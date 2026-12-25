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

  println!("Before pruning:          {}", pruned.tokens_before);
  println!("{}", prune_report(&pruned));
  warn_invalid_entries(&session);

  if !pruned.changed() {
    println!("\nNothing to clean: no copy was created.");
    return Ok(());
  }
  if dry_run {
    return Ok(());
  }

  let new_id = Uuid::new_v4().to_string();
  let target = output.unwrap_or_else(|| path.with_file_name(format!("{new_id}.jsonl")));
  let clean = rewrite(&text, &session.messages, old_id, &new_id);
  write_copy(path, &target, &clean)?;

  println!("\nClean copy: {}", target.display());
  println!("To continue, in the project folder: claude --resume {new_id}");
  eprintln!("warning: the copy can contain passwords and personal data; do not share it");
  Ok(())
}

/// Claude Code uses the session ID as the file name.
fn session_id(path: &Path) -> Result<&str> {
  path
    .file_stem()
    .and_then(|stem| stem.to_str())
    .filter(|stem| Uuid::parse_str(stem).is_ok())
    .with_context(|| format!("the name of {} is not a session ID", path.display()))
}

/// Never overwrites, and leaves no partial file behind if something fails.
fn write_copy(original: &Path, target: &Path, text: &str) -> Result<()> {
  let permissions = fs::metadata(original)?.permissions();
  let mut file =
    File::create_new(target).with_context(|| format!("could not create {}", target.display()))?;

  let written = file
    .set_permissions(permissions)
    .and_then(|()| file.write_all(text.as_bytes()));
  if written.is_err() {
    let _ = fs::remove_file(target);
  }
  written.with_context(|| format!("could not write {}", target.display()))
}
