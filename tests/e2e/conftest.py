import json
import os
import pty
import select
import signal
import subprocess
import threading
import time
from pathlib import Path
from tempfile import TemporaryDirectory

import pytest

PROJECT_ROOT = Path(__file__).resolve().parents[2]


def _base_env(home: Path) -> dict[str, str]:
    """隔离 HOME 与 locale：断言不随宿主机语言变化，auto 的测试自己覆盖 LANG。"""
    env = {**os.environ, "HOME": str(home)}
    for key in ("LC_ALL", "LC_MESSAGES", "LANG"):
        env.pop(key, None)
    env["LANG"] = "en_US.UTF-8"
    return env


class BykRunner:
    """封装 byk 二进制执行，统一管理 HOME 隔离和输出捕获"""

    def __init__(self, binary: Path, home: str):
        self.binary = binary
        self.home = Path(home)
        self.byk_dir = self.home / ".byk"
        # 别名只扫当前目录：给每个 runner 一个独立工作目录，默认在那里运行
        self.workdir = self.home / "work"
        self.workdir.mkdir(parents=True, exist_ok=True)

    def run(
        self,
        *args: str,
        input: str | None = None,
        cwd: str | None = None,
        tty_stderr: bool = False,
        env: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """执行 byk 命令，HOME 指向隔离的临时目录

        input: 经 stdin 喂入的内容（如首次创建 venv 的确认）。
                为 None 时 stdin 指向 DEVNULL，避免子进程继承终端
                导致交互提示卡住测试。
        cwd:    子进程工作目录（默认继承 pytest 的 cwd）。
                测试 `alias` 域的文件「缺省根 = 工作目录」时须传隔离目录，
                避免污染项目根。
        tty_stderr: 把 stderr 接到伪终端，模拟「有人坐在终端前」。
                byk 的提示行只在 stderr 是终端时打印，验证它必须给个 tty；
                此时 stdout 仍是管道，正好用来确认提示没有污染数据流。
        env:    覆盖子进程环境变量（如用假的 curl 控制 PATH）。
        """
        process_env = _base_env(self.home)
        if env:
            process_env.update(env)
        argv = [str(self.binary), *args]
        if cwd is None:
            cwd = str(self.workdir)
        if tty_stderr:
            return self._run_with_tty(argv, input=input, cwd=cwd, env=process_env)
        return subprocess.run(
            argv,
            capture_output=True,
            text=True,
            input=input,
            stdin=None if input is not None else subprocess.DEVNULL,
            env=process_env,
            cwd=cwd,
            timeout=120,
        )

    def _run_with_tty(
        self,
        argv: list[str],
        *,
        input: str | None,
        cwd: str | None,
        env: dict[str, str],
    ) -> subprocess.CompletedProcess[str]:
        """stderr 走伪终端，stdin / stdout 维持管道。

        master 端必须一直读到 EOF，否则子进程写满 pts 缓冲会卡住；但也不能
        「先读完 master 再收 stdout」——两侧都可能写满。所以 communicate 放线程里跑。
        """
        master, slave = pty.openpty()
        proc = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE if input is not None else subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=slave,
            text=True,
            env=env,
            cwd=cwd,
        )
        os.close(slave)

        collected: dict[str, tuple[str, str]] = {}

        def drain_stdout() -> None:
            collected["out"] = proc.communicate(input=input, timeout=120)

        worker = threading.Thread(target=drain_stdout)
        worker.start()

        chunks: list[bytes] = []
        while True:
            try:
                data = os.read(master, 4096)
            except OSError:  # 对端关闭，Linux 上是 EIO
                break
            if not data:
                break
            chunks.append(data)
        os.close(master)
        worker.join()

        stdout, _ = collected["out"]
        stderr = b"".join(chunks).decode("utf-8", "replace").replace("\r\n", "\n")
        return subprocess.CompletedProcess(argv, proc.returncode, stdout, stderr)

    def run_in_terminal(
        self,
        *args: str,
        keys: bytes,
        wait_for: bytes = b"Type",
        cwd: str | None = None,
        env: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """stdin / stdout / stderr 全部接到伪终端，模拟真实终端里敲键。

        必须等提示出现后再送按键：提示出现前终端仍是 cooked 模式，
        退格会被内核按字节处理，测不到行编辑器的行为。
        """
        process_env = _base_env(self.home)
        process_env["TERM"] = "xterm-256color"
        if cwd is None:
            cwd = str(self.workdir)
        if env:
            process_env.update(env)
        argv = [str(self.binary), *args]

        pid, fd = pty.fork()
        if pid == 0:
            if cwd:
                os.chdir(cwd)
            os.execve(str(self.binary), argv, process_env)

        chunks: list[bytes] = []

        def read_once(timeout: float) -> bool:
            ready, _, _ = select.select([fd], [], [], timeout)
            if not ready:
                return False
            try:
                data = os.read(fd, 4096)
            except OSError:
                return False
            if not data:
                return False
            chunks.append(data)
            return True

        def wait_prompt() -> None:
            deadline = time.monotonic() + 10
            while wait_for not in b"".join(chunks):
                if time.monotonic() > deadline:
                    os.kill(pid, signal.SIGKILL)
                    return
                read_once(0.1)

        wait_prompt()
        os.write(fd, keys)
        while True:
            if not read_once(10):
                os.kill(pid, signal.SIGKILL)
                break
        os.close(fd)
        _, status = os.waitpid(pid, 0)

        output = b"".join(chunks).decode("utf-8", "replace").replace("\r\n", "\n")
        return subprocess.CompletedProcess(
            argv, os.waitstatus_to_exitcode(status), "", output
        )

    def prepare_alias_file(self, stem: str, content: str) -> Path:
        """在当前工作目录中创建别名 JSON 文件"""
        self.workdir.mkdir(parents=True, exist_ok=True)
        path = self.workdir / f"{stem}.byk.json"
        path.write_text(content, encoding="utf-8")
        return path

    def prepare_alias_json(self, stem: str, data: dict) -> Path:
        """以 Python dict 写别名文件，免去手写 JSON 转义"""
        return self.prepare_alias_file(stem, json.dumps(data, ensure_ascii=False))

    def set_config(self, document: dict) -> Path:
        """写入 ~/.byk/cli/byk.config.json（域、网络通道等设置）"""
        path = self.byk_dir / "cli" / "byk.config.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(document, ensure_ascii=False), encoding="utf-8")
        return path


@pytest.fixture(scope="session")
def byk_binary() -> Path:
    """编译 byk 二进制，整个 session 只编译一次"""
    result = subprocess.run(
        ["cargo", "build"],
        cwd=str(PROJECT_ROOT),
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        pytest.fail(
            f"cargo build 失败:\nSTDOUT:\n{result.stdout}\nSTDERR:\n{result.stderr}"
        )

    binary = PROJECT_ROOT / "target" / "debug" / "byk"
    if not binary.exists():
        pytest.fail(f"编译产物不存在: {binary}")

    return binary


@pytest.fixture
def runner(byk_binary: Path):
    """隔离环境的 byk runner，每个测试独立"""
    with TemporaryDirectory(prefix="byk_e2e_") as tmp:
        yield BykRunner(byk_binary, tmp)
