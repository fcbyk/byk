"""E2E —— 内置命令 `-c curl` 薄封装"""

import os
import shlex

import pytest


def install_fake_curl(tmp_path, exit_code=0):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    args_path = tmp_path / "curl-args"
    lines = [
        "#!/bin/sh",
        f"printf '%s\\n' \"$@\" > {shlex.quote(str(args_path))}",
    ]
    if exit_code:
        lines.append(f"exit {exit_code}")
    script = bin_dir / "curl"
    script.write_text("\n".join(lines) + "\n", encoding="utf-8")
    script.chmod(0o755)
    env = {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}
    return env, args_path


def read_args(path):
    return path.read_text(encoding="utf-8").splitlines()


@pytest.mark.skipif(os.name == "nt", reason="假 curl 是 POSIX shell 脚本")
def test_byk_proxy_is_injected_before_user_arguments(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path)
    env["BYK_PROXY"] = "http://127.0.0.1:7890"

    result = runner.run("cli.command.curl", "-sSL", "https://example.com", env=env)

    assert result.returncode == 0, result.stderr
    assert read_args(args_path) == [
        "--proxy",
        "http://127.0.0.1:7890",
        "-sSL",
        "https://example.com",
    ]


@pytest.mark.skipif(os.name == "nt", reason="假 curl 是 POSIX shell 脚本")
def test_user_proxy_comes_last_and_wins(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path)
    env["BYK_PROXY"] = "http://127.0.0.1:7890"

    result = runner.run(
        "cli.command.curl", "-x", "http://127.0.0.1:9000", "https://example.com", env=env
    )

    assert result.returncode == 0, result.stderr
    args = read_args(args_path)
    assert args[:2] == ["--proxy", "http://127.0.0.1:7890"]
    assert args[2:] == ["-x", "http://127.0.0.1:9000", "https://example.com"]


@pytest.mark.skipif(os.name == "nt", reason="假 curl 是 POSIX shell 脚本")
def test_use_proxy_false_runs_curl_direct(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path)
    env["BYK_USE_PROXY"] = "false"
    env["BYK_PROXY"] = "http://127.0.0.1:7890"

    result = runner.run("cli.command.curl", "https://example.com", env=env)

    assert result.returncode == 0, result.stderr
    assert read_args(args_path) == ["--noproxy", "*", "https://example.com"]


@pytest.mark.skipif(os.name == "nt", reason="假 curl 是 POSIX shell 脚本")
def test_exit_code_passes_through(runner, tmp_path):
    env, _ = install_fake_curl(tmp_path, exit_code=7)

    result = runner.run("cli.command.curl", "https://example.com", env=env)

    assert result.returncode == 7


def test_missing_curl_is_reported(runner, tmp_path):
    empty_bin = tmp_path / "empty-bin"
    empty_bin.mkdir()

    result = runner.run("cli.command.curl", env={"PATH": str(empty_bin)})

    assert result.returncode == 1
    assert "Failed to run curl" in result.stderr


def test_curl_help_goes_to_curl_itself(runner):
    result = runner.run("cli.command.curl", "-h")

    assert result.returncode == 0, result.stderr
    assert "Usage: curl" in result.stdout
