import json
import os


def test_init_alias_creates_dir_and_file(runner):
    result = runner.run("-", "file", "alias@ops", "init")

    assert result.returncode == 0
    assert result.stdout == ""
    assert "Created" in result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_text() == "{}\n"


def test_init_alias_existing_file_is_not_overwritten(runner):
    path = runner.prepare_alias_file("ops", '{"keep": true}')

    result = runner.run("-", "file", "alias@ops", "init")

    assert result.returncode == 1
    assert "already exists" in result.stderr.lower()
    assert path.read_text() == '{"keep": true}'


def test_init_local_uses_cwd_without_creating_home(runner, tmp_path):
    result = runner.run("-", "file", "work@ops", "init", cwd=str(tmp_path))

    assert result.returncode == 0
    assert (tmp_path / "ops.byk.json").read_text() == "{}\n"
    assert not runner.byk_dir.exists()


def test_init_anonymous_files(runner, tmp_path):
    alias_result = runner.run("-", "file", "alias@", "init", cwd=str(tmp_path))
    local_result = runner.run("-", "file", "work@", "init", cwd=str(tmp_path))

    assert alias_result.returncode == 0
    assert local_result.returncode == 0
    assert (runner.byk_dir / "alias" / ".byk.json").read_text() == "{}\n"
    assert (tmp_path / ".byk.json").read_text() == "{}\n"


def test_init_link_accepts_alias_name(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("-", "file", "alias@ops", "init", "--link", "alias@src")

    assert result.returncode == 0
    path = runner.byk_dir / "alias" / "ops.byk.json"
    assert json.loads(path.read_text()) == [os.path.realpath(source)]


def test_init_rejects_arguments(runner):
    result = runner.run("-", "file", "alias@ops", "init", "extra")

    assert result.returncode == 1
    assert "accepts only --link" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_init_rejects_invalid_name(runner, tmp_path):
    result = runner.run("-", "file", "work@a/b", "init", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Invalid file name" in result.stderr


def test_unknown_verb_lists_available_commands_and_alias_hint(runner):
    result = runner.run("-", "file", "alias@ops", "explode")

    assert result.returncode == 1
    assert 'Unknown file command: "explode"' in result.stderr
    assert "init" in result.stderr
    assert "Hint: to run an alias from this file, use alias@ops.<key>" in result.stderr


def test_exact_alias_named_after_a_verb(runner):
    runner.prepare_alias_json("ops", {"init": "echo user-init"})

    result = runner.run("alias@ops", "init")

    assert result.returncode == 0
    assert "user-init" in result.stdout


def test_bare_file_token_prints_file_command_help(runner):
    result = runner.run("-", "file", "alias@ops")

    assert result.returncode == 0
    assert result.stderr == ""
    assert "Usage: byk - file alias@ops [OPTIONS] [COMMAND] [ARGS]..." in result.stdout
    assert "Options:" in result.stdout
    assert "Commands:" in result.stdout
    assert any(line.startswith("  init ") for line in result.stdout.splitlines())
    assert "Unrecognized" not in result.stderr


def test_help_flags_match_the_bare_form(runner):
    bare = runner.run("-", "file", "alias@ops")
    long_flag = runner.run("-", "file", "alias@ops", "--help")
    short_flag = runner.run("-", "file", "alias@ops", "-h")

    assert long_flag.returncode == 0
    assert long_flag.stdout == bare.stdout
    assert short_flag.returncode == 0
    assert short_flag.stdout == bare.stdout


def test_help_flag_after_verb_shows_verb_help(runner):
    result = runner.run("-", "file", "alias@ops", "init", "-h")

    assert result.returncode == 0
    assert "Usage: byk - file alias@ops init [OPTIONS]" in result.stdout
    assert "Create this alias file" in result.stdout
    assert "--link" in result.stdout


def test_complete_offers_verbs_after_file_token(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    verbs = runner.run("-", "api", "complete", "-", "file", "alias@ops", "")

    assert verbs.returncode == 0
    assert "init" in verbs.stdout.splitlines()
    assert "build" not in verbs.stdout.splitlines()


def test_resolve_never_creates_the_file_it_addresses(runner):
    """只读接口：地址不存在就报错，绝不像 `init` 那样落一个文件下来"""
    result = runner.run("-", "api", "resolve", "alias@ops", "init")

    assert result.returncode == 1
    assert "not found" in result.stderr.lower()
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_dashboard_does_not_mention_file_commands(runner):
    result = runner.run()

    assert result.returncode == 0
    assert "Usage:" not in result.stdout
    assert "Commands:" not in result.stdout
    for verb in ("init", "clone", "deps"):
        assert f"\n  {verb}" not in result.stdout