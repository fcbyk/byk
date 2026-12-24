"""`-c completion`：当前 shell 的补全集成。

这里验证的是几件容易出错的事：
- 状态页与 `-h` 同屏，脚本输出与 candidates 协议不依赖当前 shell；
- `install` / `uninstall` 只增删标记块，文件其余字节原样保留（含 CRLF）；
- 块内容过期时 `install` 原地更新；无标记的旧行不再当作 byk 的内容；
- 符号链接写的是目标，链接本身不能变成普通文件；
- 目标文件按 `$SHELL` / `$ZDOTDIR` / `$XDG_CONFIG_HOME` 推导，不按操作系统猜。
"""

import os

import pytest

BASH_PROFILE = "export PATH=/usr/local/bin:$PATH\n"

BLOCK = """# The following lines have been added by byk to enable byk cli completions.
if command -v byk >/dev/null 2>&1; then source <(byk -c completion {shell} 2>/dev/null); fi
# End of byk cli completions
"""

PWSH_BLOCK = """# The following lines have been added by byk to enable byk cli completions.
if (Get-Command byk -ErrorAction SilentlyContinue) { byk -c completion pwsh 2>$null | Out-String | Invoke-Expression }
# End of byk cli completions
"""

WINDOWS_POWERSHELL_BLOCK = PWSH_BLOCK.replace("completion pwsh", "completion powershell")

FISH_BLOCK = """# The following lines have been added by byk to enable byk cli completions.
if command -v byk >/dev/null 2>&1
    byk -c completion fish 2>/dev/null | source
end
# End of byk cli completions
"""


def completion_cmd(runner, *args, env=None, shell="/bin/zsh"):
    """跑一条 `-c completion` 命令，环境固定当前 shell 为 zsh。"""
    return runner.run(
        "-c", "completion", *args, env={"SHELL": shell, "ZDOTDIR": "", **(env or {})}
    )


def read(path):
    # 不能用 read_text：它默认做换行归一化，CRLF 会被洗成 LF，断言就假了
    return path.read_bytes().decode("utf-8")


def test_status_points_at_the_startup_file(runner):
    result = completion_cmd(runner)

    assert result.returncode == 0
    # 三个标签同一级，冒号后一个空格就是内容
    assert f"FilePath: {runner.home / '.zshrc'}" in result.stdout
    assert "Shell: zsh (from $SHELL)" in result.stdout
    assert "Completion: not installed" in result.stdout
    # 同屏的 Commands 就是「怎么装」
    assert "  install " in result.stdout
    assert "  add " not in result.stdout


def test_bare_call_is_the_help_page(runner):
    # 不带参数不该另开一屏：状态与用法同屏，两个入口必须是同一份输出
    bare = completion_cmd(runner)
    help_page = completion_cmd(runner, "-h")

    assert bare.returncode == 0
    assert bare.stdout == help_page.stdout
    # 状态在前，用法定在后
    assert bare.stdout.index("Completion:") < bare.stdout.index("Usage:")
    assert "Usage: byk -c completion [OPTIONS] [COMMAND | <shell>]" in bare.stdout
    assert "zsh, bash, fish, powershell" in bare.stdout
    assert "--json" not in bare.stdout


def test_the_block_reads_like_prose(runner):
    rc = runner.home / ".zshrc"

    assert completion_cmd(runner, "install").returncode == 0

    # 写在别人的 rc 里，得看出是谁加的、到哪儿结束
    assert read(rc) == BLOCK.format(shell="zsh")


def test_install_writes_a_marked_block(runner):
    rc = runner.home / ".zshrc"
    rc.write_text("export FOO=1\n", encoding="utf-8")

    result = completion_cmd(runner, "install")

    assert result.returncode == 0
    assert result.stdout == ""
    assert f"Installed zsh completion in {rc}" in result.stderr
    assert read(rc) == "export FOO=1\n\n" + BLOCK.format(shell="zsh")


def test_install_creates_a_missing_startup_file(runner):
    rc = runner.home / ".zshrc"

    result = completion_cmd(runner, "install")

    assert result.returncode == 0
    assert f"Created {rc}" in result.stderr
    assert f"Installed zsh completion in {rc}" in result.stderr
    assert read(rc) == BLOCK.format(shell="zsh")


def test_install_is_idempotent(runner):
    rc = runner.home / ".zshrc"

    assert completion_cmd(runner, "install").returncode == 0
    first = read(rc)
    again = completion_cmd(runner, "install")

    assert again.returncode == 0
    assert "already installed" in again.stderr
    assert read(rc) == first
    assert first.count("# End of byk cli completions") == 1


