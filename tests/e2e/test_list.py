"""E2E —— `byk .list`：合并空间别名的全量与限量输出"""


def prepare(runner):
    runner.prepare_alias_json("ops", {"a": "echo a", "b": "echo b", "c": "echo c"})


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

    result = runner.run(".list", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    assert names(lines) == ["a", "b", "c"]
    assert "run `byk .list`" not in result.stdout


def test_count_keeps_only_the_first_entries(runner, tmp_path):
    prepare(runner)

    result = runner.run(".list", "2", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    # 截断提示独占最后一行
    assert lines[-1] == "  ...  run `byk .list` to see all aliases"
    assert names(lines[:-1]) == ["a", "b"]


def test_count_at_or_above_the_total_is_not_truncated(runner, tmp_path):
    prepare(runner)

    result = runner.run(".list", "3", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert "run `byk .list`" not in result.stdout
    assert names(body_lines(result.stdout)) == ["a", "b", "c"]


def test_invalid_counts_are_refused(runner, tmp_path):
    for bad in ("0", "abc", "1.5"):
        result = runner.run(".list", bad, cwd=str(tmp_path))

        assert result.returncode == 1, bad
        assert "Invalid count" in result.stderr, bad
        assert result.stdout == "", bad


def test_negative_looks_like_an_option(runner, tmp_path):
    result = runner.run(".list", "-1", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Unknown option: -1" in result.stderr
    assert result.stdout == ""


def test_extra_arguments_are_refused(runner, tmp_path):
    result = runner.run(".list", "1", "2", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "takes at most one count" in result.stderr
    assert result.stdout == ""


def test_unknown_options_are_refused(runner, tmp_path):
    result = runner.run(".list", "--bogus", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Unknown option: --bogus" in result.stderr
    assert result.stdout == ""


def test_json_is_refused(runner, tmp_path):
    result = runner.run(".list", "--json", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "list has no JSON form" in result.stderr
    assert result.stdout == ""


def test_help_page(runner, tmp_path):
    result = runner.run(".list", "-h", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert "Usage: byk .list [COUNT]" in result.stdout
    assert "never truncated" in result.stdout

    result = runner.run(".list", "-h", "extra", cwd=str(tmp_path))
    assert result.returncode == 1
    assert "help takes no arguments" in result.stderr


def test_is_completed_with_description(runner, tmp_path):
    result = runner.run(
        ".completion", "candidates", "--with-descriptions", ".li",
        cwd=str(tmp_path),
    )

    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == [".list\tlist aliases in the merge space"]
