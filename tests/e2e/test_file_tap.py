"""`byk -c file tap` 特殊文件：把仓库装进 ~/.byk/tap，并验证 clone --tap 不需要改。

`add` 只走 `git clone`；这里用假 git 覆盖参数与失败路径，另有一条用真 git 的本地克隆。
`update` 本质是 `fetch` + `reset --hard`，全部用真 git 的本地仓库验证——
假 git 只会证明「参数拼对了」，证明不了 checkout 真的跟上了上游。
"""

import json
import os
import shlex
import shutil
import subprocess
import sys

import pytest

requires_git = pytest.mark.skipif(shutil.which("git") is None, reason="需要本机 git")

GIT_SCRIPT = """#!{python}
import json, os, sys

with open({spec!r}, encoding="utf-8") as handle:
    spec = json.load(handle)

args = sys.argv[1:]

if spec["exit"]:
    sys.stderr.write(spec["stderr"])
    sys.exit(spec["exit"])

# `git -C <dir> config <key> <value>`：byk 用它把安装时的 ref 记进 checkout
if args[0] == "-C":
    directory, _, key, value = args[1], args[2], args[3], args[4]
    with open(os.path.join(directory, ".git", "config"), "a", encoding="utf-8") as handle:
        handle.write("[%s]\\n\\t%s = %s\\n" % (key.split(".", 1)[0], key.split(".", 1)[1], value))
    sys.exit(0)

# 只有 clone 进日志：其余断言都读盘，不看调用记录
with open({log!r}, "w", encoding="utf-8") as handle:
    handle.write("\\n".join(args) + "\\n")

dest = args[-1]
os.makedirs(dest, exist_ok=True)
git = os.path.join(dest, ".git")
os.makedirs(git, exist_ok=True)
with open(os.path.join(git, "config"), "w", encoding="utf-8") as handle:
    handle.write('[core]\\n\\tbare = false\\n[remote "origin"]\\n\\turl = %s\\n' % args[-2])
for name, text in spec["files"].items():
    path = os.path.join(dest, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)
"""


def write_script(path, body):
    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)


def fake_git(tmp_path, *, files=None, exit_code=0, stderr=""):
    """造一个假 git，返回 (env, log)；log 不存在说明 git 没被调用。"""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    spec_path = tmp_path / "git-spec.json"
    spec_path.write_text(
        json.dumps({"files": files or {}, "exit": exit_code, "stderr": stderr}),
        encoding="utf-8",
    )
    log = tmp_path / "git-args"
    write_script(
        bin_dir / "git",
        GIT_SCRIPT.format(python=sys.executable, spec=str(spec_path), log=str(log)),
    )
    return {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}, log


TAP_REPO = {"byk.tap.json": '{"build": "aliases/build.byk.json"}'}


def checkout_config(runner, key):
    """checkout 的 `.git/config`：来源与 ref 都存在这里，没有账本。"""
    user, repo = key.split("/", 1)
    path = runner.byk_dir / "tap" / user / f"byk-{repo}" / ".git" / "config"
    return path.read_text(encoding="utf-8")


def checkout_ref(runner, key):
    """`byk.ref` 那一行；默认 HEAD 不写。"""
    for line in checkout_config(runner, key).splitlines():
        if line.strip().startswith("ref ="):
            return line.split("=", 1)[1].strip()
    return "HEAD"


def tap_entries(runner):
    if not (runner.byk_dir / "tap").exists():
        return []
    return sorted(path.name for path in (runner.byk_dir / "tap").iterdir())


def add_via_git(runner, tmp_path, **overrides):
    files = overrides.pop("files", TAP_REPO)
    env, log = fake_git(tmp_path, files=files, **overrides)
    return runner.run("-c", "file", "tap", "add", "aaa/bb", env=env), log


