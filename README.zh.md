<!--
给 AI agent：改动本仓库前先读 `AGENTS.md`——README、CHANGELOG、代码注释与提交信息的
写法约定都在那里。
-->

# [byk](https://cli.fcbyk.com/zh) &middot; [![PyPI](https://img.shields.io/pypi/v/byk.svg)](https://pypi.org/project/byk/) [![CI](https://github.com/fcbyk/byk/actions/workflows/ci.yml/badge.svg)](https://github.com/fcbyk/byk/actions/workflows/ci.yml) [![Coverage](https://codecov.io/gh/fcbyk/byk/branch/main/graph/badge.svg)](https://codecov.io/gh/fcbyk/byk)

[English](README.md) &middot; **简体中文**

> 一个别名执行器。命令写进 `*.byk.json`，用短名字调用它们。

byk 只有两件事：

- `byk <别名...>` —— 执行别名
- `byk -c <内置命令>` —— 跑内置命令：`check` 查别名文件的问题，`config` 管设置，`completion` 管 shell 补全，`file` 管别名文件，`hash` 管完整性哈希锁，`list` 列别名，`paths` 打印 byk 使用的目录，`resolve` 显示别名会执行什么，`skill` 装 agent skill

选项：`-h` 帮助，`-V` 版本，`--scope` 只用一个别名文件，`-c` 只跑一个内置命令。一个二进制，一套配置格式。

## 快速开始

byk 读取**当前目录**和 `~/.byk/alias/` 下的所有 `*.byk.json`，文件里的每个 key 都能直接当命令敲。

项目里写一个 `run.byk.json`：

```json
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

`{env}` 是占位符——`byk deploy` 会先问你要填什么，再拼进命令；`$mode: "interactive"` 表示先确认再执行；命令在你运行 byk 的目录里执行。其余字段见 [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)。

想在任何目录都能用，把文件放进 `~/.byk/alias/`。那里不方便随手开编辑器，就让 byk 自己改（`alias@` 就是 `alias` 目录）：

```bash
byk -c file alias@ops init
byk -c file alias@ops set clean --cmd "go clean -cache"
byk -c file alias@ops json
```

项目里已经有现成的，`byk -c file alias@run clone work@run` 可以直接复制过去。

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
- [检查](https://cli.fcbyk.com/zh/docs/cli/check)
- [文件](https://cli.fcbyk.com/zh/docs/cli/file)
- [列表](https://cli.fcbyk.com/zh/docs/cli/list)
- [目录](https://cli.fcbyk.com/zh/docs/cli/paths)
- [解析](https://cli.fcbyk.com/zh/docs/cli/resolve)
- [别名配置](https://cli.fcbyk.com/zh/docs/alias/config)

## 许可证

[MIT](LICENSE)
