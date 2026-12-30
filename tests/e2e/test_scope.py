"""E2E —— 文件作用域：`alias.run <path>` 之后按空格寻址"""


def test_scope_leaf_executes(runner):
    path = runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias.run", str(path), "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_scope_nested_leaf_and_args(runner):
    path = runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("alias.run", str(path), "dev", "build", "hello", "--flag")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_scope_group_lists_sub_aliases(runner):
    path = runner.prepare_alias_json(
        "ops",
        {
            "dev": {
                "build": {"--cmd": "echo build", "--desc": "Build"},
                "test": {"unit": "echo unit"},
            }
        },
    )
    r = runner.run("alias.run", str(path), "dev")
    assert r.returncode == 0, r.stderr
    assert (
        "Usage: byk alias.run ~/.byk/alias/ops.byk.json dev [SUB_ALIAS] [ARGS]..."
        in r.stdout
    )
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_scope_file_root_lists_every_alias(runner):
    path = runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"test": "echo t"}})
    r = runner.run("alias.run", str(path))
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias.run ~/.byk/alias/ops.byk.json [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout
    assert "dev" in r.stdout


def test_scope_group_help_flags_are_alias_tokens(runner):
    path = runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("alias.run", str(path), "dev", flag)
        assert r.returncode == 1
        assert r.stdout == ""
        assert (
            f"Alias not found in ~/.byk/alias/ops.byk.json: dev {flag}" in r.stderr
        )


def test_scope_group_child_named_help_flag_runs(runner):
    path = runner.prepare_alias_json(
        "ops", {"dev": {"--help": "echo long-help", "-h": "echo short-help"}}
    )
    for flag, expected in (("--help", "long-help"), ("-h", "short-help")):
        r = runner.run("alias.run", str(path), "dev", flag)
        assert r.returncode == 0, r.stderr
        assert r.stdout.strip() == expected


def test_scope_leaf_keeps_help_flag_as_argument(runner):
    path = runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("alias.run", str(path), "hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_scope_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("alias.run", str(tmp_path), "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_scope_accepts_suffixless_and_tilde_paths(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})

    suffixless = runner.run("alias.run", "~/.byk/alias/ops", "build")
    assert suffixless.returncode == 0, suffixless.stderr
    assert suffixless.stdout.strip() == "build"

    relative = runner.run("alias.run", "ops", "build", cwd=str(runner.byk_dir / "alias"))
    assert relative.returncode == 0, relative.stderr
    assert relative.stdout.strip() == "build"


def test_scope_does_not_fall_back_to_merged(runner):
    path = runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("alias.run", str(path), "build")
    assert r.returncode == 1
    assert "Alias not found in ~/.byk/alias/ops.byk.json: build" in r.stderr
    assert "public" not in r.stdout


def test_scope_miss_suggests_siblings(runner):
    path = runner.prepare_alias_json("ops", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})
    r = runner.run("alias.run", str(path), "deploy", "prd")
    assert r.returncode == 1
    assert "Alias not found in ~/.byk/alias/ops.byk.json: deploy prd" in r.stderr
    assert "alias.run ~/.byk/alias/ops.byk.json deploy prod" in r.stderr


def test_scope_reaches_private_aliases(runner):
    path = runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1
    r = runner.run("alias.run", str(path), "scratch")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_scope_missing_file(runner):
    missing = runner.byk_dir / "alias" / "nope.byk.json"
    r = runner.run("alias.run", str(missing), "build")
    assert r.returncode == 1
    assert "alias file not found" in r.stderr


def test_scope_requires_a_path(runner):
    r = runner.run("alias.run")
    assert r.returncode == 1
    assert "alias.run is missing required parameters: path" in r.stderr


def test_scope_empty_path_is_rejected(runner):
    r = runner.run("alias.run", "", "build")
    assert r.returncode == 1
    assert "alias file path must not be empty" in r.stderr


def test_dotted_form_is_gone(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 1
    assert "Unknown object: alias@ops" in r.stderr


def test_scope_child_keys_are_completed(runner):
    path = runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run(
        "cli.completion.candidates", "--after-space", "alias.run", str(path), "dev"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "test"]


def test_scope_value_completes_file_paths(runner):
    runner.prepare_alias_json("ops", {"build": "echo b"})
    r = runner.run("cli.completion.candidates", "--after-space", "alias.run")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["\x01files"]
