//! Roda o programa de verdade, como um usuário faria no terminal.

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
