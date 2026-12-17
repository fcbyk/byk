"""E2E —— 仪表盘渲染（$desc / 嵌套分组 / cwd 后缀）与 `print` 契约"""

import json
import os


def test_dashboard_shows_description(runner):
    """$desc 替代命令原文出现在仪表盘里"""
    runner.prepare_alias_json(
        "r", {"deploy": {"$cmd": "echo d", "$desc": "部署到生产环境"}}
    )
    r = runner.run()
    assert r.returncode == 0
    assert "部署到生产环境" in r.stdout
    assert "echo d" not in r.stdout


def test_dashboard_falls_back_to_command(runner):
    """未设置 $desc 时显示命令本身"""
    runner.prepare_alias_json("r", {"build": "make build"})
    r = runner.run()
    assert r.returncode == 0
    assert "make build" in r.stdout


def test_dashboard_shows_cwd_suffix(runner):
    """带 $cwd 的别名在仪表盘里附加目录提示"""
    work = runner.home / "work"
    work.mkdir(parents=True, exist_ok=True)
    runner.prepare_alias_json("r", {"w": {"$cmd": "pwd", "$cwd": str(work)}})
    r = runner.run()
    assert r.returncode == 0
    assert "(~/work)" in r.stdout


def test_dashboard_lists_nested_groups(runner, tmp_path):
    """嵌套分组收拢为「Alias group #N」摘要，N 只统计直接子别名"""
    runner.prepare_alias_json(
        "r", {"dev": {"build": "echo b", "sub": {"deep": "echo d"}}}
    )
    # 隔离 cwd，避免把项目根目录的 .byk.json 一并合并进来
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    lines = r.stdout.splitlines()
    idx = lines.index("Aliases:")
    # 内置命令与别名按名字混排，列宽由最长的那一列决定
    listed = [
        line.strip().split("  ")[0] for line in lines[idx + 1 :] if line.strip()
    ]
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


def test_paths_prints_the_cli_home_directories(runner):
    """裸执行只输出家目录相关的三个目录"""
    r = runner.run("-c", "paths")
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert lines[1:-1] == [
        f"CLI Home: {runner.byk_dir}",
        f"Alias: {runner.byk_dir / 'alias'}",
        f"Config: {runner.byk_dir / 'cli' / 'byk.config.json'}",
    ]


def test_paths_lists_no_alias_files_or_workdir(runner, tmp_path):
    """别名文件清单与工作目录都不再输出：单个文件的路径用 `file <目标> path`"""
    runner.prepare_alias_json("g", {"build": "echo g"})
    (tmp_path / "l.byk.json").write_text(json.dumps({"run": "echo l"}), encoding="utf-8")

    r = runner.run("-c", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert len(lines) == 5
    assert not any("@" in line for line in lines)
    assert str(tmp_path) not in r.stdout


def test_print_page_lists_requests(runner):
    """无参 print 就是它的帮助页：每个请求都在，且与 -h 一字不差"""
    r = runner.run("-c", "print")
    assert r.returncode == 0, r.stderr
    assert r.stdout == runner.run("-c", "print", "-h").stdout

    assert "  resolve " in r.stdout
    # 索引只列请求，选项与 JSON 形态写在每个请求自己的帮助页里
    assert "--json" not in r.stdout
    assert "print <REQUEST> -h" in r.stdout
    for removed in ["alias", "check", "completion", "candidates", "paths"]:
        assert f"  {removed} " not in r.stdout, removed


def test_api_paths_json(runner):
    """`paths --json` 只有三个目录，不再有工作目录与别名文件清单"""
    r = runner.run("-c", "paths", "--json")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == {
        "root": str(runner.byk_dir),
        "alias": str(runner.byk_dir / "alias"),
        "config": str(runner.byk_dir / "cli" / "byk.config.json"),
    }


def test_api_paths_does_not_create_dirs(runner):
    """paths 只回答位置，不顺手创建目录"""
    r = runner.run("-c", "paths", "--json")
    assert r.returncode == 0, r.stderr
    assert not runner.byk_dir.exists()


def test_api_paths_rejects_positional_arguments(runner):
    """旧的 `paths <name>` 已去掉：取文件路径交给 `file <目标> path`"""
    r = runner.run("-c", "paths", "root")
    assert r.returncode == 1
    assert "takes no arguments" in r.stderr
    assert "byk -c file <target> path" in r.stderr
    assert r.stdout == ""

    extra = runner.run("-c", "paths", "--json", "root")
    assert extra.returncode == 1
    assert "only takes `--json`" in extra.stderr
    assert extra.stdout == ""


def test_api_paths_rejects_unknown_options(runner):
    r = runner.run("-c", "paths", "--bogus")
    assert r.returncode == 1
    assert "Unknown option: --bogus" in r.stderr
    assert r.stdout == ""


def test_api_paths_help(runner):
    """-h 与 --help 同页；帮助不接受参数"""
    r = runner.run("-c", "paths", "-h")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk -c paths [OPTIONS]" in r.stdout
    assert "--json" in r.stdout
    assert r.stdout == runner.run("-c", "paths", "--help").stdout

    extra = runner.run("-c", "paths", "-h", "root")
    assert extra.returncode == 1
    assert "help takes no arguments" in extra.stderr


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；首词只有别名，没有文件地址"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run("-c", "completion", "candidates", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "file" not in lines
    # 文件地址只跟在 `--scope` / `-c file` 之后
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


def test_api_complete_with_descriptions_file_command_verbs(runner):
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "file", "alias@ops", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "init\tCreate this alias file",
        "destroy\tDelete this alias file",
        "clear\tReset this alias file to an empty object",
        "set\tCreate or update an alias",
        "remove\tRemove an alias or group",
        "json\tShow this alias file's JSON",
        "path\tPrint this alias file's absolute path",
        "rename\tRename this alias file",
        "clone\tCopy a local or remote alias file into this file",
        "merge\tMerge another alias file's top-level aliases into this file",
        "link\tPoint this file at another alias file",
    ]


