//! Runs the real program, as a user would in the terminal.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/session.jsonl");

fn ctx_refine(args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_ctx-refine"))
    .args(args)
    .output()
    .unwrap()
}

#[test]
fn stats_shows_the_session_summary() {
  let output = ctx_refine(&["stats", EXAMPLE]);

  let expected = "\
User messages:           1
Assistant messages:      2
Tool calls:              1
Tool results:            1 (1 failed)
Tokens (estimate):       34
  in tool results:       9

After pruning:           34 (0.0% smaller)
  repeated:              0
  truncated:             0
  dropped:               0
";
  assert_eq!(output.status.code(), Some(0));
  assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
  assert!(output.stderr.is_empty());
}

#[test]
fn missing_file_exits_with_code_1() {
  let output = ctx_refine(&["stats", "does-not-exist.jsonl"]);

  assert_eq!(output.status.code(), Some(1));
  assert!(output.stdout.is_empty());
}

#[test]
fn missing_argument_exits_with_code_2() {
  assert_eq!(ctx_refine(&["stats"]).status.code(), Some(2));
}

/// Temporary folder with a fictional session, deleted when the test ends.
struct TempSession {
  folder: PathBuf,
}

impl TempSession {
  const ID: &str = "11111111-2222-4333-8444-555555555555";

  fn new(name: &str, output: &str) -> Self {
    let folder = std::env::temp_dir().join(format!("ctx-refine-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let session = Self { folder };
    let line = serde_json::json!({
      "type": "user",
      "sessionId": Self::ID,
      "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": output}]},
    });
    fs::write(session.path(), format!("{line}\n")).unwrap();
    session
  }

  fn path(&self) -> PathBuf {
    self.folder.join(format!("{}.jsonl", Self::ID))
  }

  fn copies(&self) -> Vec<PathBuf> {
    fs::read_dir(&self.folder)
      .unwrap()
      .map(|entry| entry.unwrap().path())
      .filter(|path| *path != self.path())
      .collect()
  }
}

impl Drop for TempSession {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.folder);
  }
}

#[test]
fn clean_creates_the_copy_and_keeps_the_original() {
  let session = TempSession::new("copy", &"line\n".repeat(200));
  let path = session.path();
  let before = fs::read_to_string(&path).unwrap();

  let output = ctx_refine(&["clean", path.to_str().unwrap()]);

  assert_eq!(output.status.code(), Some(0));
  assert_eq!(fs::read_to_string(&path).unwrap(), before);

  let copies = session.copies();
  assert_eq!(copies.len(), 1);
  let id = copies[0].file_stem().unwrap().to_str().unwrap();
  let copy = fs::read_to_string(&copies[0]).unwrap();
  assert!(copy.contains(id));
  assert!(!copy.contains(TempSession::ID));
  assert!(copy.contains("[...omitted 140 lines...]"));
  assert!(
    String::from_utf8(output.stdout)
      .unwrap()
      .contains(&format!("claude --resume {id}"))
  );
}

#[test]
fn clean_creates_no_copy_when_not_needed() {
  let noisy = TempSession::new("dry-run", &"line\n".repeat(200));
  let short = TempSession::new("short", "ok");

  let dry_run = ctx_refine(&["clean", noisy.path().to_str().unwrap(), "--dry-run"]);
  let nothing = ctx_refine(&["clean", short.path().to_str().unwrap()]);

  assert_eq!(dry_run.status.code(), Some(0));
  assert_eq!(nothing.status.code(), Some(0));
  assert!(noisy.copies().is_empty());
  assert!(short.copies().is_empty());
}

#[test]
fn clean_never_overwrites() {
  let session = TempSession::new("existing", &"line\n".repeat(200));
  let target = session.folder.join("existing.jsonl");
  fs::write(&target, "important").unwrap();

  let path = session.path();
  let output = ctx_refine(&[
    "clean",
    path.to_str().unwrap(),
    "-o",
    target.to_str().unwrap(),
  ]);

  assert_eq!(output.status.code(), Some(1));
  assert_eq!(fs::read_to_string(&target).unwrap(), "important");
}

#[test]
fn clean_requires_a_file_named_after_a_session() {
  assert_eq!(ctx_refine(&["clean", EXAMPLE]).status.code(), Some(1));
}
