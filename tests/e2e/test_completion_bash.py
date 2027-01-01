"""bash 补全脚本的活性验证：在 bash 里加载脚本，直接喂 COMP_WORDS / COMP_CWORD。

Git Bash 的 COMP_WORDBREAKS 含 @，`work@demo` 会被拆成 work / @ / demo，
而且 readline 只从最后一个 @ 开始替换——所以 COMPREPLY 里要摘掉重复的前缀。
Linux / macOS 上 @ 不是分隔符，整词进整词出。
"""

import os
import shutil
import subprocess

import pytest

SCRIPT = """set -u
export HOME='__HOME__'
cd '__CWD__'
eval "$(byk .completion bash)"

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

# Git Bash：@ 也是词分隔符
[[ $COMP_WORDBREAKS == *@* ]] || COMP_WORDBREAKS+="@"
run split_key 'byk work@' byk work @ ''
run split_key_no_empty 'byk work@' byk work @
run split_methods 'byk alias@ops.' byk alias @ ops.
run split_method_prefix 'byk alias@ops.se' byk alias @ ops.se
run split_method_keys 'byk work@demo.set ' byk work @ demo.set ''
run split_builtin 'byk .config ' byk .config ''
run split_dot 'byk .co' byk .co
run split_flags 'byk --' byk --
run split_alias_leaf 'byk hello ' byk hello ''
run split_group_children 'byk web ' byk web ''
run split_no_domain 'byk work' byk work
run split_address_keys 'byk work@demo ' byk work @ demo ''

# Linux / macOS：@ 不切词
COMP_WORDBREAKS=${COMP_WORDBREAKS//@/}
run intact_key 'byk work@' byk 'work@'
run intact_address_keys 'byk work@demo ' byk 'work@demo' ''
run intact_methods 'byk alias@ops.' byk 'alias@ops.'
run intact_method_keys 'byk work@demo.set ' byk 'work@demo.set' ''
run intact_group_children 'byk web ' byk 'web' ''
run intact_no_domain 'byk work' byk 'work'
"""

METHODS = (
    "@ops.init @ops.destroy @ops.clear @ops.set @ops.remove @ops.json "
    "@ops.path @ops.rename @ops.clone @ops.merge @ops.link @ops.trust @ops.untrust @ops.help"
)

INTACT_METHODS = (
    "alias@ops.init alias@ops.destroy alias@ops.clear alias@ops.set alias@ops.remove "
    "alias@ops.json alias@ops.path alias@ops.rename alias@ops.clone alias@ops.merge "
    "alias@ops.link alias@ops.trust alias@ops.untrust alias@ops.help"
)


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


def test_git_bash_shapes_are_rejoined_and_stripped(runner, tmp_path):
    cases = run_cases(runner, tmp_path)

    # readline 从 @ 开始替换，候选里的 `work` / `s` 前缀要摘掉
    assert cases["split_key"] == "@demo"
    assert cases["split_key_no_empty"] == "@demo"
    assert cases["split_methods"] == METHODS
    assert cases["split_method_prefix"] == "@ops.set"
    assert cases["split_method_keys"] == "build web web.deploy"
    assert cases["split_builtin"] == "list get set unset edit"
    assert cases["split_dot"] == ".config .completion"
    assert cases["split_flags"] == "--version --help"
    # 别名只补第一个词：结尾空词位置没有候选
    assert cases["split_alias_leaf"] == ""
    # 合并空间空格寻址：组名后补子层 key
    assert cases["split_group_children"] == "deploy"
    # 没敲 @ 不补域：`byk work` 不冒出 `work@`
    assert cases["split_no_domain"] == ""
    assert cases["split_address_keys"] == "build web"


def test_intact_shapes_still_work(runner, tmp_path):
    cases = run_cases(runner, tmp_path)

    assert cases["intact_key"] == "work@demo"
    assert cases["intact_address_keys"] == "build web"
    assert cases["intact_methods"] == INTACT_METHODS
    assert cases["intact_method_keys"] == "build web web.deploy"
    assert cases["intact_group_children"] == "deploy"
    assert cases["intact_no_domain"] == ""