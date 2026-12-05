<!--
AI agents: before changing anything in this repository, read `AGENTS.md` — it holds the
conventions for README, CHANGELOG, code comments and commit messages.
-->

# [byk](https://cli.fcbyk.com/) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

**English** &middot; [简体中文](README.zh.md)

> An alias runner. Commands live in `*.byk.json`, you call them by short names.

byk does two things — **find an alias, run it**. One binary, one config format.

## Use

byk scans every `*.byk.json` in the **current directory** and in the alias directory `~/.byk/alias/` — each key in those files is a command you can run. Register any other directory with `byk special@config set --new domains.<name>.path <path>`.

Write a `run.byk.json` in your project by hand:

```json
// run.byk.json
{
  "build": "go build -trimpath -ldflags \"-s -w\" -o bin/api ./cmd/api",
  "test": "go test ./... -race",
  "deploy": {
    "$cmd": "./scripts/deploy.sh --env {env}",
    "$mode": "interactive"
  }
}
```

```bash
byk build  # go build -trimpath -ldflags "-s -w" -o bin/api ./cmd/api
byk test   # go test ./... -race
byk deploy # asks for {env}, confirms, then runs
```

`{env}` is a placeholder — `byk deploy` asks what to put there, then splices it in; `$mode: "interactive"` means it confirms before running; commands run in the directory you invoke byk from. For the other fields see [Alias Configuration](https://cli.fcbyk.com/cli/alias/config).

To use it from any directory, put the file in `~/.byk/alias/`. Opening an editor there is awkward, so let byk edit it (`alias@` targets the alias directory):

```bash
byk alias@ops init                          # create ~/.byk/alias/ops.byk.json
byk alias@ops set clean --cmd "go clean -cache" # add one entry
byk alias@ops json                          # look at what is there now
```

Already have one in a project? `byk alias@run clone work@run` copies it over.

## CLI

Six invocation forms:

- `byk` / `byk -h` — one page: usage, domains, aliases, and any scan problems
- `byk <path...> [args...]` — walk the merged alias space by space-separated words
- `byk work@file.key` / `alias@file.key` — route straight to one exact file
- `byk work@file command` — file commands: `init`, `set`, `add`, `remove`, `json`, `path`, `rename`, `clone`, `merge`, `link`, `deps`, `destroy`, `clear`; `byk work@file -h` lists them all
- `byk special@file command` — special files, non-alias files that each have their own commands: `special@config` (settings), `special@tap` (tap repositories), `special@shell` (your shell's startup file); `byk special@config -h` lists them
- `byk __api__` — read-only interface for shell completion and editor plugins (hidden)

Options: `--paths` lists the alias files byk scans, `--check` validates them, `-h` prints that same page and ignores settings, `-v` prints the version. Downloads follow `BYK_USE_PROXY` / `BYK_PROXY`, existing proxy variables, and the Windows system proxy. Full descriptions live in [Options & Commands](https://cli.fcbyk.com/cli/commands), [File Commands](https://cli.fcbyk.com/cli/file-commands) and [Special Files](https://cli.fcbyk.com/cli/special-files).

## Installation

```bash
pip install byk
```

Or via shell script (no Python needed):

```bash
curl -fsSL https://cli.fcbyk.com/install.sh | bash
```

Windows:

```powershell
powershell -c "irm https://cli.fcbyk.com/install.ps1 | iex"
```

## Docs

- [Overview](https://cli.fcbyk.com/cli)
- [Options and commands](https://cli.fcbyk.com/cli/commands)
- [File commands](https://cli.fcbyk.com/cli/file-commands)
- [Alias configuration](https://cli.fcbyk.com/cli/alias/config)
- [Placeholders](https://cli.fcbyk.com/cli/alias/placeholders)

## License

[MIT](LICENSE)
