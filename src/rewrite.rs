use std::collections::HashMap;

use serde_json::{Value, json};

use crate::model::{MessageKind, SessionMessage};
use crate::parser::result_text;
use crate::prune::shorten;

pub fn rewrite(text: &str, pruned: &[SessionMessage], old_id: &str, new_id: &str) -> String {
  let outputs = outputs_by_call(pruned);

  text
    .lines()
    .filter_map(|line| rewrite_line(line, &outputs))
    .map(|line| line.replace(old_id, new_id) + "\n")
    .collect()
}

fn outputs_by_call(messages: &[SessionMessage]) -> HashMap<&str, &str> {
  messages
    .iter()
    .filter_map(|message| match &message.kind {
      MessageKind::ToolResult {
        call_id, output, ..
      } => Some((call_id.as_str(), output.as_str())),
      _ => None,
    })
    .collect()
}

/// devolve `None` quando a linha não deve ir para a cópia.
fn rewrite_line(line: &str, outputs: &HashMap<&str, &str>) -> Option<String> {
  let Ok(mut entry) = serde_json::from_str::<Value>(line) else {
    return Some(line.to_string());
  };

  if is_api_request(&entry) {
    return None;
  }

  if replace_results(&mut entry, outputs) {
    Some(entry.to_string())
  } else {
    Some(line.to_string())
  }
}

fn is_api_request(entry: &Value) -> bool {
  entry["type"]
    .as_str()
    .is_some_and(|kind| kind.starts_with("api-request"))
}

/// devolve `true` se algum resultado da linha mudou.
fn replace_results(entry: &mut Value, outputs: &HashMap<&str, &str>) -> bool {
  let Some(blocks) = entry
    .pointer_mut("/message/content")
    .and_then(Value::as_array_mut)
  else {
    return false;
  };

  let mut changes = Vec::new();
  for block in blocks {
    let Some(output) = block["tool_use_id"].as_str().and_then(|id| outputs.get(id)) else {
      continue;
    };
    let original = result_text(&block["content"]);
    if original != *output {
      replace_content(&mut block["content"], output);
      changes.push((original, output));
    }
  }

  if let Some(copy) = entry.get_mut("toolUseResult") {
    for (original, output) in &changes {
      shorten_copy(copy, original, output);
    }
  }
  !changes.is_empty()
}

/// em listas, troca só os textos e mantém o resto, como imagens.
fn replace_content(content: &mut Value, output: &str) {
  match content {
    Value::Array(items) => {
      items.retain(|item| item["text"].as_str().is_none());
      items.insert(0, json!({ "type": "text", "text": output }));
    }
    _ => *content = json!(output),
  }
}

/// `toolUseResult` guarda uma segunda cópia da saída, em formatos variados.
fn shorten_copy(value: &mut Value, original: &str, output: &str) {
  match value {
    Value::String(text) if text.trim() == original.trim() => *text = output.to_string(),
    Value::String(text) => {
      if let Some(shorter) = shorten(text) {
        *text = shorter;
      }
    }
    Value::Array(items) => {
      for item in items {
        shorten_copy(item, original, output);
      }
    }
    Value::Object(fields) => {
      for field in fields.values_mut() {
        shorten_copy(field, original, output);
      }
    }
    _ => {}
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::parser::parse;
  use crate::prune::prune;

  fn clean(text: &str) -> Vec<String> {
    let mut session = parse(text);
    prune(&mut session.messages);
    rewrite(text, &session.messages, "id-antigo", "id-novo")
      .lines()
      .map(str::to_string)
      .collect()
  }

  fn result_line(call_id: &str, content: Value, copy: Value) -> String {
    json!({
      "type": "user",
      "uuid": "u1",
      "parentUuid": "u0",
      "sessionId": "id-antigo",
      "message": {"content": [
        {"type": "tool_result", "tool_use_id": call_id, "content": content}
      ]},
      "toolUseResult": copy,
    })
    .to_string()
  }

  #[test]
  fn linha_sem_poda_so_troca_o_id() {
    let text = r#"{"type":"user", "sessionId":"id-antigo","message":{"content":"oi"}}
{"type":"mode","sessionId":"id-antigo"}
{quebrada"#;

    assert_eq!(
      clean(text),
      [
        r#"{"type":"user", "sessionId":"id-novo","message":{"content":"oi"}}"#,
        r#"{"type":"mode","sessionId":"id-novo"}"#,
        "{quebrada",
      ]
    );
  }

  #[test]
  fn corta_o_resultado_e_a_segunda_copia() {
    let long = "linha\n".repeat(200);
    let line = result_line("t1", json!(long), json!({"stdout": long, "code": 0}));

    let lines = clean(&line);
    let entry: Value = serde_json::from_str(&lines[0]).unwrap();
    let content = entry["message"]["content"][0]["content"].as_str().unwrap();

    assert_eq!(content.lines().count(), 61);
    assert_eq!(entry["toolUseResult"]["stdout"], content);
    assert_eq!(entry["toolUseResult"]["code"], 0);
    assert_eq!(entry["uuid"], "u1");
    assert_eq!(entry["parentUuid"], "u0");
  }

  #[test]
  fn repetido_vira_aviso_so_no_mais_antigo() {
    let output = "x".repeat(300);
    let text = [
      result_line("t1", json!(output), json!({"stdout": output})),
      result_line("t2", json!(output), json!({"stdout": output})),
    ]
    .join("\n");

    let lines = clean(&text);

    assert!(!lines[0].contains(&output));
    assert_eq!(lines[1].matches(&output).count(), 2);
  }

  #[test]
  fn mantem_imagens_do_resultado() {
    let image = json!({"type": "image", "source": "dados"});
    let content = json!([{"type": "text", "text": "a\n".repeat(200)}, image]);

    let lines = clean(&result_line("t1", content, Value::Null));
    let entry: Value = serde_json::from_str(&lines[0]).unwrap();
    let items = entry["message"]["content"][0]["content"]
      .as_array()
      .unwrap();

    assert_eq!(items.len(), 2);
    assert_eq!(items[1], image);
  }

  #[test]
  fn descarta_registros_de_api() {
    let text = r#"{"type":"api-request-blob","x":1}
{"type":"user","message":{"content":"oi"}}"#;

    assert_eq!(clean(text).len(), 1);
  }

  #[test]
  fn limpar_de_novo_nao_muda_nada() {
    let long = "linha\n".repeat(200);
    let line = result_line("t1", json!(long), json!({"stdout": long}));

    let first = clean(&line).join("\n");

    assert_eq!(clean(&first).join("\n"), first);
  }
}
