"""E2E —— 命令数组写法：默认或编号 0 按空格拼接成单串，占位符与执行沿用现有链路"""


def test_command_arrays_join_and_execute(runner):
    runner.prepare_alias_json(
        "arr",
        {
            "hello": ["echo hello &&", "echo world"],
            "say": ["printf", "'%s\\n'", "{name}"],
            "tagged": [0, "echo tagged &&", "echo done"],
            "meta": {"--cmd": ["echo meta &&", "echo done"], "--desc": "meta array"},
            "taggedMeta": {"--cmd": [0, "echo", "tagged meta"], "--desc": "tagged array"},
        },
    )

    r = runner.run("hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "hello\nworld\n"

    r = runner.run("say", "name", "Alice")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "Alice\n"

    r = runner.run("tagged")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "tagged\ndone\n"

    r = runner.run("meta")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "meta\ndone\n"

    r = runner.run("taggedMeta")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "tagged meta\n"


def test_invalid_command_arrays_are_reported_and_ignored(runner):
    runner.prepare_alias_json(
        "badarr",
        {
            "bad": ["echo ok", 42],
            "empty": [],
            "badTag": [4, "echo hi"],
            "noCommand": [0],
            "badJoinArg": [0, "echo ok", 42],
            "good": ["echo good"],
            "taggedGood": [0, "echo", "tagged good"],
        },
    )

    r = runner.run("-c", "check", ".")
    assert r.returncode == 1
    assert "array command may contain only strings" in r.stdout
    assert "array command must not be empty" in r.stdout
    assert "unsupported mode 4 (only 0, 1, 2 and 3 are supported)" in r.stdout
    assert "needs a command after mode 0" in r.stdout
    assert "may contain only strings after mode 0" in r.stdout

    r = runner.run("good")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "good\n"

    r = runner.run("taggedGood")
    assert r.returncode == 0, r.stderr
    assert r.stdout == "tagged good\n"