def test_install_updates_an_outdated_block_in_place(runner):
    rc = runner.home / ".zshrc"
    old = (
        "export A=1\n\n"
        "# The following lines have been added by byk to enable byk cli completions.\n"
        "if command -v byk >/dev/null 2>&1; then source <(byk -c print completion zsh); fi\n"
        "# End of byk cli completions\n"
        "export B=2\n"
    )
    rc.write_text(old, encoding="utf-8")

    result = completion_cmd(runner, "install")

    assert result.returncode == 0
    assert f"Updated zsh completion in {rc}" in result.stderr
    assert read(rc) == (
        "export A=1\n\n" + BLOCK.format(shell="zsh") + "export B=2\n"
    )


def test_unmarked_lines_are_left_alone(runner):
    rc = runner.home / ".zshrc"
    original = (
        "export A=1\n"
        "if command -v byk >/dev/null 2>&1; then source <(byk -c print completion zsh); fi\n"
    )
    rc.write_text(original, encoding="utf-8")

    status = completion_cmd(runner)
    assert "Completion: not installed" in status.stdout

    result = completion_cmd(runner, "install")
    assert result.returncode == 0
    assert read(rc) == original + "\n" + BLOCK.format(shell="zsh")


def test_status_reports_the_block_lines(runner):
    rc = runner.home / ".zshrc"
    rc.write_text("export FOO=1\n", encoding="utf-8")
    completion_cmd(runner, "install")

    result = completion_cmd(runner)

    # export 在第 1 行，空行第 2 行，块从第 3 行开始
    assert "installed (lines 3-5)" in result.stdout
    assert "Hint:" not in result.stdout


def test_uninstall_restores_the_original_file(runner):
    rc = runner.home / ".zshrc"
    original = "export FOO=1\nexport BAR=2\n"
    rc.write_text(original, encoding="utf-8")
    completion_cmd(runner, "install")

    result = completion_cmd(runner, "uninstall")

    assert result.returncode == 0
    assert result.stdout == ""
    assert f"Removed zsh completion from {rc}" in result.stderr
    assert read(rc) == original


def test_uninstall_without_a_block_is_a_no_op(runner):
    rc = runner.home / ".zshrc"
    rc.write_text("export FOO=1\n", encoding="utf-8")

    result = completion_cmd(runner, "uninstall")

    assert result.returncode == 0
    assert "not installed" in result.stderr
    assert read(rc) == "export FOO=1\n"


def test_crlf_is_preserved(runner):
    rc = runner.home / ".zshrc"
    rc.write_bytes(b"export FOO=1\r\n")

    assert completion_cmd(runner, "install").returncode == 0

    assert read(rc) == "export FOO=1\r\n\r\n" + BLOCK.format(shell="zsh").replace(
        "\n", "\r\n"
    )


@pytest.mark.skipif(os.name == "nt", reason="需要符号链接")
def test_write_goes_through_a_symlink(runner):
    # dotfiles 仓库：家目录里的 .zshrc 是链接
    dotfiles = runner.home / "dotfiles"
    dotfiles.mkdir()
    real = dotfiles / "zshrc"
    real.write_text("export FOO=1\n", encoding="utf-8")
    link = runner.home / ".zshrc"
    os.symlink(real, link)

    # macOS 的临时目录在 /var 下，canonicalize 会解到 /private/var
    status = completion_cmd(runner)
    assert f"Target: {os.path.realpath(real)}" in status.stdout

    assert completion_cmd(runner, "install").returncode == 0

    assert link.is_symlink()
    assert read(real) == "export FOO=1\n\n" + BLOCK.format(shell="zsh")


def test_zdotdir_moves_the_startup_file(runner):
    zdot = runner.home / "zdot"
    zdot.mkdir()

    result = completion_cmd(runner, "install", env={"ZDOTDIR": str(zdot)})

    assert result.returncode == 0
    assert read(zdot / ".zshrc") == BLOCK.format(shell="zsh")
    assert not (runner.home / ".zshrc").exists()


def test_bash_follows_the_login_file(runner):
    profile = runner.home / ".profile"
    profile.write_text(BASH_PROFILE, encoding="utf-8")

    result = completion_cmd(runner, "install", shell="/bin/bash")

    # 有 .profile 就不能凭空建 .bash_profile 把它屏蔽掉
    assert result.returncode == 0
    assert f"Installed bash completion in {profile}" in result.stderr
    assert read(profile) == BASH_PROFILE + "\n" + BLOCK.format(shell="bash")
    assert not (runner.home / ".bash_profile").exists()


