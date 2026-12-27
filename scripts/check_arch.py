#!/usr/bin/env python3
"""Check the src module dependency direction.

Rules:
- model / net / utils are leaves: they only read i18n.
- i18n is a leaf holding the two-language selector; every layer may read the
  current language for user-facing text.
- resolve may use model, utils, resolve.
- outcome is the command result type; it only needs resolve::GroupView.
- execution may use model, utils.
- prompt owns interactive confirmation and only reads i18n.
- alias is the default route: lookup and execute, so it reaches execution and resolve.
- output renders pages and tables. It takes page data as values and must not
  depend on the command layers (object / file / completion).
- file edits alias files (`alias.file`): it reaches resolve, model, net (remote
  clone), output (help pages), prompt (destructive confirmations), completion
  (file address parsing) and utils.
- integrity owns the alias file hash/lock file; it reads model / resolve /
  prompt / utils and is consumed by app (route checks), object (hash functions),
  and output (`-h` Hash line).
- completion answers shell completion: it reads the object tree, file grammar
  and resolve, and generates the shell scripts / candidate protocol.
  `object -> completion` (completion functions) and `completion -> object`
  (object paths and params) are a known two-way edge, as are `file -> completion`
  (file address completion) and `completion -> file` (alias.file grammar); they
  are listed here rather than hidden.
- object is the object-mode command layer: the `cli.*` / `alias.*` tree,
  parameter parsing, help and the function implementations (`alias.file`,
  `alias.run`, `alias.check`, `cli.hash`, `cli.completion`, ...). It reaches
  alias, cli, completion, execution, file, integrity, model, net, outcome,
  output, prompt, resolve and utils.
- cli is the argument/route layer: global options, `cli.*` object routing and
  the default alias route; it knows no command implementation.
- app is the composition root: it wires cli, object, alias, integrity and output.
- main is the entry point: it parses through cli, strips a leading `cli.main`
  through object, then calls app.
- the old top-level ops container must not return; `completion::ops` is a
  submodule of completion and is allowed.
"""

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"

ALLOWED = {
    "main": {"app", "cli", "i18n", "model", "object"},
    "app": {
        "alias",
        "cli",
        "i18n",
        "integrity",
        "model",
        "object",
        "outcome",
        "output",
    },
    "cli": {"i18n"},
    "object": {
        "alias",
        "cli",
        "completion",
        "execution",
        "file",
        "i18n",
        "integrity",
        "model",
        "net",
        "object",
        "outcome",
        "output",
        "prompt",
        "resolve",
        "utils",
    },
    "file": {
        "completion",
        "file",
        "i18n",
        "model",
        "net",
        "output",
        "prompt",
        "resolve",
        "utils",
    },
    "completion": {
        "completion",
        "file",
        "i18n",
        "model",
        "object",
        "output",
        "resolve",
        "utils",
    },
    "output": {"i18n", "integrity", "model", "resolve", "utils"},
    "alias": {"alias", "execution", "i18n", "model", "outcome", "resolve"},
    "integrity": {"i18n", "integrity", "model", "prompt", "resolve", "utils"},
    "outcome": {"i18n", "resolve"},
    "execution": {"execution", "i18n", "model", "utils"},
    "resolve": {"i18n", "model", "resolve", "utils"},
    "prompt": {"i18n"},
    "net": {"i18n"},
    "model": {"i18n"},
    "utils": {"i18n"},
    "i18n": set(),
}

# `$crate::` 是宏导出路径，不是本文件的模块依赖。
CRATE_PATH = re.compile(r"(?<!\$)\bcrate::([A-Za-z0-9_]+)")


def top_level_module(path: Path) -> str:
    rel = path.relative_to(SRC)
    return rel.parts[0] if len(rel.parts) > 1 else rel.stem


def main() -> int:
    violations: list[str] = []

    for path in sorted(SRC.rglob("*.rs")):
        module = top_level_module(path)
        if module == "ops":
            violations.append(f"{path.relative_to(ROOT)}: ops container must not return")
            continue
        allowed = ALLOWED.get(module)
        if allowed is None:
            violations.append(f"{path.relative_to(ROOT)}: unknown top-level module {module!r}")
            continue

        for lineno, line in enumerate(path.read_text().splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("//"):
                continue
            # `completion::ops` is a legitimate completion submodule; only the
            # old top-level ops container is forbidden.
            if re.search(r"\bmod\s+ops\b", line) and path != SRC / "completion" / "mod.rs":
                violations.append(
                    f"{path.relative_to(ROOT)}:{lineno}: ops container must not return"
                )
            for target in CRATE_PATH.findall(line):
                if target not in allowed:
                    violations.append(
                        f"{path.relative_to(ROOT)}:{lineno}: "
                        f"{module} must not depend on crate::{target}"
                    )

    if violations:
        print("Architecture check failed:\n")
        for violation in violations:
            print(f"  {violation}")
        return 1

    print("Architecture check passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
