//! 界面语言：`lang` 设置项在启动时定一次，文案在调用点按当前语言二选一。
//!
//! 语言存在线程局部：输出只发生在主线程，测试各跑各的线程，互不干扰。

use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lang {
    En,
    Zh,
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

impl Lang {
    /// 设置文件里的取值；`auto`、缺省、读不懂都按 locale 环境变量算，再不行用英文。
    pub(crate) fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("zh") => Self::Zh,
            Some("en") => Self::En,
            // 单测固定英文：宿主机 locale 不该改变断言；auto 的解析由下面的纯函数覆盖。
            #[cfg(test)]
            _ => Self::En,
            #[cfg(not(test))]
            _ => Self::from_lookup(|name| std::env::var(name).ok()),
        }
    }

    /// 和 gettext 一样按 `LC_ALL` > `LC_MESSAGES` > `LANG` 取第一个非空值。
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(lookup)
            .find(|value| !value.is_empty())
            .map_or(Self::En, |value| Self::from_locale(&value))
    }

    fn from_locale(value: &str) -> Self {
        let language = value
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if language == "zh" || language.starts_with("zh_") || language.starts_with("zh-") {
            Self::Zh
        } else {
            Self::En
        }
    }
}

pub(crate) fn current() -> Lang {
    CURRENT.with(Cell::get)
}

pub(crate) fn set(lang: Lang) {
    CURRENT.with(|current| current.set(lang));
}

/// 一段中英双语文案：同一句话的两种写法。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Text {
    pub(crate) en: &'static str,
    pub(crate) zh: &'static str,
}

impl Text {
    pub(crate) const fn new(en: &'static str, zh: &'static str) -> Self {
        Self { en, zh }
    }

    pub(crate) fn get(&self) -> &'static str {
        tr!(self.en, self.zh)
    }
}

/// 按当前语言二选一：`tr!("English", "中文")`。
macro_rules! tr {
    ($en:expr, $zh:expr) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Zh => $zh,
            $crate::i18n::Lang::En => $en,
        }
    };
}

/// 按当前语言选模板再格式化：`trf!("Got {}", "得到 {}", value)`。
macro_rules! trf {
    ($en:literal, $zh:literal $(, $($arg:tt)*)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Zh => format!($zh $(, $($arg)*)?),
            $crate::i18n::Lang::En => format!($en $(, $($arg)*)?),
        }
    };
}

pub(crate) use {tr, trf};

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    }

    #[test]
    fn locale_prefix_decides_the_language() {
        assert_eq!(Lang::from_locale("zh_CN.UTF-8"), Lang::Zh);
        assert_eq!(Lang::from_locale("zh_TW"), Lang::Zh);
        assert_eq!(Lang::from_locale("zh"), Lang::Zh);
        assert_eq!(Lang::from_locale("en_US.UTF-8"), Lang::En);
        assert_eq!(Lang::from_locale("C"), Lang::En);
        assert_eq!(Lang::from_locale("POSIX"), Lang::En);
    }

    #[test]
    fn locale_precedence_follows_gettext() {
        assert_eq!(
            Lang::from_lookup(lookup(&[("LANG", "zh_CN.UTF-8")])),
            Lang::Zh
        );
        assert_eq!(
            Lang::from_lookup(lookup(&[
                ("LC_ALL", "en_US.UTF-8"),
                ("LC_MESSAGES", "zh_CN.UTF-8"),
                ("LANG", "zh_CN.UTF-8"),
            ])),
            Lang::En
        );
        assert_eq!(
            Lang::from_lookup(lookup(&[
                ("LC_ALL", ""),
                ("LC_MESSAGES", "zh_CN.UTF-8"),
                ("LANG", "en_US.UTF-8"),
            ])),
            Lang::Zh
        );
        assert_eq!(Lang::from_lookup(lookup(&[])), Lang::En);
    }
}
