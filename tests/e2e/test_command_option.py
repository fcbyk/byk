"""E2E —— 全局选项 `-c` 显式运行内置命令"""


def test_command_option_runs_a_builtin(runner):
    r = runner.run("-c", "check")
    assert r.returncode == 0, r.stderr


def test_long_command_option_is_not_an_option(runner):
    # 只剩 `-c`：`--command` 回到普通词，不再有第二种形态
    r = runner.run("--command", "paths")

    assert r.returncode == 1
    assert "Unknown option: --command" in r.stderr


def test_command_option_passes_arguments_through(runner):
    r = runner.run("-c", "lang")
    plain = runner.run("-c", "lang")

    assert r.returncode == plain.returncode
    assert r.stdout == plain.stdout


def test_bare_command_option_is_a_missing_value_error(runner):
    r = runner.run("-c")

    assert r.returncode == 1
    assert r.stdout == ""
    assert r.stderr.strip() == "missing <COMMAND> after -c"

    flag_like = runner.run("-c", "--help")
    assert flag_like.returncode == 1
    assert flag_like.stdout == ""
    assert flag_like.stderr.strip() == "missing <COMMAND> after -c"

    # 内置命令表改由 -h 的 `Commands:` 段列出
    help_page = runner.run("-h")
    assert help_page.returncode == 0
    assert "Commands:" in help_page.stdout
    for name in ("check", "completion", "lang", "skill", "tap", "untap"):
        assert name in help_page.stdout
    assert "  config " not in help_page.stdout


def test_unknown_builtin_does_not_fall_back_to_an_alias(runner):
    # 有同名别名也不影响：`-c` 只在内置命令表里找
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run("-c", "nope")

    assert r.returncode == 1
    assert "Unknown builtin: nope (run `byk -h` to list them)" in r.stderr


def test_command_option_and_scope_are_mutually_exclusive(runner):
    r = runner.run("--scope", "ops", "-c", "check")

    assert r.returncode == 1
    assert "--scope and -c cannot be combined" in r.stderr