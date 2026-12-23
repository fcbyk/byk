"""`-c config`：点号地址下的设置；域固定为 work / alias，不可配置"""

import json


def write_config(runner, value):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def test_a_leaf_setting_round_trips(runner):
    set_value = runner.run("-c", "config", "set", "lang", "zh")
    assert set_value.returncode == 0, set_value.stderr

    got = runner.run("-c", "config", "get", "lang")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "zh"

    listed = runner.run("-c", "config")
    assert "lang" in listed.stdout
    assert "zh" in listed.stdout

    unset = runner.run("-c", "config", "unset", "lang")
    assert unset.returncode == 0, unset.stderr

    back = runner.run("-c", "config", "get", "lang")
    assert back.stdout.strip() == "auto"


def test_list_json_fills_in_defaults(runner):
    listed = runner.run("-c", "config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert data == {"lang": "auto"}


def test_old_flat_keys_are_gone(runner, tmp_path):
    write_config(runner, {"banner": "never", "flat-key": "ignored"})

    listed = runner.run("-c", "config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert "ui" not in data
    assert data["lang"] == "auto"


def test_domains_are_not_configurable(runner, tmp_path):
    directory = tmp_path / "proj"
    directory.mkdir()

    # 不能再登记自定义域
    registered = runner.run(
        "-c", "config", "set", "--new", "domains.proj.path", str(directory)
    )
    assert registered.returncode != 0
    assert "Unknown option: --new" in registered.stderr

    # 默认域的路径也不能改
    moved = runner.run("-c", "config", "set", "domains.alias.path", str(directory))
    assert moved.returncode != 0
    assert "Unknown setting" in moved.stderr

    got = runner.run("-c", "config", "get", "domains")
    assert got.returncode != 0
    assert "Unknown setting" in got.stderr


def test_hand_written_domains_are_ignored(runner, tmp_path):
    directory = tmp_path / "proj"
    directory.mkdir()
    (directory / "run.byk.json").write_text(
        json.dumps({"dev": "echo from-domain"}), encoding="utf-8"
    )
    write_config(runner, {"domains": {"proj": {"path": str(directory), "merge": True}}})

    # 未知键不影响设置，也不会被当成域加载
    listed = runner.run("-c", "config", "list", "--json")
    assert listed.returncode == 0, listed.stderr
    assert json.loads(listed.stdout) == {"lang": "auto"}

    scoped = runner.run("--scope", "proj@run", "dev", cwd=str(tmp_path))
    assert scoped.returncode != 0

    checked = runner.run("-c", "check", cwd=str(tmp_path))
    assert checked.returncode == 0, checked.stderr


def test_a_broken_file_reads_as_defaults_but_refuses_writes(runner, tmp_path):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{not json", encoding="utf-8")

    listed = runner.run("-c", "config", "list")
    assert listed.returncode == 0
    assert "Warning: failed to parse" in listed.stderr

    refused = runner.run("-c", "config", "set", "lang", "zh")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    # 原文件一个字节都不该被动
    assert path.read_text() == "{not json"


def test_unknown_settings_suggest_the_nearest_path(runner, tmp_path):
    guessed = runner.run("-c", "config", "get", "lng")
    assert guessed.returncode == 1
    assert "did you mean lang?" in guessed.stderr

    unknown = runner.run("-c", "config", "get", "banner")
    assert unknown.returncode == 1
    assert "Available: lang" in unknown.stderr


def test_help_no_longer_offers_domain_registration(runner):
    r = runner.run("-c", "config", "-h")

    assert r.returncode == 0
    assert "domains.<name>" not in r.stdout
    assert "--new" not in r.stdout
