//! `byk -c tap`：把一个别名文件注册为 tap。
//!
//! 一个 tap 就是一个已注册的别名文件：名字 + 绝对路径，记在
//! `byk.config.json` 的 `taps` 字段里，不复制文件。只有 tap 过的文件才进
//! 合并空间；裸调用列出已有的 tap。

use std::fs;
use std::path::Path;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::model::taps;
use crate::resolve::{resolve_alias_file_path, validate_filename};
use crate::utils::io::write_stdout;
use crate::utils::path::canonical;

const USAGE: Text = Text::new(
    "byk -c tap              list registered taps\nbyk -c tap <name> <file> register an alias file as a tap\nbyk -c untap <name>      unregister a tap",
    "byk -c tap              列出已注册的 tap\nbyk -c tap <名称> <文件>  把一个别名文件注册为 tap\nbyk -c untap <名称>      注销一个 tap",
);

/// 补全说明：本命令的选项与参数位。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "-h" | "--help" => Some(tr!("Show this help", "显示此帮助")),
        "<name>" => Some(tr!("Tap name", "tap 名称")),
        "<file>" => Some(tr!(
            "Alias file (dir, ./path, or absolute)",
            "别名文件（目录、./ 相对路径或绝对路径）"
        )),
        _ => None,
    }
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    match args {
        [] => list(layout),
        [flag] if flag == "-h" || flag == "--help" => write_stdout(USAGE.get().as_bytes()),
        [name, file] => register(layout, name, file),
        _ => Err(tr!(
            "tap takes a name and an alias file\nHint: `byk -c tap <name> <file>`; bare `byk -c tap` lists taps",
            "tap 需要一个名称和一个别名文件\n提示：byk -c tap <名称> <文件>；裸调用 byk -c tap 列出已有 tap"
        )
        .to_string()),
    }
}

/// 列出已有的 tap：名字对齐 + 绝对路径，指向缺失的标注出来。
pub(crate) fn list(layout: &PathLayout) -> Result<(), String> {
    let registry = taps::load(&layout.config_path());
    if registry.is_empty() {
        return write_stdout(
            format!(
                "{}\n",
                tr!(
                    "No taps registered\nHint: `byk -c tap <name> <alias file>` registers one",
                    "还没有注册任何 tap\n提示：byk -c tap <名称> <别名文件> 注册一个"
                )
            )
            .as_bytes(),
        );
    }

    let missing = tr!("  (missing)", "  （缺失）");
    let width = registry.keys().map(String::len).max().unwrap_or(0);
    let mut text = String::new();
    for (name, path) in &registry {
        let marker = if path.is_file() { "" } else { missing };
        text.push_str(&format!("{:<width$}  {}{}\n", name, path.display(), marker));
    }
    write_stdout(text.as_bytes())
}

fn register(layout: &PathLayout, name: &str, file: &str) -> Result<(), String> {
    if name.is_empty() || !validate_filename(name) {
        return Err(trf!(
            "Invalid tap name: {:?}\nHint: names may contain only letters, digits, \"-\", \"_\", or CJK ideographs",
            "tap 名称无效：{:?}\n提示：名称只能包含字母、数字、\"-\"、\"_\" 或中日韩汉字",
            name
        ));
    }

    // 路径寻址规则与 `--scope` 一致：目录取它的 .byk.json，缺后缀自动补
    let path = resolve_alias_file_path(layout, file)?;
    ensure_regular_file(&path)?;
    // 文件已确认存在：规范化掉 `./`、`..` 与符号链接，注册表里永远落干净路径
    let path = canonical(&path);

    let config_path = layout.config_path();
    let existed = taps::load(&config_path).contains_key(name);
    taps::set(&config_path, name, &path)?;

    let verb = if existed {
        tr!("updated", "已更新")
    } else {
        tr!("tapped", "已注册")
    };
    eprintln!("{} {} -> {}", verb, name, path.display());
    Ok(())
}

/// 注册要求目标文件此刻就存在：断链、目录、缺失都在这里拦下。
fn ensure_regular_file(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(trf!(
            "not a regular file: {}",
            "不是普通文件：{}",
            path.display()
        )),
        Err(e) => Err(trf!(
            "cannot register tap: {} ({})",
            "无法注册 tap：{}（{}）",
            path.display(),
            e
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("work"))
    }

    #[test]
    fn bare_list_works_with_and_without_taps() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        assert!(list(&layout).is_ok());

        // 指向缺失文件的 tap 照样列出，只标注缺失
        taps::set(
            &layout.config_path(),
            "ghost",
            &temp.path().join("ghost.byk.json"),
        )
        .unwrap();
        assert!(list(&layout).is_ok());
    }

    #[test]
    fn register_requires_an_existing_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = register(
            &layout,
            "hello",
            temp.path().join("hello.byk.json").to_str().unwrap(),
        )
        .unwrap_err();
        assert!(error.contains("cannot register tap"), "{error}");
        assert!(!taps::load(&layout.config_path()).contains_key("hello"));
    }

    #[test]
    fn register_records_an_absolute_path() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let work = temp.path().join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("hello.byk.json"), "{}").unwrap();

        register(&layout, "hello", "./hello").unwrap();

        // canonical 会解析符号链接（macOS 的 /var → /private/var），预期也规范化
        let expected = canonical(&work.join("hello.byk.json"));
        let registry = taps::load(&layout.config_path());
        assert_eq!(
            registry.get("hello").map(|p| p.as_path()),
            Some(expected.as_path())
        );
    }

    #[test]
    fn register_rejects_bad_names() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = register(&layout, "bad.name", "./hello").unwrap_err();
        assert!(error.contains("Invalid tap name"), "{error}");
    }

    #[test]
    fn register_appends_the_suffix_and_takes_directories() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let work = temp.path().join("work");
        fs::create_dir_all(work.join("ops")).unwrap();
        fs::write(work.join("ops").join(".byk.json"), "{}").unwrap();

        register(&layout, "ops", "./ops/").unwrap();

        assert!(taps::load(&layout.config_path()).contains_key("ops"));
    }

    #[test]
    fn re_registering_a_name_updates_it() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let work = temp.path().join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("a.byk.json"), "{}").unwrap();
        fs::write(work.join("b.byk.json"), "{}").unwrap();

        register(&layout, "hello", "./a").unwrap();
        register(&layout, "hello", "./b").unwrap();

        let registry = taps::load(&layout.config_path());
        assert_eq!(
            registry.get("hello").map(|p| p.as_path()),
            Some(canonical(&work.join("b.byk.json")).as_path())
        );
    }
}
