"""VS Code 插件 JSON Schema 的回归测试。"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-alias.json"
TAP_SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-tap.json"
CONFIG_SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-config.json"
PACKAGE = ROOT / "extensions" / "vscode" / "package.json"
EXTENSION = ROOT / "extensions" / "vscode" / "src" / "extension.ts"


def load_schema(path=SCHEMA):
    return json.loads(path.read_text(encoding="utf-8"))




def test_schema_has_the_expected_definitions():
    schema = load_schema()

    assert schema["$schema"].startswith("http://json-schema.org/")
    for name in ("AliasFileObject", "LinkFile", "AliasObject", "PlatformMap"):
        assert name in schema["$defs"], name


def test_alias_object_accepts_paths():
    """--paths 现在可写在别名对象 / 分组上，schema 必须允许，否则编辑器会误报。"""
    paths = load_schema()["$defs"]["AliasObject"]["properties"]["--paths"]

    assert paths["type"] == "array"
    assert paths["items"] == {"type": "string"}


def test_platform_map_completes_every_platform_key():
    schema = load_schema()
    platform_map = schema["$defs"]["PlatformMap"]

    # 平台键必须写成显式 properties，编辑器才会在对象里给出候选；
    # 只挂 additionalProperties 时 JSON LS 一个键都补不出来
    assert list(platform_map["properties"]) == [
        "linux-x86_64",
        "linux-arm64",
        "darwin-x86_64",
        "darwin-arm64",
        "windows-x64",
    ]
    for key, entry in platform_map["properties"].items():
        assert entry["type"] == "string", key
        assert entry["description"], key

    # 未知键仍然只是「当前平台不匹配」，schema 不能比 byk 更严格
    assert platform_map["additionalProperties"] == {"type": "string"}


def test_var_values_may_be_a_platform_map():
    value = load_schema()["$defs"]["AliasFileObject"]["properties"]["--var"][
        "additionalProperties"
    ]["oneOf"]

    assert value[0]["type"] == "string"
    assert value[1]["$ref"] == "#/$defs/PlatformMap"







def test_command_arrays_accept_direct_exec_form():
    """`[1, program, args...]`、`[0, fragment, ...]`、`[2, alias...]` 与 `[3, alias...]` 必须被 schema 接受，三处命令数组共用一份定义。"""
    schema = load_schema()
    shell, tagged_join, direct, sequence, relative_sequence = schema["$defs"]["CommandArray"][
        "oneOf"
    ]

    assert shell["type"] == "array"
    assert shell["items"] == {"type": "string"}
    assert shell["minItems"] == 1

    assert tagged_join["type"] == "array"
    assert tagged_join["items"][0]["const"] == 0
    assert tagged_join["items"][1]["type"] == "string"
    assert tagged_join["additionalItems"]["type"] == "string"
    assert tagged_join["minItems"] == 2

    assert direct["type"] == "array"
    assert direct["items"][0]["const"] == 1
    assert direct["items"][1]["type"] == "string"
    assert direct["items"][1]["minLength"] == 1
    assert direct["additionalItems"]["type"] == "string"
    assert direct["minItems"] == 2

    assert sequence["type"] == "array"
    assert sequence["items"][0]["const"] == 2
    assert sequence["items"][1]["type"] == "string"
    assert sequence["items"][1]["minLength"] == 1
    assert sequence["additionalItems"]["type"] == "string"
    assert sequence["minItems"] == 2

    assert relative_sequence["type"] == "array"
    assert relative_sequence["items"][0]["const"] == 3
    assert relative_sequence["items"][1]["type"] == "string"
    assert relative_sequence["items"][1]["minLength"] == 1
    assert relative_sequence["additionalItems"]["type"] == "string"
    assert relative_sequence["minItems"] == 2

    ref = {"$ref": "#/$defs/CommandArray"}
    assert ref in schema["$defs"]["AliasFileObject"]["additionalProperties"]["oneOf"]
    assert ref in schema["$defs"]["AliasObject"]["properties"]["--cmd"]["oneOf"]
    assert ref in schema["$defs"]["AliasObject"]["additionalProperties"]["oneOf"]


def test_var_description_lists_all_builtin_variables():
    desc = load_schema()["$defs"]["AliasFileObject"]["properties"]["--var"]["description"]
    for name in ("${file_stem}", "${init_deps}", "${py_venv_init}", "${deps_dir}"):
        assert name in desc


def test_tap_schema_supports_current_alias_features():
    schema = load_schema(TAP_SCHEMA)

    for name in ("AliasFileObject", "AliasObject", "CommandArray", "PlatformMap"):
        assert name in schema["$defs"], name

    ref = {"$ref": "#/$defs/CommandArray"}
    assert ref in schema["$defs"]["AliasFileObject"]["additionalProperties"]["oneOf"]
    assert ref in schema["$defs"]["AliasObject"]["properties"]["--cmd"]["oneOf"]
    assert ref in schema["$defs"]["AliasObject"]["additionalProperties"]["oneOf"]

    desc = schema["$defs"]["AliasObject"]["properties"]["--desc"]["oneOf"]
    assert desc[0]["type"] == "string"
    assert desc[1]["type"] == "object"
    assert set(desc[1]["properties"]) == {"zh", "en"}

    var_desc = schema["$defs"]["AliasFileObject"]["properties"]["--var"]["description"]
    for name in ("${file_stem}", "${init_deps}"):
        assert name in var_desc


def test_config_schema_uses_current_path_and_settings():
    schema = load_schema(CONFIG_SCHEMA)

    assert "~/.byk/cli/byk.config.json" in schema["description"]
    assert schema["properties"]["lang"]["enum"] == ["auto", "en", "zh"]
    assert schema["properties"]["alias"]["properties"]["base"]["type"] == "string"
    assert schema["properties"]["net"]["properties"]["github"]["enum"] == [
        "direct",
        "ghproxy",
    ]
