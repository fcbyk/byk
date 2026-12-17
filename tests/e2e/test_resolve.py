"""E2E —— `byk -c resolve`：空格寻址，`--scope` 限定文件"""

import json


def test_resolve_merged_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-c", "resolve", "--json", "build")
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

    r = runner.run("-c", "resolve", "--json", "hello", cwd=str(work))
    assert r.returncode == 1
    assert "multiple files" in r.stderr

    scoped = runner.run("-c", "resolve", "--json", "--scope", "work@p", "hello", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr


def test_resolve_merged_nested_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "--json", "dev", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_the_legacy_dotted_file_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "--json", "alias@r.dev.build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_a_legacy_dotted_key_after_scope(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "dev.build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["key"] == "dev.build"


def test_resolve_scoped_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"


def test_resolve_scoped_local_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    r = runner.run("-c", "resolve", "--json", "--scope", "work@p", "hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["command"] == "echo local"
    assert payload["source"] == "work@p"


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"$cmd": "echo {env}", "$mode": "interactive", "$desc": "部署"}},
    )
    r = runner.run("-c", "resolve", "--json", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"$mode": "silent", "build": "echo built"})
    r = runner.run("-c", "resolve", "--json", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    runner.prepare_alias_json("r", {"$private": True, "secret": "echo private"})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_scope_bypasses_a_conflict(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo alias"})
    (tmp_path / "ops.byk.json").write_text(
        json.dumps({"build": "echo local"}), encoding="utf-8"
    )

    scoped = runner.run("-c", "resolve", "--json", "--scope", "work@ops", "build", cwd=str(tmp_path))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"

    # 合并空间里同名叶子冲突，API 不静默挑一份
    merged = runner.run("-c", "resolve", "--json", "build", cwd=str(tmp_path))
    assert merged.returncode == 1
    assert "multiple files" in merged.stderr


def test_resolve_anonymous_and_abbreviated_scopes(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    anon = runner.run("-c", "resolve", "--json", "--scope", "work@", "build", cwd=str(work))
    assert anon.returncode == 0, anon.stderr
    assert json.loads(anon.stdout)["command"] == "echo anon"

    runner.prepare_alias_json("r", {"build": "echo alias"})
    short = runner.run("-c", "resolve", "--json", "--scope", "a@r", "build")
    assert short.returncode == 0, short.stderr
    assert json.loads(short.stdout)["source"] == "alias@r"


def test_resolve_group_is_not_executable(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "dev")
    assert r.returncode == 1
    assert "Not an executable alias" in r.stderr


def test_resolve_missing_file(runner):
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@missing", "build")
    assert r.returncode == 1
    assert "Alias file not found" in r.stderr


def test_resolve_unloadable_file(runner):
    runner.prepare_alias_file("broken", "{not json")
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@broken", "build")
    assert r.returncode == 1
    assert "Alias file cannot be loaded" in r.stderr
    assert "invalid JSON" in r.stderr


def test_resolve_reserved_field(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("-c", "resolve", "--json", "--scope", "alias@r", "$custom")
    assert r.returncode == 1
    assert "reserved $ field" in r.stderr


def test_resolve_unknown_alias_fails(runner):
    r = runner.run("-c", "resolve", "--json", "nope")
    assert r.returncode == 1
    assert "Unrecognized command or alias: nope" in r.stderr


def test_resolve_never_reaches_a_builtin(runner):
    # 名字不再被内置命令占用：这里只是一个找不到的别名
    r = runner.run("-c", "resolve", "--json", "file", "alias@r", "init")
    assert r.returncode == 1
    assert "Unrecognized command or alias" in r.stderr


def test_resolve_requires_key(runner):
    r = runner.run("-c", "resolve", "--json")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()


def test_resolve_requires_a_file_after_scope(runner):
    r = runner.run("-c", "resolve", "--json", "--scope")
    assert r.returncode == 1
    assert "missing <file> after --scope" in r.stderr


def test_resolve_without_args_is_the_help_page(runner):
    bare = runner.run("-c", "resolve")
    assert bare.returncode == 0, bare.stderr
    assert bare.stdout == runner.run("-c", "resolve", "-h").stdout
    assert "Usage: byk -c resolve [OPTIONS] <key> [args...]" in bare.stdout
    assert "--scope <file>" in bare.stdout
    assert "--json" in bare.stdout

    extra = runner.run("-c", "resolve", "-h", "build")
    assert extra.returncode == 1
    assert "help takes no arguments" in extra.stderr


def test_resolve_rejects_unknown_options(runner):
    r = runner.run("-c", "resolve", "--bogus", "build")
    assert r.returncode == 1
    assert "Unknown option: --bogus" in r.stderr
    assert r.stdout == ""
