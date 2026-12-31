# [byk](https://cli.fcbyk.com/zh) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

[English](README.md) &middot; **简体中文**

> 一个别名执行器。命令写进 `*.byk.json`，用短名字调用它们。

byk 只有两件事：

- `byk <别名...>` —— 从别名目录执行别名
- `byk cli.*` / `byk alias.*` / `byk ref.*` —— 用对象函数运行 byk 自己的命令，例如 `byk cli.help`；它们不占用别名名字

选项：`-h` 帮助，`-V` 版本。第一个词含 `.` 时是对象路径，其余一律是别名。一个二进制，一套配置格式。

## 快速开始

byk 扫描**别名目录**（默认 `~/.byk/alias/`，可用 `byk alias.dir` 改）下的所有 `*.byk.json`，文件里的每个 key 都能直接当命令敲。项目里的文件留在项目里，按路径寻址。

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
byk alias.run ./run.byk.json build
byk alias.run ./run.byk.json test
byk alias.run ./run.byk.json deploy
```

`{env}` 是占位符——deploy 别名会先问你要填什么，再拼进命令；`--mode: "interactive"` 表示先确认再执行；命令在你运行 byk 的目录里执行。`alias.run` 先接文件路径，再像合并空间一样在该文件里逐词下钻；可省略 `.byk.json`，目录表示其下的 `.byk.json`。其余字段见 [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)。

想用短名字从任意目录调用，把文件复制进别名目录。`byk ref.<名字>` 寻址 `~/.byk/alias/<名字>.byk.json`，它的命令不用开编辑器就能改文件：

```bash
byk ref.ops.clone ./run.byk.json          # 把项目文件复制为 ~/.byk/alias/ops.byk.json
byk ref.ops.set clean --cmd "go clean -cache"
byk ref.ops.json
```

现在 `byk build` 和 `byk clean` 在任何目录都能用。匿名文件 `~/.byk/alias/.byk.json` 对应 `byk alias.anon ...`：跑它的别名用空格（`byk alias.anon build`），改它用点号（`byk alias.anon.json`、`byk alias.anon.set ...`）。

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
- [对象模式](https://cli.fcbyk.com/zh/docs/cli/object)
- [检查](https://cli.fcbyk.com/zh/docs/cli/check)
- [文件](https://cli.fcbyk.com/zh/docs/cli/file)
- [列表](https://cli.fcbyk.com/zh/docs/cli/list)
- [目录](https://cli.fcbyk.com/zh/docs/cli/paths)
- [解析](https://cli.fcbyk.com/zh/docs/cli/resolve)
- [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)

## 许可证

[MIT](LICENSE)