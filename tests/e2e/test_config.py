"""E2E —— 配置文件：设置对象（cli.proxy.github）与旧域配置的移除"""

import json


def write_config(runner, value):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def test_proxy_github_setting_round_trip(runner):
    set_value = runner.run("cli.proxy.github", "ghproxy")
    assert set_value.returncode == 0, set_value.stderr

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "ghproxy"

    direct = runner.run("cli.proxy.github", "direct")
    assert direct.returncode == 0, direct.stderr
    assert runner.run("cli.proxy.github").stdout.strip() == "direct"


def test_old_flat_keys_are_gone(runner, tmp_path):
    write_config(runner, {"banner": "never", "net-github": "ghproxy"})

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "direct"


def test_a_broken_file_reads_as_defaults_but_refuses_writes(runner):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{not json", encoding="utf-8")

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0
    assert "Warning: failed to parse" in got.stderr
    assert got.stdout.strip() == "direct"

    refused = runner.run("cli.proxy.github", "ghproxy")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    # 原文件一个字节都不该被动
    assert path.read_text() == "{not json"


def test_domain_object_route_is_gone(runner):
    r = runner.run("alias.domain.list")
    assert r.returncode == 1
    assert "Unknown property: domain" in r.stderr
    assert "Available properties:" in r.stderr
    assert "domain" not in r.stdout


def test_legacy_domains_config_is_ignored(runner, tmp_path):
    """域配置已移除：config 里残留的 domains 不再改变别名根目录"""
    moved = tmp_path / "moved"
    moved.mkdir(parents=True, exist_ok=True)
    write_config(runner, {"domains": {"alias": {"path": str(moved)}}})

    paths = runner.run("cli.paths", cwd=str(tmp_path))
    assert paths.returncode == 0, paths.stderr
    assert f"Alias: {runner.byk_dir / 'alias'}" in paths.stdout
    assert str(moved) not in paths.stdout
