## Unreleased

### Breaking Changes

- **Home directory**: the CLI root moves from `~/.byk` to `~/.fcbyk` and can be overridden with the `FCBYK_HOME` environment variable — the alias directory is `<root>/alias`, settings and the lock file move to `<alias>/.cli/` (`byk.config.json`, `byk.lock.json`), and the install scripts put the binary in `<root>/bin`; the old `~/.byk` directory is no longer read, and `byk .paths` appends `(FCBYK_HOME)` when the root comes from the environment. An empty `FCBYK_HOME` falls back to the default, a leading `~` is expanded, relative paths and existing non-directories fail at startup, and a missing directory is created on first write
- **Variables**: the built-in `${byk_dir}` is renamed to `${FCBYK_HOME}` — it expands to the resolved CLI root (`FCBYK_HOME` or `~/.fcbyk`); `byk_dir` is no longer recognized
- **Global routing**: `--scope <DOMAIN@NAME>` is removed — `byk --scope work@file key` → `byk work@file key`; a first token containing `@` is the file address, `--scope` is now an unknown option, the `--scope` usage page and domain list are removed, and `.resolve` takes the file address as its first argument instead of `--scope <file>`
- **File methods**: the `file` builtin is removed — `byk -c file alias@ops set clean --cmd ...` → `byk alias@ops.set clean --cmd ...`; a `.` after the file address picks a file method (`init`, `destroy`, `clear`, `set`, `remove`, `json`, `path`, `rename`, `clone`, `merge`, `link`, `help`), a space still addresses aliases inside the file, `byk alias@ops.help` / `byk alias@ops.` prints the method index, and `byk .file` reports `Unknown command: file`
- **Help topics**: `byk -h` is now a concise quick page — one usage line, options, a `More help: byk .help <command | concept>` pointer, and the top-level aliases (still capped at 20 with a `byk .list` pointer); the full synopsis and built-in command list moved to `byk .help`, which now takes an optional topic: `byk .help` lists built-in commands and concept guides (`domain`, `file`, `alias`), `byk .help <command>` prints the same page as `byk .<command> -h`, and `byk .help <concept>` prints that guide
- **Dot builtins**: `-c <COMMAND>` is removed — `byk -c check` → `byk .check`, `byk -c resolve ...` → `byk .resolve ...`; a first token starting with `.` is a built-in command (`byk .` is the same as `byk .help`), `-c` is now an unknown option, the `-c` option row is removed from `-h`, the three-line usage replaces the single line, `byk .help` lists the built-in commands (no arguments for now), and completion offers `.command` candidates only after a leading `.`
- **Paths**: `alias-files` is removed — `byk .paths alias-files [DOMAIN]` → `byk .paths [cli|work|alias]`; bare `byk .paths` now prints three sections in order (`cli`, then `work`, then `alias`, separated by lines of dashes, empty file lists skipped) with no leading or trailing blank lines, an empty `work` / `alias` target prints `none`, `byk .paths cli` prints the home directory and alias directory (`Home directory` / `Alias directory`), `byk .paths work` / `alias` lists that domain's alias files, `byk .paths --json` is now `{ "cli": { "root", "alias" }, "work": {...}, "alias": {...} }` (the config path is no longer printed; use `byk .config -h`), and an unknown target reports `unknown target` listing `cli, work, alias`
- **File domains**: custom domains and their config are removed — only `work` (current directory) and `alias` (`~/.fcbyk/alias/`) remain, fixed and non-configurable; `domains` is no longer a setting (`byk .config set --new domains.<name>.path ...` is gone and a `domains` key in `byk.config.json` is ignored), `byk .config list` drops its domains table and the `domains` key in `--json`, `byk .check --json` drops `configWarnings`, the lock file is version 2 with a single `files` map of the alias directory (the `config` hash and per-domain map are gone, so config changes no longer invalidate the lock); to give a file outside these directories a global name, link it into the alias directory (`byk alias@<name>.init --link <path>`)
- **Tap index**: the `tap:` source prefix and the `byk.tap.json` format are removed — `byk alias@ops.clone tap:user/repo/build` → `byk alias@ops.clone github:user/repo/path/to/build.byk.json` (or a raw URL); `clone` and `merge` accept local paths, `work@`/`alias@`, URLs, `github:`, and `gitee:` only, a `tap:` source now reports `Unknown source prefix: tap` listing `github, gitee`, `byk.tap.json` is no longer recognized or validated, and the VS Code tap schema, validation registration, and completion support are removed
- **Preview**: `resolve` is renamed to `preview` — `byk .resolve <key> [args...]` → `byk .preview <args...>`; `preview` takes the exact words of `byk <args>` (no own options; `-h` goes to the same parser as `byk`, so `byk .preview -h` prints `"not an alias"`; `byk .help preview` prints its help page), non-alias routes print the JSON string `"not an alias"` and lookup failures print a JSON string with the message (both exit 0), a broken hash lock blocks preview like execution (exit 1, stderr), and completion delegates to top-level completion

