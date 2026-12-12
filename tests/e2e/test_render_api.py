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


SEPARATOR = "-" * 27


def assert_blank_padded(stdout):
    """--paths 输出前后各一空行，内部不留空行"""
    lines = stdout.splitlines()
    assert lines[0] == ""
    assert lines[-1] == ""
    assert all(line for line in lines[1:-1])
    return lines


def test_paths_option(runner):
    """--paths 输出 CLI 根目录、别名目录与工作目录"""
    r = runner.run("-c", "print", "paths")
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert any(line.startswith("CLI Home: ") for line in lines)
    assert str(runner.byk_dir) in r.stdout
    assert any(line.startswith("Alias: ") for line in lines)
    assert str(runner.byk_dir / "alias") in r.stdout
    assert any(line.startswith("Workdir: ") for line in lines)


def test_paths_lists_alias_and_local_alias_files(runner, tmp_path):
    """--paths 列出两处目录下的别名文件，只校验文件名不解析内容"""
    alias_file = runner.prepare_alias_json("g", {"build": "echo g"})
    local_file = tmp_path / "l.byk.json"
    local_file.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")
    (tmp_path / "broken.byk.json").write_text("not json", encoding="utf-8")
    (tmp_path / "bad.name.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)

    assert f"Workdir: {tmp_path}" in lines
    assert lines.count(SEPARATOR) == 2
    alias_idx = lines.index(f"alias@g: {alias_file}")
    local_idx = lines.index(f"work@l: {local_file}")
    assert lines.index(SEPARATOR) < alias_idx
    assert lines.index(SEPARATOR, alias_idx) < local_idx
    # 内容损坏的文件仍然列出；文件名非法的文件不列出
    assert any(
        line.startswith("work@broken: ") and "broken.byk.json" in line for line in lines
    )
    assert "bad.name" not in r.stdout


def test_paths_lists_broken_symlink(runner, tmp_path):
    """断链仍是可寻址的目录项，位置清单列出它；内容问题交给 --check"""
    link = tmp_path / "ops.byk.json"
    link.symlink_to(tmp_path / "missing.byk.json")

    r = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert f"work@ops: {link}" in r.stdout


def test_paths_omits_empty_alias_file_groups(runner, tmp_path):
    """没有别名文件时整组都不打印"""
    r = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert SEPARATOR not in lines
    # 首尾空行 + 四行位置信息（CLI Home / Alias / Config / Workdir）
    assert len(lines) == 6


def test_paths_omits_only_missing_group(runner, tmp_path):
    """只有一边有文件时，只打印那一边的分隔线"""
    (tmp_path / "l.byk.json").write_text("{}", encoding="utf-8")
    r = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    lines = assert_blank_padded(r.stdout)
    assert lines.count(SEPARATOR) == 1
    assert any(line.startswith("work@l: ") for line in lines)
    assert not any(line.startswith("alias@") for line in lines)

    runner.prepare_alias_json("g", {"build": "echo g"})
    empty = tmp_path / "empty"
    empty.mkdir()
    r = runner.run("-c", "print", "paths", cwd=str(empty))
    lines = assert_blank_padded(r.stdout)
    assert lines.count(SEPARATOR) == 1
    assert any(line.startswith("alias@g: ") for line in lines)
    assert not any(line.startswith("work@") for line in lines)


def test_print_page_lists_requests(runner):
    """无参 print 就是它的帮助页：每个请求都在，且与 -h 一字不差"""
    r = runner.run("-c", "print")
    assert r.returncode == 0, r.stderr
    assert r.stdout == runner.run("-c", "print", "-h").stdout

    for name in [
        "paths",
        "check",
        "resolve",
        "completion",
        "candidates",
    ]:
        assert f"  {name} " in r.stdout, name
    assert "--json" in r.stdout
    assert "path " not in r.stdout  # 取值是 paths <name>，不是独立子命令


def test_api_paths_json(runner, tmp_path):
    """`paths --json` 输出目录与别名文件清单"""
    r = runner.run("-c", "print", "paths", "--json", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload == {
        "root": str(runner.byk_dir),
        "alias": str(runner.byk_dir / "alias"),
        "config": str(runner.byk_dir / "byk.config.json"),
        "workdir": str(tmp_path.resolve()),
        "aliasFiles": [],
    }


def test_api_paths_json_lists_alias_files(runner, tmp_path):
    """aliasFiles 是路径数组，先 `alias` 后本地，按 key 排序；只校验文件名不解析内容"""
    alias_file = runner.prepare_alias_json("g", {"build": "echo g"})
    local_file = tmp_path / "l.byk.json"
    local_file.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")
    (tmp_path / "broken.byk.json").write_text("not json", encoding="utf-8")
    (tmp_path / "bad.name.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("-c", "print", "paths", "--json", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    assert json.loads(r.stdout)["aliasFiles"] == [
        str(alias_file),
        str(workdir / "broken.byk.json"),
        str(workdir / "l.byk.json"),
    ]


def test_api_paths_alias_files_dedupes_shared_directory(runner):
    """cwd 就是 `alias` 目录时 aliasFiles 只列一次"""
    alias_file = runner.prepare_alias_json("ops", {"build": "echo ops"})
    alias_dir = runner.byk_dir / "alias"

    r = runner.run("-c", "print", "paths", "--json", cwd=str(alias_dir))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["aliasFiles"] == [str(alias_file)]


def test_api_paths_single_value_is_bare(runner, tmp_path):
    """paths <name> 只输出裸字符串：无引号、无转义、结尾一个换行，可直接进 $()"""
    r = runner.run("-c", "print", "paths", "root")
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{runner.byk_dir}\n"

    r = runner.run("-c", "print", "paths", "alias")
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{runner.byk_dir / 'alias'}\n"

    r = runner.run("-c", "print", "paths", "workdir", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{tmp_path.resolve()}\n"


def test_api_paths_does_not_create_dirs(runner):
    """paths 只回答位置，不顺手创建目录"""
    r = runner.run("-c", "print", "paths", "--json")
    assert r.returncode == 0, r.stderr
    assert not runner.byk_dir.exists()


def test_api_paths_rejects_unknown_name(runner):
    r = runner.run("-c", "print", "paths", "bin")
    assert r.returncode == 1
    assert 'unknown name "bin"' in r.stderr
    assert "root, alias, workdir, config" in r.stderr
    assert r.stdout == ""


def test_api_paths_rejects_extra_args(runner):
    r = runner.run("-c", "print", "paths", "root", "alias")
    assert r.returncode == 1
    assert "too many arguments" in r.stderr


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；首词只有别名，没有文件地址"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run("-c", "print", "candidates", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "file" not in lines
    # 文件地址只跟在 `--scope` / `-c file` 之后
    assert not any("@" in line for line in lines)


def test_api_complete_default_has_no_descriptions(runner):
    r = runner.run("-c", "print", "candidates", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help" in lines
    assert not any("\t" in line for line in lines)


def test_api_complete_with_descriptions_flags(runner):
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help\tPrint help" in lines
    assert "--version\tPrint version" in lines
    assert "--scope\tRun aliases from one file only" in lines


def test_api_complete_with_descriptions_file_command_verbs(runner):
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "-c", "file", "alias@ops", "")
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
        "deps\tInstall, uninstall, or inspect this file's dependencies",
    ]


def test_api_complete_with_descriptions_alias_leaf(runner, tmp_path):
    """合并空间顶层叶子别名补全附带命令描述"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_scoped_keys(runner):
    """`--scope` 之后只补该文件的 key，一层一层来"""
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"start": "echo start"}})
    r = runner.run("-c", "print", "candidates", "--after-space", "--scope", "alias@ops")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("-c", "print", "candidates", "--after-space", "--scope", "alias@ops", "dev")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run("-c", "print", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_at_prefix(runner):
    """alias@ 前缀只返回文件命名空间候选"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-c", "print", "candidates", "-c", "file", "alias@")
    assert r.returncode == 0, r.stderr
    lines = [line for line in r.stdout.split("\n") if line]
    assert lines, "expected at least one alias@ candidate"
    assert all(line.startswith("alias@") for line in lines)


def test_api_complete_file_keys_include_source_path(runner):
    """文件作用域候选附带别名文件路径，家目录显示为 ~"""
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "-c", "file", "alias@")
    assert r.returncode == 0, r.stderr
    assert "alias@ops\t~/.byk/alias/ops.byk.json" in r.stdout.splitlines()


