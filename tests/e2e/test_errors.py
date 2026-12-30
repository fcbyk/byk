"""E2E —— 错误路径与退出码：非法文件/键被跳过、文件作用域精确调用报错、退出码透传"""


def test_invalid_filename_skipped(runner):
    """文件名含点号不合法，整份文件被静默跳过"""
    runner.prepare_alias_file("aaa.bbb", '{"ghost": "echo ghost"}')
    r = runner.run("ghost")
    assert r.returncode == 1
    assert "ghost" not in runner.run().stdout


def test_key_with_dot_ignored(runner):
    """key 不能包含点号，违规则该条目被忽略"""
    runner.prepare_alias_json("e", {"foo.bar": "echo nope", "ok": "echo ok"})
    assert runner.run("foo.bar").returncode == 1

    good = runner.run("ok")
    assert good.returncode == 0, good.stderr


def test_key_with_at_sign_ignored(runner):
    """key 不能包含 @，违规则该条目被忽略"""
    runner.prepare_alias_json("e", {"x@y": "echo nope", "ok": "echo ok"})
    assert runner.run("x@y").returncode == 1

    good = runner.run("ok")
    assert good.returncode == 0, good.stderr


def test_broken_json_skipped(runner):
    """JSON 损坏的文件被跳过，不影响其他文件"""
    runner.prepare_alias_file("broken", "{ this is not json")
    runner.prepare_alias_json("fine", {"ok": "echo still-works"})

    r = runner.run("ok")
    assert r.returncode == 0, r.stderr
    assert "still-works" in r.stdout


def test_unknown_alias_reports_and_exits_1(runner):
    r = runner.run("no-such-alias")
    assert r.returncode == 1
    assert "no-such-alias" in r.stderr


def test_scope_missing_file(runner):
    missing = runner.byk_dir / "alias" / "nofile.byk.json"
    r = runner.run("alias.run", str(missing), "build")
    assert r.returncode == 1
    assert "alias file not found" in r.stderr


def test_scope_missing_key(runner):
    path = runner.prepare_alias_json("known", {"other": "echo x"})
    r = runner.run("alias.run", str(path), "build")
    assert r.returncode == 1
    assert "Alias not found in ~/.byk/alias/known.byk.json: build" in r.stderr


def test_scope_reports_unloadable_file(runner):
    path = runner.prepare_alias_file("broken", "{not json")
    r = runner.run("alias.run", str(path), "build")
    assert r.returncode == 1
    assert "Alias file cannot be loaded" in r.stderr
    assert "invalid JSON" in r.stderr


def test_run_accepts_dollar_and_dash_prefixed_aliases(runner):
    path = runner.prepare_alias_json(
        "ops",
        {
            "$custom": "echo custom",
            "--dash": "echo dash",
            "build": {"--cmd": "echo hi", "--desc": "desc"},
        },
    )
    ref = str(path)

    r = runner.run("alias.run", ref, "$custom")
    assert r.returncode == 0, r.stderr
    assert "custom" in r.stdout

    dash = runner.run("alias.run", ref, "--dash")
    assert dash.returncode == 0, dash.stderr
    assert "dash" in dash.stdout

    missing = runner.run("alias.run", ref, "--custom")
    assert missing.returncode == 1
    assert "Alias not found in ~/.byk/alias/ops.byk.json: --custom" in missing.stderr

    ok = runner.run("alias.run", ref, "build")
    assert ok.returncode == 0, ok.stderr
    assert "hi" in ok.stdout


def test_exit_code_propagated(runner):
    """命令自身的退出码原样返回"""
    runner.prepare_alias_json("e", {"fail": "exit 3"})
    r = runner.run("fail")
    assert r.returncode == 3


def test_command_not_found_exit_127(runner):
    runner.prepare_alias_json("e", {"ghost": "definitely-not-a-real-command-9f3a"})
    r = runner.run("ghost")
    assert r.returncode == 127
