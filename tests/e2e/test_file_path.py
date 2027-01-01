import json
import os


def path_line(result):
    assert result.returncode == 0
    assert result.stderr == ""
    assert result.stdout.endswith("\n")
    assert not result.stdout.endswith("\n\n")
    line = result.stdout.removesuffix("\n")
    assert os.path.isabs(line)
    return line


def test_path_alias_named(runner):
    result = runner.run("alias@ops.path")

    line = path_line(result)
    expected = runner.alias_dir / "ops.byk.json"
    assert os.path.realpath(line) == os.path.realpath(expected)


def test_path_local_named(runner, tmp_path):
    result = runner.run("work@ops.path", cwd=str(tmp_path))

    line = path_line(result)
    expected = tmp_path / "ops.byk.json"
    assert os.path.realpath(line) == os.path.realpath(expected)


def test_path_anonymous(runner, tmp_path):
    alias_result = runner.run("alias@.path")
    local_result = runner.run("work@.path", cwd=str(tmp_path))

    assert os.path.realpath(path_line(alias_result)) == os.path.realpath(
        runner.alias_dir / ".byk.json"
    )
    assert os.path.realpath(path_line(local_result)) == os.path.realpath(
        tmp_path / ".byk.json"
    )


def test_path_does_not_require_file(runner):
    assert not (runner.alias_dir / "missing.byk.json").exists()

    result = runner.run("alias@missing.path")

    path_line(result)


def test_path_rejects_arguments(runner):
    result = runner.run("alias@ops.path", "extra")

    assert result.returncode == 1
    assert "path takes no arguments" in result.stderr


def test_path_is_completed_with_description(runner):
    result = runner.run(".completion", "candidates", "--with-descriptions", "alias@ops.p")

    assert result.returncode == 0
    assert result.stdout.splitlines() == [
        "alias@ops.path\tPrint this alias file's absolute path"
    ]


def test_preview_reports_path_as_not_an_alias(runner):
    result = runner.run(".preview", "file", "alias@ops", "path")

    assert result.returncode == 0, result.stderr
    assert "Alias not found" in json.loads(result.stdout)
