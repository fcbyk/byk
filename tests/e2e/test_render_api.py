"""E2E —— 仪表盘渲染（--desc / 嵌套分组 / cwd 后缀）与只读输出契约"""

import json
import os


def test_dashboard_shows_description(runner):
    """--desc 替代命令原文出现在仪表盘里"""
    runner.prepare_alias_json(
        "r", {"deploy": {"--cmd": "echo d", "--desc": "部署到生产环境"}}
    )
    r = runner.run()
    assert r.returncode == 0
    assert "部署到生产环境" in r.stdout
    assert "echo d" not in r.stdout


def test_dashboard_falls_back_to_command(runner):
    """未设置 --desc 时显示命令本身"""
    runner.prepare_alias_json("r", {"build": "make build"})
    r = runner.run()
    assert r.returncode == 0
    assert "make build" in r.stdout


def test_dashboard_shows_cwd_suffix(runner):
    """带 --cwd 的别名在仪表盘里附加目录提示"""
    work = runner.home / "work"
    work.mkdir(parents=True, exist_ok=True)
    runner.prepare_alias_json("r", {"w": {"--cmd": "pwd", "--cwd": str(work)}})
    r = runner.run()
    assert r.returncode == 0
    assert "(~/work)" in r.stdout


def test_dashboard_lists_nested_groups(runner, tmp_path):
    """嵌套分组收拢为「Alias group #N」摘要，N 只统计直接子别名"""
    runner.prepare_alias_json(
        "r", {"dev": {"build": "echo b", "sub": {"deep": "echo d"}}}
    )
    # 隔离 cwd，避免把项目根目录的 .byk.json 一并合并进来
    r = runner.run()
    assert r.returncode == 0
    lines = r.stdout.splitlines()
    idx = lines.index("Aliases:")
    # 内置命令与别名按名字混排，列宽由最长的那一列决定
    listed = []
    for line in lines[idx + 1 :]:
        if not line.strip() or not line.startswith("  "):
            break
        listed.append(line.strip().split("  ")[0])
    # 内置命令不在这一页：别名段就是合并空间
    assert listed == ["dev"]
    # 分组只占一行：子层一个都不单独出现
    assert not any("build" in line for line in lines[idx + 1 :]), "分组摘要独占一行"
    assert "Alias group #1" in r.stdout
    assert "#cmd" not in r.stdout


def assert_blank_padded(stdout):
    """输出前后各一空行，内部不留空行"""
    lines = stdout.splitlines()
    assert lines[0] == ""
    assert lines[-1] == ""
    assert all(line for line in lines[1:-1])
    return lines


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；首词只有别名，没有文件地址"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run("-c", "completion", "candidates", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "file" not in lines
    # 文件地址只跟在 `--scope` 之后
    assert not any("@" in line for line in lines)


def test_api_complete_default_has_no_descriptions(runner):
    r = runner.run("-c", "completion", "candidates", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help" in lines
    assert not any("\t" in line for line in lines)


def test_api_complete_with_descriptions_flags(runner):
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help\tPrint help" in lines
    assert "--version\tPrint version" in lines
    assert "--scope\tRun aliases from one file only" in lines
    assert "--only-resolve\tPrint an alias's resolved JSON without running it" in lines
    assert "--list\tList aliases in the merge space" in lines
    assert "-l\tList aliases in the merge space" in lines


def test_api_complete_with_descriptions_alias_leaf(runner, tmp_path):
    """合并空间顶层叶子别名补全附带命令描述"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "")
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "")
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_scoped_keys(runner):
    """`--scope` 之后只补该文件的 key，一层一层来"""
    path = runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"start": "echo start"}})
    tap = runner.run("-c", "tap", "ops", str(path))
    assert tap.returncode == 0, tap.stderr
    r = runner.run("-c", "completion", "candidates", "--after-space", "--scope", "ops")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("-c", "completion", "candidates", "--after-space", "--scope", "ops", "dev")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run("-c", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_scope_bare_value_lists_taps_only(runner):
    """`--scope` 取值位只补已注册 tap；未注册文件与目录不出现"""
    path = runner.prepare_alias_json("r", {"alpha": "echo a"})
    runner.prepare_alias_json("local", {"beta": "echo b"})
    (runner.workdir / "pkg").mkdir()
    tap = runner.run("-c", "tap", "r", str(path))
    assert tap.returncode == 0, tap.stderr
    r = runner.run("-c", "completion", "candidates", "--after-space", "--scope")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["r"]
    r = runner.run("-c", "completion", "candidates", "--scope", "l")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == []


def test_api_complete_file_paths_require_dot_slash(runner, tmp_path):
    """只有显式 `./` 才补当前目录路径：目录带 `/`，文件保留 `.byk.json` 后缀"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    (tmp_path / "pkg").mkdir()
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "--scope", "./", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["./p.byk.json", "./pkg/"]


def test_api_complete_local_file_path_keeps_suffix(runner, tmp_path):
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "--scope", "./p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["./p.byk.json"]


def test_api_completion_script_zsh(runner):
    r = runner.run("-c", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "byk" in r.stdout


def test_api_completion_script_powershell(runner):
    r = runner.run("-c", "completion", "powershell")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout
    assert "--with-descriptions" in r.stdout
    assert "CompletionResult" in r.stdout
    # pwsh 与 Windows PowerShell 共用一份脚本
    r = runner.run("-c", "completion", "pwsh")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout


def test_api_completion_rejects_unknown_shell(runner):
    r = runner.run("-c", "completion", "nushell")
    assert r.returncode == 1
    assert "Unsupported shell" in r.stderr
    assert "powershell" in r.stderr


def test_api_complete_after_space_flag(runner):
    """`--after-space` 等价于末尾空词：5.1 传不了空参数，由调用方声明光标位置"""
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "--after-space", "-c", "lang"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "auto\tFollow the system locale (default)",
        "en\tEnglish",
        "zh\tChinese",
    ]

    # 别名只补第一个词：空词位置本来就没有候选
    runner.prepare_alias_json("demo", {"hello": "echo hi"})
    r = runner.run("-c", "completion", "candidates", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_lang_values(runner):
    """`-c lang` 补三个语言取值，说明由命令自己提供"""
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "lang", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "auto\tFollow the system locale (default)",
        "en\tEnglish",
        "zh\tChinese",
    ]


def test_api_complete_builtin_names_have_descriptions(runner):
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "sk")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "skill\tinstall or print the agent skill"
    ]

    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "la")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "lang\tshow or set the interface language"
    ]


def test_api_complete_system_flags_work_before_and_after_a_verb(runner):
    """帮助开关在文件 token 后与动词后都是开关"""
    r = runner.run("-c", "completion", "candidates", "-c", "lang", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]

    r = runner.run("-c", "completion", "candidates", "-c", "completion", "install", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]


def test_api_complete_system_settings(runner):
    """`-c lang` 后面直接补取值，给过值就不再补"""
    r = runner.run(
        "-c", "completion", "candidates", "-c", "lang", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["auto", "en", "zh"]

    r = runner.run(
        "-c", "completion", "candidates", "-c", "lang", "e"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["en"]

    r = runner.run(
        "-c", "completion", "candidates", "-c", "lang", "zh", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == []


def test_list_rejects_json(runner):
    r = runner.run("--list", "--json")
    assert r.returncode == 1
    assert "list has no JSON form" in r.stderr
    assert r.stdout == ""