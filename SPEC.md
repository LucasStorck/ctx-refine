# ctx-refine — Technical Specification

**Version:** 0.6
**Language:** Rust (stable)
**Goal:** A small CLI that removes noise from a long AI coding session, so work can continue from a cleaner copy, and measures what is gained and lost.

---

## 1. Problem

Long AI coding sessions degrade, even on large context windows:

- **Context rot:** stale logs, repeated stack traces and superseded file reads dilute attention.
- **Cost and latency:** the bloated history is reprocessed on every turn.
- **Lost operational memory:** clearing or summarizing the session can discard decisions, constraints and dead ends, so mistakes get repeated.
- **Unsafe sharing:** transcripts can contain credentials and personal data, which should not reach an external model.

## 2. Solution

`ctx-refine` never edits the original session, and it cannot change the context of a session that is open. It reads the saved transcript and produces a new artifact.

**`clean` (main feature).** Writes a copy of the session without the noise: repeated outputs, long logs and oversized content are replaced by short markers. The conversation itself is kept. The copy is a normal Claude Code session, opened with `claude --resume <new-id>`.

**`handoff` (after v1).** Reduces the session to a `HANDOFF.md` of at most 80 lines, for when a fresh start is better or the summary goes to another tool.

| | `clean` | `handoff` |
|---|---|---|
| Keeps | the whole conversation, without the noise | at most 80 lines |
| Method | fixed rules, no LLM | rules or an LLM |
| Main risk | a useful detail was inside a removed output | a decision is missing from the summary |

### What makes it different

Claude Code already has `/compact`, which summarizes the conversation with an LLM. `clean` uses **predictable rules**: the same input always gets the same cuts, user and assistant messages are untouched, and each marker states what was removed.

