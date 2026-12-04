"""E2E 内置空间 —— `byk -` 与它的一级命令"""

INDEX = """
Built-in commands

Usage: byk - <command> [ARGS]...

Commands:
  help     List the built-in commands
  version  Print version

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
    assert "Available: help, version" in r.stderr


def test_dash_space_does_not_reach_aliases(runner):
    """首 token 是 `-` 就不再走别名查找"""
    runner.prepare_alias_json("r", {"help": "echo from-alias"})
    r = runner.run("-", "help")
    assert r.returncode == 0
    assert "from-alias" not in r.stdout
    assert r.stdout == INDEX
