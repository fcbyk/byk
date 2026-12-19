"""E2E —— 文件作用域：`--scope <domain@file>` 之后按空格寻址"""

import json


def test_scope_leaf_executes(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("--scope", "alias@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_scope_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("--scope", "alias@ops", "dev", "build", "hello", "--flag")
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
    r = runner.run("--scope", "alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk --scope alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_scope_file_root_lists_every_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"test": "echo t"}})
    r = runner.run("--scope", "alias@ops")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk --scope alias@ops [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout
    assert "dev" in r.stdout


def test_scope_group_help_flags(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("--scope", "alias@ops", "dev", flag)
        assert r.returncode == 0, r.stderr
        assert "Usage: byk --scope alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout


def test_scope_leaf_keeps_help_flag_as_argument(runner):
    runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("--scope", "alias@ops", "hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_scope_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("--scope", "work@", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_scope_abbreviated_domain(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("--scope", "a@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_scope_does_not_fall_back_to_merged(runner):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("--scope", "alias@ops", "build")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: build" in r.stderr
    assert "public" not in r.stdout


def test_scope_miss_suggests_siblings(runner):
    runner.prepare_alias_json("ops", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})
    r = runner.run("--scope", "alias@ops", "deploy", "prd")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: deploy prd" in r.stderr
    assert "alias@ops deploy prod" in r.stderr


def test_scope_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1
    r = runner.run("--scope", "alias@ops", "scratch")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_scope_missing_file(runner):
    r = runner.run("--scope", "alias@nope", "build")
    assert r.returncode == 1
    assert "Alias file not found: alias@nope" in r.stderr


def test_scope_needs_a_domain(runner):
    r = runner.run("--scope", "ops", "build")
    assert r.returncode == 1
    assert "Invalid scope: ops" in r.stderr


def test_scope_alone_prints_domains(runner):
    r = runner.run("--scope")
    assert r.returncode == 1
    assert "Usage: byk --scope <DOMAIN@NAME>" in r.stdout
    assert "Domains:" in r.stdout
    assert "work@<name>" in r.stdout
    assert "alias@<name>" in r.stdout


def test_dotted_form_is_gone(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 1
    assert "Unrecognized command or alias" in r.stderr


def test_scope_child_keys_are_completed(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run("-c", "completion", "candidates", "--after-space", "--scope", "alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "test"]


def test_scope_value_completes_file_addresses(runner):
    runner.prepare_alias_json("ops", {"build": "echo b"})
    # 先补到 `@` 为止，和 `file` 一样分两次 TAB
    r = runner.run("-c", "completion", "candidates", "--after-space", "--scope")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["work@", "alias@"]

    r = runner.run("-c", "completion", "candidates", "--scope", "alias@o")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["alias@ops"]
