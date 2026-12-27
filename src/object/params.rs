//! 对象函数的参数表与解析：位置参数、`name=value` 命名参数与 `...args` 剩余参数。
//!
//! 解析在 dispatch 里统一完成：参数表由函数签名决定，解析器不区分函数类别。
//! 固定签名函数支持 `name=value` 命名参数（只匹配已声明的普通参数，未声明的标识符=报未知参数）；
//! 含剩余参数的函数只按位置传值，不解析命名参数，`...args` 收下其余 token 原样不改。
//! `--` 不属于对象模式语义，只按普通 token 处理。

use crate::i18n::trf;

/// 一个函数参数。
pub(crate) struct Param {
    pub(crate) name: &'static str,
    /// 类型显示片段，如 `string`、`text | json`、`zh | en | auto`。
    pub(crate) ty: &'static str,
    /// 可选但无默认值：显示成 `name?: ty`，省略时解析结果里没有值。
    pub(crate) optional: bool,
    /// 默认值：显示成 `name: ty = default`，省略时解析结果填入该值。
    pub(crate) default: Option<&'static str>,
    /// 剩余参数：显示成 `...name: ty`，只能是最后一个，收下其余位置 token。
    pub(crate) rest: bool,
}

impl Param {
    pub(crate) const fn required(name: &'static str, ty: &'static str) -> Self {
        Self {
            name,
            ty,
            optional: false,
            default: None,
            rest: false,
        }
    }

    pub(crate) const fn optional(name: &'static str, ty: &'static str) -> Self {
        Self {
            name,
            ty,
            optional: true,
            default: None,
            rest: false,
        }
    }

    pub(crate) const fn with_default(
        name: &'static str,
        ty: &'static str,
        default: &'static str,
    ) -> Self {
        Self {
            name,
            ty,
            optional: true,
            default: Some(default),
            rest: false,
        }
    }

    pub(crate) const fn rest(name: &'static str, ty: &'static str) -> Self {
        Self {
            name,
            ty,
            optional: true,
            default: None,
            rest: true,
        }
    }
}

/// 零参数函数的参数表。
pub(crate) const NO_PARAMS: &[Param] = &[];

/// 解析后的参数：普通参数按名字取值，剩余参数取原始 token。
pub(crate) struct Parsed {
    params: &'static [Param],
    values: Vec<Option<String>>,
    rest: Vec<String>,
}

impl Parsed {
    /// 取一个普通参数；未提供且无默认值时返回 `None`。
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        let index = self.params.iter().position(|param| param.name == name)?;
        self.values[index].as_deref()
    }

    /// 取必填或带默认值的普通参数（解析后一定存在）。
    pub(crate) fn value(&self, name: &str) -> &str {
        self.get(name)
            .unwrap_or_else(|| panic!("parameter {name:?} is required or has a default"))
    }

    /// 剩余参数收下的原始 token。
    pub(crate) fn rest(&self) -> &[String] {
        &self.rest
    }
}

/// 按参数表解析 `args`；`path` 是规范全名（如 `cli.alias.domain.add`），只用于报错。
pub(crate) fn parse(
    path: &str,
    params: &'static [Param],
    args: &[String],
) -> Result<Parsed, String> {
    let rest_index = params.iter().position(|param| param.rest);
    let named = &params[..rest_index.unwrap_or(params.len())];

    if rest_index.is_some() {
        // 含剩余参数：只按位置传值，不解析 name=value。
        let mut values: Vec<Option<String>> = vec![None; named.len()];
        let mut rest: Vec<String> = Vec::new();
        for (index, token) in args.iter().enumerate() {
            if index < named.len() {
                values[index] = Some(token.clone());
            } else {
                rest.push(token.clone());
            }
        }
        finish(path, named, &mut values)?;
        return Ok(Parsed {
            params: named,
            values,
            rest,
        });
    }

    let mut values: Vec<Option<String>> = vec![None; named.len()];
    let mut positional: Vec<&str> = Vec::new();

    for token in args {
        if let Some((key, value)) = split_named(token) {
            if let Some(index) = named.iter().position(|param| param.name == key) {
                if values[index].is_some() {
                    return Err(duplicate_parameter(path, key));
                }
                values[index] = Some(value.to_string());
                continue;
            }
            if !named.is_empty() {
                return Err(unknown_parameter(path, key, named));
            }
        }
        positional.push(token.as_str());
    }

    // 位置 token 按声明顺序填入尚未被命名指定的普通参数。
    let mut positional_iter = positional.into_iter();
    for slot in values.iter_mut() {
        if slot.is_none()
            && let Some(token) = positional_iter.next()
        {
            *slot = Some(token.to_string());
        }
    }
    let leftover: Vec<String> = positional_iter.map(str::to_string).collect();

    if named.is_empty() {
        if !leftover.is_empty() {
            return Err(no_arguments(path, &leftover));
        }
    } else if !leftover.is_empty() {
        return Err(too_many_arguments(path, named, &leftover));
    }

    finish(path, named, &mut values)?;
    Ok(Parsed {
        params: named,
        values,
        rest: Vec::new(),
    })
}

