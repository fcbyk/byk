"""E2E —— 执行环境：--cwd / --mode 三级继承、--paths 前置、--mode 三态行为"""


def make_dir(runner, name: str):
    path = runner.home / name
    path.mkdir(parents=True, exist_ok=True)
    return path


def test_cwd_alias_level(runner):
    """别名级 --cwd 决定命令的落地目录"""
    target = make_dir(runner, "work")
    runner.prepare_alias_json("env", {"w": {"--cmd": "pwd", "--cwd": str(target)}})
    r = runner.run("w")
    assert r.returncode == 0, r.stderr
    assert str(target.resolve()) in r.stdout


def test_cwd_group_level_inherited(runner):
    """分组级 --cwd 被子别名继承"""
    outer = make_dir(runner, "outer")
    inner = make_dir(runner, "inner")
    runner.prepare_alias_json(
        "env",
        {"--cwd": str(outer), "g": {"--cwd": str(inner), "w": "pwd"}},
    )
    r = runner.run("g", "w")
    assert r.returncode == 0, r.stderr
    assert str(inner.resolve()) in r.stdout


def test_cwd_file_level_inherited(runner):
    """文件级 --cwd 被所有子别名继承"""
    target = make_dir(runner, "root")
    runner.prepare_alias_json("env", {"--cwd": str(target), "w": "pwd"})
    r = runner.run("w")
    assert r.returncode == 0, r.stderr
    assert str(target.resolve()) in r.stdout


def test_cwd_alias_overrides_group(runner):
    """越靠近别名优先级越高：别名级覆盖分组级"""
    group_dir = make_dir(runner, "group")
    own_dir = make_dir(runner, "own")
    runner.prepare_alias_json(
        "env",
        {
            "g": {
                "--cwd": str(group_dir),
                "w": {"--cmd": "pwd", "--cwd": str(own_dir)},
            }
        },
    )
    r = runner.run("g", "w")
    assert r.returncode == 0, r.stderr
    assert str(own_dir.resolve()) in r.stdout
    assert str(group_dir.resolve()) not in r.stdout


def test_paths_prepends_custom_dir(runner):
    """--paths 把目录前置到 PATH，别名可直接调用其中的可执行文件"""
    bin_dir = make_dir(runner, "bin")
    script = bin_dir / "greet.sh"
    script.write_text("#!/bin/sh\necho from-custom-path\n", encoding="utf-8")
    script.chmod(0o755)

    runner.prepare_alias_json(
        "env", {"--paths": [str(bin_dir)], "greet": "greet.sh"}
    )
    r = runner.run("greet")
    assert r.returncode == 0, r.stderr
    assert "from-custom-path" in r.stdout


def test_paths_relative_to_config_file(runner):
    """相对 --paths 以配置文件所在目录为基准，而非调用时的当前目录"""
    alias_dir = runner.byk_dir / "alias"
    alias_dir.mkdir(parents=True, exist_ok=True)
    bin_dir = alias_dir / "bin2"
    bin_dir.mkdir(exist_ok=True)
    script = bin_dir / "hi.sh"
    script.write_text("#!/bin/sh\necho hi-from-bin2\n", encoding="utf-8")
    script.chmod(0o755)

    runner.prepare_alias_json("env", {"--paths": ["./bin2"], "hi": "hi.sh"})

    other_cwd = make_dir(runner, "elsewhere")
    r = runner.run("hi", cwd=str(other_cwd))
    assert r.returncode == 0, r.stderr
    assert "hi-from-bin2" in r.stdout


def test_paths_group_level_inherited(runner):
    """分组级 --paths 整体覆盖文件级，组内别名继承覆盖后的列表"""
    file_bin = make_dir(runner, "file_bin")
    group_bin = make_dir(runner, "group_bin")
    runner.prepare_alias_json(
        "env",
        {
            "--paths": [str(file_bin)],
            "top": "env",
            "g": {"--paths": [str(group_bin)], "show": "env"},
        },
    )

    top = runner.run("top")
    assert top.returncode == 0, top.stderr
    assert str(file_bin) in top.stdout

    group = runner.run("g", "show")
    assert group.returncode == 0, group.stderr
    assert str(group_bin) in group.stdout
    assert str(file_bin) not in group.stdout


