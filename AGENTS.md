# AGENTS.md

## Intent

This gem is the Ruby binding for the Dogwood policy language.
It gives Ruby applications live authorization with temporal conditions, as cedar_policy does for Cedar.

## How We Work

| Topic | Rule |
|---|---|
| Behavior | Follow upstream `dogwood-ops` and the official Python and WASM bindings; never decide semantics locally; users keep the event history |
| Ruby API | Follow cedar_policy conventions; errors name the object not built and inherit `DogwoodPolicy::Error` |
| Inputs | Accept cedar_policy objects by `#to_hash` or `#as_json` only; no dependency on that gem; policies and schemas are objects built from their source strings, as upstream's are; provider declarations, being JSON, also come as the data the text holds |
| Workflow | `/coding:write` implements; `/coding:inspect` reviews; run `rake compile` after a Rust change |
| Commits | Commit on `main`, no pull requests; push or publish only with user approval |

Run `bin/setup` once after clone; it points git hooks to `.githooks/`.

| When this changes | Also update |
|---|---|
| The public Ruby API | Usage in `README.md` |
| A roadmap item is done | Roadmap checkbox in `README.md` |
| The Rust toolchain | `rust-toolchain.toml` only; the workflows read it |
| The `dogwood-ops` version | The corpus submodule to the matching `v1.x.y` tag; then `rake corpus:failure_list`; the code `authorizer.rs` and `lowered_policy_set.rs` copy from it, and the version they name, until `rake cargo_test` passes |
| A binding capability lands | `rake corpus:failure_list`; it drops the checks that now pass |
| The gem version | Nothing by hand; release-please sets it from commit messages |

## Index

| Path | What you learn here |
|---|---|
| `ext/dogwood_policy/src/lib.rs` | Where each opaque Ruby class is registered |
| `ext/dogwood_policy/src/authorizer.rs` | The authorizer built from a lowered set, with the `dogwood_ops::LiveAuthorizer` code it copies and the tests holding it to that original |
| `lib/dogwood_policy/error.rb` | The exceptions Dogwood errors map to |
| `lib/dogwood_policy.rb` | Load order of Ruby classes and the native extension |
| `/Users/elct9620/Workspace/Ruby/cedar_policy/AGENTS.md` | The binding conventions this gem follows |
| `spec/dogwood_policy/authorizer_spec.rb` | The behavior the binding promises, by example |
| `spec/fixtures/dogwood_corpus_failure_list.yml` | Which upstream corpus checks the binding cannot pass yet, and why |
| `rakelib/native.rake` | How cross-platform native gems are built |
| `.github/workflows/` | The CI gate and the release pipeline |
| `.claude/hooks/` | Checks that run on each edit and at each turn end |
