"""`byk -c add` / `byk -c remove`：从本地 tap 装一个别名文件，或用 --scripts 把脚本写成别名，再按账本删掉。

add = 自动命名 + clone --tap + deps install + 记账（脚本模式换成写别名文件 + deps
install），remove = 查账本 + destroy + 清账本。这里用本地 tap 仓库和本机脚本跑全流程
（不碰网络），验证落点、账本、依赖目录的联动，以及「账本没有的文件一律不碰」这条边界。
"""

import json

import pytest

BY_TAP_INDEX = '{"hello": "aliases/hello.byk.json"}'
HELLO_FILE = '{"hello": "echo hi"}'
STEM = "aaa_bb_hello"
ENABLED: dict = {}


@pytest.fixture(autouse=True)
def _reset_config(runner):
    """`set_config` 是整份覆盖，先写一份空设置，免得沿用别的用例留下的域表。"""
    runner.set_config(ENABLED)


def install_tap(runner, index=BY_TAP_INDEX, alias_body=HELLO_FILE, user="aaa", repo="bb"):
    """在 ~/.byk/tap/<user>/byk-<repo> 摆一份本地 tap 仓库，并让它当默认仓库。

    单 key 的查找先问默认仓库；把默认仓库指到这份本地仓库，测试就不碰网络。
    """
    repo_dir = runner.byk_dir / "tap" / user / f"byk-{repo}"
    (repo_dir / "aliases").mkdir(parents=True, exist_ok=True)
    (repo_dir / "byk.tap.json").write_text(index, encoding="utf-8")
    (repo_dir / "aliases" / "hello.byk.json").write_text(alias_body, encoding="utf-8")
    runner.set_config({**ENABLED, "tap": {"default": f"{user}/{repo}"}})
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

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 0, result.stderr
    assert "Installed aaa/bb/hello" in result.stderr
    assert json.loads(alias_file(runner).read_text(encoding="utf-8")) == {
        "hello": "echo hi"
    }
    assert ledger(runner) == {"aaa/bb/hello": STEM}


