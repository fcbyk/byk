"""`file ... tap:`：只从 GitHub 远程索引路由，只认三段式。

本地 `~/.byk/tap` 不再参与；这里用假 curl 验证请求确实打到了远程索引。
"""

import json
import os
import shlex

INDEX = "https://raw.githubusercontent.com/aaa/byk-bb/HEAD/byk.tap.json"
INDEX_V1 = "https://raw.githubusercontent.com/aaa/byk-bb/v1/byk.tap.json"


def install_fake_curl(tmp_path, routes):
    """按 URL 返回不同内容；routes 是 {url: bytes}。返回 (env, log)。"""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    routes_dir = tmp_path / "routes"
    routes_dir.mkdir()
    log = tmp_path / "curl-urls"

    cases = []
    for index, (url, payload) in enumerate(routes.items()):
        name = f"r{index}"
        if isinstance(payload, str):
            payload = payload.encode()
        (routes_dir / name).write_bytes(payload)
        cases.append(f"  {shlex.quote(url)}) cat {shlex.quote(str(routes_dir / name))};;")

    script = bin_dir / "curl"
    script.write_text(
        "#!/bin/sh\n"
        'url=""\n'
        'for arg in "$@"; do url="$arg"; done\n'
        f'printf \'%s\\n\' "$url" >> {shlex.quote(str(log))}\n'
        'case "$url" in\n'
        + "\n".join(cases)
        + "\n"
        '  *) echo "unexpected url: $url" >&2; exit 22;;\n'
        "esac\n",
        encoding="utf-8",
    )
    script.chmod(0o755)
    return {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}, log


def repo_files(tmp_path, index, target="{}", **extra):
    routes = {INDEX: index, f"{INDEX.rsplit('/', 1)[0]}/aliases/build.byk.json": target}
    routes.update(extra)
    return install_fake_curl(tmp_path, routes)


def test_clone_tap_routes_a_three_part_spec(runner, tmp_path):
    env, log = repo_files(
        tmp_path,
        json.dumps({"build": "aliases/build.byk.json"}).encode(),
        b'{"build": "echo build"}',
    )

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb/build", env=env
    )

    assert result.returncode == 0, result.stderr
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_text(encoding="utf-8") == (
        '{"build": "echo build"}'
    )
    assert INDEX in result.stderr
    assert "Tap build ->" in result.stderr
    assert log.read_text(encoding="utf-8").splitlines()[:2] == [
        INDEX,
        f"{INDEX.rsplit('/', 1)[0]}/aliases/build.byk.json",
    ]


def test_clone_tap_honours_an_explicit_ref(runner, tmp_path):
    index_url = INDEX_V1
    target_url = f"{INDEX_V1.rsplit('/', 1)[0]}/aliases/build.byk.json"
    env, _ = install_fake_curl(
        tmp_path,
        {
            index_url: json.dumps({"build": "aliases/build.byk.json"}).encode(),
            target_url: b'{"build": "echo v1"}',
        },
    )

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb@v1/build", env=env
    )

    assert result.returncode == 0, result.stderr
    assert "echo v1" in (
        runner.byk_dir / "alias" / "ops.byk.json"
    ).read_text(encoding="utf-8")


def test_clone_tap_accepts_an_inline_object(runner, tmp_path):
    env, log = repo_files(
        tmp_path,
        json.dumps({"build": {"build": "echo inline"}}).encode(),
    )

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb/build", env=env
    )

    assert result.returncode == 0, result.stderr
    assert "echo inline" in (
        runner.byk_dir / "alias" / "ops.byk.json"
    ).read_text(encoding="utf-8")
    # 内联对象只取索引，不再下载第二个地址
    assert log.read_text(encoding="utf-8").splitlines() == [INDEX]


def test_clone_tap_never_reads_a_local_index(runner, tmp_path):
    local = runner.byk_dir / "tap" / "aaa" / "byk-bb" / "byk.tap.json"
    local.parent.mkdir(parents=True)
    local.write_text('{"build": {"build": "echo local"}}', encoding="utf-8")

    env, log = repo_files(
        tmp_path,
        json.dumps({"build": "aliases/build.byk.json"}).encode(),
        b'{"build": "echo remote"}',
    )

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb/build", env=env
    )

    assert result.returncode == 0, result.stderr
    assert "echo remote" in (
        runner.byk_dir / "alias" / "ops.byk.json"
    ).read_text(encoding="utf-8")
    assert log.read_text(encoding="utf-8").splitlines()[0] == INDEX


def test_clone_tap_rejects_a_bare_key_without_a_request(runner, tmp_path):
    env, log = repo_files(tmp_path, b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "tap:build", env=env)

    assert result.returncode == 1
    assert "<user>/<repo>" in result.stderr
    assert not log.exists(), "解析失败时不该发请求"


def test_clone_tap_rejects_a_two_part_spec(runner, tmp_path):
    env, log = repo_files(tmp_path, b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb", env=env)

    assert result.returncode == 1
    assert "<user>/<repo>" in result.stderr
    assert not log.exists()


def test_clone_tap_lists_available_keys(runner, tmp_path):
    env, _ = repo_files(
        tmp_path, json.dumps({"other": "x.byk.json"}).encode()
    )

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "tap:aaa/bb/build", env=env
    )

    assert result.returncode == 1
    assert 'Tap key not found: "build"' in result.stderr
    assert "Available: other" in result.stderr


def test_tap_builtin_is_gone(runner):
    result = runner.run("-c", "tap", "list")

    assert result.returncode == 1
    assert "Unknown option: -c" in result.stderr
