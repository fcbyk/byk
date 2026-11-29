"""VS Code 插件 JSON Schema 的回归测试。

`$deps.files[].src` 允许 `${VAR}` 开头的地址、绝对本地路径与相对文件所在目录
的路径。schema 只做提示，不能比 byk 本身更严格，否则合法的声明会在编辑器里
报「与模式不匹配」。
"""

import importlib.util
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-alias.json"
TAP_SCHEMA = ROOT / "extensions" / "vscode" / "schemas" / "byk-tap.json"
PACKAGE = ROOT / "extensions" / "vscode" / "package.json"
GENERATOR = ROOT / "scripts" / "gen_tap_schema.py"
EXTENSION = ROOT / "extensions" / "vscode" / "src" / "extension.ts"


def load_schema():
    return json.loads(SCHEMA.read_text(encoding="utf-8"))


def load_tap_schema():
    return json.loads(TAP_SCHEMA.read_text(encoding="utf-8"))


def load_generator():
    spec = importlib.util.spec_from_file_location("gen_tap_schema", GENERATOR)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def src_patterns(schema):
    """对象写法的 src，以及字符串简写那条。"""
    object_form = schema["$defs"]["DepFileEntry"]["properties"]["src"]
    shorthand = schema["$defs"]["AliasFileObject"]["properties"]["$deps"][
        "properties"
    ]["files"]["items"]["oneOf"][0]
    return [object_form["pattern"], shorthand["pattern"]]


def test_schema_is_valid_json_with_deps_definitions():
    schema = load_schema()

    assert schema["$schema"].startswith("http://json-schema.org/")
    for name in ("AliasFileObject", "LinkFile", "AliasObject", "DepFileEntry"):
        assert name in schema["$defs"], name


def test_src_accepts_http_variables_and_relative_paths():
    for pattern in src_patterns(load_schema()):
        regex = re.compile(pattern)
        for value in (
            "https://example.com/tool.tar.gz",
            "http://example.com/tool",
            "${url}",
            "${github}/lansend-darwin-arm64.tar.gz",
            "./tool",
            "../hhh.js",
            "bin/tool",
            "tool",
        ):
            assert regex.search(value), f"{value!r} 被 {pattern} 拒绝"


def test_src_accepts_local_paths_but_not_other_filesystem_forms():
    for pattern in src_patterns(load_schema()):
        regex = re.compile(pattern)
        for value in ("/abs/tool", "C:/tool"):
            assert regex.search(value), f"{value!r} 被 {pattern} 拒绝"
        for value in ("~/tool", "ftp://example.com/a"):
            assert not regex.search(value), f"{value!r} 不该被 {pattern} 接受"


def test_alias_object_accepts_paths():
    """$paths 现在可写在别名对象 / 分组上，schema 必须允许，否则编辑器会误报。"""
    paths = load_schema()["$defs"]["AliasObject"]["properties"]["$paths"]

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
    value = load_schema()["$defs"]["AliasFileObject"]["properties"]["$var"][
        "additionalProperties"
    ]["oneOf"]

    assert value[0]["type"] == "string"
    assert value[1]["$ref"] == "#/$defs/PlatformMap"


def test_deps_has_no_base_and_src_accepts_local_paths():
    deps = load_schema()["$defs"]["AliasFileObject"]["properties"]["$deps"]
    assert "base" not in deps["properties"]

    patterns = [
        deps["properties"]["files"]["items"]["oneOf"][0]["pattern"],
        load_schema()["$defs"]["DepFileEntry"]["properties"]["src"]["pattern"],
    ]
    for pattern in patterns:
        regex = re.compile(pattern)
        # URL、变量开头、绝对本地路径（Unix / 盘符）与相对路径都放行
        for value in (
            "https://example.com/x.js",
            "${CDN}/x.js",
            "/Users/coke/proj/tool",
            "D:/proj/tool",
            "./tool",
            "bin/tool",
            "../hhh.js",
        ):
            assert regex.search(value), value
        # ~、反斜杠、非 http(s) scheme 仍然提示
        for value in ("~/x", "a\\b", "ftp://e.com/x"):
            assert not regex.search(value), value


def test_tap_schema_matches_the_generator():
    module = load_generator()
    generated = module.build(load_schema())

    assert load_tap_schema() == generated
    assert TAP_SCHEMA.read_text(encoding="utf-8") == module.render(generated)


def test_tap_schema_accepts_pointers_and_inline_objects():
    schema = load_tap_schema()
    value = schema["additionalProperties"]["oneOf"]

    assert value[0]["type"] == "string"
    assert value[1]["$ref"] == "#/$defs/AliasFileObject"
    assert "AliasFileObject" in schema["$defs"]
    # $ 开头的键是 tap 元数据，不能落进 value 的 oneOf 校验
    assert schema["patternProperties"] == {"^\\$": {}}


def test_vscode_maps_and_completes_the_tap_schema():
    package = json.loads(PACKAGE.read_text(encoding="utf-8"))
    assert {
        "fileMatch": "**/byk.tap.json",
        "url": "./schemas/byk-tap.json",
    } in package["contributes"]["jsonValidation"]

    # 内联对象里的 $cwd / $paths 也要有路径补全
    assert "**/byk.tap.json" in EXTENSION.read_text(encoding="utf-8")
