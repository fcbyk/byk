"""E2E —— 调用链保护：默认允许递归，超过深度上限即停止

别名的 `--cmd` 可以再次调用 byk，也可以解析回自己。每一层都是独立进程，
不存在栈溢出这类自我限制，所以递归默认放行，由深度上限兜底止损。
"""


def test_self_reference_runs_until_depth_limit(runner, byk_binary):
    """别名把自己当命令调用：无需配置即可递归，到深度上限停下"""
    runner.prepare_alias_json(
        "rec",
        {
            "--mode": "silent",
            "loop": {"--cmd": f"{byk_binary} loop"},
        },
    )
    r = runner.run("loop")
    assert r.returncode == 1
    assert "depth limit" in r.stderr


def test_mutual_recursion_runs_until_depth_limit(runner, byk_binary):
    """A -> B -> A 同样允许递归，由深度上限兜底"""
    runner.prepare_alias_json(
        "rec",
        {
            "--mode": "silent",
            "a": f"{byk_binary} b",
            "b": f"{byk_binary} a",
        },
    )
    r = runner.run("a")
    assert r.returncode == 1
    assert "depth limit" in r.stderr


def test_error_is_not_suppressed_by_silent_mode(runner, byk_binary):
    """--mode=silent 只压提示行，压不住深度上限错误——它正是用来说卡住的"""
    runner.prepare_alias_json(
        "rec",
        {"loop": {"--cmd": f"{byk_binary} loop", "--mode": "silent"}},
    )
    r = runner.run("loop")
    assert r.returncode == 1
    assert "depth limit" in r.stderr


def test_nested_aliases_still_run(runner, byk_binary):
    """正常编排（不同别名逐层调用）不受影响"""
    runner.prepare_alias_json(
        "rec",
        {
            "--mode": "silent",
            "build": f"{byk_binary} test",
            "test": f"{byk_binary} lint",
            "lint": "echo all-good",
        },
    )
    r = runner.run("build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "all-good"


def test_self_invocation_is_allowed_by_default(runner, byk_binary):
    """默认就允许刻意自调用，不需要任何别名配置"""
    runner.prepare_alias_json(
        "rec",
        {
            "--mode": "silent",
            "r": f'if [ -z "$BY_RAN" ]; then BY_RAN=1 {byk_binary} r; else echo second-pass; fi',
        },
    )
    r = runner.run("r")
    assert r.returncode == 0, r.stderr
    assert "second-pass" in r.stdout


def test_depth_limit_applies_without_configuration(runner, byk_binary):
    """没有 --recursive 之类的开关，深度上限照样兜底"""
    runner.prepare_alias_json(
        "rec",
        {
            "--mode": "silent",
            "loop": {"--cmd": f"{byk_binary} loop"},
        },
    )
    r = runner.run("loop")
    assert r.returncode == 1
    assert "depth limit" in r.stderr