### Features

- **Command arrays**: mode `3` runs `[3, alias.path, ...]` aliases in order relative to the alias's containing group — `[3, "lint", "test"]` in `dev` expands to `dev.lint`, `dev.test`; resolution is strict with no fallback to the file root, and `resolve` emits the expanded `sequence` paths
- **Untrusted alias files**: a root `--untrust: true` marks a file untrusted — it stays out of the merged space (forced private, even against a child `--private: false`) and ignores its `--mode`, requiring a typed file-stem confirmation in a real terminal (no TTY, EOF, cancel, or mismatch exits 1). Remote `clone`/`merge` stamp `--untrust: true` and ignore the source's value; `clone --trust` / `merge --trust` skip the mark, local `clone` copies the source mark, and local `merge` from an untrusted source taints the target. New file methods `.trust` (shows aliases and settings, requires typing the stem, `--yes` skips) and `.untrust` clear or set it; `preview` adds `untrusted` and omits `command`/`argv`/`sequence` for untrusted files

## v0.13.0 (2026-12-21)

### Breaking Changes

- **Alias metadata keys**: metadata fields move from `$` to `--` names — `$cmd` → `--cmd`, `$cwd` → `--cwd`, `$mode` → `--mode`, `$desc` → `--desc`, `$private` → `--private`, `$clone` → `--clone`, `$recursive` → `--recursive`, `$paths` → `--paths`, `$var` → `--var`; other `$`-prefixed keys are ordinary aliases, and root `$schema` is still ignored
- **Link files**: `["ops.byk.json"]` → `"ops.byk.json"`; a link to a link is an error
- **`config`**: `~/.byk/byk.config.json` → `~/.byk/cli/byk.config.json`; the old file is no longer read
- **Built-in dependency management**: `add` / `remove`, `$deps`, `file <target> deps`, the `tap` builtin (`tap.default`, `--tap` / `-t`), and `byk.tap.json` script entries are removed; install dependencies yourself, and tap sources use the `tap:` prefix — `clone tap:aaa/bb/hello`
- **`shell` → `completion`**: `byk -c shell add completion` → `byk -c completion install`, `shell remove completion` → `completion uninstall`, `print completion <shell>` → `completion <shell>`, `print candidates ...` → `completion candidates -- ...`; unmarked lines from old installers are no longer recognised, so re-run `byk -c completion install`
- **`print` → built-in commands**: `print resolve` → `resolve`, `print check` → `check`, `print alias` → `list`, `print paths` → `paths`, completion requests → `completion`; `check --json` exits 1 on problems, `list` takes an optional count without `--json`, and `paths <name>` → `byk -c file <target> path`
- **`resolve`**: always prints JSON — the text form and `--json` are removed; `--` ends option parsing — `byk -c resolve -- --json`

### Features

