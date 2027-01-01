"""`byk .config`：点号地址下的设置"""

import json


def write_config(runner, value):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def test_settings_are_addressed_by_dotted_paths(runner, tmp_path):
    set_value = runner.run(".config", "set", "net.github", "ghproxy")
    assert set_value.returncode == 0, set_value.stderr

    got = runner.run(".config", "get", "net.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "ghproxy"

    listed = runner.run(".config")
    assert "net.github" in listed.stdout
    assert "ghproxy" in listed.stdout

    unset = runner.run(".config", "unset", "net.github")
    assert unset.returncode == 0, unset.stderr

    back = runner.run(".config", "get", "net.github")
    assert back.stdout.strip() == "direct"


def test_list_json_fills_in_defaults(runner, tmp_path):
    listed = runner.run(".config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert data["net"]["github"] == "direct"
    assert data["lang"] == "auto"
    assert "ui" not in data
    assert "domains" not in data


def test_list_has_no_domains_table(runner, tmp_path):
    listed = runner.run(".config", "list")
    assert listed.returncode == 0, listed.stderr
    assert "domains" not in listed.stdout


def test_domains_are_not_settings(runner, tmp_path):
    directory = tmp_path / "proj"
    directory.mkdir()

    refused = runner.run(".config", "set", "domains.proj.path", str(directory))
    assert refused.returncode == 1
    assert "Unknown setting" in refused.stderr

    got = runner.run(".config", "get", "domains.alias.path")
    assert got.returncode == 1
    assert "Unknown setting" in got.stderr


def test_domain_config_in_the_file_is_ignored(runner, tmp_path):
    directory = tmp_path / "proj"
    directory.mkdir()
    (directory / "run.byk.json").write_text(
        json.dumps({"dev": "echo from-domain"}), encoding="utf-8"
    )
    write_config(
        runner,
        {"domains": {"proj": {"path": str(directory), "merge": True}}},
    )

    # 注册域不再存在：地址报未知域，别名目录也固定在 ~/.byk/alias
    scoped = runner.run("proj@run", "dev", cwd=str(tmp_path))
    assert scoped.returncode == 1
    assert "Unknown domain: proj" in scoped.stderr
    assert "work@" in scoped.stderr
    assert "alias@" in scoped.stderr

    paths = runner.run(".paths", cwd=str(tmp_path))
    assert f"Alias: {runner.byk_dir / 'alias'}" in paths.stdout


def test_the_alias_domain_cannot_be_repointed(runner, tmp_path):
    directory = tmp_path / "elsewhere"
    directory.mkdir()
    (directory / "hi.byk.json").write_text(
        json.dumps({"hi": "echo moved"}), encoding="utf-8"
    )
    write_config(runner, {"domains": {"alias": {"path": str(directory)}}})

    paths = runner.run(".paths", cwd=str(tmp_path))
    assert f"Alias: {runner.byk_dir / 'alias'}" in paths.stdout

    moved = runner.run("hi", cwd=str(tmp_path))
    assert moved.returncode != 0


def test_old_flat_keys_are_gone(runner, tmp_path):
    write_config(runner, {"banner": "never", "net-github": "ghproxy"})

    listed = runner.run(".config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert "ui" not in data
    assert data["net"]["github"] == "direct"


def test_a_broken_file_reads_as_defaults_but_refuses_writes(runner, tmp_path):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{not json", encoding="utf-8")

    listed = runner.run(".config", "list")
    assert listed.returncode == 0
    assert "Warning: failed to parse" in listed.stderr

    refused = runner.run(".config", "set", "net.github", "ghproxy")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    # 原文件一个字节都不该被动
    assert path.read_text() == "{not json"


def test_unknown_settings_suggest_the_nearest_path(runner, tmp_path):
    guessed = runner.run(".config", "get", "net.githb")
    assert guessed.returncode == 1
    assert "did you mean net.github?" in guessed.stderr

    group = runner.run(".config", "get", "net")
    assert group.returncode == 1
    assert "net is a group" in group.stderr


def test_help_no_longer_mentions_domains(runner):
    r = runner.run(".config", "-h")

    assert r.returncode == 0
    assert "domains" not in r.stdout
