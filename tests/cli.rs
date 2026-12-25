//! Roda o programa de verdade, como um usuário faria no terminal.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/exemplos/sessao.jsonl");

fn ctx_refine(args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_ctx-refine"))
    .args(args)
    .output()
    .unwrap()
}

#[test]
fn stats_mostra_o_resumo_da_sessao() {
  let output = ctx_refine(&["stats", EXAMPLE]);

  let expected = "\
Textos do usuário:       1
Textos do assistente:    2
Chamadas de ferramenta:  1
Resultados:              1 (1 com erro)
Tokens (estimativa):     36
  só em resultados:      10

Depois da poda:          36 (redução de 0.0%)
  repetidos:             0
  truncados:             0
  descartados:           0
";
  assert_eq!(output.status.code(), Some(0));
  assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
  assert!(output.stderr.is_empty());
}

#[test]
fn arquivo_inexistente_termina_com_codigo_1() {
  let output = ctx_refine(&["stats", "nao-existe.jsonl"]);

  assert_eq!(output.status.code(), Some(1));
  assert!(output.stdout.is_empty());
}

#[test]
fn argumento_faltando_termina_com_codigo_2() {
  assert_eq!(ctx_refine(&["stats"]).status.code(), Some(2));
}

/// Pasta temporária com uma sessão fictícia, apagada no fim do teste.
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
fn clean_cria_a_copia_e_preserva_o_original() {
  let session = TempSession::new("copia", &"linha\n".repeat(200));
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
fn clean_nao_cria_copia_sem_necessidade() {
  let noisy = TempSession::new("dry-run", &"linha\n".repeat(200));
  let short = TempSession::new("curta", "ok");

  let dry_run = ctx_refine(&["clean", noisy.path().to_str().unwrap(), "--dry-run"]);
  let nothing = ctx_refine(&["clean", short.path().to_str().unwrap()]);

  assert_eq!(dry_run.status.code(), Some(0));
  assert_eq!(nothing.status.code(), Some(0));
  assert!(noisy.copies().is_empty());
  assert!(short.copies().is_empty());
}

#[test]
fn clean_nunca_sobrescreve() {
  let session = TempSession::new("existente", &"linha\n".repeat(200));
  let target = session.folder.join("existente.jsonl");
  fs::write(&target, "importante").unwrap();

  let path = session.path();
  let output = ctx_refine(&[
    "clean",
    path.to_str().unwrap(),
    "-o",
    target.to_str().unwrap(),
  ]);

  assert_eq!(output.status.code(), Some(1));
  assert_eq!(fs::read_to_string(&target).unwrap(), "importante");
}

#[test]
fn clean_exige_um_arquivo_com_nome_de_sessao() {
  assert_eq!(ctx_refine(&["clean", EXAMPLE]).status.code(), Some(1));
}
