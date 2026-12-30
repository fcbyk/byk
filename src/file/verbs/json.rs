//! `json` 的选项解析。

use crate::file::io::path::Target;
use crate::i18n::tr;
use crate::model::PathLayout;
use imp::Mode;

pub(crate) fn run(
    target: &Target,
    args: &[String],
    layout: &PathLayout,
) -> Result<Vec<u8>, String> {
    imp::apply(target, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Checked),
        [flag] if flag == "--expand" => Ok(Mode::Expand),
        [flag] if flag == "--no-check" => Ok(Mode::NoCheck),
        _ if args.iter().any(|arg| arg == "--expand")
            && args.iter().any(|arg| arg == "--no-check") =>
        {
            Err(tr!(
                "--expand and --no-check cannot be combined",
                "--expand 与 --no-check 不能同时使用"
            )
            .to_string())
        }
        _ => Err(tr!(
            "json accepts only --expand or --no-check",
            "json 只接受 --expand 或 --no-check"
        )
        .to_string()),
    }
}

mod imp {
    //! `json`：输出别名文件；`--expand` 展开文件级变量。

    use crate::i18n::{tr, trf};
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use colored::Colorize;
    use serde_json::Value;

    use crate::file::io::path::{Target, not_found_message};
    use crate::model::PathLayout;
    use crate::resolve::{describe_issue, expand_document};
    use crate::utils::json;

    pub(crate) fn apply(
        target: &Target,
        mode: Mode,
        layout: &PathLayout,
    ) -> Result<Vec<u8>, String> {
        let path = target.path.clone();

        // 读操作跟随符号链接；目录和其他特殊文件不读取，避免阻塞或输出无关内容。
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(not_found_message(target, layout, "json"));
            }
            Err(e) => {
                return Err(trf!(
                    "Failed to inspect {}: {}",
                    "检查 {} 失败：{}",
                    path.display(),
                    e
                ));
            }
        };

        if metadata.is_dir() {
            return Err(trf!(
                "Refusing to read directory: {}",
                "拒绝读取目录：{}",
                path.display()
            ));
        }
        if !metadata.is_file() {
            return Err(trf!(
                "Not a regular file: {}",
                "不是普通文件：{}",
                path.display()
            ));
        }

        let content = fs::read(&path).map_err(|e| {
            trf!(
                "Failed to read {}: {}",
                "读取 {} 失败：{}",
                path.display(),
                e
            )
        })?;

        // 不校验模式：字节原样输出，连非法 UTF-8 也不拦。
        if matches!(mode, Mode::NoCheck) {
            return Ok(content);
        }

        let mut value: Value = serde_json::from_slice(&content).map_err(|e| {
            trf!(
                "Invalid JSON in {}: {}",
                "{} 里的 JSON 无效：{}",
                path.display(),
                e
            )
        })?;

        // 校验模式只解析、不重新序列化：输出精确的原始字节。
        if matches!(mode, Mode::Checked) {
            return Ok(content);
        }

        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let issues = expand_document(&mut value, &layout.root_dir, &cwd, &path);

        for issue in issues {
            eprintln!(
                "{}",
                trf!(
                    "{} {} in {}",
                    "{} {}，位于 {}",
                    tr!("Warning:", "警告：").yellow(),
                    describe_issue(&issue),
                    path.display()
                )
            );
        }

        Ok(json::pretty_line(&value)?.into_bytes())
    }

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Mode {
        Checked,
        NoCheck,
        Expand,
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::file::scope::Scope;
        use std::fs;

        fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
            PathLayout::from_dirs(
                temp.path().to_path_buf(),
                temp.path().join(".byk").join("alias"),
            )
        }

        fn write_file(layout: &PathLayout, stem: &str, content: &str) -> std::path::PathBuf {
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join(format!("{}.byk.json", stem));
            fs::write(&path, content).unwrap();
            path
        }

        #[test]
        fn outputs_exact_raw_bytes() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = "{\n  \"z\": \"echo z\",\n  \"a\": \"echo a\"\n}";
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap();

            assert_eq!(output, raw.as_bytes());
        }

        #[test]
        fn keeps_existing_trailing_newline() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = "{\"a\": \"echo a\"}\n";
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap();

            assert_eq!(output, raw.as_bytes());
        }

        #[test]
        fn link_file_is_output_as_is() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = "\"shared.byk.json\"\n";
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap();

            assert_eq!(output, raw.as_bytes());
        }

        #[test]
        fn expand_substitutes_vars_and_removes_var_block() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = r#"{"--var":{"TOOLS":"${byk_dir}/tools"},"build":"cd ${file_dir} && ${TOOLS}/build.sh"}"#;
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Expand,
                &layout,
            )
            .unwrap();
            let value: Value = serde_json::from_slice(&output).unwrap();

            assert!(value.get("--var").is_none());
            let expected = format!(
                "cd {} && {}/tools/build.sh",
                layout.alias_dir().display(),
                layout.root_dir.display()
            );
            assert_eq!(value["build"], serde_json::json!(expected));
            assert!(output.ends_with(b"\n"));
        }

        #[test]
        fn expand_works_for_link_file_without_following() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = r#""${byk_dir}/shared.byk.json""#;
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Expand,
                &layout,
            )
            .unwrap();
            let value: Value = serde_json::from_slice(&output).unwrap();

            assert_eq!(
                value,
                serde_json::json!(format!("{}/shared.byk.json", layout.root_dir.display()))
            );
        }

        #[test]
        fn invalid_json_is_an_error_with_location() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            write_file(&layout, "ops", "{not json");

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Invalid JSON in "));
            assert!(err.contains("line 1"));
        }

        #[test]
        fn missing_file_is_an_error() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("File not found:"));
        }

        #[test]
        fn directory_is_refused() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = layout.alias_dir().join("ops.byk.json");
            fs::create_dir_all(&path).unwrap();

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap_err();

            assert!(err.contains("Refusing to read directory"));
        }

        #[test]
        fn no_check_outputs_invalid_json_as_is() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let raw = "{not json";
            write_file(&layout, "ops", raw);

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::NoCheck,
                &layout,
            )
            .unwrap();

            assert_eq!(output, raw.as_bytes());
        }

        #[test]
        fn no_check_outputs_non_utf8_bytes() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let raw = vec![0xff, 0xfe, b'{'];
            fs::write(layout.alias_dir().join("ops.byk.json"), &raw).unwrap();

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::NoCheck,
                &layout,
            )
            .unwrap();

            assert_eq!(output, raw);
        }

        #[cfg(unix)]
        #[test]
        fn follows_symlink_for_reading() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{\"a\": \"echo a\"}\n").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();

            let output = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                Mode::Checked,
                &layout,
            )
            .unwrap();

            assert_eq!(output, b"{\"a\": \"echo a\"}\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn defaults_to_checked() {
        assert!(matches!(parse_args(&[]), Ok(Mode::Checked)));
    }

    #[test]
    fn expand_and_no_check_cannot_be_combined() {
        assert_eq!(
            parse_args(&args(&["--expand", "--no-check"])).unwrap_err(),
            "--expand and --no-check cannot be combined"
        );
    }

    #[test]
    fn arguments_are_rejected() {
        assert_eq!(
            parse_args(&args(&["--pretty"])).unwrap_err(),
            "json accepts only --expand or --no-check"
        );
    }
}
