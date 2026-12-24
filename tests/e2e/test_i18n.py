"""`lang` 设置：界面语言在启动时按配置定一次，默认 auto 跟随 Unix locale"""

import json


def test_default_is_auto(runner):
    r = runner.run("-c", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"


def test_auto_follows_lang(runner):
    r = runner.run("-c", "lang", "fr", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr
    assert "应为：auto, en, zh" in r.stderr


def test_auto_falls_back_to_english_without_locale(runner):
    r = runner.run("-c", "lang", "fr", env={"LANG": ""})
    assert r.returncode == 1
    assert "Invalid value for lang" in r.stderr


def test_locale_precedence_follows_gettext(runner):
    r = runner.run(
        "-c",
        "lang",
        "fr",
        env={
            "LC_ALL": "en_US.UTF-8",
            "LC_MESSAGES": "zh_CN.UTF-8",
            "LANG": "zh_CN.UTF-8",
        },
    )
    assert r.returncode == 1
    assert "Invalid value for lang" in r.stderr

    r = runner.run(
        "-c",
        "lang",
        "fr",
        env={"LC_MESSAGES": "zh_CN.UTF-8", "LANG": "en_US.UTF-8"},
    )
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr


def test_explicit_lang_overrides_locale(runner):
    runner.set_config({"lang": "en"})
    r = runner.run("-c", "lang", "fr", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "Invalid value for lang" in r.stderr

    runner.set_config({"lang": "zh"})
    r = runner.run("-c", "lang", "fr", env={"LANG": "en_US.UTF-8"})
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr


def test_set_lang_zh_switches_messages_and_reads_back(runner):
    r = runner.run("-c", "lang", "zh")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = zh"

    r = runner.run("-c", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "zh"

    r = runner.run("-c", "lang", "fr")
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr


def test_set_lang_auto_restores_locale(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("-c", "lang", "auto")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = auto"

    r = runner.run("-c", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"

    r = runner.run("-c", "lang", "fr", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr


def test_invalid_lang_falls_back_to_auto(runner):
    runner.set_config({"lang": "fr"})

    r = runner.run("-c", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"
    assert "invalid value for lang" in r.stderr

    r = runner.run("-c", "lang", "fr", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "lang 的值无效" in r.stderr


def test_alias_desc_follows_lang(runner, tmp_path):
    runner.prepare_alias_json(
        "i18n",
        {
            "build": {"--cmd": "echo build", "--desc": {"zh": "构建", "en": "Build"}},
            "dev": {"--desc": {"zh": "开发", "en": "Development"}, "run": "echo run"},
        },
    )
    alias_file = runner.workdir / "i18n.byk.json"
    runner.run("-c", "tap", "i18n", str(alias_file))

    r = runner.run()
    assert r.returncode == 0, r.stderr
    assert "Build" in r.stdout
    assert "Development" in r.stdout
    assert "构建" not in r.stdout

    r = runner.run("--only-resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "Build"

    switched = runner.run("-c", "lang", "zh")
    assert switched.returncode == 0, switched.stderr
    r = runner.run()
    assert r.returncode == 0, r.stderr
    assert "构建" in r.stdout
    assert "开发" in r.stdout
    assert "Development" not in r.stdout

    r = runner.run("--only-resolve", "build")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "构建"


def test_zh_covers_help_pages_and_diagnostics(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "用法:" in r.stdout
    assert "选项:" in r.stdout
    assert "用法: byk [选项] [别名 [子别名]...] [参数]..." in r.stdout
    assert "byk -c [命令] [参数]..." in r.stdout
    zh_usage_idx = next(
        i for i, line in enumerate(r.stdout.splitlines()) if line.startswith("用法:")
    )
    assert r.stdout.splitlines()[zh_usage_idx + 1] == "      byk -c [命令] [参数]..."
    assert "命令:" in r.stdout
    assert r.stdout.splitlines()[-4:] == [
        "使用 byk -c tap 查看已注册的tap。",
        "--scope选项后的相对路径必须以 `./` 开头，裸名字表示一个tap。",
        "每个命令自行说明参数：byk -c <命令> -h。",
        "",
    ]

    bare_c = runner.run("-c")
    assert bare_c.returncode == 1
    assert bare_c.stdout == ""
    assert bare_c.stderr.strip() == "-c 后缺少 <命令>"

    assert "路径:" not in r.stdout
    bare_scope = runner.run("--scope")
    assert bare_scope.returncode == 1
    assert bare_scope.stdout == ""
    assert bare_scope.stderr.strip() == "--scope 后缺少 <TAP | 路径>"

    r = runner.run("-c", "lang", "-h")
    assert r.returncode == 0, r.stderr
    assert "用法: byk -c lang [选项] [zh | en | auto]" in r.stdout
    assert "取值:" in r.stdout

    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "--only-resolve" in r.stdout
    assert "把别名解析成 JSON 而不执行" in r.stdout
    assert "-l, --list [数量]" in r.stdout
    assert "-l, --list [COUNT]" not in r.stdout
    assert "--scope <TAP | 路径>" in r.stdout
    assert "-c <命令>" in r.stdout
    assert "--scope <TAP | PATH>" not in r.stdout
    assert "-c <COMMAND>" not in r.stdout
    assert "列出合并空间里的别名" in r.stdout

    r = runner.run("-c", "completion")
    assert r.returncode == 0, r.stderr
    assert "补全:" in r.stdout
    assert "用法: byk -c completion [选项] [命令 | <shell>]" in r.stdout

    r = runner.run("missing")
    assert r.returncode == 1
    assert "找不到别名：missing" in r.stderr

    r = runner.run("-c", "check")
    assert r.returncode == 0, r.stderr
    assert "已扫描" in r.stdout
    assert "没有问题。" in r.stdout
