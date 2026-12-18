import json
import os

from .yaml_lite import loads as load_yaml


def write_alias(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def link_target(path):
    return os.path.realpath(load_yaml(path.read_text(encoding="utf-8")))


def test_link_accepts_alias_name(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})
    ops = runner.prepare_alias_file("ops", "{}\n")

    result = runner.run("-c", "file", "alias@ops", "link", "alias@src")

    assert result.returncode == 0
    assert os.path.realpath(load_yaml(ops.read_text())) == os.path.realpath(source)


def test_init_link_creates_alias_link_usable_anywhere(runner, tmp_path):
    repo = tmp_path / "repo"
    elsewhere = tmp_path / "elsewhere"
    elsewhere.mkdir()
    source = write_alias(
        repo / "tool.byk.yml",
        {
            "hello": "echo hi",
            "where": 'test -f "${file_dir}/tool.byk.yml" && echo yes',
        },
    )

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@tool", cwd=str(repo))

    index = runner.byk_dir / "alias" / "tools.byk.yml"
    assert result.returncode == 0, result.stderr
    assert result.stdout == ""
    assert "Created" in result.stderr
    assert link_target(index) == os.path.realpath(source)
    assert index.read_text().endswith("\n")
    assert runner.run("hello", cwd=str(elsewhere)).stdout.strip() == "hi"
    assert runner.run("where", cwd=str(elsewhere)).stdout.strip() == "yes"
    assert runner.run("--scope", "alias@tools", "hello", cwd=str(elsewhere)).stdout.strip() == "hi"


def test_init_link_works_in_local_scope(runner, tmp_path):
    source = write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})

    result = runner.run("-c", "file", "work@tools", "init", "--link", "work@tool", cwd=str(tmp_path))

    index = tmp_path / "tools.byk.yml"
    assert result.returncode == 0, result.stderr
    assert link_target(index) == os.path.realpath(source)
    assert runner.run("--scope", "work@tools", "hello", cwd=str(tmp_path)).stdout.strip() == "hi"
    assert runner.run("--scope", "work@tool", "hello", cwd=str(tmp_path)).stdout.strip() == "hi"

    # 链接和目标文件都在当前目录：同一份内容只合并一次，裸调用照常可用
    bare = runner.run("hello", cwd=str(tmp_path))
    assert bare.returncode == 0
    assert bare.stdout.strip() == "hi"


def test_init_link_accepts_anonymous_alias_target(runner, tmp_path):
    source = write_alias(tmp_path / ".byk.yml", {"hello": "echo hi"})

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert link_target(runner.byk_dir / "alias" / "tools.byk.yml") == os.path.realpath(
        source
    )


def test_init_link_accepts_paths(runner, tmp_path):
    repo = tmp_path / "repo"
    elsewhere = tmp_path / "elsewhere"
    elsewhere.mkdir()
    relative = write_alias(repo / "rel.byk.yml", {"rel": "echo rel"})
    absolute = write_alias(tmp_path / "abs.byk.yml", {"abs": "echo abs"})
    home = write_alias(runner.home / "home.byk.yml", {"home": "echo home"})

    relative_result = runner.run(
        "-c", "file", "alias@relative", "init", "--link", "./rel.byk.yml", cwd=str(repo)
    )
    absolute_result = runner.run(
        "-c", "file", "alias@absolute", "init", "--link", str(absolute), cwd=str(repo)
    )
    home_result = runner.run(
        "-c", "file", "alias@home", "init", "--link", "~/home.byk.yml", cwd=str(repo)
    )

    alias_dir = runner.byk_dir / "alias"
    assert relative_result.returncode == 0, relative_result.stderr
    assert absolute_result.returncode == 0, absolute_result.stderr
    assert home_result.returncode == 0, home_result.stderr
    assert link_target(alias_dir / "relative.byk.yml") == os.path.realpath(relative)
    assert link_target(alias_dir / "absolute.byk.yml") == os.path.realpath(absolute)
    assert link_target(alias_dir / "home.byk.yml") == os.path.realpath(home)


def test_init_link_refuses_missing_target(runner, tmp_path):
    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@missing", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Source not found" in result.stderr
    assert not (runner.byk_dir / "alias" / "tools.byk.yml").exists()


def test_init_link_refuses_non_object_target(runner, tmp_path):
    target = tmp_path / "scalar.byk.yml"
    target.write_text("42", encoding="utf-8")

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@scalar", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "must be a YAML object" in result.stderr
    assert not (runner.byk_dir / "alias" / "tools.byk.yml").exists()


