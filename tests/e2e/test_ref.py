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
    assert "Usage: byk ref.ops dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout


def test_ref_file_root_lists_sub_aliases(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    r = runner.run("ref.ops")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk ref.ops [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout


def test_ref_help_flag_is_an_alias_token(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})

    for flag in ("-h", "--help"):
        r = runner.run("ref.ops", "dev", flag)

        assert r.returncode == 1
        assert r.stdout == ""
        assert f"Alias not found in ~/.byk/alias/ops.byk.json: dev {flag}" in r.stderr


def test_ref_miss_suggests_with_ref_entry(runner):
    runner.prepare_alias_json("ops", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})

    r = runner.run("ref.ops", "deploy", "prd")

    assert r.returncode == 1
    assert "Alias not found in ~/.byk/alias/ops.byk.json: deploy prd" in r.stderr
    assert "ref.ops deploy prod" in r.stderr
    assert "~/.byk/alias/ops.byk.json deploy prod" not in r.stderr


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
    assert (
        "Available properties: init, destroy, clear, set, remove, json, path, rename, clone, merge, link, help"
        in r.stderr
    )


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


def test_ref_object_creates_and_edits_the_file(runner):
    created = runner.run("ref.ops.init")
    assert created.returncode == 0, created.stderr
    assert "Created" in created.stderr
    path = runner.byk_dir / "alias" / "ops.byk.json"
    assert path.read_text() == "{}\n"

    set_result = runner.run("ref.ops.set", "build", "--cmd", "echo build")
    assert set_result.returncode == 0, set_result.stderr
    assert "build" in path.read_text()

    run_result = runner.run("ref.ops", "build")
    assert run_result.returncode == 0, run_result.stderr
    assert run_result.stdout.strip() == "build"

    json_result = runner.run("ref.ops.json")
    assert json_result.returncode == 0, json_result.stderr
    assert '"build"' in json_result.stdout

    path_result = runner.run("ref.ops.path")
    assert path_result.returncode == 0, path_result.stderr
    assert path_result.stdout.strip().endswith("ops.byk.json")

    removed = runner.run("ref.ops.remove", "build")
    assert removed.returncode == 0, removed.stderr
    assert "build" not in path.read_text()

    destroyed = runner.run("ref.ops.destroy", "--yes")
    assert destroyed.returncode == 0, destroyed.stderr
    assert not path.exists()


def test_ref_works_under_alias_mount_for_commands(runner):
    created = runner.run("alias.ref.ops.init")
    assert created.returncode == 0, created.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_ref_help_prints_static_signatures(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    index = runner.run("ref.ops.help")
    assert index.returncode == 0, index.stderr
    assert index.stdout.splitlines() == [
        "# Commands for this alias file; same as the subcommands of alias.file",
        "ref.ops.init(...args: string[])",
        "ref.ops.destroy(...args: string[])",
        "ref.ops.clear(...args: string[])",
        "ref.ops.set(...args: string[])",
        "ref.ops.remove(...args: string[])",
        "ref.ops.json(...args: string[])",
        "ref.ops.path(...args: string[])",
        "ref.ops.rename(...args: string[])",
        "ref.ops.clone(...args: string[])",
        "ref.ops.merge(...args: string[])",
        "ref.ops.link(...args: string[])",
        "ref.ops.help()",
    ]

    missing = runner.run("ref.dff.help")
    assert missing.returncode == 0, missing.stderr
    assert missing.stdout.splitlines()[1] == "ref.dff.init(...args: string[])"

    mounted = runner.run("alias.ref.ops.help")
    assert mounted.returncode == 0, mounted.stderr
    assert mounted.stdout.splitlines()[1] == "ref.ops.init(...args: string[])"

    rejected = runner.run("ref.ops.help", "set")
    assert rejected.returncode == 1
    assert 'ref.ops.help takes no arguments, got "set"' in rejected.stderr
    assert "Hint: run `byk ref.ops.set -h` for details" in rejected.stderr

    flag = runner.run("ref.ops.set", "-h")
    assert flag.returncode == 0, flag.stderr
    assert "Create or update an alias" in flag.stdout
    assert "Usage: byk ref.ops set [OPTIONS] [key]" in flag.stdout


def test_ref_command_prefix_matching(runner):
    created = runner.run("ref.ops.i")
    assert created.returncode == 0, created.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").exists()

    ambiguous = runner.run("ref.ops.c", "--yes")
    assert ambiguous.returncode == 1
    assert "Ambiguous property: c (on ref.ops)" in ambiguous.stderr
    assert "Matches: clear, clone" in ambiguous.stderr


def test_ref_command_and_alias_names_do_not_collide(runner):
    runner.prepare_alias_json("ops", {"set": "echo alias-set"})

    executed = runner.run("ref.ops", "set")
    assert executed.returncode == 0, executed.stderr
    assert executed.stdout.strip() == "alias-set"

    edited = runner.run("ref.ops.set", "build", "--cmd", "echo build")
    assert edited.returncode == 0, edited.stderr
    assert "build" in (runner.byk_dir / "alias" / "ops.byk.json").read_text()


def test_ref_command_missing_file_hints_ref(runner):
    result = runner.run("ref.nope.set", "build", "--cmd", "echo hi")

    assert result.returncode == 1
    assert "File not found" in result.stderr
    assert "byk ref.nope init" in result.stderr


def test_ref_command_completion(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"prod": "echo prod"}})

    commands = runner.run("cli.completion.candidates", "ref.ops.")
    assert commands.returncode == 0, commands.stderr
    assert commands.stdout.splitlines() == [
        "ref.ops.clear",
        "ref.ops.clone",
        "ref.ops.destroy",
        "ref.ops.help",
        "ref.ops.init",
        "ref.ops.json",
        "ref.ops.link",
        "ref.ops.merge",
        "ref.ops.path",
        "ref.ops.remove",
        "ref.ops.rename",
        "ref.ops.set",
    ]

    options = runner.run("cli.completion.candidates", "ref.ops.set", "--")
    assert options.returncode == 0, options.stderr
    assert "--help" in options.stdout.splitlines()
    assert "--cmd" in options.stdout.splitlines()

    keys = runner.run("cli.completion.candidates", "ref.ops.set", "")
    assert keys.returncode == 0, keys.stderr
    assert keys.stdout.splitlines() == ["build", "dev", "dev.prod"]

    help_args = runner.run("cli.completion.candidates", "ref.ops.help", "")
    assert help_args.returncode == 0, help_args.stderr
    assert help_args.stdout.splitlines() == []
