import json


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_script(tmp_path, name="hello.py", directory=None):
    directory = directory or tmp_path
    directory.mkdir(parents=True, exist_ok=True)
    script = directory / name
    script.write_text(
        "import sys\nprint(' '.join(sys.argv[1:]))\n",
        encoding="utf-8",
    )
    return script


def alias_path(runner, stem="ops"):
    return runner.byk_dir / "alias" / f"{stem}.byk.json"


def test_add_script_creates_a_python_alias_and_forwards_args(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = write_script(tmp_path, directory=tmp_path / "my scripts")

    result = runner.run("alias@ops", "add", "script", str(script))

    assert result.returncode == 0, result.stderr
    assert "Added hello to" in result.stderr
    node = read(alias_path(runner))["hello"]
    assert node["$mode"] == "silent"
    command = node["$cmd"]
    assert command.startswith("${python} "), command
    assert command.endswith(" ${...args}"), command
    assert str(script.resolve()) in command, command

    called = runner.run("hello", "a", "b")
    assert called.returncode == 0, called.stderr
    assert called.stdout.strip() == "a b"


def test_add_script_supports_as_and_description(runner, tmp_path):
    runner.prepare_alias_json("ops", {"keep": "echo keep"})
    script = write_script(tmp_path, "tool.py")

    result = runner.run(
        "alias@ops",
        "add",
        "script",
        str(script),
        "--as",
        "run",
        "--description",
        "Run it",
    )

    assert result.returncode == 0, result.stderr
    data = read(alias_path(runner))
    assert data["keep"] == "echo keep"
    assert data["run"]["$description"] == "Run it"
    assert data["run"]["$mode"] == "silent"
    assert data["run"]["$cmd"].startswith("${python} ")
    assert data["run"]["$cmd"].endswith(" ${...args}")


def test_add_script_is_silent_on_a_terminal(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = write_script(tmp_path)
    runner.run("alias@ops", "add", "script", str(script))

    result = runner.run("hello", "a", "b", tty_stderr=True)

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "a b"
    assert "> python" not in result.stderr
    assert "> hello" not in result.stderr


def test_add_script_rejects_bad_sources_and_existing_keys(runner, tmp_path):
    runner.prepare_alias_json("ops", {"hello": "echo hello"})
    script = write_script(tmp_path, "hello.py")

    existing = runner.run("alias@ops", "add", "script", str(script))
    assert existing.returncode == 1
    assert "Alias already exists: hello" in existing.stderr

    note = tmp_path / "note.txt"
    note.write_text("hi", encoding="utf-8")
    non_python = runner.run("alias@ops", "add", "script", str(note), "--as", "note")
    assert non_python.returncode == 1
    assert "expected a .py file" in non_python.stderr

    braced = write_script(tmp_path, directory=tmp_path / "{box}")
    braces = runner.run("alias@ops", "add", "script", str(braced), "--as", "box")
    assert braces.returncode == 1
    assert "placeholder syntax" in braces.stderr

    missing = runner.run("alias@ops", "add", "script", str(tmp_path / "nope.py"))
    assert missing.returncode == 1
    assert "Script not found" in missing.stderr


def test_add_script_requires_an_existing_object_file(runner, tmp_path):
    script = write_script(tmp_path)

    missing = runner.run("alias@nope", "add", "script", str(script))
    assert missing.returncode == 1
    assert "File not found" in missing.stderr
    assert "init" in missing.stderr

    runner.prepare_alias_file("ops", '["other.byk.json"]')
    linked = runner.run("alias@ops", "add", "script", str(script))
    assert linked.returncode == 1
    assert "Cannot add aliases in a link file" in linked.stderr


def test_add_help_lists_script_and_options(runner):
    result = runner.run("alias@ops", "add", "-h")

    assert result.returncode == 0
    assert "Usage: byk alias@ops add [OPTIONS] [COMMAND]" in result.stdout
    assert "--as <key>" in result.stdout
    assert "--description <text>" in result.stdout
    assert "script" in result.stdout
