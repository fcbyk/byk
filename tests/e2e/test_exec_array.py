"""E2E —— 直接执行数组 `[1, program, args...]`：不经过 shell，原样传 argv"""

import json
import os
import sys

import pytest

PY = sys.executable


def test_exec_array_runs_without_shell_and_keeps_arguments(runner):
    runner.prepare_alias_json(
        "exec",
        {
            "run": [
                1,
                PY,
                "-c",
                "import json, sys; print(json.dumps(sys.argv[1:]))",
                "a b",
                "$HOME",
                "*",
                "x;y",
            ]
        },
    )

    # 多余的 CLI 参数在没有占位符时直接丢弃
    r = runner.run("run", "--extra")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == ["a b", "$HOME", "*", "x;y"]


def test_exec_array_placeholders_and_spread(runner):
    runner.prepare_alias_json(
        "execph",
        {
            "run": [
                1,
                PY,
                "-c",
                "import json, sys; print(json.dumps(sys.argv[1:]))",
                "--name={name}",
                "@${...args}",
            ],
            "single": [
                1,
                PY,
                "-c",
                "import json, sys; print(json.dumps(sys.argv[1:]))",
                "${args}",
            ],
        },
    )

    r = runner.run("run", "name", "Alice", "--release", "-q")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == ["--name=Alice", "--release", "-q"]

    r = runner.run("single", "a", "b c")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == ["a b c"]


def test_exec_array_in_meta_object(runner):
    runner.prepare_alias_json(
        "execmeta",
        {"hi": {"--cmd": [1, PY, "-c", "print('meta ok')"], "--mode": "silent"}},
    )
    r = runner.run("hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "meta ok\n"


def test_exec_array_resolve_reports_resolved_argv(runner):
    path = runner.prepare_alias_json(
        "execres", {"run": [1, "cargo", "run", "{name}", "@${...args}"]}
    )
    r = runner.run("alias.resolve", str(path), "run", "name", "app", "--release")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["argv"] == ["cargo", "run", "app", "--release"]
    assert payload["command"] == "cargo run app --release"


def test_exec_array_interactive_resolves_before_confirm(runner):
    runner.prepare_alias_json(
        "execi",
        {
            "run": {
                "--cmd": [
                    1,
                    PY,
                    "-c",
                    "print('should-not-run')",
                    "--name={name}",
                ],
                "--mode": "interactive",
            }
        },
    )
    r = runner.run("run", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert "--name=Alice" in r.stdout
    assert "Cancelled" in r.stdout


def test_exec_array_interactive_prompts_and_spreads(runner):
    runner.prepare_alias_json(
        "execip",
        {
            "run": {
                "--cmd": [
                    1,
                    PY,
                    "-c",
                    "import json, sys; print(json.dumps(sys.argv[1:]))",
                    "--name={name}",
                    "@${...args}",
                    "@{{flag}}",
                    "@{debug?--verbose:}",
                ],
                "--mode": "interactive",
            }
        },
    )
    # 提示顺序：条件 debug → 具名 name → 可选 flag → ...args → y 确认
    r = runner.run("run", input="y\nAlice\n\n-a -b\ny")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout.strip().splitlines()[-1]) == [
        "--name=Alice",
        "-a",
        "-b",
        "--verbose",
    ]


def test_exec_array_interactive_prefills_from_cli(runner):
    runner.prepare_alias_json(
        "execipre",
        {
            "run": {
                "--cmd": [
                    1,
                    PY,
                    "-c",
                    "import json, sys; print(json.dumps(sys.argv[1:]))",
                    "--name={name}",
                    "@${...args}",
                ],
                "--mode": "interactive",
            }
        },
    )
    # name/Alice 从 CLI 预填，不再提示；只剩 ...args 提示与 y 确认
    r = runner.run("run", "name", "Alice", "--release", input="-q\ny")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout.strip().splitlines()[-1]) == [
        "--name=Alice",
        "--release",
        "-q",
    ]


def test_exec_array_interactive_spreads_args(runner):
    runner.prepare_alias_json(
        "execiargs",
        {
            "run": {
                "--cmd": [
                    1,
                    PY,
                    "-c",
                    "import json, sys; print(json.dumps(sys.argv[1:]))",
                    "@${args}",
                ],
                "--mode": "interactive",
            }
        },
    )
    r = runner.run("run", "a", "b c", input="\ny")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout.strip().splitlines()[-1]) == ["a", "b c"]


def test_exec_array_interactive_prompts_for_args(runner):
    runner.prepare_alias_json(
        "execiargs2",
        {
            "run": {
                "--cmd": [1, PY, "-c", "import json, sys; print(json.dumps(sys.argv[1:]))", "@${args}"],
                "--mode": "interactive",
            }
        },
    )
    r = runner.run("run", input="a b c\ny")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout.strip().splitlines()[-1]) == ["a", "b", "c"]


def test_exec_array_invalid_modes_are_reported_and_ignored(runner):
    runner.prepare_alias_json(
        "execcheck",
        {
            "bad": [4, "echo", "hi"],
            "empty": [1],
            "good": [1, PY, "-c", "print('good')"],
        },
    )
    r = runner.run("alias.check")
    assert r.returncode == 1
    assert "unsupported mode 4 (only 0, 1, 2 and 3 are supported)" in r.stdout
    assert "needs a program after mode 1" in r.stdout

    r = runner.run("good")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "good\n"


def test_exec_array_missing_program_reports_its_name(runner):
    runner.prepare_alias_json(
        "execmissing", {"run": [1, "byk-definitely-missing-program"]}
    )
    r = runner.run("run")
    assert r.returncode == 1
    assert "byk-definitely-missing-program" in r.stderr


@pytest.mark.skipif(os.name != "nt", reason="Windows 裸名查找只补 .exe")
def test_exec_array_missing_program_hints_cmd_extension_on_windows(runner):
    runner.prepare_alias_json(
        "execwin", {"run": [1, "byk-definitely-missing-shim"]}
    )
    r = runner.run("run")
    assert r.returncode == 1
    assert ".cmd" in r.stderr
    assert "shell" in r.stderr