- **`i18n`**: switch the UI language between Chinese and English, with `--desc` text in either language
- **`hash`**: an optional SHA-256 integrity lock that protects non-`work` alias files and domain config from tampering
- **Command arrays**: `--cmd` and shorthand leaf values may be arrays with an optional leading mode — `0` joins the remaining strings into one shell command, `1` runs `[1, program, args...]` without a shell, `2` runs `[2, alias.path, ...]` aliases from the same file in order; omitting the tag defaults to `0`
- **Dependency variables**: `${py_venv_init}` / `${init_deps}` create the venv and dependency directory, and `${file_stem}` is the file's own stem; `${deps_dir}` / `${deps_pip_bin}` / `${deps_npm_bin}` / `${python}` stay
- **`skill`**: `byk -c skill` installs or prints the embedded agent skill — `stdout` prints it, and `--force` overwrites a file byk did not generate
- **`paths alias-files`**: `byk -c paths alias-files` lists every scanned alias file, optionally limited to one domain, with `--json` for a `key → path` map
- **`-c` prefixes**: a unique prefix names a builtin — `byk -c p` → `paths`; ambiguous prefixes list the matches
- **Dash-prefixed aliases**: ordinary alias keys may start with `-`; `--` ends CLI option parsing — `byk -- -deploy`
- **Interactive confirmation**: the final confirmation takes a single `y`/`n` key instead of Enter — `y` runs, `n` cancels, and other keys show a hint and keep waiting
- **`curl`**: `byk -c curl <args...>` runs the system curl through byk's proxy settings

### Bug Fixes

- **Messages**: `file` help marks broken symlinks, error hints spell out the full `byk -c file ...` command, and `merge`, remote fetches, `check`, `config`, `tap`, and the `hash` lock describe their actual state
- **`file set`**: an invalid key reports the key error instead of an unknown option
- **Completion**: generated blocks fail silently when byk is missing, outdated, or removed mid-session, and fish sources the script through a pipe
- **Interactive mode**: `${args}` now prompts for arguments before the Enter confirmation, and commands without placeholders preview only once

## v0.12.0 (2026-12-12)

### Breaking Changes

- **`file add`**: removed — `byk file alias@ops add ./hello.py` → register the alias with `set` and declare the copy in `$deps.files` yourself
- **`clone`**: `-d` / `--deps` removed — `byk file alias@ops clone <source> -d` → `clone <source>` then `byk -c file alias@ops deps install`
- **`$deps.files[].owner`**: removed — drop the field; entries no longer follow an alias key or `merge`
- **`tap`**: `aaa/bb` is now GitHub `aaa/byk-bb` at `~/.byk/tap/aaa/byk-bb`, still shown as `aaa/bb`; the ledger is gone — the `byk-*` scan is the install list, a pinned ref lives in the checkout's `byk.ref` — and a repository not named `byk-*` needs its URL: `byk -c tap add aaa/bb <git-url>`
- **`-V` / `--version`**: the short flag is uppercase — `byk -v` → `byk -V`
- **`file` targets split**: `byk file config` → `byk -c config`, `byk file tap ...` → `byk -c tap ...`, `byk file shell ...` → `byk -c shell ...`; `byk -c file` edits alias files only
- **Global routing**: built-in commands are reached through `-c` only — `byk file ...` → `byk -c file ...`, `byk print ...` → `byk -c print ...`, `byk add ...` → `byk -c add ...`, `byk remove ...` → `byk -c remove ...`; the help page's `Command or Aliases:` becomes `Aliases:`, and completion must be re-added with `byk -c shell add completion`

### Features

- **`add` / `remove`**: install or undo one tap alias file in a step — `byk -c add` writes `user_repo_key.byk.json` into the alias domain, clones the index entry, runs `deps install` and records it in `~/.byk/add.json`; `byk -c remove` deletes only what that ledger records, dependencies included
- **`add --scripts`**: turn a script into `scripts_<key>.byk.json`, its `files` and pip/npm packages installed right away; `byk -c remove scripts/<key>` undoes it
- **`tap.default`**: the default tap repository is a setting with no built-in value — a single key reads its index over curl, an installed copy answers instead, and a failure falls back to the local indexes
- **`byk.tap.json`**: a string value ending in `.py` / `.js` / `.mjs` / `.cjs` is a script entry, written as the alias file `add --scripts` would make and read by `clone --tap`, `merge --tap` and `byk -c add`
- **Completion**: zsh completes the words after a leaf alias as the target command when `$cmd` ends with `${args}` / `${...args}` — `byk hello <TAB>` completes as `git branch <TAB>`
- **`-c`**: run one builtin explicitly — `byk -c print paths`; bare `byk -c` lists the builtins, and an unknown name reports `Unknown builtin` instead of falling back to an alias
- **`-h` / `print alias`**: an empty merged space no longer prints the aliases table — the help page stops after the options

