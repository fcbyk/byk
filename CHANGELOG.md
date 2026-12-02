## Unreleased

### Breaking Changes

- **alias addressing**: nested aliases in the merged space are now space-separated command words (`byk dev.build` → `byk dev build`); file-scoped aliases keep the dotted `work@file.key`. Groups list their sub-aliases, and completion follows the same split — spaces in the merged space, dots after `work@file.`
- **alias arguments**: an alias with no placeholders no longer appends its arguments — trailing words are dropped; write `${args}` or `${...args}` in the template to pass them through
- **merged space**: when files share a top-level key, the last-loaded file now replaces the whole subtree — children from different files are no longer stitched under one parent; private nodes and empty nodes with no runnable alias are pruned first, so only what survives takes over. Set `special@config set merge.deep true` (default `false`) to merge layer by layer again
- **keys**: keys containing a space, `@`, or `.` are ignored; an object with both `$cmd` and child keys becomes a group (the `$cmd` is ignored), and `--check` names the full key
- **domain**: `global@` → `alias@` (abbreviation `g@` → `a@`); the directory it points at is unchanged (`~/.byk/alias/`)
- **`$deps.base`**: removed — a relative `src` resolves against the file's own directory; `clone` and `merge` freeze every relative `src` into an absolute URL or path, and a remote source refuses absolute local paths. Files still carrying `base` fail as an unknown field; re-clone them or rewrite `src` to absolute addresses
- **`$deps.files`**: every entry now lands at `<to>/<name>`; `extract` requires `name` to name the directory (`{"extract": true, "to": "opt"}` → `{"extract": true, "to": "opt", "name": "cli"}`), the root-extract sole-entry rule is gone, and targets that equal or nest inside each other are rejected. The manifest moves to version 2 (`to` / `name` dropped; older ones are ignored and rebuilt), and an emptied extract directory is no longer auto-repaired — use `--force`
- **`$priority`**: negative values are no longer treated as `0` — a negative priority now sorts below the global default, and `set --priority -1` stores `-1`
- **`$deps` / `node_modules/.bin`**: nothing is prepended to `PATH` automatically — `${deps_pip_bin}` / `${deps_npm_bin}` / `${cwd_node_bin}` → write them into `$paths` explicitly, and `$paths: []` now means no extra directories
- **`special@config`**: settings moved to dotted paths and the file is now nested — `banner` → `ui.banner`, `net-github` → `net.github`; the old flat keys are no longer read, so rewrite them or run `set` once more
- **`special@config` file**: the settings file is now `~/.byk/byk.config.json` (`~/.byk/config.json` → `~/.byk/byk.config.json`); the old name is no longer read, so rename it once
- **`$deps` location**: the dependency directory is now `<file-dir>/.byk_deps/<file-name>/` (anonymous files use `.byk_deps/@/`), with no global/local split — `~/.byk/deps/global@x` and `<dir>/.byk/deps/work@x` → `<file-dir>/.byk_deps/x`. `link` targets are also limited to `*.byk.json`. Reinstall once
- **alias metadata**: `$description` → `$desc`; the `set` / `add` option `--description` → `--desc`, and `--unset description` → `--unset desc`

### Features

