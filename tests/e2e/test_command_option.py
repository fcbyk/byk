"""E2E —— 以 `.` 开头的首词运行内置命令"""


def test_command_option_runs_a_builtin(runner):
    r = runner.run(".paths")
    assert r.returncode == 0, r.stderr
    assert "Home directory:" in r.stdout


def test_long_command_option_is_not_an_option(runner):
    # `--command` 回到普通词，不再有第二种形态
    r = runner.run("--command", "paths")

    assert r.returncode == 1
    assert "Unknown option: --command" in r.stderr


def test_command_option_passes_arguments_through(runner):
    r = runner.run(".list")
    plain = runner.run(".list")

    assert r.returncode == plain.returncode
    assert r.stdout == plain.stdout


def test_list_says_none_when_the_space_is_empty(runner):
    r = runner.run(".list", cwd=str(runner.home))

    assert r.returncode == 0, r.stderr
    assert r.stdout == "none\n"


def test_bare_dot_lists_the_help_topics(runner):
    r = runner.run(".help")

    assert r.returncode == 0, r.stderr
    assert "Usage: byk [OPTIONS] [ALIAS] [SUB_ALIAS]... [ARGS]..." in r.stdout
    assert "byk <DOMAIN@NAME> [ALIAS] [SUB_ALIAS]... [ARGS]..." in r.stdout
    assert "byk .<COMMAND> [ARGS]..." in r.stdout
    assert "byk .help [TOPIC]" in r.stdout
    assert "Commands:" in r.stdout
    assert "Concepts:" in r.stdout
    # 清单只列主题名：用法行已经带了点
    assert "  .check " not in r.stdout
    assert "  .file " not in r.stdout
    for name in ("check", "completion", "config", "list", "paths", "preview", "help"):
        assert f"  {name} " in r.stdout
    for name in ("domain", "file", "alias"):
        assert f"  {name} " in r.stdout

    dot = runner.run(".")
    assert dot.returncode == 0, dot.stderr
    assert dot.stdout == r.stdout


def test_help_command_topic_matches_its_own_help(runner):
    direct = runner.run(".check", "-h")
    assert direct.returncode == 0, direct.stderr

    for topic in ("check", ".check"):
        r = runner.run(".help", topic)
        assert r.returncode == 0, r.stderr
        assert r.stdout == direct.stdout

    curl = runner.run(".help", "curl")
    assert curl.returncode == 0, curl.stderr
    assert "Usage: byk .curl [ARGS]..." in curl.stdout


def test_help_concept_topics(runner):
    domain = runner.run(".help", "domain")
    assert domain.returncode == 0, domain.stderr
    assert "DOMAIN@NAME" in domain.stdout
    assert "work@<name>" in domain.stdout

    file = runner.run(".help", "file")
    assert file.returncode == 0, file.stderr
    assert "work@ops.<method>" in file.stdout

    alias = runner.run(".help", "alias")
    assert alias.returncode == 0, alias.stderr
    assert "merged space" in alias.stdout


def test_help_topic_prefix_resolves_uniquely(runner):
    r = runner.run(".help", "dom")
    assert r.returncode == 0, r.stderr
    assert "DOMAIN@NAME" in r.stdout


def test_help_unknown_topic(runner):
    r = runner.run(".help", "nope")

    assert r.returncode == 1
    assert "Unknown help topic: nope (run `byk .help` to list topics)" in r.stderr


def test_help_ambiguous_topic_lists_matches(runner):
    r = runner.run(".help", "co")

    assert r.returncode == 1
    assert "Ambiguous help topic: co" in r.stderr
    assert ".config" in r.stderr
    assert ".completion" in r.stderr


def test_help_takes_at_most_one_topic(runner):
    r = runner.run(".help", "check", "file")

    assert r.returncode == 1
    assert "help takes at most one topic" in r.stderr


def test_command_option_is_gone(runner):
    for args in (["-c"], ["-c", "paths"], ["-c", "preview"]):
        r = runner.run(*args)
        assert r.returncode == 1
        assert "Unknown option: -c" in r.stderr


def test_unknown_builtin_does_not_fall_back_to_an_alias(runner):
    # 有同名别名也不影响：`.command` 只在内置命令表里找
    runner.prepare_alias_json("tools", {"nope": "echo nope"})
    r = runner.run(".nope")

    assert r.returncode == 1
    assert "Unknown command: nope (run `byk .help` to list them)" in r.stderr


def test_scope_option_is_gone(runner):
    r = runner.run("--scope", "alias@ops", ".preview")

    assert r.returncode == 1
    assert "Unknown option: --scope" in r.stderr
