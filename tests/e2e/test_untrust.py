"""E2E —— --untrust：远程导入打标、强制交互/私有、.trust / .untrust、--trust 选项。"""

import json
import os
import re
import shlex


ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def plain(text):
    return ANSI.sub("", text)


def install_fake_curl(tmp_path, payload):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir(exist_ok=True)
    payload_path = tmp_path / "payload"
    payload_path.write_bytes(payload)
    script = bin_dir / "curl"
    script.write_text(f"#!/bin/sh\ncat {shlex.quote(str(payload_path))}\n", encoding="utf-8")
    script.chmod(0o755)
    return {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}


def test_remote_clone_marks_untrusted_and_overrides_source_value(runner, tmp_path):
    env = install_fake_curl(
        tmp_path, b'{"--untrust": false, "build": "echo hi"}'
    )

    result = runner.run(
        "alias@ops.clone", "https://example.com/tool.byk.json", env=env
    )

    assert result.returncode == 0, result.stderr
    assert read(runner.alias_dir / "ops.byk.json") == {
        "--untrust": True,
        "build": "echo hi",
    }


def test_remote_clone_trust_option_skips_the_mark(runner, tmp_path):
    env = install_fake_curl(
        tmp_path, b'{"--untrust": true, "build": "echo hi"}'
    )

    result = runner.run(
        "alias@ops.clone", "https://example.com/tool.byk.json", "--trust", env=env
    )

    assert result.returncode == 0, result.stderr
    assert read(runner.alias_dir / "ops.byk.json") == {"build": "echo hi"}


def test_local_clone_copies_mark_and_trust_clears_it(runner):
    runner.prepare_alias_json("src", {"--untrust": True, "run": "echo hi"})

    copied = runner.run("alias@ops.clone", "alias@src")
    assert copied.returncode == 0, copied.stderr
    assert read(runner.alias_dir / "ops.byk.json") == {
        "--untrust": True,
        "run": "echo hi",
    }

    cleared = runner.run("alias@ops2.clone", "alias@src", "--trust")
    assert cleared.returncode == 0, cleared.stderr
    assert read(runner.alias_dir / "ops2.byk.json") == {"run": "echo hi"}


def test_remote_merge_marks_target_unless_trust(runner, tmp_path):
    runner.prepare_alias_json("a", {"run": "echo a"})
    runner.prepare_alias_json("b", {"run": "echo b"})
    env = install_fake_curl(tmp_path, b'{"new": "echo new"}')

    merged = runner.run(
        "alias@a.merge", "https://example.com/tool.byk.json", env=env
    )
    assert merged.returncode == 0, merged.stderr
    assert read(runner.alias_dir / "a.byk.json") == {
        "run": "echo a",
        "new": "echo new",
        "--untrust": True,
    }

    trusted = runner.run(
        "alias@b.merge",
        "https://example.com/tool.byk.json",
        "--trust",
        env=env,
    )
    assert trusted.returncode == 0, trusted.stderr
    assert read(runner.alias_dir / "b.byk.json") == {
        "run": "echo b",
        "new": "echo new",
    }


def test_local_merge_from_untrusted_source_taints_target(runner, tmp_path):
    runner.prepare_alias_json("trusted", {"run": "echo trusted"})
    runner.prepare_alias_json("clean", {"run": "echo clean"})
    source = tmp_path / "src.byk.json"
    source.write_text(
        json.dumps({"--untrust": True, "new": "echo new"}), encoding="utf-8"
    )

    merged = runner.run("alias@trusted.merge", str(source))
    assert merged.returncode == 0, merged.stderr
    assert read(runner.alias_dir / "trusted.byk.json")["--untrust"] is True

    trusted = runner.run("alias@clean.merge", str(source), "--trust")
    assert trusted.returncode == 0, trusted.stderr
    assert "--untrust" not in read(runner.alias_dir / "clean.byk.json")


