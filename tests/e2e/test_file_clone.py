import json
import os
import shlex

def read(path):
    return json.loads(path.read_text(encoding="utf-8"))

def install_fake_curl(tmp_path, payload=None, exit_code=0, stderr=""):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    args_path = tmp_path / "curl-args"
    lines = [
        "#!/bin/sh",
        f"printf '%s\\n' \"$@\" > {shlex.quote(str(args_path))}",
    ]
    if payload is not None:
        payload_path = tmp_path / "payload"
        payload_path.write_bytes(payload)
        lines.append(f"cat {shlex.quote(str(payload_path))}")
    if stderr:
        lines.append(f"printf '%s\\n' {shlex.quote(stderr)} >&2")
    if exit_code:
        lines.append(f"exit {exit_code}")
    script = bin_dir / "curl"
    script.write_text("\n".join(lines) + "\n", encoding="utf-8")
    script.chmod(0o755)
    env = {"PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}
    return env, args_path

def test_clone_copies_source_bytes(runner):
    source = runner.prepare_alias_file(
        "src", '{\n  "z": "echo z",\n\n  "a": "echo a"\n}'
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 0
    assert result.stdout == ""
    assert "Cloned" in result.stderr
    dest = runner.byk_dir / "alias" / "ops.byk.json"
    assert dest.read_text(encoding="utf-8") == (
        '{\n  "z": "echo z",\n\n  "a": "echo a"\n}'
    )

def test_clone_skips_aliases_marked_clone_false(runner):
    source = runner.prepare_alias_json(
        "src",
        {
            "keep": "echo keep",
            "mine": {"--cmd": "echo mine", "--clone": False},
            "group": {
                "--clone": False,
                "hidden": "echo hidden",
                "shared": {"--clone": True, "run": "echo run"},
            },
        },
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 0
    assert "Skipped 2 aliases marked --clone: false" in result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "keep": "echo keep",
        "group": {"shared": {"run": "echo run"}},
    }

def test_clone_refuses_when_every_alias_is_marked(runner):
    source = runner.prepare_alias_json(
        "src", {"--clone": False, "deploy": "echo hi"}
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "Nothing to clone" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_file_level_false_allows_reexposed_children(runner):
    source = runner.prepare_alias_json(
        "src",
        {
            "--clone": False,
            "mine": "echo mine",
            "shared": {"--clone": True, "run": "echo run"},
        },
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 0
    assert "Skipped 1 alias marked --clone: false" in result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "shared": {"run": "echo run"}
    }

def test_remote_clone_strips_aliases_marked_clone_false(runner, tmp_path):
    payload = (
        b'{"keep": "echo keep",'
        b' "mine": {"--cmd": "echo mine", "--clone": false}}'
    )
    env, _ = install_fake_curl(tmp_path, payload=payload)

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "https://example.com/tool.byk.json", env=env
    )

    assert result.returncode == 0
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "keep": "echo keep"
    }

def test_clone_base_file_by_path(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 0
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo hi"
    }

def test_clone_local_path(runner, tmp_path):
    source = tmp_path / "src.byk.json"
    source.write_text('{"build": "echo local"}', encoding="utf-8")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 0
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo local"
    }

def test_clone_bare_path_appends_the_alias_suffix(runner, tmp_path):
    (tmp_path / "src.byk.json").write_text(
        '{"build": "echo hi"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "src"))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo hi"
    }

def test_clone_prefers_the_literal_file_over_its_alias_sibling(runner, tmp_path):
    (tmp_path / "src").write_text('{"build": "echo literal"}', encoding="utf-8")
    (tmp_path / "src.byk.json").write_text(
        '{"build": "echo suffixed"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "src"))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo literal"
    }

def test_clone_can_still_name_the_alias_sibling_explicitly(runner, tmp_path):
    (tmp_path / "src").write_text('{"build": "echo literal"}', encoding="utf-8")
    (tmp_path / "src.byk.json").write_text(
        '{"build": "echo suffixed"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "src.byk.json"))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo suffixed"
    }

def test_clone_falls_back_to_a_literal_path(runner, tmp_path):
    (tmp_path / "src").write_text('{"build": "echo literal"}', encoding="utf-8")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "src"))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo literal"
    }

