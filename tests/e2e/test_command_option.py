"""E2E —— 全局选项 `-c` 显式运行内置命令"""


def test_command_option_runs_a_builtin(runner):
    r = runner.run("-c", "print", "paths")
    assert r.returncode == 0, r.stderr
    assert "CLI Home:" in r.stdout


def test_long_command_option_is_not_an_option(runner):
    # 只剩 `-c`：`--command` 回到普通词，不再有第二种形态
    r = runner.run("--command", "print", "paths")

    assert r.returncode == 1
    assert "Unrecognized command, alias, or option" in r.stderr


def test_command_option_passes_arguments_through(runner):
    r = runner.run("-c", "print", "alias")
    plain = runner.run("-c", "print", "alias")

    assert r.returncode == plain.returncode
    assert r.stdout == plain.stdout


def test_print_alias_says_none_when_the_space_is_empty(runner):
    r = runner.run("-c", "print", "alias")

    assert r.returncode == 0, r.stderr
    assert r.stdout == "none\n"


def test_bare_command_option_lists_the_builtins(runner):
    r = runner.run("-c")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk -c [COMMAND [ARGS]...]" in r.stdout
    assert "Commands:" in r.stdout
    for name in ("add", "config", "file", "print", "remove", "shell", "tap"):
        assert name in r.stdout


def test_unknown_builtin_does_not_fall_back_to_an_alias(runner):
    # 有同名别名也不影响：`-c` 只在内置命令表里找
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run("-c", "nope")

    assert r.returncode == 1
    assert "Unknown builtin: nope" in r.stderr


def test_add_needs_no_setting_any_more(runner):
    # 名字不再被占用，也就没有「关着」这一说：`-c add` 直接可用
    r = runner.run("-c", "add")

    assert r.returncode == 0, r.stderr
    assert "Nothing installed by add" in r.stdout


def test_command_option_and_scope_are_mutually_exclusive(runner):
    r = runner.run("--scope", "alias@ops", "-c", "print")

    assert r.returncode == 1
    assert "--scope and -c cannot be combined" in r.stderr