def test_add_uses_a_shallow_git_clone(runner, tmp_path):
    result, log = add_via_git(runner, tmp_path)

    assert result.returncode == 0, result.stderr
    repo = runner.byk_dir / "tap" / "aaa" / "byk-bb"
    assert (repo / "byk.tap.json").is_file()
    assert (repo / ".git").is_dir(), "装进来的是真仓库"
    assert "url = https://github.com/aaa/byk-bb.git" in checkout_config(runner, "aaa/bb")
    assert checkout_ref(runner, "aaa/bb") == "HEAD", "默认 ref 不写进 config"

    args = log.read_text(encoding="utf-8").splitlines()
    assert args[0] == "clone"
    assert "--depth" in args and args[args.index("--depth") + 1] == "1"
    assert args[-2] == "https://github.com/aaa/byk-bb.git"


def test_add_adds_the_prefix_once(runner, tmp_path):
    """名字原样当逻辑名字：`aaa/byk-bb` 拉的是 `aaa/byk-byk-bb`。"""
    env, log = fake_git(tmp_path, files=TAP_REPO)

    result = runner.run("-c", "file", "tap", "add", "aaa/byk-bb", env=env)

    assert result.returncode == 0, result.stderr
    assert (runner.byk_dir / "tap" / "aaa" / "byk-byk-bb" / "byk.tap.json").is_file()
    assert "url = https://github.com/aaa/byk-byk-bb.git" in checkout_config(
        runner, "aaa/byk-bb"
    )
    args = log.read_text(encoding="utf-8").splitlines()
    assert args[-2] == "https://github.com/aaa/byk-byk-bb.git", "前缀只加一次"


def test_add_accepts_any_git_url(runner, tmp_path):
    env, log = fake_git(tmp_path, files=TAP_REPO)

    result = runner.run("-c", "file", "tap", "add", "my/tools", "ssh://git@git.example.com/my/tools.git", env=env
    )

    assert result.returncode == 0, result.stderr
    args = log.read_text(encoding="utf-8").splitlines()
    assert args[-2] == "ssh://git@git.example.com/my/tools.git", "URL 原样交给 git"
    assert "--" in args, "URL 必须落在 `--` 之后，不能被当成选项"
    assert "https://github.com/my/tools.git" not in args, "有自定义地址就不该再拼 GitHub"
    config = checkout_config(runner, "my/tools")
    assert "url = ssh://git@git.example.com/my/tools.git" in config, "来源记在 checkout 里"
    assert checkout_ref(runner, "my/tools") == "HEAD"


def test_add_clones_a_local_git_repository(runner, tmp_path):
    """本地路径也能装：不设协议白名单，交给 git 就行。"""
    if shutil.which("git") is None:
        pytest.skip("需要本机 git")

    source = tmp_path / "source"
    source.mkdir()
    (source / "byk.tap.json").write_text('{"build": "aliases/build.byk.json"}')
    for argv in (
        ["init", "-q", str(source)],
        ["-C", str(source), "add", "."],
        [
            "-C",
            str(source),
            "-c",
            "user.email=t@example.com",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "init",
        ],
    ):
        subprocess.run(["git", *argv], check=True, capture_output=True)

    result = runner.run("-c", "file", "tap", "add", "local/scratch", str(source))

    assert result.returncode == 0, result.stderr
    repo = runner.byk_dir / "tap" / "local" / "byk-scratch"
    assert (repo / "byk.tap.json").is_file()
    assert (repo / ".git").is_dir()
    assert f"url = {source}" in checkout_config(runner, "local/scratch")


def test_add_passes_the_pinned_ref_to_git(runner, tmp_path):
    env, log = fake_git(tmp_path, files=TAP_REPO)

    result = runner.run("-c", "file", "tap", "add", "aaa/bb@v1", env=env)

    assert result.returncode == 0, result.stderr
    args = log.read_text(encoding="utf-8").splitlines()
    assert "--branch" in args and args[args.index("--branch") + 1] == "v1"
    assert checkout_ref(runner, "aaa/bb") == "v1", "钉住的 ref 记进 checkout"


