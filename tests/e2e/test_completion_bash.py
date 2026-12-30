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
eval "$(byk cli.completion.script bash)"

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
run split_key 'byk alias.file work@' byk alias.file work @ ''
run split_key_no_empty 'byk alias.file work@' byk alias.file work @
run split_file_tokens 'byk alias.file ' byk alias.file ''
run split_verbs 'byk alias.file work@demo ' byk alias.file work @ demo ''
run split_verb_prefix 'byk alias.file work@demo se' byk alias.file work @ demo se
run split_set_keys 'byk alias.file work@demo set ' byk alias.file work @ demo set ''
run split_enum 'byk cli.lang ' byk cli.lang ''
run split_flags 'byk --' byk --
run split_alias_leaf 'byk hello ' byk hello ''
run split_group_children 'byk web ' byk web ''
run split_domain_token 'byk alias.file work' byk alias.file work
run split_scope_keys 'byk alias.run demo ' byk alias.run demo ''

# Linux / macOS：@ 不切词
COMP_WORDBREAKS=${COMP_WORDBREAKS//@/}
run intact_key 'byk alias.file work@' byk alias.file 'work@'
run intact_scope_keys 'byk alias.run demo ' byk alias.run demo ''
run intact_verbs 'byk alias.file work@demo ' byk alias.file 'work@demo' ''
run intact_set_keys 'byk alias.file work@demo set ' byk alias.file 'work@demo' set ''
run intact_group_children 'byk web ' byk 'web' ''
run intact_domain_token 'byk alias.file work' byk alias.file 'work'
"""

VERBS = "init destroy clear set remove json path rename clone merge link"


def run_cases(runner, tmp_path):
    if shutil.which("bash") is None:
        pytest.skip("bash not installed")

    content = '{"build":"echo b","web":{"deploy":"echo x"}}'
    (tmp_path / "demo.byk.json").write_text(content, encoding="utf-8")
    runner.prepare_alias_file("demo", content)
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
    assert cases["split_file_tokens"] == "work@ alias@"
    assert cases["split_verbs"] == VERBS
    assert cases["split_verb_prefix"] == "set"
    assert cases["split_set_keys"] == "build web web.deploy"
    assert cases["split_enum"] == "zh en auto code="
    assert cases["split_flags"] == "--version --help"
    # 别名只补第一个词：结尾空词位置没有候选
    assert cases["split_alias_leaf"] == ""
    # 合并空间空格寻址：组名后补子层 key
    assert cases["split_group_children"] == "deploy"
    # `alias.file` 的域值补到 @ 为止，文件 key 留给下一次 TAB
    assert cases["split_domain_token"] == "work@"
    # `alias.run` 第一参数现在是文件路径，之后补该文件的 key
    assert cases["split_scope_keys"] == "build web"


def test_intact_shapes_still_work(runner, tmp_path):
    cases = run_cases(runner, tmp_path)

    assert cases["intact_key"] == "work@demo"
    assert cases["intact_scope_keys"] == "build web"
    assert cases["intact_verbs"] == VERBS
    assert cases["intact_set_keys"] == "build web web.deploy"
    assert cases["intact_group_children"] == "deploy"
    assert cases["intact_domain_token"] == "work@"