### Bug Fixes

- **Merge**: a file scanned under several identities merges once instead of reporting `multiple sources #clash`
- **Completion**: zsh initializes the completion system when the startup file never ran `compinit`

## v0.11.0 (2026-12-07)

### Breaking Changes

- **`print`**: `__api__`, `--paths`, and `--check` are removed — `byk --paths` → `byk print paths`, `byk --check` → `byk print check`, `byk __api__ <request>` → `byk print <request>`. `print` adds `resolve` and the completion requests; `--json` now follows the request. Re-run `byk file shell add completion` after upgrading.
- **file scope**: `byk work@file.key` / `byk alias@file.key` → `byk --scope work@file key`
- **`file`**: `byk work@file <command>` / `byk alias@file <command>` → `byk file work@file <command>`; `byk config` / `byk shell` → `byk file config` / `byk file shell`. A bare `work@file` is only an address now.
- **`special@`**: removed — settings, tap repositories, and the startup file are `file` targets; `byk special@tap` → `byk file tap`, and the `s@` prefix is gone.
- **`$priority` / merged space**: `$priority`, `domains.<name>.priority`, `set --priority`, `merge.deep`, and the `merge` settings group are removed. All files have equal standing: groups are unioned, and a leaf defined twice becomes `multiple sources #clash`, refused for bare calls and picked with `--scope`.
- **`config`**: the `ui` group is gone (`ui.banner`, `ui.domains`); bare `byk` and `byk -h` print the same page with the banner always on.

### Features

- **`print`**: read-only reports for scripts and editors; `check` exits 1 on problems, and `check --json` always exits 0.
- **`print alias`**: list every alias in the merged space; `-h` caps its alias list at 20 and points there for the rest.
- **`--scope`**: run or list aliases from one file with the merged space's space addressing.
- **`file`**: a built-in command for alias files, settings, tap repositories, and the startup file; `-h` lists it with the aliases.
- **help**: bare `byk` and `byk -h` share one page, with commands and aliases in one sorted list; `Domains:` moved to `--scope`.
- **completion**: after `file`, targets and their commands; after `--scope`, the file address and only that file's keys; after `print`, requests and values.

## v0.10.0 (2026-12-03)

### Breaking Changes

