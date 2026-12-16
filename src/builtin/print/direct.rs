//! 只有一种形态的两个请求：注册脚本与补全候选。
//!
//! 它们的中文读者是 shell 函数与脚本，不是人。`candidates` 收到的每个词都可能是
//! 正在补的那个词——`--json` 在这里只是一个候选，永远不当开关看。

use crate::completion;
use crate::i18n::tr;
use crate::model::PathLayout;

pub(super) fn completion(args: &[String]) -> Result<i32, String> {
    let shell = match args {
        [shell] => shell,
        [] => {
            return Err(tr!(
                "missing <shell> (zsh|bash|fish|powershell)",
                "缺少 <shell>（zsh|bash|fish|powershell）"
            )
            .to_string());
        }
        _ => {
            return Err(tr!(
                "too many arguments (expected <shell>)",
                "参数过多（应为 <shell>）"
            )
            .to_string());
        }
    };

    completion::generate(shell);
    Ok(0)
}

pub(super) fn candidates(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let mut with_descriptions = false;
    let mut after_space = false;
    let mut delegate = false;
    let mut words = args;
    while let Some((flag, rest)) = words.split_first() {
        match flag.as_str() {
            "--with-descriptions" => with_descriptions = true,
            "--after-space" => after_space = true,
            "--delegate" => delegate = true,
            _ => break,
        }
        words = rest;
    }

    if after_space {
        // 末尾补空词 = 光标在空格后；5.1 传不了空参数，只能由调用方声明
        let mut words = words.to_vec();
        words.push(String::new());
        completion::complete(&words, layout, with_descriptions, delegate);
    } else {
        completion::complete(words, layout, with_descriptions, delegate);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_print_direct")
    }

    #[test]
    fn completion_needs_one_shell() {
        assert!(completion(&[]).unwrap_err().contains("missing"));
        assert!(
            completion(&["zsh".to_string(), "bash".to_string()])
                .unwrap_err()
                .contains("too many")
        );
    }

    #[test]
    fn candidates_treat_dash_dash_json_as_a_word() {
        // 正在补 `--json` 时，它必须原样传给后台，而不是被当成开关
        let code = candidates(&["--json".to_string()], &layout()).unwrap();
        assert_eq!(code, 0);
    }
}
