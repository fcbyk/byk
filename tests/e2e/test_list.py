"""E2E —— `byk alias.list`：合并空间别名的全量与限量输出"""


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

    result = runner.run("alias.list", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    assert names(lines) == ["a", "b", "c"]
    assert "run `byk alias.list`" not in result.stdout


def test_count_keeps_only_the_first_entries(runner, tmp_path):
    prepare(runner)

    result = runner.run("alias.list", "2", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    lines = body_lines(result.stdout)
    # 截断提示独占最后一行
    assert lines[-1] == "  ...  run `byk alias.list` to see all aliases"
    assert names(lines[:-1]) == ["a", "b"]


def test_count_at_or_above_the_total_is_not_truncated(runner, tmp_path):
    prepare(runner)

    result = runner.run("alias.list", "3", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert "run `byk alias.list`" not in result.stdout
    assert names(body_lines(result.stdout)) == ["a", "b", "c"]


def test_invalid_counts_are_refused(runner, tmp_path):
    for bad in ("0", "abc", "1.5"):
        result = runner.run("alias.list", bad, cwd=str(tmp_path))

        assert result.returncode == 1, bad
        assert "takes a positive integer for limit" in result.stderr, bad
        assert result.stdout == "", bad


def test_negative_is_refused_as_invalid_limit(runner, tmp_path):
    result = runner.run("alias.list", "-1", cwd=str(tmp_path))

    assert result.returncode == 1
    assert 'takes a positive integer for limit, got "-1"' in result.stderr
    assert result.stdout == ""


def test_extra_arguments_are_refused(runner, tmp_path):
    result = runner.run("alias.list", "1", "2", cwd=str(tmp_path))

    assert result.returncode == 1
    assert 'takes at most 1 argument (limit), got extra "2"' in result.stderr
    assert result.stdout == ""


def test_unknown_options_are_refused(runner, tmp_path):
    result = runner.run("alias.list", "--bogus", cwd=str(tmp_path))

    assert result.returncode == 1
    assert 'takes a positive integer for limit, got "--bogus"' in result.stderr
    assert result.stdout == ""


def test_json_is_refused(runner, tmp_path):
    result = runner.run("alias.list", "--json", cwd=str(tmp_path))

    assert result.returncode == 1
    assert 'takes a positive integer for limit, got "--json"' in result.stderr
    assert result.stdout == ""


def test_help_page(runner, tmp_path):
    result = runner.run("alias.help", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert "alias.list(limit?: number)" in result.stdout
    assert "limit: keep only the first limit entries" in result.stdout


def test_is_completed_with_description(runner, tmp_path):
    result = runner.run(
        "cli.completion.candidates", "--with-descriptions", "alias.li",
        cwd=str(tmp_path),
    )

    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == [
        "alias.list\tList aliases in the merge space"
    ]
