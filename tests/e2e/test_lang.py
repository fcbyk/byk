"""`-c lang`：查看或设置界面语言；`config` 内置命令已移除"""

import json


def write_config(runner, value):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def test_lang_defaults_to_auto_and_round_trips(runner):
    bare = runner.run("-c", "lang")
    assert bare.returncode == 0, bare.stderr
    assert bare.stdout.strip() == "auto"

    for value in ("zh", "en", "auto"):
        set_value = runner.run("-c", "lang", value)
        assert set_value.returncode == 0, set_value.stderr

        got = runner.run("-c", "lang")
        assert got.returncode == 0, got.stderr
        assert got.stdout.strip() == value

    config_file = runner.byk_dir / "cli" / "byk.config.json"
    assert json.loads(config_file.read_text(encoding="utf-8"))["lang"] == "auto"


def test_lang_rejects_values_outside_the_enum(runner):
    refused = runner.run("-c", "lang", "fr")
    assert refused.returncode == 1
    assert "Invalid value for lang" in refused.stderr
    assert "Expected: auto, en, zh" in refused.stderr
    assert not (runner.byk_dir / "cli" / "byk.config.json").exists()

    # 大小写不放进枚举：只认小写 zh / en / auto
    uppercase = runner.run("-c", "lang", "ZH")
    assert uppercase.returncode == 1


def test_lang_rejects_extra_arguments_and_unknown_options(runner):
    extra = runner.run("-c", "lang", "zh", "en")
    assert extra.returncode == 1

    option = runner.run("-c", "lang", "--json")
    assert option.returncode == 1
    assert "Unknown option: --json" in option.stderr


def test_lang_write_preserves_other_keys(runner):
    write_config(runner, {"taps": {"ops": "/tmp/ops.byk.json"}, "future": 1})

    set_value = runner.run("-c", "lang", "zh")
    assert set_value.returncode == 0, set_value.stderr

    saved = json.loads(
        (runner.byk_dir / "cli" / "byk.config.json").read_text(encoding="utf-8")
    )
    assert saved == {
        "lang": "zh",
        "taps": {"ops": "/tmp/ops.byk.json"},
        "future": 1,
    }


def test_a_broken_file_reads_as_default_but_refuses_writes(runner):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{not json", encoding="utf-8")

    read = runner.run("-c", "lang")
    assert read.returncode == 0
    assert read.stdout.strip() == "auto"
    assert "Warning: failed to parse" in read.stderr

    refused = runner.run("-c", "lang", "zh")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    assert path.read_text(encoding="utf-8") == "{not json"


def test_hand_written_invalid_lang_falls_back_to_auto(runner):
    write_config(runner, {"lang": "fr"})

    read = runner.run("-c", "lang")
    assert read.returncode == 0
    assert read.stdout.strip() == "auto"
    assert "invalid value for lang" in read.stderr


def test_config_builtin_is_gone_and_frees_its_name(runner):
    gone = runner.run("-c", "config")
    assert gone.returncode == 1
    assert "Unknown builtin: config" in gone.stderr

    listed = runner.run("-c")
    assert listed.returncode == 0
    assert "  lang " in listed.stdout
    assert "  config " not in listed.stdout

    # 第一词的 `config` 仍只是普通别名查找
    runner.prepare_alias_json("mine", {"config": "echo my-config"})
    as_alias = runner.run("--scope", "./mine", "config")
    assert as_alias.returncode == 0, as_alias.stderr


def test_lang_help_shows_usage_and_values(runner):
    r = runner.run("-c", "lang", "-h")
    assert r.returncode == 0
    assert "byk -c lang [OPTIONS] [zh | en | auto]" in r.stdout
    for value in ("auto", "en", "zh"):
        assert value in r.stdout