- **`$deps.files`**: an entry may set `owner` to a top-level alias key — `remove` deletes the owned entries and their local files without re-downloading, `clone` drops them together with a `$clone: false` key, and `merge` moves the key and its entries as one unit
- **file domains**: `special@config set --new domains.<name>.path <path>` registers any directory as a file domain, addressed as `<domain>@<file>`; a new domain stays out of bare lookups until `domains.<name>.merge true`, and `domains.<name>.priority` sets its default priority. `--paths`, `__api__ paths` and `--check` all walk every domain
- **`merge`**: a file command that merges another alias file's top-level aliases into the current one — existing keys are kept, file-level `$cwd` / `$mode` / `$paths` / `$private` follow each copied node, and `$deps` entries are appended with duplicate assets and packages skipped
- **`add script`**: copies a local `.py` / `.js` / `.mjs` / `.cjs` script, downloads an `http(s)` URL, or expands a `github:` / `gitee:` prefix into the file's dependency directory under `add/<key>/`, then registers a `$deps.files` entry owned by the new alias; reads the script's `# /// byk-alias` (Python) or `/* /// byk-alias ... */` (JavaScript) block for `name` / `desc` / `pip` / `npm` (CLI options win), installs only the declared packages into `$deps.pip` / `$deps.npm`, and puts `${deps_pip_bin}` on the alias's `$paths` when pip deps exist; Python aliases run `${python}` and Node aliases run `node`, both forwarding `${...args}`
- **`$priority`**: the object form `{ "work": -1, "rest": 0 }` picks a value by the identity the file enters the merged space with; `rest` covers every file domain, and a missing key uses that identity's default
- **`--tap`**: `byk.tap.json` values may be inline alias-file objects alongside string pointers; they clone with the same `$clone` filtering and `src` freezing (anchored on the index), and the VS Code extension now validates `byk.tap.json` and completes paths inside inline entries
- **`special@config`**: `list --json` prints effective values with defaults filled in; `edit` opens the settings file in `$VISUAL` / `$EDITOR` and reports values it cannot read
- **`${python}`**: a built-in variable for the cross-platform Python command — `python3` on Unix, `python` on Windows, matching the interpreter `$deps.pip` uses; a `$var` entry can override it
- **help**: `byk --help` lists the domains a first token can address (`work@`, `alias@`, every registered domain, `special@`) above the aliases, and the usage line now reads `[DOMAIN@NAME | ALIAS]`
- **completion**: the first word offers `work@`, `alias@`, every registered domain and `special@` next to aliases; a second TAB lists the files under that domain
- **VS Code**: `byk.config.json` is validated against a settings schema, with completion for `ui.banner`, `net.github`, `merge.deep` and domain entries

### Bug Fixes

- **`special@`**: `-h` after a verb shows that verb's own help — usage, options, and sources for `tap add` — instead of being parsed as an argument; completion now offers the help flags after a verb too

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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
- **`$deps`**: alias files can declare dependencies — files, pip packages, and npm packages — installed into the file's own dedicated directory; `@file..deps install|status|uninstall` manages them, and `..clone -d` installs right after cloning

- **`$clone`**: new inheritable field that keeps a file, group, or alias out of `..clone` copies while it stays fully usable locally; it does not affect the merged space, and a clone that would leave nothing is refused

- **`__api__ expand`**: new `--no-builtins` flag expands only the file's `$var` declarations and leaves `byk_dir` / `work_dir` / `file_dir` / `deps_dir` unset

- **`..clone` / `..link` / `..init --link`**: bare local paths are read literally, falling back to `.byk.json`; `.`, `..`, a trailing `/`, and directory names read that directory's `.byk.json`; names that cannot be alias files (`hello.txt`) are never suffixed

- **`..clone --tap`**: new GitHub-only source that resolves a key through `byk.tap.json`; the full form prefers a read-only local index under `~/.byk/tap/` and falls back to the repository root, a bare `--tap <key>` searches all local indexes and accepts only a unique match, and the target is loaded as one hop

## v0.8.1 (2026-11-14)

### Features

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
- **`__api__`**: add hidden built-in command `byk __api__` for shell completion script generation and candidate queries
- **`--paths`**: add `--paths` option to display CLI home and alias directory paths
- **`$var`**: alias files now support `$var` declarations with per-platform value resolution (linux/macos/windows)

## v0.5.1 (2026-07-13)

### Features

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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
- replace bykpy with native Rust plugin discovery，plugin protocol is operation-driven design 
- remove global py feature, keep only py-v

### Features

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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

- **`@@@config net-github`**: `direct` (default) or `ghproxy` — one setting decides how byk reaches GitHub files: `clone` sources, the `--tap` remote index and target, and `$deps` assets that point at GitHub. `gitee:` and every other host are left alone. An address carrying credentials (`?token=…`, `user:pass@host`) always goes direct so the mirror never sees it, and such a source may not declare `$deps`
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