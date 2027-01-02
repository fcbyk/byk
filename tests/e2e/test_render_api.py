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
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0
    lines = r.stdout.splitlines()
    idx = lines.index("Aliases:")
    # 内置命令与别名按名字混排，列宽由最长的那一列决定
    section = []
    for line in lines[idx + 1 :]:
        if not line.strip():
            break
        section.append(line)
    listed = [line.strip().split("  ")[0] for line in section]
    # 内置命令不在这一页：别名段就是合并空间
    assert listed == ["dev"]
    # 分组只占一行：子层一个都不单独出现
    assert not any("build" in line for line in section), "分组摘要独占一行"
    assert "Alias group #1" in r.stdout
    assert "#cmd" not in r.stdout


def assert_blank_padded(stdout):
    """输出前后各一空行，内部不留空行"""
    lines = stdout.splitlines()
    assert lines[0] == ""
    assert lines[-1] == ""
    assert all(line for line in lines[1:-1])
    return lines


def plain_lines(stdout):
    assert stdout.endswith("\n")
    assert not stdout.endswith("\n\n")
    assert not stdout.startswith("\n")
    lines = stdout.splitlines()
    assert all(lines)
    return lines


def test_paths_cli_prints_home_and_alias_directories(runner, tmp_path):
    """`.paths cli` 只输出家目录与别名目录，不带前后空行"""
    r = runner.run(".paths", "cli", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert plain_lines(r.stdout) == [
        f"Home directory: {runner.fcbyk_home}",
        f"Alias directory: {runner.alias_dir}",
    ]


def test_paths_bare_prints_cli_work_and_alias_sections(runner, tmp_path):
    """裸执行按 cli、work、alias 三段输出，段间用横线分隔"""
    runner.prepare_alias_json("g", {"build": "echo g"})
    local = tmp_path / "l.byk.json"
    local.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")

    r = runner.run(".paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = plain_lines(r.stdout)
    separator = "-" * 27
    assert lines[0] == f"Home directory: {runner.fcbyk_home}"
    assert lines[1] == f"Alias directory: {runner.alias_dir}"
    assert lines[2] == separator
    key, path = lines[3].split(": ", 1)
    assert key == "work@l"
    assert os.path.realpath(path) == os.path.realpath(local)
    assert lines[4] == separator
    key, path = lines[5].split(": ", 1)
    assert key == "alias@g"
    assert os.path.realpath(path) == os.path.realpath(
        runner.alias_dir / "g.byk.json"
    )
    assert len(lines) == 6


def test_paths_bare_skips_empty_file_sections(runner, tmp_path):
    """空的 work / alias 段会跳过，不留相邻的两条分隔线"""
    runner.prepare_alias_json("g", {"build": "echo g"})

    r = runner.run(".paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = plain_lines(r.stdout)
    separator = "-" * 27
    assert sum(line == separator for line in lines) == 1
    assert not any(line.startswith("work@") for line in lines)
    assert lines[2] == separator
    assert lines[3].startswith("alias@g: ")


def test_paths_single_target(runner, tmp_path):
    """`.paths work` / `.paths alias` 只打对应域的别名文件"""
    runner.prepare_alias_json("g", {"build": "echo g"})
    local = tmp_path / "l.byk.json"
    local.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")

    work = runner.run(".paths", "work", cwd=str(tmp_path))
    assert work.returncode == 0, work.stderr
    lines = plain_lines(work.stdout)
    assert len(lines) == 1, work.stdout
    key, path = lines[0].split(": ", 1)
    assert key == "work@l"
    assert os.path.realpath(path) == os.path.realpath(local)

    alias = runner.run(".paths", "alias", cwd=str(tmp_path))
    assert alias.returncode == 0, alias.stderr
    lines = plain_lines(alias.stdout)
    assert len(lines) == 1, alias.stdout
    key, path = lines[0].split(": ", 1)
    assert key == "alias@g"
    assert os.path.realpath(path) == os.path.realpath(
        runner.alias_dir / "g.byk.json"
    )


def test_paths_empty_target_prints_none(runner, tmp_path):
    """目标域里没有别名文件时输出 none，而不是空白"""
    work = runner.run(".paths", "work", cwd=str(tmp_path))
    assert work.returncode == 0, work.stderr
    assert work.stdout == "none\n"

    alias = runner.run(".paths", "alias", cwd=str(tmp_path))
    assert alias.returncode == 0, alias.stderr
    assert alias.stdout == "none\n"


def test_api_paths_json(runner, tmp_path):
    """裸 `paths --json` 是 cli/work/alias 三段对象"""
    runner.prepare_alias_json("g", {"build": "echo g"})
    local = tmp_path / "l.byk.json"
    local.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")

    r = runner.run(".paths", "--json", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    data = json.loads(r.stdout)
    assert data["cli"] == {
        "root": str(runner.fcbyk_home),
        "alias": str(runner.alias_dir),
    }
    assert list(data["work"]) == ["work@l"]
    assert os.path.realpath(data["work"]["work@l"]) == os.path.realpath(local)
    assert list(data["alias"]) == ["alias@g"]
    assert os.path.realpath(data["alias"]["alias@g"]) == os.path.realpath(
        runner.alias_dir / "g.byk.json"
    )

    cli = runner.run(".paths", "cli", "--json", cwd=str(tmp_path))
    assert cli.returncode == 0, cli.stderr
    assert json.loads(cli.stdout) == data["cli"]

    work = runner.run(".paths", "--json", "work", cwd=str(tmp_path))
    assert work.returncode == 0, work.stderr
    assert list(json.loads(work.stdout)) == ["work@l"]

    alias = runner.run(".paths", "alias", "--json", cwd=str(tmp_path))
    assert alias.returncode == 0, alias.stderr
    assert list(json.loads(alias.stdout)) == ["alias@g"]


def test_api_paths_does_not_create_dirs(runner, tmp_path):
    """paths 只回答位置，不顺手创建目录"""
    r = runner.run(".paths", "--json", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    data = json.loads(r.stdout)
    assert data["work"] == {}
    assert data["alias"] == {}
    assert not runner.fcbyk_home.exists()


def test_api_paths_rejects_unknown_target(runner, tmp_path):
    """目标只认 cli / work / alias，且最多一个"""
    r = runner.run(".paths", "root", cwd=str(tmp_path))
    assert r.returncode == 1
    assert 'unknown target "root"' in r.stderr
    assert "cli, work, alias" in r.stderr
    assert r.stdout == ""

    extra = runner.run(".paths", "--json", "work", "alias", cwd=str(tmp_path))
    assert extra.returncode == 1
    assert "at most one target" in extra.stderr
    assert extra.stdout == ""


def test_api_paths_rejects_unknown_options(runner):
    r = runner.run(".paths", "--bogus")
    assert r.returncode == 1
    assert "Unknown option: --bogus" in r.stderr
    assert r.stdout == ""


def test_api_paths_help(runner):
    """-h 与 --help 同页；帮助不接受参数"""
    r = runner.run(".paths", "-h")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk .paths [TARGET] [OPTIONS]" in r.stdout
    for target in ("cli", "work", "alias"):
        assert target in r.stdout
    assert "--json" in r.stdout
    assert r.stdout == runner.run(".paths", "--help").stdout

    extra = runner.run(".paths", "-h", "root")
    assert extra.returncode == 1
    assert "help takes no arguments" in extra.stderr


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；首词只列合并空间别名，没有 @ 时不补域"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run(".completion", "candidates", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "file" not in lines
    assert "work@" not in lines
    assert "alias@" not in lines


def test_api_complete_default_has_no_descriptions(runner):
    r = runner.run(".completion", "candidates", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help" in lines
    assert not any("\t" in line for line in lines)


def test_api_complete_help_topics(runner):
    """`.help ` 之后补主题（命令 + 概念）；`.help <topic> ` 之后没有候选"""
    r = runner.run(".completion", "candidates", "--after-space", ".help")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    for name in ("check", "help", "domain", "file", "alias"):
        assert name in lines

    described = runner.run(
        ".completion", "candidates", "--with-descriptions", "--after-space", ".help"
    )
    assert "domain\tdomains: work and alias, and file addresses" in described.stdout.splitlines()

    prefix = runner.run(".completion", "candidates", ".help", "dom")
    assert prefix.returncode == 0, prefix.stderr
    assert prefix.stdout.splitlines() == ["domain"]

    done = runner.run(".completion", "candidates", "--after-space", ".help", "domain")
    assert done.returncode == 0, done.stderr
    assert done.stdout.splitlines() == []


def test_api_complete_with_descriptions_flags(runner):
    r = runner.run(".completion", "candidates", "--with-descriptions", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help\tPrint help" in lines
    assert "--version\tPrint version" in lines
    assert not any(line.startswith("-c") for line in lines)


def test_api_complete_with_descriptions_file_methods(runner):
    r = runner.run(".completion", "candidates", "--with-descriptions", "alias@ops.")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "alias@ops.init\tCreate this alias file",
        "alias@ops.destroy\tDelete this alias file and its dependency directory",
        "alias@ops.clear\tReset this alias file to an empty object",
        "alias@ops.set\tCreate or update an alias",
        "alias@ops.remove\tRemove an alias or group",
        "alias@ops.json\tShow this alias file's JSON",
        "alias@ops.path\tPrint this alias file's absolute path",
        "alias@ops.rename\tRename this alias file",
        "alias@ops.clone\tCopy a local or remote alias file into this file",
        "alias@ops.merge\tMerge another alias file's top-level aliases into this file",
        "alias@ops.link\tPoint this file at another alias file",
        "alias@ops.trust\tRemove the untrusted mark from this alias file",
        "alias@ops.untrust\tMark this alias file as untrusted",
        "alias@ops.help\tShow help for this alias file or a method",
    ]


def test_api_complete_with_descriptions_alias_leaf(runner, tmp_path):
    """合并空间顶层叶子别名补全附带命令描述"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run(".completion", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run(".completion", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_delegate_exec_argv(runner):
    """直接执行数组末尾的 @${args} 也把后续参数交给目标命令补全"""
    runner.prepare_alias_json(
        "ops",
        {
            "git1": [1, "git", "@${args}"],
            "git2": "git ${args}",
        },
    )
    for key in ("git1", "git2"):
        r = runner.run(".completion", "candidates", "--delegate", "--after-space", key)
        assert r.returncode == 0, r.stderr
        assert r.stdout.splitlines() == ["\x01delegate", "git"]


def test_api_complete_scoped_group_has_summary(runner):
    """文件地址之后的键也带摘要：分组没有 --desc 时显示 Alias group #N"""
    runner.prepare_alias_json(
        "ops",
        {
            "build": "echo build",
            "dev": {"build": "echo b", "test": "echo t"},
            "发布": {"--desc": "发布流程", "web": "echo w"},
        },
    )
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", "--after-space", "alias@ops"
    )
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "build\techo build" in lines
    assert "dev\tAlias group #2" in lines
    assert "发布\t发布流程 #1" in lines


def test_api_complete_scoped_keys(runner):
    """文件地址之后只补该文件的 key，一层一层来"""
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"start": "echo start"}})
    r = runner.run(".completion", "candidates", "--after-space", "alias@ops")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "dev"]

    nested = runner.run(".completion", "candidates", "--after-space", "alias@ops", "dev")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run(".completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_domains_need_at_prefix(runner, tmp_path):
    """没有 @ 不补域；敲了 @ 才补该域里的文件名"""
    (tmp_path / "demo.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    top = runner.run(".completion", "candidates", "w", cwd=str(tmp_path))
    assert top.returncode == 0, top.stderr
    assert top.stdout.splitlines() == []

    prefixed = runner.run(".completion", "candidates", "w@", cwd=str(tmp_path))
    assert prefixed.returncode == 0, prefixed.stderr
    assert prefixed.stdout.splitlines() == ["w@demo"]


def test_api_complete_at_prefix(runner):
    """alias@ 前缀只返回文件命名空间候选"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run(".completion", "candidates", "alias@")
    assert r.returncode == 0, r.stderr
    lines = [line for line in r.stdout.split("\n") if line]
    assert lines, "expected at least one alias@ candidate"
    assert all(line.startswith("alias@") for line in lines)


def test_api_complete_file_keys_include_source_path(runner):
    """文件作用域候选附带别名文件路径，家目录显示为 ~"""
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run(".completion", "candidates", "--with-descriptions", "alias@")
    assert r.returncode == 0, r.stderr
    assert "alias@ops\t~/.fcbyk/alias/ops.byk.json" in r.stdout.splitlines()


def test_api_complete_local_file_key_includes_absolute_path(runner, tmp_path):
    """当前目录的文件 key 附带绝对路径"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", "work@p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert f"work@p\t{tmp_path}/p.byk.json" in r.stdout.splitlines()


def test_api_completion_script_zsh(runner):
    r = runner.run(".completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "byk" in r.stdout


def test_api_completion_script_powershell(runner):
    r = runner.run(".completion", "powershell")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout
    assert "--with-descriptions" in r.stdout
    assert "CompletionResult" in r.stdout
    # pwsh 与 Windows PowerShell 共用一份脚本
    r = runner.run(".completion", "pwsh")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout


def test_api_completion_rejects_unknown_shell(runner):
    r = runner.run(".completion", "nushell")
    assert r.returncode == 1
    assert "Unsupported shell" in r.stderr
    assert "powershell" in r.stderr


def test_api_complete_after_space_flag(runner):
    """`--after-space` 等价于末尾空词：5.1 传不了空参数，由调用方声明光标位置"""
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", "--after-space", ".config"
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
    r = runner.run(".completion", "candidates", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_builtin_verbs(runner):
    """`-c config` 补动词，说明由命令自己提供"""
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", ".config", ""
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
    r = runner.run(".completion", "candidates", "--with-descriptions", ".ch")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        ".check\tcheck alias files for problems"
    ]


def test_api_complete_system_flags_work_before_and_after_a_verb(runner):
    """帮助开关在文件 token 后与动词后都是开关"""
    r = runner.run(".completion", "candidates", ".config", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]

    r = runner.run(".completion", "candidates", ".completion", "install", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]


def test_api_complete_system_settings(runner):
    """get / set / unset 按点号地址补，set 之后补该地址的候选值"""
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", ".config", "set", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "lang\tInterface language",
        "net.\tHow byk reaches the network",
    ]

    r = runner.run(
        ".completion", "candidates", "--with-descriptions", ".config", "set", "net."
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "net.github\tHow byk reaches GitHub files (gh-proxy is a mirror in mainland China)",
    ]

    r = runner.run(".completion", "candidates", ".config", "set", "net.github", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["direct", "ghproxy"]



def test_list_rejects_json(runner):
    r = runner.run(".list", "--json")
    assert r.returncode == 1
    assert "list has no JSON form" in r.stderr
    assert r.stdout == ""


def test_api_complete_tags_array_commands(runner, tmp_path):
    """文件地址补全覆盖数组别名：exec/seq 带尾随标签，--desc 与标签共存"""
    runner.prepare_alias_json(
        "ops",
        {
            "a": "echo a",
            "b": "echo b",
            "all": [2, "a", "b"],
            "run": [1, "git", "commit", "-m", "fix bug"],
            "check": {"--cmd": [2, "a", "b"], "--desc": "一键检查"},
            "dev": {"x": "echo x", "y": "echo y", "both": [3, "x", "y"]},
        },
    )
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", "--after-space", "alias@ops"
    )
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "a\techo a" in lines
    assert "all\ta, b #seq" in lines
    assert "run\tgit commit -m 'fix bug' #exec" in lines
    assert "check\t一键检查 #seq" in lines

    nested = runner.run(
        ".completion",
        "candidates",
        "--with-descriptions",
        "--after-space",
        "alias@ops",
        "dev",
    )
    assert nested.returncode == 0, nested.stderr
    assert "both\tdev.x, dev.y #seq" in nested.stdout.splitlines()


def test_api_complete_conflict_carries_clash_tag(runner, tmp_path):
    """合并空间冲突在补全摘要里同样带 #clash"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"dup": "echo local"}), encoding="utf-8"
    )
    runner.prepare_alias_json("ops", {"dup": "echo global"})
    r = runner.run(
        ".completion", "candidates", "--with-descriptions", "d", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert "dup\tmultiple sources #clash" in r.stdout.splitlines()


def test_list_and_dashboard_tag_array_commands(runner, tmp_path):
    """仪表盘与 .list 的数组别名带 #exec / #seq，模式 0 数组只显示拼接文本"""
    runner.prepare_alias_json(
        "ops",
        {
            "x": "echo x",
            "y": "echo y",
            "all": [2, "x", "y"],
            "run": [1, "cargo", "run", "--release"],
            "joined": ["echo", "joined"],
        },
    )
    for cmd in ((), (".list",)):
        r = runner.run(*cmd, cwd=str(tmp_path))
        assert r.returncode == 0, r.stderr
        assert "cargo run --release #exec" in r.stdout
        assert "x, y #seq" in r.stdout
        assert "echo joined" in r.stdout
        assert "echo joined #" not in r.stdout
