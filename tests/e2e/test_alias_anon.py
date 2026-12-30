"""E2E —— alias.anon：运行别名基础目录下匿名文件里的别名"""


def test_anon_runs_anonymous_file(runner):
    runner.prepare_alias_json("", {"build": "echo anon"})

    r = runner.run("alias.anon", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_anon_nested_leaf_and_args(runner):
    runner.prepare_alias_json("", {"dev": {"build": "echo build ${...args}"}})

    r = runner.run("alias.anon", "dev", "build", "hello", "--flag")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_anon_works_under_cli_prefix(runner):
    runner.prepare_alias_json("", {"build": "echo anon"})

    r = runner.run("cli.alias.anon", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_anon_missing_file_reports_base_path(runner):
    r = runner.run("alias.anon", "build")

    assert r.returncode == 1
    assert "Alias file not found: ~/.byk/alias/.byk.json" in r.stderr


def test_anon_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1

    r = runner.run("alias.anon", "scratch")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_anon_help_lists_signature_and_description(runner):
    r = runner.run("alias.help")

    assert r.returncode == 0, r.stderr
    assert "alias.anon(...args: string[])" in r.stdout
    assert "Run an alias from the anonymous alias file in the base directory" in r.stdout


def test_anon_completes_anonymous_file_keys(runner):
    runner.prepare_alias_json("", {"build": "echo build", "dev": {"prod": "echo prod"}})

    keys = runner.run("cli.completion.candidates", "alias.anon", "")
    assert keys.returncode == 0, keys.stderr
    assert keys.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("cli.completion.candidates", "alias.anon", "dev", "")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["prod"]

    prefix = runner.run("cli.completion.candidates", "alias.an")
    assert prefix.returncode == 0, prefix.stderr
    assert prefix.stdout.splitlines() == ["alias.anon"]


def test_anon_object_creates_and_edits_the_anonymous_file(runner):
    created = runner.run("alias.anon.init")
    assert created.returncode == 0, created.stderr
    path = runner.byk_dir / "alias" / ".byk.json"
    assert path.read_text() == "{}\n"

    set_result = runner.run("alias.anon.set", "build", "--cmd", "echo anon")
    assert set_result.returncode == 0, set_result.stderr
    assert "build" in path.read_text()

    run_result = runner.run("alias.anon", "build")
    assert run_result.returncode == 0, run_result.stderr
    assert run_result.stdout.strip() == "anon"

    json_result = runner.run("alias.anon.json")
    assert json_result.returncode == 0, json_result.stderr
    assert '"build"' in json_result.stdout

    destroyed = runner.run("alias.anon.destroy", "--yes")
    assert destroyed.returncode == 0, destroyed.stderr
    assert not path.exists()


def test_anon_help_prints_static_signatures(runner):
    index = runner.run("alias.anon.help")
    assert index.returncode == 0, index.stderr
    assert index.stdout.splitlines() == [
        "# Commands for this alias file; same as the subcommands of alias.file",
        "alias.anon.init(...args: string[])",
        "alias.anon.destroy(...args: string[])",
        "alias.anon.clear(...args: string[])",
        "alias.anon.set(...args: string[])",
        "alias.anon.remove(...args: string[])",
        "alias.anon.json(...args: string[])",
        "alias.anon.path(...args: string[])",
        "alias.anon.rename(...args: string[])",
        "alias.anon.clone(...args: string[])",
        "alias.anon.merge(...args: string[])",
        "alias.anon.link(...args: string[])",
        "alias.anon.help()",
    ]

    rejected = runner.run("alias.anon.help", "set")
    assert rejected.returncode == 1
    assert 'alias.anon.help takes no arguments, got "set"' in rejected.stderr
    assert "Hint: run `byk alias.anon.set -h` for details" in rejected.stderr

    flag = runner.run("alias.anon.set", "-h")
    assert flag.returncode == 0, flag.stderr
    assert "Usage: byk alias.anon set [OPTIONS] [key]" in flag.stdout


def test_anon_group_lists_sub_aliases_with_anon_entry(runner):
    runner.prepare_alias_json("", {"dev": {"build": "echo build"}})

    r = runner.run("alias.anon", "dev")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias.anon dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout


def test_anon_help_flag_is_an_alias_token_not_group_help(runner):
    runner.prepare_alias_json("", {"dev": {"build": "echo build"}})

    for flag in ("-h", "--help"):
        r = runner.run("alias.anon", flag)
        assert r.returncode == 1
        assert r.stdout == ""
        assert f"Alias not found in ~/.byk/alias/.byk.json: {flag}" in r.stderr

    bare = runner.run("alias.anon")
    assert bare.returncode == 0, bare.stderr
    assert "Usage: byk alias.anon [SUB_ALIAS] [ARGS]..." in bare.stdout


def test_anon_miss_suggests_with_anon_entry(runner):
    runner.prepare_alias_json("", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})

    r = runner.run("alias.anon", "deploy", "prd")

    assert r.returncode == 1
    assert "Alias not found in ~/.byk/alias/.byk.json: deploy prd" in r.stderr
    assert "alias.anon deploy prod" in r.stderr
    assert "~/.byk/alias/.byk.json deploy prod" not in r.stderr


def test_anon_command_completion(runner):
    runner.prepare_alias_json("", {"build": "echo build"})

    commands = runner.run("cli.completion.candidates", "alias.anon.")
    assert commands.returncode == 0, commands.stderr
    assert commands.stdout.splitlines() == [
        "alias.anon.clear",
        "alias.anon.clone",
        "alias.anon.destroy",
        "alias.anon.help",
        "alias.anon.init",
        "alias.anon.json",
        "alias.anon.link",
        "alias.anon.merge",
        "alias.anon.path",
        "alias.anon.remove",
        "alias.anon.rename",
        "alias.anon.set",
    ]

    keys = runner.run("cli.completion.candidates", "alias.anon.set", "")
    assert keys.returncode == 0, keys.stderr
    assert keys.stdout.splitlines() == ["build"]
