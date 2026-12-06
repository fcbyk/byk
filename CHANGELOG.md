## Unreleased

### Breaking Changes

- **`__api__` / `--paths` / `--check` → `print`**: the hidden interface is gone; `byk print` is a first-class built-in command with `paths`, `check`, `resolve`, `completion` and `candidates`. `byk --paths` → `byk print paths`, `byk --check` → `byk print check`, `byk __api__ check` → `byk print check --json`, `byk __api__ resolve` → `byk print resolve --json`, `byk __api__ complete` → `byk print candidates`, `byk __api__ completion` → `byk print completion`. No compatibility shim: re-run `byk file shell add completion` once after upgrading, otherwise the line in your shell startup file stops working silently. `--json` now belongs to the request and must follow its name; on `paths <name>`, `completion` and `candidates` it is an error instead of being ignored.

- **alias addressing**: `byk work@file.key` / `byk alias@file.key` → `byk --scope work@file key` — the dotted exact form is gone; `--scope` swaps the lookup root and keeps the merged space's space addressing, so the file's path is written as words
- **file commands**: `byk work@file <command>` / `byk alias@file <command>` → `byk file work@file <command>` — `file` is a built-in command now, and a dotless `work@file` / `alias@file` is only an address: running it on its own reports `Unrecognized command or alias`
- **`special@`**: removed — `byk special@config` and `byk special@shell` are gone, and `s@config` no longer resolves
- **`file` targets**: `byk config` / `byk shell` → `byk file config` / `byk file shell` — `file` is a built-in command now, and the word after it is the target: an alias file address, `config` or `shell`; an alias named `config` or `shell` runs again, since neither is a command anymore
- **tap**: removed — `special@tap`, `clone` / `merge --tap`, `byk.tap.json`, `~/.byk/tap/` and the tap VS Code schema are gone; clone from a source path, URL or `github:` / `gitee:` shorthand instead
- **`$deps` / `add`**: removed — alias files no longer declare dependencies; `$deps`, `.byk_deps/`, the `deps` and `add` file commands, `clone --deps`, and `${deps_dir}` / `${deps_pip_bin}` / `${deps_npm_bin}` are gone; keep scripts and packages outside the alias file and manage them yourself
- **`$priority`**: removed — every merged file now has equal standing; `$priority`, `domains.<name>.priority` and `set --priority` are gone, and an existing `$priority` is ignored
- **merged space**: files no longer override each other — groups are unioned, and a leaf defined by two files is a conflict shown as `multiple sources #clash`; `byk <key>` refuses it and lists the files, while `--scope` still picks one; merged groups show a `#merge-N` count; `merge.deep` and the `merge` settings group are removed
- **`config`**: the `ui` group is gone — `ui.banner` / `ui.domains` no longer exist; bare `byk` and `byk -h` print the same page, with the banner always on and the alias list never truncated

### Features
- **`print`**: read-only reports for scripts and plugins. `paths` and `check` render the same data as text or `--json`; `resolve` reports what an alias would run. `print check` exits 1 on problems like the old `--check`, while `print check --json` always exits 0 so an editor can separate "request failed" from "byk found problems"; the format decides what counts as failure. `print paths <name>` prints a bare value for `$(...)`. `print` appears in `-h`, completes like `file`, and has its own `-h` pages. `file` and `expand` requests are not duplicated: `file <address> path` and `file <address> json --expand` already cover them.

- **`--scope`**: `byk --scope work@ops deploy prod` runs aliases from one file only, with the same space addressing as the merged space; no path lists the file's aliases, and `--scope` on its own prints the domains it accepts
- **help page**: the `Domains:` section moved out of `byk -h` into `byk --scope` — domains are only that option's values now, and `-h` lists `--scope` with the other options
- **early-exit options**: `-h` / `-v` / `--paths` / `--check` reject extra words (`help takes no arguments`) instead of silently ignoring them
- **built-in command**: `file` is dispatched by name before alias lookup, so an alias of the same name is shadowed; `-h` lists it with the aliases in one sorted `Command or Aliases:` table, and completion offers it as a first word
- **`byk -h`**: the same page as bare `byk` — banner, usage, options, commands and aliases
- **`config`**: `-h` shows how to register a domain (`set --new domains.<name>.path <path>`)
- **completion**: after `--scope` it completes the file address, then only that file's keys; a file address is no longer offered as a first word
- **completion**: after `file` it offers the targets (`work@`, `alias@`, `config`, `shell`), then that target's commands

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