def test_bash_creates_bash_profile_when_nothing_exists(runner):
    result = completion_cmd(runner, "install", shell="/bin/bash")

    assert result.returncode == 0
    assert read(runner.home / ".bash_profile") == BLOCK.format(shell="bash")


def test_fish_follows_xdg_config_home(runner):
    xdg = runner.home / "xdg"

    result = completion_cmd(
        runner,
        "install",
        env={"XDG_CONFIG_HOME": str(xdg)},
        shell="/usr/local/bin/fish",
    )

    assert result.returncode == 0
    assert read(xdg / "fish" / "config.fish") == FISH_BLOCK


def test_powershell_writes_the_profile(runner):
    result = completion_cmd(
        runner,
        "install",
        env={"XDG_CONFIG_HOME": ""},
        shell="pwsh",
    )

    assert result.returncode == 0
    profile = (
        runner.home / ".config" / "powershell" / "Microsoft.PowerShell_profile.ps1"
    )
    assert read(profile) == PWSH_BLOCK
    # PowerShell 没有 `source`，重载提示给的是点号
    assert "`." in result.stderr

    removed = completion_cmd(
        runner, "uninstall", env={"XDG_CONFIG_HOME": ""}, shell="pwsh"
    )
    assert removed.returncode == 0
    assert read(profile) == ""


def test_windows_powershell_profile_is_under_documents(runner):
    result = completion_cmd(runner, "install", shell="powershell")

    assert result.returncode == 0
    profile = (
        runner.home
        / "Documents"
        / "WindowsPowerShell"
        / "Microsoft.PowerShell_profile.ps1"
    )
    assert read(profile) == WINDOWS_POWERSHELL_BLOCK


def test_unknown_command_is_an_unsupported_shell(runner):
    result = completion_cmd(runner, "switch")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Unsupported shell: switch" in result.stderr
    assert "Supported: zsh, bash, fish, powershell" in result.stderr


def test_install_rejects_a_shell_argument_and_says_where_to_run_it(runner):
    result = completion_cmd(runner, "install", "bash")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "`install` takes no arguments" in result.stderr
    assert "Hint: run `byk -c completion install` from bash" in result.stderr
    # 一句都不落盘：参数这一层就挡住了
    assert not (runner.home / ".bash_profile").exists()
    assert not (runner.home / ".zshrc").exists()


def test_install_rejects_unknown_extra_arguments(runner):
    result = completion_cmd(runner, "install", "extra")

    assert result.returncode == 1
    assert 'Hint: drop "extra"' in result.stderr
    assert not (runner.home / ".zshrc").exists()


def test_uninstall_rejects_arguments(runner):
    result = completion_cmd(runner, "uninstall", "bash")

    assert result.returncode == 1
    assert "`uninstall` takes no arguments" in result.stderr


def test_install_help_is_the_same_status_page(runner):
    bare = completion_cmd(runner)
    help_page = completion_cmd(runner, "install", "-h")

    assert help_page.returncode == 0
    assert help_page.stdout == bare.stdout
    assert not (runner.home / ".zshrc").exists()


def test_script_rejects_extra_arguments(runner):
    result = completion_cmd(runner, "zsh", "extra")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "takes one shell" in result.stderr


def test_script_output_for_each_shell(runner):
    zsh = completion_cmd(runner, "zsh")
    assert zsh.returncode == 0, zsh.stderr
    assert zsh.stdout.startswith("_byk() {")
    assert "byk -c completion candidates --delegate --with-descriptions --" in zsh.stdout

    bash = completion_cmd(runner, "bash")
    assert bash.returncode == 0, bash.stderr
    assert "byk -c completion candidates --" in bash.stdout

    fish = completion_cmd(runner, "fish")
    assert fish.returncode == 0, fish.stderr
    assert "byk -c completion candidates --" in fish.stdout

    powershell = completion_cmd(runner, "powershell")
    assert powershell.returncode == 0, powershell.stderr
    assert "Register-ArgumentCompleter" in powershell.stdout
    assert "'-c', 'completion', 'candidates', '--with-descriptions'" in powershell.stdout
    assert "$arguments += '--'" in powershell.stdout
    assert powershell.stdout.isascii()

    # pwsh 与 Windows PowerShell 共用一份脚本
    pwsh = completion_cmd(runner, "pwsh")
    assert pwsh.returncode == 0, pwsh.stderr
    assert pwsh.stdout == powershell.stdout


