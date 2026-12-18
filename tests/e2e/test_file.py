import json
import os

from .yaml_lite import loads as load_yaml


def test_init_alias_creates_dir_and_file(runner):
    result = runner.run("-c", "file", "alias@ops", "init")

    assert result.returncode == 0
    assert result.stdout == ""
    assert "Created" in result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.yml").read_text() == "{}\n"


def test_init_alias_existing_file_is_not_overwritten(runner):
    path = runner.prepare_alias_file("ops", '{"keep": true}')

    result = runner.run("-c", "file", "alias@ops", "init")

    assert result.returncode == 1
    assert "already exists" in result.stderr.lower()
    assert path.read_text() == '{"keep": true}'


def test_init_local_uses_cwd_without_creating_home(runner, tmp_path):
    result = runner.run("-c", "file", "work@ops", "init", cwd=str(tmp_path))

    assert result.returncode == 0
    assert (tmp_path / "ops.byk.yml").read_text() == "{}\n"
    assert not runner.byk_dir.exists()


def test_init_anonymous_files(runner, tmp_path):
    alias_result = runner.run("-c", "file", "alias@", "init", cwd=str(tmp_path))
    local_result = runner.run("-c", "file", "work@", "init", cwd=str(tmp_path))

    assert alias_result.returncode == 0
    assert local_result.returncode == 0
    assert (runner.byk_dir / "alias" / ".byk.yml").read_text() == "{}\n"
    assert (tmp_path / ".byk.yml").read_text() == "{}\n"


def test_init_link_accepts_alias_name(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("-c", "file", "alias@ops", "init", "--link", "alias@src")

    assert result.returncode == 0
    path = runner.byk_dir / "alias" / "ops.byk.yml"
    assert os.path.realpath(load_yaml(path.read_text(encoding="utf-8"))) == os.path.realpath(source)


def test_init_rejects_arguments(runner):
    result = runner.run("-c", "file", "alias@ops", "init", "extra")

    assert result.returncode == 1
    assert "accepts only --link" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.yml").exists()


def test_init_rejects_invalid_name(runner, tmp_path):
    result = runner.run("-c", "file", "work@a/b", "init", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Invalid file name" in result.stderr


def test_unknown_verb_lists_available_commands_and_alias_hint(runner):
    result = runner.run("-c", "file", "alias@ops", "explode")

    assert result.returncode == 1
    assert 'Unknown command: "explode"' in result.stderr
    assert "init" in result.stderr
    assert "Hint: to run an alias from this file, use --scope alias@ops <key>" in result.stderr


def test_exact_alias_named_after_a_verb(runner):
    runner.prepare_alias_json("ops", {"init": "echo user-init"})

    result = runner.run("--scope", "alias@ops", "init")

    assert result.returncode == 0
    assert "user-init" in result.stdout


def test_file_without_a_command_prints_help(runner):
    result = runner.run("-c", "file", "alias@ops")

    assert result.returncode == 0
    assert result.stderr == ""
    assert "Usage: byk -c file alias@ops [OPTIONS] [COMMAND] [ARGS]..." in result.stdout
    assert "Options:" in result.stdout
    assert "Commands:" in result.stdout
    assert any(line.startswith("  init ") for line in result.stdout.splitlines())
    assert "Unrecognized" not in result.stderr


def test_file_without_a_target_lists_the_addresses(runner):
    bare = runner.run("-c", "file")
    flag = runner.run("-c", "file", "-h")

    assert bare.returncode == 0
    assert bare.stderr == ""
    assert bare.stdout == flag.stdout
    assert "Usage: byk -c file <TARGET> [OPTIONS] [COMMAND] [ARGS]..." in bare.stdout
    assert "  work@<name>" in bare.stdout
    assert "  alias@<name>" in bare.stdout
    # `config` / `completion` 与 `file` 平级，不是它的目标
    assert "  config " not in bare.stdout
    assert "  init" in bare.stdout


def test_bare_file_token_runs_nothing(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    result = runner.run("alias@ops")

    assert result.returncode == 1
    assert "Unrecognized command or alias: alias@ops" in result.stderr


def test_help_flags_match_the_bare_form(runner):
    bare = runner.run("-c", "file", "alias@ops")
    long_flag = runner.run("-c", "file", "alias@ops", "--help")
    short_flag = runner.run("-c", "file", "alias@ops", "-h")

    assert long_flag.returncode == 0
    assert long_flag.stdout == bare.stdout
    assert short_flag.returncode == 0
    assert short_flag.stdout == bare.stdout


def test_help_flag_after_verb_shows_verb_help(runner):
    result = runner.run("-c", "file", "alias@ops", "init", "-h")

    assert result.returncode == 0
    assert "Usage: byk -c file alias@ops init [OPTIONS]" in result.stdout
    assert "Create this alias file" in result.stdout
    assert "--link" in result.stdout


def test_complete_offers_verbs_after_file_token(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    verbs = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "")

    assert verbs.returncode == 0
    assert "init" in verbs.stdout.splitlines()
    assert "build" not in verbs.stdout.splitlines()


def test_resolve_rejects_the_file_command_without_creating_file(runner):
    result = runner.run("-c", "resolve", "file", "alias@ops", "init")

    assert result.returncode == 1
    assert "Unrecognized command or alias" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.yml").exists()


def test_main_help_offers_the_command_option_not_a_command_section(runner):
    result = runner.run("-h")

    assert result.returncode == 0
    assert "Usage: byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]..." in result.stdout
    assert "-c <COMMAND>" in result.stdout
    # 空合并空间整段不出：内置命令只出现在选项里，占不到别名段
    assert "Aliases:" not in result.stdout