"""E2E —— FCBYK_HOME 根目录覆盖、.cli 状态目录与非法取值"""

import json


def test_default_home_layout_puts_cli_under_alias(runner, tmp_path):
    r = runner.run(".paths", "cli", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        f"Home directory: {runner.fcbyk_home}",
        f"Alias directory: {runner.alias_dir}",
    ]
    assert runner.config_file == (
        runner.fcbyk_home / "alias" / ".cli" / "byk.config.json"
    )


def test_fcbyk_home_overrides_root_and_marks_the_source(runner, tmp_path):
    custom = tmp_path / "custom-home"
    env = {"FCBYK_HOME": str(custom)}

    r = runner.run(".paths", "cli", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        f"Home directory: {custom} (FCBYK_HOME)",
        f"Alias directory: {custom / 'alias'}",
    ]
    assert not runner.fcbyk_home.exists()


def test_fcbyk_home_aliases_and_config_are_read_and_written(runner, tmp_path):
    custom = tmp_path / "custom-home"
    alias_dir = custom / "alias"
    alias_dir.mkdir(parents=True)
    (alias_dir / "ops.byk.json").write_text(
        json.dumps({"hi": "echo from-custom"}), encoding="utf-8"
    )
    env = {"FCBYK_HOME": str(custom)}

    r = runner.run("hi", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "from-custom" in r.stdout

    r = runner.run(
        ".config", "set", "net.github", "ghproxy", env=env, cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    config = custom / "alias" / ".cli" / "byk.config.json"
    assert json.loads(config.read_text(encoding="utf-8"))["net"]["github"] == "ghproxy"


def test_fcbyk_home_builtin_expands_to_override(runner, tmp_path):
    custom = tmp_path / "custom-home"
    alias_dir = custom / "alias"
    alias_dir.mkdir(parents=True)
    (alias_dir / "vars.byk.json").write_text(
        '{"home": "echo ${FCBYK_HOME}"}', encoding="utf-8"
    )
    env = {"FCBYK_HOME": str(custom)}

    r = runner.run("home", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert str(custom) in r.stdout


def test_missing_fcbyk_home_is_not_created_by_reads(runner, tmp_path):
    custom = tmp_path / "missing-home"
    env = {"FCBYK_HOME": str(custom)}

    r = runner.run(".paths", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert not custom.exists()

    r = runner.run(".check", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert not custom.exists()


def test_writes_create_missing_fcbyk_home(runner, tmp_path):
    custom = tmp_path / "missing-home"
    env = {"FCBYK_HOME": str(custom)}

    r = runner.run("alias@ops.init", env=env, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert (custom / "alias" / "ops.byk.json").exists()
    assert not runner.fcbyk_home.exists()


def test_relative_fcbyk_home_is_rejected(runner, tmp_path):
    r = runner.run(".paths", env={"FCBYK_HOME": "relative/home"}, cwd=str(tmp_path))
    assert r.returncode == 1
    assert "must be an absolute path" in r.stderr
    assert not (tmp_path / "relative").exists()


def test_file_fcbyk_home_is_rejected(runner, tmp_path):
    path = tmp_path / "not-a-dir"
    path.write_text("x", encoding="utf-8")

    r = runner.run(".paths", env={"FCBYK_HOME": str(path)}, cwd=str(tmp_path))
    assert r.returncode == 1
    assert "not a directory" in r.stderr


def test_empty_fcbyk_home_falls_back_to_default(runner, tmp_path):
    r = runner.run(".paths", "cli", env={"FCBYK_HOME": "   "}, cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines()[0] == f"Home directory: {runner.fcbyk_home}"


def test_tilde_fcbyk_home_expands_against_home(runner, tmp_path):
    r = runner.run(
        ".paths", "cli", env={"FCBYK_HOME": "~/tilde-home"}, cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines()[0] == (
        f"Home directory: {runner.home / 'tilde-home'} (FCBYK_HOME)"
    )
