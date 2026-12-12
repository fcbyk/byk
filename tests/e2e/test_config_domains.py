"""`file config`：点号地址下的设置，以及登记在 `domains` 里的文件域"""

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
    return runner.run(
        "-c", "file", "config", "set", "--new", f"domains.{name}.path", str(path), *flags
    )


def write_config(runner, value):
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    (runner.byk_dir / "byk.config.json").write_text(json.dumps(value), encoding="utf-8")


def test_a_registered_domain_is_addressable(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    added = register(runner, "proj", directory)
    assert added.returncode == 0, added.stderr

    scoped = runner.run("--scope", "proj@run", "dev", cwd=str(tmp_path))
    assert scoped.returncode == 0, scoped.stderr
    assert "from-domain" in scoped.stdout


def test_a_new_domain_stays_out_of_bare_lookups_until_merged(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path, data={"only": "echo merged-only"})

    assert register(runner, "proj", directory).returncode == 0

    # 默认不进合并空间：裸调用找不到
    assert runner.run("only", cwd=str(tmp_path)).returncode != 0

    merged = runner.run("-c", "file", "config", "set", "domains.proj.merge", "true")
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
    assert (
        runner.run("-c", "file", "config", "set", "domains.proj.merge", "true").returncode == 0
    )

    bare = runner.run("dev", cwd=str(tmp_path))
    assert bare.returncode != 0
    assert 'Alias "dev" exists in multiple files' in bare.stderr
    assert "byk --scope proj@run dev" in bare.stderr
    assert "byk --scope work@ dev" in bare.stderr

    exact = runner.run("--scope", "proj@run", "dev", cwd=str(tmp_path))
    assert exact.returncode == 0, exact.stderr
    assert "from-domain" in exact.stdout


def test_unsetting_a_domain_makes_its_key_unknown(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert register(runner, "proj", directory).returncode == 0

    removed = runner.run("-c", "file", "config", "unset", "domains.proj")
    assert removed.returncode == 0, removed.stderr
    assert "Removed domains.proj" in removed.stderr

    after = runner.run("proj@run.dev", cwd=str(tmp_path))
    assert after.returncode != 0
    assert "proj" in after.stderr


def test_paths_lists_files_from_every_domain(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert register(runner, "proj", directory).returncode == 0

    paths = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert paths.returncode == 0
    assert f"proj@run: {directory / 'run.byk.json'}" in paths.stdout


def test_rejects_bad_names_duplicates_and_missing_directories(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    assert register(runner, "proj", directory).returncode == 0

    duplicate = register(runner, "proj", directory)
    assert duplicate.returncode != 0
    assert "already registered" in duplicate.stderr

    # 已知域名不加 `--new` 也能改，不用重复登记
    changed = runner.run("-c", "file", "config", "set", "domains.proj.merge", "true")
    assert changed.returncode == 0, changed.stderr

    # 没登记又没写 `--new`：报错而不是悄悄建一个
    unknown = runner.run(
        "-c", "file", "config", "set", "domains.ghost.path", str(directory)
    )
    assert unknown.returncode != 0
    assert "--new" in unknown.stderr

    bad_name = runner.run(
        "-c", "file", "config", "set", "--new", "domains.Proj.path", str(directory)
    )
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

    listed = runner.run("-c", "file", "config", "list")
    assert listed.returncode == 0
    assert "proj" in listed.stdout
    assert "Bad" not in listed.stdout

    checked = runner.run("-c", "print", "check", cwd=str(tmp_path))
    assert checked.returncode == 1
    assert "invalid domain name" in checked.stderr
    assert "absolute path" in checked.stderr


def test_the_default_domain_can_be_repointed_and_reset(runner, tmp_path):
    directory = prepare_domain(
        runner, tmp_path, name="elsewhere", data={"hi": "echo moved"}
    )
    builtin = runner.byk_dir / "alias"

    moved = runner.run("-c", "file", "config", "set", "domains.alias.path", str(directory))
    assert moved.returncode == 0, moved.stderr

    paths = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "moved" in run.stdout

    # 默认域永远参与合并
    refused = runner.run("-c", "file", "config", "set", "domains.alias.merge", "false")
    assert refused.returncode != 0
    assert "always joins bare lookups" in refused.stderr

    # 删掉那条就回到内置根，这是「改回默认」的唯一写法
    reset = runner.run("-c", "file", "config", "unset", "domains.alias")
    assert reset.returncode == 0, reset.stderr
    paths = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert f"Alias: {builtin}" in paths.stdout


def test_a_hand_written_alias_entry_overrides_the_built_in_one(runner, tmp_path):
    directory = prepare_domain(
        runner, tmp_path, name="moved", data={"hi": "echo hand-written"}
    )
    write_config(runner, {"domains": {"alias": {"path": str(directory)}}})

    paths = runner.run("-c", "print", "paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "hand-written" in run.stdout

    listed = runner.run("-c", "file", "config", "list")
    assert "default domain" in listed.stdout


def test_settings_are_addressed_by_dotted_paths(runner, tmp_path):
    set_value = runner.run("-c", "file", "config", "set", "net.github", "ghproxy")
    assert set_value.returncode == 0, set_value.stderr

    got = runner.run("-c", "file", "config", "get", "net.github")
    assert got.returncode == 0, got.stderr
    assert got.stdout.strip() == "ghproxy"

    listed = runner.run("-c", "file", "config")
    assert "net.github" in listed.stdout
    assert "ghproxy" in listed.stdout

    unset = runner.run("-c", "file", "config", "unset", "net.github")
    assert unset.returncode == 0, unset.stderr

    back = runner.run("-c", "file", "config", "get", "net.github")
    assert back.stdout.strip() == "direct"


def test_list_json_fills_in_defaults(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert register(runner, "proj", directory).returncode == 0

    listed = runner.run("-c", "file", "config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert data["net"]["github"] == "direct"
    assert "ui" not in data
    assert data["domains"]["proj"]["path"] == str(directory)
    assert data["domains"]["proj"]["merge"] is False
    assert data["domains"]["alias"]["merge"] is True


def test_old_flat_keys_are_gone(runner, tmp_path):
    write_config(runner, {"banner": "never", "net-github": "ghproxy"})

    listed = runner.run("-c", "file", "config", "list", "--json")
    assert listed.returncode == 0, listed.stderr

    data = json.loads(listed.stdout)
    assert "ui" not in data
    assert data["net"]["github"] == "direct"


def test_a_broken_file_reads_as_defaults_but_refuses_writes(runner, tmp_path):
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    (runner.byk_dir / "byk.config.json").write_text("{not json", encoding="utf-8")

    listed = runner.run("-c", "file", "config", "list")
    assert listed.returncode == 0
    assert "Warning: failed to parse" in listed.stderr

    refused = runner.run("-c", "file", "config", "set", "net.github", "ghproxy")
    assert refused.returncode == 1
    assert "cannot be read as a JSON object" in refused.stderr
    # 原文件一个字节都不该被动
    assert (runner.byk_dir / "byk.config.json").read_text() == "{not json"


def test_unknown_settings_suggest_the_nearest_path(runner, tmp_path):
    guessed = runner.run("-c", "file", "config", "get", "net.githb")
    assert guessed.returncode == 1
    assert "did you mean net.github?" in guessed.stderr

    group = runner.run("-c", "file", "config", "get", "net")
    assert group.returncode == 1
    assert "net is a group" in group.stderr

def test_help_shows_how_to_register_a_domain(runner):
    """帮助页不再列 `domain@<name>` 占位行，注册写法在这里兜住"""
    r = runner.run("-c", "file", "config", "-h")

    assert r.returncode == 0
    assert "set --new domains.<name>.path <path>" in r.stdout
