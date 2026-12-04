"""E2E —— 仪表盘渲染（$desc / 嵌套分组 / cwd 后缀）与 - api 契约"""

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
    assert lines[idx + 1] == "  dev  Alias group #1"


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
    r = runner.run("--paths")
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

    r = runner.run("--paths", cwd=str(tmp_path))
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

    r = runner.run("--paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert f"work@ops: {link}" in r.stdout


def test_paths_omits_empty_alias_file_groups(runner, tmp_path):
    """没有别名文件时整组都不打印"""
    r = runner.run("--paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    lines = assert_blank_padded(r.stdout)
    assert SEPARATOR not in lines
    # 首尾空行 + 四行位置信息（CLI Home / Alias / Config / Workdir）
    assert len(lines) == 6


def test_paths_omits_only_missing_group(runner, tmp_path):
    """只有一边有文件时，只打印那一边的分隔线"""
    (tmp_path / "l.byk.json").write_text("{}", encoding="utf-8")
    r = runner.run("--paths", cwd=str(tmp_path))
    lines = assert_blank_padded(r.stdout)
    assert lines.count(SEPARATOR) == 1
    assert any(line.startswith("work@l: ") for line in lines)
    assert not any(line.startswith("alias@") for line in lines)

    runner.prepare_alias_json("g", {"build": "echo g"})
    empty = tmp_path / "empty"
    empty.mkdir()
    r = runner.run("--paths", cwd=str(empty))
    lines = assert_blank_padded(r.stdout)
    assert lines.count(SEPARATOR) == 1
    assert any(line.startswith("alias@g: ") for line in lines)
    assert not any(line.startswith("work@") for line in lines)


def test_api_lists_requests(runner):
    """无参 - api 输出版本与请求清单"""
    r = runner.run("-", "api")
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    version = runner.run("-v").stdout.split()[1]
    assert payload["version"] == version
    names = {item["name"] for item in payload["requests"]}
    assert names == {
        "completion",
        "complete",
        "resolve",
        "paths",
        "file",
        "expand",
        "check",
    }


def test_api_paths_json(runner, tmp_path):
    """无参 paths 输出目录与别名文件清单的 JSON"""
    r = runner.run("-", "api", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert payload == {
        "root": str(runner.byk_dir),
        "alias": str(runner.byk_dir / "alias"),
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

    r = runner.run("-", "api", "paths", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    assert json.loads(r.stdout)["aliasFiles"] == [
        str(alias_file),
        str(workdir / "broken.byk.json"),
        str(workdir / "l.byk.json"),
    ]


def test_api_paths_alias_files_dedupes_shared_directory(runner):
    """cwd 就是`alias` 目录时 aliasFiles 只列一次；file --list 仍保留两种身份"""
    alias_file = runner.prepare_alias_json("ops", {"build": "echo ops"})
    alias_dir = runner.byk_dir / "alias"

    r = runner.run("-", "api", "paths", cwd=str(alias_dir))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["aliasFiles"] == [str(alias_file)]

    r = runner.run("-", "api", "file", "--list", cwd=str(alias_dir))
    assert r.returncode == 0, r.stderr
    files = json.loads(r.stdout)["files"]
    assert [item["key"] for item in files] == ["alias@ops", "work@ops"]
    assert {os.path.realpath(item["path"]) for item in files} == {
        os.path.realpath(alias_file)
    }


def test_api_file_local(runner, tmp_path):
    """file 解析本地文件 key，不要求文件存在"""
    r = runner.run("-", "api", "file", "work@p", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    assert json.loads(r.stdout) == {
        "key": "work@p",
        "scope": "work",
        "path": str(workdir / "p.byk.json"),
        "dir": str(workdir),
    }
    assert not (workdir / "p.byk.json").exists()


def test_api_file_alias(runner, tmp_path):
    """file 解析`alias` 域文件 key"""
    r = runner.run("-", "api", "file", "alias@ops", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    alias_dir = runner.byk_dir / "alias"
    assert json.loads(r.stdout) == {
        "key": "alias@ops",
        "scope": "alias",
        "path": str(alias_dir / "ops.byk.json"),
        "dir": str(alias_dir),
    }
    assert not runner.byk_dir.exists()


def test_api_file_anonymous(runner, tmp_path):
    """file 支持匿名文件 key"""
    r = runner.run("-", "api", "file", "work@", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["path"] == str(tmp_path.resolve() / ".byk.json")

    r = runner.run("-", "api", "file", "alias@", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["path"] == str(
        runner.byk_dir / "alias" / ".byk.json"
    )


def test_api_file_list(runner, tmp_path):
    """--list 返回对象数组，与 paths.aliasFiles 同序；坏文件列出，非法文件名不列"""
    alias_file = runner.prepare_alias_json("g", {"build": "echo g"})
    local_file = tmp_path / "l.byk.json"
    local_file.write_text(json.dumps({"run": "echo l"}), encoding="utf-8")
    (tmp_path / "broken.byk.json").write_text("not json", encoding="utf-8")
    (tmp_path / "bad.name.byk.json").write_text("{}", encoding="utf-8")

    r = runner.run("-", "api", "file", "--list", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    assert json.loads(r.stdout) == {
        "files": [
            {
                "key": "alias@g",
                "scope": "alias",
                "path": str(alias_file),
                "dir": str(runner.byk_dir / "alias"),
            },
            {
                "key": "work@broken",
                "scope": "work",
                "path": str(workdir / "broken.byk.json"),
                "dir": str(workdir),
            },
            {
                "key": "work@l",
                "scope": "work",
                "path": str(workdir / "l.byk.json"),
                "dir": str(workdir),
            },
        ]
    }


def test_api_file_list_empty_does_not_create_dirs(runner, tmp_path):
    r = runner.run("-", "api", "file", "--list", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == {"files": []}
    assert not runner.byk_dir.exists()


def test_api_file_list_rejects_key(runner):
    r = runner.run("-", "api", "file", "--list", "work@ops")
    assert r.returncode == 1
    assert "too many arguments" in r.stderr


def test_api_file_rejects_unknown_option(runner):
    r = runner.run("-", "api", "file", "--nope")
    assert r.returncode == 1
    assert 'unknown option "--nope"' in r.stderr
    assert "--list" in r.stderr


def test_api_file_matches_filecmd_path(runner, tmp_path):
    """file 的 path 与 work@ path 输出的绝对路径一致"""
    r = runner.run("-", "api", "file", "work@ops", cwd=str(tmp_path))
    api_path = json.loads(r.stdout)["path"]
    r = runner.run("-", "file", "work@ops", "path", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{api_path}\n"


def test_api_file_rejects_alias_key(runner, tmp_path):
    """file 只接受文件 key；带点的别名 key 不属于文件 namespace"""
    r = runner.run("-", "api", "file", "work@p.build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Invalid file name" in r.stderr
    assert r.stdout == ""


def test_api_file_rejects_missing_prefix(runner):
    r = runner.run("-", "api", "file", "ops")
    assert r.returncode == 1
    assert "Invalid file key" in r.stderr


def test_api_file_requires_key(runner):
    r = runner.run("-", "api", "file")
    assert r.returncode == 1
    assert "missing <file-key>" in r.stderr


def test_api_file_rejects_extra_args(runner):
    r = runner.run("-", "api", "file", "work@ops", "extra")
    assert r.returncode == 1
    assert "too many arguments" in r.stderr


def test_api_expand_vars(runner, tmp_path):
    """expand 展开 $var 与内置变量，且不校验别名结构"""
    conf = tmp_path / "conf.json"
    conf.write_text(
        json.dumps(
            {
                "$var": {"TOOLS": "${byk_dir}/tools", "DEPLOY": "${TOOLS}/deploy"},
                "build": {
                    "$cmd": "cd ${file_dir} && ${DEPLOY} --work ${work_dir}",
                    "$unknown": "${nope}",
                },
                "not_an_alias": {"$cmd": 123},
            }
        ),
        encoding="utf-8",
    )
    r = runner.run("-", "api", "expand", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    payload = json.loads(r.stdout)
    assert "$var" not in payload
    assert payload["build"]["$cmd"] == (
        f"cd {workdir} && {runner.byk_dir}/tools/deploy --work {workdir}"
    )
    assert payload["build"]["$unknown"] == "${nope}"
    assert payload["not_an_alias"] == {"$cmd": 123}
    assert r.stdout.endswith("\n")


def test_api_expand_builtins_without_var(runner, tmp_path):
    """没有 $var 时内置变量照样展开"""
    conf = tmp_path / "plain.json"
    conf.write_text(
        '{"root":"${byk_dir}","work":"${work_dir}","here":"${file_dir}"}',
        encoding="utf-8",
    )
    r = runner.run("-", "api", "expand", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == {
        "root": str(runner.byk_dir),
        "work": str(tmp_path.resolve()),
        "here": str(tmp_path.resolve()),
    }


def test_api_expand_no_builtins(runner, tmp_path):
    """--no-builtins 只展开 $var，四个内置变量不注入"""
    conf = tmp_path / "conf.json"
    conf.write_text(
        json.dumps(
            {
                "$var": {"P": "X", "Q": "${P}/y"},
                "a": "${Q}",
                "b": "${byk_dir} ${work_dir} ${file_dir}",
            }
        ),
        encoding="utf-8",
    )
    r = runner.run("-", "api", "expand", "--no-builtins", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    payload = json.loads(r.stdout)
    assert "$var" not in payload
    assert payload["a"] == "X/y"
    assert payload["b"] == "${byk_dir} ${work_dir} ${file_dir}"
    assert r.stdout.endswith("\n")


def test_api_expand_no_builtins_allows_a_declared_builtin_name(runner, tmp_path):
    """不注入内置变量后，同名 $var 就是普通自定义变量"""
    conf = tmp_path / "conf.json"
    conf.write_text(
        '{"$var":{"byk_dir":"/custom"},"a":"${byk_dir}/x"}', encoding="utf-8"
    )
    r = runner.run("-", "api", "expand", "--no-builtins", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["a"] == "/custom/x"


def test_api_expand_array_root(runner, tmp_path):
    conf = tmp_path / "list.json"
    conf.write_text('["${file_dir}/a", {"b":"${byk_dir}"}]', encoding="utf-8")
    r = runner.run("-", "api", "expand", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    workdir = tmp_path.resolve()
    assert json.loads(r.stdout) == [f"{workdir}/a", {"b": str(runner.byk_dir)}]


def test_api_expand_relative_path(runner, tmp_path):
    """相对路径按 cwd 解析，file_dir 仍是一个绝对目录"""
    sub = tmp_path / "sub"
    sub.mkdir()
    (sub / "conf.json").write_text('{"here":"${file_dir}"}', encoding="utf-8")
    r = runner.run("-", "api", "expand", "sub/conf.json", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["here"] == str(tmp_path.resolve() / "sub")


def test_api_expand_normalizes_file_dir(runner, tmp_path):
    """file_dir 取真实目录，输入里的 . 与 .. 不进入展开结果"""
    sub = tmp_path / "sub"
    sub.mkdir()
    (sub / "conf.json").write_text('{"here":"${file_dir}"}', encoding="utf-8")
    for raw in ("./sub/conf.json", "sub/../sub/conf.json"):
        r = runner.run("-", "api", "expand", raw, cwd=str(tmp_path))
        assert r.returncode == 0, r.stderr
        assert json.loads(r.stdout)["here"] == str(sub.resolve())


def test_api_expand_warns_without_failing(runner, tmp_path):
    conf = tmp_path / "conf.json"
    conf.write_text(
        '{"$var":{"bad-name":"x"},"cmd":"echo ${byk_dir}"}', encoding="utf-8"
    )
    r = runner.run("-", "api", "expand", str(conf), cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "Warning:" in r.stderr
    assert "bad-name" in r.stderr
    payload = json.loads(r.stdout)
    assert "$var" not in payload
    assert payload["cmd"] == f"echo {runner.byk_dir}"


def test_api_expand_rejects_invalid_json(runner, tmp_path):
    conf = tmp_path / "bad.json"
    conf.write_text("{not json", encoding="utf-8")
    r = runner.run("-", "api", "expand", str(conf), cwd=str(tmp_path))
    assert r.returncode == 1
    assert "invalid JSON in" in r.stderr
    assert r.stdout == ""


def test_api_expand_rejects_directory(runner, tmp_path):
    r = runner.run("-", "api", "expand", str(tmp_path))
    assert r.returncode == 1
    assert "refusing to read directory" in r.stderr


def test_api_expand_reports_missing_file(runner, tmp_path):
    r = runner.run("-", "api", "expand", str(tmp_path / "nope.json"))
    assert r.returncode == 1
    assert "file not found" in r.stderr


def test_api_expand_treats_at_prefix_as_path(runner, tmp_path):
    """work@ 前缀不会被当作文件 key"""
    r = runner.run("-", "api", "expand", "work@ops", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "file not found" in r.stderr


def test_api_expand_rejects_missing_or_extra_args(runner, tmp_path):
    r = runner.run("-", "api", "expand")
    assert r.returncode == 1
    assert "missing <path>" in r.stderr

    r = runner.run("-", "api", "expand", "--no-builtins")
    assert r.returncode == 1
    assert "missing <path>" in r.stderr

    r = runner.run("-", "api", "expand", "a.json", "b.json", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "too many arguments" in r.stderr

    r = runner.run(
        "-", "api", "expand", "--no-builtins", "a.json", "b.json", cwd=str(tmp_path)
    )
    assert r.returncode == 1
    assert "too many arguments" in r.stderr


def test_api_paths_single_value_is_bare(runner, tmp_path):
    """paths <name> 只输出裸字符串：无引号、无转义、结尾一个换行，可直接进 $()"""
    r = runner.run("-", "api", "paths", "root")
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{runner.byk_dir}\n"

    r = runner.run("-", "api", "paths", "alias")
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{runner.byk_dir / 'alias'}\n"

    r = runner.run("-", "api", "paths", "workdir", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert r.stdout == f"{tmp_path.resolve()}\n"


def test_api_paths_does_not_create_dirs(runner):
    """paths 只回答位置，不顺手创建目录"""
    r = runner.run("-", "api", "paths")
    assert r.returncode == 0, r.stderr
    assert not runner.byk_dir.exists()


def test_api_paths_rejects_unknown_name(runner):
    r = runner.run("-", "api", "paths", "bin")
    assert r.returncode == 1
    assert 'unknown name "bin"' in r.stderr
    assert "root, alias, workdir" in r.stderr
    assert r.stdout == ""


def test_api_paths_rejects_extra_args(runner):
    r = runner.run("-", "api", "paths", "root", "alias")
    assert r.returncode == 1
    assert "too many arguments" in r.stderr


def test_api_complete_lists_aliases(runner):
    """complete 输出候选，一行一个；空输入混入域 token，但不混入文件 key"""
    runner.prepare_alias_json("r", {"alpha": "echo a", "beta": "echo b"})
    r = runner.run("-", "api", "complete", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.split("\n")
    assert "alpha" in lines
    assert "beta" in lines
    assert "work@" in lines
    assert "alias@" in lines
    # 只补到 `@` 为止，`work@<file>` 这类文件 key 留给第二次 TAB
    assert not any(
        line.startswith(("work@", "alias@")) and not line.endswith("@")
        for line in lines
    )


def test_api_complete_default_has_no_descriptions(runner):
    r = runner.run("-", "api", "complete", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help" in lines
    assert not any("\t" in line for line in lines)


def test_api_complete_with_descriptions_flags(runner):
    r = runner.run("-", "api", "complete", "--with-descriptions", "-")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "--help\tPrint help" in lines
    assert "--version\tPrint version" in lines
    assert "--paths\tPrint CLI paths and file locations" in lines


def test_api_complete_with_descriptions_file_command_verbs(runner):
    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "file", "alias@ops", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "init\tCreate this alias file",
        "destroy\tDelete this alias file",
        "clear\tReset this alias file to an empty object",
        "set\tCreate or update an alias",
        "add\tAdd a Python or Node.js script as an alias",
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
    r = runner.run("-", "api", "complete", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alpha\techo a" in r.stdout.splitlines()


def test_api_complete_with_descriptions_alias_group(runner, tmp_path):
    """合并空间顶层分组补全显示 Alias group #N（N 只统计直接子别名）"""
    runner.prepare_alias_json(
        "r",
        {"dev": {"build": "echo b", "test": "echo t"}},
    )
    r = runner.run("-", "api", "complete", "--with-descriptions", "", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "dev\tAlias group #2" in r.stdout.splitlines()


def test_api_complete_file_key_path(runner):
    """`<地址> <TAB>` 补该文件内的别名；`dev <TAB>` 继续往下补一层"""
    runner.prepare_alias_json("ops", {"build": "echo build", "dev": {"start": "echo start"}})
    top = runner.run("-", "api", "complete", "alias@ops", "")
    assert top.returncode == 0, top.stderr
    assert top.stdout.splitlines() == ["build", "dev"]

    nested = runner.run("-", "api", "complete", "alias@ops", "dev", "")
    assert nested.returncode == 0, nested.stderr
    assert nested.stdout.splitlines() == ["start"]

def test_api_completion_script_zsh_uses_descriptions(runner):
    r = runner.run("-", "api", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "--with-descriptions" in r.stdout
    assert "_describe 'byk' items" in r.stdout


def test_api_complete_at_prefix(runner):
    """alias@ 前缀只返回文件命名空间候选"""
    runner.prepare_alias_json("r", {"alpha": "echo a"})
    r = runner.run("-", "api", "complete", "-", "file", "alias@")
    assert r.returncode == 0, r.stderr
    lines = [line for line in r.stdout.split("\n") if line]
    assert lines, "expected at least one alias@ candidate"
    assert all(line.startswith("alias@") for line in lines)


def test_api_complete_file_keys_include_source_path(runner):
    """文件作用域候选附带别名文件路径，家目录显示为 ~"""
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "file", "alias@")
    assert r.returncode == 0, r.stderr
    assert "alias@ops\t~/.byk/alias/ops.byk.json" in r.stdout.splitlines()


def test_api_complete_local_file_key_includes_absolute_path(runner, tmp_path):
    """当前目录的文件 key 附带绝对路径"""
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"build": "echo hi"}), encoding="utf-8"
    )
    r = runner.run(
        "-", "api", "complete", "--with-descriptions", "-", "file", "work@p", cwd=str(tmp_path)
    )
    assert r.returncode == 0, r.stderr
    assert f"work@p\t{tmp_path}/p.byk.json" in r.stdout.splitlines()


def test_api_completion_script_zsh(runner):
    r = runner.run("-", "api", "completion", "zsh")
    assert r.returncode == 0, r.stderr
    assert "byk" in r.stdout


def test_api_completion_script_powershell(runner):
    r = runner.run("-", "api", "completion", "powershell")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout
    assert "--with-descriptions" in r.stdout
    assert "CompletionResult" in r.stdout
    # pwsh 与 Windows PowerShell 共用一份脚本
    r = runner.run("-", "api", "completion", "pwsh")
    assert r.returncode == 0, r.stderr
    assert "Register-ArgumentCompleter" in r.stdout


def test_api_completion_rejects_unknown_shell(runner):
    r = runner.run("-", "api", "completion", "nushell")
    assert r.returncode == 1
    assert "Unsupported shell" in r.stderr
    assert "powershell" in r.stderr


def test_api_complete_after_space_flag(runner):
    """`--after-space` 等价于末尾空词：5.1 传不了空参数，由调用方声明光标位置"""
    r = runner.run(
        "-", "api", "complete", "--with-descriptions", "--after-space", "-", "config"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $EDITOR",
    ]

    # 两个开关顺序无关，但都得在词前面
    r = runner.run(
        "-", "api", "complete", "--after-space", "--with-descriptions", "-", "tap"
    )
    assert r.returncode == 0, r.stderr
    assert "list\tShow every installed repository" in r.stdout.splitlines()

    # 别名只补第一个词：空词位置本来就没有候选
    runner.prepare_alias_json("demo", {"hello": "echo hi"})
    r = runner.run("-", "api", "complete", "--after-space", "hello")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_complete_system_file_verbs(runner):
    """- config / - tap 补动词，说明由各自的文件提供"""
    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "config", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "list\tShow every setting",
        "get\tPrint one value",
        "set\tChange one value",
        "unset\tReset one value to its default",
        "edit\tOpen the settings file in $EDITOR",
    ]

    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "tap", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    # `list` 在两个文件里含义不同，描述跟着被点的文件走
    assert "list\tShow every installed repository" in lines
    assert "remove\tDelete an installed repository" in lines


def test_api_complete_builtin_commands_have_descriptions(runner):
    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert "config\tRead and change byk settings" in lines
    assert "file\tWork on an alias file" in lines


def test_api_complete_system_flags_work_before_and_after_a_verb(runner):
    """帮助开关在文件 token 后与动词后都是开关"""
    r = runner.run("-", "api", "complete", "-", "config", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]

    r = runner.run("-", "api", "complete", "-", "tap", "list", "-")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["--help", "-h"]


def test_api_complete_system_settings(runner):
    """get / set / unset 按点号地址补，set 之后补该地址的候选值"""
    r = runner.run("-", "api", "complete", "--with-descriptions", "-", "config", "set", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "ui.\tHow byk's output looks",
        "net.\tHow byk reaches the network",
        "domains.\tExtra file domains",
    ]

    r = runner.run(
        "-", "api", "complete", "--with-descriptions", "-", "config", "set", "ui."
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "ui.banner\tShow the banner in the dashboard",
        "ui.domains\tShow the domain list in the dashboard",
    ]

    r = runner.run("-", "api", "complete", "-", "config", "set", "ui.banner", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["auto", "always", "never"]


def test_api_complete_tap_repositories(runner):
    """remove / update 补账本里的仓库；键不合法的不补"""
    tap_dir = runner.byk_dir / "tap"
    tap_dir.mkdir(parents=True, exist_ok=True)
    (tap_dir / "index.json").write_text(
        json.dumps(
            {"aaa/bb": {"origin": "github", "ref": "HEAD"}, "bad": {"origin": "github"}}
        ),
        encoding="utf-8",
    )

    r = runner.run("-", "api", "complete", "-", "tap", "remove", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["aaa/bb"]

    r = runner.run("-", "api", "complete", "-", "tap", "update", "aa")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["aaa/bb"]

    # `add` 的来源在远端，没有候选
    r = runner.run("-", "api", "complete", "-", "tap", "add", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout == ""


def test_api_completion_requires_shell_arg(runner):
    r = runner.run("-", "api", "completion")
    assert r.returncode == 1
    assert "missing" in r.stderr.lower()


def test_api_rejects_unknown_request(runner):
    r = runner.run("-", "api", "nope")
    assert r.returncode == 1
    assert "unknown request" in r.stderr