"""E2E 内置空间 —— `byk -` 与它的一级命令"""

import json

HELP = """
-----------------------------
BYK v{VERSION}
Docs https://cli.fcbyk.com
-----------------------------

Usage:
  byk <alias>... [args]                  Run an alias from the merged space
  byk <domain>@<file> <alias>... [args]  Run an alias from one file
  byk - <command> [args]                 Run a built-in command

Commands:
  help       List the built-in commands
  version    Print version
  paths      Print CLI paths and file locations
  check      Check alias files for problems
  config     Read and change byk settings
  tap        Manage tap repositories
  shell      Manage the shell startup file
  file       Work on an alias file
  api        Read-only interface for programs
  dashboard  Show what you can run here

Domains:
  work   Alias files in the current directory
  alias  Alias files under the CLI home

Aliases: none

"""


def help_text(runner):
    """空 HOME 下的帮助页全文；版本号从 `- version` 取。"""
    version = runner.run("-", "version").stdout.split()[1]
    return HELP.format(VERSION=version)


def test_bare_dash_opens_help(runner):
    """`byk -` 不带命令就是 `byk - help`"""
    r = runner.run("-")
    assert r.returncode == 0
    assert r.stderr == ""
    assert r.stdout == help_text(runner)


def test_help_is_the_same_page(runner):
    assert runner.run("-", "help").stdout == runner.run("-").stdout


def test_help_takes_no_arguments(runner):
    r = runner.run("-", "help", "extra")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "help takes no arguments" in r.stderr


def test_version(runner):
    r = runner.run("-", "version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_unique_prefixes(runner):
    """`h` / `v` / `d` 唯一时等价于全名"""
    assert runner.run("-", "h").stdout == help_text(runner)
    assert runner.run("-", "v").stdout == runner.run("-", "version").stdout


def test_unknown_command(runner):
    r = runner.run("-", "nope")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Unknown built-in command: nope" in r.stderr
    assert (
        "Available: help, version, paths, check, config, tap, shell, file, api, dashboard"
        in r.stderr
    )


def test_dash_space_does_not_reach_aliases(runner):
    """首 token 是 `-` 就不再走别名查找"""
    runner.prepare_alias_json(
        "r", {"help": {"$cmd": "echo from-alias", "$private": True}}
    )
    r = runner.run("-", "help")
    assert r.returncode == 0
    assert "from-alias" not in r.stdout
    assert r.stdout == help_text(runner)


def test_dashboard_command_matches_bare_byk(runner, tmp_path):
    runner.prepare_alias_json("demo", {"hello": "echo hello"})
    assert runner.run("-", "dashboard", cwd=str(tmp_path)).stdout == runner.run(
        cwd=str(tmp_path)
    ).stdout


def test_dashboard_takes_no_arguments(runner):
    r = runner.run("-", "dashboard", "extra")
    assert r.returncode == 1
    assert "dashboard takes no arguments" in r.stderr


def test_help_ignores_ui_settings(runner, tmp_path):
    """帮助页是参照物：banner 恒显示，Domains 段不受 ui.domains 影响"""
    runner.set_config({"ui": {"banner": "never", "domains": False}})
    r = runner.run("-", "help", cwd=str(tmp_path))
    assert r.returncode == 0
    assert "BYK v" in r.stdout
    assert "Domains:" in r.stdout


def test_help_caps_domains_and_aliases(runner, tmp_path):
    """域超 5 行、别名超 10 行各给一条跳转提示"""
    for index in range(5):
        directory = tmp_path / f"d{index}"
        directory.mkdir()
        runner.run("-", "config", "set", "--new", f"domains.d{index}.path", str(directory))
    runner.prepare_alias_json(
        "big", {f"a{index:02d}": f"echo {index}" for index in range(12)}
    )

    r = runner.run("-", "help", cwd=str(tmp_path))

    assert r.returncode == 0
    assert r.stdout.count("… 2 more; run `byk - dashboard`") == 2
    # 仪表盘不截断
    dashboard = runner.run(cwd=str(tmp_path))
    assert "a11" in dashboard.stdout
    assert "…" not in dashboard.stdout


def test_paths_lists_alias_files(runner, tmp_path):
    runner.prepare_alias_json("demo", {"hello": "echo hello"})
    r = runner.run("-", "paths", cwd=str(tmp_path))
    assert r.returncode == 0
    assert "alias@demo" in r.stdout


def test_check_is_clean_on_an_empty_home(runner, tmp_path):
    r = runner.run("-", "check", cwd=str(tmp_path))
    assert r.returncode == 0
    assert "no problems" in r.stdout


def test_check_takes_no_arguments(runner):
    r = runner.run("-", "check", "extra")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "check takes no arguments" in r.stderr


def test_api_lists_its_requests(runner):
    r = runner.run("-", "api")
    assert r.returncode == 0
    payload = json.loads(r.stdout)
    assert payload["version"]
    assert {request["name"] for request in payload["requests"]} >= {"resolve", "complete"}