/// 校验必填参数，并把未提供的默认值填进槽位。
fn finish(path: &str, named: &[Param], values: &mut [Option<String>]) -> Result<(), String> {
    let missing: Vec<&str> = named
        .iter()
        .zip(values.iter())
        .filter(|(param, value)| value.is_none() && !param.optional)
        .map(|(param, _)| param.name)
        .collect();
    if !missing.is_empty() {
        return Err(missing_parameters(path, &missing));
    }
    for (index, param) in named.iter().enumerate() {
        if values[index].is_none()
            && let Some(default) = param.default
        {
            values[index] = Some(default.to_string());
        }
    }
    Ok(())
}

/// `name=value` 形态：按第一个 `=` 拆，左边必须是标识符。
pub(crate) fn split_named(token: &str) -> Option<(&str, &str)> {
    let (key, value) = token.split_once('=')?;
    is_identifier(key).then_some((key, value))
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn unknown_parameter(path: &str, name: &str, named: &[Param]) -> String {
    let available: Vec<&str> = named.iter().map(|param| param.name).collect();
    trf!(
        "Unknown parameter: {} (on {})\nAvailable parameters: {}",
        "未知参数：{}（在 {} 上）\n可用参数：{}",
        name,
        path,
        available.join(", ")
    )
}

fn duplicate_parameter(path: &str, name: &str) -> String {
    trf!(
        "Parameter {} given twice (on {})",
        "参数 {} 重复（在 {} 上）",
        name,
        path
    )
}

fn missing_parameters(path: &str, missing: &[&str]) -> String {
    trf!(
        "{} is missing required parameters: {}",
        "{} 缺少必填参数：{}",
        path,
        missing.join(", ")
    )
}

fn format_extras(extras: &[String]) -> String {
    extras
        .iter()
        .map(|extra| format!("{extra:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn no_arguments(path: &str, extras: &[String]) -> String {
    trf!(
        "{} takes no arguments, got {}",
        "{} 不接受参数，多出 {}",
        path,
        format_extras(extras)
    )
}

fn too_many_arguments(path: &str, named: &[Param], extras: &[String]) -> String {
    let names: Vec<&str> = named.iter().map(|param| param.name).collect();
    let names = names.join(", ");
    let extras = format_extras(extras);
    if named.len() == 1 {
        trf!(
            "{} takes at most 1 argument ({}), got extra {}",
            "{} 最多接受 1 个参数（{}），多出 {}",
            path,
            names,
            extras
        )
    } else {
        trf!(
            "{} takes at most {} arguments ({}), got extra {}",
            "{} 最多接受 {} 个参数（{}），多出 {}",
            path,
            named.len(),
            names,
            extras
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMS: &[Param] = &[
        Param::required("name", "string"),
        Param::optional("path", "string"),
        Param::with_default("merge", "boolean", "false"),
    ];
    const REST_PARAMS: &[Param] = &[Param::rest("args", "string[]")];
    const MIXED_PARAMS: &[Param] = &[
        Param::required("x", "string"),
        Param::rest("args", "string[]"),
    ];
    const NO_REST: &[Param] = &[Param::required("first", "string")];

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn parse_ok(params: &'static [Param], values: &[&str]) -> Parsed {
        parse("cli.test", params, &args(values)).unwrap()
    }

    #[test]
    fn positionals_fill_parameters_in_order() {
        let parsed = parse_ok(PARAMS, &["proj", "~/proj"]);
        assert_eq!(parsed.value("name"), "proj");
        assert_eq!(parsed.get("path"), Some("~/proj"));
        assert_eq!(parsed.value("merge"), "false");
        assert!(parsed.rest().is_empty());
    }

    #[test]
    fn named_arguments_can_appear_anywhere_and_positionals_fill_the_rest() {
        let parsed = parse_ok(PARAMS, &["merge=true", "proj", "~/proj"]);
        assert_eq!(parsed.value("name"), "proj");
        assert_eq!(parsed.get("path"), Some("~/proj"));
        assert_eq!(parsed.value("merge"), "true");

        let parsed = parse_ok(PARAMS, &["proj", "path=~/x"]);
        assert_eq!(parsed.value("name"), "proj");
        assert_eq!(parsed.get("path"), Some("~/x"));
    }

    #[test]
    fn named_arguments_reserve_their_slots() {
        // 位置参数只填尚未被命名指定的槽位：path 命名后，位置 proj 填 name。
        let parsed = parse_ok(PARAMS, &["path=~/p", "proj"]);
        assert_eq!(parsed.value("name"), "proj");
        assert_eq!(parsed.get("path"), Some("~/p"));
        assert_eq!(parsed.value("merge"), "false");
    }

    #[test]
    fn values_keep_equals_signs_after_the_first_one() {
        let parsed = parse_ok(PARAMS, &["name=aaa=bbb"]);
        assert_eq!(parsed.value("name"), "aaa=bbb");
        let parsed = parse_ok(PARAMS, &["name=xxx=1+1=2"]);
        assert_eq!(parsed.value("name"), "xxx=1+1=2");
    }

    #[test]
    fn double_dash_is_an_ordinary_positional_token() {
        let parsed = parse_ok(PARAMS, &["--", "x"]);
        assert_eq!(parsed.value("name"), "--");
        assert_eq!(parsed.get("path"), Some("x"));
    }

    #[test]
    fn non_identifier_left_sides_stay_positional() {
        let parsed = parse_ok(PARAMS, &["/tmp/a=b"]);
        assert_eq!(parsed.value("name"), "/tmp/a=b");
        let parsed = parse_ok(PARAMS, &["=x"]);
        assert_eq!(parsed.value("name"), "=x");
    }

    #[test]
    fn rest_parameters_capture_everything_verbatim() {
        let parsed = parse_ok(REST_PARAMS, &["--proxy=http://x", "-h", "a=b", "--"]);
        assert_eq!(
            parsed.rest(),
            &args(&["--proxy=http://x", "-h", "a=b", "--"])
        );
        let parsed = parse_ok(REST_PARAMS, &["--", "--help"]);
        assert_eq!(parsed.rest(), &args(&["--", "--help"]));
    }

    #[test]
    fn rest_functions_are_positional_only() {
        let parsed = parse_ok(MIXED_PARAMS, &["aaa", "hello", "www"]);
        assert_eq!(parsed.value("x"), "aaa");
        assert_eq!(parsed.rest(), &args(&["hello", "www"]));

        // 不解析等号：x=aaa 只是第一个位置值，x=bbb 原样进剩余参数。
        let parsed = parse_ok(MIXED_PARAMS, &["x=aaa", "hello", "x=bbb"]);
        assert_eq!(parsed.value("x"), "x=aaa");
        assert_eq!(parsed.rest(), &args(&["hello", "x=bbb"]));

        let parsed = parse_ok(MIXED_PARAMS, &["aaa"]);
        assert!(parsed.rest().is_empty());

        assert_eq!(
            parse("cli.test", MIXED_PARAMS, &args(&[])).err().unwrap(),
            "cli.test is missing required parameters: x"
        );
    }

    #[test]
    fn unknown_identifier_equals_is_an_error_without_rest() {
        assert_eq!(
            parse("cli.test", PARAMS, &args(&["nmae=proj"]))
                .err()
                .unwrap(),
            "Unknown parameter: nmae (on cli.test)\nAvailable parameters: name, path, merge"
        );
        assert_eq!(
            parse("cli.test", NO_REST, &args(&["b=x"])).err().unwrap(),
            "Unknown parameter: b (on cli.test)\nAvailable parameters: first"
        );
        let parsed = parse_ok(REST_PARAMS, &["a=b"]);
        assert_eq!(parsed.rest(), &args(&["a=b"]));
    }

    #[test]
    fn duplicate_named_parameters_are_rejected() {
        assert_eq!(
            parse("cli.test", PARAMS, &args(&["name=a", "name=b"]))
                .err()
                .unwrap(),
            "Parameter name given twice (on cli.test)"
        );
    }

    #[test]
    fn missing_and_extra_arguments_use_uniform_messages() {
        assert_eq!(
            parse("cli.test", PARAMS, &[]).err().unwrap(),
            "cli.test is missing required parameters: name"
        );
        assert_eq!(
            parse("cli.test", PARAMS, &args(&["a", "b", "true", "x", "y"]))
                .err()
                .unwrap(),
            "cli.test takes at most 3 arguments (name, path, merge), got extra \"x\", \"y\""
        );
        assert_eq!(
            parse("cli.test", NO_REST, &args(&["a", "b"]))
                .err()
                .unwrap(),
            "cli.test takes at most 1 argument (first), got extra \"b\""
        );
    }

    #[test]
    fn zero_argument_functions_list_every_extra_token() {
        assert_eq!(
            parse("cli.help", NO_PARAMS, &args(&["-h"])).err().unwrap(),
            "cli.help takes no arguments, got \"-h\""
        );
        assert_eq!(
            parse("cli.help", NO_PARAMS, &args(&["foo=bar"]))
                .err()
                .unwrap(),
            "cli.help takes no arguments, got \"foo=bar\""
        );
        assert_eq!(
            parse("cli.help", NO_PARAMS, &args(&["a", "b"]))
                .err()
                .unwrap(),
            "cli.help takes no arguments, got \"a\", \"b\""
        );
        assert_eq!(
            parse("cli.help", NO_PARAMS, &args(&["--"])).err().unwrap(),
            "cli.help takes no arguments, got \"--\""
        );
    }
}