- **`byk` / `--help`**: no arguments now prints the dashboard — banner, domains, aliases and scan problems — while `-h` prints one fixed usage block; `byk` → `byk --help` for the reference, and the alias list moved to the dashboard
- **alias addressing**: nested aliases in the merged space are now space-separated words (`byk dev.build` → `byk dev build`); file-scoped aliases keep `work@file.key`, and completion follows the same split
- **alias arguments**: an alias with no placeholders no longer appends its arguments — trailing words are dropped; write `${args}` or `${...args}` in the template to pass them through
- **merged space**: when files share a top-level key, the last-loaded file now replaces the whole subtree, so children from different files are no longer stitched under one parent; `special@config set merge.deep true` (default `false`) merges layer by layer again
- **keys**: keys containing a space, `@`, or `.` are ignored; an object with both `$cmd` and child keys becomes a group, and `--check` names the full key
- **domain**: `global@` → `alias@` (`g@` → `a@`); the directory it points at is unchanged (`~/.byk/alias/`)
- **`$deps.base`**: removed — a relative `src` resolves against the file's own directory, and `clone` / `merge` freeze it into an absolute URL or path; files still carrying `base` fail as an unknown field, so re-clone or rewrite `src` to an absolute address
- **`$deps.files`**: every entry now lands at `<to>/<name>` — `extract` requires a `name` for its directory (`{"extract": true, "to": "opt"}` → `{"extract": true, "to": "opt", "name": "cli"}`), overlapping targets are rejected, and the manifest moves to version 2; an emptied extract directory is no longer auto-repaired, so rebuild with `--force`
- **`$priority`**: negative values are no longer treated as `0` — they now sort below the alias default, and `set --priority -1` stores `-1`
- **`$paths`**: nothing is prepended to `PATH` automatically — `${deps_pip_bin}` / `${deps_npm_bin}` / `${cwd_node_bin}` → list them in `$paths` yourself, and `$paths: []` now means no extra directories
- **`special@config`**: settings moved to dotted paths and the file is now `~/.byk/byk.config.json` — `config.json` → `byk.config.json`, `banner` → `ui.banner`, `net-github` → `net.github`; old file names and flat keys are no longer read, so rename once and rewrite (or `set` again)
- **`$deps` location**: the dependency directory is now `<file-dir>/.byk_deps/<file-name>/` (anonymous files use `.byk_deps/@/`), with no global/local split — `~/.byk/deps/global@x` and `<dir>/.byk/deps/work@x` → `<file-dir>/.byk_deps/x`, and `link` targets are limited to `*.byk.json`; reinstall once
- **alias metadata**: `$description` → `$desc`; the `set` / `add` option `--description` → `--desc`, and `--unset description` → `--unset desc`

### Features

- **`$deps.files`**: an entry may name an `owner` top-level alias key — `remove` deletes its entries with the key (no re-download), `clone` drops them along with a `$clone: false` key, and `merge` moves key and entries as one unit
- **file domains**: `special@config set --new domains.<name>.path <path>` registers an existing directory as a file domain, addressed as `<domain>@<file>`; `domains.<name>.merge` and `.priority` decide whether it joins bare lookups and its default priority
- **`merge`**: a file command that merges another alias file's top-level aliases into the current one — existing keys are kept, file-level fields follow each copied node, and `$deps` entries are appended with duplicates skipped
- **`add`**: a file command that registers a local script or remote URL as an alias, detecting Python / Node by extension and installing the dependencies its inline metadata declares
- **`$priority`**: the object form `{ "work": -1, "rest": 0 }` picks a value by the identity the file enters the merged space with; `rest` covers every file domain, and a missing key uses that identity's default
- **`--tap`**: `byk.tap.json` values may be inline alias-file objects alongside string pointers, cloned with the same `$clone` filtering and `src` freezing; the VS Code extension validates the file and completes paths inside inline entries
- **`special@config`**: `list --json` prints effective values with defaults filled in, and `edit` opens the settings file in `$VISUAL` / `$EDITOR`
- **`${python}`**: a built-in variable for the cross-platform Python command — `python3` on Unix, `python` on Windows — matching the interpreter `$deps.pip` uses
- **help / completion**: `--help` lists the four shapes a first token can address (`work@`, `alias@`, `special@`, `domain@`) with a usage line of `[DOMAIN@NAME | ALIAS]`; completion offers those tokens next to aliases, then a domain's files on the second TAB

### Bug Fixes

- **`special@`**: `-h` after a verb shows that verb's own help — usage, options, and sources for `tap add` — instead of being parsed as an argument, and completion offers the help flags there too

## v0.9.0 (2026-11-26)

### Breaking Changes

- **scope**: `@` / `@@` / `@@@` → `work@` / `global@` / `special@` (unique prefixes such as `w@`, `g@`, `s@`); dependency directories are now `deps/work@<stem>` and `~/.byk/deps/global@<stem>`, so reinstall dependencies
- **file commands**: the `..` separator is gone — write `byk work@file <verb>` (`byk global@file <verb>` for the global one); the separator is now a space, so it no longer collides with the exact `work@file.key` syntax
- **file help**: the `help` command is gone — use `-h` / `--help`, which now repeats the target `FilePath` above the usage
- **`clone`**: the platform moved into the source argument (`github:` / `gitee:`), and the GitHub transport became the `net-github` setting (`direct` / `ghproxy`); only `--tap` and `--deps` are left