def test_init_link_refuses_link_target(runner, tmp_path):
    write_alias(tmp_path / "other.byk.yml", {"a": "echo a"})
    (tmp_path / "chain.byk.yml").write_text('"other.byk.yml"\n', encoding="utf-8")

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@chain", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "is itself a link" in result.stderr
    assert not (runner.byk_dir / "alias" / "tools.byk.yml").exists()


def test_init_link_refuses_invalid_json_target(runner, tmp_path):
    (tmp_path / "broken.byk.yml").write_text("{not json", encoding="utf-8")

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@broken", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Failed to parse source" in result.stderr


def test_init_link_rejects_invalid_alias_target(runner, tmp_path):
    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@a.b", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Invalid file name" in result.stderr


def test_init_link_refuses_existing_file(runner, tmp_path):
    write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})
    existing = runner.prepare_alias_file("tools", '{"keep": true}')

    result = runner.run("-c", "file", "alias@tools", "init", "--link", "work@tool", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "already exists" in result.stderr
    assert existing.read_text() == '{"keep": true}'


def test_link_converts_empty_object(runner, tmp_path):
    source = write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})
    runner.run("-c", "file", "alias@tools", "init")

    result = runner.run("-c", "file", "alias@tools", "link", "work@tool", cwd=str(tmp_path))

    index = runner.byk_dir / "alias" / "tools.byk.yml"
    assert result.returncode == 0, result.stderr
    assert "Linked" in result.stderr
    assert link_target(index) == os.path.realpath(source)


def test_link_retargets_existing_link(runner, tmp_path):
    first = write_alias(tmp_path / "first.byk.yml", {"a": "echo a"})
    second = write_alias(tmp_path / "second.byk.yml", {"b": "echo b"})
    runner.run("-c", "file", "alias@tools", "init", "--link", "work@first", cwd=str(tmp_path))
    index = runner.byk_dir / "alias" / "tools.byk.yml"

    result = runner.run("-c", "file", "alias@tools", "link", "work@second", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert link_target(index) == os.path.realpath(second)
    assert first.exists()


def test_link_refuses_non_empty_object(runner, tmp_path):
    write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})
    existing = runner.prepare_alias_file("tools", '{"keep": "echo keep"}')

    result = runner.run("-c", "file", "alias@tools", "link", "work@tool", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Not a link" in result.stderr
    assert existing.read_text() == '{"keep": "echo keep"}'


def test_link_missing_file_hints_init(runner, tmp_path):
    write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})

    result = runner.run("-c", "file", "alias@tools", "link", "work@tool", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "File not found" in result.stderr
    assert "byk -c file alias@tools init --link" in result.stderr


def test_link_refuses_self_link(runner, tmp_path):
    runner.run("-c", "file", "work@tools", "init", cwd=str(tmp_path))
    path = tmp_path / "tools.byk.yml"

    result = runner.run("-c", "file", "work@tools", "link", "work@tools", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Link cannot point to itself" in result.stderr
    assert path.read_text() == "{}\n"


def test_link_refuses_symlink(runner, tmp_path):
    real = tmp_path / "real.byk.yml"
    real.write_text("{}\n", encoding="utf-8")
    alias_dir = runner.byk_dir / "alias"
    alias_dir.mkdir(parents=True)
    link = alias_dir / "tools.byk.yml"
    os.symlink(real, link)
    write_alias(tmp_path / "tool.byk.yml", {"hello": "echo hi"})

    result = runner.run("-c", "file", "alias@tools", "link", "work@tool", cwd=str(tmp_path))

    assert result.returncode == 1
    assert "Refusing to rewrite symlink" in result.stderr
    assert real.read_text() == "{}\n"
    assert link.is_symlink()


def test_link_requires_exactly_one_target(runner):
    missing = runner.run("-c", "file", "alias@tools", "link")
    extra = runner.run("-c", "file", "alias@tools", "link", "work@a", "work@b")

    assert missing.returncode == 1
    assert "exactly one target" in missing.stderr
    assert extra.returncode == 1
    assert "exactly one target" in extra.stderr


def test_init_link_option_is_completed_with_description(runner):
    result = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "file", "alias@ops", "init", "--")

    assert result.returncode == 0
    assert result.stdout.splitlines() == [
        "--help\tPrint help",
        "--link\tCreate as a link to another alias file",
    ]


def test_link_is_completed_with_description(runner):
    result = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "file", "alias@ops", "l")

    assert result.returncode == 0
    assert result.stdout.splitlines() == [
        "link\tPoint this file at another alias file"
    ]


def test_resolve_rejects_link(runner):
    result = runner.run("-c", "resolve", "file", "alias@tools", "link")

    assert result.returncode == 1
    assert "Unrecognized command or alias" in result.stderr