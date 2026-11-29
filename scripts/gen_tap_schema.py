"""Generate the VS Code schema for `byk.tap.json`.

The tap schema reuses `AliasFileObject` from `byk-alias.json`. VSCode may not
resolve a cross-file ``$ref`` reliably (the alias schema declares an https
``$id``), so the generated file embeds the `$defs` and stays self-contained.

Run without arguments to rewrite the schema; pass ``--check`` to verify the
committed copy is current.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ALIAS_SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-alias.json"
TAP_SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-tap.json"


def build(alias: dict) -> dict:
    return {
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$id": "https://cli.fcbyk.com/schemas/byk-tap.json",
        "title": "byk CLI Tap Index",
        "description": "Schema for byk.tap.json tap indexes",
        "type": "object",
        "properties": {
            "$description": {
                "description": "tap 仓库说明；$ 开头的键是元数据，不参与 key 查找。",
                "type": "string",
            }
        },
        "patternProperties": {"^\\$": {}},
        "additionalProperties": {
            "oneOf": [
                {
                    "type": "string",
                    "minLength": 1,
                    "description": "指向别名文件的相对路径、绝对路径或 http(s) URL。",
                },
                {"$ref": "#/$defs/AliasFileObject"},
            ]
        },
        "$defs": alias["$defs"],
    }


def render(schema: dict) -> str:
    return json.dumps(schema, indent=2, ensure_ascii=False) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    alias = json.loads(ALIAS_SCHEMA.read_text(encoding="utf-8"))
    text = render(build(alias))

    if args.check:
        current = TAP_SCHEMA.read_text(encoding="utf-8") if TAP_SCHEMA.exists() else ""
        if current != text:
            print(f"{TAP_SCHEMA} is out of date; run python3 scripts/gen_tap_schema.py")
            return 1
        return 0

    TAP_SCHEMA.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
