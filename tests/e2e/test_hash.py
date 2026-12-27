"""E2E —— 别名文件完整性哈希锁：开锁、关锁、重建、verify 与 -h Hash 行"""

import hashlib
import json
import re


def config_file(runner):
    return runner.byk_dir / "cli" / "byk.config.json"


def lock_file(runner):
    return runner.byk_dir / "cli" / "byk.lock.json"


def read_config(runner):
    path = config_file(runner)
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


def test_lock_creates_lock_file_and_unlock_keeps_it(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})

    enable_lock(runner)
    lock = lock_file(runner)
    assert lock.exists()
    raw = lock.read_bytes()
    config = read_config(runner)
    assert config["lock"] == hashlib.sha256(raw).hexdigest()

    data = json.loads(raw)
    assert data["version"] == 1
    assert re.fullmatch(r"[0-9a-f]{64}", data["total"])
    assert "ops.byk.json" in data["domains"]["alias"]
    assert "work" not in data["domains"]

    line = hash_line(runner, tmp_path)
    assert re.fullmatch(r"Hash: locked [0-9a-f]{20} \(\d{6}-\d{4}\)", line), line

    r = runner.run("cli.hash.unlock", "yes=true")
    assert r.returncode == 0, r.stderr
    assert lock.exists()
    assert "lock" not in read_config(runner)
    assert "Hash: unlocked" in hash_line(runner, tmp_path)

    r = runner.run("cli.hash.lock")
    assert r.returncode == 0, r.stderr
    assert "lock" in read_config(runner)