### Features

- **`special@` special files**: a third file domain for files that are not aliases — `special@config` drives the settings (`net-github`, `banner`, …), `special@tap` manages the tap repositories, and `special@shell` the completion block in the startup file of the shell running byk. Names, verbs, setting names, values and repositories are completed. The installer now only sets `PATH`, so completion is enabled by hand
- **`$paths`**: inheritable like `$cwd` / `$mode`; a child value replaces the list, `[]` falls back to the system `PATH`
- **`$deps`**: a ghproxy `base` also covers absolute GitHub downloads, release assets included; curl's own progress bar shows on a terminal and stays quiet elsewhere
- **network**: `BYK_USE_PROXY=false` forces a direct download; otherwise `BYK_PROXY`, the existing proxy variables, and the Windows system proxy are followed, injected into curl child processes only
- **`--paths`**: adds a `Config:` line naming the settings file
- **completion**: PowerShell registration script — `byk __api__ completion powershell` (or `pwsh`) prints it, and `special@shell add completion` writes the block into `$PROFILE` (pwsh and Windows PowerShell 5.1, recognised from the parent process); PowerShell completes the global options and byk's own arguments
- **`clone`**: a `#` before the path — or before the `--tap` key — lets `<ref>` contain `/` (`github:user/repo@feature/x#tools/release`); the `@<ref>/<path>` forms stay as they are

### Bug Fixes

- **completion**: bash (Git Bash included) completes `work@file` arguments — `@` is a word separator there, and the token used to arrive split into pieces

## v0.8.2 (2026-11-20)

### Features

- **`$deps`**: alias files can declare dependencies — files, pip packages, and npm packages — installed into the file's own dedicated directory; `@file..deps install|status|uninstall` manages them, and `..clone -d` installs right after cloning
- **`$clone`**: new inheritable field that keeps a file, group, or alias out of `..clone` copies while it stays fully usable locally; it does not affect the merged space, and a clone that would leave nothing is refused
- **`__api__ expand`**: new `--no-builtins` flag expands only the file's `$var` declarations and leaves `byk_dir` / `work_dir` / `file_dir` / `deps_dir` unset
- **`..clone` / `..link` / `..init --link`**: bare local paths are read literally, falling back to `.byk.json`; `.`, `..`, a trailing `/`, and directory names read that directory's `.byk.json`; names that cannot be alias files (`hello.txt`) are never suffixed
- **`..clone --tap`**: new GitHub-only source that resolves a key through `byk.tap.json`; the full form prefers a read-only local index under `~/.byk/tap/` and falls back to the repository root, a bare `--tap <key>` searches all local indexes and accepts only a unique match, and the target is loaded as one hop

## v0.8.1 (2026-11-14)

### Features

- **variables**: `${work_dir}` expands to the invocation directory, unaffected by an inherited `$cwd`; built-ins expand to absolute paths, so it can go straight into `$cwd`
- **`__api__ paths`**: JSON adds `workdir` and `aliasFiles` (global first, then local, each sorted by key, deduplicated when both scopes are the same directory); scalar lookup now also accepts `workdir` alongside `root` / `alias`
- **`__api__ file`**: read-only request resolving a file key (`@name` / `@@name` / `@` / `@@`) to `{key, scope, path, dir}` without checking existence, reading contents, or following links; `--list` returns every alias file in the same shape
- **`__api__ expand`**: expands file-level `$var` and built-ins in any JSON file; no alias validation, link following, or execution
- **`__api__`**: the no-arg manifest now includes `version`

### Bug Fixes

- **`--check`**: reports invalid file names and broken symlinks; broken symlinks still show in `--paths` / `file --list`, and `scanned` counts candidate `*.byk.json` entries
- **exact execution**: a missing file and an unloadable one are distinguished (reason plus a `byk --check` hint); a `$`-prefixed path segment is rejected as reserved metadata instead of executing `$cmd` / `$cwd`
- **help**: the alias list omits the resolved `$cwd` when a `$description` is present
- **file commands**: `..destroy` / `..clear` confirmation prompts handle CJK backspace in terminals
- **file names**: accept CJK ideographs in Ext A–I and the compatibility blocks, not just U+4E00–U+9FFF

