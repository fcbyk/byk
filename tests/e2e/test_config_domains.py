"""E2E —— 文件域对象（alias.domain.*）与设置对象（cli.proxy.github）"""

import json


def prepare_domain(runner, tmp_path, name="proj", data=None):
    """在临时目录里建一个域，返回它的路径"""
    directory = tmp_path / name
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "run.byk.json").write_text(
        json.dumps(data or {"dev": "echo from-domain"}), encoding="utf-8"
    )
    return directory


def register(runner, name, path, *flags):
    return runner.run("alias.domain.add", name, str(path), *flags)


def write_config(runner, value):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def test_a_registered_domain_is_addressable(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    added = register(runner, "proj", directory)
    assert added.returncode == 0, added.stderr

    scoped = runner.run("alias.run", "proj@run", "dev", cwd=str(tmp_path))
    assert scoped.returncode == 0, scoped.stderr
    assert "from-domain" in scoped.stdout


def test_a_new_domain_stays_out_of_bare_lookups_until_merged(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path, data={"only": "echo merged-only"})

    assert register(runner, "proj", directory).returncode == 0

    # 默认不进合并空间：裸调用找不到
    assert runner.run("only", cwd=str(tmp_path)).returncode != 0

    merged = runner.run("alias.domain.set", "proj", "merge=true")
    assert merged.returncode == 0, merged.stderr

    bare = runner.run("only", cwd=str(tmp_path))
    assert bare.returncode == 0, bare.stderr
    assert "merged-only" in bare.stdout


def test_same_name_in_two_domains_is_a_conflict(runner, tmp_path):
    (tmp_path / ".byk.json").write_text(
        json.dumps({"dev": "echo from-work"}), encoding="utf-8"
    )
    directory = prepare_domain(runner, tmp_path, data={"dev": "echo from-domain"})
    assert register(runner, "proj", directory).returncode == 0
    assert runner.run("alias.domain.set", "proj", "merge=true").returncode == 0

    bare = runner.run("dev", cwd=str(tmp_path))
    assert bare.returncode != 0
    assert 'Alias "dev" exists in multiple files' in bare.stderr
    assert "byk alias.run proj@run dev" in bare.stderr
    assert "byk alias.run work@ dev" in bare.stderr

    exact = runner.run("alias.run", "proj@run", "dev", cwd=str(tmp_path))
    assert exact.returncode == 0, exact.stderr
    assert "from-domain" in exact.stdout


def test_removing_a_domain_makes_its_key_unknown(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert register(runner, "proj", directory).returncode == 0

    removed = runner.run("alias.domain.remove", "proj")
    assert removed.returncode == 0, removed.stderr
    assert "Removed domains.proj" in removed.stderr

    after = runner.run("alias.run", "proj@run", "dev", cwd=str(tmp_path))
    assert after.returncode != 0
    assert "proj" in after.stderr


def test_rejects_bad_names_duplicates_and_missing_directories(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    assert register(runner, "proj", directory).returncode == 0

    duplicate = register(runner, "proj", directory)
    assert duplicate.returncode != 0
    assert "already registered" in duplicate.stderr

    changed = runner.run("alias.domain.set", "proj", "merge=true")
    assert changed.returncode == 0, changed.stderr

    unknown = runner.run("alias.domain.set", "ghost", f"path={directory}")
    assert unknown.returncode != 0
    assert 'Unknown domain: "ghost"' in unknown.stderr

    bad_name = register(runner, "Proj", directory)
    assert bad_name.returncode != 0
    assert "Invalid domain name" in bad_name.stderr

    missing = register(runner, "gone", tmp_path / "nope")
    assert missing.returncode != 0
    assert "Not a directory" in missing.stderr


def test_hand_written_entries_are_validated(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    write_config(
        runner,
        {
            "domains": {
                "proj": str(directory),
                "Bad": str(directory),
                "rel": "relative/path",
            }
        },
    )

    listed = runner.run("alias.domain.list")
    assert listed.returncode == 0
    assert "proj" in listed.stdout
    assert "Bad" not in listed.stdout

    checked = runner.run("alias.check", cwd=str(tmp_path))
    assert checked.returncode == 1
    assert "invalid domain name" in checked.stderr
    assert "absolute path" in checked.stderr


def test_the_default_domain_can_be_repointed_and_reset(runner, tmp_path):
    directory = prepare_domain(
        runner, tmp_path, name="elsewhere", data={"hi": "echo moved"}
    )
    builtin = runner.byk_dir / "alias"

    moved = runner.run("alias.domain.set", "alias", f"path={directory}")
    assert moved.returncode == 0, moved.stderr

    paths = runner.run("cli.paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "moved" in run.stdout

    # 默认域永远参与合并
    refused = runner.run("alias.domain.set", "alias", "merge=false")
    assert refused.returncode != 0
    assert "always joins bare lookups" in refused.stderr

    # 删掉那条就回到内置根，这是「改回默认」的唯一写法
    reset = runner.run("alias.domain.remove", "alias")
    assert reset.returncode == 0, reset.stderr
    paths = runner.run("cli.paths", cwd=str(tmp_path))
    assert f"Alias: {builtin}" in paths.stdout


def test_a_hand_written_alias_entry_overrides_the_built_in_one(runner, tmp_path):
    directory = prepare_domain(
        runner, tmp_path, name="moved", data={"hi": "echo hand-written"}
    )
    write_config(runner, {"domains": {"alias": {"path": str(directory)}}})

    paths = runner.run("cli.paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "hand-written" in run.stdout

    listed = runner.run("alias.domain.list")
    assert "default" in listed.stdout


def test_proxy_github_setting_round_trip(runner):
    set_value = runner.run("cli.proxy.github", "ghproxy")
    assert set_value.returncode == 0, set_value.stderr

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "ghproxy"

    direct = runner.run("cli.proxy.github", "direct")
    assert direct.returncode == 0, direct.stderr
    assert runner.run("cli.proxy.github").stdout.strip() == "direct"


def test_domain_list_json_fills_in_defaults(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert register(runner, "proj", directory).returncode == 0

    listed = runner.run("alias.domain.list", "format=json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert data["proj"]["path"] == str(directory)
    assert data["proj"]["merge"] is False
    assert data["alias"]["merge"] is True


def test_old_flat_keys_are_gone(runner, tmp_path):
    write_config(runner, {"banner": "never", "net-github": "ghproxy"})

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "direct"


def test_a_broken_file_reads_as_defaults_but_refuses_writes(runner, tmp_path):
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{not json", encoding="utf-8")

    got = runner.run("cli.proxy.github")
    assert got.returncode == 0
    assert "Warning: failed to parse" in got.stderr
    assert got.stdout.strip() == "direct"

    refused = runner.run("cli.proxy.github", "ghproxy")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    # 原文件一个字节都不该被动
    assert path.read_text() == "{not json"


def test_unknown_domain_is_rejected(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    r = runner.run("alias.domain.set", "ghost", f"path={directory}")
    assert r.returncode == 1
    assert "Unknown domain" in r.stderr
    assert "domain.add" in r.stderr


def test_help_shows_how_to_register_a_domain(runner):
    r = runner.run("alias.domain.help")

    assert r.returncode == 0
    assert "domain.add(name: string, path: string, merge: boolean = false)" in r.stdout
    assert "root directory; must already exist" in r.stdout
