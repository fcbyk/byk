"""测试用的极简 YAML 读取器，只覆盖 serde_yaml 写出的块状子集。

CI 只安装 pytest，不引入 PyYAML；测试只需要拿回映射、列表和标量做结构断言。
"""

import json
import re


def loads(text):
    stripped = text.strip()
    if stripped.startswith(("{", "[")):
        try:
            return json.loads(stripped)
        except json.JSONDecodeError:
            pass
    lines = []
    for raw in text.splitlines():
        stripped = raw.strip()
        if not stripped or stripped in ("---", "..."):
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        lines.append((indent, stripped))
    if not lines:
        return None
    if len(lines) == 1:
        single = lines[0][1]
        if single in ("{}", "[]") or (": " not in single and not single.endswith(":")):
            return _scalar(single)
    value, index = _block(lines, 0, lines[0][0])
    if index != len(lines):
        raise ValueError(f"unexpected trailing YAML line: {lines[index]!r}")
    return value


def _block(lines, index, indent):
    if lines[index][1].startswith("-"):
        result = []
        while (
            index < len(lines)
            and lines[index][0] == indent
            and lines[index][1].startswith("-")
        ):
            rest = lines[index][1][1:].strip()
            index += 1
            if rest:
                result.append(_scalar(rest))
            else:
                value, index = _block(lines, index, lines[index][0])
                result.append(value)
        return result, index

    result = {}
    while index < len(lines) and lines[index][0] == indent:
        line = lines[index][1]
        if line.startswith("-"):
            break
        key, sep, rest = line.partition(":")
        if not sep:
            raise ValueError(f"expected a mapping entry: {line!r}")
        key = _scalar(key.strip())
        rest = rest.strip()
        index += 1
        if rest:
            result[key] = _scalar(rest)
        elif (
            index < len(lines)
            and (
                lines[index][0] > indent
                or (lines[index][0] == indent and lines[index][1].startswith("-"))
            )
        ):
            value, index = _block(lines, index, lines[index][0])
            result[key] = value
        else:
            result[key] = None
    return result, index


def _scalar(token):
    if token == "{}":
        return {}
    if token == "[]":
        return []
    if token in ("null", "~"):
        return None
    if token == "true":
        return True
    if token == "false":
        return False
    if token.startswith('"') and token.endswith('"'):
        return json.loads(token)
    if token.startswith("'") and token.endswith("'"):
        return token[1:-1].replace("''", "'")
    if re.fullmatch(r"-?\d+", token):
        return int(token)
    return token