def test_paths_alias_level_overrides_group(runner):
    """别名对象自己的 --paths 覆盖分组继承值，不与父级合并"""
    group_bin = make_dir(runner, "group_bin")
    own_bin = make_dir(runner, "own_bin")
    runner.prepare_alias_json(
        "env",
        {
            "g": {
                "--paths": [str(group_bin)],
                "own": {"--cmd": "env", "--paths": [str(own_bin)]},
                "inherit": "env",
            }
        },
    )

    own = runner.run("g", "own")
    assert own.returncode == 0, own.stderr
    assert str(own_bin) in own.stdout
    assert str(group_bin) not in own.stdout

    inherited = runner.run("g", "inherit")
    assert inherited.returncode == 0, inherited.stderr
    assert str(group_bin) in inherited.stdout


def test_paths_empty_array_clears_inherited(runner):
    """--paths: [] 清空继承的显式路径，让别名回到系统 PATH"""
    bin_dir = make_dir(runner, "venv_bin")
    runner.prepare_alias_json(
        "env",
        {
            "--paths": [str(bin_dir)],
            "venv": "env",
            "system": {"--cmd": "env", "--paths": []},
        },
    )

    venv = runner.run("venv")
    assert venv.returncode == 0, venv.stderr
    assert str(bin_dir) in venv.stdout

    system = runner.run("system")
    assert system.returncode == 0, system.stderr
    assert str(bin_dir) not in system.stdout


def test_working_dir_node_modules_bin_is_not_added_automatically(runner):
    """工作目录的 node_modules/.bin 不再自动进 PATH"""
    work = make_dir(runner, "work")
    nm_bin = work / "node_modules" / ".bin"
    nm_bin.mkdir(parents=True)
    script = nm_bin / "greet.sh"
    script.write_text("#!/bin/sh\necho from-node-bin\n", encoding="utf-8")
    script.chmod(0o755)

    runner.prepare_alias_json(
        "env", {"run": {"--cmd": "greet.sh", "--cwd": str(work)}}
    )
    r = runner.run("run")
    assert r.returncode != 0
    assert "from-node-bin" not in r.stdout


def test_cwd_node_bin_variable_opts_in(runner):
    """${cwd_node_bin} 按别名工作目录显式前置 node_modules/.bin"""
    work = make_dir(runner, "work")
    nm_bin = work / "node_modules" / ".bin"
    nm_bin.mkdir(parents=True)
    script = nm_bin / "greet.sh"
    script.write_text("#!/bin/sh\necho from-node-bin\n", encoding="utf-8")
    script.chmod(0o755)

    runner.prepare_alias_json(
        "env",
        {"run": {"--cmd": "greet.sh", "--cwd": str(work), "--paths": ["${cwd_node_bin}"]}},
    )
    r = runner.run("run")
    assert r.returncode == 0, r.stderr
    assert "from-node-bin" in r.stdout




def test_paths_invalid_group_value_warns_in_check(runner):
    """分组级 --paths 类型写错时告警，并按没写继续继承"""
    runner.prepare_alias_json("env", {"g": {"--paths": "nope", "hi": "echo hi"}})

    r = runner.run("g", "hi")
    assert r.returncode == 0, r.stderr
    assert "hi" in r.stdout

    check = runner.run("alias.check")
    assert check.returncode == 1
    assert 'key "g": --paths must be an array of strings' in check.stdout


def test_paths_non_string_entry_warns_in_check(runner):
    """分组级 --paths 里的非字符串条目被过滤并告警"""
    runner.prepare_alias_json(
        "env", {"g": {"--paths": ["./bin", 42], "hi": "echo hi"}}
    )

    check = runner.run("alias.check")
    assert check.returncode == 1
    assert 'key "g": --paths contains 1 non-string entry' in check.stdout


