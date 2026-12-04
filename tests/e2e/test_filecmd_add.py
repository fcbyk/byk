import json
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def serve(directory):
    handler = partial(QuietHandler, directory=str(directory))
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, f"http://127.0.0.1:{server.server_port}"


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


def deps_dir(runner, stem="ops"):
    return runner.byk_dir / "alias" / ".byk_deps" / stem


def test_add_script_creates_a_python_alias_and_forwards_args(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = write_script(tmp_path, directory=tmp_path / "my scripts")

    result = runner.run("-", "file", "alias@ops", "add", str(script))

    assert result.returncode == 0, result.stderr
    assert "Added hello to" in result.stderr
    data = read(alias_path(runner))
    node = data["hello"]
    assert node["$mode"] == "silent"
    command = node["$cmd"]
    assert command.startswith("${python} "), command
    assert command.endswith(" ${...args}"), command
    assert "${deps_dir}/add/hello/hello.py" in command, command
    assert str(script.resolve()) not in command, command

    entry = data["$deps"]["files"][0]
    assert Path(entry["src"]).resolve() == script.resolve()
    assert "\\" not in entry["src"]
    assert entry["to"] == "add/hello"
    assert entry["name"] == "hello.py"
    assert entry["owner"] == "hello"

    copied = deps_dir(runner) / "add" / "hello" / "hello.py"
    assert copied.is_file()
    manifest = read(deps_dir(runner) / ".byk-deps.json")
    assert manifest["entries"][0]["dest"] == "add/hello/hello.py"

    called = runner.run("hello", "a", "b")
    assert called.returncode == 0, called.stderr
    assert called.stdout.strip() == "a b"


def test_add_script_reads_byk_alias_metadata(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = tmp_path / "tool.py"
    script.write_text(
        "# /// byk-alias\n"
        '# name = "hello"\n'
        '# desc = "From metadata"\n'
        "# pip = []\n"
        "# ///\n"
        "import sys\nprint(' '.join(sys.argv[1:]))\n",
        encoding="utf-8",
    )

    result = runner.run("-", "file", "alias@ops", "add", str(script))

    assert result.returncode == 0, result.stderr
    data = read(alias_path(runner))
    assert data["hello"]["$desc"] == "From metadata"
    assert data["$deps"]["files"][0]["owner"] == "hello"
    assert (deps_dir(runner) / "add" / "hello" / "tool.py").is_file()

    called = runner.run("hello", "x")
    assert called.returncode == 0, called.stderr
    assert called.stdout.strip() == "x"


def test_add_script_supports_as_and_description(runner, tmp_path):
    runner.prepare_alias_json("ops", {"keep": "echo keep"})
    script = write_script(tmp_path, "tool.py")

    result = runner.run("-", "file", "alias@ops",
        "add",
        str(script),
        "--as",
        "run",
        "--desc",
        "Run it",
    )

    assert result.returncode == 0, result.stderr
    data = read(alias_path(runner))
    assert data["keep"] == "echo keep"
    assert data["run"]["$desc"] == "Run it"
    assert data["run"]["$mode"] == "silent"
    assert data["run"]["$cmd"].startswith("${python} ")
    assert data["run"]["$cmd"].endswith(" ${...args}")
    assert data["$deps"]["files"][0]["owner"] == "run"
    assert data["$deps"]["files"][0]["to"] == "add/run"
    assert (deps_dir(runner) / "add" / "run" / "tool.py").is_file()


def test_add_script_is_silent_on_a_terminal(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = write_script(tmp_path)
    runner.run("-", "file", "alias@ops", "add", str(script))

    result = runner.run("hello", "a", "b", tty_stderr=True)

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "a b"
    assert "> python" not in result.stderr
    assert "> hello" not in result.stderr


def test_add_script_stays_compatible_with_deps_install_and_remove(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    script = write_script(tmp_path)
    added = runner.run("-", "file", "alias@ops", "add", str(script))
    assert added.returncode == 0, added.stderr

    status = runner.run("-", "file", "alias@ops", "deps", "status")
    assert status.returncode == 0, status.stderr
    assert "ok" in status.stdout
    assert "ops/add/hello/hello.py" in status.stdout

    synced = runner.run("-", "file", "alias@ops", "deps", "install")
    assert synced.returncode == 0, synced.stderr
    assert "up to date" in synced.stderr

    removed = runner.run("-", "file", "alias@ops", "remove", "hello")
    assert removed.returncode == 0, removed.stderr
    assert not (deps_dir(runner) / "add" / "hello" / "hello.py").exists()
    data = read(alias_path(runner))
    assert "hello" not in data
    assert "$deps" not in data


def test_add_script_supports_http_sources(runner, tmp_path):
    runner.prepare_alias_json("ops", {})
    server, base = serve(tmp_path)
    try:
        write_script(tmp_path, "remote.py")
        result = runner.run("-", "file", "alias@ops", "add", f"{base}/remote.py")
        assert result.returncode == 0, result.stderr

        entry = read(alias_path(runner))["$deps"]["files"][0]
        assert entry["src"] == f"{base}/remote.py"
        assert entry["to"] == "add/remote"
        assert entry["owner"] == "remote"
        assert (deps_dir(runner) / "add" / "remote" / "remote.py").is_file()

        called = runner.run("remote", "a", "b")
        assert called.returncode == 0, called.stderr
        assert called.stdout.strip() == "a b"
    finally:
        server.shutdown()
        server.server_close()


def test_add_script_rejects_bad_sources_and_existing_keys(runner, tmp_path):
    runner.prepare_alias_json("ops", {"hello": "echo hello"})
    script = write_script(tmp_path, "hello.py")

    existing = runner.run("-", "file", "alias@ops", "add", str(script))
    assert existing.returncode == 1
    assert "Alias already exists: hello" in existing.stderr

    note = tmp_path / "note.txt"
    note.write_text("hi", encoding="utf-8")
    non_python = runner.run("-", "file", "alias@ops", "add", str(note), "--as", "note")
    assert non_python.returncode == 1
    assert "expected a .py, .js, .mjs or .cjs file" in non_python.stderr

    braced = write_script(tmp_path, directory=tmp_path / "{box}")
    braces = runner.run("-", "file", "alias@ops", "add", str(braced), "--as", "box")
    assert braces.returncode == 1
    assert "placeholder syntax" in braces.stderr

    missing = runner.run("-", "file", "alias@ops", "add", str(tmp_path / "nope.py"))
    assert missing.returncode == 1
    assert "Script not found" in missing.stderr


def test_add_script_requires_an_existing_object_file(runner, tmp_path):
    script = write_script(tmp_path)

    missing = runner.run("-", "file", "alias@nope", "add", str(script))
    assert missing.returncode == 1
    assert "File not found" in missing.stderr
    assert "init" in missing.stderr

    runner.prepare_alias_file("ops", '["other.byk.json"]')
    linked = runner.run("-", "file", "alias@ops", "add", str(script))
    assert linked.returncode == 1
    assert "Cannot add aliases in a link file" in linked.stderr


def test_add_help_lists_source_and_options(runner):
    result = runner.run("-", "file", "alias@ops", "add", "-h")

    assert result.returncode == 0
    assert "Usage: byk - file alias@ops add [OPTIONS] <source>" in result.stdout
    assert "--as <key>" in result.stdout
    assert "--desc <text>" in result.stdout