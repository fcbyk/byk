"""zsh 补全：在伪终端里真的按 Tab，看屏幕上出现了什么。

`_byk` 给不出候选时，zsh 会接着用 `_files` 兜底——`byk sprout <TAB>` 因此冒出一屏
当前目录的文件名。这一层只有真跑 zsh 才看得见，所以整个文件走 pty。
"""

import os
import pty
import re
import select
import shutil
import time

import pytest

ANSI = re.compile(r"\x1b\[[0-9;?]*[a-zA-Z]")


def tab(runner, tmp_path, line: str, expect: str = "", tries: int = 6) -> str:
    """喂一条命令行再按 Tab，返回这之后的屏幕文本；`expect` 出现就提前停。"""
    if shutil.which("zsh") is None:
        pytest.skip("zsh not installed")

    env = {
        **os.environ,
        "HOME": str(runner.home),
        "PATH": f"{runner.binary.parent}{os.pathsep}{os.environ.get('PATH', '')}",
        "TERM": "dumb",
        "PS1": "PROMPT> ",
    }

    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(runner.workdir)
        os.execvpe("zsh", ["zsh", "-f", "-i"], env)

    screen = b""

    def drain(seconds: float) -> None:
        nonlocal screen
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([fd], [], [], 0.05)
            if not ready:
                continue
            try:
                chunk = os.read(fd, 65536)
            except OSError:
                return
            if not chunk:
                return
            screen += chunk

    def text() -> str:
        plain = ANSI.sub("", screen.decode("utf-8", "replace"))
        return plain.replace("\r", "\n")

    try:
        drain(0.5)
        os.write(fd, b"source <(byk -c completion zsh)\r")
        drain(1.0)
        screen = b""
        os.write(fd, line.encode())
        drain(0.3)
        # compinit 第一次按 Tab 要建缓存，慢一点；出现期望串就停
        for _ in range(tries):
            os.write(fd, b"\t")
            drain(0.5)
            if expect and expect in text():
                break
        return text()
    finally:
        os.write(fd, b"\x03")
        drain(0.2)
        os.write(fd, b"exit\r")
        drain(0.2)
        os.close(fd)
        os.waitpid(pid, 0)


def test_empty_candidates_stop_instead_of_completing_files(runner, tmp_path):
    # `sprout ${args}`：目标没有补全函数，zsh 无从可补，不该退回补本目录的文件
    runner.prepare_alias_json("tools", {"sprout": {"--cmd": "sprout ${args}"}})
    (runner.workdir / "aaa.txt").write_text("x", encoding="utf-8")

    screen = tab(runner, tmp_path, "byk sprout ")

    assert "aaa.txt" not in screen


def test_a_leaf_without_passthrough_has_nothing_to_offer(runner, tmp_path):
    runner.prepare_alias_json("tools", {"plain": "echo hi"})
    (runner.workdir / "aaa.txt").write_text("x", encoding="utf-8")

    screen = tab(runner, tmp_path, "byk plain ")

    assert "aaa.txt" not in screen


def test_top_level_still_offers_aliases(runner, tmp_path):
    runner.prepare_alias_json("tools", {"sprout": {"--cmd": "sprout ${args}"}})

    screen = tab(runner, tmp_path, "byk ", expect="sprout")

    assert "sprout" in screen
