---
name: byk-dev
description: Development conventions for the byk repository: implementation scope, agent handoffs, branches, IDE platform constraints, CHANGELOG, code comments, source verification, downstream sync, and commit messages. Use only when working on the byk project.
---

# byk-dev

Conventions for code and documentation changes in this repository.

**Record conventions that require human judgment.** CI checks formatting, lint, and tests. The current CI runs on pull requests, pushes to `main`, and manual dispatch (see `.github/workflows/ci.yml`). This skill covers implementation scope, agent handoffs, branches, CHANGELOG, code comments, downstream sync, and commit message conventions.

## Implementation scope

Do not change code unless the user clearly asks for implementation. Questions and design discussions call for analysis only; asking a question does not authorize related code changes.

## Agent handoff notes

`.agent-notes/` is a project-local, gitignored workspace for agent context and handoffs. Use it as needed for design discussions, complex or multi-stage tasks, or unfinished work likely to continue in another conversation or agent. Notes can capture design drafts, proposed and confirmed decisions, progress, and implementation follow-ups.

Before continuing work with a relevant note, read it and check it against the latest user instructions and repository state. When pausing or handing off, update the note with the current status, decisions, remaining work, and next steps. Clearly distinguish proposals from confirmed decisions so another agent can resume without treating drafts as settled.

Keep notes concise. Small, self-contained tasks do not need a note. Treat `.agent-notes/` as local working context; update tracked project documentation only within the user's requested scope.

## Branches and integration

`main` is the released line; `minor` is the integration branch for the next release. Do not do feature development on `main`.

- Small, focused changes may go directly to `minor`.
- Create a new branch from `minor` for larger or still-evolving work, or when isolation for review is useful. Use an `experiment/` branch for exploratory work or an approach still being validated.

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

## Source scope and downstream sync

For implementation tasks, work on `crates/byk/src/` and its Rust unit tests first. Do not update downstream layers such as `tests/e2e/`, documentation, extensions, README, CHANGELOG, skills, or CI unless the user explicitly asks to sync them. Do not run e2e tests during ordinary source iterations; downstream sync and e2e validation are on demand.

When the user explicitly asks to sync a downstream layer (especially `tests/e2e/`) after a CLI change, triage each failure before editing:

- Expected behavior change (removed syntax, new help/error text, new completion script or protocol): update the test only.
- Source bug or issue (behavior contradicts the design, help, parameter table, or error contract; crashes; wrong completion edge): fix `crates/byk/src/` and add or adjust its Rust unit test, then update the e2e test to assert the corrected behavior.
- Ambiguous behavior or missing feature: stop and discuss; do not encode an assumption into either layer or silently expand the sync into a new feature.
- Do not restore removed syntax or old compatibility to satisfy outdated tests, and do not weaken or delete assertions to hide a source bug.

Keep source fixes minimal to the issues exposed by the tests; do not do opportunistic refactors during the sync.

## Source verification

When changing Rust source, add or update the relevant Rust unit tests and run the relevant unit tests before handing off the change. Choose additional source checks based on the scope and risk of the change; do not require the full check suite for every small iteration. Run e2e checks only when the user explicitly requests downstream sync or e2e validation. Report which checks ran and their results.

For broader source changes, the full check set is:

```bash
cargo build --release
cargo test
cargo clippy
cargo fmt --check
python3 scripts/check_arch.py
```

`scripts/check_arch.py` is advisory. If it fails only because the CLI dependency direction is reasonable or because new modules were added, report that and do not distort the design to satisfy a stale check; the architecture script can be updated separately.

## Commits

- The user makes commits. Do not create commits; provide a concise suggested commit message for the completed change.
- Default to a single-line message with no body; keep it concise.
- Follow Conventional Commits (`type(scope): subject`), in English, using the types configured in `pyproject.toml` and a module name for the scope.
- Mark breaking changes with `!` after the type and add a `BREAKING CHANGE: <description>` line in the body: use “old form → new form” when a direct replacement exists, otherwise describe the removal or summarize the change.
