---
name: byk-use
description: Use when the user runs, writes, or fixes byk aliases — any *.byk.json / .byk.json alias file, turning long commands into short `byk <name>` aliases, --cmd/--cwd/--mode/--desc/--private/--untrust/--clone/--paths/--var fields, command arrays, placeholders, ${...} variables, `DOMAIN@NAME` file addresses, `--` terminator, `.builtin` commands, or errors like "Unrecognized command or alias" and alias conflicts. Not for byk.config.json, which is not an alias file.
---
<!-- managed by byk {{version}} ({{build}}): `byk .skill install` overwrites this file; delete this line to keep local edits -->

# byk-use

An alias runner: commands live in `*.byk.json`, you call them by short names.

## Version first

The first comment records the byk build that generated this file. If `byk -V` reports another version or commit, this copy is stale — run `byk .skill install` again.

Remote docs can lag behind the installed binary. Check both before trusting details:

- `byk -V` — the version you are actually driving.
- The remote docs state their version in `https://cli.fcbyk.com/llms.txt`; when it differs, behavior may differ too.
- `byk -h`, `byk .help`, `byk .help <topic>`, and `byk .<builtin> -h` describe the installed binary and always win over the docs. `byk .help` lists commands and concepts (`domain`, `file`, `alias`); `byk .help check` equals `byk .check -h`.

## Entry points

| Form | Meaning |
|---|---|
| `byk <alias...> [args]` | Run an alias from the merged space |
| `byk -- <alias...> [args]` | Run a top-level alias whose name starts with `-` |
| `byk <domain@file> <alias...>` | Run an alias from one file only |
| `byk <domain@file>.<method> [args...]` | Edit that alias file: `init`, `set`, `remove`, `json`, `path`, `destroy`, `clear`, `rename`, `clone`, `merge`, `link`, `trust`, `untrust`, `help` |
| `byk .<builtin> <args...>` | Run a builtin: `check`, `completion`, `config`, `curl`, `hash`, `help`, `list`, `paths`, `preview`, `skill` |

`--` ends CLI option parsing: `byk -- -deploy` runs a top-level alias named `-deploy`. Builtins claim no alias names and are reachable only through a leading `.`: `byk file x` is an alias lookup, `byk .check` runs the builtin. Alias files are edited with file-object methods: `byk alias@ops.init`, `byk alias@ops.set clean --cmd "..."`, `byk alias@ops.json`, `byk alias@ops.help`. `byk .help` (or `byk .`) lists help topics — built-in commands and concepts (`domain`, `file`, `alias`); `byk .help <topic>` explains one, and a unique prefix works. A builtin name may be abbreviated (`byk .pa` → `.paths`, `byk .pr` → `.preview`); ambiguous prefixes list the matches.

## Running

The merged space is the current directory plus `~/.fcbyk/alias/`, scanned non-recursively — those are the only two domains, and neither can be configured. Every file has equal standing.

- `byk dev build` — descend by space-separated words, longest prefix wins, stop at a leaf, the remaining words become arguments.
- `byk work@run build` — one file only: a first word containing `@` is a file address; `work@<name>` for the current directory, `alias@<name>` for `~/.fcbyk/alias/`, `work@` / `alias@` for the anonymous `.byk.json`. A domain may be abbreviated (`w@`, `a@`); file names and alias keys never.

## Alias files

- File name: letters, digits, `-`, `_`, CJK only. No `.`, `@`, `/`, spaces — an illegal name is skipped silently.
- `run.byk.json` has file key `run`; `.byk.json` is the anonymous form.
- Root is an object. Nested objects are groups addressed by spaces (`byk dev build`); in file methods (`byk alias@ops.set`) the same path is written with dots (`dev.build`).
- Leaf value: a command string, a command array (mode tag `0` joins strings with one space, `1` runs directly, `2` runs other aliases in this file in order; omitting the tag defaults to `0`), or an object carrying `--cmd`.
- Keys cannot contain `@`, `.` or spaces; keys may start with `-` (fixed metadata names such as `--cmd` stay reserved). Root `$schema` is ignored, while other `$`-prefixed names are aliases. A top-level key starting with `-` is called as `byk -- -name`.
- Link file: the root is a path string, e.g. `"~/proj/web/run.byk.json"`. The link keeps its key and domain prefix; aliases and declarations come from the target.
- The same leaf defined by two files is a conflict: `byk <key>` lists the sources and refuses to run; `byk <domain@file> <key>` picks one.