## v0.8.0 (2026-11-13)

### Breaking Changes

- **`$priority`**: negative values no longer keep a file out of the merged namespace; they are treated as `0`

### Features

- **`$private`**: new inheritable field that keeps a file, group, or alias out of the merged space while exact calls still work; it replaces `$priority: -1`
- **file commands**: alias files now carry reserved commands addressed as `@file..<verb>` / `@@file..<verb>` — `init`, `destroy`, `clear`, `set`, `remove`, `json`, `path`, `rename`, `clone`, `link`, `help` — to create, edit, clone, link, and inspect the file itself
- **completion**: file-scope keys (`@file` / `@@file`) are offered only after typing `@` / `@@`; an empty Tab now lists merged aliases only
- **completion**: file keys now carry their alias file path as the description under `--with-descriptions`; file commands and their options are completed after `..`
- **`--check`**: diagnostic report; unreadable files, invalid JSON, bad metadata types, and link problems are summarized in the help banner instead of being printed during normal runs
- **`--paths`**: now also prints the working directory and lists alias files in the global alias directory and the current working directory; file names are validated, contents are not parsed
- **`__api__ check`**: scan diagnostics as JSON for editor plugins; problems appear in the payload and keep the exit code at `0`, while `--check` keeps the human-readable report and exits `1`
- **`-v`**: a symlinked executable now shows its target after the install path
- **`$recursive`**: new non-inheritable field that lets an alias re-enter itself on the call chain; `BYK_ALLOW_RECURSION=1` allows it for one run, while chains deeper than 32 levels are always stopped

### Bug Fixes

- **execution**: a self-referencing alias is detected when the chain loops back and stops there, with the whole chain in the error (`@dev.build -> @dev.release -> @dev.build`)
- **execution**: substituted values are quoted, so an argument containing spaces, `;`, `*`, or a backslash reaches the command as one literal argument
- **completion**: nested aliases are no longer completed after a space; only the first word position is completed

### Performance

- **execution**: `@file.key` / `@@file.key` parse only the target alias file instead of scanning and merging every alias file
- **`--check` / completion**: scanning no longer builds the merged alias tree when only files or diagnostics are needed
- **completion**: `@file.` completes from the target file only, and file-key descriptions use a name-only directory listing instead of parsing every alias file

## v0.7.0 (2026-11-08)

### Breaking Changes

- **variables**: variable syntax changed from `$name` to `${name}` — bare `$xx` is now passed to the shell untouched
- **variables**: `${byk}` renamed to `${byk_dir}`, `$workdir` removed, new `${file_dir}` points to the alias file's directory
- **`$mode`**: `$interactive` / `$silent` booleans replaced by a three-state `$mode` (`normal` / `interactive` / `silent`)
- **variables**: values with whitespace are no longer auto-quoted — quote them yourself

### Features

- **`$mode`**: `silent` suppresses byk's hint lines; `interactive` keeps confirmation prompts; inheritable across files
- **variables**: `$var` declarations can override built-in names; `\${...}` passes through to the shell literally
- **link**: a `*.byk.json` root array with a single entry now points to another alias file (one level deep), so bundles can live beside their scripts
- **`__api__ paths`**: prints CLI directories as JSON or bare strings for shell scripts

### Bug Fixes

- **execution**: hint lines (source line, resolved command) now go to stderr and are skipped when stderr is not a terminal
- **`$paths`**: relative entries now resolve against the config file's directory, not the working directory
- **variables**: undefined `${NAME}` is passed through to the shell instead of being swallowed
- **variables**: circular references no longer cause infinite expansion

## v0.6.0 (2026-10-29)

### Breaking Changes