def test_add_requires_git(runner, tmp_path):
    empty = tmp_path / "empty"
    empty.mkdir()

    for argv in (["aaa/bb"], ["aaa/bb", "https://git.example.com/aaa/bb.git"]):
        result = runner.run("-c", "file", "tap", "add", *argv, env={"PATH": str(empty)})

        assert result.returncode == 1
        assert "Installing a tap repository requires git" in result.stderr
        assert tap_entries(runner) == []


def test_add_reports_a_missing_repository(runner, tmp_path):
    env, _ = fake_git(tmp_path, exit_code=128, stderr="fatal: repository not found")

    result = runner.run("-c", "file", "tap", "add", "aaa/bb", env=env)

    assert result.returncode == 1
    assert "Failed to clone aaa/bb@HEAD" in result.stderr
    assert "fatal: repository not found" in result.stderr
    assert "check the user, repository, and ref" in result.stderr
    assert tap_entries(runner) == []


def test_add_suggests_a_proxy_for_transport_failures(runner, tmp_path):
    env, _ = fake_git(
        tmp_path,
        exit_code=128,
        stderr="fatal: unable to access 'https://github.com/aaa/bb.git/': CONNECT tunnel failed",
    )

    result = runner.run("-c", "file", "tap", "add", "aaa/bb", env=env)

    assert result.returncode == 1
    assert "set BYK_PROXY and retry" in result.stderr


def test_list_shows_installed_repositories(runner, tmp_path):
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0

    listed = runner.run("-c", "file", "tap", "list")

    assert listed.returncode == 0
    assert "aaa/bb" in listed.stdout
    assert "github" in listed.stdout
    assert "Default: none" in listed.stdout
    assert "HEAD" in listed.stdout
    assert "ok" in listed.stdout


def test_bare_call_equals_list(runner, tmp_path):
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0

    bare = runner.run("-c", "file", "tap")
    listed = runner.run("-c", "file", "tap", "list")

    assert bare.returncode == 0
    assert bare.stdout == listed.stdout


def test_list_forgets_a_hand_deleted_directory(runner, tmp_path):
    """目录就是安装记录：删掉之后 `list` 里什么都不剩。"""
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0
    shutil.rmtree(runner.byk_dir / "tap" / "aaa" / "byk-bb")

    listed = runner.run("-c", "file", "tap", "list")

    assert "No repositories installed" in listed.stdout
    assert "  aaa/bb" not in listed.stdout, "没有表格行，只剩安装提示"


def test_list_marks_a_directory_without_an_index(runner):
    (runner.byk_dir / "tap" / "aaa" / "byk-bb").mkdir(parents=True)

    listed = runner.run("-c", "file", "tap", "list")

    assert "aaa/bb" in listed.stdout
    assert "no index" in listed.stdout


def test_remove_deletes_the_directory_and_the_entry(runner, tmp_path):
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0

    removed = runner.run("-c", "file", "tap", "remove", "aaa/bb")

    assert removed.returncode == 0, removed.stderr
    assert not (runner.byk_dir / "tap" / "aaa").exists()


def test_list_and_remove_work_without_git(runner, tmp_path):
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0

    empty = tmp_path / "empty"
    empty.mkdir()
    env = {"PATH": str(empty)}

    listed = runner.run("-c", "file", "tap", "list", env=env)
    assert listed.returncode == 0
    assert "aaa/bb" in listed.stdout

    removed = runner.run("-c", "file", "tap", "remove", "aaa/bb", env=env)
    assert removed.returncode == 0, removed.stderr
    assert not (runner.byk_dir / "tap" / "aaa").exists()


def test_remove_deletes_a_directory_byk_did_not_create(runner):
    """`remove` 只认目录：`tap/` 下的 `byk-*` 都是它管的范围。"""
    manual = runner.byk_dir / "tap" / "aaa" / "byk-bb"
    manual.mkdir(parents=True)

    result = runner.run("-c", "file", "tap", "remove", "aaa/bb")

    assert result.returncode == 0, result.stderr
    assert not manual.exists()


