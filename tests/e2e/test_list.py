"""E2E —— `byk --list` / `byk -l`：合并空间别名的全量与限量输出"""


def prepare(runner):
    path = runner.prepare_alias_json("ops", {"a": "echo a", "b": "echo b", "c": "echo c"})
    result = runner.run("-c", "tap", "ops", str(path))
    assert result.returncode == 0, result.stderr


def body_lines(stdout):
    """跳过前导空行与标题，取出别名行。"""
    lines = stdout.splitlines()
    assert lines[0] == ""
    assert lines[1] == "Aliases in MergeSpace:"
    return [line for line in lines[2:] if line.strip()]


def names(lines):
    return [line.strip().split()[0] for line in lines]


def test_lists_every_alias_by_default(runner, tmp_path):
    prepare(runner)

    result = runner.run("--list")

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    assert names(lines) == ["a", "b", "c"]
    assert "run `byk --list`" not in result.stdout


def test_count_keeps_only_the_first_entries(runner, tmp_path):
    prepare(runner)

    result = runner.run("--list", "2")

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    # 截断提示独占最后一行
    assert lines[-1] == "  ...  run `byk --list` to see all aliases"
    assert names(lines[:-1]) == ["a", "b"]


def test_short_option_is_equivalent_to_long(runner, tmp_path):
    prepare(runner)

    assert runner.run("-l").stdout == runner.run("--list").stdout
    assert runner.run("-l", "2").stdout == runner.run("--list", "2").stdout


def test_count_at_or_above_the_total_is_not_truncated(runner, tmp_path):
    prepare(runner)

    result = runner.run("--list", "3")

    assert result.returncode == 0, result.stderr
    assert "run `byk --list`" not in result.stdout
    assert names(body_lines(result.stdout)) == ["a", "b", "c"]


def test_invalid_counts_are_refused(runner, tmp_path):
    for flag in ("--list", "-l"):
        for bad in ("0", "abc", "1.5"):
            result = runner.run(flag, bad)

            assert result.returncode == 1, (flag, bad)
            assert "Invalid count" in result.stderr, (flag, bad)
            assert result.stdout == "", (flag, bad)


def test_negative_looks_like_an_option(runner, tmp_path):
    result = runner.run("--list", "-1")

    assert result.returncode == 1
    assert "Unknown option: -1" in result.stderr
    assert result.stdout == ""


def test_extra_arguments_are_refused(runner, tmp_path):
    result = runner.run("--list", "1", "2")

    assert result.returncode == 1
    assert "takes at most one count" in result.stderr
    assert result.stdout == ""


def test_unknown_options_are_refused(runner, tmp_path):
    result = runner.run("--list", "--bogus")

    assert result.returncode == 1
    assert "Unknown option: --bogus" in result.stderr
    assert result.stdout == ""


def test_json_is_refused(runner, tmp_path):
    result = runner.run("--list", "--json")

    assert result.returncode == 1
    assert "list has no JSON form" in result.stderr
    assert result.stdout == ""


def test_is_no_longer_a_builtin(runner):
    result = runner.run("-c", "list")

    assert result.returncode == 1
    assert "Unknown builtin: list" in result.stderr


def test_is_listed_in_the_help_page(runner):
    result = runner.run("-h")

    assert result.returncode == 0, result.stderr
    assert "  -V, --version" in result.stdout
    assert "  -h, --help" in result.stdout
    assert "      --scope <TAP | PATH>" in result.stdout
    assert "      --only-resolve" in result.stdout
    assert "  -l, --list [COUNT]" in result.stdout
    assert "List aliases in the merge space" in result.stdout


def test_conflicts_with_command_option(runner):
    for args in (
        ("--list", "-c", "check"),
        ("-c", "--list", "check"),
        ("-l", "-c", "check"),
        ("-c", "-l", "check"),
    ):
        result = runner.run(*args)

        assert result.returncode == 1
        assert "--list and -c cannot be combined" in result.stderr


def test_conflicts_with_scope(runner):
    for args in (
        ("--list", "--scope", "ops"),
        ("--scope", "ops", "--list"),
        ("-l", "--scope", "ops"),
        ("--scope", "ops", "-l"),
    ):
        result = runner.run(*args)

        assert result.returncode == 1
        assert "--list and --scope cannot be combined" in result.stderr


def test_says_none_when_the_space_is_empty(runner):
    result = runner.run("--list", cwd=str(runner.home))

    assert result.returncode == 0, result.stderr
    assert result.stdout == "none\n"


def test_is_completed_with_description(runner, tmp_path):
    result = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "--", "--li",
    )

    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == ["--list\tList aliases in the merge space"]

    short = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "--", "-l",
    )

    assert short.returncode == 0, short.stderr
    assert short.stdout.splitlines() == ["-l\tList aliases in the merge space"]
