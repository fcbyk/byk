"""VS Code 插件 JSON Schema 的回归测试。"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-alias.json"
PACKAGE = ROOT / "extensions" / "vscode" / "package.json"
EXTENSION = ROOT / "extensions" / "vscode" / "src" / "extension.ts"


def load_schema():
    return json.loads(SCHEMA.read_text(encoding="utf-8"))




def test_schema_has_the_expected_definitions():
    schema = load_schema()

    assert schema["$schema"].startswith("http://json-schema.org/")
    for name in ("AliasFileObject", "LinkFile", "AliasObject", "PlatformMap"):
        assert name in schema["$defs"], name


def test_alias_object_accepts_paths():
    """_paths 现在可写在别名对象 / 分组上，schema 必须允许，否则编辑器会误报。"""
    paths = load_schema()["$defs"]["AliasObject"]["properties"]["_paths"]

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
    value = load_schema()["$defs"]["AliasFileObject"]["properties"]["_var"][
        "additionalProperties"
    ]["oneOf"]

    assert value[0]["type"] == "string"
    assert value[1]["$ref"] == "#/$defs/PlatformMap"


def test_package_validates_yaml_alias_files():
    package = json.loads(PACKAGE.read_text(encoding="utf-8"))
    contributes = package["contributes"]

    assert contributes["yamlValidation"] == [
        {
            "fileMatch": ["*.byk.yml", ".byk.yml"],
            "url": "./schemas/byk-alias.json",
        }
    ]
    assert [entry["fileMatch"] for entry in contributes["jsonValidation"]] == [
        "**/byk.config.json",
        "**/byk.tap.json",
    ]

def test_known_metadata_fields_are_excluded_from_catch_all_patterns():
    """YAML 语言服务会把 additionalProperties 的类型混进已知字段的值补全。

    用 patternProperties 排除已知元数据字段、additionalProperties=false，
    既保持校验等价，又让 _mode 等字段的值补全只剩自己的枚举/布尔类型。
    """
    schema = load_schema()
    known = {
        "AliasFileObject": ["_private", "_clone", "_cwd", "_mode", "_paths", "_var"],
        "AliasObject": [
            "_cmd",
            "_private",
            "_clone",
            "_cwd",
            "_mode",
            "_paths",
            "_desc",
            "_recursive",
        ],
    }
    for def_name, fields in known.items():
        definition = schema["$defs"][def_name]
        assert definition["additionalProperties"] is False
        assert len(definition["patternProperties"]) == 1
        pattern = re.compile(next(iter(definition["patternProperties"])))
        for field in fields:
            assert not pattern.match(field), (def_name, field)
        assert pattern.match("build")
        assert pattern.match("_custom")

