"""E2E —— alias.ref：按文件名主干运行别名基础目录里的别名文件"""


def test_ref_named_file_runs_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    r = runner.run("alias.ref.ops", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_ref_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})

    r = runner.run("alias.ref.ops", "dev", "build", "hello", "--flag")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_ref_anonymous_runs_anonymous_file(runner):
    runner.prepare_alias_json("", {"build": "echo anon"})

    r = runner.run("alias.ref", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_ref_works_under_cli_prefix(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    r = runner.run("cli.alias.ref.ops", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_ref_group_lists_sub_aliases(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})

    r = runner.run("alias.ref.ops", "dev")

    assert r.returncode == 0, r.stderr
    assert (
        "Usage: byk alias.run ~/.byk/alias/ops.byk.json dev [SUB_ALIAS] [ARGS]..."
        in r.stdout
    )
    assert "build" in r.stdout


def test_ref_has_no_help_function(runner):
    """ref 没有内置 help：base 里的 help 文件照常按 stem 运行"""
    runner.prepare_alias_json("help", {"build": "echo help-file"})

    r = runner.run("alias.ref.help", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "help-file"


def test_ref_missing_file_reports_base_path(runner):
    r = runner.run("alias.ref.nope", "build")

    assert r.returncode == 1
    assert "Alias file not found: ~/.byk/alias/nope.byk.json" in r.stderr


def test_ref_missing_anonymous_file(runner):
    r = runner.run("alias.ref", "build")

    assert r.returncode == 1
    assert "Alias file not found: ~/.byk/alias/.byk.json" in r.stderr


def test_ref_rejects_invalid_stem(runner):
    r = runner.run("alias.ref.a/b", "build")

    assert r.returncode == 1
    assert 'Invalid file name: "a/b"' in r.stderr


def test_ref_does_not_accept_extra_segments(runner):
    r = runner.run("alias.ref.ops.byk", "build")

    assert r.returncode == 1
    assert "Unknown property: byk (on alias.ref.ops)" in r.stderr
    assert "alias.ref.ops has no properties; write arguments after a space" in r.stderr


def test_ref_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1

    r = runner.run("alias.ref.ops", "scratch")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_ref_help_lists_signature_and_description(runner):
    r = runner.run("alias.help")

    assert r.returncode == 0, r.stderr
    assert "alias.ref(...args: string[])" in r.stdout
    assert "Run an alias file in the alias base directory" in r.stdout
    assert (
        "alias.ref.<name> runs <name>.byk.json; alias.ref runs the anonymous file .byk.json"
        in r.stdout
    )


def test_ref_completes_base_stems_and_keys(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"prod": "echo prod"}})
    runner.prepare_alias_json("other", {"x": "echo x"})
    runner.prepare_alias_json("", {"anon": "echo anon"})

    stems = runner.run("cli.completion.candidates", "alias.ref.")
    assert stems.returncode == 0, stems.stderr
    assert stems.stdout.splitlines() == ["alias.ref.ops", "alias.ref.other"]

    keys = runner.run("cli.completion.candidates", "alias.ref.ops", "")
    assert keys.returncode == 0, keys.stderr
    assert keys.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("cli.completion.candidates", "alias.ref.ops", "dev", "")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["prod"]

    anonymous = runner.run("cli.completion.candidates", "alias.ref", "")
    assert anonymous.returncode == 0, anonymous.stderr
    assert anonymous.stdout.splitlines() == ["anon"]
