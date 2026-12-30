"""E2E —— alias.paths：列出一个目录里的别名文件路径"""

import json


def test_alias_paths_lists_sorted_alias_files_in_given_directory(runner, tmp_path):
    (tmp_path / "b.byk.json").write_text("{}", encoding="utf-8")
    (tmp_path / "a.byk.json").write_text("not json", encoding="utf-8")
    (tmp_path / "notes.txt").write_text("{}", encoding="utf-8")
    (tmp_path / "bad.name.byk.json").write_text("{}", encoding="utf-8")
    (tmp_path / "nested.byk.json").mkdir()

    r = runner.run("alias.paths", str(tmp_path))
    assert r.returncode == 0, r.stderr
    root = tmp_path.resolve()
    assert r.stdout.splitlines() == [
        str(root / "a.byk.json"),
        str(root / "b.byk.json"),
    ]
    assert r.stderr == ""


def test_alias_paths_defaults_to_current_directory_only(runner, tmp_path):
    runner.prepare_alias_json("global", {"build": "echo g"})
    (tmp_path / "local.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("alias.paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [str(tmp_path.resolve() / "local.byk.json")]


def test_alias_paths_expands_tilde(runner):
    alias_file = runner.prepare_alias_json("ops", {"build": "echo hi"})

    r = runner.run("alias.paths", "~/.byk/alias")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [str(alias_file.resolve())]


def test_alias_paths_empty_directory_is_silent_in_pipes(runner, tmp_path):
    r = runner.run("alias.paths", str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""
    assert r.stderr == ""


def test_alias_paths_empty_directory_hints_on_terminal_stderr(runner, tmp_path):
    r = runner.run("alias.paths", str(tmp_path), tty_stderr=True)
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""
    assert f"no alias files found in {tmp_path.resolve()}" in r.stderr


def test_alias_paths_json_empty_is_an_empty_array(runner, tmp_path):
    r = runner.run("alias.paths", str(tmp_path), "format=json")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == []
    assert r.stderr == ""


def test_alias_paths_json_is_a_path_array(runner, tmp_path):
    (tmp_path / "ops.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("alias.paths", str(tmp_path), "format=json")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == [str(tmp_path.resolve() / "ops.byk.json")]


def test_alias_paths_file_target_scans_its_directory(runner, tmp_path):
    file = tmp_path / "ops.byk.json"
    file.write_text("{}", encoding="utf-8")
    (tmp_path / "other.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("alias.paths", str(file))
    assert r.returncode == 0, r.stderr
    root = tmp_path.resolve()
    assert r.stdout.splitlines() == [
        str(root / "ops.byk.json"),
        str(root / "other.byk.json"),
    ]


def test_alias_paths_rejects_missing_path(runner, tmp_path):
    missing = tmp_path / "missing"
    r = runner.run("alias.paths", str(missing))
    assert r.returncode == 1
    assert f"path not found: {missing}" in r.stderr
    assert r.stdout == ""