def test_untrusted_file_is_forced_private_even_with_private_false(runner, tmp_path):
    runner.prepare_alias_json(
        "hello",
        {
            "--untrust": True,
            "--private": False,
            "run": "echo run",
            "group": {"--private": False, "nested": "echo nested"},
        },
    )

    merged = runner.run("run", cwd=str(tmp_path))
    assert merged.returncode == 1
    assert "Alias not found: run" in merged.stderr
    nested = runner.run("group", "nested", cwd=str(tmp_path))
    assert nested.returncode == 1

    completion = runner.run(".completion", "candidates", "", cwd=str(tmp_path))
    assert completion.returncode == 0, completion.stderr
    assert completion.stdout.splitlines() == []

    preview = runner.run(".preview", "run", cwd=str(tmp_path))
    assert preview.returncode == 0, preview.stderr
    assert json.loads(preview.stdout) == "Alias not found: run"


def test_untrusted_preview_withholds_executable_fields(runner):
    runner.prepare_alias_json(
        "hello",
        {"--untrust": True, "--mode": "silent", "run": "echo hi"},
    )

    result = runner.run(".preview", "alias@hello", "run")

    assert result.returncode == 0, result.stderr
    payload = json.loads(result.stdout)
    assert payload["untrusted"] is True
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert "command" not in payload
    assert "argv" not in payload
    assert "sequence" not in payload

    runner.prepare_alias_json("ok", {"run": "echo ok"})
    ok = runner.run(".preview", "alias@ok", "run")
    assert json.loads(ok.stdout)["untrusted"] is False
    assert json.loads(ok.stdout)["command"] == "echo ok"


def test_untrusted_alias_requires_a_real_terminal(runner):
    marker = runner.home / "ran.txt"
    runner.prepare_alias_json(
        "hello",
        {"--untrust": True, "--mode": "silent", "run": f"echo ran > {marker}"},
    )

    non_tty = runner.run("alias@hello", "run")
    assert non_tty.returncode == 1
    assert "requires a terminal" in non_tty.stderr
    assert "alias@hello.trust" in non_tty.stderr
    assert not marker.exists()

    # 管道喂 y 也不能通过：stdin 不是终端
    piped = runner.run("alias@hello", "run", input="y\n", tty_stderr=True)
    assert piped.returncode == 1
    assert "requires a terminal" in piped.stderr
    assert not marker.exists()


def test_untrusted_alias_confirms_with_yes(runner):
    marker = runner.home / "ran.txt"
    runner.prepare_alias_json(
        "hello",
        {"--untrust": True, "--mode": "silent", "run": f"echo ran > {marker}"},
    )

    result = runner.run_in_terminal(
        "alias@hello", "run", keys=b"y", wait_for=b"[y/n]"
    )

    assert result.returncode == 0, result.stderr
    assert "untrusted" in result.stderr.lower()
    assert "Current alias file is untrusted" in plain(result.stderr)
    assert marker.exists()


def test_untrusted_alias_declining_cancels_with_failure(runner):
    marker = runner.home / "ran.txt"
    runner.prepare_alias_json(
        "hello",
        {"--untrust": True, "run": f"echo ran > {marker}"},
    )

    result = runner.run_in_terminal(
        "alias@hello", "run", keys=b"n", wait_for=b"[y/n]"
    )

    assert result.returncode == 1
    assert "Cancelled" in result.stderr
    assert not marker.exists()


def test_untrusted_aliases_are_forced_interactive_per_definition_mode(runner):
    marker = runner.home / "ran.txt"
    runner.prepare_alias_json(
        "hello",
        {
            "--untrust": True,
            "silent": {"--cmd": f"echo s > {marker}", "--mode": "silent"},
            "normal": {"--cmd": f"echo n > {marker}", "--mode": "normal"},
        },
    )

    for key in ("silent", "normal"):
        result = runner.run_in_terminal(
            "alias@hello", key, keys=b"y", wait_for=b"[y/n]"
        )
        assert result.returncode == 0, (key, result.stderr)
        assert "untrusted" in result.stderr.lower(), (key, result.stderr)
        assert marker.exists(), (key, result.stderr)


