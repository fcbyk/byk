"""E2E —— 扫描诊断：banner 汇总、文本报告与 `check` 契约（tap / 目录两种范围）"""

import json


def tap_path(runner, name: str, path) -> None:
    result = runner.run("-c", "tap", name, str(path))
    assert result.returncode == 0, result.stderr


def test_dashboard_banner_stays_clean_without_problems(runner, tmp_path):
    path = runner.prepare_alias_json("ok", {"hi": "echo hi"})
    tap_path(runner, "ok", path)

    result = runner.run()

    assert result.returncode == 0
    assert result.stderr == ""
    lines = result.stdout.splitlines()
    assert lines[0] == ""
    assert lines[1] == "-----------------------------"
    assert lines[2].startswith("BYK v")
    assert lines[3] == "Docs https://cli.fcbyk.com"
    assert lines[4] == "-----------------------------"
    assert lines[6] == "Usage: byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]..."
    # 域清单只在 `--scope` 的用法页里，帮助页不再列
    assert "<name>" not in result.stdout
    assert "--scope <TAP | PATH>" in result.stdout


def test_dashboard_banner_counts_problem_files(runner, tmp_path):
    gone = runner.prepare_alias_file("gone", '"missing.byk.json"')
    tap_path(runner, "gone", gone)
    # 未 tap 的本地坏文件不再进 banner 汇总，也不算进 `check`
    runner.prepare_alias_file("local-broken", "{not json")

    result = runner.run()

    assert result.returncode == 0
    lines = result.stdout.splitlines()
    assert lines[0] == ""
    hint = "Run byk -c check for details"
    assert set(lines[1]) == {"-"}
    assert lines[1] == lines[4]
    assert len(lines[1]) >= len(hint)
    assert lines[2] == "1 alias file has problems"
    assert lines[3] == hint
    assert not any(line.startswith("BYK v") for line in lines)
    assert not any(line.startswith("Docs ") for line in lines)
    assert result.stderr == ""

    check = runner.run("-c", "check")
    assert check.returncode == 1
    assert "gone.byk.json" in check.stdout
    assert "local-broken.byk.json" not in check.stdout


def test_help_shows_the_problem_frame(runner, tmp_path):
    """`-h` 的框也换成问题汇总：装饰可以关，诊断不能关"""
    gone = runner.prepare_alias_file("gone", '"missing.byk.json"')
    tap_path(runner, "gone", gone)

    result = runner.run("-h")

    assert result.returncode == 0
    lines = result.stdout.splitlines()
    hint = "Run byk -c check for details"
    assert set(lines[1]) == {"-"}
    assert len(lines[1]) >= len(hint)
    assert lines[2] == "1 alias file has problems"
    assert lines[3] == hint
    assert not any(line.startswith("BYK v") for line in lines)


def test_check_default_scans_taps_only(runner, tmp_path):
    ok = runner.prepare_alias_json("ok", {"hi": "echo hi"})
    tap_path(runner, "ok", ok)
    # 当前目录里的未 tap 坏文件不应被裸 `check` 检查
    runner.prepare_alias_file("broken-local", "{not json")

    result = runner.run("-c", "check")

    assert result.returncode == 0
    assert result.stderr == ""
    assert result.stdout == "Scanned 1 alias file; no problems.\n"

    # 不带任何 tap 的干净目录里裸 `check` 扫到 0 个文件
    empty_home_runner_result = runner.run("-c", "untap", "ok")
    assert empty_home_runner_result.returncode == 0
    result = runner.run("-c", "check")
    assert result.returncode == 0
    assert result.stdout == "Scanned 0 alias files; no problems.\n"