def test_preamble_skipped_when_stderr_is_not_a_tty(runner):
    """输出没落到终端时不打提示行：stdout 和 stderr 都是干净的"""
    runner.prepare_alias_json("env", {"hi": "echo hello"})
    r = runner.run("hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "hello\n"
    assert r.stderr == ""


def test_preamble_goes_to_stderr_not_stdout(runner):
    """有终端时提示行打在 stderr，stdout 只剩子进程的数据"""
    runner.prepare_alias_json("env", {"hi": "echo hello"})
    r = runner.run("hi", tty_stderr=True)
    assert r.returncode == 0
    assert r.stdout == "hello\n"
    assert "> (~/.byk/alias/env.byk.json).hi" in r.stderr
    assert "> echo hello" in r.stderr


def test_preamble_moves_cwd_to_next_line_when_header_is_too_long(runner):
    """第一行超过显示宽度上限时，cwd 下移一行并缩进两格"""
    runner.prepare_alias_json("long", {"hi": "echo hello"})
    long_dir = runner.home / ("d" * 80)
    long_dir.mkdir(parents=True)
    r = runner.run("hi", cwd=str(long_dir), tty_stderr=True)
    assert r.returncode == 0, r.stderr
    assert r.stdout == "hello\n"
    assert (
        f"> (~/.byk/alias/long.byk.json).hi\n  {long_dir.resolve()}\n> echo hello\n"
        in r.stderr
    )


def test_mode_silent_alias_level(runner):
    """--mode=silent：stdout 只剩子进程输出，没有 byk 的 > 提示行"""
    runner.prepare_alias_json("env", {"hi": {"--cmd": "echo hello", "--mode": "silent"}})
    r = runner.run("hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello"


def test_mode_silent_file_level_inherited(runner):
    """文件级 --mode=silent 被所有子别名继承"""
    runner.prepare_alias_json("env", {"--mode": "silent", "hi": "echo hello"})
    r = runner.run("hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello"


def test_mode_silent_group_level_inherited(runner):
    """分组级 --mode=silent 被组内别名继承"""
    runner.prepare_alias_json("env", {"g": {"--mode": "silent", "hi": "echo hello"}})
    r = runner.run("g", "hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello"


def test_mode_silent_applies_to_scope(runner):
    """`alias.run` 调用同样受 --mode 影响"""
    path = runner.prepare_alias_json("env", {"--mode": "silent", "hi": "echo hello"})
    r = runner.run("alias.run", str(path), "hi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello"


def test_mode_normal_overrides_inherited_silent(runner):
    """文件级 silent，别名写 normal 就能恢复提示"""
    runner.prepare_alias_json(
        "env",
        {"--mode": "silent", "loud": {"--cmd": "echo hello", "--mode": "normal"}},
    )
    r = runner.run("loud", tty_stderr=True)
    assert r.returncode == 0
    assert r.stdout == "hello\n"
    assert "> echo hello" in r.stderr


def test_mode_silent_suppresses_even_on_tty(runner):
    """--mode=silent 是显式偏好：终端前也不说"""
    runner.prepare_alias_json("env", {"hi": {"--cmd": "echo hello", "--mode": "silent"}})
    r = runner.run("hi", tty_stderr=True)
    assert r.returncode == 0
    assert r.stdout == "hello\n"
    assert r.stderr == ""


def test_mode_silent_overrides_inherited_interactive(runner):
    """文件级 interactive，别名只写 silent 就够——不必再关掉第二个开关"""
    runner.prepare_alias_json(
        "env",
        {"--mode": "interactive", "backup": {"--cmd": "echo quiet", "--mode": "silent"}},
    )
    r = runner.run("backup")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "quiet"
    assert "Cancelled" not in r.stdout


def test_interactive_shows_preview_then_cancels_without_tty(runner):
    """无 TTY 时交互模式打印预览后取消，不执行命令（提示行按降级规则省略）"""
    runner.prepare_alias_json(
        "env", {"i": {"--cmd": "echo should-not-run", "--mode": "interactive"}}
    )
    r = runner.run("i")
    assert r.returncode == 0, r.stderr
    assert "echo should-not-run" in r.stdout
    assert r.stdout.count("echo should-not-run") == 1
    assert "${args}" not in r.stdout
    assert "Cancelled" in r.stdout
    assert r.stderr == ""


def test_interactive_inherited_from_file_level(runner):
    """文件级 --mode=interactive 被继承"""
    runner.prepare_alias_json("env", {"--mode": "interactive", "i": "echo should-not-run"})
    r = runner.run("i")
    assert r.returncode == 0, r.stderr
    assert "Cancelled" in r.stdout


def test_interactive_prompts_for_args_placeholder(runner):
    """${args} 在交互模式下也询问参数，再回车确认"""
    runner.prepare_alias_json(
        "env", {"--mode": "interactive", "echoargs": "echo [${args}]"}
    )
    r = runner.run("echoargs", input="a b\ny")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip().splitlines()[-1] == "[a b]"

    r = runner.run("echoargs", "x", input="y\ny")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip().splitlines()[-1] == "[x y]"


def test_interactive_single_key_y_executes_without_enter(runner):
    """终端下按 y 立即执行，无需再按回车"""
    runner.prepare_alias_json("env", {"--mode": "interactive", "i": "echo ran"})
    r = runner.run_in_terminal("i", keys=b"y", wait_for=b"[y/n]")
    assert r.returncode == 0, r.stderr
    assert "ran" in r.stderr


def test_interactive_single_key_n_cancels_without_enter(runner):
    """终端下按 n 立即取消"""
    runner.prepare_alias_json("env", {"--mode": "interactive", "i": "echo should-not-run"})
    r = runner.run_in_terminal("i", keys=b"n", wait_for=b"[y/n]")
    assert r.returncode == 0, r.stderr
    assert "Cancelled" in r.stderr
    assert r.stderr.count("should-not-run") == 1


def test_interactive_invalid_key_reprompts(runner):
    """非法按键只提示无效，不再重复显示询问，随后按 y 仍可执行"""
    runner.prepare_alias_json("env", {"--mode": "interactive", "i": "echo ran"})
    r = runner.run_in_terminal("i", keys=b"xxy", wait_for=b"[y/n]")
    assert r.returncode == 0, r.stderr
    invalid = "  Invalid input. Please press 'y' to proceed, or 'n' to abort."
    assert r.stderr.count(invalid) == 2
    assert r.stderr.count("[y/n]") == 1
    assert "ran" in r.stderr


def test_interactive_inherited_from_group_level(runner):
    """分组级 --mode=interactive 被组内别名继承"""
    runner.prepare_alias_json(
        "env", {"danger": {"--mode": "interactive", "drop": "echo should-not-run"}}
    )
    r = runner.run("danger", "drop")
    assert r.returncode == 0, r.stderr
    assert "Cancelled" in r.stdout


def test_interactive_overridden_to_normal(runner):
    """别名级 normal 覆盖文件级 interactive"""
    runner.prepare_alias_json(
        "env",
        {"--mode": "interactive", "direct": {"--cmd": "echo ran-directly", "--mode": "normal"}},
    )
    r = runner.run("direct")
    assert r.returncode == 0, r.stderr
    assert "ran-directly" in r.stdout
    assert "Cancelled" not in r.stdout


def test_mode_invalid_value_warns_and_falls_back_to_normal(runner):
    """非法 --mode 值在 --check 中告警并回落 normal，别名不会整条消失"""
    runner.prepare_alias_json("env", {"hi": {"--cmd": "echo hello", "--mode": "interactiv"}})

    r = runner.run("hi")
    assert r.returncode == 0, r.stderr
    assert "hello" in r.stdout
    assert r.stderr == ""

    check = runner.run("alias.check")
    assert check.returncode == 1
    assert "--mode must be one of" in check.stdout
    assert "interactiv" in check.stdout