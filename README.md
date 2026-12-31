# [byk](https://cli.fcbyk.com/) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

**English** &middot; [简体中文](README.zh.md)

> An alias runner. Commands live in `*.byk.json`, you call them by short names.

byk has two things and nothing else:

- `byk <alias...>` — runs an alias from the alias directory
- `byk cli.*` / `byk alias.*` / `byk ref.*` — runs byk's own commands as object functions, e.g. `byk cli.help`; they do not occupy alias names

Options: `-h` help, `-V` version. A first word containing `.` is an object path; everything else is an alias. One binary, one config format.

## Quick Start

byk scans every `*.byk.json` in the **alias directory** (`~/.byk/alias/` by default, moved with `byk alias.dir`); each key is a command you can run. A project file stays in the project and is addressed by path.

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
byk alias.run ./run.byk.json build
byk alias.run ./run.byk.json test
byk alias.run ./run.byk.json deploy
```

`{env}` is a placeholder — the deploy alias asks what to put there, then splices it in; `--mode: "interactive"` means it confirms before running; commands run in the directory you invoke byk from. `alias.run` takes the file path first and then walks that file exactly like the merged space; `.byk.json` may be omitted, and a directory means its `.byk.json`. For the other fields see [Alias Configuration](https://cli.fcbyk.com/docs/alias/config).

To call the same aliases by their short names, copy the file into the alias directory. `byk ref.<name>` addresses `~/.byk/alias/<name>.byk.json`, and its commands edit it without opening an editor:

```bash
byk ref.ops.clone ./run.byk.json          # copy the project file to ~/.byk/alias/ops.byk.json
byk ref.ops.set clean --cmd "go clean -cache"
byk ref.ops.json
```

Now `byk build` and `byk clean` run from anywhere. For the anonymous `~/.byk/alias/.byk.json`, use `byk alias.anon ...` to run its aliases and `byk alias.anon.<command>` to edit it (`byk alias.anon.json`, `byk alias.anon.set ...`).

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
- [Object mode](https://cli.fcbyk.com/docs/cli/object)
- [Check](https://cli.fcbyk.com/docs/cli/check)
- [File](https://cli.fcbyk.com/docs/cli/file)
- [List](https://cli.fcbyk.com/docs/cli/list)
- [Paths](https://cli.fcbyk.com/docs/cli/paths)
- [Resolve](https://cli.fcbyk.com/docs/cli/resolve)
- [Alias configuration](https://cli.fcbyk.com/docs/alias/config)

## License

[MIT](LICENSE)