def test_check_default_reports_broken_taps_and_missing_targets(runner, tmp_path):
    broken = runner.prepare_alias_file("broken", "{not json")
    tap_path(runner, "broken", broken)
    # `tap` 拒绝注册不存在的文件，手写配置模拟事后被删掉的 tap 目标
    ghost = tmp_path / "ghost.byk.json"
    runner.set_config(
        {
            "taps": {
                "broken": str(broken.resolve()),
                "ghost": str(ghost),
            }
        }
    )

    result = runner.run("-c", "check")

    assert result.returncode == 1
    assert "broken.byk.json" in result.stdout
    assert "invalid JSON" in result.stdout
    assert "ghost" in result.stdout
    assert "points to a missing file" in result.stdout


def test_check_directory_mode_checks_all_local_files_and_not_subdirs(runner, tmp_path):
    runner.prepare_alias_file("gone", '"missing.byk.json"')
    runner.prepare_alias_json("env", {"hi": {"--cmd": "echo hi", "--mode": "interactiv"}})
    (runner.workdir / "plain.txt").write_text("{}", encoding="utf-8")
    sub = runner.workdir / "sub"
    sub.mkdir()
    (sub / "nested.byk.json").write_text("{bad json", encoding="utf-8")

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert "Scanned 2 alias files; 2 have problems (1 error, 1 warning)." in result.stdout
    assert "error: root must be a JSON object" in result.stdout
    assert "warning: --mode must be one of" in result.stdout
    assert "gone.byk.json" in result.stdout
    assert "env.byk.json" in result.stdout
    assert "nested.byk.json" not in result.stdout


def test_check_directory_mode_accepts_explicit_path_and_relative_path(runner, tmp_path):
    target = tmp_path / "configs"
    target.mkdir()
    (target / "bad.byk.json").write_text("42", encoding="utf-8")
    (target / "good.byk.json").write_text('{"hi": "echo hi"}', encoding="utf-8")
    # 当前目录另放一份坏文件，确认只查指定目录
    runner.prepare_alias_file("cwd-bad", "{not json")

    absolute = runner.run("-c", "check", str(target))
    assert absolute.returncode == 1
    assert "Scanned 2 alias files; 1 has problems (1 error)." in absolute.stdout
    assert "bad.byk.json" in absolute.stdout
    assert "cwd-bad.byk.json" not in absolute.stdout

    relative = runner.run("-c", "check", "configs", cwd=str(tmp_path))
    assert relative.returncode == 1
    assert "bad.byk.json" in relative.stdout

    clean = tmp_path / "clean"
    clean.mkdir()
    (clean / "ok.byk.json").write_text('{"ok": "echo ok"}', encoding="utf-8")
    clean_result = runner.run("-c", "check", str(clean), "--json")
    assert clean_result.returncode == 0
    assert json.loads(clean_result.stdout) == {
        "scanned": 1,
        "errors": 0,
        "warnings": 0,
        "items": [],
    }


def test_check_rejects_multiple_directories(runner, tmp_path):
    for args in (
        ("-c", "check", "a", "b"),
        ("-c", "check", "a", "--json", "b"),
    ):
        result = runner.run(*args)
        assert result.returncode == 1
        assert "at most one directory" in result.stderr
        assert result.stdout == ""


def test_check_rejects_missing_or_non_directory_paths(runner, tmp_path):
    missing = tmp_path / "missing-dir"
    for args in (
        ("-c", "check", str(missing)),
        ("-c", "check", str(missing), "--json"),
    ):
        result = runner.run(*args)
        assert result.returncode == 1
        assert "Cannot access directory" in result.stderr
        assert result.stdout == ""

    file_path = runner.prepare_alias_json("file", {"hi": "echo hi"})
    result = runner.run("-c", "check", str(file_path))
    assert result.returncode == 1
    assert "Not a directory" in result.stderr


def test_check_is_silent_during_normal_execution(runner, tmp_path):
    runner.prepare_alias_json("ok", {"hi": "echo still-works"})
    runner.prepare_alias_file("gone", '"missing.byk.json"')

    result = runner.run("--scope", "./ok", "hi")

    assert result.returncode == 0
    assert "still-works" in result.stdout
    assert result.stderr == ""


