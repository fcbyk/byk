---
name: byk-use
description: Use when the user runs, writes, or fixes byk aliases — any *.byk.json / .byk.json alias file, turning long commands into short `byk <name>` aliases, --cmd/--cwd/--mode/--desc/--private/--clone/--recursive/--paths/--var fields, command arrays, placeholders, ${...} variables, object mode (`byk cli.*` / `byk alias.*` / `byk ref.*`, `byk alias.run <path>`), `--` terminator, or errors like "Unrecognized command or alias" and alias conflicts. Not for byk.config.json or byk.tap.json, which are not alias files.
---
<!-- managed by byk {{version}} ({{build}}): `byk cli.skill.install` overwrites this file; delete this line to keep local edits -->

# byk-use

An alias runner: commands live in `*.byk.json`, you call them by short names.

## Version first

The first comment records the byk build that generated this file. If `byk -V` reports another version or commit, this copy is stale — run `byk cli.skill.install` again.

Remote docs can lag behind the installed binary. Check both before trusting details:

- `byk -V` — the version you are actually driving.
- The remote docs state their version in `https://cli.fcbyk.com/llms.txt`; when it differs, behavior may differ too.
- `byk -h`, `byk cli.help`, and `byk alias.help` describe the installed binary and always win over the docs.

## Entry points

| Form | Meaning |
|---|---|
| `byk <alias...> [args]` | Run an alias from the merged space (the alias directory) |
| `byk -- <alias...> [args]` | Run a top-level alias whose name starts with `-` |
| `byk alias.run <path> <alias...> [args]` | Run an alias from one file, given by path |
| `byk ref.<name> <alias...> [args]` | Run an alias from `<alias dir>/<name>.byk.json` |
| `byk alias.anon <alias...> [args]` | Run an alias from `<alias dir>/.byk.json` |
| `byk cli.*` / `byk alias.*` / `byk ref.*` | Run byk's own commands as object functions, e.g. `byk cli.help`, `byk alias.check format=json` |

`--` ends CLI option parsing: `byk -- -deploy` runs a top-level alias named `-deploy`. A first word containing `.` is an object path, not an alias; object functions claim no alias names: `byk file x` is an alias lookup, `byk alias.file x` edits a file. The old `-c <builtin>` and global `--scope` entry points are gone (`byk -c ...` / `byk --scope ...` report `Unknown option`). Every object with a `help` child answers `byk <object>.help` (`byk cli.help`, `byk alias.help`, `byk alias.hash.help`).

## Running

The merged space is the alias directory — `~/.byk/alias/` by default, changed with `byk alias.dir [path]`. It is scanned non-recursively and every file has equal standing. The current working directory is **not** scanned: a project file runs by path with `alias.run`.

- `byk dev build` — descend by space-separated words, longest prefix wins, stop at a leaf, the remaining words become arguments.
- `byk alias.run ./run.byk.json dev build` — one file only. The path is a normal path: `~` expands, relative paths resolve from the current directory, `.byk.json` may be omitted, and a directory means its `.byk.json`.
- `byk alias.run ./run.byk.json` with no alias path lists the file's aliases; landing on a group lists its children.
- `byk ref.ops deploy prod` — the same as `alias.run ~/.byk/alias/ops.byk.json deploy prod`, without typing the path. `byk alias.anon build` is the anonymous form.
- File commands are dot children of the file object: `byk ref.ops.set build --cmd "make"`, `byk ref.ops.json`, `byk ref.ops.help`; `byk alias.anon.init` creates the anonymous file. A space instead of a dot runs an alias: `byk ref.ops init` means "run the alias named `init`".

## Alias files

- File name: letters, digits, `-`, `_`, CJK only. No `.`, `@`, `/`, spaces — an illegal name is skipped silently.
- `run.byk.json` has file key `run`; `.byk.json` is the anonymous form.
- Root is an object. Nested objects are groups addressed by spaces (`byk dev build`); inside `byk alias.file` verbs the same path is written with dots (`dev.build`).
- Leaf value: a command string, a command array (mode tag `0` joins strings with one space, `1` runs directly, `2` runs other aliases in this file in order, `3` runs them relative to the containing group; omitting the tag defaults to `0`), or an object carrying `--cmd`.
- Keys cannot contain `@`, `.` or spaces; keys may start with `-` (fixed metadata names such as `--cmd` stay reserved). Root `$schema` is ignored, while other `$`-prefixed names are aliases. A top-level key starting with `-` is called as `byk -- -name`.
- Link file: the root is a path string, e.g. `"~/proj/web/run.byk.json"`. The link keeps its key; aliases and declarations come from the target.
- The same leaf defined by two files is a conflict: `byk <key>` lists the sources and refuses to run, suggesting `byk ref.<stem> <key>` / `byk alias.anon <key>`; that form picks one file.

## `--` fields

