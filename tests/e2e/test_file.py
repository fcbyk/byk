import json
import os


def test_init_alias_creates_dir_and_file(runner):
    result = runner.run("alias@ops.init")

    assert result.returncode == 0
    assert result.stdout == ""
    assert "Created" in result.stderr
    assert (runner.alias_dir / "ops.byk.json").read_text() == "{}\n"


def test_init_alias_existing_file_is_not_overwritten(runner):
    path = runner.prepare_alias_file("ops", '{"keep": true}')

    result = runner.run("alias@ops.init")

    assert result.returncode == 1
    assert "already exists" in result.stderr.lower()
    assert path.read_text() == '{"keep": true}'


def test_init_local_uses_cwd_without_creating_home(runner, tmp_path):
    result = runner.run("work@ops.init", cwd=str(tmp_path))

    assert result.returncode == 0
    assert (tmp_path / "ops.byk.json").read_text() == "{}\n"
    assert not runner.fcbyk_home.exists()


def test_init_anonymous_files(runner, tmp_path):
    alias_result = runner.run("alias@.init", cwd=str(tmp_path))
    local_result = runner.run("work@.init", cwd=str(tmp_path))

    assert alias_result.returncode == 0
    assert local_result.returncode == 0
    assert (runner.alias_dir / ".byk.json").read_text() == "{}\n"
    assert (tmp_path / ".byk.json").read_text() == "{}\n"


def test_init_link_accepts_alias_name(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias@ops.init", "--link", "alias@src")

    assert result.returncode == 0
    path = runner.alias_dir / "ops.byk.json"
    assert json.loads(path.read_text()) == os.path.realpath(source)


def test_init_rejects_arguments(runner):
    result = runner.run("alias@ops.init", "extra")

    assert result.returncode == 1
    assert "accepts only --link" in result.stderr
    assert not (runner.alias_dir / "ops.byk.json").exists()


def test_init_rejects_invalid_name(runner, tmp_path):
    result = runner.run("work@a/b.init", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Invalid file name" in result.stderr


def test_unknown_verb_lists_available_commands_and_alias_hint(runner):
    result = runner.run("alias@ops.explode")

    assert result.returncode == 1
    assert 'Unknown method: "explode"' in result.stderr
    assert "init" in result.stderr
    assert "Hint: to run an alias from this file, use alias@ops <key>" in result.stderr


def test_exact_alias_named_after_a_verb(runner):
    runner.prepare_alias_json("ops", {"init": "echo user-init"})

    result = runner.run("alias@ops", "init")

    assert result.returncode == 0
    assert "user-init" in result.stdout


def test_file_help_prints_the_command_table(runner):
    result = runner.run("alias@ops.help")

    assert result.returncode == 0
    assert result.stderr == ""
    assert "Methods for this alias file." in result.stdout
    assert "Usage: byk alias@ops.<method> [OPTIONS] [ARGS]..." in result.stdout
    assert "Methods:" in result.stdout
    assert any(line.startswith("  init ") for line in result.stdout.splitlines())
    assert "Alias not found" not in result.stderr


def test_file_builtin_is_gone(runner):
    for args in (
        [".file"],
        [".file", "-h"],
        [".file", "alias@ops"],
        [".file", "alias@ops", "init"],
    ):
        result = runner.run(*args)
        assert result.returncode == 1
        assert "Unknown command: file (run `byk .help` to list them)" in result.stderr


def test_bare_file_token_runs_nothing(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    result = runner.run("alias@ops")

    assert result.returncode == 0
    assert "Usage: byk alias@ops [SUB_ALIAS]... [ARGS]..." in result.stdout
    assert "  build  echo build" in result.stdout


def test_help_flags_match_the_bare_form(runner):
    bare = runner.run("alias@ops.help")
    dot = runner.run("alias@ops.")
    long_flag = runner.run("alias@ops.help", "--help")
    short_flag = runner.run("alias@ops.help", "-h")

    assert dot.returncode == 0
    assert dot.stdout == bare.stdout
    assert long_flag.returncode == 0
    assert long_flag.stdout == bare.stdout
    assert short_flag.returncode == 0
    assert short_flag.stdout == bare.stdout


def test_help_flag_after_verb_shows_verb_help(runner):
    result = runner.run("alias@ops.init", "-h")

    assert result.returncode == 0
    assert "Usage: byk alias@ops.init [OPTIONS]" in result.stdout
    assert "Create this alias file" in result.stdout
    assert "--link" in result.stdout


def test_complete_offers_verbs_after_file_token(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    verbs = runner.run(".completion", "candidates", "alias@ops.")

    assert verbs.returncode == 0
    assert "alias@ops.init" in verbs.stdout.splitlines()
    assert "alias@ops.help" in verbs.stdout.splitlines()
    assert "build" not in verbs.stdout.splitlines()


def test_preview_reports_the_file_command_as_not_an_alias(runner):
    result = runner.run(".preview", "file", "alias@ops", "init")

    assert result.returncode == 0, result.stderr
    assert "Alias not found" in json.loads(result.stdout)
    assert not (runner.alias_dir / "ops.byk.json").exists()


def test_main_help_has_no_command_section(runner):
    result = runner.run("-h", cwd=str(runner.home))

    assert result.returncode == 0
    assert "Usage: byk [OPTIONS] [ALIAS] [SUB_ALIAS]... [ARGS]..." in result.stdout
    assert "More help: byk .help <command | concept>" in result.stdout
    # 快速帮助只留一行主用法；文件地址与点命令的说明在 `.help` 里
    assert "byk <DOMAIN@NAME>" not in result.stdout
    assert "byk .<COMMAND>" not in result.stdout
    assert "Commands:" not in result.stdout
    assert "-c" not in result.stdout
    assert "Aliases:" not in result.stdout