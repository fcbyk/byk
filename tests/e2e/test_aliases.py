"""E2E —— 变量替换：内置 ${byk_dir}/${work_dir}/${file_dir} 与文件 _var"""


def test_builtin_byk_dir_expands(runner):
    """${byk_dir} 展开为 byk 资源根（隔离 HOME 下的 .byk）"""
    runner.prepare_alias_file("vars", '{"hi": "echo ${byk_dir}"}')
    r = runner.run("hi")
    assert r.returncode == 0
    assert str(runner.byk_dir) in r.stdout


def test_file_dir_points_at_alias_alias_dir(runner):
    """${file_dir} 指向别名文件所在目录：`alias` 域文件的目录与调用目录无关"""
    work = runner.home / "somewhere"
    work.mkdir(parents=True, exist_ok=True)
    runner.prepare_alias_file("vars", '{"w": "echo ${file_dir}"}')
    r = runner.run("w", cwd=str(work))
    assert r.returncode == 0, r.stderr
    assert str(runner.byk_dir / "alias") in r.stdout
    assert str(work) not in r.stdout


def test_file_dir_independent_of_cwd(runner):
    """_cwd 把命令挪到别处时，${file_dir} 仍是配置文件所在目录"""
    proj = runner.home / "proj"
    build = runner.home / "build"
    for d in (proj, build):
        d.mkdir(parents=True, exist_ok=True)
    (proj / "p.byk.yml").write_text(
        '{"w": {"_cmd": "echo ${file_dir}", "_cwd": "%s"}}' % build,
        encoding="utf-8",
    )
    r = runner.run("--scope", "work@p", "w", cwd=str(proj))
    assert r.returncode == 0, r.stderr
    assert str(proj) in r.stdout
    assert str(build) not in r.stdout


def test_work_dir_is_invocation_dir(runner):
    """${work_dir} 是调用 byk 时的目录，_cwd 把命令挪走后也不变"""
    invoke = runner.home / "invoke"
    build = runner.home / "build"
    for d in (invoke, build):
        d.mkdir(parents=True, exist_ok=True)
    runner.prepare_alias_file(
        "vars",
        '{"w": {"_cmd": "echo ${work_dir}", "_cwd": "%s"}}' % build,
    )
    r = runner.run("w", cwd=str(invoke))
    assert r.returncode == 0, r.stderr
    assert str(invoke.resolve()) in r.stdout
    assert str(build.resolve()) not in r.stdout


def test_work_dir_resets_inherited_cwd(runner):
    """把 _cwd 写成 ${work_dir} 可跳出文件级 cwd 的继承"""
    invoke = runner.home / "invoke"
    build = runner.home / "build"
    for d in (invoke, build):
        d.mkdir(parents=True, exist_ok=True)
    runner.prepare_alias_file(
        "vars",
        '{"_cwd": "%s", "w": {"_cmd": "pwd", "_cwd": "${work_dir}"}}' % build,
    )
    r = runner.run("w", cwd=str(invoke))
    assert r.returncode == 0, r.stderr
    assert str(invoke.resolve()) in r.stdout
    assert str(build.resolve()) not in r.stdout


def test_bare_dollar_left_to_shell(runner):
    """裸 $xxx 交给 shell，byk 不识别"""
    runner.prepare_alias_file("vars", '{"h": "echo X$byk-Y"}')
    r = runner.run("h")
    assert r.returncode == 0
    assert "X-Y" in r.stdout
    assert str(runner.byk_dir) not in r.stdout


def test_shell_var_passthrough(runner):
    """$HOME 仍由 shell 展开"""
    runner.prepare_alias_file("vars", '{"h": "echo $HOME"}')
    r = runner.run("h")
    assert r.returncode == 0
    assert str(runner.home) in r.stdout


def test_escaped_brace_left_to_shell(runner):
    """\\${byk_dir} 由 shell 输出字面量"""
    runner.prepare_alias_file("vars", r'{"h": "echo \\${byk_dir}"}')
    r = runner.run("h")
    assert r.returncode == 0, r.stderr
    assert "${byk_dir}" in r.stdout


def test_prefix_concatenation(runner):
    """${byk_dir}aaa 是明确的前缀拼接"""
    runner.prepare_alias_file("vars", '{"h": "echo ${byk_dir}aaa"}')
    r = runner.run("h")
    assert r.returncode == 0
    assert f"{runner.byk_dir}aaa" in r.stdout