def test_clone_trailing_slash_reads_the_anonymous_file(runner, tmp_path):
    project = tmp_path / "proj"
    project.mkdir()
    (project / ".byk.json").write_text(
        '{"build": "echo anonymous"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(project) + os.sep)

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo anonymous"
    }

def test_clone_directory_name_reads_the_anonymous_file(runner, tmp_path):
    project = tmp_path / "proj"
    project.mkdir()
    (project / ".byk.json").write_text(
        '{"build": "echo anonymous"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(project))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo anonymous"
    }

def test_clone_dot_reads_the_anonymous_file(runner, tmp_path):
    (tmp_path / ".byk.json").write_text(
        '{"build": "echo dot"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", ".", cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo dot"
    }

def test_clone_keeps_other_extensions_literal(runner, tmp_path):
    (tmp_path / "config.json").write_text(
        '{"build": "echo config"}', encoding="utf-8"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "config.json"))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == {
        "build": "echo config"
    }

def test_clone_missing_bare_source_lists_candidates(runner, tmp_path):
    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(tmp_path / "missing"))

    assert result.returncode == 1
    assert "Source not found:" in result.stderr
    assert "missing.byk.json" in result.stderr
    assert "Also tried:" in result.stderr

def test_link_uses_the_same_bare_path_resolution(runner, tmp_path):
    source = tmp_path / "src.byk.json"
    source.write_text('{"build": "echo hi"}', encoding="utf-8")
    runner.prepare_alias_file("ops", "{}\n")

    result = runner.run("alias.file", runner.alias_file("ops"), "link", str(tmp_path / "src"), cwd=str(tmp_path))

    assert result.returncode == 0, result.stderr
    assert read(runner.byk_dir / "alias" / "ops.byk.json") == str(source.resolve())

def test_clone_refuses_existing_destination(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})
    dest = runner.prepare_alias_json("ops", {"keep": "echo keep"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "File already exists" in result.stderr
    assert read(dest) == {"keep": "echo keep"}

def test_clone_refuses_link_source(runner):
    source = runner.prepare_alias_file("src", '"shared.byk.json"')
    target = runner.prepare_alias_json("shared", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "Source is itself a link" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()
    assert read(target) == {"build": "echo hi"}

def test_clone_missing_source(runner):
    missing = runner.home / "missing.byk.json"

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(missing))

    assert result.returncode == 1
    assert "Source not found" in result.stderr

def test_clone_refuses_directory_source(runner):
    source = runner.home / "dir.byk.json"
    source.mkdir()

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "Source is not a file" in result.stderr

def test_clone_invalid_json_source(runner):
    source = runner.prepare_alias_file("src", "{not json")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "Failed to parse source" in result.stderr

def test_clone_non_object_source(runner):
    source = runner.prepare_alias_file("src", "42")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source))

    assert result.returncode == 1
    assert "Source must be a JSON object" in result.stderr

def test_clone_rejects_domain_source_form(runner):
    runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "alias@src")

    assert result.returncode == 1
    assert "Source not found" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_rejects_extra_arguments(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source), "extra")

    assert result.returncode == 1
    assert "clone takes exactly one source" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_source_completion_falls_back_to_paths(runner, tmp_path):
    runner.prepare_alias_json("src", {"build": "echo hi"})
    (tmp_path / "local.byk.json").write_text("{}", encoding="utf-8")

    alias_only = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", ".")
    domain_form = runner.run(
        "cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", "work@", cwd=str(tmp_path)
    )
    path_partial = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", "./")

    assert alias_only.returncode == 0
    assert alias_only.stdout.splitlines() == []
    assert domain_form.returncode == 0
    assert domain_form.stdout.splitlines() == []
    assert path_partial.returncode == 0
    assert path_partial.stdout == ""

def test_link_and_init_link_do_not_complete_domain_sources(runner):
    runner.prepare_alias_json("src", {"build": "echo hi"})

    link = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "link", ".")
    init = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "init", "--link", ".")

    assert link.returncode == 0
    assert link.stdout.splitlines() == []
    assert init.returncode == 0
    assert init.stdout.splitlines() == []

