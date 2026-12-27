"""E2E —— `alias.resolve`（主语法解析）与 `alias.legacyResolve`（旧式点号文件 key）"""

import json


def test_resolve_merged_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("alias.resolve", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_resolve_conflicted_key_returns_failure_json(runner, tmp_path):
    runner.prepare_alias_file("g", '{"hello": "echo alias"}')
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")

    r = runner.run("alias.resolve", "hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    message = json.loads(r.stdout)
    assert "multiple files" in message

    scoped = runner.run("alias.legacyResolve", "work@p.hello", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"


def test_resolve_merged_nested_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("alias.resolve", "dev", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["command"] == "echo nested"


def test_resolve_accepts_the_legacy_dotted_file_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("alias.legacyResolve", "alias@r.dev.build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo nested"


def test_resolve_does_not_accept_legacy_scope_option(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("alias.resolve", "--scope", "alias@r", "dev.build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == "not an alias"


def test_resolve_scoped_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("alias.legacyResolve", "alias@r.build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"


def test_resolve_scoped_local_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    r = runner.run("alias.legacyResolve", "work@p.hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["command"] == "echo local"
    assert payload["source"] == "work@p"


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("alias.legacyResolve", "alias@r.run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("alias.legacyResolve", "alias@r.greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive", "--desc": "部署"}},
    )
    r = runner.run("alias.resolve", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"--mode": "silent", "build": "echo built"})
    r = runner.run("alias.resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    runner.prepare_alias_json("r", {"--private": True, "secret": "echo private"})
    r = runner.run("alias.legacyResolve", "alias@r.secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_scope_bypasses_a_conflict(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo alias"})
    (tmp_path / "ops.byk.json").write_text(
        json.dumps({"build": "echo local"}), encoding="utf-8"
    )

    scoped = runner.run("alias.legacyResolve", "work@ops.build", cwd=str(tmp_path))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"

    # 合并空间里同名叶子冲突，API 不静默挑一份
    merged = runner.run("alias.resolve", "build", cwd=str(tmp_path))
    assert merged.returncode == 0, merged.stderr
    assert "multiple files" in json.loads(merged.stdout)


def test_resolve_abbreviated_scopes(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    local = runner.run("alias.legacyResolve", "work@p.hello", cwd=str(work))
    assert local.returncode == 0, local.stderr
    assert json.loads(local.stdout)["command"] == "echo local"

    runner.prepare_alias_json("r", {"build": "echo alias"})
    short = runner.run("alias.legacyResolve", "a@r.build")
    assert short.returncode == 0, short.stderr
    assert json.loads(short.stdout)["source"] == "alias@r"


def test_resolve_group_is_not_executable(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("alias.legacyResolve", "alias@r.dev")
    assert r.returncode == 0, r.stderr
    assert "Not an executable alias" in json.loads(r.stdout)


def test_resolve_missing_file(runner):
    r = runner.run("alias.legacyResolve", "alias@missing.build")
    assert r.returncode == 0, r.stderr
    assert "Alias file not found" in json.loads(r.stdout)


def test_resolve_unloadable_file(runner):
    runner.prepare_alias_file("broken", "{not json")
    r = runner.run("alias.legacyResolve", "alias@broken.build")
    assert r.returncode == 0, r.stderr
    message = json.loads(r.stdout)
    assert "Alias file cannot be loaded" in message
    assert "invalid JSON" in message


def test_resolve_treats_dash_prefixed_words_as_not_an_alias(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("alias.resolve", "--bogus", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == "not an alias"


def test_resolve_unknown_alias_returns_failure_json(runner):
    r = runner.run("alias.resolve", "nope")
    assert r.returncode == 0, r.stderr
    assert "Alias not found: nope" in json.loads(r.stdout)


def test_resolve_never_reaches_a_builtin(runner):
    # 名字不再被内置命令占用：这里只是一个找不到的别名
    r = runner.run("alias.resolve", "file", "alias@r", "init")
    assert r.returncode == 0, r.stderr
    assert "Alias not found" in json.loads(r.stdout)


def test_resolve_requires_key(runner):
    r = runner.run("alias.legacyResolve")
    assert r.returncode == 1
    assert "missing <key>" in r.stderr


def test_resolve_legacy_rejects_bad_scope(runner):
    r = runner.run("alias.legacyResolve", "dev.build")
    assert r.returncode == 1
    assert "invalid scope: dev (expected DOMAIN@NAME)" in r.stderr


def test_resolve_without_args_is_not_an_alias(runner):
    bare = runner.run("alias.resolve")
    assert bare.returncode == 0, bare.stderr
    assert json.loads(bare.stdout) == "not an alias"
    assert bare.stdout == runner.run("alias.resolve", "-h").stdout


def test_resolve_rejects_unknown_options(runner):
    r = runner.run("alias.resolve", "--bogus", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == "not an alias"
    assert r.stderr == ""
