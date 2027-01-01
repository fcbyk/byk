"""PowerShell 补全注册脚本的活性验证：在 pwsh 里加载脚本，用 TabExpansion2 走真实补全链。

装了 pwsh 才跑（brew 的 powershell 或官方 tar 包都行）；没有就 skip。
CI 的 ubuntu runner 自带 pwsh，这条链在那里照样覆盖。

PowerShell 这边覆盖 `alias` 域选项与 byk 自己解释的参数（文件域动词、key、选项）。
"""

import os
import shutil
import subprocess

import pytest

# 用成员枚举代替 ForEach-Object，模板里就不必跟 PowerShell 的 `{}` 打交道
SCRIPT = """byk .completion powershell | Out-String | Invoke-Expression
$line = '__LINE__'
$result = TabExpansion2 $line $line.Length
($result.CompletionMatches.__FIELD__ -join "`n")
"""


def run_in_pwsh(runner, body: str) -> str:
    pwsh = shutil.which("pwsh") or shutil.which("pwsh.exe")
    if pwsh is None:
        pytest.skip("pwsh not installed")

    env = {
        **os.environ,
        "HOME": str(runner.home),
        "PATH": f"{runner.binary.parent}{os.pathsep}{os.environ.get('PATH', '')}",
    }
    # 与 runner 一样固定英文，避免宿主机中文 locale 改变工具提示文案
    for key in ("LC_ALL", "LC_MESSAGES", "LANG"):
        env.pop(key, None)
    env["LANG"] = "en_US.UTF-8"
    result = subprocess.run(
        [pwsh, "-NoProfile", "-NonInteractive", "-Command", body],
        capture_output=True,
        text=True,
        env=env,
        cwd=str(runner.home),
        timeout=120,
    )
    assert result.returncode == 0, result.stderr
    return result.stdout


def complete(runner, line: str, field: str = "CompletionText") -> list[str]:
    # PowerShell 单引号字符串里，引号本身写成两个单引号
    escaped = line.replace("'", "''")
    body = SCRIPT.replace("__LINE__", escaped).replace("__FIELD__", field)
    return [item for item in run_in_pwsh(runner, body).splitlines() if item]


def test_completes_the_first_word(runner):
    runner.prepare_alias_json(
        "demo", {"deploy": "echo d", "destroy": "echo x", "hello": "echo h"}
    )

    assert complete(runner, "byk de") == ["deploy", "destroy"]
    # 第一词只补合并别名：没有 @ 不列域名，内置命令以 `.` 开头也不列
    assert complete(runner, "byk ") == ["deploy", "destroy", "hello"]


def test_stops_after_the_first_word(runner):
    """别名只补第一个词：空词位置不给别名候选。

    PowerShell 对空结果会回退到文件名补全（壳的惯例，kubectl / gh 亦然），
    所以断言的是「别名不再出现」，不是「一个候选都没有」。
    """
    runner.prepare_alias_json("demo", {"hello": "echo h"})

    assert "hello" not in complete(runner, "byk hello ")


def test_completes_group_children_after_space(runner):
    """合并空间空格寻址：组名后补子层 key"""
    runner.prepare_alias_json("demo", {"web": {"deploy": "echo d", "dev": "echo x"}})

    assert complete(runner, "byk web ") == ["deploy", "dev"]


def test_completes_file_addresses(runner):
    """首词文件地址：补到 @ 为止，之后只补该文件的 key"""
    runner.prepare_alias_json("ops", {"build": "echo b"})

    assert complete(runner, "byk alias@o") == ["alias@ops"]
    assert complete(runner, "byk alias@ops ") == ["build"]


def test_completes_builtin_commands_after_dot(runner):
    """首词以 `.` 开头补内置命令；候选带点，空输入不列"""
    assert complete(runner, "byk .co") == [".config", ".completion"]
    assert complete(runner, "byk .") == [
        ".check",
        ".config",
        ".completion",
        ".curl",
        ".hash",
        ".list",
        ".paths",
        ".preview",
        ".skill",
        ".help",
    ]
    assert complete(runner, "byk .h", field="ToolTip") == [
        "manage the alias integrity hash lock",
        "show help topics (commands and concepts)",
    ]


def test_completes_alias_options(runner):
    assert complete(runner, "byk --s") == []
    # `--command` 与 `-c` 都撤了；短选项不按 `--` 前缀补
    assert complete(runner, "byk --c") == []
    # `--paths` / `--check` 移到了 `byk .paths` / `byk .check`：第一词位置不再有它们
    assert complete(runner, "byk --p") == []


def test_descriptions_land_in_tooltips(runner):
    assert complete(runner, "byk --h", field="ToolTip") == ["Print help"]


def test_completes_file_methods_after_the_address(runner):
    """`byk alias@ops.<TAB>` 补方法；`byk alias@ops.set <TAB>` 补该文件的 key"""
    runner.prepare_alias_json("ops", {"build": "echo b", "web": {"deploy": "echo d"}})

    assert complete(runner, "byk alias@ops.") == [
        "alias@ops.init",
        "alias@ops.destroy",
        "alias@ops.clear",
        "alias@ops.set",
        "alias@ops.remove",
        "alias@ops.json",
        "alias@ops.path",
        "alias@ops.rename",
        "alias@ops.clone",
        "alias@ops.merge",
        "alias@ops.link",
        "alias@ops.trust",
        "alias@ops.untrust",
        "alias@ops.help",
    ]
    assert complete(runner, "byk alias@ops.r") == ["alias@ops.remove", "alias@ops.rename"]
    assert "build" in complete(runner, "byk alias@ops.set ")


def test_completes_builtin_command_verbs_after_the_name(runner):
    assert complete(runner, "byk .config ") == [
        "list",
        "get",
        "set",
        "unset",
        "edit",
    ]