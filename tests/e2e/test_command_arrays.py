"""E2E —— 命令数组写法：按空格拼接成单串，占位符与执行沿用现有链路"""


def test_command_arrays_join_and_execute(runner):
    runner.prepare_alias_json(
        "arr",
        {
            "hello": ["echo hello &&", "echo world"],
            "say": ["printf", "'%s\\n'", "{name}"],
            "meta": {"$cmd": ["echo meta &&", "echo done"], "$desc": "meta array"},
        },
    )

    r = runner.run("hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "hello\nworld\n"

    r = runner.run("say", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "Alice\n"

    r = runner.run("meta")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "meta\ndone\n"


def test_invalid_command_arrays_are_reported_and_ignored(runner):
    runner.prepare_alias_json(
        "badarr",
        {
            "bad": ["echo ok", 42],
            "empty": [],
            "good": ["echo good"],
        },
    )

    r = runner.run("-c", "print", "check")
    assert r.returncode == 1
    assert "array command may contain only strings" in r.stdout
    assert "array command must not be empty" in r.stdout

    r = runner.run("good")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "good\n"
