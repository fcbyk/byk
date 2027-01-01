#!/usr/bin/env python3
"""Check the src module dependency direction.

Rules:
- model / net / utils are leaves: no crate:: imports.
- i18n is a leaf holding the two-language selector; every layer may read the
  current language for user-facing text.
- resolve may use model, utils, resolve.
- outcome is the command result type; it only needs resolve::GroupView.
- execution may use model, utils.
- alias is the default route: lookup and execute, so it reaches execution and resolve.
- output renders pages and tables. It takes the builtin command table as data,
  so it must not depend on builtin.
- builtin is the built-in command layer: `check` / `completion` / `config` /
  `curl` / `hash` / `help` / `list` / `paths` / `preview` / `skill`. It reaches
  output for help primitives, completion for the generated scripts and candidate
  protocol, execution for `preview`, net for `curl`, cli for `preview` (which
  parses its arguments with the same top-level route parser as `byk`), and file
  for its confirmation prompt.
- file owns alias-file objects and methods (`work@ops.<method>`), not a built-in
  command. app calls it for a method route, completion for method candidates and
  options, and builtin (`hash`) for its prompt. It reads model/resolve/utils,
  output for method help, and net for `clone`.
- integrity owns the alias file hash/lock file; it reads model/resolve/utils and is
  consumed by app (route checks), builtin (the lock command), and output (`-h` Lock line).
- completion answers shell completion; it reads the builtin registry and specs.
  `builtin -> completion` (generated scripts / candidates) and
  `completion -> builtin` (command names/descriptions) is a known two-way edge;
  it is listed here rather than hidden.
- cli is the argument/route layer. It knows the builtin name table, so a
  registered first word becomes a typed route instead of being re-dispatched
  in app; it reads model for file-address splitting.
- app is the composition root: it wires cli, builtin, alias and output.
- main only calls app.
- the old ops container must not return.
"""

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"

ALLOWED = {
    "main": {"app", "cli", "i18n", "model"},
    "app": {
        "alias",
        "builtin",
        "cli",
        "file",
        "i18n",
        "integrity",
        "model",
        "outcome",
        "output",
        "resolve",
    },
    "cli": {"i18n", "model"},
    "builtin": {
        "builtin",
        "cli",
        "completion",
        "execution",
        "file",
        "i18n",
        "integrity",
        "model",
        "net",
        "outcome",
        "output",
        "resolve",
        "utils",
    },
    "file": {
        "file",
        "i18n",
        "model",
        "net",
        "output",
        "resolve",
        "utils",
    },
    "output": {"i18n", "integrity", "model", "resolve", "utils"},
    "completion": {"builtin", "completion", "file", "i18n", "model", "resolve", "utils"},
    "alias": {"alias", "execution", "i18n", "model", "outcome", "resolve"},
    "integrity": {"i18n", "integrity", "model", "resolve", "utils"},
    "outcome": {"i18n", "resolve"},
    "execution": {"execution", "i18n", "model", "utils"},
    "resolve": {"i18n", "model", "resolve", "utils"},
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
        allowed = ALLOWED.get(module)
        if allowed is None:
            violations.append(f"{path.relative_to(ROOT)}: unknown top-level module {module!r}")
            continue

        for lineno, line in enumerate(path.read_text().splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("//"):
                continue
            if re.search(r"\bmod\s+ops\b", line):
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
