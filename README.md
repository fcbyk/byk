<!--
AI agents: before changing anything in this repository, read `AGENTS.md` — it holds the
conventions for README, CHANGELOG, code comments and commit messages.
-->

# [byk](https://cli.fcbyk.com/) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

**English** &middot; [简体中文](README.zh.md)

> An alias runner. Commands live in `*.byk.json`, you call them by short names.

byk has five parts and nothing else:

- `byk <alias...>` — runs an alias
- `byk add <source>` — adds an alias from a tap or a script, dependencies included
- `byk remove <target>` — removes one that `add` installed
- `byk file` — edits byk's files: alias files, config, tap repositories, shell startup
- `byk print` — prints byk's info

Options: `-h` help, `-V` version, `--scope` one alias file only, `-c` one builtin command. One binary, one config format.

`add` and `remove` are off until you enable them: `byk file config set command.add true` (`command.remove` likewise).

## Quick Start

byk reads every `*.byk.json` in the **current directory** and in `~/.byk/alias/`; each key is a command you can run.

Write a `run.byk.json` in your project:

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
byk build
byk test
byk deploy
```

`{env}` is a placeholder — `byk deploy` asks what to put there, then splices it in; `$mode: "interactive"` means it confirms before running; commands run in the directory you invoke byk from. For the other fields see [Alias Configuration](https://cli.fcbyk.com/cli/alias/config).

To use it from any directory, put the file in `~/.byk/alias/`. Opening an editor there is awkward, so let byk edit it (`alias@` targets the alias directory):

```bash
byk file alias@ops init
byk file alias@ops set clean --cmd "go clean -cache"
byk file alias@ops json
```

Already have one in a project? `byk file alias@run clone work@run` copies it over.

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
- [Command line](https://cli.fcbyk.com/cli/commands)
- [Add & Remove](https://cli.fcbyk.com/cli/add)
- [File](https://cli.fcbyk.com/cli/file)
- [Print](https://cli.fcbyk.com/cli/print)
- [Alias configuration](https://cli.fcbyk.com/cli/alias/config)

## License

[MIT](LICENSE)
