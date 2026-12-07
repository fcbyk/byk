"""`byk add` / `byk remove`：从本地 tap 装一个别名文件，再按账本删掉。

两个命令都是组合：add = 自动命名 + clone --tap + deps install + 记账，remove = 查账本
+ destroy + 清账本。这里用本地 tap 仓库跑全流程（不碰网络），验证落点、账本、
依赖目录的联动，以及「账本没有的文件一律不碰」这条边界。
"""

import json

BY_TAP_INDEX = '{"hello": "aliases/hello.byk.json"}'
HELLO_FILE = '{"hello": "echo hi"}'
STEM = "aaa_bb_hello"


def install_tap(runner, index=BY_TAP_INDEX, alias_body=HELLO_FILE, user="aaa", repo="bb"):
    """在 ~/.byk/tap/<user>/<repo> 摆一份本地 tap 仓库。"""
    repo_dir = runner.byk_dir / "tap" / user / repo
    (repo_dir / "aliases").mkdir(parents=True, exist_ok=True)
    (repo_dir / "byk.tap.json").write_text(index, encoding="utf-8")
    (repo_dir / "aliases" / "hello.byk.json").write_text(alias_body, encoding="utf-8")
    return repo_dir


def ledger(runner):
    path = runner.byk_dir / "add.json"
    if not path.exists():
        return {}
    return json.loads(path.read_text(encoding="utf-8"))


def alias_file(runner, stem=STEM):
    return runner.byk_dir / "alias" / f"{stem}.byk.json"


def test_add_names_the_file_after_its_source(runner):
    install_tap(runner)

    result = runner.run("add", "hello")

    assert result.returncode == 0, result.stderr
    assert "Installed aaa/bb/hello" in result.stderr
    assert json.loads(alias_file(runner).read_text(encoding="utf-8")) == {
        "hello": "echo hi"
    }
    assert ledger(runner) == {"aaa/bb/hello": STEM}


def test_add_refuses_a_second_install(runner):
    install_tap(runner)
    runner.run("add", "hello")

    result = runner.run("add", "hello")

    assert result.returncode == 1
    assert "Already installed: aaa/bb/hello" in result.stderr
    assert ledger(runner) == {"aaa/bb/hello": STEM}


def test_add_never_overwrites_a_hand_made_file(runner):
    install_tap(runner)
    path = alias_file(runner)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('{"mine": "echo mine"}', encoding="utf-8")

    result = runner.run("add", "hello")

    assert result.returncode == 1
    assert "File already exists" in result.stderr
    assert json.loads(path.read_text(encoding="utf-8")) == {"mine": "echo mine"}
    assert ledger(runner) == {}, "没装成功就不能记账"


def test_add_installs_the_declared_dependencies(runner):
    install_tap(
        runner,
        alias_body='{"$deps": {"files": ["../data.txt"]}, "hello": "echo hi"}',
    )
    (runner.byk_dir / "tap" / "aaa" / "bb" / "data.txt").write_text("payload")

    result = runner.run("add", "hello")

    assert result.returncode == 0, result.stderr
    deps = runner.byk_dir / "alias" / ".byk_deps" / STEM
    assert (deps / "data.txt").read_text() == "payload"


def test_add_without_arguments_lists_the_ledger(runner):
    install_tap(runner)
    runner.run("add", "hello")

    result = runner.run("add")

    assert result.returncode == 0, result.stderr
    assert "aaa/bb/hello" in result.stdout
    assert "ok" in result.stdout


def test_remove_takes_the_file_and_the_dependencies(runner):
    install_tap(
        runner,
        alias_body='{"$deps": {"files": ["../data.txt"]}, "hello": "echo hi"}',
    )
    (runner.byk_dir / "tap" / "aaa" / "bb" / "data.txt").write_text("payload")
    runner.run("add", "hello")
    deps = runner.byk_dir / "alias" / ".byk_deps" / STEM
    assert deps.is_dir()

    result = runner.run("remove", "hello")

    assert result.returncode == 0, result.stderr
    assert "Removed" in result.stderr
    assert not alias_file(runner).exists()
    assert not deps.exists()
    assert ledger(runner) == {}


def test_remove_accepts_the_full_name(runner):
    install_tap(runner)
    runner.run("add", "hello")

    result = runner.run("remove", "aaa/bb/hello")

    assert result.returncode == 0, result.stderr
    assert not alias_file(runner).exists()


def test_remove_never_touches_a_file_the_ledger_does_not_know(runner):
    install_tap(runner)
    path = alias_file(runner)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('{"hello": "echo mine"}', encoding="utf-8")

    result = runner.run("remove", "aaa/bb/hello")

    assert result.returncode == 1
    assert "Not installed by add" in result.stderr
    assert path.exists()


def test_remove_clears_the_ledger_when_the_file_is_already_gone(runner):
    install_tap(runner)
    runner.run("add", "hello")
    alias_file(runner).unlink()

    result = runner.run("remove", "hello")

    assert result.returncode == 0, result.stderr
    assert "removed ledger entry only" in result.stderr
    assert ledger(runner) == {}


def test_remove_reports_an_ambiguous_key(runner):
    install_tap(runner)
    runner.run("add", "hello")
    install_tap(runner, user="ccc", repo="dd")
    runner.run("add", "ccc/dd/hello")

    result = runner.run("remove", "hello")

    assert result.returncode == 1
    assert "matches multiple entries" in result.stderr
    assert "  aaa/bb/hello" in result.stderr
    assert "  ccc/dd/hello" in result.stderr
    assert alias_file(runner).exists()
    assert len(ledger(runner)) == 2


def test_remove_requires_a_recorded_target(runner):
    install_tap(runner)

    result = runner.run("remove", "aaa/bb/hello")

    assert result.returncode == 1
    assert "Not installed by add" in result.stderr


def test_help_pages(runner):
    for argv in (["add", "-h"], ["remove", "--help"]):
        result = runner.run(*argv)
        assert result.returncode == 0, result.stderr
        assert "Usage: byk" in result.stdout
        assert "Ledger: " in result.stdout


def test_a_broken_ledger_is_never_overwritten(runner):
    install_tap(runner)
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    path = runner.byk_dir / "add.json"
    path.write_text("{not json", encoding="utf-8")

    result = runner.run("add", "hello")

    assert result.returncode == 1
    assert "Failed to parse" in result.stderr
    assert path.read_text(encoding="utf-8") == "{not json"
    assert not alias_file(runner).exists(), "账本读不出来就什么都不装"
