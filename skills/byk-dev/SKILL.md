---
name: byk-dev
description: Development conventions and verification cadence for the byk repository: README, CHANGELOG, code comments, testing checkpoints, and commit messages. Use only when working on the byk project.
---

# byk-dev

Conventions for code and documentation changes in this repository.

**Record conventions that require human judgment.** CI checks formatting, lint, and tests. The current CI runs on pull requests, pushes to `main`, and manual dispatch (see `.github/workflows/ci.yml`). This skill covers local verification choices, documentation, and commits.

## Implementation scope

Do not change code unless the user clearly asks for implementation. Questions and design discussions call for analysis only; asking a question does not authorize related code changes.

## Branches and integration

`main` and `minor` are long-lived branches. `main` is the primary, released line; `minor` is the integration branch for the next release. Do not do feature development directly on `main`.

- Small, focused changes that fit cleanly in one commit may go directly to `minor`.
- Create a short-lived feature branch from `minor` for work that needs multiple commits, spans a larger change, is still evolving, or needs isolation for review. Keep the branch focused on one coherent piece of work.
- Squash a feature branch into `minor` by default, producing one commit for the feature. If its individual commits each have lasting value and should remain visible, rebase the private feature branch onto the latest `minor` and fast-forward it into `minor` instead.
- Rebase is allowed only for a short-lived branch that is private to the current work. Never rebase `main`, `minor`, or a branch that others are using; rebasing rewrites commit hashes and disrupts anyone based on the old history.
- Use a regular merge commit only when preserving the branch topology is intentional. Otherwise prefer squash or fast-forward integration.
- Delete short-lived feature branches after integration. Keep `main` and `minor`.
- When `minor` is ready for release, fast-forward `main` to `minor`. There is currently no separate hotfix workflow for `main`.

## Verification

While requirements or design are still under discussion and may change, do not rerun expensive checks after every small edit. Keep iteration moving with fast, low-cost checks such as formatting, compilation, or targeted tests, choosing checks based on their cost and the risk of the current change.

Once the design is stable and the change is ready to commit, run the appropriate full tests or end-to-end checks together. Defer checks that require rebuilding an isolated environment, downloading dependencies again, or running the full E2E suite until this checkpoint so design changes do not waste that effort.

If the design changes after verification, continue iterating with low-cost checks. Do not rerun expensive checks just because a few lines changed; wait until the next stable, pre-commit checkpoint. Run them earlier when the user explicitly asks or when the current risk requires results to decide what to do next. Do not defer inexpensive checks just because the design is unsettled.

## Docs, changelog, and extensions

Keep user-facing documentation with the feature it describes. Once a behavior or interface is stable, update the relevant docs on the same feature branch or PR before it is integrated into `minor`. A separate documentation commit is fine; avoid documenting behavior that is still likely to change.

Add one curated, user-facing entry to both CHANGELOGs for each completed, release-worthy change, not for each commit. For a feature branch, add the entry when the change is stable and ready to merge into `minor`. For a small change developed directly on `minor`, include the entry with the completed change. Do not add entries for intermediate implementation commits or leave the entire changelog until release preparation. The release script archives the existing `Unreleased` section; it does not write the entries.

The root CHANGELOGs cover the CLI only. IDE extension changes (VS Code and JetBrains plugins under `extensions/`) are released separately and do not get entries in `CHANGELOG.md` or `CHANGELOG.zh.md`.

The CHANGELOGs are maintained by hand so entries can be grouped, translated, and written with migration details. `cz changelog` may be used to draft or check entries, but do not use its output to overwrite the bilingual CHANGELOGs. The current release flow does not use it as the source of release notes.

Treat each CHANGELOG as the net user-visible difference between the previous release and the upcoming one, not as a summary of commits. Include only changes that remain in the release. Do not add a separate bug-fix entry for a defect introduced and fixed within the same unreleased feature cycle; describe the feature's final behavior once. If a new feature is removed before release, remove its entry too. A fix for a defect that was present in the previous release is a separate change and should be listed.

Update the VS Code extension in the same feature work when a CLI behavior, protocol, configuration format, or schema change requires extension changes. Leave the extension alone when it is unaffected. Update the extension `version` and `bykBinaryVersion` during release preparation: `bykBinaryVersion` must match the CLI release; the extension's patch version may advance independently within the same CLI major/minor line and resets to `0` when that line changes. Follow `scripts/release.py` for the exact version update.

## IDE platform constraints

