<h1 align="center">ctx-refine</h1>

> Noise removal for long AI coding sessions. Clean a Claude Code session,
> resume the copy, and keep every decision without the repeated outputs
> and endless logs.

[![CI](https://github.com/LucasStorck/ctx-refine/actions/workflows/ci.yml/badge.svg)](https://github.com/LucasStorck/ctx-refine/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable-blue)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Version](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FLucasStorck%2Fctx-refine%2Fmain%2FCargo.toml&query=%24.package.version&prefix=v&label=version&color=blue)](Cargo.toml)

## Why ctx-refine

Long sessions fill up with old logs, repeated file reads and huge outputs. The
model rereads all of it on every turn. Summarizing frees space, but the summary
decides what you lose.

- **It keeps the conversation.** Your messages and the assistant's replies are
  never changed. Only tool outputs are shortened.
- **It is predictable.** Three fixed rules, no LLM, no network. The same session
  always gets the same cuts.
- **It says what it removed.** Each cut leaves a marker, so the model knows that
  something is missing.
- **It never touches the original.** The result is a new session, next to the
  old one.

## How it works

```
session.jsonl ──▶ parse ──▶ prune ──▶ rewrite ──▶ <new-id>.jsonl
                           3 rules    new session     claude --resume
```

| Rule | When | What stays |
|---|---|---|
| Repeated output | identical, 200+ characters | the last one |
| Long output | over 80 lines | the first 20 and last 40 lines |
| Oversized output | still over 8 KB | only a marker |

## Quick start

You need [Rust](https://rustup.rs) and Claude Code.

```bash
cargo install --git https://github.com/LucasStorck/ctx-refine
```

Close the session you want to clean, then find its file. The most recent ones
come first:

```bash
ls -t ~/.claude/projects/*/*.jsonl | head -5
```

Preview the cuts, then create the copy:

```bash
ctx-refine clean --dry-run <session.jsonl>
ctx-refine clean <session.jsonl>
```

This is the output for a small fictional session:

```text
Before pruning:          5037
After pruning:           645 (87.2% smaller)
  repeated:              1
  truncated:             1
  dropped:               1

Clean copy: 18bae0bc-b617-40cd-b624-41e2bbf63654.jsonl
To continue, in the project folder: claude --resume 18bae0bc-b617-40cd-b624-41e2bbf63654
```

Run the last command in your project folder to continue from the clean copy. To
only see the numbers of a session, use `ctx-refine stats <session.jsonl>`.

## Results so far

Tested on seven real sessions of the author: five shrank by **17% to 30%**
(estimated tokens), and two had nothing to remove. The largest one, with about
110,000 tokens, was resumed from its clean copy and answered four questions about
earlier decisions correctly.

This does **not** show that answers get better. A benchmark comparing original
and clean sessions is the next milestone, and its results will be published here
either way.

## Limits

- **The copy is not redacted.** It can contain passwords and personal data, just
  like the original. Do not share it.
- **A removed detail is gone from the copy.** If it was in the middle of a long
  log, the model has to read the file again.
- **The transcript format is internal to Claude Code** and may change. Tested
  with version 2.1.332, on WSL, in the terminal.
- **On WSL, copies do not appear in the desktop app.**

## Related tools

- `/compact`, built into Claude Code, summarizes the conversation with an LLM.
- [claude-handoff](https://github.com/Vasilispapg/claude-handoff) and
  [carryover](https://docs.rs/crate/carryover) hand work over to a new session.
- [ai-memory](https://github.com/akitaonrails/ai-memory) gives agents a
  long-term memory. Its README inspired this one.

## Development

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

The design, the evaluation plan and the milestones are in [SPEC.md](SPEC.md).

## License

[MIT](LICENSE)