def test_var_substitution_in_cmd(runner):
    """_var 文件级变量在扫描期替换完成"""
    runner.prepare_alias_file(
        "vars",
        '{"_var": {"MSG": "hello-var"}, "say": {"_cmd": "echo ${MSG}"}}',
    )
    r = runner.run("say")
    assert r.returncode == 0
    assert "hello-var" in r.stdout


def test_var_overrides_builtin(runner):
    """用户声明优先：_var 里的 byk_dir 覆盖内置值"""
    runner.prepare_alias_file(
        "vars",
        '{"_var": {"byk_dir": "/tmp/custom-byk"}, "h": "echo ${byk_dir}"}',
    )
    r = runner.run("h")
    assert r.returncode == 0
    assert "/tmp/custom-byk" in r.stdout


def test_var_can_extend_builtin(runner):
    """等号右边的 ${byk_dir} 指内置原值：local byk_dir = $byk_dir/tools"""
    runner.prepare_alias_file(
        "vars",
        '{"_var": {"byk_dir": "${byk_dir}/tools"}, "h": "echo ${byk_dir}"}',
    )
    r = runner.run("h")
    assert r.returncode == 0
    assert f"{runner.byk_dir}/tools" in r.stdout


def test_args_placeholder_not_shadowed(runner):
    """${args} 属于参数占位符，不被变量层吃掉"""
    runner.prepare_alias_file("vars", '{"say": "echo ${args}"}')
    r = runner.run("say", "a", "b")
    assert r.returncode == 0
    assert "a b" in r.stdout


def test_invalid_var_name_warns(runner):
    """非法变量名被忽略并在 --check 中提示（不参与替换）"""
    runner.prepare_alias_file("vars", '{"_var": {"9bad": "x"}, "h": "echo ok"}')

    r = runner.run("h")
    assert r.returncode == 0
    assert r.stderr == ""
    assert "ok" in r.stdout

    check = runner.run("-c", "check")
    assert check.returncode == 1
    assert "9bad" in check.stdout


def test_install_blocks_ignored(runner):
    """遗留的 $add / $remove 字段不再报错，也不暴露成别名"""
    runner.prepare_alias_file(
        "legacy",
        '{"$add": {"pip": ["rich"]}, "$remove": {"pip": true}, "build": "echo built"}',
    )
    r = runner.run("build")
    assert r.returncode == 0
    assert "built" in r.stdout


def test_local_file_is_callable_without_scope(runner):
    """当前目录的文件默认参与合并，直接 byk <key> 可调用"""
    work = runner.home / "proj"
    work.mkdir(parents=True, exist_ok=True)
    (work / "p.byk.yml").write_text('{"hello": "echo local-hi"}', encoding="utf-8")

    r = runner.run("hello", cwd=str(work))
    assert r.returncode == 0, r.stderr
    assert "local-hi" in r.stdout


def test_same_name_in_two_files_is_a_conflict(runner):
    """两个文件定义同一个叶子时不再互相覆盖，裸调用报错并列出来源"""
    runner.prepare_alias_file("g", '{"hello": "echo alias-hi"}')
    work = runner.home / "proj2"
    work.mkdir(parents=True, exist_ok=True)
    (work / "p.byk.yml").write_text('{"hello": "echo local-hi"}', encoding="utf-8")

    r = runner.run("hello", cwd=str(work))
    assert r.returncode != 0
    assert 'Alias "hello" exists in multiple files' in r.stderr
    assert "byk --scope alias@g hello" in r.stderr
    assert "byk --scope work@p hello" in r.stderr

    # 各取所需：用 --scope 指定文件
    local = runner.run("--scope", "work@p", "hello", cwd=str(work))
    assert local.returncode == 0, local.stderr
    assert "local-hi" in local.stdout

    global_one = runner.run("--scope", "alias@g", "hello", cwd=str(work))
    assert global_one.returncode == 0, global_one.stderr
    assert "alias-hi" in global_one.stdout

    # 离开该目录后只剩 `alias` 域那份
    r2 = runner.run("hello")
    assert r2.returncode == 0, r2.stderr
    assert "alias-hi" in r2.stdout


