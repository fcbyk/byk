# [byk](https://cli.fcbyk.com/zh) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

[English](README.md) &middot; **简体中文**

> 一个别名执行器。命令写进 `*.byk.json`，用短名字调用它们。

byk 只有两件事：

- `byk <别名...>` —— 执行别名
- `byk -c <内置命令>` —— 运行内置命令；内置命令只能经 `-c` 进入，不占用别名名字

选项：`-h` 帮助，`-V` 版本，`--scope <tap | 路径>` 只用一个 tap 或别名文件，`-c` 只跑一个内置命令。一个二进制，一套配置格式。

## 快速开始

合并空间里放的是 **tap** —— 用 `byk -c tap <名称> <文件>` 注册过的别名文件。当前目录的文件不会自动合并；想用短名字调用的注册进来，或者用 `--scope ./<名称>` 直接按路径调。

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
byk -c tap run ./run.byk.json   # 把文件注册为 tap `run`
byk build
byk test
byk deploy
```

`{env}` 是占位符——`byk deploy` 会先问你要填什么，再拼进命令；`--mode: "interactive"` 表示先确认再执行；命令在你运行 byk 的目录里执行。其余字段见 [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)。

没有全局别名扫描：tap 记录的是绝对路径，注册过的文件在哪个目录都能用；没注册的文件只在其所在目录通过 `--scope ./<名称>` 调用。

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
- [Tap](https://cli.fcbyk.com/zh/docs/cli/tap)
- [检查](https://cli.fcbyk.com/zh/docs/cli/check)
- [列表](https://cli.fcbyk.com/zh/docs/cli/list)
- [目录](https://cli.fcbyk.com/zh/docs/cli/paths)
- [解析](https://cli.fcbyk.com/zh/docs/cli/resolve)
- [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)

## 许可证

[MIT](LICENSE)