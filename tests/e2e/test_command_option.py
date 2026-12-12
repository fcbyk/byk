"""E2E —— 全局选项 `-c` / `--command` 显式运行内置命令"""


def test_command_option_runs_a_builtin(runner):
    for flag in ("-c", "--command"):
        r = runner.run(flag, "print", "paths")
        assert r.returncode == 0, r.stderr
        assert "CLI Home:" in r.stdout


def test_command_option_passes_arguments_through(runner):
    r = runner.run("-c", "print", "alias")
    plain = runner.run("print", "alias")

    assert r.returncode == plain.returncode
    assert r.stdout == plain.stdout


def test_bare_command_option_lists_the_builtins(runner):
    r = runner.run("-c")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk -c [COMMAND [ARGS]...]" in r.stdout
    assert "Commands:" in r.stdout
    for name in ("add", "file", "print", "remove"):
        assert name in r.stdout


def test_unknown_builtin_does_not_fall_back_to_an_alias(runner):
    # 有同名别名也不影响：`-c` 只在内置命令表里找
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run("-c", "nope")

    assert r.returncode == 1
    assert "Unknown builtin: nope" in r.stderr


def test_disabled_builtin_names_the_setting(runner):
    r = runner.run("-c", "add")

    assert r.returncode == 1
    assert r.stderr.strip() == "Builtin add is off: byk file config set command.add true"


def test_command_option_and_scope_are_mutually_exclusive(runner):
    r = runner.run("--scope", "alias@ops", "-c", "print")

    assert r.returncode == 1
    assert "--scope and --command cannot be combined" in r.stderr
