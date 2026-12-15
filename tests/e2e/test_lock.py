"""E2E —— 别名文件完整性锁：开关、刷新、删除、verify 与 -h Lock 行"""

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
    r = runner.run("-c", "lock", "on")
    assert r.returncode == 0, r.stderr
    return r


def lock_line(runner, tmp_path):
    result = runner.run("-h", cwd=str(tmp_path))
    assert result.returncode == 0, result.stderr
    lines = [line for line in result.stdout.splitlines() if line.startswith("Lock: ")]
    assert len(lines) == 1, result.stdout
    return lines[0]


def test_on_creates_lock_file_and_off_keeps_it(runner, tmp_path):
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

    line = lock_line(runner, tmp_path)
    assert re.fullmatch(r"Lock: [0-9a-f]{20} \(\d{6}-\d{4}\)", line), line

    r = runner.run("-c", "lock")
    assert r.returncode == 0, r.stderr
    assert lock.exists()
    assert "lock" not in read_config(runner)
    assert "Lock: undo" in lock_line(runner, tmp_path)

    r = runner.run("-c", "lock", "switch")
    assert r.returncode == 0, r.stderr
    assert "lock" in read_config(runner)


def test_on_when_enabled_does_not_resign_tampered_lock(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)
    original = read_config(runner)["lock"]
    lock_file(runner).write_text("{bad", encoding="utf-8")

    r = runner.run("-c", "lock", "on")
    assert r.returncode == 0, r.stderr
    assert "already enabled" in r.stderr
    assert read_config(runner)["lock"] == original
    assert "Lock: The lock file verification failed." in lock_line(runner, tmp_path)


def test_verify_detects_modified_added_deleted_and_does_not_update(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    runner.prepare_alias_json("old", {"old": "echo old"})
    enable_lock(runner)
    lock_before = lock_file(runner).read_bytes()

    ops = runner.byk_dir / "alias" / "ops.byk.json"
    ops.write_text(json.dumps({"build": "echo changed"}), encoding="utf-8")
    (runner.byk_dir / "alias" / "new.byk.json").write_text("{}", encoding="utf-8")
    (runner.byk_dir / "alias" / "old.byk.json").unlink()

    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Integrity verification failed!" in r.stdout
    assert "Modified:\n  - alias: ops.byk.json" in r.stdout
    assert "Deleted:\n  - alias: old.byk.json" in r.stdout
    assert "Added:\n  - alias: new.byk.json" in r.stdout
    assert "Execution aborted." not in r.stdout
    assert "Expected total: " in r.stdout
    assert "Current total: " in r.stdout
    assert lock_file(runner).read_bytes() == lock_before

    line = lock_line(runner, tmp_path)
    assert re.fullmatch(r"Lock: [0-9a-f]{20} \(hash conflict\)", line), line


def test_verify_detects_domain_config_change(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    config = read_config(runner)
    config["net"] = {"github": "ghproxy"}
    config_file(runner).write_text(json.dumps(config), encoding="utf-8")
    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout

    config = read_config(runner)
    config["domains"] = {"alias": {"path": str(runner.byk_dir / "alias")}}
    config_file(runner).write_text(json.dumps(config), encoding="utf-8")
    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Config:\n  - domains" in r.stdout


def test_lock_file_tamper_and_invalid_json(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    lock_file(runner).write_text("{not json", encoding="utf-8")
    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Lock file verification failed:" in r.stdout
    assert "does not match" in r.stdout
    assert "Modified:" not in r.stdout
    assert "Lock: The lock file verification failed." in lock_line(runner, tmp_path)

    r = runner.run("-c", "lock", "refresh", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "without confirmation" in r.stderr
    assert lock_file(runner).read_text(encoding="utf-8") == "{not json"

    r = runner.run("-c", "lock", "refresh", "--yes", cwd=str(tmp_path))
    assert r.returncode == 0, r.stderr
    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout


def test_verify_matching_lock_prints_full_details(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    enable_lock(runner)

    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 0, r.stdout
    assert re.search(r"Lock: [0-9a-f]{64}\n", r.stdout)
    assert re.search(r"Time: \d{6}-\d{4}\n", r.stdout)
    assert "(matches byk.config.json)" in r.stdout
    assert "Config: " in r.stdout
    assert "ops.byk.json" in r.stdout


def test_refresh_and_delete_rules(runner, tmp_path):
    runner.prepare_alias_json("ops", {"build": "echo hi"})
    r = runner.run("-c", "lock", "refresh", "--yes", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "Lock file not found" in r.stderr

    enable_lock(runner)
    r = runner.run("-c", "lock", "delete")
    assert r.returncode == 1
    assert "lock off" in r.stderr

    r = runner.run("-c", "lock", "off")
    assert r.returncode == 0, r.stderr
    r = runner.run("-c", "lock", "refresh", "--yes")
    assert r.returncode == 0, r.stderr
    assert "lock" not in read_config(runner)
    assert lock_file(runner).exists()

    r = runner.run("-c", "lock", "delete")
    assert r.returncode == 0, r.stderr
    assert not lock_file(runner).exists()
    r = runner.run("-c", "lock", "delete")
    assert r.returncode == 1
    assert "No lock file" in r.stderr


def test_on_with_existing_invalid_lock_file(runner, tmp_path):
    lock = lock_file(runner)
    lock.parent.mkdir(parents=True, exist_ok=True)
    lock.write_text("{bad", encoding="utf-8")

    enable_lock(runner)
    assert read_config(runner)["lock"] == hashlib.sha256(b"{bad").hexdigest()
    r = runner.run("-c", "lock", "verify", cwd=str(tmp_path))
    assert r.returncode == 1
    assert "invalid lock file JSON" in r.stdout
    assert "Lock: The lock file verification failed." in lock_line(runner, tmp_path)


def test_lock_help_and_completion(runner, tmp_path):
    r = runner.run("-c", "lock", "-h")
    assert r.returncode == 0, r.stderr
    assert "Usage: byk -c lock [OPTIONS] [COMMAND]" in r.stdout
    for verb in ("on", "off", "switch", "refresh", "delete", "verify"):
        assert verb in r.stdout

    r = runner.run("-c", "print", "candidates", "-c", "lock", "")
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["on", "off", "switch", "refresh", "delete", "verify"]

    r = runner.run(
        "-c", "print", "candidates", "--with-descriptions", "-c", "lock", "re"
    )
    assert r.returncode == 0, r.stderr
    assert r.stdout.splitlines() == ["refresh\tRebuild the lock file from current files"]
