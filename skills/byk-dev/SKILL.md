---
name: byk-dev
description: Development conventions for the byk repository: implementation scope, branches, IDE platform constraints, CHANGELOG, code comments, commit layers, pre-commit checks, downstream sync, and commit messages. Use only when working on the byk project.
---

# byk-dev

Conventions for code and documentation changes in this repository.

**Record conventions that require human judgment.** CI checks formatting, lint, and tests. The current CI runs on pull requests, pushes to `main`, and manual dispatch (see `.github/workflows/ci.yml`). This skill covers implementation scope, branches, CHANGELOG, code comments, and commit conventions.

## Implementation scope

Do not change code unless the user clearly asks for implementation. Questions and design discussions call for analysis only; asking a question does not authorize related code changes.

## Branches and integration

`main` is the released line; `minor` is the integration branch for the next release. Do not do feature development on `main`.

- Small, focused changes that fit in one commit may go directly to `minor`.
- Create a new branch from `minor` for work that needs multiple commits, is larger, still evolving, or needs isolation for review. Use an `experiment/` branch for exploratory work or an approach still being validated.

## IDE platform constraints

When working on VS Code or JetBrains extensions, distinguish an extension defect from a host-platform bug or unsupported capability. If the request depends on a platform limitation, do a bounded check of the official API documentation or a relevant platform issue, then explain the limitation and its impact to the user. If it is not confirmed, say what remains uncertain instead of presenting it as fact. Do not fight the host with private APIs, brittle hacks, or repeated speculative rewrites and tests. Use a workaround only when it relies on a documented, supported extension point; otherwise describe supported alternatives, or state clearly that the requested behavior is not currently feasible.

## CHANGELOG

The CHANGELOG describes the net change from the previous release, not the commits.

- Only include changes that differ from the previous release. A bug introduced by a new change in the same unreleased cycle and fixed later is not an entry; describe the feature's final behavior once.
- Answer only “what changed”: one short paragraph per entry, with reasons and implementation details left to the docs.
- Merge entries for the same feature: several commits that do the same thing become one entry.
- State breaking changes concisely: use “old form → new form” with the needed values for small changes; for removals or sweeping changes, summarize the change.

## Code comments

Comments explain **why**, not what the code already makes clear. Write as many lines as needed, especially for pitfalls that would otherwise be hit again; put design trade-offs in the docs. Module-level `//!` comments say what the module owns and call out easy-to-miss pitfalls.

## Commit layers

Every change belongs to one layer, and one commit covers one layer:

| Layer | Paths |
|---|---|
| Rust source and unit tests | `src/` |
| End-to-end tests | `tests/e2e/` |
| VS Code extension | `extensions/vscode/` |
| JetBrains extension | `extensions/jetbrains/` |
| Documentation | `docs/` |
| README | `README.md`, `README.zh.md` |
| CHANGELOG | `CHANGELOG.md`, `CHANGELOG.zh.md` |
| Agent skills | `skills/` |
| CI workflows | `.github/workflows/` |

Do not mix layers in one commit. Paired files that must stay in sync (English and Chinese docs, READMEs, or CHANGELOGs) are the same layer and belong in the same commit.

A work session may touch several layers — for example `src/` and then `tests/e2e/` — but commit each layer separately. By default, change only the layer the task requires: implementation normally edits `src/` (with its unit tests) and leaves e2e, docs, extensions, README, CHANGELOG, skills, and workflows alone unless the user explicitly asks for them.

The user usually makes the commits. Unless asked to commit, finish by recommending a commit message for each changed layer.

## Pre-commit checks

Before committing changes to `src/`, run and fix failures from:

```bash
cargo build --release
cargo test
cargo clippy
cargo fmt --check
python3 scripts/check_arch.py
```

All of these must pass before committing, with one exception: `scripts/check_arch.py` is advisory. If it fails only because the CLI dependency direction is reasonable or because new modules were added, the commit may proceed and the architecture script should be updated later; do not distort the design to satisfy a stale check.

## Downstream sync and e2e triage

When syncing downstream layers (especially `tests/e2e/`) after a CLI change, triage each failure before editing:

- Expected behavior change (removed syntax, new help/error text, new completion script or protocol): update the test only.
- Source bug or issue (behavior contradicts the design, help, parameter table, or error contract; crashes; wrong completion edge): fix `src/` and add or adjust its Rust unit test, then update the e2e test to assert the corrected behavior.
- Ambiguous behavior or missing feature: stop and discuss; do not encode an assumption into either layer or silently expand the sync into a new feature.
- Do not restore removed syntax or old compatibility to satisfy outdated tests, and do not weaken or delete assertions to hide a source bug.

Keep source fixes minimal to the issues exposed by the tests; do not do opportunistic refactors during the sync.

When a sync round needs both source fixes and e2e updates, split them into two commits: `src/` first (with its unit tests), then `tests/e2e/`. The intermediate state may still have failing e2e tests; the source commit only guarantees unit tests pass, and the e2e commit makes the full e2e suite pass. If there are no source changes, commit only the e2e layer. Stage explicit paths (`git add src/`, then `git add tests/e2e/`) and verify the staged diff contains one layer only. If source fixes span unrelated areas or grow large, split them into multiple source commits, all before the e2e commit.

## Commits

- Default to a single-line message with no body; keep it concise.
- Follow Conventional Commits (`type(scope): subject`), in English, using the types configured in `pyproject.toml` and a module name for the scope.
- Mark breaking changes with `!` after the type and add a `BREAKING CHANGE: <description>` line in the body: use “old form → new form” when a direct replacement exists, otherwise describe the removal or summarize the change.
