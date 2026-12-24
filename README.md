# [byk](https://cli.fcbyk.com/) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

**English** &middot; [简体中文](README.zh.md)

> An alias runner. Commands live in `*.byk.json`, you call them by short names.

byk has two things and nothing else:

- `byk <alias...>` — runs an alias
- `byk -c <builtin>` — runs a built-in command; built-ins are reached only through `-c` and do not occupy alias names

Options: `-h` help, `-V` version, `--scope <TAP | PATH>` one tap or alias file only, `-c` one builtin. One binary, one config format.

## Quick Start

The merged space holds **taps** — alias files registered with `byk -c tap <name> <file>`. Files in the current directory are not merged automatically; register the ones you want under short names, or call them directly with `--scope ./<name>`.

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
byk -c tap run ./run.byk.json   # register the file as the tap `run`
byk build
byk test
byk deploy
```

`{env}` is a placeholder — `byk deploy` asks what to put there, then splices it in; `--mode: "interactive"` means it confirms before running; commands run in the directory you invoke byk from. For the other fields see [Alias Configuration](https://cli.fcbyk.com/docs/alias/config).

There is no global alias scan: each tap records an absolute path, so a registered file works from any directory; untapped files run only where they live, via `--scope ./<name>`.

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
- [Tap](https://cli.fcbyk.com/docs/cli/tap)
- [Check](https://cli.fcbyk.com/docs/cli/check)
- [List](https://cli.fcbyk.com/docs/cli/list)
- [Paths](https://cli.fcbyk.com/docs/cli/paths)
- [Resolve](https://cli.fcbyk.com/docs/cli/resolve)
- [Alias configuration](https://cli.fcbyk.com/docs/alias/config)

## License

[MIT](LICENSE)