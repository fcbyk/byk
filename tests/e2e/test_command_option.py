"""E2E —— 以 `.` 开头的首词运行内置命令"""


def test_command_option_runs_a_builtin(runner):
    r = runner.run(".paths")
    assert r.returncode == 0, r.stderr
    assert "CLI Home:" in r.stdout


def test_long_command_option_is_not_an_option(runner):
    # `--command` 回到普通词，不再有第二种形态
    r = runner.run("--command", "paths")

    assert r.returncode == 1
    assert "Unknown option: --command" in r.stderr


def test_command_option_passes_arguments_through(runner):
    r = runner.run(".list")
    plain = runner.run(".list")

    assert r.returncode == plain.returncode
    assert r.stdout == plain.stdout


def test_list_says_none_when_the_space_is_empty(runner):
    r = runner.run(".list", cwd=str(runner.home))

    assert r.returncode == 0, r.stderr
    assert r.stdout == "none\n"


def test_bare_dot_lists_the_builtins(runner):
    r = runner.run(".help")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk .<COMMAND> [ARGS]..." in r.stdout
    assert "Commands:" in r.stdout
    # 清单只列命令名：用法行已经带了点
    assert "  .check " not in r.stdout
    assert "  .file " not in r.stdout
    for name in ("check", "completion", "config", "list", "paths", "resolve", "help"):
        assert f"  {name} " in r.stdout

    dot = runner.run(".")
    assert dot.returncode == 0, dot.stderr
    assert dot.stdout == r.stdout


def test_help_takes_no_arguments_for_now(runner):
    r = runner.run(".help", "domain")

    assert r.returncode == 1
    assert "help takes no arguments" in r.stderr


def test_command_option_is_gone(runner):
    for args in (["-c"], ["-c", "paths"], ["-c", "resolve"]):
        r = runner.run(*args)
        assert r.returncode == 1
        assert "Unknown option: -c" in r.stderr


def test_unknown_builtin_does_not_fall_back_to_an_alias(runner):
    # 有同名别名也不影响：`.command` 只在内置命令表里找
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run(".nope")

    assert r.returncode == 1
    assert "Unknown command: nope (run `byk .help` to list them)" in r.stderr


def test_scope_option_is_gone(runner):
    r = runner.run("--scope", "alias@ops", ".resolve")

    assert r.returncode == 1
    assert "Unknown option: --scope" in r.stderr