def test_groups_merge_children_across_files(runner):
    """同名分组取并集；_desc 在合并后丢弃，显示 Alias group"""
    runner.prepare_alias_file(
        "g", '{"dev": {"_desc": "组描述", "build": "echo build"}}'
    )
    work = runner.home / "proj-groups"
    work.mkdir(parents=True, exist_ok=True)
    (work / "p.byk.yml").write_text(
        '{"dev": {"test": "echo test"}}', encoding="utf-8"
    )

    build = runner.run("dev", "build", cwd=str(work))
    assert build.returncode == 0, build.stderr
    assert "build" in build.stdout

    test = runner.run("dev", "test", cwd=str(work))
    assert test.returncode == 0, test.stderr
    assert "test" in test.stdout

    dashboard = runner.run(cwd=str(work))
    assert dashboard.returncode == 0, dashboard.stderr
    assert "dev" in dashboard.stdout
    assert "Alias group #merge-2" in dashboard.stdout
    assert "组描述" not in dashboard.stdout


def test_group_and_leaf_at_the_same_path_conflict(runner):
    """同一路径既是分组又是叶子时整条路径不可用"""
    runner.prepare_alias_file("g", '{"dev": {"build": "echo build"}}')
    work = runner.home / "proj-mixed"
    work.mkdir(parents=True, exist_ok=True)
    (work / "p.byk.yml").write_text('{"dev": "echo local"}', encoding="utf-8")

    for args in (("dev",), ("dev", "build")):
        result = runner.run(*args, cwd=str(work))
        assert result.returncode != 0
        assert 'Alias "dev" exists in multiple files' in result.stderr
        assert "byk --scope alias@g dev" in result.stderr
        assert "byk --scope work@p dev" in result.stderr

    dashboard = runner.run(cwd=str(work))
    assert dashboard.returncode == 0, dashboard.stderr
    assert "multiple sources" in dashboard.stdout
    assert "#clash" in dashboard.stdout


def test_private_file_needs_scope(runner):
    """_private: true 的文件不参与合并，只能用 --scope 指定它"""
    work = runner.home / "proj3"
    work.mkdir(parents=True, exist_ok=True)
    (work / "p.byk.yml").write_text(
        '{"_private": true, "hidden": "echo hidden"}', encoding="utf-8"
    )

    r = runner.run("hidden", cwd=str(work))
    assert r.returncode != 0

    r2 = runner.run("--scope", "work@p", "hidden", cwd=str(work))
    assert r2.returncode == 0, r2.stderr
    assert "hidden" in r2.stdout


def test_retired_builtin_names_are_not_checked(runner):
    """退役变量检查已移除；未定义变量原样交给 shell，${byk_dir} 照常展开"""
    runner.prepare_alias_file("vars", '{"a": "echo ${workdir}/x", "h": "echo ${byk_dir}"}')

    r = runner.run("a")
    assert r.returncode == 0, r.stderr
    assert "/x" in r.stdout

    check = runner.run("-c", "check")
    assert check.returncode == 0
    assert "no longer a built-in" not in check.stdout

    h = runner.run("h")
    assert h.returncode == 0, h.stderr
    assert str(runner.byk_dir) in h.stdout


def test_group_invocation_lists_sub_aliases(runner, tmp_path):
    """直接执行分组列出子别名：叶子显示命令/描述，嵌套分组显示 Alias group #N"""
    runner.prepare_alias_json(
        "ops",
        {
            "ops": {
                "cov": "echo cov",
                "e2e": {"_cmd": "echo e2e", "_desc": "Run end-to-end tests"},
                "sub": {"deep": "echo deep"},
            }
        },
    )
    # 隔离 cwd，避免把项目根目录的 .byk.yml 一并合并进来
    r = runner.run("ops", cwd=str(tmp_path))
    assert r.returncode == 0
    assert r.stdout.splitlines() == [
        "",
        "Usage: byk ops [SUB_ALIAS] [ARGS]...",
        "",
        "Sub Aliases:",
        "  cov  echo cov",
        "  e2e  Run end-to-end tests",
        "  sub  Alias group #1",
        "",
    ]

    # 叶子照常执行，嵌套分组继续下钻
    leaf = runner.run("ops", "cov", cwd=str(tmp_path))
    assert leaf.returncode == 0
    assert leaf.stdout.splitlines() == ["cov"]

    nested = runner.run("ops", "sub", cwd=str(tmp_path))
    assert nested.returncode == 0
    assert nested.stdout.splitlines() == [
        "",
        "Usage: byk ops sub [SUB_ALIAS] [ARGS]...",
        "",
        "Sub Aliases:",
        "  deep  echo deep",
        "",
    ]

    for flag in ("-h", "--help"):
        help_view = runner.run("ops", flag, cwd=str(tmp_path))
        assert help_view.returncode == 0, help_view.stderr
        assert help_view.stdout == runner.run("ops", cwd=str(tmp_path)).stdout

