"""E2E —— 目录级自包含哈希锁：.byk-lock 的生成、更新、删除、校验与执行拦截"""

import json
import re


def lock_file(runner):
    return runner.byk_dir / "alias" / ".byk-lock"


def read_config(runner):
    path = runner.byk_dir / "cli" / "byk.config.json"
    if not path.exists():
        return {}
    return json.loads(path.read_text(encoding="utf-8"))


def enable_lock(runner):
    r = runner.run("cli.hash.lock")
    assert r.returncode == 0, r.stderr
    return r


def hash_line(runner, tmp_path):
    result = runner.run("-h", cwd=str(tmp_path))
    assert result.returncode == 0, result.stderr
    lines = [line for line in result.stdout.splitlines() if line.startswith("Hash: ")]
    assert len(lines) == 1, result.stdout
    return lines[0]


def test_lock_creates_directory_lock_file_without_config_state(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})

    r = enable_lock(runner)
    assert "Lock created:" in r.stderr
    lock = lock_file(runner)
    assert lock.exists()
    assert "lock" not in read_config(runner)

    data = json.loads(lock.read_text(encoding="utf-8"))
    assert data["version"] == 3
    assert re.fullmatch(r"[0-9a-f]{64}", data["total"])
    assert "ops.byk.json" in data["files"]
    assert "work" not in data["files"]
    assert "run.byk.json" not in data["files"]

    line = hash_line(runner, tmp_path)
    assert re.fullmatch(r"Hash: locked [0-9a-f]{20} \(\d{6}-\d{4}\)", line), line
    r = runner.run("cli.hash.status")
    assert r.returncode == 0, r.stderr
    assert r.stdout.strip() == line

    r = runner.run("cli.hash.lock")
    assert r.returncode == 1
    assert "Lock file already exists" in r.stderr
    assert "cli.hash.update" in r.stderr
    assert "cli.hash.remove" in r.stderr


def test_lock_refuses_directory_without_alias_files(runner, tmp_path):
    alias_dir = runner.byk_dir / "alias"
    alias_dir.mkdir(parents=True, exist_ok=True)
    (alias_dir / "notes.txt").write_text("hi", encoding="utf-8")

    r = runner.run("cli.hash.lock")
    assert r.returncode == 1
    assert "No alias files to lock" in r.stderr
    assert not lock_file(runner).exists()
    assert "Hash: unlocked" in hash_line(runner, tmp_path)


