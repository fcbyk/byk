"""E2E —— 旧 `-c` 全局入口已移除，首词只认对象路径与别名"""


def test_legacy_command_option_is_an_unknown_option(runner):
    r = runner.run("-c", "paths")

    assert r.returncode == 1
    assert "Unknown option: -c" in r.stderr
    assert r.stdout == ""


def test_long_command_option_is_an_unknown_option(runner):
    r = runner.run("--command", "paths")

    assert r.returncode == 1
    assert "Unknown option: --command" in r.stderr
    assert r.stdout == ""


def test_unknown_option_does_not_fall_back_to_an_alias(runner):
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run("-c", "nope")

    assert r.returncode == 1
    assert "Unknown option: -c" in r.stderr
    assert r.stdout == ""


def test_command_option_after_double_dash_is_an_alias_word(runner):
    # `--` 结束全局选项：`-c` 回到普通词，按别名查找失败
    r = runner.run("--", "-c", "list")

    assert r.returncode == 1
    assert "Alias not found" in r.stderr