def test_help_for_clone_shows_usage(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "-h")

    assert result.returncode == 0
    assert result.stdout.startswith(
        "\nCopy a local or remote alias file into this file\n\nFilePath: "
    )
    assert "Usage: byk alias.file ~/.byk/alias/ops.byk.json clone [OPTIONS] <source>" in result.stdout
    assert "\nSources:\n" in result.stdout
    assert "github:<spec>" in result.stdout
    assert "the transport comes from `net.github`" in result.stdout
    assert "gitee:<spec>" in result.stdout
    assert "jsdelivr" not in result.stdout
    assert "ghproxy" not in result.stdout
    assert "-gh" not in result.stdout
    assert "--gitee" not in result.stdout
    assert "tap:<user>/<repo>" in result.stdout
    assert "--tap" not in result.stdout

def test_clone_url_uses_curl(runner, tmp_path):
    url = "https://example.com/tool.byk.json"
    payload = b'{\n  "z": "echo z",\n\n  "a": "echo a"\n}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", url, env=env)

    assert result.returncode == 0
    assert url in result.stderr
    dest = runner.byk_dir / "alias" / "ops.byk.json"
    assert dest.read_bytes() == payload
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        url,
    ]

def test_clone_url_rejects_invalid_json(runner, tmp_path):
    env, _ = install_fake_curl(tmp_path, payload=b"{not json")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "https://example.com/x.byk.json", env=env)

    assert result.returncode == 1
    assert "Failed to parse source https://example.com/x.byk.json" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_url_rejects_non_object(runner, tmp_path):
    env, _ = install_fake_curl(tmp_path, payload=b"42")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "https://example.com/x.byk.json", env=env)

    assert result.returncode == 1
    assert "Source must be a JSON object" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_url_reports_curl_failure(runner, tmp_path):
    env, _ = install_fake_curl(tmp_path, exit_code=22, stderr="boom")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "https://example.com/x.byk.json", env=env)

    assert result.returncode == 1
    assert "Remote source request failed: https://example.com/x.byk.json" in result.stderr
    assert "Server said: boom" in result.stderr
    assert "a directory path must end with `/`" in result.stderr
    assert "rate-limiting or failing" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_url_requires_curl(runner, tmp_path):
    empty_bin = tmp_path / "empty"
    empty_bin.mkdir()

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone",
        "https://example.com/x.byk.json",
        env={"PATH": str(empty_bin)},
    )

    assert result.returncode == 1
    assert "Remote sources require curl" in result.stderr
    assert "install curl" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_github_direct_failure_suggests_cdn(runner, tmp_path):
    env, _ = install_fake_curl(
        tmp_path, exit_code=35, stderr="curl: (35) Recv failure: Connection reset by peer"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb/sss", env=env)

    assert result.returncode == 1
    assert "curl failed (exit 35)" in result.stderr
    assert "Recv failure: Connection reset by peer" in result.stderr
    assert "cannot reach GitHub directly" in result.stderr
    assert "byk cli.proxy.github ghproxy" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_other_host_direct_failure_has_no_cdn_hint(runner, tmp_path):
    env, _ = install_fake_curl(
        tmp_path, exit_code=35, stderr="curl: (35) Recv failure: Connection reset by peer"
    )

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "https://example.com/x.byk.json", env=env)

    assert result.returncode == 1
    assert "curl failed (exit 35)" in result.stderr
    assert "cannot reach GitHub directly" not in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_rejects_unsupported_scheme(runner):
    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "ftp://example.com/x.byk.json")

    assert result.returncode == 1
    assert "Unsupported source scheme" in result.stderr
    assert "only http and https" in result.stderr

def test_clone_existing_destination_skips_curl(runner, tmp_path):
    payload = b'{"build": "echo hi"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)
    dest = runner.prepare_alias_json("ops", {"keep": "echo keep"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "https://example.com/x.byk.json", env=env)

    assert result.returncode == 1
    assert "File already exists" in result.stderr
    assert not args_path.exists()
    assert read(dest) == {"keep": "echo keep"}

def test_link_rejects_url(runner):
    runner.prepare_alias_file("ops", "{}\n")

    result = runner.run("alias.file", runner.alias_file("ops"), "link", "https://example.com/x.byk.json")

    assert result.returncode == 1
    assert "Remote source is not supported here" in result.stderr
    assert "use `byk alias.file <file> clone <url>`" in result.stderr

def test_clone_github_shorthand(runner, tmp_path):
    payload = b'{"build": "echo hi"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb/sss", env=env)

    assert result.returncode == 0
    dest = runner.byk_dir / "alias" / "ops.byk.json"
    assert dest.read_bytes() == payload
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        "https://raw.githubusercontent.com/aaa/bb/HEAD/sss.byk.json",
    ]

