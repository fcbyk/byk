---
name: byk-use
description: Use when the user runs, writes, or fixes byk aliases — any *.byk.json / .byk.json alias file, turning long commands into short `byk <name>` aliases, --cmd/--cwd/--mode/--desc/--private/--clone/--paths fields, placeholders, ${...} variables, --scope, -c builtins, or errors like "Unrecognized command or alias" and alias conflicts. Not for byk.config.json or byk.tap.json, which are not alias files.
---
<!-- managed by byk {{version}} ({{build}}): `byk -c skill install` overwrites this file; delete this line to keep local edits -->

# byk-use

An alias runner: commands live in `*.byk.json`, you call them by short names.

## Version first

The first comment records the byk build that generated this file. If `byk -V` reports another version or commit, this copy is stale — run `byk -c skill install` again.

Remote docs can lag behind the installed binary. Check both before trusting details:

- `byk -V` — the version you are actually driving.
- The remote docs state their version in `https://cli.fcbyk.com/llms.txt`; when it differs, behavior may differ too.
- `byk -h` and `byk -c <builtin> -h` describe the installed binary and always win over the docs.

## Two entry points

| Form | Meaning |
|---|---|
| `byk <alias...> [args]` | Run an alias from the merged space |
| `byk --scope <domain@file> <alias...>` | Run an alias from one file only |
| `byk -c <builtin> <args...>` | Run a builtin: `check`, `completion`, `config`, `file`, `hash`, `list`, `paths`, `resolve`, `skill` |

Builtins claim no alias names and are reachable only through `-c`: `byk file x` is an alias lookup, `byk -c file x` edits files.

## Running

The merged space is the current directory plus `~/.byk/alias/` (plus registered domains), scanned non-recursively. Every file has equal standing.

- `byk dev build` — descend by space-separated words, longest prefix wins, stop at a leaf, the remaining words become arguments.
- `byk --scope work@run build` — one file only: `work@<name>` for the current directory, `alias@<name>` for `~/.byk/alias/`, `work@` / `alias@` for the anonymous `.byk.json`. A domain may be abbreviated (`w@`, `a@`); file names and alias keys never.

## Alias files

- File name: letters, digits, `-`, `_`, CJK only. No `.`, `@`, `/`, spaces — an illegal name is skipped silently.
- `run.byk.json` has file key `run`; `.byk.json` is the anonymous form.
- Root is an object. Nested objects are groups addressed by spaces (`byk dev build`); inside `byk -c file` verbs the same path is written with dots (`dev.build`).
- Leaf value: a command string, an array of strings (joined with one space), or an object carrying `--cmd`.
- Keys cannot contain `@`, `.` or spaces; keys starting with `-` are ignored. Root `$schema` is ignored, while other `$`-prefixed names are aliases.
- Link file: the root is a path string, e.g. `"~/proj/web/run.byk.json"`. The link keeps its key and domain prefix; aliases and declarations come from the target.
- The same leaf defined by two files is a conflict: `byk <key>` lists the sources and refuses to run; `--scope` picks one.

## `--` fields

| Field | Type | Notes |
|---|---|---|
| `--cmd` | string \| string[] | The command; required on an executable leaf |
| `--cwd` | string | Working directory, inheritable |
| `--mode` | `normal` \| `interactive` \| `silent` | Default `normal`, inheritable |
| `--desc` | string \| `{zh, en}` | Shown in listings, not inheritable |
| `--paths` | string[] | Prepended to `PATH`; replaces the inherited list entirely |
| `--private` | boolean | Keeps the subtree out of the merged space, inheritable |
| `--clone` | boolean | `false` keeps the subtree out of `clone` copies, inheritable |
| `--recursive` | boolean | Allows re-entering the alias on the call chain, not inheritable |
| `--var` | object | File-level variable declarations |

All alias metadata fields use the `--` prefix. Ordinary alias keys cannot start with `-`; byk silently ignores them.

Inheritance runs file → group → alias, closest level wins. An object with only `--cwd` / `--mode` / `--private` / `--clone` and no `--cmd` is a group, not an executable alias.

## Placeholders

| Placeholder | Effect |
|---|---|
| `{env}` | Consumes `env` plus the value after it; that value is spliced in |
| `{{-tags}}` | Renders `-tags <value>` when given, disappears otherwise |
| `${0}` | The Nth argument, 0-based |
| `${args}` / `${...args}` | All arguments / those not consumed by other placeholders |

An alias without placeholders accepts no arguments — extra words are dropped. Values are single-quoted when spliced into `sh -c`, so spaces and `;` stay literal.

## Variables

`${file_dir}` (directory of the alias file), `${work_dir}` (directory byk was invoked from), `${byk_dir}` (`~/.byk`), plus file-level `--var` declarations. An undeclared `${...}` passes through to the shell.

- `$PWD` is reset to `--cwd` and cannot see the invocation directory — use `${work_dir}`.
- A relative `--cwd` or `--paths` resolves against the alias file's directory, not the invocation directory.

## Editing and verifying

Prefer the builtin for small edits; it keeps the JSON valid:

```bash
byk -c file alias@ops init
byk -c file alias@ops set build --cmd "go build -o bin/api ./cmd/api" --mode normal
byk -c file alias@ops json
byk -c check                  # exit 1 when there are problems
byk -c resolve build    # final command, cwd, mode — without running
```

`set` rewrites a shorthand string into `{ "--cmd": ... }` once metadata is added. Structural rewrites by hand are fine, then run `byk -c check`.

## Pitfalls

1. Scans are non-recursive: running inside a subdirectory does not see the project root's `*.byk.json`.
2. An illegally named file (`aaa.bbb.byk.json`) is skipped without any error.
3. A leaf and a group at the same path block the whole subtree, including tokens below it.
4. A missing placeholder value silently disappears — no error.
5. `--private` only hides aliases from the merged space; `--scope` still reaches them.
6. `--mode: "silent"` only suppresses byk's hint lines; it never skips an interactive confirmation.

## Docs

Details live remotely; fetch only the page you need:

- Index: https://cli.fcbyk.com/llms.txt
- Everything at once: https://cli.fcbyk.com/llms-full.txt
- One page: `https://cli.fcbyk.com/<path>.md`, e.g. `/docs/alias/config.md`, `/docs/alias/placeholders.md`, `/docs/cli/commands.md`, `/docs/cli/check.md`, `/docs/cli/file.md`, `/docs/cli/list.md`, `/docs/cli/paths.md`, `/docs/cli/resolve.md`
- Installed binary: `byk -h`, `byk -c file -h`, `byk -c file alias@ops set -h`
