"""E2E —— 文件作用域：`alias.run <domain@file>` 之后按空格寻址"""

import json


def test_scope_leaf_executes(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias.run", "alias@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_scope_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("alias.run", "alias@ops", "dev", "build", "hello", "--flag")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_scope_group_lists_sub_aliases(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "dev": {
                "build": {"--cmd": "echo build", "--desc": "Build"},
                "test": {"unit": "echo unit"},
            }
        },
    )
    r = runner.run("alias.run", "alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias.run alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_scope_file_root_lists_every_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"test": "echo t"}})
    r = runner.run("alias.run", "alias@ops")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias.run alias@ops [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout
    assert "dev" in r.stdout


def test_scope_group_help_flags(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("alias.run", "alias@ops", "dev", flag)
        assert r.returncode == 0, r.stderr
        assert "Usage: byk alias.run alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout


def test_scope_leaf_keeps_help_flag_as_argument(runner):
    runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("alias.run", "alias@ops", "hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_scope_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("alias.run", "work@", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_scope_abbreviated_domain(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias.run", "a@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_scope_does_not_fall_back_to_merged(runner):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("alias.run", "alias@ops", "build")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: build" in r.stderr
    assert "public" not in r.stdout


def test_scope_miss_suggests_siblings(runner):
    runner.prepare_alias_json("ops", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})
    r = runner.run("alias.run", "alias@ops", "deploy", "prd")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: deploy prd" in r.stderr
    assert "alias@ops deploy prod" in r.stderr


def test_scope_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1
    r = runner.run("alias.run", "alias@ops", "scratch")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_scope_missing_file(runner):
    r = runner.run("alias.run", "alias@nope", "build")
    assert r.returncode == 1
    assert "Alias file not found: alias@nope" in r.stderr


def test_scope_needs_a_domain(runner):
    r = runner.run("alias.run", "ops", "build")
    assert r.returncode == 1
    assert "Invalid scope: ops" in r.stderr


def test_scope_alone_requires_a_scope(runner):
    r = runner.run("alias.run")
    assert r.returncode == 1
    assert "alias.run is missing required parameters: scope" in r.stderr


def test_dotted_form_is_gone(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 1
    assert "Unknown object: alias@ops" in r.stderr


def test_scope_child_keys_are_completed(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run(
        "cli.completion.candidates", "--after-space", "alias.run", "alias@ops", "dev"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "test"]


def test_scope_value_completes_file_addresses(runner):
    runner.prepare_alias_json("ops", {"build": "echo b"})
    # 先补到 `@` 为止，和 `file` 一样分两次 TAB
    r = runner.run("cli.completion.candidates", "--after-space", "alias.run")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["work@", "alias@"]

    r = runner.run("cli.completion.candidates", "alias.run", "alias@o")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["alias@ops"]
