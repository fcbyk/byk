"""E2E —— $private：只能用 --scope 指定文件调用，不进入合并空间"""

import json


def test_private_file_is_not_in_merged_lookup(runner):
    runner.prepare_alias_json("ops", {"$private": True, "deploy": "echo private"})

    merged = runner.run("deploy")
    assert merged.returncode == 1
    assert "deploy" in merged.stderr

    scoped = runner.run("--scope", "alias@ops", "deploy")
    assert scoped.returncode == 0
    assert "private" in scoped.stdout


def test_private_alias_mixes_with_public_siblings(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "secret": {"$cmd": "echo secret", "$private": True},
            "open": "echo open",
        },
    )

    assert runner.run("secret").returncode == 1
    opened = runner.run("open")
    assert opened.returncode == 0
    assert "open" in opened.stdout

    exact = runner.run("--scope", "alias@ops", "secret")
    assert exact.returncode == 0
    assert "secret" in exact.stdout


def test_private_group_hides_subtree_and_child_can_reexpose(runner):
    runner.prepare_alias_json(
        "ops",
        {
            "group": {
                "$private": True,
                "hidden": "echo hidden",
                "shown": {"$private": False, "deep": "echo deep"},
            }
        },
    )

    assert runner.run("group", "hidden").returncode == 1
    shown = runner.run("group", "shown", "deep")
    assert shown.returncode == 0
    assert "deep" in shown.stdout

    exact = runner.run("--scope", "alias@ops", "group", "hidden")
    assert exact.returncode == 0
    assert "hidden" in exact.stdout


def test_private_local_file_does_not_shadow_alias(runner, tmp_path):
    runner.prepare_alias_json("g", {"deploy": "echo alias"})
    (tmp_path / "p.byk.json").write_text(
        json.dumps({"$private": True, "deploy": "echo local"}),
        encoding="utf-8",
    )

    merged = runner.run("deploy", cwd=str(tmp_path))
    assert merged.returncode == 0
    assert "alias" in merged.stdout

    exact = runner.run("--scope", "work@p", "deploy", cwd=str(tmp_path))
    assert exact.returncode == 0
    assert "local" in exact.stdout


def test_private_aliases_are_not_completed(runner, tmp_path):
    runner.prepare_alias_json(
        "ops",
        {
            "$private": True,
            "secret": "echo secret",
            "group": {"hidden": "echo hidden"},
            "shown": {"$private": False, "open": "echo open"},
        },
    )

    result = runner.run("print", "candidates", "", cwd=str(tmp_path))

    assert result.returncode == 0
    # 私有别名与分组不出现在合并空间；`--scope` 之后才补得出来
    assert result.stdout.splitlines() == [
        "add",
        "file",
        "print",
        "remove",
        "shown",
    ]
    assert runner.run("secret", cwd=str(tmp_path)).returncode == 1
    assert runner.run("group", "hidden", cwd=str(tmp_path)).returncode == 1


def test_a_leftover_priority_is_ignored(runner, tmp_path):
    (tmp_path / "p.byk.json").write_text(
        '{"$priority": -1, "hi": "echo hi"}',
        encoding="utf-8",
    )

    result = runner.run("hi", cwd=str(tmp_path))
    assert result.returncode == 0, result.stderr
    assert "hi" in result.stdout