def test_remove_says_what_is_installed_when_the_name_is_free(runner, tmp_path):
    result, _ = add_via_git(runner, tmp_path)
    assert result.returncode == 0

    result = runner.run("-c", "file", "tap", "remove", "ccc/dd")

    assert result.returncode == 1
    assert "Tap repository is not installed" in result.stderr
    assert "Installed: aaa/bb" in result.stderr


def test_add_refuses_to_overwrite_an_existing_directory(runner, tmp_path):
    env, log = fake_git(tmp_path, files=TAP_REPO)
    (runner.byk_dir / "tap" / "aaa" / "byk-bb").mkdir(parents=True)

    result = runner.run("-c", "file", "tap", "add", "aaa/bb", env=env)

    assert result.returncode == 1
    assert "Tap repository already exists" in result.stderr
    assert not log.exists(), "目录已存在就什么都不该跑"


def test_add_rolls_back_a_repository_without_an_index(runner, tmp_path):
    env, _ = fake_git(tmp_path, files={"README.md": "not a tap repo"})

    result = runner.run("-c", "file", "tap", "add", "aaa/bb", env=env)

    assert result.returncode == 1
    assert "Not a tap repository" in result.stderr
    assert "byk.tap.json" in result.stderr
    assert tap_entries(runner) == [], "坏仓库不能留下任何东西"


def test_added_repository_feeds_clone_tap(runner, tmp_path):
    """装好的仓库直接能被 clone --tap 用上——clone 侧没有为索引改过一行。"""
    env, _ = fake_git(
        tmp_path,
        files={
            "byk.tap.json": '{"build": "aliases/build.byk.json"}',
            "aliases/build.byk.json": '{"build": "echo hi"}',
        },
    )
    assert runner.run("-c", "file", "tap", "add", "aaa/bb", env=env).returncode == 0

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "aaa/bb/build")

    assert result.returncode == 0, result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_text(
        encoding="utf-8"
    ) == '{"build": "echo hi"}'


def test_clone_tap_reads_the_prefixed_repository_it_was_given(runner, tmp_path):
    """`--tap aaa/byk-bb/build` 读的是 `tap/aaa/byk-byk-bb`：名字不读回。"""
    env, _ = fake_git(
        tmp_path,
        files={
            "byk.tap.json": '{"build": "aliases/build.byk.json"}',
            "aliases/build.byk.json": '{"build": "echo hi"}',
        },
    )
    assert runner.run("-c", "file", "tap", "add", "aaa/byk-bb", env=env).returncode == 0

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "aaa/byk-bb/build")

    assert result.returncode == 0, result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_text(
        encoding="utf-8"
    ) == '{"build": "echo hi"}'


def test_a_prefixed_name_is_a_different_repository(runner, tmp_path):
    """装了 `aaa/bb` 不会让 `aaa/byk-bb` 也「已安装」：名字不读回。"""
    env, _ = fake_git(tmp_path, files=TAP_REPO)
    assert runner.run("-c", "file", "tap", "add", "aaa/bb", env=env).returncode == 0

    result = runner.run("-c", "file", "tap", "remove", "aaa/byk-bb")

    assert result.returncode == 1, "带前缀的写法是另一个仓库"
    assert "Tap repository is not installed" in result.stderr, result.stderr
    assert (runner.byk_dir / "tap" / "aaa" / "byk-bb").is_dir(), "原来的仓库不能被删"


def test_a_script_entry_clones_as_the_alias_file_it_generates(runner, tmp_path):
    """值以 .py 结尾时不再是别名文件，而是按 `add --scripts` 解析出来的别名。"""
    env, _ = fake_git(
        tmp_path,
        files={
            "byk.tap.json": '{"hello": "scripts/hello.py"}',
            "scripts/hello.py": "print('hi')\n",
        },
    )
    assert runner.run("-c", "file", "tap", "add", "aaa/bb", env=env).returncode == 0

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "aaa/bb/hello")

    assert result.returncode == 0, result.stderr
    document = json.loads(
        (runner.byk_dir / "alias" / "ops.byk.json").read_text(encoding="utf-8")
    )
    assert list(document) == ["$deps", "hello"]
    assert document["$deps"]["files"][0]["name"] == "hello.py"
    assert document["hello"]["$mode"] == "silent"