def test_check_reports_invalid_file_name(runner, tmp_path):
    (runner.workdir / "bad.name.byk.json").write_text("{}", encoding="utf-8")

    result = runner.run("-c", "check", ".", cwd=str(runner.workdir))

    assert result.returncode == 1
    assert "Scanned 1 alias file; 1 has problems" in result.stdout
    assert "invalid file name" in result.stdout
    assert "bad.name.byk.json" in result.stdout


def test_check_reports_broken_symlink(runner, tmp_path):
    link = runner.workdir / "ops.byk.json"
    link.symlink_to(runner.workdir / "missing.byk.json")

    result = runner.run("-c", "check", ".", cwd=str(runner.workdir))

    assert result.returncode == 1
    assert "Scanned 1 alias file; 1 has problems" in result.stdout
    assert "broken symlink" in result.stdout
    assert "missing.byk.json" in result.stdout


def test_check_reports_unloadable_files(runner, tmp_path):
    runner.prepare_alias_file("broken", "{not json")
    runner.prepare_alias_file("root", "42")

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert "invalid JSON" in result.stdout
    assert "line 1" in result.stdout
    assert "root must be a JSON object" in result.stdout


def test_check_reports_alias_and_metadata_types(runner, tmp_path):
    runner.prepare_alias_json(
        "bad",
        {
            "cmd": {"--cmd": 42},
            "cwd": {"--cmd": "echo c", "--cwd": 42},
            "desc": {"--cmd": "echo d", "--desc": 42},
            "group": {"--cwd": 42, "ok": "echo ok"},
        },
    )

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert 'alias "(bad).cmd": --cmd must be a string' in result.stdout
    assert 'alias "(bad).cwd": --cwd must be a string' in result.stdout
    assert 'alias "(bad).desc": --desc must be a string' in result.stdout
    assert 'group "(bad).group": --cwd must be a string' in result.stdout


def test_check_reports_invalid_keys(runner, tmp_path):
    runner.prepare_alias_json(
        "bad",
        {
            "hello world": "echo space",
            "bad@key": "echo at",
            "bad.key": "echo dot",
            "group": {"nested key": "echo nested", "fine": "echo fine"},
            "ok": "echo ok",
        },
    )

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert "4 errors" in result.stdout
    assert 'alias "(bad).hello world": key contains a space; ignored' in result.stdout
    assert 'alias "(bad).bad@key": key contains `@`; ignored' in result.stdout
    assert 'alias "(bad).bad.key": key contains `.`; ignored' in result.stdout
    assert (
        'alias "(bad).group.nested key": key contains a space; ignored'
        in result.stdout
    )


def test_check_reports_file_level_metadata_types(runner, tmp_path):
    runner.prepare_alias_file(
        "meta",
        '{"--private":"ture","--cwd":42,"--paths":"nope","ok":"echo ok"}',
    )

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert (
        '--private must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); "ture" is treated as false'
        in result.stdout
    )
    assert "--cwd must be a string" in result.stdout
    assert "--paths must be an array of strings" in result.stdout


def test_check_reports_non_string_paths_entries(runner, tmp_path):
    runner.prepare_alias_file(
        "meta", '{"--paths":["./bin",42],"ok":"echo ok"}'
    )

    result = runner.run("-c", "check", ".")

    assert result.returncode == 1
    assert "--paths contains 1 non-string entry" in result.stdout


def test_check_findings_stay_silent_on_execution(runner, tmp_path):
    runner.prepare_alias_json("ok", {"hi": "echo hi"})
    runner.prepare_alias_file("broken", "{not json")

    result = runner.run("--scope", "./ok", "hi")

    assert result.returncode == 0
    assert "hi" in result.stdout
    assert result.stderr == ""


def test_check_is_completed_with_description(runner, tmp_path):
    result = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "ch"
    )

    assert result.returncode == 0
    assert result.stdout.splitlines() == ["check\tcheck alias files for problems"]


