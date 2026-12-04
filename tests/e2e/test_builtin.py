"""E2E 内置空间 —— `byk -` 与它的一级命令"""

import json

INDEX = """
Built-in commands

Usage: byk - <command> [ARGS]...

Commands:
  help     List the built-in commands
  version  Print version
  paths    Print CLI paths and file locations
  check    Check alias files for problems
  config   Read and change byk settings
  tap      Manage tap repositories
  shell    Manage the shell startup file
  file     Work on an alias file
  api      Read-only interface for programs

"""


def test_bare_dash_prints_the_index(runner):
    """`byk -` 就是内置命令索引"""
    r = runner.run("-")
    assert r.returncode == 0
    assert r.stderr == ""
    assert r.stdout == INDEX


def test_help_is_the_index(runner):
    """`byk - help` 与 `byk -` 一字不差"""
    assert runner.run("-", "help").stdout == runner.run("-").stdout


def test_version(runner):
    r = runner.run("-", "version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_unique_prefixes(runner):
    """`h` / `v` 唯一时等价于全名"""
    assert runner.run("-", "h").stdout == INDEX
    assert runner.run("-", "v").stdout == runner.run("-", "version").stdout


def test_unknown_command(runner):
    r = runner.run("-", "nope")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Unknown built-in command: nope" in r.stderr
    assert "Available: help, version, paths, check, config, tap, shell, file, api" in r.stderr


def test_dash_space_does_not_reach_aliases(runner):
    """首 token 是 `-` 就不再走别名查找"""
    runner.prepare_alias_json("r", {"help": "echo from-alias"})
    r = runner.run("-", "help")
    assert r.returncode == 0
    assert "from-alias" not in r.stdout
    assert r.stdout == INDEX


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
