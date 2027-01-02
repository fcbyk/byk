# [byk](https://cli.fcbyk.com/zh) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

[English](README.md) &middot; **简体中文**

> 一个别名执行器。命令写进 `*.byk.json`，用短名字调用它们。

byk 只有四件事：

- `byk <别名...>` —— 执行别名
- `byk <域名@文件> ...` —— 只从一个文件里执行别名
- `byk <域名@文件>.<方法> ...` —— 改一个别名文件（`init`、`set`、`json`、`help` 等）
- `byk .<内置命令> ...` —— 运行内置命令（`byk .help` 列出命令与概念）；内置命令只能经 `.` 开头进入，不占用别名名字

选项：`-h` 帮助，`-V` 版本。首词含 `@` 是文件地址（`work@run`），只从那个文件里执行别名；地址后的 `.` 选文件方法（`work@run.set`）；首词以 `.` 开头是内置命令（`byk .check`）。一个二进制，一套配置格式。

## 快速开始

byk 读取**当前目录**和 `~/.fcbyk/alias/` 下的所有 `*.byk.json`（根目录可用环境变量 `FCBYK_HOME` 覆盖），文件里的每个 key 都能直接当命令敲。

项目里写一个 `run.byk.json`：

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

`{env}` 是占位符——`byk deploy` 会先问你要填什么，再拼进命令；`--mode: "interactive"` 表示先确认再执行；命令在你运行 byk 的目录里执行。其余字段见 [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)。

想在任何目录都能用，把文件放进 `~/.fcbyk/alias/`。那里不方便随手开编辑器，就让 byk 自己改（`alias@` 就是 `alias` 目录）：

```bash
byk alias@ops.init
byk alias@ops.set clean --cmd "go clean -cache"
byk alias@ops.json
```

项目里已经有现成的，`byk alias@run.clone work@run` 可以直接复制过去。

从远程 `clone` 或 `merge` 进来的别名文件会带上 `--untrust: true`：它们不进入合并空间，执行前必须在终端里交互确认（`y/n`），直到你核对后运行 `byk alias@<名字>.trust` 信任它（见[别名配置](https://cli.fcbyk.com/zh/docs/alias/config#不可信文件)）。

## 安装

```bash
pip install byk
```

或用安装脚本（不需要 Python）：

```bash
curl -fsSL https://cli.fcbyk.com/install.sh | bash
```

Windows：

```powershell
powershell -c "irm https://cli.fcbyk.com/install.ps1 | iex"
```

## 文档

- [概述](https://cli.fcbyk.com/zh/docs)
- [命令行](https://cli.fcbyk.com/zh/docs/cli/commands)
- [域](https://cli.fcbyk.com/zh/docs/domain)
- [检查](https://cli.fcbyk.com/zh/docs/cli/check)
- [文件方法](https://cli.fcbyk.com/zh/docs/file)
- [列表](https://cli.fcbyk.com/zh/docs/cli/list)
- [目录](https://cli.fcbyk.com/zh/docs/cli/paths)
- [预览](https://cli.fcbyk.com/zh/docs/cli/preview)
- [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)

## 许可证

[MIT](LICENSE)