def test_untrusted_sequence_confirms_each_step_with_yes(runner):
    marker = runner.home / "seq.txt"
    runner.prepare_alias_json(
        "hello",
        {
            "--untrust": True,
            "seq": [3, "one", "two"],
            "one": f"echo one >> {marker}",
            "two": f"echo two >> {marker}",
        },
    )

    result = runner.run_in_terminal(
        "alias@hello", "seq", keys=b"yyy", wait_for=b"[y/n]"
    )

    assert result.returncode == 0, result.stderr
    # 顶层与每个子步骤都照交互模式各确认一次
    assert plain(result.stderr).count("[y/n]") == 3, result.stderr
    assert marker.read_text(encoding="utf-8").splitlines() == ["one", "two"]
    # 每次执行别名都有不可信提示
    assert plain(result.stderr).count("Current alias file is untrusted") == 3


def test_trust_method_requires_confirmation_and_clears_mark(runner):
    path = runner.prepare_alias_json(
        "hello",
        {"--untrust": True, "--mode": "silent", "run": "echo RAN"},
    )

    refused = runner.run("alias@hello.trust")
    assert refused.returncode == 1
    assert "--yes" in refused.stderr
    assert read(path)["--untrust"] is True

    confirmed = runner.run_in_terminal("alias@hello.trust", keys=b"nope\r")
    assert confirmed.returncode == 0
    assert "Confirmation does not match" in confirmed.stderr
    assert read(path)["--untrust"] is True

    trusted = runner.run_in_terminal("alias@hello.trust", keys=b"hello\r")
    assert trusted.returncode == 0, trusted.stderr
    assert "Trusted" in trusted.stderr
    assert "Type hello:" in plain(trusted.stderr)
    assert read(path) == {"--mode": "silent", "run": "echo RAN"}

    # 信任后原 mode 生效，也重新进入合并空间
    run = runner.run("alias@hello", "run")
    assert run.returncode == 0, run.stderr
    assert run.stdout.strip() == "RAN"
    merged = runner.run("run")
    assert merged.returncode == 0, merged.stderr
    assert merged.stdout.strip() == "RAN"

    again = runner.run("alias@hello.trust", "--yes")
    assert again.returncode == 0
    assert "Already trusted" in again.stderr


def test_untrust_method_marks_file_and_is_idempotent(runner):
    path = runner.prepare_alias_json("hello", {"run": "echo run"})

    first = runner.run("alias@hello.untrust")
    assert first.returncode == 0, first.stderr
    assert "Marked" in first.stderr
    assert read(path)["--untrust"] is True

    second = runner.run("alias@hello.untrust")
    assert second.returncode == 0
    assert "Already untrusted" in second.stderr

    run = runner.run("alias@hello", "run")
    assert run.returncode == 1
    assert "requires a terminal" in run.stderr


def test_trust_edit_is_blocked_by_hash_lock_until_rebuilt(runner, tmp_path):
    runner.prepare_alias_json("ops", {"--untrust": True, "run": "echo hi"})
    locked = runner.run(".hash", "lock")
    assert locked.returncode == 0, locked.stderr

    trusted = runner.run("alias@ops.trust", "--yes")
    assert trusted.returncode == 0, trusted.stderr
    assert read(runner.alias_dir / "ops.byk.json") == {"run": "echo hi"}

    blocked = runner.run("alias@ops", "run")
    assert blocked.returncode == 1
    assert "hash mismatch" in blocked.stderr.lower() or "changed" in blocked.stderr.lower()

    rebuilt = runner.run(".hash", "lock", "--new", "--yes")
    assert rebuilt.returncode == 0, rebuilt.stderr
    run = runner.run("alias@ops", "run")
    assert run.returncode == 0, run.stderr
    assert run.stdout.strip() == "hi"


def test_check_reports_invalid_and_nested_untrust(runner, tmp_path):
    (tmp_path / "bad.byk.json").write_text(
        '{"--untrust": "yes", "run": "echo bad"}', encoding="utf-8"
    )
    (tmp_path / "nested.byk.json").write_text(
        '{"group": {"--untrust": true, "run": "echo nested"}}', encoding="utf-8"
    )

    result = runner.run(".check", cwd=str(tmp_path))

    assert "--untrust must be a boolean" in result.stdout
    assert "--untrust only takes effect at the file root" in result.stdout
    assert runner.run("run", cwd=str(tmp_path)).returncode == 0
