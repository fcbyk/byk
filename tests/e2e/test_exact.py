"""E2E —— 文件空间：空格下钻、分组、匿名文件与参数"""

import json


def test_exact_leaf_executes(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_exact_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("alias@ops", "dev", "build", "hello", "--flag")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_exact_group_lists_sub_aliases(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "dev": {
                "build": {"$cmd": "echo build", "$desc": "Build"},
                "test": {"unit": "echo unit"},
            }
        },
    )
    r = runner.run("alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_exact_group_with_args_executes_the_child(runner):
    """分组后面还有一段：继续下钻，落到叶子上就执行"""
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    r = runner.run("alias@ops", "dev", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_exact_group_with_a_stray_argument_is_not_executable(runner):
    """分组后面跟的不是子别名：报错，不把参数当命令跑"""
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    r = runner.run("alias@ops", "dev", "nope")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr


def test_exact_group_help_flags(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("alias@ops", "dev", flag)
        assert r.returncode == 0, r.stderr
        assert "Usage: byk alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout


def test_exact_leaf_keeps_help_flag_as_argument(runner):
    runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("alias@ops", "hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_exact_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("work@", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_exact_abbreviated_domain(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("a@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_exact_does_not_fall_back_to_merged(runner):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("alias@ops", "build")
    assert r.returncode == 1
    assert "Alias not found: alias@ops build" in r.stderr
    assert "public" not in r.stdout


def test_exact_group_child_keys_are_completed(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run("-", "api", "complete", "alias@ops", "dev", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "test"]
