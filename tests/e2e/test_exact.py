"""E2E —— 文件作用域点号精确语法：执行、分组、匿名文件与参数"""

import json


def test_exact_leaf_executes(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_exact_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("alias@ops.dev.build", "hello", "--flag")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_exact_group_lists_sub_aliases(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "dev": {
                "build": {"$cmd": "echo build", "$description": "Build"},
                "test": {"unit": "echo unit"},
            }
        },
    )
    r = runner.run("alias@ops.dev")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias@ops.dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_exact_group_with_args_is_not_executable(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    r = runner.run("alias@ops.dev", "build")
    assert r.returncode == 1
    assert "Alias group is not executable" in r.stderr


def test_exact_group_help_flags(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("alias@ops.dev", flag)
        assert r.returncode == 0, r.stderr
        assert "Usage: byk alias@ops.dev [SUB_ALIAS] [ARGS]..." in r.stdout


def test_exact_leaf_keeps_help_flag_as_argument(runner):
    runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("alias@ops.hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_exact_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("work@.build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_exact_abbreviated_domain(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("a@ops.build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_exact_does_not_fall_back_to_merged(runner):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 1
    assert "Alias key not found" in r.stderr
    assert "public" not in r.stdout


def test_exact_group_child_keys_are_completed(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run("__api__", "complete", "alias@ops.dev.")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["alias@ops.dev.build", "alias@ops.dev.test"]
