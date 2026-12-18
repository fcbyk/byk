import os

from .yaml_lite import loads as load_yaml

import pytest


RAW = '{\n  "z": "echo z",\n  "a": "echo a"\n}\n'


def test_yaml_outputs_raw_content_to_stdout(runner):
    runner.prepare_alias_file("ops", RAW)

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 0
    assert result.stdout == RAW
    assert result.stderr == ""


def test_yaml_local_and_anonymous(runner, tmp_path):
    (tmp_path / "ops.byk.yml").write_text('{"a": "echo a"}\n', encoding="utf-8")
    runner.prepare_alias_file("", '{"b": "echo b"}\n')

    local = runner.run("-c", "file", "work@ops", "yaml", cwd=str(tmp_path))
    anonymous = runner.run("-c", "file", "alias@", "yaml")

    assert local.returncode == 0
    assert local.stdout == '{"a": "echo a"}\n'
    assert anonymous.returncode == 0
    assert anonymous.stdout == '{"b": "echo b"}\n'


def test_yaml_does_not_add_trailing_newline(runner):
    content = '{"a": "echo a"}'
    runner.prepare_alias_file("ops", content)

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 0
    assert result.stdout == content


def test_yaml_does_not_follow_link_file(runner):
    runner.prepare_alias_file("shared", "not yaml at all")
    content = '"shared.byk.yml"\n'
    runner.prepare_alias_file("ops", content)

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 0
    assert result.stdout == content


def test_yaml_expand_substitutes_vars_and_removes_var_block(runner):
    runner.prepare_alias_file(
        "ops",
        '{"$var":{"TOOLS":"${byk_dir}/tools"},'
        '"build":"cd ${file_dir} && ${TOOLS}/build.sh"}',
    )

    result = runner.run("-c", "file", "alias@ops", "yaml", "--expand")

    assert result.returncode == 0
    assert result.stderr == ""
    assert result.stdout.endswith("\n")
    data = load_yaml(result.stdout)
    assert "$var" not in data
    assert data["build"] == (
        f"cd {runner.byk_dir / 'alias'} && {runner.byk_dir / 'tools'}/build.sh"
    )


def test_yaml_expand_reports_variable_warnings(runner):
    runner.prepare_alias_file("ops", '{"$var":{"A":"${A}x"},"run":"echo ${A}"}')

    result = runner.run("-c", "file", "alias@ops", "yaml", "--expand")

    assert result.returncode == 0
    assert load_yaml(result.stdout)["run"] == "echo ${A}x"
    assert "Warning" in result.stderr
    assert "references itself" in result.stderr


def test_yaml_expand_does_not_follow_link_file(runner):
    runner.prepare_alias_file("shared", "not yaml at all")
    runner.prepare_alias_file("ops", '"${byk_dir}/shared.byk.yml"')

    result = runner.run("-c", "file", "alias@ops", "yaml", "--expand")

    assert result.returncode == 0
    assert load_yaml(result.stdout) == f"{runner.byk_dir}/shared.byk.yml"


def test_yaml_expand_invalid_json_fails_without_output(runner):
    runner.prepare_alias_file("ops", "{not json")

    result = runner.run("-c", "file", "alias@ops", "yaml", "--expand")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Invalid YAML" in result.stderr
    assert "line " in result.stderr


def test_yaml_no_check_outputs_invalid_json(runner):
    content = "{not json"
    runner.prepare_alias_file("ops", content)

    result = runner.run("-c", "file", "alias@ops", "yaml", "--no-check")

    assert result.returncode == 0
    assert result.stdout == content
    assert result.stderr == ""


def test_yaml_no_check_and_expand_conflict(runner):
    runner.prepare_alias_file("ops", "{}")

    result = runner.run("-c", "file", "alias@ops", "yaml", "--expand", "--no-check")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "--expand and --no-check cannot be combined" in result.stderr


def test_yaml_invalid_json_fails_without_output(runner):
    runner.prepare_alias_file("ops", "{not json")

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Invalid YAML" in result.stderr
    assert "line " in result.stderr


def test_yaml_missing_file_fails(runner):
    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "File not found" in result.stderr


def test_yaml_hints_other_scope(runner, tmp_path):
    (tmp_path / "ops.byk.yml").write_text("{}", encoding="utf-8")

    result = runner.run("-c", "file", "alias@ops", "yaml", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "use `byk -c file work@ops yaml`" in result.stderr


def test_yaml_refuses_directory(runner):
    path = runner.byk_dir / "alias" / "ops.byk.yml"
    path.mkdir(parents=True)

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Refusing to read directory" in result.stderr


@pytest.mark.skipif(os.name == "nt", reason="symlink creation may need privileges")
def test_yaml_follows_symlink(runner):
    real = runner.prepare_alias_file("real", '{"a": "echo a"}\n')
    link = runner.byk_dir / "alias" / "ops.byk.yml"
    link.symlink_to(real)

    result = runner.run("-c", "file", "alias@ops", "yaml")

    assert result.returncode == 0
    assert result.stdout == '{"a": "echo a"}\n'


def test_yaml_rejects_arguments(runner):
    runner.prepare_alias_file("ops", "{}")

    result = runner.run("-c", "file", "alias@ops", "yaml", "--pretty")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "yaml accepts only --expand or --no-check" in result.stderr


def test_yaml_command_is_completed(runner):
    result = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "")

    assert result.returncode == 0
    assert "yaml" in result.stdout.splitlines()


def test_yaml_options_are_completed(runner):
    both = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "yaml", "--")
    expand = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "yaml", "--e")
    no_check = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "yaml", "--n")

    assert both.stdout.splitlines() == ["--help", "--expand", "--no-check"]
    assert expand.stdout.splitlines() == ["--expand"]
    assert no_check.stdout.splitlines() == ["--no-check"]


def test_yaml_options_are_completed_with_descriptions(runner):
    result = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "file", "alias@ops", "yaml", "--"
    )

    assert result.stdout.splitlines() == [
        "--help\tPrint help",
        "--expand\tExpand file variables and pretty-print",
        "--no-check\tSkip YAML validation and print raw",
    ]


def test_yaml_options_are_not_offered_without_dash(runner):
    result = runner.run("-c", "completion", "candidates", "-c", "file", "alias@ops", "yaml", "")

    assert result.returncode == 0
    assert result.stdout == ""


def test_resolve_rejects_json_without_output(runner):
    runner.prepare_alias_file("ops", RAW)

    result = runner.run("-c", "resolve", "file", "alias@ops", "yaml")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Unrecognized command or alias" in result.stderr