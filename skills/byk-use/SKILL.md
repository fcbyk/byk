---
name: byk-use
description: Use when the user runs, writes, or fixes byk aliases — any *.byk.json / .byk.json alias file, turning long commands into short `byk <name>` aliases, --cmd/--cwd/--mode/--desc/--private/--recursive/--paths/--var fields, command arrays, placeholders, ${...} variables, taps (`byk -c tap` / `byk -c untap`), --scope <TAP | PATH>, the `--` terminator, -c builtins, or errors like "Unrecognized command or alias" and alias conflicts. Not for byk.config.json, which is not an alias file.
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
| `byk <alias...> [args]` | Run an alias from the merged space (tap files only) |
| `byk -- <alias...> [args]` | Run a top-level alias whose name starts with `-` |
| `byk --scope <TAP \| PATH> <alias...>` | Run an alias from one tap or file only |
| `byk -c <builtin> <args...>` | Run a builtin: `check`, `completion`, `lang`, `skill`, `tap`, `untap` |
| `byk --only-resolve [--scope <TAP \| PATH>] <key> [args...]` | Print the resolved alias as JSON without running it |
| `byk --list [COUNT]` / `byk -l [COUNT]` | List aliases in the merged space, optionally the first COUNT |

`--` ends CLI option parsing: `byk -- -deploy` runs a top-level alias named `-deploy`. Builtins claim no alias names and are reachable only through `-c`: `byk lang` is an alias lookup, `byk -c lang` shows or sets the interface language (`zh` / `en` / `auto`, default `auto`). A unique prefix works after `-c` (`byk -c ch` → `check`); ambiguous prefixes list the matches.

## Taps