def test_deps_vars_follow_the_alias_file(runner, tmp_path):
    """${deps_dir} 等按当前别名文件位置推导，${py_venv_init} 是包好引号的成品命令"""
    import json
    import os

    proj = tmp_path / "proj"
    proj.mkdir()
    commands = {
        "deps": "echo ${deps_dir}",
        "pip": "echo ${deps_pip_bin}",
        "npm": "echo ${deps_npm_bin}",
        "venv": "echo ${py_venv_init}",
        "py": "echo ${python}",
        "stem": "echo ${file_stem}",
    }
    (proj / "tool.byk.yml").write_text(json.dumps(commands), encoding="utf-8")

    deps = proj / ".byk_deps" / "tool"
    bin_name = "Scripts" if os.name == "nt" else "bin"
    python = "python" if os.name == "nt" else "python3"

    expected = {
        "deps": str(deps),
        "pip": str(deps / ".venv" / bin_name),
        "npm": str(deps / "node_modules" / ".bin"),
        "py": python,
        "stem": "tool",
    }
    for key, value in expected.items():
        r = runner.run("--scope", "work@tool", key, cwd=str(proj))
        assert r.returncode == 0, r.stderr
        assert r.stdout.strip() == value

    r = runner.run("--scope", "work@tool", "venv", cwd=str(proj))
    assert r.returncode == 0, r.stderr
    out = r.stdout.strip()
    assert out.startswith(f"{python} -m venv ")
    assert str(deps / ".venv") in out


def test_init_deps_creates_dir_and_gitignore(runner, tmp_path):
    """${init_deps} 建目录并写 .gitignore（内容 *）"""
    import json

    proj = tmp_path / "proj"
    proj.mkdir()
    (proj / "tool.byk.yml").write_text(
        json.dumps({"init": "${init_deps}"}), encoding="utf-8"
    )

    r = runner.run("--scope", "work@tool", "init", cwd=str(proj))
    assert r.returncode == 0, r.stderr

    deps = proj / ".byk_deps" / "tool"
    gitignore = proj / ".byk_deps" / ".gitignore"
    assert deps.is_dir()
    assert gitignore.read_text(encoding="utf-8").strip() == "*"

    # 目录已存在时仍要写 .gitignore（Windows 上 if 的 & 链不能被条件吞掉）
    gitignore.unlink()
    r = runner.run("--scope", "work@tool", "init", cwd=str(proj))
    assert r.returncode == 0, r.stderr
    assert gitignore.read_text(encoding="utf-8").strip() == "*"

def test_underscore_prefix_is_metadata_and_alias_may_contain_underscore(runner, tmp_path):
    """`_` 开头的键按元数据解析，不进入合并空间；别名内部允许下划线"""
    (tmp_path / "ops.byk.yml").write_text(
        '{"my_alias": "echo ok", "_hidden": "echo hidden", '
        '"group": {"_desc": "组", "do_work": "echo work"}}',
        encoding="utf-8",
    )

    ok = runner.run("my_alias", cwd=str(tmp_path))
    assert ok.returncode == 0, ok.stderr
    assert "ok" in ok.stdout

    work = runner.run("group", "do_work", cwd=str(tmp_path))
    assert work.returncode == 0, work.stderr
    assert "work" in work.stdout

    hidden = runner.run("_hidden", cwd=str(tmp_path))
    assert hidden.returncode == 1

    candidates = runner.run("-c", "completion", "candidates", "", cwd=str(tmp_path))
    assert candidates.returncode == 0, candidates.stderr
    assert "_hidden" not in candidates.stdout
    assert "my_alias" in candidates.stdout