def test_clone_github_prefix_with_ref(runner, tmp_path):
    payload = b'{"build": "echo hi"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb@v1/", env=env)

    assert result.returncode == 0
    assert args_path.read_text(encoding="utf-8").splitlines()[-1] == (
        "https://raw.githubusercontent.com/aaa/bb/v1/.byk.json"
    )

def test_clone_github_hash_path_allows_a_slashed_ref(runner, tmp_path):
    payload = b'{"build": "echo ref"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb@release/1.2#tools/release", env=env
    )

    assert result.returncode == 0, result.stderr
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        "https://raw.githubusercontent.com/aaa/bb/release/1.2/tools/release.byk.json",
    ]

def test_clone_github_path_before_hash_is_rejected(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb/tools#x", env=env)

    assert result.returncode == 1
    assert "GitHub source must be" in result.stderr
    assert "#<path>" in result.stderr
    assert not args_path.exists()
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_github_requires_curl(runner, tmp_path):
    empty_bin = tmp_path / "empty"
    empty_bin.mkdir()

    result = runner.run(
        "alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb/sss", env={"PATH": str(empty_bin)}
    )

    assert result.returncode == 1
    assert "Remote sources require curl" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_github_invalid_spec_skips_curl(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa", env=env)

    assert result.returncode == 1
    assert "GitHub source must be" in result.stderr
    assert not args_path.exists()
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_github_bare_repo_reads_root_config(runner, tmp_path):
    payload = b'{"build": "echo root"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb", env=env)

    assert result.returncode == 0
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        "https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.json",
    ]
    assert (runner.byk_dir / "alias" / "ops.byk.json").read_bytes() == payload

def test_clone_github_bare_repo_with_ref_reads_root_config(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb@v1", env=env)

    assert result.returncode == 0
    assert args_path.read_text(encoding="utf-8").splitlines()[-1] == (
        "https://raw.githubusercontent.com/aaa/bb/v1/.byk.json"
    )

def test_clone_bare_repo_hits_root_for_each_forge(runner, tmp_path):
    payload = b'{"build": "echo root"}'
    cases = [
        ("github:aaa/bb", "https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.json"),
        ("gitee:aaa/bb", "https://gitee.com/aaa/bb/raw/HEAD/.byk.json"),
    ]
    dest = runner.byk_dir / "alias" / "ops.byk.json"

    for index, (source, url) in enumerate(cases):
        case_dir = tmp_path / str(index)
        case_dir.mkdir()
        env, args_path = install_fake_curl(case_dir, payload=payload)
        result = runner.run("alias.file", runner.alias_file("ops"), "clone", source, env=env)

        assert result.returncode == 0, result.stderr
        assert args_path.read_text(encoding="utf-8").splitlines() == [
            "-fsSL",
            "--",
            url,
        ]
        dest.unlink()

def set_net(runner, value):
    """把 `net.github` 写进隔离的配置里"""
    path = runner.byk_dir / "cli" / "byk.config.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"net": {"github": value}}), encoding="utf-8")

def test_clone_uses_the_configured_mirror(runner, tmp_path):
    payload = b'{"build": "echo hi"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)
    set_net(runner, "ghproxy")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb", env=env)

    assert result.returncode == 0, result.stderr
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        "https://gh-proxy.com/https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.json",
    ]

def test_clone_mirror_leaves_gitee_alone(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")
    set_net(runner, "ghproxy")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "gitee:aaa/bb", env=env)

    assert result.returncode == 0, result.stderr
    assert args_path.read_text(encoding="utf-8").splitlines()[-1] == (
        "https://gitee.com/aaa/bb/raw/HEAD/.byk.json"
    )

def test_clone_mirror_failure_suggests_going_direct(runner, tmp_path):
    env, _ = install_fake_curl(tmp_path, exit_code=35, stderr="boom")
    set_net(runner, "ghproxy")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:aaa/bb", env=env)

    assert result.returncode == 1
    assert "byk cli.proxy.github direct" in result.stderr

def test_clone_credentials_bypass_the_mirror(runner, tmp_path):
    url = "https://raw.githubusercontent.com/u/r/HEAD/tool.byk.json?token=secret"
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")
    set_net(runner, "ghproxy")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", url, env=env)

    assert result.returncode == 0, result.stderr
    # 原样直连，不经过镜像；提示里也不能出现凭证
    assert args_path.read_text(encoding="utf-8").splitlines()[-1] == url
    assert "carries credentials" in result.stderr
    assert "secret" not in result.stderr
    assert "gh-proxy" not in result.stderr

def test_clone_rejects_a_host_in_spec(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "github:github.com/aaa/bb", env=env)

    assert result.returncode == 1
    assert "must not include a host" in result.stderr
    assert "Did you mean `aaa/bb`?" in result.stderr
    assert not args_path.exists()
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_gitee_shorthand(runner, tmp_path):
    payload = b'{"build": "echo gitee"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "gitee:aaa/bb/sss", env=env)

    assert result.returncode == 0
    dest = runner.byk_dir / "alias" / "ops.byk.json"
    assert dest.read_bytes() == payload
    assert args_path.read_text(encoding="utf-8").splitlines() == [
        "-fsSL",
        "--",
        "https://gitee.com/aaa/bb/raw/HEAD/sss.byk.json",
    ]

def test_clone_gitee_prefix_with_ref(runner, tmp_path):
    payload = b'{"build": "echo gitee"}'
    env, args_path = install_fake_curl(tmp_path, payload=payload)

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "gitee:aaa/bb@v1/", env=env)

    assert result.returncode == 0
    assert args_path.read_text(encoding="utf-8").splitlines()[-1] == (
        "https://gitee.com/aaa/bb/raw/v1/.byk.json"
    )

