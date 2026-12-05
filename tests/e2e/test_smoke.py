"""E2E 冒烟测试 —— `-h` 与裸 `byk` 是同一页，`-v` 打印版本"""

SECTIONS = ("Usage:", "Options:", "Domains:", "Aliases")


def first_line_starting_with(lines, prefix):
    return next(i for i, line in enumerate(lines) if line.startswith(prefix))


def test_version(runner):
    """--version 打印版本信息并正常退出"""
    r = runner.run("--version")
    assert r.returncode == 0
    assert "byk" in r.stdout
    assert r.stderr == ""


def test_version_short(runner):
    """-v 与 --version 等价"""
    r = runner.run("-v")
    assert r.returncode == 0
    assert "byk" in r.stdout


def test_page_lists_every_section_in_order(runner, tmp_path):
    """帮助是一整页：用法、选项、域、别名，顺序固定"""
    r = runner.run("--help", cwd=str(tmp_path))

    assert r.returncode == 0
    assert r.stderr == ""
    lines = r.stdout.splitlines()
    positions = [first_line_starting_with(lines, section) for section in SECTIONS]
    assert positions == sorted(positions)


def test_help_matches_the_dashboard(runner, tmp_path):
    """两个入口输出一样；管道里 auto 不画框，所以把框固定为 always"""
    runner.set_config({"ui": {"banner": "always"}})
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    assert (
        runner.run("-h", cwd=str(tmp_path)).stdout
        == runner.run(cwd=str(tmp_path)).stdout
    )


def test_help_ignores_the_settings(runner, tmp_path):
    """`-h` 不看 ui.banner / ui.domains，永远完整"""
    runner.set_config({"ui": {"banner": "never", "domains": False}})

    r = runner.run("-h", cwd=str(tmp_path))

    assert r.returncode == 0
    assert "BYK v" in r.stdout
    assert "Domains:" in r.stdout


def test_help_short_matches_long(runner):
    """-h 与 --help 一字不差"""
    assert runner.run("-h").stdout == runner.run("--help").stdout


def test_alias_section_lists_only_aliases(runner, tmp_path):
    """别名段只列别名，不出现内置文件命令"""
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    lines = r.stdout.splitlines()
    idx = first_line_starting_with(lines, "Aliases")
    assert lines[idx + 1] == "  hello  echo hello"
    for gone in ("add", "remove", "show"):
        assert f"\n  {gone}" not in r.stdout


def test_domain_rows_carry_the_address_suffix(runner, tmp_path):
    """域条目带 `@<name>`，`@` 是域名与文件名的分隔符"""
    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    for label in ("work@<name>", "alias@<name>", "special@<name>"):
        assert label in r.stdout


def test_default_domain_keeps_its_sentence(runner, tmp_path):
    r = runner.run(cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "alias@<name>" in line)
    assert row.endswith("Alias files under the CLI home")


def test_registered_domains_show_their_path(runner, tmp_path):
    """注册域写根目录，`~` 缩写"""
    domain = runner.home / "work"
    domain.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"proj": {"path": str(domain), "merge": True}}})

    r = runner.run("-h", cwd=str(tmp_path))

    assert r.returncode == 0
    row = next(line for line in r.stdout.splitlines() if "proj@<name>" in line)
    assert row.endswith("~/work")


def test_domains_outside_the_merged_space_are_marked(runner, tmp_path):
    """不参与合并的注册域标 `(file-scoped)`，解释别名清单里为什么没有它"""
    domain = runner.home / "work"
    domain.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"proj": {"path": str(domain)}}})

    r = runner.run("-h", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "proj@<name>" in line)
    assert row.endswith("~/work (file-scoped)")


def test_help_truncates_the_alias_list(runner, tmp_path):
    """`-h` 只列前 20 条并指向 `byk`；`byk` 不截断"""
    runner.prepare_alias_json("many", {f"a{i:02d}": f"echo {i}" for i in range(25)})

    help_page = runner.run("-h", cwd=str(tmp_path))
    dashboard = runner.run(cwd=str(tmp_path))

    assert "... 5 more (byk lists them all)" in help_page.stdout
    assert "a24" not in help_page.stdout
    assert "a24" in dashboard.stdout
    assert "more (byk lists" not in dashboard.stdout


def test_moving_the_default_domain_shows_its_path(runner, tmp_path):
    """默认域的根被改到别处，就写路径"""
    moved = runner.home / "dotfiles"
    moved.mkdir(parents=True, exist_ok=True)
    runner.set_config({"domains": {"alias": {"path": str(moved)}}})

    r = runner.run("-h", cwd=str(tmp_path))

    row = next(line for line in r.stdout.splitlines() if "alias@<name>" in line)
    assert row.endswith("~/dotfiles")


def test_without_aliases(runner, tmp_path):
    """一条别名都没有时收成一行"""
    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert "Aliases: none" in r.stdout


def test_dashboard_hides_the_domain_list(runner, tmp_path):
    """ui.domains 关掉后 Domains 段整段消失，别名紧接 Options"""
    runner.set_config({"ui": {"domains": False}})
    runner.prepare_alias_json("demo", {"hello": "echo hello"})

    r = runner.run(cwd=str(tmp_path))

    assert r.returncode == 0
    assert "Domains:" not in r.stdout
    lines = r.stdout.splitlines()
    assert lines[0] == ""
    assert lines[1].startswith("Usage: byk")
    assert "hello" in r.stdout
