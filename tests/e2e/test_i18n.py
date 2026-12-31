"""`lang` 设置：界面语言在启动时按配置定一次，默认 auto 跟随 Unix locale"""

import json


def test_default_is_auto(runner):
    r = runner.run(".config", "get", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"

    r = runner.run(".config", "get", "net.githb")
    assert r.returncode == 1
    assert 'Unknown setting: "net.githb"' in r.stderr


def test_auto_follows_lang(runner):
    r = runner.run(".config", "get", "net.githb", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "未知设置" in r.stderr
    assert "是不是想输入 net.github？" in r.stderr


def test_auto_falls_back_to_english_without_locale(runner):
    r = runner.run(".config", "get", "net.githb", env={"LANG": ""})
    assert r.returncode == 1
    assert "Unknown setting" in r.stderr


def test_locale_precedence_follows_gettext(runner):
    r = runner.run(
        ".config",
        "get",
        "net.githb",
        env={
            "LC_ALL": "en_US.UTF-8",
            "LC_MESSAGES": "zh_CN.UTF-8",
            "LANG": "zh_CN.UTF-8",
        },
    )
    assert r.returncode == 1
    assert "Unknown setting" in r.stderr

    r = runner.run(
        ".config",
        "get",
        "net.githb",
        env={"LC_MESSAGES": "zh_CN.UTF-8", "LANG": "en_US.UTF-8"},
    )
    assert r.returncode == 1
    assert "未知设置" in r.stderr


def test_explicit_lang_overrides_locale(runner):
    runner.set_config({"lang": "en"})
    r = runner.run(".config", "get", "net.githb", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "Unknown setting" in r.stderr

    runner.set_config({"lang": "zh"})
    r = runner.run(".config", "get", "net.githb", env={"LANG": "en_US.UTF-8"})
    assert r.returncode == 1
    assert "未知设置" in r.stderr


def test_zh_switches_messages(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run(".config", "get", "net.githb")
    assert r.returncode == 1
    assert "未知设置" in r.stderr
    assert "是不是想输入 net.github？" in r.stderr


def test_set_lang_then_list_is_chinese(runner):
    r = runner.run(".config", "set", "lang", "zh")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = zh"

    r = runner.run(".config")
    assert r.returncode == 0, r.stderr
    assert "文件路径: " in r.stdout
    assert "界面语言" in r.stdout
    assert "（默认）" in r.stdout
    assert "获取 GitHub 文件的方式" in r.stdout


def test_set_lang_auto(runner):
    r = runner.run(".config", "set", "lang", "auto")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = auto"

    r = runner.run(".config", "get", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"


def test_unset_lang_returns_to_auto(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run(".config", "unset", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = auto（默认）"

    r = runner.run(".config", "get", "net.githb")
    assert r.returncode == 1
    assert "Unknown setting" in r.stderr


def test_invalid_lang_falls_back_to_auto(runner):
    runner.set_config({"lang": "fr"})

    r = runner.run(".config", "get", "lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"
    assert "invalid value for lang" in r.stderr

    r = runner.run(".config", "get", "net.githb", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "未知设置" in r.stderr


def test_alias_desc_follows_lang(runner, tmp_path):
    runner.prepare_alias_json(
        "i18n",
        {
            "build": {"--cmd": "echo build", "--desc": {"zh": "构建", "en": "Build"}},
            "dev": {"--desc": {"zh": "开发", "en": "Development"}, "run": "echo run"},
        },
    )

    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "Build" in r.stdout
    assert "Development" in r.stdout
    assert "构建" not in r.stdout

    r = runner.run(".resolve", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "Build"

    runner.set_config({"lang": "zh"})
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "构建" in r.stdout
    assert "开发" in r.stdout
    assert "Development" not in r.stdout

    r = runner.run(".resolve", "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "构建"


def test_zh_covers_help_pages_and_diagnostics(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "用法:" in r.stdout
    assert "选项:" in r.stdout
    assert "用法: byk [选项] [别名] [子别名]... [参数]..." in r.stdout
    assert "更多帮助：byk .help <命令 | 概念>" in r.stdout
    assert "byk <DOMAIN@NAME>" not in r.stdout

    r = runner.run(".help")
    assert r.returncode == 0, r.stderr
    assert "byk .help [主题]" in r.stdout
    assert "命令:" in r.stdout
    assert "概念:" in r.stdout
    assert "查看某个主题：byk .help <命令 | 概念>" in r.stdout

    r = runner.run("alias@ops.help")
    assert r.returncode == 0, r.stderr
    assert "用法: byk alias@ops.<命令> [选项] [参数]..." in r.stdout

    r = runner.run("alias@ops.set", "-h")
    assert r.returncode == 0, r.stderr
    assert "用法: byk alias@ops.set [选项] [键]" in r.stdout

    r = runner.run(".config", "get", "-h")
    assert r.returncode == 0, r.stderr
    assert "用法: byk .config get [选项] <设置项>" in r.stdout

    r = runner.run(".resolve", "-h")
    assert r.returncode == 0, r.stderr
    assert "用法: byk .resolve [选项] <键> [参数...]" in r.stdout

    r = runner.run(".hash", "-h")
    assert r.returncode == 0, r.stderr
    assert "哈希:" in r.stdout
    assert "按完整性哈希锁校验别名文件。" in r.stdout
    assert "用法: byk .hash [命令 [选项]]" in r.stdout

    r = runner.run(".completion")
    assert r.returncode == 0, r.stderr
    assert "补全:" in r.stdout
    assert "用法: byk .completion [选项] [命令 | <shell>]" in r.stdout

    r = runner.run("nope@x.bogus")
    assert r.returncode == 1
    assert "未知域：" in r.stderr

    r = runner.run("missing")
    assert r.returncode == 1
    assert "找不到别名：missing" in r.stderr

    r = runner.run(".check")
    assert r.returncode == 0, r.stderr
    assert "已扫描" in r.stdout
    assert "没有问题。" in r.stdout