def test_api_complete_local_file_key_includes_absolute_path(runner, tmp_path):
    """当前目录的文件 key 附带绝对路径"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "-c", "file", "work@p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert f"work@p\t{tmp_path}/p.byk.json" in r.stdout.splitlines()


def test_api_completion_script_zsh(runner):
    r = runner.run("-c", "print", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "byk" in r.stdout


def test_api_completion_script_powershell(runner):
    r = runner.run("-c", "print", "completion", "powershell")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout
    assert "--with-descriptions" in r.stdout
    assert "CompletionResult" in r.stdout
    # pwsh 与 Windows PowerShell 共用一份脚本
    r = runner.run("-c", "print", "completion", "pwsh")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout


def test_api_completion_rejects_unknown_shell(runner):
    r = runner.run("-c", "print", "completion", "nushell")
    assert r.returncode == 1
    assert "Unsupported shell" in r.stderr
    assert "powershell" in r.stderr


def test_api_complete_after_space_flag(runner):
    """`--after-space` 等价于末尾空词：5.1 传不了空参数，由调用方声明光标位置"""
    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "--after-space", "-c",
        "file", "config",
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $EDITOR",
    ]

    # 别名只补第一个词：空词位置本来就没有候选
    runner.prepare_alias_json("demo", {"hello": "echo hi"})
    r = runner.run("-c", "print", "candidates", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_builtin_verbs(runner):
    """`file config` 补动词，说明由目标自己提供"""
    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "-c", "file", "config", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $EDITOR",
    ]


def test_api_complete_builtin_names_have_descriptions(runner):
    r = runner.run("-c", "print", "candidates", "--with-descriptions", "-c", "fi")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "file\tedit byk's files"
    ]


def test_api_complete_system_flags_work_before_and_after_a_verb(runner):
    """帮助开关在文件 token 后与动词后都是开关"""
    r = runner.run("-c", "print", "candidates", "-c", "file", "config", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]

    r = runner.run("-c", "print", "candidates", "-c", "file", "shell", "add", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]


def test_api_complete_system_settings(runner):
    """get / set / unset 按点号地址补，set 之后补该地址的候选值"""
    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "-c", "file", "config", "set", ""
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "net.\tHow byk reaches the network",
        "tap.\tTap repositories",
        "domains.\tExtra file domains",
    ]

    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "-c", "file", "config", "set", "net."
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "net.github\tHow byk reaches GitHub files (gh-proxy is a mirror in mainland China)",
    ]

    r = runner.run("-c", "print", "candidates", "-c", "file", "config", "set", "net.github", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["direct", "ghproxy"]



def test_api_completion_requires_shell_arg(runner):
    r = runner.run("-c", "print", "completion")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()


def test_api_rejects_unknown_request(runner):
    r = runner.run("-c", "print", "nope")
    assert r.returncode == 1
    assert "unknown request" in r.stderr

def test_api_print_json_must_follow_the_request(runner):
    """--json 属于子命令，写在前面直接报错"""
    r = runner.run("-c", "print", "--json", "paths")
    assert r.returncode == 1
    assert "must follow the request" in r.stderr
    assert r.stdout == ""


def test_api_paths_value_rejects_json(runner):
    """paths <name> 是裸值，没有 JSON 形态"""
    r = runner.run("-c", "print", "paths", "root", "--json")
    assert r.returncode == 1
    assert "--json does not apply" in r.stderr
    assert r.stdout == ""


def test_api_direct_requests_reject_json(runner):
    r = runner.run("-c", "print", "completion", "zsh", "--json")
    assert r.returncode == 1
    assert "--json does not apply" in r.stderr
    assert r.stdout == ""

    # candidates 的每个词都是正在补的候选，`--json` 在这里只是一个词
    r = runner.run("-c", "print", "candidates", "--json")
    assert r.returncode == 0
    assert r.stdout == ""
