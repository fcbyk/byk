"""bash 补全脚本的活性验证：在 bash 里加载脚本，直接喂 COMP_WORDS / COMP_CWORD。"""

import os
import shutil
import subprocess

import pytest

SCRIPT = """set -u
export HOME='__HOME__'
cd '__CWD__'
byk -c tap demo demo.byk.json >/dev/null 2>&1
eval "$(byk -c completion bash)"

run() {
    id=$1
    line=$2
    shift 2
    COMP_LINE=$line
    COMP_POINT=${#line}
    COMP_WORDS=("$@")
    COMP_CWORD=$(( $# - 1 ))
    _byk_completion
    # bash 3.2（macOS 自带）在 `set -u` 下把空数组的 `${arr[*]}` 当成 unbound；
    # `-` 的默认值形式让零候选的用例照常输出空串。
    printf '%s=%s\\n' "$id" "${COMPREPLY[*]-}"
}

run split_builtin 'byk -c lang ' byk -c lang ''
run split_flags 'byk --' byk --
run split_alias_leaf 'byk hello ' byk hello ''
run split_group_children 'byk web ' byk web ''
run scope_value_prefix 'byk --scope de' byk --scope de
run scope_value_empty 'byk --scope ' byk --scope ''
run scope_path_prefix 'byk --scope ./de' byk --scope ./de
run scope_keys 'byk --scope demo ' byk --scope demo ''
"""


def run_cases(runner, tmp_path):
    if shutil.which("bash") is None:
        pytest.skip("bash not installed")

    (tmp_path / "demo.byk.json").write_text(
        '{"build":"echo b","web":{"deploy":"echo x"}}', encoding="utf-8"
    )
    script = tmp_path / "check.sh"
    script.write_text(
        SCRIPT.replace("__HOME__", str(runner.home)).replace("__CWD__", str(tmp_path)),
        encoding="utf-8",
    )

    env = {
        **os.environ,
        "HOME": str(runner.home),
        "PATH": f"{runner.binary.parent}{os.pathsep}{os.environ.get('PATH', '')}",
    }
    result = subprocess.run(
        ["bash", "--noprofile", "--norc", str(script)],
        capture_output=True,
        text=True,
        env=env,
        cwd=str(tmp_path),
        timeout=120,
    )
    assert result.returncode == 0, result.stderr
    return dict(line.split("=", 1) for line in result.stdout.splitlines() if "=" in line)


def test_bash_completion_shapes(runner, tmp_path):
    cases = run_cases(runner, tmp_path)

    assert cases["split_builtin"] == "auto en zh"
    assert cases["split_flags"] == "--version --help --scope --only-resolve --list"
    # 别名只补第一个词：结尾空词位置没有候选
    assert cases["split_alias_leaf"] == ""
    # 合并空间空格寻址：组名后补子层 key
    assert cases["split_group_children"] == "deploy"
    # `--scope` 取值位只补已注册的 tap；显式 `./` 才补当前目录路径
    assert cases["scope_value_prefix"] == "demo"
    assert cases["scope_value_empty"] == "demo"
    assert cases["scope_path_prefix"] == "./demo.byk.json"
    assert cases["scope_keys"] == "build web"
