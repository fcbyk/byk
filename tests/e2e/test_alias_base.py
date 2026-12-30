"""E2E —— alias.base：合并空间只扫描一个可配置目录"""

import json


def config_path(runner):
    return runner.byk_dir / "cli" / "byk.config.json"


def test_base_defaults_to_the_global_alias_directory(runner):
    got = runner.run("alias.base")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == str(runner.byk_dir / "alias")


def test_base_setter_updates_merge_space_and_related_defaults(runner, tmp_path):
    custom = tmp_path / "custom"
    custom.mkdir()
    runner.prepare_alias_json("old", {"old": "echo old"})
    (custom / "new.byk.json").write_text('{"new":"echo new"}', encoding="utf-8")

    result = runner.run("alias.base", str(custom))
    assert result.returncode == 0, result.stderr
    assert f"base = {custom}" in result.stderr
    assert runner.run("alias.base").stdout.strip() == str(custom)

    saved = json.loads(config_path(runner).read_text(encoding="utf-8"))
    assert saved["alias"]["base"] == str(custom)

    new = runner.run("new")
    assert new.returncode == 0, new.stderr
    assert "new" in new.stdout
    assert runner.run("old").returncode == 1

    assert runner.run("alias.paths").stdout.splitlines() == [
        str((custom / "new.byk.json").resolve())
    ]
    assert f"Alias: {custom}" in runner.run("cli.paths").stdout
    assert "new" in runner.run("alias.list").stdout
    assert "old" not in runner.run("alias.list").stdout
    assert runner.run("alias.check").returncode == 0


def test_base_setter_normalizes_relative_and_tilde_paths(runner, tmp_path):
    sub = tmp_path / "sub"
    sub.mkdir()

    relative = runner.run("alias.base", "sub", cwd=str(tmp_path))
    assert relative.returncode == 0, relative.stderr
    assert runner.run("alias.base").stdout.strip() == str(sub.resolve())

    tilde_dir = runner.home / "aliases"
    tilde_dir.mkdir()
    tilde = runner.run("alias.base", "~/aliases")
    assert tilde.returncode == 0, tilde.stderr
    assert runner.run("alias.base").stdout.strip() == str(tilde_dir)

    saved = json.loads(config_path(runner).read_text(encoding="utf-8"))
    assert saved["alias"]["base"] == str(tilde_dir)


def test_base_setter_rejects_invalid_targets_without_writing(runner, tmp_path):
    before = runner.run("alias.base").stdout.strip()
    file = tmp_path / "ops.byk.json"
    file.write_text("{}", encoding="utf-8")
    missing = tmp_path / "missing"

    for arg, expected in (
        (str(file), "not a directory:"),
        (str(missing), "directory not found:"),
        ("", "path must not be empty"),
    ):
        result = runner.run("alias.base", arg)
        assert result.returncode == 1
        assert expected in result.stderr
        assert runner.run("alias.base").stdout.strip() == before

    assert not config_path(runner).exists()


def test_base_setter_preserves_other_config_fields(runner, tmp_path):
    assert runner.run("cli.proxy.github", "ghproxy").returncode == 0
    custom = tmp_path / "custom"
    custom.mkdir()
    assert runner.run("alias.base", str(custom)).returncode == 0

    saved = json.loads(config_path(runner).read_text(encoding="utf-8"))
    assert saved["net"]["github"] == "ghproxy"
    assert saved["alias"]["base"] == str(custom)