## `--` fields

| Field | Type | Notes |
|---|---|---|
| `--cmd` | string \| string[] \| `[0, fragment, ...]` \| `[1, program, ...args]` \| `[2, alias.path, ...]` \| `[3, alias.path, ...]` | The command; required on an executable leaf |
| `--cwd` | string | Working directory, inheritable |
| `--mode` | `normal` \| `interactive` \| `silent` | Default `normal`, inheritable |
| `--desc` | string \| `{zh, en}` | Shown in listings, not inheritable |
| `--paths` | string[] | Prepended to `PATH`; replaces the inherited list entirely |
| `--private` | boolean | Keeps the subtree out of the merged space, inheritable |
| `--untrust` | boolean | Root only: `true` marks the file untrusted — leaves the merged space (forced private), ignores every `--mode`, forces interactive (`y/n`) confirmation in a real terminal; remote `clone`/`merge` stamp it, `--trust` skips; `.trust` clears, `.untrust` writes |
| `--clone` | boolean | `false` keeps the subtree out of `clone` copies, inheritable |
| `--var` | object | File-level variable declarations |

All alias metadata fields use the `--` prefix; fixed metadata names are reserved. Ordinary alias keys may start with `-` but cannot reuse those names.

Inheritance runs file → group → alias, closest level wins. An object with only `--cwd` / `--mode` / `--private` / `--clone` and no `--cmd` is a group, not an executable alias.

## Placeholders

| Placeholder | Effect |
|---|---|
| `{env}` | Consumes `env` plus the value after it; that value is spliced in |
| `{{-tags}}` | Renders `-tags <value>` when given, disappears otherwise |
| `${0}` | The Nth argument, 0-based |
| `${args}` / `${...args}` | All arguments / those not consumed by other placeholders |

An alias without placeholders accepts no arguments — extra words are dropped. Values are single-quoted when spliced into `sh -c`, so spaces and `;` stay literal. In interactive mode `${args}` / `${...args}` are prompted too: the `args:` / `...args:` prompt shows remaining CLI arguments as a hint and appends typed words.

## Command arrays

An array leaf or `--cmd` starts with an optional mode tag: `0` joins strings with one space, `1` runs directly, `2` runs other aliases in the same file in order from the file root, `3` runs them in order relative to the containing group, and no tag defaults to `0`.

- Shell join (mode `0` or untagged): `["echo a &&", "echo b"]` and `[0, "echo a &&", "echo b"]` both become `echo a && echo b`. Empty arrays, a tag-only `[0]`, or non-strings are rejected.
- Direct exec (mode `1`): `[1, program, args...]` — the rest is argv run directly without a shell.
- Sequence (mode `2`): `[2, "dev.lint", "dev.test"]` — each element is a dot-separated alias path from this file's root. Targets run in order, each in its own byk child process; failures do not stop later targets and exit codes are combined with bitwise OR. Targets must be executable leaves in the same file and cannot themselves be mode `2` (no nesting).
- Relative sequence (mode `3`): `[3, "lint", "test"]` inside group `dev` runs `dev.lint` then `dev.test`. Paths resolve strictly against the containing group with no fallback to the file root; dotted paths descend within that group (`sub.task`). Same target rules as mode `2`, and `preview` emits the expanded full paths.
- Each direct-exec element becomes one argv item; spaces, `$VAR`, `*`, `;`, pipes, and redirections are not interpreted by a shell.
- Placeholders substitute verbatim inside each element, with no shell quoting or whitespace folding; `${args}` / `${...args}` / `{{key}}` in a plain element render into that one element.
- An element that is exactly `@` plus one placeholder expands as an array (`"@${args}"`, `"@${...args}"`, `"@{{key}}"`); an empty expansion drops the element.
- Interactive mode prompts placeholders, confirms the resolved argv, then runs it; `byk .preview` returns `argv`. For sequence aliases (modes `2` and `3`) `preview` returns `sequence` (expanded full paths, without the mode tag) and omits `command` / `argv`; plugins must delegate those to byk.

