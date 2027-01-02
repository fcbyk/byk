# [byk](https://cli.fcbyk.com/) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

**English** &middot; [简体中文](README.zh.md)

> An alias runner. Commands live in `*.byk.json`, you call them by short names.

byk has four things and nothing else:

- `byk <alias...>` — runs an alias
- `byk <domain@file> ...` — runs an alias from one file
- `byk <domain@file>.<method> ...` — edits one alias file (`init`, `set`, `json`, `help`, ...)
- `byk .<builtin> ...` — runs a built-in command (`byk .help` lists commands and concepts); built-ins are reached only through a leading `.` and do not occupy alias names

Options: `-h` help, `-V` version. A first word containing `@` is a file address (`work@run`) and runs an alias from that one file; a `.` after it picks a file method (`work@run.set`); a first word starting with `.` is a built-in command (`byk .check`). One binary, one config format.

## Quick Start

byk reads every `*.byk.json` in the **current directory** and in `~/.fcbyk/alias/` (override the root with the `FCBYK_HOME` environment variable); each key is a command you can run.

Write a `run.byk.json` in your project:

```json
{
  "build": "go build -trimpath -ldflags \"-s -w\" -o bin/api ./cmd/api",
  "test": "go test ./... -race",
  "deploy": {
    "--cmd": "./scripts/deploy.sh --env {env}",
    "--mode": "interactive"
  }
}
```

```bash
byk build
byk test
byk deploy
```

`{env}` is a placeholder — `byk deploy` asks what to put there, then splices it in; `--mode: "interactive"` means it confirms before running; commands run in the directory you invoke byk from. For the other fields see [Alias Configuration](https://cli.fcbyk.com/docs/alias/config).

To use it from any directory, put the file in `~/.fcbyk/alias/`. Opening an editor there is awkward, so let byk edit it (`alias@` targets the alias directory):

```bash
byk alias@ops.init
byk alias@ops.set clean --cmd "go clean -cache"
byk alias@ops.json
```

Already have one in a project? `byk alias@run.clone work@run` copies it over.

Alias files cloned or merged from a remote source are marked `--untrust: true`: they stay out of the merged space and require interactive (`y/n`) confirmation in a terminal before running, until you review and trust them with `byk alias@<name>.trust` (see [Alias Configuration](https://cli.fcbyk.com/docs/alias/config#untrusted-files)).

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

- [Overview](https://cli.fcbyk.com/docs)
- [Command line](https://cli.fcbyk.com/docs/cli/commands)
- [Domains](https://cli.fcbyk.com/docs/domain)
- [Check](https://cli.fcbyk.com/docs/cli/check)
- [File Methods](https://cli.fcbyk.com/docs/file)
- [List](https://cli.fcbyk.com/docs/cli/list)
- [Paths](https://cli.fcbyk.com/docs/cli/paths)
- [Preview](https://cli.fcbyk.com/docs/cli/preview)
- [Alias configuration](https://cli.fcbyk.com/docs/alias/config)

## License

[MIT](LICENSE)