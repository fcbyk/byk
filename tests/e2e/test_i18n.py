"""`lang` 设置：界面语言在启动时按配置定一次，默认 auto 跟随 Unix locale"""

import json


def test_default_is_auto(runner):
    r = runner.run("cli.lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"


def test_auto_follows_lang(runner):
    r = runner.run("missing", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "找不到别名：missing" in r.stderr


def test_auto_falls_back_to_english_without_locale(runner):
    r = runner.run("missing", env={"LANG": ""})
    assert r.returncode == 1
    assert "Alias not found: missing" in r.stderr


def test_locale_precedence_follows_gettext(runner):
    r = runner.run(
        "missing",
        env={
            "LC_ALL": "en_US.UTF-8",
            "LC_MESSAGES": "zh_CN.UTF-8",
            "LANG": "zh_CN.UTF-8",
        },
    )
    assert r.returncode == 1
    assert "Alias not found" in r.stderr

    r = runner.run(
        "missing",
        env={"LC_MESSAGES": "zh_CN.UTF-8", "LANG": "en_US.UTF-8"},
    )
    assert r.returncode == 1
    assert "找不到别名" in r.stderr


def test_explicit_lang_overrides_locale(runner):
    runner.set_config({"lang": "en"})
    r = runner.run("missing", env={"LANG": "zh_CN.UTF-8"})
    assert r.returncode == 1
    assert "Alias not found" in r.stderr

    runner.set_config({"lang": "zh"})
    r = runner.run("missing", env={"LANG": "en_US.UTF-8"})
    assert r.returncode == 1
    assert "找不到别名" in r.stderr


def test_zh_switches_messages(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("missing")
    assert r.returncode == 1
    assert "找不到别名：missing" in r.stderr


def test_set_lang_then_help_is_chinese(runner):
    r = runner.run("cli.lang", "zh")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = zh"

    r = runner.run("cli.lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "zh"

    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "用法:" in r.stdout
    assert "选项:" in r.stdout

    r = runner.run("cli.paths")
    assert r.returncode == 0, r.stderr
    assert "CLI 主目录: " in r.stdout


def test_set_lang_auto(runner):
    r = runner.run("cli.lang", "auto")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = auto"

    r = runner.run("cli.lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"


def test_set_lang_auto_returns_to_auto(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("cli.lang", "auto")
    assert r.returncode == 0, r.stderr
    assert r.stderr.strip() == "lang = auto"

    r = runner.run("missing")
    assert r.returncode == 1
    assert "Alias not found" in r.stderr


def test_invalid_lang_falls_back_to_auto(runner):
    runner.set_config({"lang": "fr"})

    r = runner.run("cli.lang")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == "auto"
    assert "invalid value for lang" in r.stderr

    r = runner.run("cli.lang", "fr")
    assert r.returncode == 1
    assert "lang" in r.stderr


def test_alias_desc_follows_lang(runner, tmp_path):
    path = runner.prepare_alias_json(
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

    r = runner.run("alias.resolve", str(path), "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "Build"

    runner.set_config({"lang": "zh"})
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "构建" in r.stdout
    assert "开发" in r.stdout
    assert "Development" not in r.stdout

    r = runner.run("alias.resolve", str(path), "build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["description"] == "构建"


def test_zh_covers_help_pages_and_diagnostics(runner):
    runner.set_config({"lang": "zh"})

    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    assert "用法:" in r.stdout
    assert "选项:" in r.stdout
    assert "用法: byk [选项] [别名] [子别名]... [参数]..." in r.stdout
    assert "别名目录: ~/.byk/alias" in r.stdout

    r = runner.run("alias.file")
    assert r.returncode == 0, r.stderr
    assert "用法: byk alias.file <目标> [选项] [命令] [参数]..." in r.stdout
    assert "别名目录:" not in r.stdout
    assert "别名文件路径；可省略 .byk.json，目录表示其下的 .byk.json" in r.stdout

    r = runner.run("alias.file", runner.alias_file("ops"), "set", "-h")
    assert r.returncode == 0, r.stderr
    assert (
        "用法: byk alias.file ~/.byk/alias/ops.byk.json set [选项] [键]" in r.stdout
    )

    r = runner.run("alias.help")
    assert r.returncode == 0, r.stderr
    assert "alias.resolve(path: string, ...args: string[])" in r.stdout
    assert "解析一个别名文件里的别名但不执行" in r.stdout
    assert "alias.ref\n" in r.stdout
    assert "通过 ref 访问别名目录下的别名文件" in r.stdout
    assert "alias.anon(...args: string[])" in r.stdout
    assert "运行别名目录下匿名文件里的别名" in r.stdout

    r = runner.run("alias.hash.help")
    assert r.returncode == 0, r.stderr
    assert "hash.lock(path?: string)" in r.stdout
    assert "hash.update(path?: string, yes: boolean = false)" in r.stdout
    assert "按当前别名文件重建指定目录的哈希锁文件" in r.stdout
    assert "查看指定目录的哈希锁状态" in r.stdout

    r = runner.run("cli.completion.status")
    assert r.returncode == 0, r.stderr
    assert "补全:" in r.stdout
    assert "文件路径:" in r.stdout

    r = runner.run("alias.file", "nope@x", "bogus")
    assert r.returncode == 1
    assert "不是别名文件：" in r.stderr

    r = runner.run("missing")
    assert r.returncode == 1
    assert "找不到别名：missing" in r.stderr

    r = runner.run("alias.check")
    assert r.returncode == 0, r.stderr
    assert "已扫描" in r.stdout
    assert "没有问题。" in r.stdout