def test_check_completes_directory_argument_once(runner, tmp_path):
    (runner.workdir / "ops").mkdir()
    runner.prepare_alias_json("local", {"ok": "echo ok"})

    first = runner.run("-c", "completion", "candidates", "--", "-c", "check", "")
    assert first.returncode == 0
    assert first.stdout.splitlines() == [".", "ops/"]

    after_dir = runner.run(
        "-c", "completion", "candidates", "--", "-c", "check", "ops/", ""
    )
    assert after_dir.returncode == 0
    assert after_dir.stdout == ""


def test_check_help_lists_its_own_options(runner, tmp_path):
    result = runner.run("-c", "check", "-h")

    assert result.returncode == 0, result.stderr
    assert "Usage: byk -c check [DIR] [OPTIONS]" in result.stdout
    assert "tap" in result.stdout
    assert "--json" in result.stdout
    assert "Exits 1 when there are problems" in result.stdout


def test_check_rejects_unknown_options(runner, tmp_path):
    result = runner.run("-c", "check", "--bogus")
    result_after_dir = runner.run("-c", "check", ".", "--bogus")

    for r in (result, result_after_dir):
        assert r.returncode == 1
        assert "Unknown option: --bogus" in r.stderr
        assert r.stdout == ""


def test_api_check_tap_mode_clean_report(runner, tmp_path):
    """裸 `check --json` 只查 tap；无问题时返回空 items，退出码 0"""
    path = runner.prepare_alias_json("ok", {"hi": "echo hi"})
    tap_path(runner, "ok", path)

    result = runner.run("-c", "check", "--json")

    assert result.returncode == 0
    assert result.stderr == ""
    assert json.loads(result.stdout) == {
        "scanned": 1,
        "errors": 0,
        "warnings": 0,
        "items": [],
    }


def test_api_check_tap_mode_reports_items_with_absolute_paths(runner, tmp_path):
    """tap 模式有问题时退出码同样是 1，细节放在 items 里，路径是绝对路径"""
    gone = runner.prepare_alias_file("gone", '"missing.byk.json"')
    env = runner.prepare_alias_json(
        "env", {"hi": {"--cmd": "echo hi", "--mode": "activ"}}
    )
    tap_path(runner, "gone", gone)
    tap_path(runner, "env", env)
    # 未 tap 的本地坏文件不进报告
    untapped = runner.prepare_alias_file("untapped", "{not json")

    result = runner.run("-c", "check", "--json")

    assert result.returncode == 1
    payload = json.loads(result.stdout)
    assert payload["scanned"] == 2
    assert payload["errors"] == 1
    assert payload["warnings"] == 1

    by_path = {item["path"]: item for item in payload["items"]}
    assert str(untapped.resolve()) not in by_path
    assert by_path[str(gone.resolve())]["level"] == "error"
    assert "root must be a JSON object" in by_path[str(gone.resolve())]["message"]
    assert by_path[str(env.resolve())]["level"] == "warning"
    assert "--mode must be one of" in by_path[str(env.resolve())]["message"]


def test_api_check_directory_mode_with_json_before_and_after(runner, tmp_path):
    target = tmp_path / "ops-dir"
    target.mkdir()
    bad = target / "bad.byk.json"
    bad.write_text('"not object"', encoding="utf-8")

    for args in (
        ("-c", "check", str(target), "--json"),
        ("-c", "check", "--json", str(target)),
    ):
        result = runner.run(*args)
        assert result.returncode == 1
        assert result.stderr == ""
        payload = json.loads(result.stdout)
        assert payload["scanned"] == 1
        assert payload["errors"] == 1
        assert payload["warnings"] == 0
        assert payload["items"] == [
            {
                "level": "error",
                "path": str(bad.resolve()),
                "message": "root must be a JSON object",
            }
        ]
