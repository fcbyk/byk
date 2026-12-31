"""E2E —— `alias.preview`：按 byk <args> 解析合并空间，只输出结果不执行"""

import json


def test_preview_prints_not_an_alias_for_non_alias_routes(runner):
    for args in ([], ["-h"], ["-V"], ["--nope"], ["cli.help"]):
        r = runner.run("alias.preview", *args)
        assert r.returncode == 0, r.stderr
        assert json.loads(r.stdout) == "not an alias", args


def test_preview_hits_a_merged_alias_with_arguments(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo {env}"}})
    r = runner.run("alias.preview", "dev", "build", "env", "prod")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["key"] == "dev.build"
    assert payload["source"] == "~/.byk/alias/ops.byk.json"
    assert payload["command"] == "echo prod"
    assert payload["mode"] == "normal"
    assert payload["interactive"] is False


def test_preview_does_not_run_the_alias(runner, tmp_path):
    runner.prepare_alias_json("ops", {"touch": "touch marker.txt"})
    r = runner.run("alias.preview", "touch", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["command"] == "touch marker.txt"
    assert not (tmp_path / "marker.txt").exists()


def test_preview_interactive_alias_returns_the_template(runner):
    runner.prepare_alias_json(
        "ops",
        {"deploy": {"--cmd": "echo {env}", "--mode": "interactive"}},
    )
    r = runner.run("alias.preview", "deploy")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload["mode"] == "interactive"
    assert payload["interactive"] is True
    assert payload["command"] == "echo {env}"


def test_preview_miss_and_group_are_json_strings(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo hi"}})

    miss = runner.run("alias.preview", "nope")
    assert miss.returncode == 0, miss.stderr
    assert "Alias not found" in json.loads(miss.stdout)

    group = runner.run("alias.preview", "dev")
    assert group.returncode == 0, group.stderr
    assert json.loads(group.stdout) == "Not an executable alias (group): dev"


def test_preview_strips_leading_cli_main(runner):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    direct = runner.run("alias.preview", "build")
    assert direct.returncode == 0, direct.stderr

    for prefix in (["cli.main"], ["cli.main", "cli.main"], ["c.ma"]):
        r = runner.run("alias.preview", *prefix, "build")
        assert r.stdout == direct.stdout, prefix

    bare = runner.run("alias.preview", "cli.main")
    assert json.loads(bare.stdout) == "not an alias"


def test_preview_help_lists_the_signature(runner):
    r = runner.run("alias.help")
    assert r.returncode == 0, r.stderr
    assert "alias.preview(...args: string[])" in r.stdout
    assert "Resolve what byk <args> would run, without running it" in r.stdout


def test_preview_is_blocked_by_a_broken_lock(runner):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    assert runner.run("alias.hash.lock").returncode == 0
    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text('{"build": "echo changed"}', encoding="utf-8")

    r = runner.run("alias.preview", "build")
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr
