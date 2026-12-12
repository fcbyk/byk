"""E2E 冒烟测试 —— `-h` 与裸 `byk` 是同一页，`-V` 打印版本"""

SECTIONS = ("Usage:", "Options:", "Command or Aliases:")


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
    """帮助是一整页：用法、选项、域、命令与别名，顺序固定"""
    r = runner.run("--help", cwd=str(tmp_path))

    assert r.returncode == 0
    assert r.stderr == ""
    lines = r.stdout.splitlines()
    positions = [first_line_starting_with(lines, section) for section in SECTIONS]
    assert positions == sorted(positions)


def test_help_matches_the_dashboard(runner, tmp_path):
    """两个入口输出一字不差"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    assert (
        runner.run("-h", cwd=str(tmp_path)).stdout
        == runner.run(cwd=str(tmp_path)).stdout
    )


def test_help_short_matches_long(runner):
    """-h 与 --help 一字不差"""
    assert runner.run("-h").stdout == runner.run("--help").stdout


def listed_commands(output):
    """`Command or Aliases:` 段里排在最左那一列的名字"""
    lines = output.splitlines()
    idx = first_line_starting_with(lines, "Command or Aliases:")
    return [line.strip().split("  ")[0] for line in lines[idx + 1 :] if line.strip()]


def test_command_section_lists_commands_and_aliases(runner, tmp_path):
    """命令段把内置命令与别名排在同一张表里，`file` 也在其中"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    # `add` / `remove` 默认关着：不占名字，也就不在这一段里
    assert listed_commands(r.stdout) == ["file", "hello", "print"]
    assert "edit byk's files #cmd" in r.stdout
    assert "\n  show" not in r.stdout


def test_installing_commands_appear_once_enabled(runner, tmp_path):
    """打开设置之后，`add` / `remove` 才回到命令表里"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})
    runner.set_config({"command": {"add": True, "remove": True}})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert listed_commands(r.stdout) == ["add", "file", "hello", "print", "remove"]
    assert "add an alias from a tap or a script #cmd" in r.stdout


def test_scope_page_lists_the_domains(runner, tmp_path):
    """域清单跟着 `--scope` 出现，帮助页里没有"""
    page = runner.run(cwd=str(tmp_path))
    assert "Domains:" not in page.stdout

    r = runner.run("--scope", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Usage: byk --scope <DOMAIN@NAME>" in r.stdout
    for label in ("work@<name>", "alias@<name>"):
        assert label in r.stdout


def test_default_domain_keeps_its_sentence(runner, tmp_path):
    r = runner.run("--scope", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "alias@<name>" in line)
    assert row.endswith("Alias files under the CLI home")


def test_registered_domains_show_their_path(runner, tmp_path):
    """注册域写根目录，`~` 缩写"""
    domain = runner.home / "work"
    domain.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"proj": {"path": str(domain), "merge": True}}})

    r = runner.run("--scope", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "proj@<name>" in line)
    assert row.endswith("~/work")


def test_domains_outside_the_merged_space_are_marked(runner, tmp_path):
    """不参与合并的注册域标 `(file-scoped)`，解释别名清单里为什么没有它"""
    domain = runner.home / "work"
    domain.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"proj": {"path": str(domain)}}})

    r = runner.run("--scope", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "proj@<name>" in line)
    assert row.endswith("~/work (file-scoped)")


def test_both_entries_cap_at_twenty_aliases(runner, tmp_path):
    """两个入口都只列 20 条，超出部分指向全量的 `print alias`"""
    runner.prepare_alias_json("many", {f"a{i:02d}": f"echo {i}" for i in range(25)})

    help_page = runner.run("-h", cwd=str(tmp_path))
    dashboard = runner.run(cwd=str(tmp_path))

    assert "a19" in help_page.stdout
    assert "a19" in dashboard.stdout
    assert "a24" not in help_page.stdout
    assert "a24" not in dashboard.stdout
    assert "run `byk print alias` to see all aliases" in help_page.stdout
    assert "run `byk print alias` to see all aliases" in dashboard.stdout


def test_moving_the_default_domain_shows_its_path(runner, tmp_path):
    """默认域的根被改到别处，就写路径"""
    moved = runner.home / "dotfiles"
    moved.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"alias": {"path": str(moved)}}})

    r = runner.run("--scope", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "alias@<name>" in line)
    assert row.endswith("~/dotfiles")


def test_without_aliases(runner, tmp_path):
    """一条别名都没有时只剩两条内置命令"""
    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert "Command or Aliases:" in r.stdout
    assert "Aliases: none" not in r.stdout