## Variables

`${file_dir}` (directory of the alias file), `${work_dir}` (directory byk was invoked from), `${FCBYK_HOME}` (the CLI root, `~/.fcbyk` by default or the `FCBYK_HOME` environment variable), `${file_stem}` (file's own stem; anonymous `.byk.json` → `@`), `${cwd_node_bin}` (`node_modules/.bin` under the alias working directory, resolved at execution time only inside `--paths`), `${python}` (`python3` on Unix, `python` on Windows), plus file-level `--var` declarations. An undeclared `${...}` passes through to the shell.

Dependency addresses: `${deps_dir}` (`<file-dir>/.byk_deps/<stem>`), `${deps_pip_bin}` (`${deps_dir}/.venv`'s `bin` / `Scripts`), `${deps_npm_bin}` (`${deps_dir}/node_modules/.bin`), and ready commands `${py_venv_init}` (creates the venv) and `${init_deps}` (creates the directory and writes `.gitignore`). The `$deps` field is no longer interpreted; byk only expands these variables and creates nothing itself.

- `$PWD` is reset to `--cwd` and cannot see the invocation directory — use `${work_dir}`.
- A relative `--cwd` or `--paths` resolves against the alias file's directory, not the invocation directory.

## Editing and verifying

Prefer file methods for small edits; they keep the JSON valid:

```bash
byk alias@ops.init
byk alias@ops.set build --cmd "go build -o bin/api ./cmd/api" --mode normal
byk alias@ops.json
byk .check                  # exit 1 when there are problems
byk .preview build          # JSON: command, cwd, mode, ...; direct-exec adds argv; sequence adds sequence
byk .preview -- -deploy     # preview a key starting with -
byk .paths                  # cli paths and every scanned alias file: key and absolute path
```

`preview` takes the same words as `byk` and always prints JSON: an object for a hit, a string otherwise (including `not an alias`); it has no `-h` (every word, including `-h`, goes to the same parser as `byk`), and a broken lock blocks it like execution. `set` rewrites a shorthand string into `{ "--cmd": ... }` once metadata is added. Structural rewrites by hand are fine, then run `byk .check`.

## Pitfalls

1. Scans are non-recursive: running inside a subdirectory does not see the project root's `*.byk.json`.
2. An illegally named file (`aaa.bbb.byk.json`) is skipped without any error.
3. A leaf and a group at the same path block the whole subtree, including tokens below it.
4. A missing placeholder value silently disappears — no error.
5. `--private` only hides aliases from the merged space; a file address still reaches them.
6. `--mode: "silent"` only suppresses byk's hint lines; it never skips an interactive confirmation.
7. If the integrity hash lock is on (`byk .hash lock`), editing alias files in `~/.fcbyk/alias/` blocks alias execution until `byk .hash lock --new`; while locked `work@` leaves the merged space. `.trust` / `.untrust` also edit the file and need a lock rebuild afterwards.
8. An untrusted file (`--untrust: true`) is forced private and ignores its own `--mode`; only an exact file address reaches it, and execution needs a real terminal and a `y/n` confirmation. Remote `clone`/`merge` stamp it (`--trust` skips); `.trust` / `.untrust` clear or set the mark. `byk .preview` reports `untrusted` and omits `command`/`argv`/`sequence` for it.

## Docs

Details live remotely; fetch only the page you need:

- Index: https://cli.fcbyk.com/llms.txt
- Everything at once: https://cli.fcbyk.com/llms-full.txt
- One page: `https://cli.fcbyk.com/<path>.md`, e.g. `/docs/alias/config.md`, `/docs/alias/placeholders.md`, `/docs/cli/commands.md`, `/docs/cli/check.md`, `/docs/file.md`, `/docs/cli/list.md`, `/docs/cli/paths.md`, `/docs/cli/preview.md`
- Installed binary: `byk -h`, `byk alias@ops.help`, `byk alias@ops.set -h`
