"""E2E —— 文件地址：首词 `<domain@file>` 之后按空格寻址"""


def test_address_leaf_executes(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_address_nested_leaf_and_args(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build ${...args}"}})
    r = runner.run("alias@ops", "dev", "build", "hello", "--flag")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build hello --flag"


def test_address_separator_double_dash_is_optional(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    r = runner.run("alias@ops", "--", "dev", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_address_group_lists_sub_aliases(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "dev": {
                "build": {"--cmd": "echo build", "--desc": "Build"},
                "test": {"unit": "echo unit"},
            }
        },
    )
    r = runner.run("alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "Sub Aliases:" in r.stdout
    assert "build" in r.stdout
    assert "test" in r.stdout
    assert "Build" in r.stdout


def test_address_file_root_lists_every_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"test": "echo t"}})
    r = runner.run("alias@ops")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk alias@ops [SUB_ALIAS] [ARGS]..." in r.stdout
    assert "build" in r.stdout
    assert "dev" in r.stdout


def test_address_group_help_flags(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo build"}})
    for flag in ("-h", "--help"):
        r = runner.run("alias@ops", "dev", flag)
        assert r.returncode == 0, r.stderr
        assert "Usage: byk alias@ops dev [SUB_ALIAS] [ARGS]..." in r.stdout


def test_address_leaf_keeps_help_flag_as_argument(runner):
    runner.prepare_alias_json("ops", {"hello": "echo hello ${...args}"})
    r = runner.run("alias@ops", "hello", "-h")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "hello -h"


def test_address_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text('{"build": "echo anon"}', encoding="utf-8")
    r = runner.run("work@", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "anon"


def test_address_abbreviated_domain(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("a@ops", "build")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "build"


def test_address_does_not_fall_back_to_merged(runner):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    runner.prepare_alias_json("public", {"build": "echo public"})
    r = runner.run("alias@ops", "build")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: build" in r.stderr
    assert "public" not in r.stdout


def test_address_miss_suggests_siblings(runner):
    runner.prepare_alias_json("ops", {"deploy": {"prod": "echo prod", "dev": "echo dev"}})
    r = runner.run("alias@ops", "deploy", "prd")
    assert r.returncode == 1
    assert "Alias not found in alias@ops: deploy prd" in r.stderr
    assert "alias@ops deploy prod" in r.stderr


def test_address_reaches_private_aliases(runner):
    runner.prepare_alias_json(
        "ops", {"scratch": {"--private": True, "--cmd": "echo scratch"}}
    )
    assert runner.run("scratch").returncode == 1
    r = runner.run("alias@ops", "scratch")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "scratch"


def test_address_missing_file(runner):
    r = runner.run("alias@nope", "build")
    assert r.returncode == 1
    assert "Alias file not found: alias@nope" in r.stderr


def test_first_token_without_at_is_a_merged_alias(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("ops", "build")
    assert r.returncode == 1
    assert "Alias not found: ops build" in r.stderr


def test_address_without_a_domain_is_invalid(runner):
    r = runner.run("@ops", "build")
    assert r.returncode == 1
    assert "Invalid file address: @ops" in r.stderr


def test_address_with_an_unknown_domain_is_reported(runner):
    r = runner.run("nope@ops", "build")
    assert r.returncode == 1
    assert "Unknown domain: nope" in r.stderr
    assert "work@" in r.stderr
    assert "alias@" in r.stderr


def test_ambiguous_domain_prefix_is_reported(runner, tmp_path):
    for name in ("abc", "abcde"):
        (tmp_path / name).mkdir()
    runner.set_config(
        {
            "domains": {
                "abc": {"path": str(tmp_path / "abc")},
                "abcde": {"path": str(tmp_path / "abcde")},
            }
        }
    )
    r = runner.run("ab@x", "build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Ambiguous domain" in r.stderr
    assert "abc" in r.stderr
    assert "abcde" in r.stderr


def test_scope_option_is_gone(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("--scope", "alias@ops", "build")
    assert r.returncode == 1
    assert "Unknown option: --scope" in r.stderr


def test_double_dash_keeps_the_address_literal(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("--", "alias@ops", "build")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr


def test_dotted_form_is_gone(runner):
    runner.prepare_alias_json("ops", {"build": "echo build"})
    r = runner.run("alias@ops.build")
    assert r.returncode == 1
    assert "Invalid file address" in r.stderr


def test_address_child_keys_are_completed(runner):
    runner.prepare_alias_json("ops", {"dev": {"build": "echo b", "test": "echo t"}})
    r = runner.run("-c", "completion", "candidates", "--after-space", "alias@ops", "dev")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "test"]


def test_first_word_completes_file_addresses(runner):
    runner.prepare_alias_json("ops", {"build": "echo b"})
    # 首词地址与别名并列；补到 `@` 为止，文件 key 留给下一次 TAB
    r = runner.run("-c", "completion", "candidates", "--after-space")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "work@" in lines
    assert "alias@" in lines

    r = runner.run("-c", "completion", "candidates", "alias@o")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["alias@ops"]
