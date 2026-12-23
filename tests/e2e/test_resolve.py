"""E2E —— `byk -c resolve`：空格寻址，`--scope` 限定文件"""

import json


def test_resolve_merged_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-c", "resolve", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "work@r"
    assert payload["command"] == "echo built"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_resolve_refuses_a_conflicted_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "g.byk.json").write_text('{"hello": "echo alias"}', encoding="utf-8")
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")

    r = runner.run("-c", "resolve", "hello", cwd=str(work))
    assert r.returncode == 1
    assert "multiple files" in r.stderr

    scoped = runner.run("-c", "resolve", "--scope", "work@p", "hello", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr


def test_resolve_merged_nested_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "dev", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_the_legacy_dotted_file_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "work@r.dev.build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["source"] == "work@r"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_a_legacy_dotted_key_after_scope(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("-c", "resolve", "--scope", "work@r", "dev.build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["key"] == "dev.build"


def test_resolve_scoped_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("-c", "resolve", "--scope", "work@r", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "work@r"
    assert payload["command"] == "echo built"


def test_resolve_scoped_local_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    r = runner.run("-c", "resolve", "--scope", "work@p", "hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["command"] == "echo local"
    assert payload["source"] == "work@p"


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("-c", "resolve", "--scope", "work@r", "run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("-c", "resolve", "--scope", "work@r", "greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive", "--desc": "部署"}},
    )
    r = runner.run("-c", "resolve", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"--mode": "silent", "build": "echo built"})
    r = runner.run("-c", "resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    runner.prepare_alias_json("r", {"--private": True, "secret": "echo private"})
    r = runner.run("-c", "resolve", "--scope", "work@r", "secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_scope_bypasses_a_conflict(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "a.byk.json").write_text('{"build": "echo alias"}', encoding="utf-8")
    (work / "p.byk.json").write_text('{"build": "echo local"}', encoding="utf-8")

    scoped = runner.run("-c", "resolve", "--scope", "work@p", "build", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"

    # 合并空间里同名叶子冲突，API 不静默挑一份
    merged = runner.run("-c", "resolve", "build", cwd=str(work))
    assert merged.returncode == 1
    assert "multiple files" in merged.stderr


def test_resolve_anonymous_and_abbreviated_scopes(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    anon = runner.run("-c", "resolve", "--scope", "work@", "build", cwd=str(work))
    assert anon.returncode == 0, anon.stderr
    assert json.loads(anon.stdout)["command"] == "echo anon"

    runner.prepare_alias_json("r", {"build": "echo alias"})
    short = runner.run("-c", "resolve", "--scope", "w@r", "build")
    assert short.returncode == 0, short.stderr
    assert json.loads(short.stdout)["source"] == "work@r"


def test_resolve_group_is_not_executable(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("-c", "resolve", "--scope", "work@r", "dev")
    assert r.returncode == 1
    assert "Not an executable alias" in r.stderr


def test_resolve_missing_file(runner):
    r = runner.run("-c", "resolve", "--scope", "work@missing", "build")
    assert r.returncode == 1
    assert "Alias file not found" in r.stderr


def test_resolve_unloadable_file(runner):
    runner.prepare_alias_file("broken", "{not json")
    r = runner.run("-c", "resolve", "--scope", "work@broken", "build")
    assert r.returncode == 1
    assert "Alias file cannot be loaded" in r.stderr
    assert "invalid JSON" in r.stderr


def test_resolve_rejects_dash_prefixed_key(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("-c", "resolve", "--scope", "work@r", "--custom")
    assert r.returncode == 1
    assert "Unknown option" in r.stderr


def test_resolve_unknown_alias_fails(runner):
    r = runner.run("-c", "resolve", "nope")
    assert r.returncode == 1
    assert "Alias not found: nope" in r.stderr


def test_resolve_never_reaches_a_builtin(runner):
    # `resolve` 只查别名：即使名字是内置命令，也只按别名查找
    r = runner.run("-c", "resolve", "check")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr


def test_resolve_requires_key(runner):
    r = runner.run("-c", "resolve", "--scope", "work@p")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()


def test_resolve_requires_a_file_after_scope(runner):
    r = runner.run("-c", "resolve", "--scope")
    assert r.returncode == 1
    assert "missing <file> after --scope" in r.stderr


def test_resolve_without_args_is_the_help_page(runner):
    bare = runner.run("-c", "resolve")
    assert bare.returncode == 0, bare.stderr
    assert bare.stdout == runner.run("-c", "resolve", "-h").stdout
    assert "Usage: byk -c resolve [OPTIONS] <key> [args...]" in bare.stdout
    assert "--scope <file>" in bare.stdout

    extra = runner.run("-c", "resolve", "-h", "build")
    assert extra.returncode == 1
    assert "help takes no arguments" in extra.stderr


def test_resolve_rejects_unknown_options(runner):
    r = runner.run("-c", "resolve", "--bogus", "build")
    assert r.returncode == 1
    assert "Unknown option: --bogus" in r.stderr
    assert r.stdout == ""