def test_lock_refuses_existing_invalid_lock_file_and_update_repairs(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    lock_file(runner).write_text("{not json", encoding="utf-8")

    r = runner.run("cli.hash.lock")
    assert r.returncode == 1
    assert "Lock file already exists" in r.stderr
    assert "Hash: verification failed" in hash_line(runner, tmp_path)

    r = runner.run("cli.hash.update")
    assert r.returncode == 1
    assert "without confirmation; pass true for yes" in r.stderr
    assert lock_file(runner).read_text(encoding="utf-8") == "{not json"

    r = runner.run("cli.hash.update", "yes=true")
    assert r.returncode == 0, r.stderr
    assert "Lock updated:" in r.stderr
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout


def test_verify_detects_modified_added_deleted_and_does_not_update(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.prepare_alias_json("old", {"old": "echo old"})
    enable_lock(runner)
    lock_before = lock_file(runner).read_bytes()

    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")
    (runner.byk_dir / "alias" / "new.byk.json").write_text("{}", encoding="utf-8")
    (runner.byk_dir / "alias" / "old.byk.json").unlink()

    r = runner.run("cli.hash.verify")
    assert r.returncode == 1
    assert "Integrity verification failed!" in r.stdout
    assert "Modified:\n  - ops.byk.json" in r.stdout
    assert "Deleted:\n  - old.byk.json" in r.stdout
    assert "Added:\n  - new.byk.json" in r.stdout
    assert "Expected total: " in r.stdout
    assert "Current total: " in r.stdout
    assert "cli.hash.update" in r.stdout
    assert "cli.hash.remove" in r.stdout
    assert lock_file(runner).read_bytes() == lock_before

    line = hash_line(runner, tmp_path)
    assert re.fullmatch(r"Hash: locked [0-9a-f]{20} \(conflict\)", line), line


def test_verify_matching_lock_prints_full_details(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout
    assert re.search(r"Hash: [0-9a-f]{64}\n", r.stdout)
    assert re.search(r"Time: \d{6}-\d{4}\n", r.stdout)
    assert "Lock file: " in r.stdout
    assert ".byk-lock" in r.stdout
    assert "matches byk.config.json" not in r.stdout
    assert "ops.byk.json" in r.stdout

    r = runner.run("cli.hash.verify", "-y")
    assert r.returncode == 1
    assert "takes no arguments" in r.stderr


def test_strict_lock_validation_rejects_bad_structure(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    original = lock_file(runner).read_text(encoding="utf-8")
    base = json.loads(original)
    valid_hash = base["files"]["ops.byk.json"]

    cases = [
        (
            lambda data: data.update({"extra": True}),
            "invalid lock file JSON",
        ),
        (
            lambda data: data.update({"version": 2}),
            "unsupported lock version: 2",
        ),
        (
            lambda data: data.update({"files": {}, "total": "0" * 64}),
            "lock file records no alias files",
        ),
        (
            lambda data: data.update(
                {"files": {"bad.txt": valid_hash}, "total": "0" * 64}
            ),
            "invalid alias file name",
        ),
        (
            lambda data: data.update(
                {"files": {"ops.byk.json": "zzz"}, "total": "0" * 64}
            ),
            "invalid hash",
        ),
        (
            lambda data: data.update({"total": "0" * 64}),
            "total hash does not match",
        ),
    ]
    for mutate, expected in cases:
        data = json.loads(original)
        mutate(data)
        lock_file(runner).write_text(json.dumps(data), encoding="utf-8")
        r = runner.run("cli.hash.verify")
        assert r.returncode == 1, r.stdout
        assert "Lock file verification failed:" in r.stdout
        assert expected in r.stdout, r.stdout
        assert "Modified:" not in r.stdout
        assert "Hash: verification failed" in hash_line(runner, tmp_path)

    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: the lock file could not be verified." in r.stderr
    assert "It may be invalid or changed by another program." in r.stderr

    r = runner.run("cli.hash.update", "yes=true")
    assert r.returncode == 0, r.stderr
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout


def test_hash_help_and_completion(runner, tmp_path):
    r = runner.run("cli.hash.help")
    assert r.returncode == 0, r.stderr
    assert "hash.lock()" in r.stdout
    assert "hash.update(yes: boolean = false)" in r.stdout
    assert "hash.remove(yes: boolean = false)" in r.stdout
    assert "hash.verify()" in r.stdout
    assert "hash.unlock" not in r.stdout
    for verb in ("lock", "update", "remove", "verify", "status"):
        assert verb in r.stdout

    r = runner.run("cli.hash.status")
    assert r.returncode == 0, r.stderr
    assert "Hash: unlocked" in r.stdout
    assert "lock" not in read_config(runner)

    r = runner.run("cli.hash.lock", "-h")
    assert r.returncode == 1
    assert 'cli.hash.lock takes no arguments, got "-h"' in r.stderr

    r = runner.run("cli.hash.nope", "-h")
    assert r.returncode == 1
    assert "Unknown property: nope (on cli.hash)" in r.stderr

    r = runner.run("cli.completion.candidates", "cli.hash.")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "cli.hash.help",
        "cli.hash.lock",
        "cli.hash.remove",
        "cli.hash.status",
        "cli.hash.update",
        "cli.hash.verify",
    ]

    r = runner.run(
        "cli.completion.candidates", "--with-descriptions", "cli.hash.lo"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "cli.hash.lock\tCreate the hash lock file for the alias domain (global alias directory)"
    ]

    r = runner.run("cli.completion.candidates", "cli.hash.update", "t")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["true"]


def test_global_alias_route_blocks_before_resolution_but_help_and_version_work(
    runner, tmp_path
):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.prepare_alias_json("other", {"x": "echo x"})
    (tmp_path / "run.byk.json").write_text(
        json.dumps({"local": "echo work-local"}), encoding="utf-8"
    )
    enable_lock(runner)
    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")

    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr
    assert "may have been modified or tampered with by another program" in r.stderr
    assert "Run `byk cli.hash.verify` for details." in r.stderr
    assert "byk cli.hash.update" in r.stderr
    assert "byk cli.hash.remove" in r.stderr
    assert "rebuild" not in r.stderr and "unlock" not in r.stderr
    assert "Modified:\n" not in r.stderr

    # 未知别名同样先被拦截。
    r = runner.run("nope", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr
    assert "Alias not found" not in r.stderr

    # 分组帮助仍走执行入口，一并拦截。
    r = runner.run("build", "-h", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr

    # cli.alias.run 也是执行入口，且做目录级全局检查：
    # 未改动的 other 与 work 目录的别名同样被拦。
    r = runner.run("cli.alias.run", "alias@other", "x", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr
    r = runner.run("cli.alias.run", "work@run", "local", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (1 modified)." in r.stderr

    # 主帮助页和版本不拦截；帮助页显示冲突状态行。
    r = runner.run("-h", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "Usage:" in r.stdout
    assert re.search(r"Hash: locked [0-9a-f]{20} \(conflict\)", r.stdout)
    r = runner.run(cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "Usage:" in r.stdout
    assert re.search(r"Hash: locked [0-9a-f]{20} \(conflict\)", r.stdout)
    for flag in ("-V", "--version"):
        r = runner.run(flag, cwd=str(tmp_path))
        assert r.returncode == 0, r.stderr
        assert "byk" in r.stdout
        assert "Hash:" not in r.stdout

    # 对象模式不拦截，可查看与修复。
    r = runner.run("cli.hash.status")
    assert r.returncode == 0, r.stderr
    assert "(conflict)" in r.stdout
    r = runner.run("cli.hash.verify")
    assert r.returncode == 1
    assert "Modified:\n  - ops.byk.json" in r.stdout
    r = runner.run("alias.list", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "x" in r.stdout
    assert "local" in r.stdout
    r = runner.run("alias.check", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr

    r = runner.run("cli.hash.update", "yes=true")
    assert r.returncode == 0, r.stderr
    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "changed" in r.stdout
    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout


def test_lock_does_not_exclude_work_from_merged_space(runner, tmp_path):
    (tmp_path / "run.byk.json").write_text(
        json.dumps({"local": "echo work-local"}), encoding="utf-8"
    )
    runner.prepare_alias_json("other", {"global": "echo alias-global"})

    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout

    enable_lock(runner)

    r = runner.run("global", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alias-global" in r.stdout
    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout
    r = runner.run("alias.run", "work@run", "local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout

    help_page = runner.run("-h", cwd=str(tmp_path))
    assert help_page.returncode == 0, help_page.stderr
    assert "global" in help_page.stdout
    assert "local" in help_page.stdout
    assert "Hash: locked " in help_page.stdout

    aliases = runner.run("alias.list", cwd=str(tmp_path))
    assert aliases.returncode == 0, aliases.stderr
    assert "global" in aliases.stdout
    assert "local" in aliases.stdout

    completion = runner.run("cli.completion.candidates", "", cwd=str(tmp_path))
    assert completion.returncode == 0, completion.stderr
    lines = completion.stdout.splitlines()
    assert "global" in lines
    assert "local" in lines


def test_work_directory_lock_file_is_ignored(runner, tmp_path):
    (tmp_path / "run.byk.json").write_text(
        json.dumps({"local": "echo work-local"}), encoding="utf-8"
    )
    (tmp_path / ".byk-lock").write_text("{not json", encoding="utf-8")
    runner.prepare_alias_json("ops", {"build": "echo hi"})

    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout
    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "hi" in r.stdout
    assert "Hash: unlocked" in hash_line(runner, tmp_path)
    r = runner.run("cli.hash.status")
    assert r.returncode == 0, r.stderr
    assert "Hash: unlocked" in r.stdout
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout
    assert r.stdout == "Hash: unlocked\n"


def test_non_work_private_alias_semantics_are_preserved(runner, tmp_path):
    runner.prepare_alias_json(
        "priv",
        {"secret": {"--cmd": "echo secret", "--private": True}, "public": "echo public"},
    )
    enable_lock(runner)

    r = runner.run("secret", cwd=str(tmp_path))
    assert r.returncode == 1
    r = runner.run("public", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    r = runner.run("alias.run", "alias@priv", "secret", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "secret" in r.stdout


def test_update_and_remove_confirmation(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})

    r = enable_lock(runner)
    assert "Lock created:" in r.stderr

    r = runner.run("cli.hash.update")
    assert r.returncode == 1
    assert "without confirmation; pass true for yes" in r.stderr
    assert lock_file(runner).exists()

    ansi = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
    r = runner.run_in_terminal("cli.hash.update", keys=b"no\r")
    assert r.returncode == 0
    text = ansi.sub("", r.stderr)
    assert "Rebuild the lock file from the current files?" in text
    assert "Type update:" in text
    assert "Confirmation does not match. Cancelled." in text
    assert lock_file(runner).exists()

    r = runner.run_in_terminal("cli.hash.update", keys=b"update\r")
    assert r.returncode == 0
    assert "Lock updated:" in ansi.sub("", r.stderr)
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout

    r = runner.run("cli.hash.remove")
    assert r.returncode == 1
    assert "without confirmation; pass true for yes" in r.stderr
    assert lock_file(runner).exists()

    r = runner.run_in_terminal("cli.hash.remove", keys=b"remove\r")
    assert r.returncode == 0
    text = ansi.sub("", r.stderr)
    assert "Remove the lock file?" in text
    assert "Type remove:" in text
    assert "Removed" in text
    assert not lock_file(runner).exists()

    r = runner.run("cli.hash.remove", "yes=true")
    assert r.returncode == 0, r.stderr
    assert "No lock file to remove" in r.stderr


def test_update_refuses_empty_directory_after_all_aliases_deleted(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    (runner.byk_dir / "alias" / "ops.byk.json").unlink()

    r = runner.run("cli.hash.verify")
    assert r.returncode == 1
    assert "Deleted:\n  - ops.byk.json" in r.stdout

    r = runner.run("cli.hash.update", "yes=true")
    assert r.returncode == 1
    assert "No alias files to lock" in r.stderr
    assert "cli.hash.remove" in r.stderr
    assert lock_file(runner).exists()

    r = runner.run("cli.hash.remove", "yes=true")
    assert r.returncode == 0, r.stderr
    assert not lock_file(runner).exists()
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout
    assert "Hash: unlocked" in r.stdout


def test_legacy_config_lock_and_old_lock_file_are_ignored(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.set_config({"lock": "0" * 64})
    old = runner.byk_dir / "cli" / "byk.lock.json"
    old.parent.mkdir(parents=True, exist_ok=True)
    old.write_text("{bad", encoding="utf-8")

    assert "Hash: unlocked" in hash_line(runner, tmp_path)
    r = runner.run("cli.hash.verify")
    assert r.returncode == 0, r.stdout
    assert "Hash: unlocked" in r.stdout
    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "hi" in r.stdout