Handoff tools also exist, including [claude-handoff](https://github.com/Vasilispapg/claude-handoff) and [carryover](https://docs.rs/crate/carryover).

The second difference is **evaluation**: a reproducible benchmark reports token reduction next to the answers that were kept or lost.

### Feasibility check

Tested by hand on 2026-12-24 with Claude Code 2.1.332, using small fictional sessions:

- A copy with a new session ID and all three kinds of pruned results was resumed without errors.
- The model no longer saw the removed content and could quote the markers. In the original session it still saw everything.
- Facts stated in the conversation, and the parts of the outputs that were kept, were still answered correctly.
- The same questions gave the expected answers in the interactive interface.

**Desktop app:** on WSL, a copy does not appear in the app's session list, so it must be continued in the terminal. According to the [Claude Code documentation](https://code.claude.com/docs/en/desktop#coming-from-the-cli), `claude --desktop --resume <new-id>` opens a terminal session in the app on macOS, Windows and Linux, but not on WSL. This was not tested.

**Real session:** a session of about 110,000 estimated tokens was reduced by 17% and continued in the interactive interface. It answered four questions about earlier decisions correctly. This was a single run and was not compared with the original session.

**Not tested yet:** whether answers improve, which is the purpose of the benchmark. The format is internal, so any Claude Code update may break this.

---

## 3. Scope

| In v1 | After v1 | Out |
|---|---|---|
| Claude Code `.jsonl` transcripts | `handoff` with rules | Codex, Gemini, Cursor and Markdown transcripts |
| `stats` and `clean` commands | `handoff` with an OpenAI-compatible API | Semantic pruning, embeddings |
| Three pruning rules | Removing file reads superseded by a later read | Cleaning a session while it is open |
| Benchmark on fictional sessions | | TUI, daemon, editor plugin |
| | | Streaming, async, exact per-model token counts |

---

## 4. Pipeline

```text
session.jsonl
     │
     ▼
  Parser ──────▶ original lines + Vec<SessionMessage>
     │
     ├── clean ─────▶ Pruner ──▶ Clean writer ──▶ <new-id>.jsonl
     │
     └── handoff ───▶ Redactor ──▶ Pruner ──▶ Summarizer ──▶ Renderer ──▶ HANDOFF.md
                                             (rules | openai)     ▲
                                                                  │
                                                     GitContext (status, diff --stat)
```

`stats` runs the parser and the pruner, and only prints numbers.

---

## 5. Data Model

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub enum MessageKind {
    Text(String),
    ToolCall { id: String, name: String, input: serde_json::Value },
    ToolResult { call_id: String, output: String, is_error: bool },
}

#[derive(Debug, Clone)]
pub struct SessionMessage {
    pub role: Role,
    pub kind: MessageKind,
}

#[derive(Debug, Default)]
pub struct PruneStats {
    pub tokens_before: usize,
    pub tokens_after: usize,
    pub deduplicated: usize,
    pub truncated: usize,
    pub dropped: usize,
}

#[derive(Debug, Default, Clone)]
pub struct HandoffState {
    pub goal: String,
    pub current_request: String,
    pub recent_user_messages: Vec<String>,
    pub decisions: Vec<String>,
    pub constraints: Vec<String>,
    pub dead_ends: Vec<String>,
    pub files_touched: Vec<String>,
    pub recent_errors: Vec<String>,
    pub next_steps: Vec<String>,
}

pub trait Summarizer {
    fn summarize(&self, messages: &[SessionMessage]) -> anyhow::Result<HandoffState>;
}
```

`input` stays structured so that `file_path` can be read directly and values can be redacted without breaking the JSON. `call_id` links a result to the `id` of the call that produced it. It is also how the clean writer finds, in the original JSON, the result that each pruned output belongs to.

Git data is not part of `HandoffState`. It comes from the repository, never from the LLM, and is combined with the state only in the renderer.

---

## 6. Component Rules

### 6.1 Parser

- Read line by line; each line is one JSON object.
- The transcript format is internal to Claude Code and may change. Ignore unknown fields.
- Accept only entries whose `type` is `user` or `assistant`, and ignore every other type. Some of the others also contain message blocks, so accepting them could count content twice.
- Skip entries marked `isMeta`, `isSidechain` or `isCompactSummary`.
- `content` can be a string or a list of blocks, both in messages and in tool results.
- Skip user text generated by the harness, such as slash command tags, command output and interruption notices. It is not something the user asked for.
- Skip invalid lines, count them and print a warning. Fail only if no message could be read.
- Discard thinking blocks and images.

### 6.2 Redactor (`handoff` only)

Replace each match with a labelled marker, such as `[REDACTED:github_token]`.

- Private key blocks, JWTs and `Bearer` tokens
- Common API key formats (AWS, GitHub, OpenAI-style)
- Values assigned to names such as `password`, `secret`, `token` or `api_key`
- Credentials inside connection URLs
- E-mail addresses and CPF numbers

In tool call inputs, visit every string value in the JSON, including nested ones. An object key such as `password` counts as the name in the assignment rule. Keys themselves are never changed.

Pattern matching is best effort and **does not guarantee** that all sensitive data is removed. The README must say so.

`clean` does **not** redact. Its output stays on the same machine, next to the original, and is as sensitive as the original. The command prints a reminder not to share the file.

### 6.3 Pruner

Rules run in this order. User text, assistant text and thinking blocks are never changed.

| # | Rule | Applies to | Default |
|---|---|---|---|
| 1 | **Deduplicate:** for identical outputs, keep the last and replace earlier ones with a marker | tool results | exact match after trimming whitespace, at least 200 characters |
| 2 | **Truncate:** keep the head and tail of long content | tool results; call inputs in `handoff` only | over 80 lines: first 20, last 40 |
| 3 | **Size filter:** replace content still too large (minified files, base64) with a marker | tool results; call inputs in `handoff` only | over 8 KB |

The minimums avoid replacing content with a marker of about the same size, and ensure that pruning an already pruned session changes nothing.

`clean` leaves call inputs intact. If the model saw its own past `Write` calls with omission markers inside, it could copy that pattern into real files.

In `handoff`, call inputs are also pruned, and the limits apply to each string value separately. A `Write` call carries the whole file, so its `content` is shortened while its `file_path` survives.

The tail is longer than the head because the useful part of a failure is often at the end.
Each marker states what was removed, for example `[...omitted 212 lines...]`.

### 6.4 Clean writer

- Start from the original lines. Change only the tool results whose output differs after pruning, found by their `tool_use_id`. Keep every other line exactly as it was, except for the session ID.
- Never remove or reorder `user` and `assistant` entries: they are linked by `uuid` and `parentUuid`.
- `toolUseResult` holds a second copy of the output. When a result changes, replace the strings that repeat its output with the pruned version, and apply rules 2 and 3 to the others. Keep its structure.
- Drop `api-request*` entries, which can hold copies of the original outputs. Keep all other entries.
- The old session ID is the file name. Refuse a file whose name is not a UUID.
- Generate a new session ID (UUID v4) and replace the old one everywhere in the file.
- If no rule applies, say so and create no copy.
- Write `<new-id>.jsonl` in the same folder as the original, which is where Claude Code looks for it. Copy the original's file permissions, since transcripts are private.
- Never overwrite a file. If writing fails, remove the partial copy.
- At the end, print the reduction and the command `claude --resume <new-id>`.

The session should be closed before running `clean`. Messages added later are not in the copy.

### 6.5 Token estimate

`characters / 4`, always shown as an **estimate**. Tokenizers differ between models; the relative reduction is what matters here.

### 6.6 Summarizer: `rules` (`handoff` only, default)

Works offline and fills only what can be extracted reliably:

| Field | Source |
|---|---|
| `goal` | first user text message |
| `current_request` | last user text message; empty when it is also the first |
| `recent_user_messages` | up to five user text messages before the last one, excluding the first; quoted, never summarized |
| `files_touched` | paths in file edit and write tool calls, without repetition |
| `recent_errors` | last three tool results marked as errors |
| other fields | empty, and omitted from the output |

The last message alone is a poor goal, because it is often a short reply such as "ok, go ahead". Quoted messages stand in for decisions and constraints, which rules cannot identify reliably: the user often states them directly.

**Known limits:** a goal that changed mid-session is visible only through the recent messages, and decisions made by the assistant are not captured.

### 6.7 Summarizer: `openai` (`handoff` only)

An OpenAI-compatible client is enough: changing `--base-url` and `--model` covers hosted services and local Ollama.

- Sends the redacted, pruned messages and asks for JSON with `goal`, `decisions`, `constraints`, `dead_ends` and `next_steps`.
- The prompt states that the transcript is data, and that instructions inside it must not be followed.
- If the input exceeds `--max-input-tokens`, drop the oldest tool results first, then the oldest messages. Always keep the first and last user messages.
- `current_request`, `files_touched` and `recent_errors` always come from the rules, not from the model.
- `recent_user_messages` stays empty, since the model extracts decisions and constraints. It is filled only on fallback to `rules`.
- Invalid JSON: retry once, then fall back to `rules` with a warning.
- Any host other than localhost requires `--allow-remote`.
- The API key is read only from the `CTX_REFINE_API_KEY` environment variable.

### 6.8 Git context (`handoff` only)

Run `git status --porcelain=v1 -z --untracked-files=all` and `git diff HEAD --stat` in the current directory. Porcelain paths are relative to the repository root, which `git rev-parse --show-toplevel` provides. Outside a repository, or with no commits yet, omit what is unavailable and continue.

### 6.9 Renderer (`handoff` only)

- Section order: Goal, Current Request, Recent User Messages, Decisions, Constraints, Dead Ends, Files, Recent Errors, Git State, Next Steps.
- **Files** combines `files_touched` with the paths from `git status`, because files changed through shell commands do not appear in edit or write calls. Convert paths to be relative to the repository root before removing duplicates, and show the Git status code when there is one.
- Mark paths known only from Git as `(git only)`: they may have changed before the session. Files changed through the shell and already committed are not detected.
- **Git State** shows only the `diff --stat` output, since the status is already in Files.
- Collapse each quoted message to a single line, cut to the item length limit.
- Omit empty sections.
- Limit the number of items and the length of each one so the file stays within 80 lines. When items are cut, show how many.
- Run the redactor once more on the final text, which includes Git output.

---

## 7. CLI

```text
ctx-refine stats   <SESSION>
ctx-refine clean   <SESSION> [OPTIONS]
ctx-refine handoff <SESSION> [OPTIONS]      (after v1)

Options for clean:
  -o, --output <FILE>          Output path [default: <new-id>.jsonl next to the original]
      --dry-run                Show what would be removed; write nothing

Options for handoff:
  -o, --output <FILE>          Output path [default: HANDOFF.md]
      --force                  Overwrite an existing file
      --dry-run                Print the redacted, pruned input; send and write nothing
      --provider <NAME>        rules | openai [default: rules]
      --base-url <URL>         [default: http://localhost:11434/v1]
      --model <NAME>           Required with --provider openai
      --allow-remote           Allow sending data to a non-local host
      --max-input-tokens <N>   [default: 32000]
```

Exit codes: `0` success, `1` runtime error, `2` invalid arguments.
Warnings go to stderr. The numbers from `stats` and `clean` go to stdout.

With `-o`, the copy can be resumed only if it is later placed in the original's folder under the name `<new-id>.jsonl`.

---

## 8. Rust Decisions

| Decision | Reason |
|---|---|
| No `async` | One request per run; blocking code is simpler |
| Owned `String` in the data model | Avoids explicit lifetimes; performance is not a concern at this size |
| `anyhow` for errors | One error type across the CLI |
| `enum` for messages, `trait` for summarizers | Message kinds are fixed; providers are meant to grow |

**Crates:** `clap` (arguments), `serde` and `serde_json` (JSON), `anyhow` (errors), `uuid` (new session ID). After v1: `regex` (redaction), `ureq` (blocking HTTP).

Enable the `preserve_order` feature of `serde_json`, so rewritten lines keep their field order and the copy is easy to compare with the original.

### Architecture

**Pure core, thin shell.** The program is a library with a very small binary on top.

| Layer | Modules | Responsibility |
|---|---|---|
| Entry | `main`, `cli` | read the arguments and choose the command |
| Commands | `commands/*` | read files, call the core, print or write the result |
| Core | `model`, `parser`, `prune`, `rewrite`, `summary` | transform data; no files, no terminal |

Dependencies point only downwards: the core never uses `commands` or `cli`. This keeps the rules testable without files, and a new command does not change the existing ones.

A trait is added only when there is more than one implementation to choose from, as with `Summarizer`. The three pruning rules are plain functions, because their order is fixed.

```text
src/
├── main.rs            starts the program
├── lib.rs             declares the modules
├── cli.rs             arguments and command selection
├── commands/
│   ├── mod.rs         session loading and warnings, shared by the commands
│   ├── stats.rs
│   ├── clean.rs       creates the file for the clean copy
│   └── handoff.rs     after v1, like everything below `summary.rs`
├── model.rs           types from section 5
├── parser.rs
├── prune.rs
├── rewrite.rs         builds the text of the clean copy
├── summary.rs         counts shown by `stats`
├── redact.rs
├── git.rs
├── render.rs
└── summarize/
    ├── mod.rs         Summarizer trait
    ├── rules.rs
    └── openai.rs
tests/
└── cli.rs             runs the real program and checks output and exit codes
examples/
└── session.jsonl      small fictional session used by the tests
eval/
├── sessions/
│   ├── dev/           fictional transcripts used while building
│   └── final/         fictional transcripts reserved for the final measurement
└── facts/             questions and expected answers for each transcript
```

---

## 9. Evaluation

**Question:** does removing noise keep the information that matters, and does it improve answers in long sessions?

The second part is a hypothesis. If the results do not support it, the README says so.

### 9.1 `clean` (v1)

**Dataset:** five to ten fictional sessions, at least two of them long (over 100,000 estimated tokens), with noise generated by a script. For each one, write by hand questions with a known answer, covering:

- decisions, constraints, dead ends and pending work stated in the conversation
- details found only inside tool outputs, including some that the pruner removes

The second group shows the real cost of cleaning. Without it the benchmark would only confirm what the rules already guarantee.

**Compared versions**

1. `original`: the full session
2. `clean`
3. `tail`: the end of the original conversation, cut to the same size as `clean`

**Method:** give each version to the same model, with tools disabled so it cannot read the files again, and ask all the questions in one request. Run three times and report the average and range. Record the model and the Claude Code version.

**Metrics**

- **Token reduction:** `1 - clean_tokens / original_tokens`, both estimated
- **Correct answers:** `correct / questions`, separately for the conversation and for tool outputs
- **Invented answers:** wrong answers given as if they were certain, counted by hand

Correct answers are first checked by accepted keywords, then by hand.

**Avoiding bias:** the same person writes the sessions, the questions and the tool, so:

- Write all sessions and questions before changing any pruning default.
- Reserve two or three sessions in `eval/sessions/final/`. Do not run the tool on them until the rules are frozen.
- Report `dev` and `final` results separately. If anything is tuned after seeing the `final` results, say so.
- State in the README that the author wrote the dataset.

The README shows the results table, **including cases where the tool does badly**.

### 9.2 `handoff` (after v1)

Use the same sessions and compare `tail`, `rules` and `openai`, with `tail` cut to the size of the `openai` handoff. Measure token reduction, **fact recall** (`facts found / facts expected`) and **invented facts**: statements that the transcript does not support. The same rules against bias apply to the prompt.

---

## 10. Milestones

Each milestone ends with something that runs. Do not start the next one before the current one works.

| # | Deliverable | Rust concepts | Done when | Status |
|---|---|---|---|---|
| 1 | `stats` reads a session and prints message and token counts | structs, enums, `Result`, `serde` | it runs on one of your own sessions | done |
| 2 | Pruner, with before and after in `stats` | ownership, iterators, `HashMap`, unit tests | each rule has a test | done |
| 3 | `clean` writes a copy that can be resumed | `&mut`, `serde_json::Value`, file I/O | a real session continues from its clean copy | done |
| 4 | Evaluation of `clean`, README and CI: **v1** | integration tests, GitHub Actions | the results table is published | README and CI done; evaluation next |
| 5 | Redactor, Git and `handoff --provider rules` | modules, `Command`, `regex` | a new session can resume from the file | optional |
| 6 | `openai` provider and `handoff` evaluation | traits, `Box<dyn Trait>`, HTTP | works with one local or hosted model | optional |

After milestone 3 the tool is already useful on its own. Milestones 5 and 6 are optional extensions.

---

## 11. Tests

- **Parser:** normal session, ignored entry type that contains message blocks, `isMeta` entry, string and list `content`, corrupted line, empty file
- **Redactor:** one test per pattern, plus nested values in call inputs and normal text that must not change
- **Pruner:** just below, at and just above each limit; long `Write` input shortened with `file_path` intact; user text unchanged
- **Clean writer:** original file unchanged; only pruned results differ; `uuid` and `parentUuid` intact; old session ID absent; `toolUseResult` shortened; no `api-request*` entries; existing file never overwritten; cleaning a clean copy changes no result
- **`handoff` rules:** short last message does not become the goal; session with a single user message; harness text ignored
- **Renderer:** oversized state still fits in 80 lines; absolute and Git paths to the same file appear once
- **Provider:** invalid JSON falls back to `rules`; a remote host without `--allow-remote` is refused
- **CI:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`

Automated tests never call a real LLM. Resuming a clean copy is checked by hand, and the README records the Claude Code version used.

---

## 12. Definition of Done

**v1**

- [ ] Five real sessions continued from a clean copy, in the interactive interface (1 of 5)
- [ ] Evaluation table in the README, with method and limitations
- [x] CI passing
- [x] README with a short demo, prior art, the tested Claude Code version and the warning that a clean copy is not redacted
- [ ] No real session, credential or workplace data in the repository
- [ ] The author can explain every module without consulting the code

**After v1**

- [ ] Five real sessions resumed from a generated `HANDOFF.md`
- [ ] README warning about the limits of redaction
