"""E2E —— 顺序执行数组 `[2, alias.path, ...]`：每步启动 byk 子进程，退出码按位或"""

import json
import os
import re
import sys

import pytest

PY = sys.executable
ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def plain(text):
    return ANSI.sub("", text)


def test_sequence_runs_targets_in_order(runner):
    runner.prepare_alias_json(
        "seq",
        {
            "dev": {
                "lint": "echo lint",
                "fmt": "echo fmt",
                "all": [2, "dev.lint", "dev.fmt"],
            },
            "ci": [2, "dev.lint", "dev.fmt"],
            "meta": {"--cmd": [2, "dev.lint"], "--desc": "meta sequence"},
        },
    )

    r = runner.run("dev", "all")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "lint\nfmt\n"

    r = runner.run("ci")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "lint\nfmt\n"

    r = runner.run("meta")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "lint\n"


def test_sequence_continues_and_ors_exit_codes(runner):
    runner.prepare_alias_json(
        "seqexit",
        {
            "fail3": [1, PY, "-c", "import sys; print('one'); sys.exit(3)"],
            "ok": "echo two",
            "fail5": [1, PY, "-c", "import sys; print('three'); sys.exit(5)"],
            "all": [2, "fail3", "ok", "fail5"],
        },
    )

    r = runner.run("all")
    assert r.returncode == (3 | 5)
    assert r.stdout == "one\ntwo\nthree\n"


def test_sequence_resolve_emits_sequence_without_command(runner):
    runner.prepare_alias_json(
        "seqres",
        {
            "dev": {
                "lint": "echo lint",
                "test": "echo test",
                "all": [2, "dev.lint", "dev.test"],
            }
        },
    )
    r = runner.run(".preview", "dev", "all")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["sequence"] == ["dev.lint", "dev.test"]
    assert "command" not in payload
    assert "argv" not in payload


def test_sequence_rejects_nesting_and_bad_targets(runner):
    runner.prepare_alias_json(
        "seqbad",
        {
            "dev": {
                "lint": "echo lint",
                "all": [2, "dev.lint"],
                "nested": [2, "dev.all"],
                "self": [2, "dev.self"],
                "missing": [2, "dev.nope"],
                "group": [2, "dev"],
                "badPath": [2, "dev..lint"],
                "emptyPath": [2, ""],
                "noTarget": [2],
                "badArg": [2, "dev.lint", 42],
                "metaNested": {"--cmd": [2, "dev.all"]},
            }
        },
    )

    r = runner.run(".check")
    assert r.returncode == 1
    for expected in (
        "cannot be another sequence alias",
        "was not found in this file",
        "is not an executable alias",
        "is not a valid alias path",
        "alias path must not be empty",
        "needs an alias path after mode 2",
        "may contain only strings after mode 2",
    ):
        assert expected in r.stdout, expected

    r = runner.run("dev", "all")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "lint\n"

    r = runner.run("dev", "nested")
    assert r.returncode == 1


def test_sequence_children_keep_own_cwd_and_parent_metadata_is_ignored(runner):
    target_dir = runner.home / "target_dir"
    parent_dir = runner.home / "parent_dir"
    target_dir.mkdir()
    parent_dir.mkdir()
    runner.prepare_alias_json(
        "seqcwd",
        {
            "where": {
                "--cmd": [1, PY, "-c", "import os; print(os.getcwd())"],
                "--cwd": str(target_dir),
            },
            "all": {
                "--cmd": [2, "where"],
                "--cwd": str(parent_dir),
            },
        },
    )

    r = runner.run("all")
    assert r.returncode == 0, r.stderr
    assert os.path.realpath(r.stdout.strip()) == os.path.realpath(target_dir)


def test_sequence_works_in_private_file(runner):
    runner.prepare_alias_json(
        "seqpriv",
        {
            "--private": True,
            "lint": "echo private-lint",
            "all": [2, "lint"],
        },
    )

    r = runner.run("all")
    assert r.returncode == 1

    r = runner.run("alias@seqpriv", "all")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "private-lint\n"


def test_sequence_interactive_cancel_continues_to_next(runner):
    runner.prepare_alias_json(
        "seqint",
        {
            "ask": {"--cmd": "echo {name}", "--mode": "interactive"},
            "after": "echo after",
            "all": [2, "ask", "after"],
        },
    )

    r = runner.run("all")
    assert r.returncode == 0, r.stderr
    assert "Cancelled" in r.stdout
    assert "after\n" in r.stdout


def test_sequence_interactive_confirms_once_and_runs_all(runner):
    runner.prepare_alias_json(
        "seqconfirm",
        {
            "first": "echo ran-first",
            "second": "echo ran-second",
            "all": {"--cmd": [2, "first", "second"], "--mode": "interactive"},
        },
    )

    r = runner.run("all", input="y")
    assert r.returncode == 0, r.stderr
    assert r.stdout.startswith(
        "\x1b[90m[first]\x1b[0m echo ran-first\n"
        "\x1b[90m[second]\x1b[0m echo ran-second\n"
    )
    assert r.stdout.count("Proceed?") == 1
    assert r.stdout.endswith("ran-first\nran-second\n")


