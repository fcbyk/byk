import json


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_source(tmp_path, data):
    source = tmp_path / "src.byk.json"
    source.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
    return source


def test_merge_adds_new_aliases_and_skips_existing_keys(runner, tmp_path):
    runner.prepare_alias_json("ops", {"keep": "echo keep"})
    source = write_source(tmp_path, {"keep": "echo source", "new": "echo new"})

    result = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert result.returncode == 0
    assert "Merged" in result.stderr
    assert "Added 1 alias" in result.stderr
    assert "Skipped 1 existing alias: keep" in result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "keep": "echo keep",
        "new": "echo new",
    }


def test_merge_sinks_file_level_properties_for_a_local_source(runner, tmp_path):
    runner.prepare_alias_json("ops", {"other": "echo other"})
    project = tmp_path / "project"
    project.mkdir()
    source = project / "src.byk.json"
    source.write_text(
        json.dumps(
            {
                "$cwd": "./web",
                "$private": True,
                "$paths": ["./bin"],
                "build": "cargo build",
            }
        ),
        encoding="utf-8",
    )

    result = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert result.returncode == 0
    assert read(runner.byk_dir / "alias" / "ops.byk.json")["build"] == {
        "$cmd": "cargo build",
        "$cwd": str(project / "web"),
        "$paths": [str(project / "bin")],
        "$private": True,
    }


def test_merge_neutralizes_target_file_level_defaults(runner, tmp_path):
    runner.prepare_alias_json(
        "ops",
        {"$cwd": "/app", "$private": True, "existing": "echo existing"},
    )
    source = write_source(tmp_path, {"run": "echo run"})

    result = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert result.returncode == 0
    assert read(runner.byk_dir / "alias" / "ops.byk.json")["run"] == {
        "$cmd": "echo run",
        "$cwd": "${work_dir}",
        "$private": False,
    }


def test_merge_appends_dependencies_and_deduplicates_by_name(runner, tmp_path):
    runner.prepare_alias_json(
        "ops",
        {"$deps": {"pip": ["requests"], "npm": ["chalk@4"]}},
    )
    source = write_source(
        tmp_path,
        {
            "run": "echo run",
            "$deps": {
                "pip": ["requests>=2", "click"],
                "npm": ["chalk@5", "commander"],
            },
        },
    )

    result = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert result.returncode == 0
    assert "Added 2 $deps entries" in result.stderr
    assert "Skipped 2 duplicate $deps entries" in result.stderr
    assert "deps install" in result.stderr
    deps = read(runner.byk_dir / "alias" / "ops.byk.json")["$deps"]
    assert deps["pip"] == ["requests", "click"]
    assert deps["npm"] == ["chalk@4", "commander"]
    assert "base" not in deps


def test_merge_freezes_the_sources_local_deps_to_absolute_paths(runner, tmp_path):
    runner.prepare_alias_json("ops", {"existing": "echo existing"})
    project = tmp_path / "project"
    project.mkdir()
    source = project / "src.byk.json"
    source.write_text(
        json.dumps({"run": "echo run", "$deps": {"files": ["tool"]}}),
        encoding="utf-8",
    )

    result = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert result.returncode == 0
    deps = read(runner.byk_dir / "alias" / "ops.byk.json")["$deps"]
    assert deps["files"] == [f"{project.resolve()}/tool".replace("\\", "/")]
    assert "base" not in deps


def test_merge_is_idempotent(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    source = write_source(tmp_path, {"run": "echo run"})

    first = runner.run("-", "file", "alias@ops", "merge", str(source))
    assert first.returncode == 0
    path = runner.byk_dir / "alias" / "ops.byk.json"
    before = path.read_text(encoding="utf-8")

    second = runner.run("-", "file", "alias@ops", "merge", str(source))

    assert second.returncode == 0
    assert "Nothing to merge" in second.stderr
    assert path.read_text(encoding="utf-8") == before


def test_merge_requires_an_existing_object_file(runner, tmp_path):
    source = write_source(tmp_path, {"run": "echo run"})

    missing = runner.run("-", "file", "alias@nope", "merge", str(source))
    assert missing.returncode == 1
    assert "File not found" in missing.stderr
    assert "init" in missing.stderr

    runner.prepare_alias_file("ops", '["other.byk.json"]')
    linked = runner.run("-", "file", "alias@ops", "merge", str(source))
    assert linked.returncode == 1
    assert "Cannot merge aliases in a link file" in linked.stderr


def test_merge_help_lists_the_source_forms(runner):
    result = runner.run("-", "file", "alias@ops", "merge", "-h")

    assert result.returncode == 0
    assert "Usage: byk - file alias@ops merge [OPTIONS] <source>" in result.stdout
    assert "Sources:" in result.stdout
    assert "github:<spec>" in result.stdout
    assert "-t, --tap <spec>" in result.stdout