def test_add_rejects_a_bad_spec_without_network(runner, tmp_path):
    env, log = fake_git(tmp_path, files=TAP_REPO)

    result = runner.run("-c", "file", "tap", "add", "aaa", env=env)

    assert result.returncode == 1
    assert "Tap repository must be <user>/<repo>" in result.stderr
    assert not log.exists()


def test_add_rejects_a_source_that_looks_like_an_option(runner, tmp_path):
    env, log = fake_git(tmp_path, files=TAP_REPO)

    result = runner.run("-c", "file", "tap", "add", "aaa/bb", "--upload-pack=sh", env=env)

    assert result.returncode == 1
    assert "Invalid source" in result.stderr
    assert not log.exists()


def test_help_lists_the_verbs(runner):
    result = runner.run("-c", "file", "tap", "-h")

    assert result.returncode == 0
    assert "Usage: byk -c file tap" in result.stdout
    assert "Default: none" in result.stdout
    for verb in ("list", "add", "update", "remove"):
        assert verb in result.stdout


def test_help_after_a_verb_shows_its_usage(runner):
    result = runner.run("-c", "file", "tap", "add", "-h")

    assert result.returncode == 0
    assert (
        "Usage: byk -c file tap add [OPTIONS] <user>/<repo>[@<ref>] [<git-url>]"
        in result.stdout
    )
    assert "Sources:" in result.stdout
    assert "git@host:path" in result.stdout
    assert "https://github.com/<user>/byk-<repo>.git" in result.stdout


def test_help_after_an_unknown_verb_still_fails(runner):
    result = runner.run("-c", "file", "tap", "bogus", "-h")

    assert result.returncode == 1
    assert 'Unknown command: "bogus"' in result.stderr


# ── update：把装好的仓库拉到上游当前位置 ──────────────────────────────


def git(*argv, cwd=None):
    subprocess.run(["git", *argv], check=True, capture_output=True, cwd=cwd)


def commit(source, files, message="change"):
    """改几份文件再提交；值写成 `None` 表示删掉那个文件。"""
    for name, text in files.items():
        path = source / name
        if text is None:
            path.unlink()
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    git("-c", "user.email=t@example.com", "-c", "user.name=t", "add", "-A", cwd=source)
    git(
        "-c",
        "user.email=t@example.com",
        "-c",
        "user.name=t",
        "commit",
        "-qm",
        message,
        cwd=source,
    )


def make_upstream(tmp_path, name="upstream", files=None):
    source = tmp_path / name
    source.mkdir()
    git("init", "-q", str(source))
    commit(source, files or TAP_REPO, "init")
    return source


def install(runner, tmp_path, key="local/scratch", name="upstream", files=None):
    source = make_upstream(tmp_path, name=name, files=files)
    result = runner.run("-c", "file", "tap", "add", key, str(source))
    assert result.returncode == 0, result.stderr
    return source


def tap_path(runner, key="local/scratch"):
    """逻辑名字 → 落盘目录：目录带 `byk-` 前缀，账本与显示不带。"""
    user, repo = key.split("/", 1)
    return runner.byk_dir / "tap" / user / f"byk-{repo}"


@requires_git
def test_update_pulls_new_commits(runner, tmp_path):
    source = install(runner, tmp_path)
    commit(source, {"later.byk.json": '{"build": "echo hi"}'})

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 0, result.stderr
    assert "Updated local/scratch" in result.stderr
    assert (tap_path(runner) / "later.byk.json").is_file(), "checkout 要跟上上游"
    assert checkout_ref(runner, "local/scratch") == "HEAD", "更新不改 checkout 的 ref"