def test_script_rejects_unknown_shell(runner):
    result = completion_cmd(runner, "nushell")

    assert result.returncode == 1
    assert result.stdout == ""
    assert "Unsupported shell: nushell" in result.stderr
    assert "zsh, bash, fish, powershell" in result.stderr


def test_script_output_does_not_need_a_supported_current_shell(runner):
    # 在 sh 里也能给别人生成脚本
    result = completion_cmd(runner, "zsh", shell="/bin/sh")

    assert result.returncode == 0, result.stderr
    assert "_byk() {" in result.stdout


def test_no_startup_file_still_lists_commands(runner):
    # 父进程是 pytest 的 python，认不出就交给 $SHELL；$SHELL 写着 sh 是有意义的
    status = completion_cmd(runner, shell="/bin/sh")

    assert status.returncode == 0
    assert "FilePath: (none)" in status.stdout
    assert "Shell: sh (from $SHELL)" in status.stdout
    assert "Completion: not available" in status.stdout
    assert "Only zsh, bash, fish and PowerShell have a startup file byk can edit" in status.stdout
    # script 与 candidates 不依赖当前 shell，用法和命令表照列
    assert "Usage: byk -c completion [OPTIONS] [COMMAND | <shell>]" in status.stdout
    assert "zsh, bash, fish, powershell" in status.stdout
    assert not (runner.home / ".zshrc").exists()


def test_help_without_a_startup_file_matches_the_bare_form(runner):
    bare = completion_cmd(runner, shell="/bin/sh")
    help_page = completion_cmd(runner, "-h", shell="/bin/sh")

    assert bare.stdout == help_page.stdout
    assert "Usage: byk -c completion [OPTIONS] [COMMAND | <shell>]" in help_page.stdout


def test_modifying_without_a_startup_file_fails(runner):
    install = completion_cmd(runner, "install", shell="/bin/sh")

    assert install.returncode == 1
    assert install.stderr.strip() == (
        "No startup file for sh (from $SHELL)\n"
        "Only zsh, bash, fish and PowerShell have a startup file byk can edit"
    )
    assert not (runner.home / ".zshrc").exists()

    uninstall = completion_cmd(runner, "uninstall", shell="/bin/sh")
    assert uninstall.returncode == 1
    assert "No startup file for sh" in uninstall.stderr


def test_candidates_protocol_via_double_dash(runner):
    result = completion_cmd(
        runner, "candidates", "--with-descriptions", "--", "-c", "comp"
    )

    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == ["completion\tmanage shell completion"]


def test_candidates_double_dash_protects_a_help_like_word(runner):
    result = completion_cmd(runner, "candidates", "--", "-h")

    assert result.returncode == 0, result.stderr
    assert "Usage:" not in result.stdout
    assert "-h" in result.stdout.splitlines()


def test_candidates_help_is_available(runner):
    result = completion_cmd(runner, "candidates", "-h")

    assert result.returncode == 0, result.stderr
    assert "Usage: byk -c completion candidates [OPTIONS] -- <words...>" in result.stdout
    assert "--with-descriptions" in result.stdout
    assert "--after-space" in result.stdout
    assert "--delegate" in result.stdout


def test_completion_completes_its_own_commands(runner):
    def complete(*words):
        result = completion_cmd(runner, "candidates", "--", *words)
        assert result.returncode == 0, result.stderr
        return result.stdout.split()

    assert complete("-c", "completion", "") == [
        "install",
        "uninstall",
        "zsh",
        "bash",
        "fish",
        "powershell",
    ]
    assert complete("-c", "completion", "i") == ["install"]
    # shell 由运行环境决定，不补一个别的 shell 当参数
    assert complete("-c", "completion", "install", "") == []

def test_candidates_untap_completes_registered_taps_and_bare_errors(runner):
    path = runner.prepare_alias_json("jet", {"build": "echo b"})
    runner.prepare_alias_json("local", {"build": "echo local"})
    tap = runner.run("-c", "tap", "jet", str(path))
    assert tap.returncode == 0, tap.stderr

    r = completion_cmd(runner, "candidates", "--after-space", "--", "-c", "untap")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["jet"]

    r = completion_cmd(runner, "candidates", "--", "-c", "untap", "j")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["jet"]

    r = completion_cmd(runner, "candidates", "--", "-c", "untap", "l")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == []

    bare = runner.run("-c", "untap")
    assert bare.returncode == 1
    assert "untap takes a tap name" in bare.stderr
    assert "byk -c tap" in bare.stderr