def test_api_complete_with_descriptions_alias_leaf(runner, tmp_path):
    """合并空间顶层叶子别名补全附带命令描述"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_scoped_keys(runner):
    """`--scope` 之后只补该文件的 key，一层一层来"""
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"start": "echo start"}})
    r = runner.run("-c", "completion", "candidates", "--after-space", "--scope", "alias@ops")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("-c", "completion", "candidates", "--after-space", "--scope", "alias@ops", "dev")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run("-c", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_at_prefix(runner):
    """alias@ 前缀只返回文件命名空间候选"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-c", "completion", "candidates", "-c", "file", "alias@")
    assert r.returncode == 0, r.stderr
    lines = [line for line in r.stdout.split("\n") if line]
    assert lines, "expected at least one alias@ candidate"
    assert all(line.startswith("alias@") for line in lines)


def test_api_complete_file_keys_include_source_path(runner):
    """文件作用域候选附带别名文件路径，家目录显示为 ~"""
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "file", "alias@")
    assert r.returncode == 0, r.stderr
    assert "alias@ops\t~/.byk/alias/ops.byk.json" in r.stdout.splitlines()


def test_api_complete_local_file_key_includes_absolute_path(runner, tmp_path):
    """当前目录的文件 key 附带绝对路径"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "file", "work@p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert f"work@p\t{tmp_path}/p.byk.json" in r.stdout.splitlines()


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
        "-c", "completion", "candidates", "--with-descriptions", "--after-space", "-c", "config"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $VISUAL / $EDITOR",
    ]

    # 别名只补第一个词：空词位置本来就没有候选
    runner.prepare_alias_json("demo", {"hello": "echo hi"})
    r = runner.run("-c", "completion", "candidates", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_builtin_verbs(runner):
    """`-c config` 补动词，说明由命令自己提供"""
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "config", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $VISUAL / $EDITOR",
    ]


def test_api_complete_builtin_names_have_descriptions(runner):
    r = runner.run("-c", "completion", "candidates", "--with-descriptions", "-c", "fi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "file\tedit alias files"
    ]


def test_api_complete_system_flags_work_before_and_after_a_verb(runner):
    """帮助开关在文件 token 后与动词后都是开关"""
    r = runner.run("-c", "completion", "candidates", "-c", "config", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]

    r = runner.run("-c", "completion", "candidates", "-c", "completion", "install", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]


def test_api_complete_system_settings(runner):
    """get / set / unset 按点号地址补，set 之后补该地址的候选值"""
    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "config", "set", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "lang\tInterface language",
        "net.\tHow byk reaches the network",
        "domains.\tExtra file domains",
    ]

    r = runner.run(
        "-c", "completion", "candidates", "--with-descriptions", "-c", "config", "set", "net."
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "net.github\tHow byk reaches GitHub files (gh-proxy is a mirror in mainland China)",
    ]

    r = runner.run("-c", "completion", "candidates", "-c", "config", "set", "net.github", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["direct", "ghproxy"]



def test_api_rejects_unknown_request(runner):
    r = runner.run("-c", "print", "nope")
    assert r.returncode == 1
    assert "unknown request" in r.stderr

def test_api_print_json_must_follow_the_request(runner):
    """--json 属于子命令，写在前面直接报错"""
    r = runner.run("-c", "print", "--json", "resolve", "dev")
    assert r.returncode == 1
    assert "must follow the request" in r.stderr
    assert r.stdout == ""


def test_list_rejects_json(runner):
    r = runner.run("-c", "list", "--json")
    assert r.returncode == 1
    assert "list has no JSON form" in r.stderr
    assert r.stdout == ""
