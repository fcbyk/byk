"""E2E —— `byk .preview`：按 byk <args> 解析会执行什么，但不执行"""

import json


def test_preview_prints_not_an_alias_for_non_alias_routes(runner):
    for args in ([], ["-h"], ["-V"], ["--bogus"], [".check"], [".help"], ["alias@r.set"], ["--"]):
        r = runner.run(".preview", *args)
        assert r.returncode == 0, (args, r.stderr)
        assert r.stderr == ""
        assert json.loads(r.stdout) == "not an alias", args


def test_preview_hits_a_merged_alias_with_arguments(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo {env}"}})
    r = runner.run(".preview", "dev", "build", "env", "prod")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo prod"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_preview_scoped_alias_hit(runner):
    runner.prepare_alias_json("r", {"build": "echo built"})
    r = runner.run(".preview", "alias@r", "build")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "build"
    assert payload["source"] == "alias@r"
    assert payload["command"] == "echo built"


def test_preview_anonymous_and_abbreviated_scopes(runner, tmp_path):
    work = tmp_path / "proj"
    work.mkdir()
    (work / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    anon = runner.run(".preview", "work@", "build", cwd=str(work))
    assert anon.returncode == 0, anon.stderr
    assert json.loads(anon.stdout)["command"] == "echo anon"

    runner.prepare_alias_json("r", {"build": "echo alias"})
    short = runner.run(".preview", "a@r", "build")
    assert short.returncode == 0, short.stderr
    assert json.loads(short.stdout)["source"] == "alias@r"


def test_preview_does_not_execute(runner):
    marker = runner.home / "marker.txt"
    runner.prepare_alias_json("r", {"run": f"echo ran > {marker}"})
    r = runner.run(".preview", "alias@r", "run")
    assert r.returncode == 0, r.stderr
    assert "ran" in json.loads(r.stdout)["command"]
    assert not marker.exists(), "preview 不应执行命令"


def test_preview_placeholder_with_args(runner):
    runner.prepare_alias_json("r", {"greet": "echo {name}"})
    r = runner.run(".preview", "alias@r", "greet", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo Alice"


def test_preview_interactive_returns_template(runner):
    runner.prepare_alias_json(
        "r",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive", "--desc": "部署"}},
    )
    r = runner.run(".preview", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"
    assert payload["description"] == "部署"


def test_preview_reports_mode_inherited(runner):
    runner.prepare_alias_json("r", {"--mode": "silent", "build": "echo built"})
    r = runner.run(".preview", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["mode"] == "silent"


def test_preview_private_alias(runner):
    runner.prepare_alias_json("r", {"--private": True, "secret": "echo private"})
    r = runner.run(".preview", "alias@r", "secret")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "echo private"


def test_preview_conflict_is_a_json_string(runner, tmp_path):
    runner.prepare_alias_json("g", '{"hello": "echo alias"}')
    (tmp_path / "p.byk.json").write_text('{"hello": "echo local"}', encoding="utf-8")

    merged = runner.run(".preview", "hello", cwd=str(tmp_path))
    assert merged.returncode == 0, merged.stderr
    assert "multiple files" in json.loads(merged.stdout)

    scoped = runner.run(".preview", "work@p", "hello", cwd=str(tmp_path))
    assert scoped.returncode == 0, scoped.stderr
    assert json.loads(scoped.stdout)["command"] == "echo local"


def test_preview_miss_and_group_are_json_strings(runner):
    runner.prepare_alias_json("r", {"dev": {"build": "echo hi"}})

    miss = runner.run(".preview", "nope")
    assert miss.returncode == 0, miss.stderr
    assert "Alias not found: nope" in json.loads(miss.stdout)

    group = runner.run(".preview", "dev")
    assert group.returncode == 0, group.stderr
    assert json.loads(group.stdout) == "Not an executable alias (group): dev"

    scoped_group = runner.run(".preview", "alias@r", "dev")
    assert scoped_group.returncode == 0, scoped_group.stderr
    assert json.loads(scoped_group.stdout) == "Not an executable alias (group): dev"


def test_preview_missing_and_unloadable_file_are_json_strings(runner):
    missing = runner.run(".preview", "alias@missing", "build")
    assert missing.returncode == 0, missing.stderr
    assert "Alias file not found: alias@missing" in json.loads(missing.stdout)

    runner.prepare_alias_file("broken", "{not json")
    broken = runner.run(".preview", "alias@broken", "build")
    assert broken.returncode == 0, broken.stderr
    message = json.loads(broken.stdout)
    assert "Alias file cannot be loaded: alias@broken" in message
    assert "invalid JSON" in message


def test_preview_bad_addresses_are_json_strings(runner):
    unknown = runner.run(".preview", "nope@r", "build")
    assert unknown.returncode == 0, unknown.stderr
    assert "Unknown domain: nope" in json.loads(unknown.stdout)

    malformed = runner.run(".preview", "@ops", "build")
    assert malformed.returncode == 0, malformed.stderr
    assert "Invalid file address" in json.loads(malformed.stdout)


def test_preview_dash_prefixed_alias_needs_the_terminator(runner):
    runner.prepare_alias_json("r", {"-deploy": "echo deploy"})

    without = runner.run(".preview", "-deploy")
    assert without.returncode == 0, without.stderr
    assert json.loads(without.stdout) == "not an alias"

    with_terminator = runner.run(".preview", "--", "-deploy")
    assert with_terminator.returncode == 0, with_terminator.stderr
    assert json.loads(with_terminator.stdout)["command"] == "echo deploy"


def test_preview_never_reaches_a_builtin(runner):
    # 名字不再被内置命令占用：这里只是一个找不到的别名
    r = runner.run(".preview", "file", "alias@r", "init")
    assert r.returncode == 0, r.stderr
    assert "Alias not found" in json.loads(r.stdout)


def test_preview_file_method_is_not_an_alias(runner):
    runner.prepare_alias_json("r", {"build": "echo b"})
    r = runner.run(".preview", "alias@r.set")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == "not an alias"


def test_preview_is_blocked_by_a_broken_lock(runner):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    locked = runner.run(".hash", "lock")
    assert locked.returncode == 0, locked.stderr
    (runner.byk_dir / "alias" / "ops.byk.json").write_text(
        '{"build": "echo changed"}', encoding="utf-8"
    )

    r = runner.run(".preview", "build")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr

    scoped = runner.run(".preview", "alias@ops", "build")
    assert scoped.returncode == 1
    assert scoped.stdout == ""
    assert "Alias execution blocked: alias: ops.byk.json failed the integrity check" in scoped.stderr


def test_preview_help_lives_in_the_help_topic_list(runner):
    r = runner.run(".help")
    assert r.returncode == 0, r.stderr
    assert "preview" in r.stdout
    assert "show what byk <args> would run" in r.stdout


def test_preview_help_topic_prints_its_page(runner):
    r = runner.run(".help", "preview")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk .preview <args...>" in r.stdout
    assert "not an alias" in r.stdout
    assert r.stdout == runner.run(".help", ".preview").stdout
    assert r.stdout == runner.run(".help", "pr").stdout

    # preview 本身仍然把 -h 当参数解析
    r = runner.run(".preview", "-h")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == "not an alias"


def test_preview_delegates_completion_to_the_top_level(runner):
    runner.prepare_alias_json("r", {"build": "echo hi"})
    r = runner.run(".completion", "candidates", "--", ".preview", "bu")
    assert r.returncode == 0, r.stderr
    assert "build" in r.stdout.splitlines()