- **commands**: remove all built-in subcommands (`add`, `remove`, `show`); byk is now a pure alias executor
- **plugins**: remove plugin protocol and plugin installation/management
- **cache**: remove alias caching; changes to `*.byk.json` files take effect immediately
- **completion**: remove public `completion` subcommand; shell completion now uses the `__api__` interface
- **node / py**: remove Node.js (npm/pnpm) and Python (py-v/uv) initialization features

### Features

- **`__api__`**: add hidden built-in command `byk __api__` for shell completion script generation and candidate queries
- **`--paths`**: add `--paths` option to display CLI home and alias directory paths
- **`$var`**: alias files now support `$var` declarations with per-platform value resolution (linux/macos/windows)

## v0.5.1 (2026-07-13)

### Features

- **completion**: improve contextual tab completions
- **plugins**: skip persistence for download-to-workdir-only plugins
- **install**: add streaming download with progress bar

### Bug Fixes

- **plugins**: auto-create parent directories when saving files in add command
- **scripts**: replace ?? operator with PS 5.1 compatible null check in install.ps1

## v0.5.0 (2026-07-06)

### Breaking Changes

- **plugins**: py-module → python-m, py-script → python, py-bin → pip-bin
- **plugins**: unify all downloads into downloads / download-to-workdir / download-to-alias
- **plugins**: remove bin and bin-tar fields, use downloads with [tar] / [exe] prefix

### Features

- **plugins**: `pip` and `pip-keep`  accepts a single string, not just an array
- **plugins**: `$var` supports per-platform values
- **plugins**: add `alias` fields to plugin protocol

### Bug Fixes

- **Windows**: fix alias path display error
- **Windows**: fix alias execution error

### Tests

- add e2e smoke tests for basic binary availability

## v0.4.0 (2026-06-27)

### Breaking Changes

- **plugins**: remove `pip-e` field from plugin protocol and `-e` flag from add command
- **plugins**: extract `scripts` field from `commands`/`command`
- **add**: replace -b/--branch flag with @ syntax for branch selection
- **plugins**: flatten install.pip to pip, add pip-keep for shared deps
- **add**: resolve plugin key deterministically via $default

### Bug Fixes

- ensure py-script entries download regardless of path prefix
- uninstall_plugin fails when venv has no pip (uv mode)

### Features

- **plugins**: add verbose process logging for install and uninstall
- **plugins**: add bin and bin-tar support for platform-specific binary downloads
- **cli**: add compile-time platform detection for `-v` output
- **plugins**: add $var variable substitution to byk.json plugin protocol
- **plugins**: add `command` field for single-command plugins
- **plugins**: add relative path resolution and remove download field
- **add**: add --cdn flag to fetch GitHub plugins via jsDelivr
- **add**: extend --file to support remote URLs
- **show**: add paths subcommand and simplify overview
- **add**: add uv support alongside py-v for Python environment management
- **add**: add py-v feature for Python venv & pip aliases

### Refactor

- **plugins**: flatten plugins.pkg.json structure and improve plugin list display

## v0.3.0 (2026-06-23)

### Breaking Changes

- remove init/remove py-v, auto-create venv in `byk add` (#7)
- merge `init` subcommand into `add`
- replace --info option with `show` subcommand
- replace bykpy with native Rust plugin discovery and an operation-driven plugin protocol
- remove global py feature, keep only py-v

### Features

- **remove**: track installed packages and add `byk remove <key>` uninstall (#7)
- **alias**: add $description field for alias help display
- **alias**: add $paths field to alias files for PATH prepending

### Chores

- add VS Code extension from external repository
- add optional python sdk from external repository
- add py-bin、py-script、py-module example plugins

### Documentation

- add sdk documentation
- add CLI commands, plugin system, and plugin registry docs

## v0.2.0 (2026-06-14)

### Features

- add init/remove subcommands and zero-config startup (#4)
- remove --info latest version check (#1)

### Refactor

- simplify --info, remove dashboard
- improve alias cwd display
- make npm cache lazy, skip entire path when node-pkgs absent

### Bug Fixes

- clear stale cache when bykpy runtime is unavailable
- replace stdin read_line with rustyline for CJK-aware input (#2)

## v0.1.0 (2026-06-10)

Initial release.