def test_lock_when_enabled_does_not_resign_tampered_lock(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    original = read_config(runner)["lock"]
    lock_file(runner).write_text("{bad", encoding="utf-8")

    r = runner.run("cli.hash.lock")
    assert r.returncode == 0, r.stderr
    assert "already enabled" in r.stderr
    assert read_config(runner)["lock"] == original
    assert "Hash: verification failed" in hash_line(runner, tmp_path)


def test_verify_detects_modified_added_deleted_and_does_not_update(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.prepare_alias_json("old", {"old": "echo old"})
    enable_lock(runner)
    lock_before = lock_file(runner).read_bytes()

    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")
    (runner.byk_dir / "alias" / "new.byk.json").write_text("{}", encoding="utf-8")
    (runner.byk_dir / "alias" / "old.byk.json").unlink()

    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Integrity verification failed!" in r.stdout
    assert "Modified:\n  - alias: ops.byk.json" in r.stdout
    assert "Deleted:\n  - alias: old.byk.json" in r.stdout
    assert "Added:\n  - alias: new.byk.json" in r.stdout
    assert "Execution aborted." not in r.stdout
    assert "Expected total: " in r.stdout
    assert "Current total: " in r.stdout
    assert lock_file(runner).read_bytes() == lock_before

    line = hash_line(runner, tmp_path)
    assert re.fullmatch(r"Hash: locked [0-9a-f]{20} \(conflict\)", line), line


def test_verify_detects_domain_config_change(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    config = read_config(runner)
    config["net"] = {"github": "ghproxy"}
    config_file(runner).write_text(json.dumps(config), encoding="utf-8")
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout

    config = read_config(runner)
    config["domains"] = {"alias": {"path": str(runner.byk_dir / "alias")}}
    config_file(runner).write_text(json.dumps(config), encoding="utf-8")
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Config:\n  - domains" in r.stdout


def test_lock_file_tamper_and_invalid_json(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    lock_file(runner).write_text("{not json", encoding="utf-8")
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Lock file verification failed:" in r.stdout
    assert "does not match" in r.stdout
    assert "Modified:" not in r.stdout
    assert "Hash: verification failed" in hash_line(runner, tmp_path)

    r = runner.run("cli.hash.lock", "mode=rebuild", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "without confirmation" in r.stderr
    assert lock_file(runner).read_text(encoding="utf-8") == "{not json"

    r = runner.run("cli.hash.lock", "mode=rebuild", "yes=true", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout


def test_verify_matching_lock_prints_full_details(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout
    assert re.search(r"Hash: [0-9a-f]{64}\n", r.stdout)
    assert re.search(r"Time: \d{6}-\d{4}\n", r.stdout)
    assert "(matches byk.config.json)" in r.stdout
    assert "Config: " in r.stdout
    assert "ops.byk.json" in r.stdout

    # `-y` 只属于 lock / unlock；verify 不接受。
    r = runner.run("cli.hash.verify", "-y", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "takes no arguments" in r.stderr


def test_lock_new_and_unlock_remove_rules(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})

    # 没有锁文件时 `--new` 直接建一份并开锁，不需要确认。
    r = runner.run("cli.hash.lock", "mode=rebuild", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert lock_file(runner).exists()
    assert "lock" in read_config(runner)

    # 已开锁时 `--new` 重建基线，仍然保持开锁。
    r = runner.run("cli.hash.lock", "mode=rebuild", "yes=true", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr

    # 已开锁时可直接 `unlock --rm` 关锁并删文件。
    r = runner.run("cli.hash.unlock", "mode=remove", "yes=true")
    assert r.returncode == 0, r.stderr
    assert "lock" not in read_config(runner)
    assert not lock_file(runner).exists()

    # `--rm` 是 `--remove` 的别名；没有文件时只是提示，不算错误。
    r = runner.run("cli.hash.unlock", "mode=remove", "yes=true")
    assert r.returncode == 0, r.stderr
    assert "No lock file to remove" in r.stderr


def test_lock_refuses_existing_invalid_lock_file(runner, tmp_path):
    lock = lock_file(runner)
    lock.parent.mkdir(parents=True, exist_ok=True)
    lock.write_text("{bad", encoding="utf-8")

    r = runner.run("cli.hash.lock")
    assert r.returncode == 1
    assert "Invalid lock file" in r.stderr
    assert "cli.hash.lock rebuild" in r.stderr
    assert "lock" not in read_config(runner)
    assert "Hash: unlocked" in hash_line(runner, tmp_path)

    r = runner.run("cli.hash.lock", "mode=rebuild", "yes=true")
    assert r.returncode == 0, r.stderr
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout


def test_lock_refuses_conflicting_lock_file_without_yes(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    runner.run("cli.hash.unlock", "yes=true")

    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")

    r = runner.run("cli.hash.lock", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "already conflicts" in r.stderr
    assert "cli.hash.lock rebuild" in r.stderr
    assert "lock" not in read_config(runner)

    # `--yes` 仍然锁上，但随后明确提示当前已经冲突。
    r = runner.run("cli.hash.lock", "yes=true", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "lock" in read_config(runner)
    assert "conflict with the adopted lock file" in r.stderr
    assert re.fullmatch(
        r"Hash: locked [0-9a-f]{20} \(conflict\)", hash_line(runner, tmp_path)
    )


def test_hash_help_and_completion(runner, tmp_path):
    r = runner.run("cli.hash.help")
    assert r.returncode == 0, r.stderr
    assert "hash.lock(mode: reuse | rebuild = reuse, yes: boolean = false)" in r.stdout
    assert "hash.unlock(mode: keep | remove = keep, yes: boolean = false)" in r.stdout
    assert "hash.verify()" in r.stdout
    for verb in ("lock", "unlock", "verify", "status"):
        assert verb in r.stdout

    r = runner.run("cli.hash.status")
    assert r.returncode == 0, r.stderr
    assert "Hash: unlocked" in r.stdout
    assert "lock" not in read_config(runner)

    # 函数不接受旧式 -h：`-h` 被当成位置值校验失败。
    r = runner.run("cli.hash.lock", "-h")
    assert r.returncode == 1
    assert 'hash.lock takes reuse or rebuild for mode, got "-h"' in r.stderr
    assert "lock" not in read_config(runner)

    r = runner.run("cli.hash.nope", "-h")
    assert r.returncode == 1
    assert "Unknown property: nope (on cli.hash)" in r.stderr

    r = runner.run("cli.completion.candidates", "cli.hash.")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == [
        "cli.hash.help",
        "cli.hash.lock",
        "cli.hash.status",
        "cli.hash.unlock",
        "cli.hash.verify",
    ]

    r = runner.run(
        "cli.completion.candidates", "--with-descriptions", "cli.hash.un"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["cli.hash.unlock\tDisable the hash lock"]

    r = runner.run("cli.completion.candidates", "cli.hash.unlock", "r")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["remove"]

def test_global_alias_route_blocks_before_resolution(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.prepare_alias_json("other", {"x": "echo x"})
    enable_lock(runner)
    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")
    other = runner.byk_dir / "alias" / "other.byk.json"
    other.write_text("not json", encoding="utf-8")

    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Alias execution blocked: protected files changed (2 modified)." in r.stderr
    assert "may have been modified or tampered with by another program" in r.stderr
    assert "Run `byk cli.hash.verify` for details." in r.stderr
    assert "byk cli.hash.lock rebuild" in r.stderr
    assert "byk cli.hash.unlock" in r.stderr
    assert "Execution aborted." not in r.stderr
    # 路由拦截不输出完整差异块；详细输出归 verify。
    assert "Modified:\n" not in r.stderr
    assert "Expected total:" not in r.stderr
    assert "Invalid JSON" not in r.stderr
    assert "Alias file cannot be loaded" not in r.stderr

    # 不先查找别名是否存在：未知名字同样被哈希拦截。
    r = runner.run("nope", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (2 modified)." in r.stderr
    assert "Alias not found" not in r.stderr

    # 分组帮助也走 Route::Alias，解析前就被拦截。
    r = runner.run("build", "-h", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: protected files changed (2 modified)." in r.stderr

    # 完整差异只在 verify 里出现。
    r = runner.run("cli.hash.verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Integrity verification failed!" in r.stdout
    assert "Modified:\n  - alias: ops.byk.json" in r.stdout
    assert "  - alias: other.byk.json" in r.stdout

    r = runner.run("cli.hash.lock", "mode=rebuild", "yes=true")
    assert r.returncode == 0, r.stderr
    r = runner.run("build", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "changed" in r.stdout


def test_scope_route_checks_only_target_before_parsing(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi", "grp": {"sub": "echo sub"}})
    runner.prepare_alias_json("other", {"x": "echo x"})
    enable_lock(runner)
    ops = runner.byk_dir / "alias" / "ops.byk.json"
    other = runner.byk_dir / "alias" / "other.byk.json"

    ops.write_text("{not json", encoding="utf-8")
    # 目标文件自身的哈希不匹配：解析前就被拦截，不报 JSON 解析错。
    r = runner.run("alias.run", "alias@ops", "build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert r.stdout == ""
    assert "Alias execution blocked: alias: ops.byk.json failed the integrity check (hash mismatch)." in r.stderr
    assert "may have been modified or tampered with" in r.stderr
    assert "Run `byk cli.hash.verify` for details." in r.stderr
    assert "Execution aborted." not in r.stderr
    assert "invalid JSON" not in r.stderr and "Failed to parse" not in r.stderr

    # 分组帮助/列表也在加载目标文件前校验并拦截。
    r = runner.run("alias.run", "alias@ops", "-h", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: alias: ops.byk.json failed the integrity check (hash mismatch)." in r.stderr

    # 其他文件匹配：不受 ops/全局冲突影响。
    r = runner.run("alias.run", "alias@other", "x", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "x" in r.stdout

    # 新增未登记文件同样拦截。
    (runner.byk_dir / "alias" / "new.byk.json").write_text(
        json.dumps({"y": "echo y"}), encoding="utf-8"
    )
    r = runner.run("alias.run", "alias@new", "y", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: alias: new.byk.json is not recorded in the lock file." in r.stderr
    assert "The file exists on disk, but the lock file has no record of it." in r.stderr
    assert "Path: " in r.stderr
    assert "added after the lock" not in r.stderr

    # 锁文件被篡改：非 work scope 也拦截。
    lock_file(runner).write_bytes(lock_file(runner).read_bytes() + b" ")
    r = runner.run("alias.run", "alias@other", "x", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: the lock file could not be verified." in r.stderr
    assert "It may be missing, invalid, or changed by another program." in r.stderr

    # 域配置变化不影响单文件精确执行。
    raw = lock_file(runner).read_bytes()[:-1]
    lock_file(runner).write_bytes(raw)
    config = read_config(runner)
    config["lock"] = hashlib.sha256(raw).hexdigest()
    config["domains"] = {"alias": {"path": str(runner.byk_dir / "alias")}}
    config_file(runner).write_text(json.dumps(config), encoding="utf-8")
    r = runner.run("alias.run", "alias@other", "x", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr


def test_scope_route_distinguishes_absent_and_deleted_files(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    # 从未创建过、锁里也没有：不当作完整性冲突，走普通查找报文件不存在。
    r = runner.run("alias.run", "alias@ghost", "x", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias file not found: alias@ghost" in r.stderr
    assert "Alias execution blocked" not in r.stderr

    # 锁里有记录、磁盘上被删除：报告缺失，而不是修改或篡改。
    (runner.byk_dir / "alias" / "ops.byk.json").unlink()
    r = runner.run("alias.run", "alias@ops", "build", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: alias: ops.byk.json is missing from disk." in r.stderr
    assert "The file is recorded in the lock file but no longer exists on disk." in r.stderr
    assert "not recorded" not in r.stderr
    assert "tampered" not in r.stderr


def test_scope_work_skips_all_checks_even_when_lock_is_broken(runner, tmp_path):
    work_file = tmp_path / "run.byk.json"
    work_file.write_text(json.dumps({"local": "echo work-local"}), encoding="utf-8")
    runner.prepare_alias_json("other", {"x": "echo x"})
    enable_lock(runner)
    lock = json.loads(lock_file(runner).read_bytes())
    assert "work" not in lock["domains"]
    assert "run.byk.json" not in lock["domains"].get("work", {})

    work_file.write_text(json.dumps({"local": "echo work-changed"}), encoding="utf-8")
    lock_file(runner).write_text("{bad", encoding="utf-8")

    r = runner.run("alias.run", "work@run", "local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-changed" in r.stdout

    r = runner.run("alias.run", "alias@other", "x", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias execution blocked: the lock file could not be verified." in r.stderr


def test_lock_excludes_work_from_merged_space_and_unlock_restores(runner, tmp_path):
    work_file = tmp_path / "run.byk.json"
    work_file.write_text(json.dumps({"local": "echo work-local"}), encoding="utf-8")
    runner.prepare_alias_json("other", {"global": "echo alias-global"})

    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout

    enable_lock(runner)

    r = runner.run("global", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "alias-global" in r.stdout

    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Alias not found" in r.stderr

    r = runner.run("alias.run", "work@run", "local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    assert "work-local" in r.stdout

    help_page = runner.run("-h", cwd=str(tmp_path))
    assert help_page.returncode == 0, help_page.stderr
    assert "global" in help_page.stdout
    assert "local" not in help_page.stdout

    aliases = runner.run("alias.list", cwd=str(tmp_path))
    assert aliases.returncode == 0, aliases.stderr
    assert "global" in aliases.stdout
    assert "local" not in aliases.stdout

    completion = runner.run("cli.completion.candidates", "", cwd=str(tmp_path))
    assert completion.returncode == 0, completion.stderr
    lines = completion.stdout.splitlines()
    assert "global" in lines
    assert "local" not in lines

    r = runner.run("cli.hash.unlock", "yes=true")
    assert r.returncode == 0, r.stderr
    r = runner.run("local", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    aliases = runner.run("alias.list", cwd=str(tmp_path))
    assert "local" in aliases.stdout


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


def test_lock_and_unlock_confirmation(runner, tmp_path):
    # `lock` 无交互；非 TTY 也不需要 --yes。
    r = runner.run("cli.hash.lock")
    assert r.returncode == 0, r.stderr
    assert "lock" in read_config(runner)

    # 关锁是降级方向：非 TTY 没有 --yes 时拒绝，且不改状态。
    r = runner.run("cli.hash.unlock")
    assert r.returncode == 1
    assert "without confirmation; pass true for yes" in r.stderr
    assert "lock" in read_config(runner)

    # `lock --new` 要确认；非 TTY 没有 --yes 时拒绝。
    r = runner.run("cli.hash.lock", "mode=rebuild")
    assert r.returncode == 1
    assert "without confirmation; pass true for yes" in r.stderr

    ansi = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")

    # 交互关锁要求输入 unlock，并提示确认改动是否合法。
    r = runner.run_in_terminal("cli.hash.unlock", keys=b"no\r")
    assert r.returncode == 0
    text = ansi.sub("", r.stderr)
    assert "Disable the lock?" in text
    assert "only after confirming the current changes are legitimate" in text
    assert "Type unlock:" in text
    assert "Confirmation does not match. Cancelled." in text
    assert "lock" in read_config(runner)

    r = runner.run_in_terminal("cli.hash.unlock", keys=b"unlock\r")
    assert r.returncode == 0
    assert "Lock disabled." in ansi.sub("", r.stderr)
    assert "lock" not in read_config(runner)

    # `unlock --rm` 的确认词是 remove，关锁并删文件。
    runner.run("cli.hash.lock")
    r = runner.run_in_terminal("cli.hash.unlock", "mode=remove", keys=b"remove\r")
    assert r.returncode == 0
    text = ansi.sub("", r.stderr)
    assert "Disable the lock and remove the lock file?" in text
    assert "the lock file will be deleted" in text
    assert "Type remove:" in text
    assert "lock" not in read_config(runner)
    assert not lock_file(runner).exists()

    # 没有锁文件时 `--new` 不打断用户，直接生成并开锁。
    r = runner.run("cli.hash.lock", "mode=rebuild")
    assert r.returncode == 0, r.stderr
    assert "lock" in read_config(runner)
    assert lock_file(runner).exists()

    # 已有锁文件时 `--new` 才要求输入 new，重建后保持开锁。
    r = runner.run_in_terminal("cli.hash.lock", "mode=rebuild", keys=b"new\r")
    assert r.returncode == 0
    text = ansi.sub("", r.stderr)
    assert "Rebuild the lock file from the current files and enable the lock?" in text
    assert "Type new:" in text
    assert "lock" in read_config(runner)