| Field | Type | Notes |
|---|---|---|
| `--cmd` | string \| string[] \| `[0, fragment, ...]` \| `[1, program, ...args]` \| `[2, alias.path, ...]` \| `[3, alias.path, ...]` | The command; required on an executable leaf |
| `--cwd` | string | Working directory, inheritable |
| `--mode` | `normal` \| `interactive` \| `silent` | Default `normal`, inheritable |
| `--desc` | string \| `{zh, en}` | Shown in listings, not inheritable |
| `--paths` | string[] | Prepended to `PATH`; replaces the inherited list entirely |
| `--private` | boolean | Keeps the subtree out of the merged space, inheritable |
| `--clone` | boolean | `false` keeps the subtree out of `clone` copies, inheritable |
| `--recursive` | boolean | Allows re-entering the alias on the call chain, not inheritable |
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
- Relative sequence (mode `3`): `[3, "lint", "test"]` inside group `dev` runs `dev.lint` then `dev.test`. Paths resolve strictly against the containing group with no fallback to the file root; dotted paths descend within that group (`sub.task`). Same target rules as mode `2`, and resolution emits the expanded full paths.
- Each direct-exec element becomes one argv item; spaces, `$VAR`, `*`, `;`, pipes, and redirections are not interpreted by a shell.
- Placeholders substitute verbatim inside each element, with no shell quoting or whitespace folding; `${args}` / `${...args}` / `{{key}}` in a plain element render into that one element.
- An element that is exactly `@` plus one placeholder expands as an array (`"@${args}"`, `"@${...args}"`, `"@{{key}}"`); an empty expansion drops the element.
- Interactive mode prompts placeholders, confirms the resolved argv, then runs it; `byk alias.resolve` returns `argv`. For sequence aliases (modes `2` and `3`) resolution returns `sequence` (expanded full paths, without the mode tag) and omits `command` / `argv`; plugins must delegate those to byk.

## Variables

`${file_dir}` (directory of the alias file), `${work_dir}` (directory byk was invoked from), `${byk_dir}` (`~/.byk`), `${file_stem}` (file's own stem; anonymous `.byk.json` → `@`), `${cwd_node_bin}` (`node_modules/.bin` under the alias working directory, resolved at execution time only inside `--paths`), `${python}` (`python3` on Unix, `python` on Windows), plus file-level `--var` declarations. An undeclared `${...}` passes through to the shell.

Dependency addresses: `${deps_dir}` (`<file-dir>/.byk_deps/<stem>`), `${deps_pip_bin}` (`${deps_dir}/.venv`'s `bin` / `Scripts`), `${deps_npm_bin}` (`${deps_dir}/node_modules/.bin`), and ready commands `${py_venv_init}` (creates the venv) and `${init_deps}` (creates the directory and writes `.gitignore`). The `$deps` field is no longer interpreted; byk only expands these variables and creates nothing itself.

- `$PWD` is reset to `--cwd` and cannot see the invocation directory — use `${work_dir}`.
- A relative `--cwd` or `--paths` resolves against the alias file's directory, not the invocation directory.

## Editing and verifying

Prefer the object functions for small edits; they keep the JSON valid:

```bash
byk alias.file ~/.byk/alias/ops.byk.json init   # or: byk ref.ops.init
byk ref.ops.set build --cmd "go build -o bin/api ./cmd/api" --mode normal
byk ref.ops.json                                # print the file
byk alias.file ./run.byk.json path              # absolute path of any alias file
byk alias.check                                 # check the alias directory; exit 1 on problems
byk alias.check ./run.byk.json                  # check the directory holding one file
byk alias.check format=json                     # structured report
byk alias.resolve ./run.byk.json build          # JSON: command, cwd, mode, ... (one file)
byk alias.resolve ./ops.byk.json -deploy        # dash-prefixed keys are ordinary arguments here
byk alias.preview dev build                     # resolved-space JSON, exactly what byk <args> would run
byk alias.preview -- -deploy                    # same as byk -- -deploy, without running it
byk alias.paths                                 # alias files in the alias directory, one path per line
byk alias.paths ./proj format=json              # paths in another directory, as a JSON array
byk alias.dir                                   # the directory the merged space scans
```

`alias.run(path, ...args)` and `alias.resolve(path, ...args)` take the file path first, then the alias path and arguments. `alias.preview(...args)` takes the same words as `byk` and prints the same JSON contract; non-alias routes (help, version, options, object paths) print the JSON string `"not an alias"`. `alias.file` takes any alias file path; use `ref.<name>` / `alias.anon` only for the alias directory. `set` rewrites a shorthand string into `{ "--cmd": ... }` once metadata is added. Structural rewrites by hand are fine, then run `byk alias.check`.

## Pitfalls

1. Scans are non-recursive and cover the alias directory only: a `*.byk.json` in a project is invisible to `byk <key>` — run it with `alias.run <path>`, or copy it into the alias directory (`byk ref.<name>.clone <path>`).
2. An illegally named file (`aaa.bbb.byk.json`) is skipped without any error.
3. A leaf and a group at the same path block the whole subtree, including tokens below it.
4. A missing placeholder value silently disappears — no error.
5. `--private` only hides aliases from the merged space; `alias.run` and `ref.<name>` still reach them.
6. `--mode: "silent"` only suppresses byk's hint lines; it never skips an interactive confirmation.
7. If the integrity hash lock is on (`byk alias.hash.lock`), editing protected alias files in that directory blocks alias execution until `byk alias.hash.update <dir> yes=true`; `byk alias.hash.status` / `verify` / `remove` inspect or clear it. The lock file is `.byk-lock`.

## Docs

Details live remotely; fetch only the page you need:

- Index: https://cli.fcbyk.com/llms.txt
- Everything at once: https://cli.fcbyk.com/llms-full.txt
- One page: `https://cli.fcbyk.com/<path>.md`, e.g. `/docs/alias/config.md`, `/docs/alias/placeholders.md`, `/docs/cli/commands.md`, `/docs/cli/object.md`, `/docs/cli/check.md`, `/docs/cli/file.md`, `/docs/cli/hash.md`, `/docs/cli/list.md`, `/docs/cli/paths.md`, `/docs/cli/resolve.md`
- Installed binary: `byk -h`, `byk cli.help`, `byk alias.help`, `byk alias.file -h`, `byk alias.file <path> set -h`
