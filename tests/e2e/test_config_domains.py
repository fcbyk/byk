"""`special@config domain`：把任意目录登记成文件域"""

import json


def prepare_domain(runner, tmp_path, name="proj", data=None):
    """在临时目录里建一个域，返回它的路径"""
    directory = tmp_path / name
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "run.byk.json").write_text(
        json.dumps(data or {"dev": "echo from-domain"}), encoding="utf-8"
    )
    return directory


def add(runner, name, path, *flags):
    return runner.run("special@config", "domain", "add", name, str(path), *flags)


def test_a_registered_domain_is_addressable(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    added = add(runner, "proj", directory)
    assert added.returncode == 0, added.stderr

    exact = runner.run("proj@run.dev", cwd=str(tmp_path))
    assert exact.returncode == 0, exact.stderr
    assert "from-domain" in exact.stdout


def test_a_new_domain_stays_out_of_bare_lookups_until_merged(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path, data={"only": "echo merged-only"})

    assert add(runner, "proj", directory).returncode == 0

    # 默认不进合并空间：裸调用找不到
    assert runner.run("only", cwd=str(tmp_path)).returncode != 0

    merged = runner.run(
        "special@config", "domain", "set", "proj", str(directory), "--merge"
    )
    assert merged.returncode == 0, merged.stderr

    bare = runner.run("only", cwd=str(tmp_path))
    assert bare.returncode == 0, bare.stderr
    assert "merged-only" in bare.stdout


def test_a_domain_priority_outranks_the_current_directory(runner, tmp_path):
    (tmp_path / ".byk.json").write_text(
        json.dumps({"dev": "echo from-work"}), encoding="utf-8"
    )
    directory = prepare_domain(runner, tmp_path, data={"dev": "echo from-domain"})
    assert add(runner, "proj", directory, "--merge", "--priority", "5").returncode == 0

    bare = runner.run("dev", cwd=str(tmp_path))
    assert bare.returncode == 0, bare.stderr
    assert "from-domain" in bare.stdout


def test_without_a_priority_the_current_directory_wins(runner, tmp_path):
    (tmp_path / ".byk.json").write_text(
        json.dumps({"dev": "echo from-work"}), encoding="utf-8"
    )
    directory = prepare_domain(runner, tmp_path, data={"dev": "echo from-domain"})
    assert add(runner, "proj", directory, "--merge").returncode == 0

    bare = runner.run("dev", cwd=str(tmp_path))
    assert bare.returncode == 0, bare.stderr
    assert "from-work" in bare.stdout


def test_removing_a_domain_makes_its_key_unknown(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert add(runner, "proj", directory).returncode == 0

    removed = runner.run("special@config", "domain", "remove", "proj")
    assert removed.returncode == 0, removed.stderr

    after = runner.run("proj@run.dev", cwd=str(tmp_path))
    assert after.returncode != 0
    assert "proj" in after.stderr


def test_paths_lists_files_from_every_domain(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    assert add(runner, "proj", directory).returncode == 0

    paths = runner.run("--paths", cwd=str(tmp_path))
    assert paths.returncode == 0
    assert f"proj@run: {directory / 'run.byk.json'}" in paths.stdout


def test_rejects_bad_names_duplicates_and_missing_directories(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)

    assert add(runner, "proj", directory).returncode == 0

    duplicate = add(runner, "proj", directory)
    assert duplicate.returncode != 0
    assert "already registered" in duplicate.stderr

    bad_name = add(runner, "Proj", directory)
    assert bad_name.returncode != 0
    assert "Invalid domain name" in bad_name.stderr

    missing = add(runner, "gone", tmp_path / "nope")
    assert missing.returncode != 0
    assert "Not a directory" in missing.stderr

    default = runner.run("special@config", "domain", "remove", "alias")
    assert default.returncode != 0
    assert "default domain" in default.stderr


def test_hand_written_entries_are_validated(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path)
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    (runner.byk_dir / "config.json").write_text(
        json.dumps(
            {
                "domains": {
                    "proj": str(directory),
                    "Bad": str(directory),
                    "rel": "relative/path",
                }
            }
        ),
        encoding="utf-8",
    )

    listed = runner.run("special@config", "domain")
    assert listed.returncode == 0
    assert "proj" in listed.stdout
    assert "Bad" not in listed.stdout

    checked = runner.run("--check", cwd=str(tmp_path))
    assert checked.returncode == 1
    assert "invalid domain name" in checked.stderr
    assert "absolute path" in checked.stderr


def test_the_default_domain_can_be_repointed(runner, tmp_path):
    directory = prepare_domain(runner, tmp_path, name="elsewhere", data={"hi": "echo moved"})

    moved = runner.run("special@config", "domain", "set", "alias", str(directory))
    assert moved.returncode == 0, moved.stderr

    paths = runner.run("--paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "moved" in run.stdout

    # 默认域永远参与合并，`--no-merge` 不适用
    refused = runner.run(
        "special@config", "domain", "set", "alias", str(directory), "--no-merge"
    )
    assert refused.returncode != 0
    assert "always joins bare lookups" in refused.stderr


def test_a_hand_written_alias_entry_overrides_the_built_in_one(runner, tmp_path):
    directory = prepare_domain(
        runner, tmp_path, name="moved", data={"hi": "echo hand-written"}
    )
    runner.byk_dir.mkdir(parents=True, exist_ok=True)
    (runner.byk_dir / "config.json").write_text(
        json.dumps({"domains": {"alias": {"path": str(directory), "priority": 4}}}),
        encoding="utf-8",
    )

    paths = runner.run("--paths", cwd=str(tmp_path))
    assert f"Alias: {directory}" in paths.stdout

    run = runner.run("hi", cwd=str(tmp_path))
    assert run.returncode == 0, run.stderr
    assert "hand-written" in run.stdout

    listed = runner.run("special@config", "domain")
    assert "priority 4" in listed.stdout