def test_clone_gitee_invalid_spec_skips_curl(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "gitee:aaa", env=env)

    assert result.returncode == 1
    assert "Gitee source must be" in result.stderr
    assert not args_path.exists()

def test_clone_unknown_prefix_skips_curl(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", "fastgit:aaa/bb", env=env)

    assert result.returncode == 1
    assert "Unknown source prefix: fastgit:" in result.stderr
    assert "github, gitee" in result.stderr
    assert "ghproxy" not in result.stderr
    assert not args_path.exists()
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_clone_rejects_the_removed_source_options(runner, tmp_path):
    env, args_path = install_fake_curl(tmp_path, payload=b"{}")

    for flag in ("-gh", "--github", "-ge", "--gitee"):
        result = runner.run("alias.file", runner.alias_file("ops"), "clone", flag, "aaa/bb", env=env)

        assert result.returncode == 1, flag
        assert f"Unknown option: {flag}" in result.stderr, flag
        assert not (runner.byk_dir / "alias" / "ops.byk.json").exists(), flag

    assert not args_path.exists()

def curl_urls(log):
    return [line for line in log.read_text(encoding="utf-8").splitlines() if line.startswith("http")]


































def test_clone_source_prefixes_are_completed(runner):
    prefixes = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", "git")
    short = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", "-g")
    long = runner.run("cli.completion.candidates", "alias.file", runner.alias_file("ops"), "clone", "--")
    both = runner.run(
        "cli.completion.candidates", "--with-descriptions", "alias.file", runner.alias_file("ops"), "clone", "-"
    )

    assert prefixes.stdout.splitlines() == ["github:", "gitee:"]
    assert short.stdout.splitlines() == []
    assert long.stdout.splitlines() == ["--help"]
    assert both.stdout.splitlines() == [
        "--help\tPrint help",
        "-h\tPrint help",
    ]

def test_clone_rejects_unknown_option(runner):
    source = runner.prepare_alias_json("src", {"build": "echo hi"})

    result = runner.run("alias.file", runner.alias_file("ops"), "clone", str(source), "-y")

    assert result.returncode == 1
    assert "Unknown option: -y" in result.stderr
    assert not (runner.byk_dir / "alias" / "ops.byk.json").exists()

def test_resolve_rejects_clone(runner):
    result = runner.run("alias.resolve", "file", "ops", "clone")

    assert result.returncode == 1
    assert "alias file not found" in result.stderr