@requires_git
def test_update_says_so_when_there_is_nothing_new(runner, tmp_path):
    install(runner, tmp_path)

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 0, result.stderr
    assert "local/scratch is already up to date" in result.stderr


@requires_git
def test_update_follows_a_file_removed_upstream(runner, tmp_path):
    source = install(
        runner,
        tmp_path,
        files={"byk.tap.json": '{"build": "b.byk.json"}', "old.byk.json": "{}"},
    )
    commit(source, {"old.byk.json": None})

    assert runner.run("-c", "file", "tap", "update", "local/scratch").returncode == 0

    assert not (tap_path(runner) / "old.byk.json").exists(), "上游删掉的文件不能留下"


@requires_git
def test_update_follows_the_ref_the_checkout_recorded(runner, tmp_path):
    """命令行没写 `@v1` 也不会跑回默认分支：ref 在 checkout 里。"""
    source = make_upstream(tmp_path)
    git("tag", "v1", cwd=source)
    assert runner.run("-c", "file", "tap", "add", "local/scratch@v1", str(source)).returncode == 0
    commit(source, {"later.byk.json": '{"build": "echo hi"}'})

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 0, result.stderr
    assert "already up to date" in result.stderr
    assert checkout_ref(runner, "local/scratch") == "v1"
    assert not (tap_path(runner) / "later.byk.json").exists()


@requires_git
def test_update_all_walks_the_whole_directory(runner, tmp_path):
    first = install(runner, tmp_path, key="local/one", name="one")
    second = install(runner, tmp_path, key="local/two", name="two")
    commit(first, {"a.byk.json": "{}"})
    commit(second, {"b.byk.json": "{}"})

    result = runner.run("-c", "file", "tap", "update")

    assert result.returncode == 0, result.stderr
    assert "Updated local/one" in result.stderr
    assert "Updated local/two" in result.stderr


@requires_git
def test_update_keeps_going_when_one_repository_fails(runner, tmp_path):
    good = install(runner, tmp_path, key="local/one", name="one")
    gone = install(runner, tmp_path, key="local/two", name="two")
    shutil.rmtree(gone)
    commit(good, {"a.byk.json": "{}"})

    result = runner.run("-c", "file", "tap", "update")

    assert result.returncode == 1
    assert "Updated local/one" in result.stderr, "一份失败不该拦下其余"
    assert "Failed to update local/two@HEAD" in result.stderr
    assert "Failed to update 1 of 2 tap repositories: local/two" in result.stderr


@requires_git
def test_update_rolls_back_a_checkout_without_an_index(runner, tmp_path):
    source = install(runner, tmp_path)
    commit(source, {"byk.tap.json": None, "other.json": "{}"})

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 1
    assert "Not a tap repository" in result.stderr
    assert "the update was rolled back" in result.stderr
    assert (tap_path(runner) / "byk.tap.json").is_file(), "回滚要把索引放回去"


@requires_git
def test_update_refuses_a_checkout_with_local_changes(runner, tmp_path):
    source = install(runner, tmp_path)
    commit(source, {"upstream.byk.json": "{}"})
    local = tap_path(runner) / "byk.tap.json"
    local.write_text('{"build": "edited"}', encoding="utf-8")

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 1
    assert "has local changes" in result.stderr
    assert local.read_text(encoding="utf-8") == '{"build": "edited"}', "本地改动不能被抹掉"


@requires_git
def test_update_reports_a_checkout_that_is_gone(runner, tmp_path):
    install(runner, tmp_path)
    shutil.rmtree(tap_path(runner))

    result = runner.run("-c", "file", "tap", "update", "local/scratch")

    assert result.returncode == 1
    assert "Tap repository is not installed" in result.stderr


