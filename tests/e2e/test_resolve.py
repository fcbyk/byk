"""E2E —— `alias.resolve`：解析单个别名文件里的别名，不执行"""

import json
from pathlib import Path


def test_resolve_requires_a_path(runner):
    r = runner.run("alias.resolve")
    assert r.returncode == 1
    assert "alias.resolve is missing required parameters: path" in r.stderr


def test_resolve_key_in_a_file(runner):
    path = runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("alias.resolve", str(path), "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "~/.byk/alias/r.byk.json"
    assert payload["sourcePath"] == str(path)
    assert payload["command"] == "echo built"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_resolve_nested_key(runner):
    path = runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("alias.resolve", str(path), "dev", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_suffixless_tilde_and_directory_paths(runner, tmp_path):
    path = runner.prepare_alias_json("r", {"build": "echo built"})

    suffixless = runner.run("alias.resolve", "~/.byk/alias/r", "build")
    assert suffixless.returncode == 0, suffixless.stderr
    assert json.loads(suffixless.stdout)["command"] == "echo built"

    (tmp_path / ".byk.json").write_text('{"anon": "echo anon"}', encoding="utf-8")
    anon = runner.run("alias.resolve", str(tmp_path), "anon")
    assert anon.returncode == 0, anon.stderr
    payload = json.loads(anon.stdout)
    assert payload["key"] == "anon"
    assert payload["source"] == str(tmp_path.resolve() / ".byk.json")

    relative = runner.run(
        "alias.resolve", "r.byk.json", "build", cwd=str(runner.byk_dir / "alias")
    )
    assert relative.returncode == 0, relative.stderr
    assert str(Path(json.loads(relative.stdout)["sourcePath"]).resolve()) == str(
        path.resolve()
    )


def test_resolve_missing_file_is_a_command_error(runner):
    missing = runner.byk_dir / "alias" / "nope.byk.json"
    r = runner.run("alias.resolve", str(missing), "build")
    assert r.returncode == 1
    assert "alias file not found" in r.stderr
    assert r.stdout == ""


def test_resolve_unloadable_file_returns_failure_json(runner):
    path = runner.prepare_alias_file("broken", "{not json")
    r = runner.run("alias.resolve", str(path), "build")
    assert r.returncode == 0, r.stderr
    message = json.loads(r.stdout)
    assert "Alias file cannot be loaded" in message
    assert "invalid JSON" in message


def test_resolve_non_alias_file_returns_failure_json(runner, tmp_path):
    notes = tmp_path / "notes.txt"
    notes.write_text('{"build": "echo hi"}', encoding="utf-8")
    r = runner.run("alias.resolve", str(notes), "build")
    assert r.returncode == 0, r.stderr
    assert "not an alias file" in json.loads(r.stdout)


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    path = runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("alias.resolve", str(path), "run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    path = runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("alias.resolve", str(path), "greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    path = runner.prepare_alias_json(
        "r",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive", "--desc": "部署"}},
    )
    r = runner.run("alias.resolve", str(path), "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    path = runner.prepare_alias_json("r", {"--mode": "silent", "build": "echo built"})
    r = runner.run("alias.resolve", str(path), "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    path = runner.prepare_alias_json(
        "r", {"--private": True, "secret": "echo private"}
    )
    r = runner.run("alias.resolve", str(path), "secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_group_is_not_executable(runner):
    path = runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("alias.resolve", str(path), "dev")
    assert r.returncode == 0, r.stderr
    message = json.loads(r.stdout)
    assert "Not an executable alias" in message
    assert "alias.run" in message


def test_resolve_unknown_alias_returns_failure_json(runner):
    path = runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("alias.resolve", str(path), "nope")
    assert r.returncode == 0, r.stderr
    message = json.loads(r.stdout)
    assert "Alias not found in ~/.byk/alias/r.byk.json: nope" in message


def test_resolve_does_not_resolve_the_merged_space(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("alias.resolve", "build")
    assert r.returncode == 1
    assert "alias file not found" in r.stderr


def test_resolve_key_from_another_file_is_not_visible(runner):
    first = runner.prepare_alias_json("first", {"other": "echo other"})
    runner.prepare_alias_json("second", {"build": "echo built"})
    r = runner.run("alias.resolve", str(first), "build")
    assert r.returncode == 0, r.stderr
    assert "Alias not found" in json.loads(r.stdout)


def test_legacy_resolve_is_gone(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("alias.legacyResolve", "alias@r.build")
    assert r.returncode == 1
    assert "Unknown property: legacyResolve" in r.stderr
