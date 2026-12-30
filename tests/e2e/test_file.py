import json
import os


def test_init_alias_creates_dir_and_file(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "init")

    assert result.returncode == 0
    assert result.stdout == ""
    assert "Created" in result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_text() == "{}\n"


def test_init_alias_existing_file_is_not_overwritten(runner):
    path = runner.prepare_alias_file("ops", '{"keep": true}')

    result = runner.run("alias.file", runner.alias_file("ops"), "init")

    assert result.returncode == 1
    assert "already exists" in result.stderr.lower()
    assert path.read_text() == '{"keep": true}'


def test_init_anonymous_file(runner):
    result = runner.run("alias.file", runner.alias_file(""), "init")

    assert result.returncode == 0
    assert (runner.byk_dir / "alias" / ".byk.json").read_text() == "{}\n"


def test_init_link_accepts_local_path(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "init", "--link", str(source))

    assert result.returncode == 0
    path = runner.byk_dir / "alias" / "ops.byk.json"
    assert json.loads(path.read_text()) == os.path.realpath(source)


def test_init_rejects_arguments(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "init", "extra")

    assert result.returncode == 1
    assert "accepts only --link" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_init_rejects_non_alias_paths(runner):
    for token in ("notes.txt", "hello.sdf"):
        result = runner.run("alias.file", token, "init")

        assert result.returncode == 1, token
        assert "not an alias file" in result.stderr, token


def test_unknown_verb_lists_available_commands_and_alias_hint(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "explode")

    assert result.returncode == 1
    assert 'Unknown command: "explode"' in result.stderr
    assert "init" in result.stderr
    assert "Hint: to run an alias from this file, use `byk alias.run <file> <key>`" in result.stderr


def test_exact_alias_named_after_a_verb(runner):
    path = runner.prepare_alias_json("ops", {"init": "echo user-init"})

    result = runner.run("alias.run", str(path), "init")

    assert result.returncode == 0
    assert "user-init" in result.stdout


def test_file_without_a_command_prints_help(runner):
    result = runner.run("alias.file", runner.alias_file("ops"))

    assert result.returncode == 0
    assert result.stderr == ""
    assert (
        "Usage: byk alias.file ~/.byk/alias/ops.byk.json [OPTIONS] [COMMAND] [ARGS]..."
        in result.stdout
    )
    assert "Options:" in result.stdout
    assert "Commands:" in result.stdout
    assert any(line.startswith("  init ") for line in result.stdout.splitlines())
    assert "Alias not found" not in result.stderr


def test_file_without_a_target_lists_the_targets(runner):
    bare = runner.run("alias.file")
    flag = runner.run("alias.file", "-h")

    assert bare.returncode == 0
    assert bare.stderr == ""
    assert bare.stdout == flag.stdout
    assert "Usage: byk alias.file <TARGET> [OPTIONS] [COMMAND] [ARGS]..." in bare.stdout
    assert "Base:" not in bare.stdout
    assert (
        "Path to an alias file; .byk.json may be omitted, and a directory means its .byk.json"
        in bare.stdout
    )
    assert "work@<name>" not in bare.stdout
    assert "alias@<name>" not in bare.stdout
    # `config` / `completion` 与 `file` 平级，不是它的目标
    assert "  config " not in bare.stdout
    assert "  init" in bare.stdout


def test_bare_file_token_runs_nothing(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    result = runner.run("alias@ops")

    assert result.returncode == 1
    assert "Alias not found: alias@ops" in result.stderr


def test_help_flags_match_the_bare_form(runner):
    bare = runner.run("alias.file", runner.alias_file("ops"))
    long_flag = runner.run("alias.file", runner.alias_file("ops"), "--help")
    short_flag = runner.run("alias.file", runner.alias_file("ops"), "-h")

    assert long_flag.returncode == 0
    assert long_flag.stdout == bare.stdout
    assert short_flag.returncode == 0
    assert short_flag.stdout == bare.stdout


def test_help_flag_after_verb_shows_verb_help(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "init", "-h")

    assert result.returncode == 0
    assert (
        "Usage: byk alias.file ~/.byk/alias/ops.byk.json init [OPTIONS]"
        in result.stdout
    )
    assert "Create this alias file" in result.stdout
    assert "--link" in result.stdout


def test_complete_offers_verbs_after_target(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    verbs = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "")

    assert verbs.returncode == 0
    assert "init" in verbs.stdout.splitlines()
    assert "build" not in verbs.stdout.splitlines()


def test_resolve_rejects_the_file_command_without_creating_file(runner):
    result = runner.run("alias.resolve", "file", "ops", "init")

    assert result.returncode == 1
    assert "alias file not found" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_main_help_has_no_command_option_section(runner):
    result = runner.run("-h", cwd=str(runner.home))

    assert result.returncode == 0
    assert "Usage: byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]..." in result.stdout
    assert "-c <COMMAND>" not in result.stdout
    assert "--scope" not in result.stdout
    # 空合并空间整段不出
    assert "Aliases:" not in result.stdout
