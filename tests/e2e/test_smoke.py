"""E2E 冒烟测试 —— `- version` 与首页（用法 / 域 / 别名）"""

HOME_EMPTY = """
Usage:
  byk <alias>... [args]                  Run an alias from the merged space
  byk <domain>@<file> <alias>... [args]  Run an alias from one file
  byk - <command> [args]                 Run a built-in command

Domains: [ work, alias ]

Aliases: none

"""


def test_version(runner):
    """`- version` 打印版本信息并正常退出"""
    r = runner.run("-", "version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_home_is_the_help_page(runner):
    """裸调用就是帮助页：用法、域、别名一次给全，且完全确定"""
    r = runner.run()
    assert r.returncode == 0
    assert r.stderr == ""
    assert r.stdout == HOME_EMPTY


def test_home_lists_aliases(runner, tmp_path):
    """首页列出别名，不混进文件命令与内置命令清单"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Aliases:" in r.stdout
    assert "hello" in r.stdout
    for gone in ("add", "remove", "show", "Commands:"):
        assert f"\n  {gone}" not in r.stdout


def test_home_lists_domains(runner, tmp_path):
    """域清单只写名字"""
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Domains: [ work, alias ]" in r.stdout


def test_home_without_aliases(runner, tmp_path):
    """一条别名都没有时收成一行"""
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Aliases: none" in r.stdout


def test_home_hides_the_domain_list(runner, tmp_path):
    """ui.domains 关掉后整段消失，用法之后直接是别名"""
    runner.set_config({"ui": {"domains": False}})
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert "Domains:" not in r.stdout
    lines = r.stdout.splitlines()
    assert lines[0] == ""
    assert lines[1] == "Usage:"
    assert "hello" in r.stdout


def test_former_options_are_plain_tokens(runner):
    """选项已清空：`-h` 之类落到合并空间，按未找到别名收尾并给出出口"""
    for flag in ("-h", "--help", "-v", "--version", "--paths", "--check"):
        r = runner.run(flag)
        assert r.returncode == 1, flag
        assert f"Unrecognized command or alias: {flag}" in r.stderr
        assert "Run `byk` to see what you can run here." in r.stderr
