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
    r = runner.run("cli.paths")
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

    r = runner.run("cli.paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert len(lines) == 5
    assert not any("@" in line for line in lines)
    assert str(tmp_path) not in r.stdout


def test_api_paths_json(runner):
    """`paths --json` 只有三个目录，不再有工作目录与别名文件清单"""
    r = runner.run("cli.paths", "format=json")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == {
        "root": str(runner.byk_dir),
        "alias": str(runner.byk_dir / "alias"),
        "config": str(runner.byk_dir / "cli" / "byk.config.json"),
    }


def test_api_paths_does_not_create_dirs(runner):
    """paths 只回答位置，不顺手创建目录"""
    r = runner.run("cli.paths", "format=json")
    assert r.returncode == 0, r.stderr
    assert not runner.byk_dir.exists()


def test_api_paths_rejects_positional_arguments(runner):
    """旧的 `paths <name>` 已去掉：format 只认 text 或 json"""
    r = runner.run("cli.paths", "root")
    assert r.returncode == 1
    assert 'paths takes text or json for format, got "root"' in r.stderr
    assert r.stdout == ""

    extra = runner.run("cli.paths", "format=json", "root")
    assert extra.returncode == 1
    assert 'cli.paths takes at most 1 argument (format), got extra "root"' in extra.stderr
    assert extra.stdout == ""


def test_api_paths_rejects_unknown_options(runner):
    r = runner.run("cli.paths", "--bogus")
    assert r.returncode == 1
    assert 'paths takes text or json for format, got "--bogus"' in r.stderr
    assert r.stdout == ""


def test_api_paths_help(runner):
    r = runner.run("cli.help")
    assert r.returncode == 0, r.stderr
    assert "cli.paths(format: text | json = text)" in r.stdout
    assert "Print paths of CLI-related directories and files" in r.stdout


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；首词只有别名，没有文件地址"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run("cli.completion.candidates", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "file" not in lines
    # 文件地址只跟在 `alias.run` / `alias.file` 之后
    assert not any("@" in line for line in lines)


def test_api_complete_default_has_no_descriptions(runner):
    r = runner.run("cli.completion.candidates", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help" in lines
    assert not any("\t" in line for line in lines)


def test_api_complete_with_descriptions_flags(runner):
    r = runner.run("cli.completion.candidates", "--with-descriptions", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help\tPrint help" in lines
    assert "--version\tPrint version" in lines
    assert not any("--scope" in line for line in lines)


def test_api_complete_with_descriptions_file_command_verbs(runner):
    r = runner.run("cli.completion.candidates", "--with-descriptions", "alias.file", "alias@ops", "")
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
    r = runner.run("cli.completion.candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run("cli.completion.candidates", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_scoped_keys(runner):
    """`alias.run` 之后只补该文件的 key，一层一层来"""
    path = runner.prepare_alias_json(
        "ops", {"build": "echo build", "dev": {"start": "echo start"}}
    )
    r = runner.run(
        "cli.completion.candidates", "--after-space", "alias.run", str(path)
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["build", "dev"]

    nested = runner.run(
        "cli.completion.candidates", "--after-space", "alias.run", str(path), "dev"
    )
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run("cli.completion.script", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_at_prefix(runner):
    """alias@ 前缀只返回文件命名空间候选"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("cli.completion.candidates", "alias.file", "alias@")
    assert r.returncode == 0, r.stderr
    lines = [line for line in r.stdout.split("\n") if line]
    assert lines, "expected at least one alias@ candidate"
    assert all(line.startswith("alias@") for line in lines)


def test_api_complete_file_keys_include_source_path(runner):
    """文件作用域候选附带别名文件路径，家目录显示为 ~"""
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run("cli.completion.candidates", "--with-descriptions", "alias.file", "alias@")
    assert r.returncode == 0, r.stderr
    assert "alias@ops\t~/.byk/alias/ops.byk.json" in r.stdout.splitlines()


def test_api_complete_local_file_key_includes_absolute_path(runner, tmp_path):
    """当前目录的文件 key 附带绝对路径"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        "cli.completion.candidates", "--with-descriptions", "alias.file", "work@p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert f"work@p\t{tmp_path}/p.byk.json" in r.stdout.splitlines()


def test_api_completion_script_zsh(runner):
    r = runner.run("cli.completion.script", "zsh")
    assert r.returncode == 0, r.stderr
    assert "byk" in r.stdout


def test_api_completion_script_powershell(runner):
    r = runner.run("cli.completion.script", "powershell")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout
    assert "--with-descriptions" in r.stdout
    assert "CompletionResult" in r.stdout
    # pwsh 与 Windows PowerShell 共用一份脚本
    r = runner.run("cli.completion.script", "pwsh")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout


def test_api_completion_rejects_unknown_shell(runner):
    r = runner.run("cli.completion.script", "nushell")
    assert r.returncode == 1
    assert "Unsupported shell" in r.stderr
    assert "powershell" in r.stderr


def test_api_complete_after_space_flag(runner):
    """`--after-space` 等价于末尾空词：5.1 传不了空参数，由调用方声明光标位置"""
    r = runner.run(
        "cli.completion.candidates", "--with-descriptions", "--after-space", "cli.lang"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["zh", "en", "auto", "\x02code="]

    # 别名只补第一个词：空词位置本来就没有候选
    runner.prepare_alias_json("demo", {"hello": "echo hi"})
    r = runner.run("cli.completion.candidates", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_enum_and_named_parameters(runner):
    """固定签名函数补枚举值与 `name=` 命名参数"""
    r = runner.run(
        "cli.completion.candidates", "--after-space", "cli.hash.update"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["\x01files", "\x02path=", "\x02yes="]

    r = runner.run("cli.completion.candidates", "cli.hash.update", "t")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["\x01files"]

    r = runner.run("cli.completion.candidates", "cli.hash.update", "dir", "t")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["true"]


def test_api_complete_object_paths_have_descriptions(runner):
    r = runner.run("cli.completion.candidates", "--with-descriptions", "cli.la")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "cli.lang\tShow or set the display language"
    ]


def test_api_complete_global_flags(runner):
    r = runner.run("cli.completion.candidates", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--version", "-V", "--help", "-h"]


def test_api_complete_path_and_enum_values(runner):
    """路径参数委派 shell 补全，枚举与命名参数仍给候选"""
    r = runner.run("cli.completion.candidates", "--after-space", "alias.paths")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["\x01files", "\x02path=", "\x02format="]

    r = runner.run("cli.completion.candidates", "alias.paths", "format=")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["format=text", "format=json"]

    r = runner.run("cli.completion.candidates", "cli.proxy.github", "g")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["ghproxy"]


def test_list_rejects_json(runner):
    r = runner.run("alias.list", "--json")
    assert r.returncode == 1
    assert 'alias.list takes a positive integer for limit, got "--json"' in r.stderr
    assert r.stdout == ""