def test_sequence_interactive_cancel_skips_all_targets(runner):
    runner.prepare_alias_json(
        "seqcancel",
        {
            "first": "echo ran-first",
            "second": "echo ran-second",
            "all": {"--cmd": [2, "first", "second"], "--mode": "interactive"},
        },
    )

    r = runner.run("all", input="n")
    assert r.returncode == 0, r.stderr
    assert r.stdout.startswith(
        "\x1b[90m[first]\x1b[0m echo ran-first\n"
        "\x1b[90m[second]\x1b[0m echo ran-second\n"
    )
    assert r.stdout.count("Proceed?") == 1
    assert "Cancelled" in r.stdout
    executed = plain(r.stdout).splitlines()
    assert "ran-first" not in executed
    assert "ran-second" not in executed


def test_sequence_plan_printed_in_normal_mode(runner):
    runner.prepare_alias_json(
        "seqplan",
        {
            "lint": "echo lint",
            "fmt": "echo fmt",
            "all": [2, "lint", "fmt"],
        },
    )

    r = runner.run("all", tty_stderr=True)
    assert r.returncode == 0, r.stderr
    assert r.stdout == "lint\nfmt\n"
    assert "> lint, fmt\n" in r.stderr
    assert "\x1b[90m[" not in r.stderr


def test_sequence_plan_shows_interactive_target_template(runner):
    runner.prepare_alias_json(
        "seqtpl",
        {
            "ask": {"--cmd": "echo {name}", "--mode": "interactive"},
            "all": {"--cmd": [2, "ask"], "--mode": "interactive"},
        },
    )

    r = runner.run("all", input="n")
    assert r.returncode == 0, r.stderr
    # 交互目标还没填占位符，计划里显示带高亮的模板
    assert (
        "\x1b[90m[ask]\x1b[0m echo \x1b[33m{name}\x1b[0m\n" in r.stdout
    )
    assert "Cancelled" in r.stdout


@pytest.mark.skipif(os.name != "nt", reason="Windows 裸名查找只补 .exe")
def test_sequence_child_missing_program_continues(runner):
    runner.prepare_alias_json(
        "seqwin",
        {
            "missing": [1, "byk-definitely-missing-program"],
            "after": "echo after",
            "all": [2, "missing", "after"],
        },
    )
    r = runner.run("all")
    assert r.returncode == 1
    assert "after\n" in r.stdout


def test_relative_sequence_runs_group_siblings_and_nested_paths(runner):
    runner.prepare_alias_json(
        "seqrel",
        {
            "lint": "echo root-lint",
            "rootAll": [3, "lint"],
            "dev": {
                "lint": "echo dev-lint",
                "fmt": "echo dev-fmt",
                "all": [3, "lint", "fmt"],
                "meta": {"--cmd": [3, "lint"], "--desc": "relative"},
                "sub": {
                    "package": "echo dev-pkg",
                },
                "deep": [3, "sub.package"],
            },
        },
    )

    r = runner.run("dev", "all")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "dev-lint\ndev-fmt\n"

    r = runner.run("dev", "meta")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "dev-lint\n"

    r = runner.run("dev", "deep")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "dev-pkg\n"

    # 根级别名写编号 3 时前缀为空，等价于编号 2
    r = runner.run("rootAll")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "root-lint\n"


def test_relative_sequence_is_strict_and_reports_bad_targets(runner):
    runner.prepare_alias_json(
        "seqrelbad",
        {
            "rootOnly": "echo root-only",
            "dev": {
                "lint": "echo dev-lint",
                "all": [3, "lint"],
                "strictMiss": [3, "rootOnly"],
                "nested": [3, "all"],
                "self": [3, "self"],
                "group": [3, "sub"],
                "sub": {"a": "echo a"},
                "emptyPath": [3, ""],
                "noPath": [3],
                "badArg": [3, "lint", 42],
                "metaMiss": {"--cmd": [3, "nope"]},
            },
        },
    )

    r = runner.run(".check")
    assert r.returncode == 1
    for expected in (
        'sequence target "dev.rootOnly" was not found in this file',
        "cannot be another sequence alias",
        "is not an executable alias",
        "alias path must not be empty",
        "needs an alias path after mode 3",
        "may contain only strings after mode 3",
    ):
        assert expected in r.stdout, expected

    r = runner.run("dev", "all")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "dev-lint\n"

    r = runner.run("dev", "strictMiss")
    assert r.returncode == 1
    assert "root-only" not in r.stdout

    r = runner.run("rootOnly")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "root-only\n"


def test_relative_sequence_resolve_emits_expanded_full_paths(runner):
    runner.prepare_alias_json(
        "seqrelres",
        {
            "dev": {
                "lint": "echo lint",
                "nested": {"unit": "echo unit"},
                "all": [3, "lint", "nested.unit"],
            }
        },
    )

    r = runner.run(".preview", "dev", "all")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["sequence"] == ["dev.lint", "dev.nested.unit"]
    assert "command" not in payload
    assert "argv" not in payload