def test_update_requires_git(runner, tmp_path):
    repo = tap_path(runner, "aaa/bb")
    (repo / ".git").mkdir(parents=True)
    (repo / "byk.tap.json").write_text(TAP_REPO["byk.tap.json"], encoding="utf-8")
    empty = tmp_path / "empty"
    empty.mkdir()

    result = runner.run("-c", "file", "tap", "update", "aaa/bb", env={"PATH": str(empty)})

    assert result.returncode == 1
    assert "Updating a tap repository requires git" in result.stderr


def test_update_refuses_a_name_without_a_directory(runner):
    result = runner.run("-c", "file", "tap", "update", "aaa/bb")

    assert result.returncode == 1
    assert "Tap repository is not installed" in result.stderr
    assert "Installed: (none)" in result.stderr


def test_update_without_any_repository_is_not_an_error(runner):
    result = runner.run("-c", "file", "tap", "update")

    assert result.returncode == 0
    assert "No repositories installed" in result.stderr
    assert "byk -c file tap add aaa/bb" in result.stderr


def test_update_takes_at_most_one_repository(runner):
    result = runner.run("-c", "file", "tap", "update", "aaa/bb", "ccc/dd")

    assert result.returncode == 1
    assert "update takes one repository, or none" in result.stderr


# ---------- 单 key 与默认仓库 ----------

DEFAULT_INDEX = b'{"build": {"run": "echo default"}}'


def install_fake_curl(tmp_path, payload=DEFAULT_INDEX, exit_code=0, stderr=""):
    """造一个假 curl，返回 (env, args)；args 不存在说明 curl 没被调用。"""
    bin_dir = tmp_path / "curl-bin"
    bin_dir.mkdir()
    args_path = tmp_path / "curl-args"
    lines = ["#!/bin/sh", f"printf '%s\\n' \"$@\" > {shlex.quote(str(args_path))}"]
    if payload is not None:
        payload_path = tmp_path / "curl-payload"
        payload_path.write_bytes(payload)
        lines.append(f"cat {shlex.quote(str(payload_path))}")
    if stderr:
        lines.append(f"printf '%s\\n' {shlex.quote(stderr)} >&2")
    if exit_code:
        lines.append(f"exit {exit_code}")
    script = bin_dir / "curl"
    script.write_text("\n".join(lines) + "\n", encoding="utf-8")
    script.chmod(0o755)
    return {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}, args_path


def write_local_index(runner, key, body):
    """在 ~/.byk/tap/<key> 摆一份本地索引，返回它的目录。"""
    repo = tap_path(runner, key)
    repo.mkdir(parents=True, exist_ok=True)
    (repo / "byk.tap.json").write_text(body, encoding="utf-8")
    return repo


def use_default_repository(runner, key="fcbyk/tap"):
    """单 key 的默认仓库要手动配置；`fcbyk/tap` 在 GitHub 上是 `fcbyk/byk-tap`。"""
    runner.set_config({"tap": {"default": key}})


def cloned(runner, stem="ops"):
    path = runner.byk_dir / "alias" / f"{stem}.byk.json"
    return json.loads(path.read_text(encoding="utf-8"))


def test_single_key_asks_the_default_repository_over_curl(runner, tmp_path):
    use_default_repository(runner)
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert (
        "https://raw.githubusercontent.com/fcbyk/byk-tap/HEAD/byk.tap.json"
        in args_path.read_text(encoding="utf-8")
    )
    assert cloned(runner) == {"run": "echo default"}


def test_an_installed_default_repository_skips_the_network(runner, tmp_path):
    use_default_repository(runner)
    write_local_index(runner, "fcbyk/tap", '{"build": {"run": "echo local"}}')
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert not args_path.exists(), "本地装了默认仓库就不该走网络"
    assert "Tap index: local" in result.stderr
    assert cloned(runner) == {"run": "echo local"}


def test_the_default_repository_wins_over_other_local_indexes(runner, tmp_path):
    use_default_repository(runner)
    write_local_index(runner, "aaa/bb", '{"build": {"run": "echo other"}}')
    env, _ = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert cloned(runner) == {"run": "echo default"}


