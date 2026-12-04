"""E2E —— `byk - api resolve`：一个 key，合并空间与文件作用域共用"""

import json


def test_resolve_merged_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-", "api", "resolve", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_resolve_refuses_a_conflicted_key(runner, tmp_path):
    runner.prepare_alias_file("g", '{"hello": "echo alias"}')
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")

    r = runner.run("-", "api", "resolve", "hello", cwd=str(work))
    assert r.returncode == 1
    assert "alias not found" in r.stderr

    exact = runner.run("-", "api", "resolve", "work@p.hello", cwd=str(work))
    assert exact.returncode == 0, exact.stderr


def test_resolve_merged_nested_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-", "api", "resolve", "dev.build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo nested"


def test_resolve_exact_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-", "api", "resolve", "alias@r.build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "alias@r.build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"


def test_resolve_exact_local_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    r = runner.run("-", "api", "resolve", "work@p.hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["command"] == "echo local"
    assert payload["source"] == "work@p"


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("-", "api", "resolve", "alias@r.run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("-", "api", "resolve", "alias@r.greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"$cmd": "echo {env}", "$mode": "interactive", "$desc": "部署"}},
    )
    r = runner.run("-", "api", "resolve", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"$mode": "silent", "build": "echo built"})
    r = runner.run("-", "api", "resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    runner.prepare_alias_json("r", {"$private": True, "secret": "echo private"})
    r = runner.run("-", "api", "resolve", "alias@r.secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_exact_file_bypasses_a_conflict(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo alias"})
    (tmp_path / "ops.byk.json").write_text(
        json.dumps({"build": "echo local"}), encoding="utf-8"
    )

    exact = runner.run("-", "api", "resolve", "work@ops.build", cwd=str(tmp_path))
    assert exact.returncode == 0, exact.stderr
    assert json.loads(exact.stdout)["command"] == "echo local"

    # 合并空间里同名叶子冲突，API 不静默挑一份
    merged = runner.run("-", "api", "resolve", "build", cwd=str(tmp_path))
    assert merged.returncode == 1
    assert "alias not found" in merged.stderr


def test_resolve_anonymous_and_abbreviated_keys(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    anon = runner.run("-", "api", "resolve", "work@.build", cwd=str(work))
    assert anon.returncode == 0, anon.stderr
    assert json.loads(anon.stdout)["command"] == "echo anon"

    runner.prepare_alias_json("r", {"build": "echo alias"})
    short = runner.run("-", "api", "resolve", "a@r.build")
    assert short.returncode == 0, short.stderr
    payload = json.loads(short.stdout)
    assert payload["key"] == "a@r.build"
    assert payload["source"] == "alias@r"


def test_resolve_exact_group_is_not_executable(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("-", "api", "resolve", "alias@r.dev")
    assert r.returncode == 1
    assert "alias not found" in r.stderr


def test_resolve_missing_file(runner):
    r = runner.run("-", "api", "resolve", "alias@missing.build")
    assert r.returncode == 1
    assert "alias file not found" in r.stderr


def test_resolve_unloadable_file(runner):
    runner.prepare_alias_file("broken", "{not json")
    r = runner.run("-", "api", "resolve", "alias@broken.build")
    assert r.returncode == 1
    assert "alias file cannot be loaded" in r.stderr
    assert "invalid JSON" in r.stderr


def test_resolve_reserved_field(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("-", "api", "resolve", "alias@r.$custom")
    assert r.returncode == 1
    assert "reserved $ field" in r.stderr


def test_resolve_unknown_alias_fails(runner):
    r = runner.run("-", "api", "resolve", "nope")
    assert r.returncode == 1
    assert "alias not found: nope" in r.stderr


def test_resolve_rejects_file_command(runner):
    r = runner.run("-", "api", "resolve", "alias@r", "init")
    assert r.returncode == 1
    assert "file command" in r.stderr


def test_resolve_requires_key(runner):
    r = runner.run("-", "api", "resolve")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()