def test_add_refuses_a_second_install(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 1
    assert "Already installed: aaa/bb/hello" in result.stderr
    assert ledger(runner) == {"aaa/bb/hello": STEM}


def test_add_never_overwrites_a_hand_made_file(runner):
    install_tap(runner)
    path = alias_file(runner)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('{"mine": "echo mine"}', encoding="utf-8")

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 1
    assert "File already exists" in result.stderr
    assert json.loads(path.read_text(encoding="utf-8")) == {"mine": "echo mine"}
    assert ledger(runner) == {}, "没装成功就不能记账"


def test_add_installs_the_declared_dependencies(runner):
    install_tap(
        runner,
        alias_body='{"$deps": {"files": ["../data.txt"]}, "hello": "echo hi"}',
    )
    (runner.byk_dir / "tap" / "aaa" / "byk-bb" / "data.txt").write_text("payload")

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 0, result.stderr
    deps = runner.byk_dir / "alias" / ".byk_deps" / STEM
    assert (deps / "data.txt").read_text() == "payload"


def test_add_without_arguments_lists_the_ledger(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")

    result = runner.run("-c", "add")

    assert result.returncode == 0, result.stderr
    assert "aaa/bb/hello" in result.stdout
    assert "ok" in result.stdout


def test_remove_takes_the_file_and_the_dependencies(runner):
    install_tap(
        runner,
        alias_body='{"$deps": {"files": ["../data.txt"]}, "hello": "echo hi"}',
    )
    (runner.byk_dir / "tap" / "aaa" / "byk-bb" / "data.txt").write_text("payload")
    runner.run("-c", "add", "hello")
    deps = runner.byk_dir / "alias" / ".byk_deps" / STEM
    assert deps.is_dir()

    result = runner.run("-c", "remove", "hello")

    assert result.returncode == 0, result.stderr
    assert "Removed" in result.stderr
    assert not alias_file(runner).exists()
    assert not deps.exists()
    assert ledger(runner) == {}


def test_remove_accepts_the_full_name(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")

    result = runner.run("-c", "remove", "aaa/bb/hello")

    assert result.returncode == 0, result.stderr
    assert not alias_file(runner).exists()


def test_remove_never_touches_a_file_the_ledger_does_not_know(runner):
    install_tap(runner)
    path = alias_file(runner)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('{"hello": "echo mine"}', encoding="utf-8")

    result = runner.run("-c", "remove", "aaa/bb/hello")

    assert result.returncode == 1
    assert "Not installed by add" in result.stderr
    assert path.exists()


def test_remove_clears_the_ledger_when_the_file_is_already_gone(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")
    alias_file(runner).unlink()

    result = runner.run("-c", "remove", "hello")

    assert result.returncode == 0, result.stderr
    assert "removed ledger entry only" in result.stderr
    assert ledger(runner) == {}


def test_remove_reports_an_ambiguous_key(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")
    install_tap(runner, user="ccc", repo="dd")
    runner.run("-c", "add", "ccc/dd/hello")

    result = runner.run("-c", "remove", "hello")

    assert result.returncode == 1
    assert "matches multiple entries" in result.stderr
    assert "  aaa/bb/hello" in result.stderr
    assert "  ccc/dd/hello" in result.stderr
    assert alias_file(runner).exists()
    assert len(ledger(runner)) == 2


def test_remove_requires_a_recorded_target(runner):
    install_tap(runner)

    result = runner.run("-c", "remove", "aaa/bb/hello")

    assert result.returncode == 1
    assert "Not installed by add" in result.stderr


def test_help_pages(runner):
    for argv in (["-c", "add", "-h"], ["-c", "remove", "--help"]):
        result = runner.run(*argv)
        assert result.returncode == 0, result.stderr
        assert "Usage: byk" in result.stdout
        assert "Ledger: " in result.stdout


def test_a_broken_ledger_is_never_overwritten(runner):
    install_tap(runner)
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    path = runner.byk_dir / "add.json"
    path.write_text("{not json", encoding="utf-8")

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 1
    assert "Failed to parse" in result.stderr
    assert path.read_text(encoding="utf-8") == "{not json"
    assert not alias_file(runner).exists(), "账本读不出来就什么都不装"


SCRIPT = """\
# /// byk-alias
# desc = "say hello"
# files = ["data.txt"]
# ///
import pathlib
import sys

data = pathlib.Path(__file__).parent / "data.txt"
print("hello", data.read_text().strip(), *sys.argv[1:])
"""


def script_home(runner):
    """脚本放在隔离 HOME 里，不碰 pytest 的 tmp_path。"""
    path = runner.home / "scripts"
    path.mkdir(parents=True, exist_ok=True)
    return path


def real(path):
    return str(path.resolve())


def test_add_scripts_turns_a_script_into_an_alias(runner):
    source = script_home(runner) / "hello.py"
    source.write_text(SCRIPT, encoding="utf-8")
    (source.parent / "data.txt").write_text("payload", encoding="utf-8")

    result = runner.run("-c", "add", "--scripts", str(source))

    assert result.returncode == 0, result.stderr
    assert "Installed scripts/hello" in result.stderr
    document = json.loads(
        (runner.byk_dir / "alias" / "scripts_hello.byk.json").read_text(encoding="utf-8")
    )
    assert document["hello"]["$desc"] == "say hello"
    assert document["$deps"]["files"][0]["name"] == "hello.py"
    assert document["$deps"]["files"][0]["src"] == real(source)
    assert document["$deps"]["files"][1] == real(source.parent / "data.txt")
    assert ledger(runner) == {"scripts/hello": "scripts_hello"}

    run = runner.run("hello", "there")

    assert run.returncode == 0, run.stderr
    assert "hello payload there" in run.stdout


def test_remove_accepts_the_scripts_full_name(runner):
    source = script_home(runner) / "hello.py"
    source.write_text(SCRIPT, encoding="utf-8")
    runner.run("-c", "add", "--scripts", str(source))

    result = runner.run("-c", "remove", "scripts/hello")

    assert result.returncode == 0, result.stderr
    assert not (runner.byk_dir / "alias" / "scripts_hello.byk.json").exists()
    assert ledger(runner) == {}


def test_remove_reports_an_ambiguous_script_key(runner):
    install_tap(runner)
    runner.run("-c", "add", "hello")
    source = script_home(runner) / "hello.py"
    source.write_text(SCRIPT, encoding="utf-8")
    runner.run("-c", "add", "--scripts", str(source))

    result = runner.run("-c", "remove", "hello")

    assert result.returncode == 1
    assert "  aaa/bb/hello" in result.stderr
    assert "  scripts/hello" in result.stderr
    assert len(ledger(runner)) == 2


def test_add_scripts_refuses_a_second_install(runner):
    source = script_home(runner) / "hello.py"
    source.write_text(SCRIPT, encoding="utf-8")
    runner.run("-c", "add", "--scripts", str(source))

    result = runner.run("-c", "add", "--scripts", str(source))

    assert result.returncode == 1
    assert "Already installed: scripts/hello" in result.stderr


def install_tap_script(runner, index='{"hello": "scripts/hello.py"}'):
    """本地 tap 仓库里放一份脚本，索引直接指向它。"""
    repo_dir = runner.byk_dir / "tap" / "aaa" / "byk-bb"
    (repo_dir / "scripts").mkdir(parents=True, exist_ok=True)
    (repo_dir / "byk.tap.json").write_text(index, encoding="utf-8")
    (repo_dir / "scripts" / "hello.py").write_text(SCRIPT, encoding="utf-8")
    (repo_dir / "scripts" / "data.txt").write_text("payload", encoding="utf-8")
    runner.set_config({**ENABLED, "tap": {"default": "aaa/bb"}})
    return repo_dir


def test_a_tap_script_entry_installs_like_add_scripts(runner):
    repo_dir = install_tap_script(runner)

    result = runner.run("-c", "add", "hello")

    assert result.returncode == 0, result.stderr
    assert "Installed aaa/bb/hello" in result.stderr
    document = json.loads(alias_file(runner).read_text(encoding="utf-8"))
    assert document["hello"]["$desc"] == "say hello"
    assert document["$deps"]["files"][0]["src"] == real(repo_dir / "scripts" / "hello.py")
    assert document["$deps"]["files"][1] == real(repo_dir / "scripts" / "data.txt")
    assert ledger(runner) == {"aaa/bb/hello": STEM}

    run = runner.run("hello", "there")

    assert run.returncode == 0, run.stderr
    assert "hello payload there" in run.stdout


def test_the_tap_key_names_the_alias(runner):
    """索引的 key 就是别名名：脚本头部的 name 只属于 `add --scripts`。"""
    install_tap_script(
        runner,
        index='{"greet": "scripts/hello.py"}',
    )
    repo_dir = runner.byk_dir / "tap" / "aaa" / "byk-bb"
    body = SCRIPT.replace(
        '# /// byk-alias\n', '# /// byk-alias\n# name = "mine"\n', 1
    )
    (repo_dir / "scripts" / "hello.py").write_text(body, encoding="utf-8")

    result = runner.run("-c", "add", "greet")

    assert result.returncode == 0, result.stderr
    assert "is ignored; the tap key" in result.stderr
    document = json.loads(alias_file(runner, "aaa_bb_greet").read_text(encoding="utf-8"))
    assert "greet" in document
    assert "mine" not in document

    run = runner.run("greet", "there")

    assert run.returncode == 0, run.stderr
    assert "hello payload there" in run.stdout


def test_add_accepts_a_key_named_like_a_builtin(runner):
    # 名字不再被内置命令占用：`file` 这个别名与 `-c file` 各走各的
    install_tap_script(runner, index='{"file": "scripts/hello.py"}')

    result = runner.run("-c", "add", "file")

    assert result.returncode == 0, result.stderr
    assert "Installed aaa/bb/file" in result.stderr