A tap is a registered alias file: `byk -c tap <name> <file>` records `name → absolute path` in `~/.byk/cli/byk.config.json` (`byk.config.json`'s `taps` field). The file is not copied or moved. Bare `byk -c tap` lists taps (missing targets marked), `byk -c untap <name>` unregisters, re-registering the same name updates it.

- Only tapped files enter the merged space. Alias files in the current directory are NOT merged; they are reachable only through `--scope` with an explicit `./` path.
- Tap names follow file-name rules: letters, digits, `-`, `_`, CJK — never `.` or `/`.

## Running

- `byk dev build` — descend the merged space by space-separated words, longest prefix wins, stop at a leaf, the remaining words become arguments.
- `byk --scope <TAP \| PATH> ...`:
  - Bare name (no `.` or `/`) = tap addressing: `byk --scope demo build` runs the `demo` tap. It never falls back to a relative path.
  - Anything else is a path: `./run` for `run.byk.json` in the current directory, `.` for the anonymous `.byk.json`. Paths take absolute, relative, or `~/` forms; the `.byk.json` suffix may be omitted, and a directory (or trailing `/`) uses its anonymous `.byk.json` — e.g. `byk --scope ./../shared/ops build`, `byk --scope ./pkg/ build`.
  - A bare name with no matching tap reports the miss; when a same-named `.byk.json` exists in the current directory, the error reminds you to write `./`.

## Alias files

- File name: letters, digits, `-`, `_`, CJK only. No `.`, `@`, `/`, spaces — an illegal name is skipped silently.
- `run.byk.json` has file key `run`; `.byk.json` is the anonymous form. The file key is used in `--only-resolve` output and suggestions; `--scope` accepts a path to the file.
- Root is an object. Nested objects are groups addressed by spaces (`byk dev build`).
- Leaf value: a command string, a command array (mode tag `0` joins strings with one space, `1` runs directly, `2` runs other aliases in this file in order; omitting the tag defaults to `0`), or an object carrying `--cmd`.
- Keys cannot contain `@`, `.` or spaces; keys may start with `-` (fixed metadata names such as `--cmd` stay reserved). Root `$schema` is ignored, while other `$`-prefixed names are aliases. A top-level key starting with `-` is called as `byk -- -name`.
- The same leaf defined by two files is a conflict: `byk <key>` lists the sources and refuses to run; `--scope` picks one.

## `--` fields

| Field | Type | Notes |
|---|---|---|
| `--cmd` | string \| string[] \| `[0, fragment, ...]` \| `[1, program, ...args]` \| `[2, alias.path, ...]` \| `[3, alias.path, ...]` | The command; required on an executable leaf |
| `--cwd` | string | Working directory, inheritable |
| `--mode` | `normal` \| `interactive` \| `silent` | Default `normal`, inheritable |
| `--desc` | string \| `{zh, en}` | Shown in listings, not inheritable |
| `--paths` | string[] | Prepended to `PATH`; replaces the inherited list entirely |
| `--private` | boolean | Keeps the subtree out of the merged space, inheritable |
| `--recursive` | boolean | Allows re-entering the alias on the call chain, not inheritable |
| `--var` | object | File-level variable declarations |

All alias metadata fields use the `--` prefix; fixed metadata names are reserved. Ordinary alias keys may start with `-` but cannot reuse those names.

Inheritance runs file → group → alias, closest level wins. An object with only `--cwd` / `--mode` / `--private` and no `--cmd` is a group, not an executable alias.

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
- Relative sequence (mode `3`): `[3, "lint", "test"]` inside group `dev` runs `dev.lint` then `dev.test`. Paths resolve strictly against the containing group with no fallback to the file root; dotted paths descend within that group (`sub.task`). Same target rules as mode `2`, and `--only-resolve` emits the expanded full paths.
- Each direct-exec element becomes one argv item; spaces, `$VAR`, `*`, `;`, pipes, and redirections are not interpreted by a shell.
- Placeholders substitute verbatim inside each element, with no shell quoting or whitespace folding; `${args}` / `${...args}` / `{{key}}` in a plain element render into that one element.
- An element that is exactly `@` plus one placeholder expands as an array (`"@${args}"`, `"@${...args}"`, `"@{{key}}"`); an empty expansion drops the element.
- Interactive mode prompts placeholders, confirms the resolved argv, then runs it; `byk --only-resolve` returns `argv`. For sequence aliases (modes `2` and `3`) `--only-resolve` returns `sequence` (expanded full paths, without the mode tag) and omits `command` / `argv`; plugins must delegate those to byk.

## Variables

`${file_dir}` (directory of the alias file), `${work_dir}` (directory byk was invoked from), `${byk_dir}` (`~/.byk`), `${file_stem}` (file's own stem; anonymous `.byk.json` → `@`), `${cwd_node_bin}` (`node_modules/.bin` under the alias working directory, resolved at execution time only inside `--paths`), `${python}` (`python3` on Unix, `python` on Windows), plus file-level `--var` declarations. An undeclared `${...}` passes through to the shell.

Dependency addresses: `${deps_dir}` (`<file-dir>/.byk_deps/<stem>`), `${deps_pip_bin}` (`${deps_dir}/.venv`'s `bin` / `Scripts`), `${deps_npm_bin}` (`${deps_dir}/node_modules/.bin`), and ready commands `${py_venv_init}` (creates the venv) and `${init_deps}` (creates the directory and writes `.gitignore`). The `$deps` field is no longer interpreted; byk only expands these variables and creates nothing itself.

- `$PWD` is reset to `--cwd` and cannot see the invocation directory — use `${work_dir}`.
- A relative `--cwd` or `--paths` resolves against the alias file's directory, not the invocation directory.

## Editing and verifying

Edit the JSON directly; byk validates it on load:

```bash
byk -c check                  # exit 1 when there are problems (checks registered taps only)
byk -c check .                # check all *.byk.json in the current directory (or pass a dir path)
byk -c check <dir> --json     # JSON report for a directory (bare check --json is for taps)
byk --only-resolve build          # JSON: command, cwd, mode, ...; direct-exec adds argv; sequence adds sequence
byk --only-resolve --scope ./ops build   # look only in ./ops.byk.json (--scope may also come first)
byk --only-resolve --scope ../ops build  # any path; suffix optional, directory uses anonymous .byk.json
byk --only-resolve --scope ops build     # bare name: only the `ops` tap
byk --only-resolve -- -deploy     # resolve a key starting with -
byk --list                    # list aliases in the merged space (`-l` is the short form)
byk -c tap                    # list registered taps
byk -c tap ops ./ops.byk.json # register ./ops.byk.json as the tap `ops`
byk -c untap ops              # unregister the tap
```

`--only-resolve` always prints JSON; use `--` before a key starting with `-`. Structural edits by hand are fine, then run `byk -c check`.

## Pitfalls

1. Scans are non-recursive: running inside a subdirectory does not see the project root's `*.byk.json`.
2. Current-directory files do not merge until tapped: register with `byk -c tap <name> <file>` or address them with `--scope ./<name>`.
2. An illegally named file (`aaa.bbb.byk.json`) is skipped without any error.
3. A leaf and a group at the same path block the whole subtree, including tokens below it.
4. A missing placeholder value silently disappears — no error.
5. `--private` only hides aliases from the merged space; `--scope` still reaches them.
6. `--mode: "silent"` only suppresses byk's hint lines; it never skips an interactive confirmation.

## Docs

Details live remotely; fetch only the page you need:

- Index: https://cli.fcbyk.com/llms.txt
- Everything at once: https://cli.fcbyk.com/llms-full.txt
- One page: `https://cli.fcbyk.com/<path>.md`, e.g. `/docs/alias/config.md`, `/docs/alias/placeholders.md`, `/docs/cli/commands.md`, `/docs/cli/check.md`, `/docs/cli/list.md`, `/docs/cli/paths.md`, `/docs/cli/resolve.md`
- Installed binary: `byk -h`, `byk -c <builtin> -h`