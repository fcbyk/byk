"""E2E —— ref / alias.ref：按文件名主干运行别名基础目录里的别名文件"""


def test_ref_named_file_runs_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    r = runner.run("ref.ops", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_ref_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})

    r = runner.run("ref.ops", "dev", "build", "hello", "--flag")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_ref_works_under_alias_and_cli_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    for object_path in ("alias.ref.ops", "cli.alias.ref.ops"):
        r = runner.run(object_path, "build")
        assert r.returncode == 0, r.stderr
        assert r.stdout.strip() == "build"


def test_ref_group_lists_sub_aliases(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})

    r = runner.run("ref.ops", "dev")

    assert r.returncode == 0, r.stderr
    assert (
        "Usage: byk alias.run ~/.byk/alias/ops.byk.json dev [SUB_ALIAS] [ARGS]..."
        in r.stdout
    )
    assert "build" in r.stdout


def test_ref_has_no_help_function(runner):
    """ref 没有内置 help：base 里的 help 文件照常按 stem 运行"""
    runner.prepare_alias_json("help", {"build": "echo help-file"})

    r = runner.run("ref.help", "build")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "help-file"


def test_ref_missing_file_reports_base_path(runner):
    r = runner.run("ref.nope", "build")

    assert r.returncode == 1
    assert "Alias file not found: ~/.byk/alias/nope.byk.json" in r.stderr


def test_ref_is_an_object_without_parens(runner):
    r = runner.run("alias.ref")
    assert r.returncode == 1
    assert "alias.ref is an object, not a function" in r.stderr

    r = runner.run("ref.", "build")
    assert r.returncode == 1
    assert "Missing property name after ref." in r.stderr


def test_ref_rejects_invalid_stem(runner):
    r = runner.run("ref.a/b", "build")

    assert r.returncode == 1
    assert 'Invalid file name: "a/b"' in r.stderr


def test_ref_does_not_accept_extra_segments(runner):
    r = runner.run("ref.ops.byk", "build")

    assert r.returncode == 1
    assert "Unknown property: byk (on ref.ops)" in r.stderr
    assert "ref.ops has no properties; write arguments after a space" in r.stderr


def test_ref_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1

    r = runner.run("ref.ops", "scratch")

    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_ref_help_lists_object_and_description(runner):
    r = runner.run("alias.help")

    assert r.returncode == 0, r.stderr
    assert "alias.ref\n" in r.stdout
    assert "alias.ref(" not in r.stdout
    assert "Access alias files in the alias base directory through ref" in r.stdout
    assert "ref.<name> runs <name>.byk.json" in r.stdout


def test_ref_completes_base_stems_and_keys(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"prod": "echo prod"}})
    runner.prepare_alias_json("other", {"x": "echo x"})
    runner.prepare_alias_json("", {"anon": "echo anon"})

    stems = runner.run("cli.completion.candidates", "ref.")
    assert stems.returncode == 0, stems.stderr
    assert stems.stdout.splitlines() == ["ref.ops", "ref.other"]

    alias_stems = runner.run("cli.completion.candidates", "alias.ref.")
    assert alias_stems.returncode == 0, alias_stems.stderr
    assert alias_stems.stdout.splitlines() == ["alias.ref.ops", "alias.ref.other"]

    keys = runner.run("cli.completion.candidates", "ref.ops", "")
    assert keys.returncode == 0, keys.stderr
    assert keys.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("cli.completion.candidates", "ref.ops", "dev", "")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["prod"]
