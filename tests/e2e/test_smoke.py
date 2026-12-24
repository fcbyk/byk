"""E2E 冒烟测试 —— `-h` 与裸 `byk` 是同一页，`-V` 打印版本"""

SECTIONS = ("Usage:", "Options:", "Commands:", "Aliases:")


def first_line_starting_with(lines, prefix):
    return next(i for i, line in enumerate(lines) if line.startswith(prefix))


def test_version(runner):
    """--version 打印版本信息并正常退出"""
    r = runner.run("--version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_version_short(runner):
    """-V 与 --version 等价"""
    r = runner.run("-V")
    assert r.returncode == 0
    assert "byk" in r.stdout


def test_page_lists_every_section_in_order(runner, tmp_path):
    """帮助是一整页：用法、选项、内置命令、别名，顺序固定"""
    path = runner.prepare_alias_json("demo", {"hello": "echo hello"})
    assert runner.run("-c", "tap", "demo", str(path)).returncode == 0
    r = runner.run("--help")

    assert r.returncode == 0
    assert r.stderr == ""
    lines = r.stdout.splitlines()
    positions = [first_line_starting_with(lines, section) for section in SECTIONS]
    assert positions == sorted(positions)


def test_help_shows_two_usages_and_builtin_table(runner):
    """帮助合并两条对齐的用法与内置命令表；裸 `-c` 报缺少参数"""
    r = runner.run("-h")
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    usage_idx = first_line_starting_with(lines, "Usage:")
    assert lines[usage_idx : usage_idx + 4] == [
        "Usage: byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]...",
        "       byk -c [COMMAND] [ARGS]...",
        "",
        "Options:",
    ]
    assert sum(1 for line in lines if line.startswith("Usage:")) == 1
    assert "Commands:" in lines
    cmd_idx = lines.index("Commands:")
    assert any(line.startswith("  completion  ") for line in lines[cmd_idx:])
    assert lines[-5:] == [
        "",
        "Run `byk -c tap` to see registered taps.",
        "Relative paths after --scope must start with `./`; a bare name is a tap.",
        "Each command explains its own arguments: byk -c <COMMAND> -h.",
        "",
    ]

    bare_c = runner.run("-c")
    assert bare_c.returncode == 1
    assert bare_c.stdout == ""
    assert bare_c.stderr.strip() == "missing <COMMAND> after -c"


def test_help_matches_the_dashboard(runner, tmp_path):
    """两个入口输出一字不差"""
    path = runner.prepare_alias_json("demo", {"hello": "echo hello"})
    assert runner.run("-c", "tap", "demo", str(path)).returncode == 0

    assert (
        runner.run("-h").stdout
        == runner.run().stdout
    )


def test_help_short_matches_long(runner):
    """-h 与 --help 一字不差"""
    assert runner.run("-h").stdout == runner.run("--help").stdout


def listed_commands(output):
    """`Aliases:` 段里排在最左那一列的名字（到下一个空行或页脚为止）"""
    lines = output.splitlines()
    idx = first_line_starting_with(lines, "Aliases:")
    names = []
    for line in lines[idx + 1 :]:
        if not line.strip() or not line.startswith("  "):
            break
        names.append(line.strip().split("  ")[0])
    return names


def test_command_section_lists_aliases_only(runner, tmp_path):
    """`Aliases:` 就是合并空间：内置命令不占第一词，也就不在这一段里"""
    path = runner.prepare_alias_json("demo", {"hello": "echo hello"})
    assert runner.run("-c", "tap", "demo", str(path)).returncode == 0

    r = runner.run()

    assert r.returncode == 0
    assert listed_commands(r.stdout) == ["hello"]
    assert "#cmd" not in r.stdout
    assert "\n  show" not in r.stdout


def test_builtin_commands_do_not_show_up_as_aliases(runner, tmp_path):
    """内置命令只出现在 `Commands:` 段，不混进 `Aliases:`"""
    runner.set_config({"command": {"add": True, "remove": True}})
    path = runner.prepare_alias_json("demo", {"hello": "echo hello"})
    assert runner.run("-c", "tap", "demo", str(path)).returncode == 0

    r = runner.run()

    assert r.returncode == 0
    assert listed_commands(r.stdout) == ["hello"]
    assert "-c <COMMAND>" in r.stdout


def test_help_has_three_footer_hints_and_bare_scope_errors(runner, tmp_path):
    """页尾只有三行提示，不铺 Tap/路径表；裸 --scope 只报缺少参数"""
    page = runner.run("-h")
    assert page.returncode == 0, page.stderr
    assert "Taps:" not in page.stdout
    assert "Paths:" not in page.stdout
    assert "<dir>/" not in page.stdout
    assert page.stdout.splitlines()[-5:] == [
        "",
        "Run `byk -c tap` to see registered taps.",
        "Relative paths after --scope must start with `./`; a bare name is a tap.",
        "Each command explains its own arguments: byk -c <COMMAND> -h.",
        "",
    ]

    r = runner.run("--scope")
    assert r.returncode == 1
    assert r.stdout == ""
    assert r.stderr.strip() == "missing <TAP | PATH> after --scope"

    flag_like = runner.run("--scope", "--help")
    assert flag_like.returncode == 1
    assert flag_like.stdout == ""
    assert flag_like.stderr.strip() == "missing <TAP | PATH> after --scope"


def test_both_entries_cap_at_twenty_aliases(runner, tmp_path):
    """两个入口都只列 20 条，超出部分指向全量的 `--list`"""
    path = runner.prepare_alias_json("many", {f"a{i:02d}": f"echo {i}" for i in range(25)})
    assert runner.run("-c", "tap", "many", str(path)).returncode == 0

    help_page = runner.run("-h")
    dashboard = runner.run()

    assert "a19" in help_page.stdout
    assert "a19" in dashboard.stdout
    assert "a24" not in help_page.stdout
    assert "a24" not in dashboard.stdout
    assert "run `byk --list` to see all aliases" in help_page.stdout
    assert "run `byk --list` to see all aliases" in dashboard.stdout


def test_without_aliases_the_block_is_absent(runner, tmp_path):
    """一条别名都没有：别名段整段不出现，保留内置命令段与末尾提示"""
    r = runner.run()

    assert r.returncode == 0
    assert "Aliases:" not in r.stdout
    assert "Commands:" in r.stdout
    assert r.stdout.endswith(
        "Each command explains its own arguments: byk -c <COMMAND> -h.\n\n"
    )

