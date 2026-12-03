"""E2E 冒烟测试 —— --help / --version / 裸调用的仪表盘"""

HELP = """
A CLI whose commands are aliases

Usage: byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...

Options:
  --version, -v  Print version
  --help, -h     Print help
  --paths        Print CLI paths and file locations
  --check        Check alias files for problems

Domains:
  work@<name>     Alias files in the current directory
  alias@<name>    Alias files under the CLI home
  special@<name>  Special files: config, tap, shell
  domain@<name>   A domain you registered (see special@config)

Aliases:
  Run byk to see them on the dashboard

"""


def test_version(runner):
    """--version 打印版本信息并正常退出"""
    r = runner.run("--version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_version_short(runner):
    """-v 与 --version 等价"""
    r = runner.run("-v")
    assert r.returncode == 0
    assert "byk" in r.stdout


def test_help_is_fixed(runner):
    """--help 是固定文本：受配置与别名影响不了"""
    runner.set_config({"ui": {"banner": "always"}})
    runner.prepare_alias_json("r", {"hello": "echo hello"})
    r = runner.run("--help")
    assert r.returncode == 0
    assert r.stderr == ""
    assert r.stdout == HELP


def test_help_short_matches_long(runner):
    """-h 与 --help 一字不差"""
    assert runner.run("-h").stdout == runner.run("--help").stdout


def test_dashboard_lists_aliases_only(runner, tmp_path):
    """仪表盘只列别名，不出现内置文件命令"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Aliases:" in r.stdout
    assert "hello" in r.stdout
    assert "Usage:" not in r.stdout
    for gone in ("add", "remove", "show"):
        assert f"\n  {gone}" not in r.stdout


def test_dashboard_lists_domains(runner, tmp_path):
    """域清单只写名字，顺序与帮助一致"""
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Domains: [ work, alias, special ]" in r.stdout


def test_dashboard_without_aliases(runner, tmp_path):
    """一条别名都没有时收成一行"""
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    assert "Aliases: none" in r.stdout


def test_dashboard_hides_the_domain_list(runner, tmp_path):
    """ui.domains 关掉后整段消失，别名紧接 banner，不留空行"""
    runner.set_config({"ui": {"domains": False}})
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert "Domains:" not in r.stdout
    lines = r.stdout.splitlines()
    assert lines[0] == ""
    assert lines[1] == "Aliases:"
    assert "hello" in r.stdout
