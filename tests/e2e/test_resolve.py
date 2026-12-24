"""E2E —— `byk --only-resolve`：空格寻址，`--scope` 限定文件"""

import json


def test_resolve_merged_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("--only-resolve", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "r"
    assert payload["command"] == "echo built"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_resolve_refuses_a_conflicted_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "g.byk.json").write_text('{"hello": "echo alias"}', encoding="utf-8")
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")

    r = runner.run("--only-resolve", "hello", cwd=str(work))
    assert r.returncode == 1
    assert "multiple files" in r.stderr

    scoped = runner.run("--only-resolve", "--scope", "p", "hello", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr


def test_resolve_merged_nested_key(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("--only-resolve", "dev", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["command"] == "echo nested"


def test_resolve_no_longer_splits_dotted_keys(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo nested"}})
    r = runner.run("--only-resolve", "dev.build")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr

    scoped = runner.run("--only-resolve", "--scope", "r", "dev.build")
    assert scoped.returncode == 1
    assert "Alias not found in r: dev.build" in scoped.stderr


def test_resolve_scoped_key(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("--only-resolve", "--scope", "r", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "r"
    assert payload["command"] == "echo built"


def test_resolve_scoped_local_key(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")
    r = runner.run("--only-resolve", "--scope", "p", "hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["command"] == "echo local"
    assert payload["source"] == "p"


def test_resolve_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run("--only-resolve", "--scope", "r", "run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "resolve 不应执行命令"


def test_resolve_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run("--only-resolve", "--scope", "r", "greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_resolve_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive", "--desc": "部署"}},
    )
    r = runner.run("--only-resolve", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_resolve_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"--mode": "silent", "build": "echo built"})
    r = runner.run("--only-resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_resolve_private_alias(runner):
    runner.prepare_alias_json("r", {"--private": True, "secret": "echo private"})
    r = runner.run("--only-resolve", "--scope", "r", "secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_resolve_scope_bypasses_a_conflict(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / "a.byk.json").write_text('{"build": "echo alias"}', encoding="utf-8")
    (work / "p.byk.json").write_text('{"build": "echo local"}', encoding="utf-8")

    scoped = runner.run("--only-resolve", "--scope", "p", "build", cwd=str(work))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"

    # 合并空间里同名叶子冲突，API 不静默挑一份
    merged = runner.run("--only-resolve", "build", cwd=str(work))
    assert merged.returncode == 1
    assert "multiple files" in merged.stderr


def test_resolve_anonymous_and_named_scopes(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    anon = runner.run("--only-resolve", "--scope", ".", "build", cwd=str(work))
    assert anon.returncode == 0, anon.stderr
    assert json.loads(anon.stdout)["command"] == "echo anon"
    assert json.loads(anon.stdout)["source"] == "."

    runner.prepare_alias_json("r", {"build": "echo alias"})
    named = runner.run("--only-resolve", "--scope", "r", "build")
    assert named.returncode == 0, named.stderr
    assert json.loads(named.stdout)["source"] == "r"

    legacy = runner.run("--only-resolve", "--scope", "work@r", "build")
    assert legacy.returncode == 1
    assert "Invalid scope" in legacy.stderr


def test_resolve_group_is_not_executable(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo b"}})
    r = runner.run("--only-resolve", "--scope", "r", "dev")
    assert r.returncode == 1
    assert "Not an executable alias" in r.stderr


def test_resolve_missing_file(runner):
    r = runner.run("--only-resolve", "--scope", "missing", "build")
    assert r.returncode == 1
    assert "Alias file not found" in r.stderr


def test_resolve_unloadable_file(runner):
    runner.prepare_alias_file("broken", "{not json")
    r = runner.run("--only-resolve", "--scope", "broken", "build")
    assert r.returncode == 1
    assert "Alias file cannot be loaded" in r.stderr
    assert "invalid JSON" in r.stderr


def test_resolve_rejects_dash_prefixed_key(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run("--only-resolve", "--scope", "r", "--custom")
    assert r.returncode == 1
    assert "Unknown option" in r.stderr


def test_resolve_unknown_alias_fails(runner):
    r = runner.run("--only-resolve", "nope")
    assert r.returncode == 1
    assert "Alias not found: nope" in r.stderr


def test_resolve_never_reaches_a_builtin(runner):
    # `resolve` 只查别名：即使名字是内置命令，也只按别名查找
    r = runner.run("--only-resolve", "check")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr


def test_resolve_requires_key(runner):
    r = runner.run("--only-resolve", "--scope", "p")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()


def test_only_resolve_requires_a_key(runner):
    r = runner.run("--only-resolve")
    assert r.returncode == 1
    assert "missing <key>" in r.stderr
    assert r.stdout == ""


def test_only_resolve_requires_a_file_after_scope(runner):
    r = runner.run("--only-resolve", "--scope")
    assert r.returncode == 1
    assert "missing <TAP | PATH> after --scope" in r.stderr


def test_only_resolve_is_no_longer_a_builtin(runner):
    r = runner.run("-c", "resolve", "build")
    assert r.returncode == 1
    assert "Unknown builtin: resolve" in r.stderr


def test_only_resolve_is_listed_in_the_help_page(runner):
    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "--only-resolve" in r.stdout
    assert "resolved JSON" in r.stdout


def test_only_resolve_rejects_unknown_options(runner):
    r = runner.run("--only-resolve", "--bogus", "build")
    assert r.returncode == 1
    assert "Unknown option: --bogus" in r.stderr
    assert r.stdout == ""


def test_only_resolve_and_command_option_are_mutually_exclusive(runner):
    for args in (("--only-resolve", "-c", "check"), ("-c", "--only-resolve", "check")):
        r = runner.run(*args)
        assert r.returncode == 1
        assert "--only-resolve and -c cannot be combined" in r.stderr


def test_scope_can_come_before_only_resolve(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run("--scope", "r", "--only-resolve", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["command"] == "echo built"


def test_scope_before_only_resolve_still_supports_double_dash(runner):
    runner.prepare_alias_json("r", {"-deploy": "echo deploy"})
    r = runner.run("--scope", "r", "--only-resolve", "--", "-deploy")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo deploy"


def test_only_resolve_double_dash_addresses_dash_prefixed_key(runner):
    runner.prepare_alias_json("r", {"-deploy": "echo deploy"})
    r = runner.run("--only-resolve", "--", "-deploy")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo deploy"
