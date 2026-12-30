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
