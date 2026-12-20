"""E2E —— 顺序执行数组 `[2, alias.path, ...]`：每步启动 byk 子进程，退出码按位或"""

import json
import os
import sys

import pytest

PY = sys.executable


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
    r = runner.run("-c", "resolve", "dev", "all")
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

    r = runner.run("-c", "check")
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

    r = runner.run("--scope", "alias@seqpriv", "all")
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