def test_a_local_default_repository_without_the_key_falls_back_to_others(runner, tmp_path):
    use_default_repository(runner)
    write_local_index(runner, "fcbyk/tap", "{}")
    write_local_index(runner, "aaa/bb", '{"build": {"run": "echo other"}}')
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert not args_path.exists(), "本地有默认仓库时不该再去网络找一个没装的仓库"
    assert cloned(runner) == {"run": "echo other"}


def test_single_key_falls_back_to_local_indexes_when_the_network_fails(runner, tmp_path):
    use_default_repository(runner)
    write_local_index(runner, "aaa/bb", '{"build": {"run": "echo local"}}')
    env, _ = install_fake_curl(
        tmp_path,
        payload=None,
        exit_code=35,
        stderr="curl: (35) Recv failure: Connection reset by peer",
    )

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert cloned(runner) == {"run": "echo local"}


def test_the_default_repository_can_be_changed(runner, tmp_path):
    runner.set_config({"tap": {"default": "my/tools"}})
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert (
        "https://raw.githubusercontent.com/my/byk-tools/HEAD/byk.tap.json"
        in args_path.read_text(encoding="utf-8")
    )


def test_the_default_setting_does_not_strip_a_written_prefix(runner, tmp_path):
    """`my/byk-tools` 指的就是 `my/byk-byk-tools`：设置值也原样当逻辑名字。"""
    runner.set_config({"tap": {"default": "my/byk-tools"}})
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert (
        "https://raw.githubusercontent.com/my/byk-byk-tools/HEAD/byk.tap.json"
        in args_path.read_text(encoding="utf-8")
    )


def test_single_key_reports_ambiguity_only_among_other_repositories(runner, tmp_path):
    use_default_repository(runner)
    write_local_index(runner, "aaa/bb", '{"build": {"run": "echo a"}}')
    write_local_index(runner, "ccc/dd", '{"build": {"run": "echo c"}}')
    env, _ = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 1
    assert "exists in multiple local repositories" in result.stderr
    assert "aaa/bb/build" in result.stderr
    assert "ccc/dd/build" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_single_key_says_where_it_looked(runner, tmp_path):
    use_default_repository(runner)
    env, _ = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 1
    assert 'Tap key "build" is not in the default repository fcbyk/tap' in result.stderr
    assert "No other local tap repositories exist" in result.stderr
    assert "tap.default" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()


def test_without_a_default_repository_only_local_indexes_are_searched(runner, tmp_path):
    """没配 `tap.default`：不问任何仓库，本地索引里有就是答案。"""
    write_local_index(runner, "aaa/bb", '{"build": {"run": "echo local"}}')
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 0, result.stderr
    assert not args_path.exists(), "没有默认仓库就不该触网"
    assert "Tap index: local" in result.stderr
    assert cloned(runner) == {"run": "echo local"}


def test_without_a_default_repository_the_error_names_only_the_local_indexes(
    runner, tmp_path
):
    env, args_path = install_fake_curl(tmp_path)

    result = runner.run("-c", "file", "alias@ops", "clone", "--tap", "build", env=env)

    assert result.returncode == 1
    assert not args_path.exists()
    assert 'Tap key "build" is not in any local tap index' in result.stderr
    assert "No local tap repositories exist" in result.stderr
    assert "default repository" not in result.stderr
    assert "set a default with" in result.stderr


def test_the_default_repository_setting_goes_from_none_to_a_name(runner):
    assert runner.run("-c", "file", "config", "get", "tap.default").stdout.strip() == "none"

    assert (
        runner.run("-c", "file", "config", "set", "tap.default", "my/tools").returncode == 0
    )
    assert runner.run("-c", "file", "config", "get", "tap.default").stdout.strip() == "my/tools"
    assert "Default: my/tools" in runner.run("-c", "file", "tap", "list").stdout

    assert runner.run("-c", "file", "config", "unset", "tap.default").returncode == 0
    assert runner.run("-c", "file", "config", "get", "tap.default").stdout.strip() == "none"