When working on VS Code or JetBrains extensions, distinguish an extension defect from a host-platform bug or unsupported capability. If the request depends on a platform limitation, do a bounded check of the official API documentation or a relevant platform issue, then explain the limitation and its impact to the user. If it is not confirmed, say what remains uncertain instead of presenting it as fact. Do not fight the host with private APIs, brittle hacks, or repeated speculative rewrites and tests. Use a workaround only when it relies on a documented, supported extension point; otherwise describe supported alternatives, or state clearly that the requested behavior is not currently feasible.

## README

The README is for first-time users: what the project is, how to install it, and how to run it once. It is **not** a table of contents for the docs.

- Keep one line per command area: its form and one sentence about what it does. Put verb lists, arguments, and behavior details in the docs instead of repeating what `-h` already shows. The `file` line is the exception: its verb list describes what users can do with alias files.
- Say that built-in commands are available only through `-c` and do not occupy alias names. You may mention names such as `file` or `resolve`, but do not list their verbs.
- Prefer the smallest copyable command examples. Include output or notes only when they help a first-time user; avoid repeating details already covered by the docs or `-h`.
- Keep `README.md` and `README.zh.md` in sync: their structure, item counts, and links must match.

## CHANGELOG

The CHANGELOG answers only “what changed.” Keep each entry to one short paragraph; put reasons and implementation details in the docs.

- Use one entry per feature, usually one or two lines. Do not include implementation details, design arguments, or test counts.
- Keep one feature together instead of splitting it into several entries. For example, combine `special@config`, `special@tap`, `special@shell`, the banner, and `special@` completion into one **`special@` special file** entry; combine `$deps` proxy handling and progress reporting as well.
- Put details in `docs/content/{en,zh}/cli/` instead of repeating them in the CHANGELOG. Details such as `special@shell` detection order and write behavior belong only in `builtin.mdx`.
- State breaking changes as “old form → new form” and include necessary values. If combining entries removes the only place a value was documented, keep that value in the combined entry (for example, `direct` / `ghproxy` in the `net-github` entry).
- Keep the existing structure: `## Unreleased` with `### Breaking Changes`, `### Features`, and `### Bug Fixes`; version headings use the form `## v0.8.2 (2026-11-20)`.
- Format entries as `- **scope**: description`; wrap code in the description in backticks.
- Keep `CHANGELOG.md` and `CHANGELOG.zh.md` aligned in entry order, count, and section headings. The generated `docs/content/{en,zh}/changelog.mdx` files must not be edited by hand.

## Code comments

Comments explain **why**, not what the code already makes clear.

- Prefer one-line comments. If an explanation needs more than two lines, consider splitting the code or moving the explanation to the docs.
- Avoid lists, background essays, and repetition of information already expressed by names or types.
- Module-level `//!` comments should say what the module owns and, at most, mention one easy-to-miss pitfall. Put design trade-offs in the docs.
- If a longer explanation is necessary, put it in `docs/` and leave a short pointer in the comment.

## Commits

By default, use a one-line commit message with no body:

```
feat(filecmd): add special@shell for shell completion
```

- Write in English using `type(scope): subject`. Start the subject with a lowercase letter; omit the period and emoji. Put code terms in backticks, such as `byk -c paths` and `--scope`.
- Use the types configured in `pyproject.toml`: `feat`, `fix`, `refactor`, `docs`, `perf`, `test`, `style`, or `chore`. Use a module name for the scope, such as `filecmd`, `completion`, `aliases`, `api`, or `docs`.
- Mark breaking changes with `!` after the type (for example, `feat(filecmd)!: ...`) and include a `BREAKING CHANGE: <description>` line in the body. Explain how to migrate using “old form → new form”:

  ```
  feat(filecmd)!: move file verbs to space separated form

  BREAKING CHANGE: `work@file.set` -> `work@file set`, `global@file.set` -> `global@file set`
  ```

  The title names the change; the `BREAKING CHANGE:` line tells users how to migrate. The `!` marker is not in commitizen's parsing regex, but the hand-written CHANGELOG is unaffected.
- Prefer separate commits for unrelated changes. If they must share a commit, explain each in the body. Also use a body when a one-line subject cannot explain the change. Breaking changes need a body so users can find the migration instructions.

Keep each body line short and say what changed and why. Do not repeat details already in the docs; add only context needed to understand the commit.

## Self-review

After changing the README, CHANGELOG, comments, or a commit body, ask: is this detail already in the docs? Can this be shorter? If so, remove the repetition or shorten it.
