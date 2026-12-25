//! 对象路由：`byk cli.<object>...` 按点下钻。
//!
//! 只有第一个 token 的点式路径会进这里；第一段必须是已登记的全局对象。
//! 节点统一为「属性表 + 可选的可调用行为」：函数本身也可以是对象（带子属性），
//! 所以不区分对象节点和方法节点。对象树与别名查找、引用体系互不相干。

pub(crate) mod completion;
pub(crate) mod help;
pub(crate) mod lang;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::outcome::CommandResult;

/// 可调用行为：括号内的参数片段与执行函数。
pub(crate) struct Callable {
    /// 参数片段，如 `code?: zh | en | auto`；空串表示不接受参数，渲染成 `()`。
    pub(crate) params: Text,
    pub(crate) run: fn(&[String], &PathLayout) -> CommandResult,
}

/// 一个全局对象节点：名字、说明、可选的调用行为、属性表。
pub(crate) struct Node {
    pub(crate) name: &'static str,
    pub(crate) description: Text,
    pub(crate) call: Option<Callable>,
    pub(crate) children: &'static [&'static Node],
}

static HELP: Node = Node {
    name: "help",
    description: Text::new("Print this help", "打印当前帮助信息"),
    call: Some(Callable {
        params: Text::new("", ""),
        run: help::run,
    }),
    children: &[],
};

static LANG: Node = Node {
    name: "lang",
    description: Text::new(
        "Show or set the display language\nWith no argument, prints the current value",
        "查看和设置当前显示语言\n无参数时，打印当前值",
    ),
    call: Some(Callable {
        params: Text::new("code?: zh | en | auto", "code?: zh | en | auto"),
        run: lang::run,
    }),
    children: &[],
};

/// `cli.completion`：shell 补全对象。自身不可调用，只有函数属性。
pub(crate) static COMPLETION: Node = Node {
    name: "completion",
    description: Text::new(
        "Shell completion object; see cli.completion.help for its functions",
        "shell 补全对象；用 cli.completion.help 查看它的函数",
    ),
    call: None,
    children: &[
        &COMPLETION_HELP,
        &COMPLETION_STATUS,
        &COMPLETION_INSTALL,
        &COMPLETION_UNINSTALL,
        &COMPLETION_CANDIDATES,
        &COMPLETION_SCRIPT,
    ],
};

static COMPLETION_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: Text::new("", ""),
        run: completion::help,
    }),
    children: &[],
};

static COMPLETION_STATUS: Node = Node {
    name: "status",
    description: Text::new("Show the current completion status", "查看当前补全状态"),
    call: Some(Callable {
        params: Text::new("", ""),
        run: completion::status,
    }),
    children: &[],
};

static COMPLETION_INSTALL: Node = Node {
    name: "install",
    description: Text::new(
        "Install shell completion into the current shell's startup file",
        "把 shell 补全装进当前 shell 的启动文件",
    ),
    call: Some(Callable {
        params: Text::new("", ""),
        run: completion::install,
    }),
    children: &[],
};

static COMPLETION_UNINSTALL: Node = Node {
    name: "uninstall",
    description: Text::new(
        "Remove shell completion from the current shell's startup file",
        "从当前 shell 的启动文件移除 shell 补全",
    ),
    call: Some(Callable {
        params: Text::new("", ""),
        run: completion::uninstall,
    }),
    children: &[],
};

static COMPLETION_CANDIDATES: Node = Node {
    name: "candidates",
    description: Text::new(
        "Print completion candidates for the generated scripts\nCommand function: takes raw command-line words and parses its own options\nUse --help to see the command-line arguments",
        "为生成的补全脚本输出候选\n命令行函数：接收原始命令行词，自己解释选项\n使用 --help 选项查看命令行参数",
    ),
    call: Some(Callable {
        params: Text::new("args: string[]", "args: string[]"),
        run: completion::candidates,
    }),
    children: &[],
};

static COMPLETION_SCRIPT: Node = Node {
    name: "script",
    description: Text::new(
        "Print the registration script for a shell",
        "输出 shell 脚本",
    ),
    call: Some(Callable {
        params: Text::new(
            "shell: zsh | bash | fish | powershell | pwsh",
            "shell: zsh | bash | fish | powershell | pwsh",
        ),
        run: completion::script,
    }),
    children: &[],
};

/// `cli` 对象；目前唯一的全局对象。它自身不可调用，只有属性。
pub(crate) static CLI: Node = Node {
    name: "cli",
    description: Text::new("byk's built-in objects", "byk 的内置对象"),
    call: None,
    children: &[&HELP, &LANG, &COMPLETION],
};

/// 全局对象表；顺序即错误提示里的可选列表。
static ROOTS: &[&Node] = &[&CLI];

/// 按点拆分后的路径下钻并执行；`segments` 至少有一段。
pub(crate) fn run(segments: &[String], args: &[String], layout: &PathLayout) -> CommandResult {
    dispatch(ROOTS, segments, args, layout)
}

fn dispatch(
    roots: &'static [&'static Node],
    segments: &[String],
    args: &[String],
    layout: &PathLayout,
) -> CommandResult {
    let Some(first) = segments.first() else {
        return Err(tr!("Missing object name", "缺少对象名").to_string());
    };
    if first.is_empty() {
        return Err(trf!(
            "Missing object name before .\nAvailable objects: {}",
            "点前面缺少对象名\n可用对象：{}",
            available(roots)
        ));
    }
    let Some(mut current) = roots.iter().copied().find(|node| node.name == first) else {
        return Err(trf!(
            "Unknown object: {}\nAvailable objects: {}",
            "未知对象：{}\n可用对象：{}",
            first,
            available(roots)
        ));
    };

    for (index, segment) in segments.iter().enumerate().skip(1) {
        let parent = segments[..index].join(".");
        if segment.is_empty() {
            return Err(missing_property_name(&parent, current.children));
        }
        match current
            .children
            .iter()
            .copied()
            .find(|child| child.name == segment)
        {
            Some(child) => current = child,
            None => {
                return Err(unknown_property(
                    segment,
                    &parent,
                    current.children,
                    current.call.is_some(),
                ));
            }
        }
    }

    match &current.call {
        Some(callable) => (callable.run)(args, layout),
        None => Err(not_a_function(&segments.join("."), current.children)),
    }
}

fn available(nodes: &[&Node]) -> String {
    nodes
        .iter()
        .map(|node| node.name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn missing_property_name(parent: &str, children: &[&Node]) -> String {
    if children.is_empty() {
        trf!(
            "Missing property name after {parent}.",
            "{parent}. 后面缺少属性名"
        )
    } else {
        trf!(
            "Missing property name after {parent}.\nAvailable properties: {}",
            "{parent}. 后面缺少属性名\n可用属性：{}",
            available(children)
        )
    }
}

fn unknown_property(name: &str, parent: &str, children: &[&Node], callable: bool) -> String {
    if children.is_empty() {
        if callable {
            trf!(
                "Unknown property: {} (on {})\nHint: {} has no properties; write arguments after a space",
                "未知属性：{}（在 {} 上）\n提示：{} 没有属性；参数请写在空格后面",
                name,
                parent,
                parent
            )
        } else {
            trf!(
                "Unknown property: {} (on {})",
                "未知属性：{}（在 {} 上）",
                name,
                parent
            )
        }
    } else {
        trf!(
            "Unknown property: {} (on {})\nAvailable properties: {}",
            "未知属性：{}（在 {} 上）\n可用属性：{}",
            name,
            parent,
            available(children)
        )
    }
}

fn not_a_function(path: &str, children: &[&Node]) -> String {
    // 对象自己带 help 函数时，别再铺一长串完整路径，直接指向它的帮助入口
    if children.iter().any(|child| child.name == "help") {
        let object = path.rsplit('.').next().unwrap_or(path);
        return trf!(
            "{} is an object, not a function\nUse {}.help to see the available properties",
            "{} 是对象，不是函数\n使用 {}.help 查看可用属性",
            path,
            object
        );
    }
    let available: Vec<String> = children
        .iter()
        .map(|child| format!("{path}.{}", child.name))
        .collect();
    if available.is_empty() {
        trf!(
            "{} is an object, not a function",
            "{} 是对象，不是函数",
            path
        )
    } else {
        trf!(
            "{} is an object, not a function\nAvailable properties: {}",
            "{} 是对象，不是函数\n可用属性：{}",
            path,
            available.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::Outcome;

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-test-root"),
            std::env::temp_dir().join("byk-object-test-alias"),
        )
    }

    fn noop(_: &[String], _: &PathLayout) -> CommandResult {
        Ok(Outcome::Done)
    }

    static NOOP: Node = Node {
        name: "run",
        description: Text::new("Do nothing", "什么也不做"),
        call: Some(Callable {
            params: Text::new("", ""),
            run: noop,
        }),
        children: &[],
    };
    static GROUP: Node = Node {
        name: "group",
        description: Text::new("An object without a call", "不可调用的对象"),
        call: None,
        children: &[&NOOP],
    };
    static HELLO: Node = Node {
        name: "hello",
        description: Text::new("Callable with properties", "带属性的函数"),
        call: Some(Callable {
            params: Text::new("", ""),
            run: noop,
        }),
        children: &[&NOOP],
    };
    static SAMPLE_ROOTS: &[&Node] = &[&Node {
        name: "cli",
        description: Text::new("byk's built-in objects", "byk 的内置对象"),
        call: None,
        children: &[&GROUP, &HELLO],
    }];

    fn segments(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn unknown_root_object_lists_global_objects() {
        assert_eq!(
            run(&segments(&["dev", "lint"]), &[], &layout()).err(),
            Some("Unknown object: dev\nAvailable objects: cli".to_string())
        );
    }

    #[test]
    fn unknown_child_reports_the_parent_and_available_properties() {
        assert_eq!(
            run(&segments(&["cli", "nope"]), &[], &layout()).err(),
            Some(
                "Unknown property: nope (on cli)\nAvailable properties: help, lang, completion"
                    .to_string()
            )
        );
    }

    #[test]
    fn empty_segment_after_a_dot_is_a_missing_property_name() {
        for parts in [&["cli", ""][..], &["cli", "", "x"][..]] {
            assert_eq!(
                run(&segments(parts), &[], &layout()).err(),
                Some(
                    "Missing property name after cli.\nAvailable properties: help, lang, completion"
                        .to_string()
                ),
                "{parts:?}"
            );
        }
    }

    #[test]
    fn empty_first_segment_is_a_missing_object_name() {
        assert_eq!(
            run(&segments(&["", "foo"]), &[], &layout()).err(),
            Some("Missing object name before .\nAvailable objects: cli".to_string())
        );
    }

    #[test]
    fn descending_past_a_function_points_at_the_missing_property() {
        assert_eq!(
            run(&segments(&["cli", "lang", "zh"]), &[], &layout()).err(),
            Some(
                "Unknown property: zh (on cli.lang)\nHint: cli.lang has no properties; write arguments after a space"
                    .to_string()
            )
        );
    }

    #[test]
    fn stopping_on_an_object_lists_full_property_paths() {
        assert_eq!(
            dispatch(SAMPLE_ROOTS, &segments(&["cli", "group"]), &[], &layout()).err(),
            Some(
                "cli.group is an object, not a function\nAvailable properties: cli.group.run"
                    .to_string()
            )
        );
    }

    #[test]
    fn stopping_on_completion_points_to_its_help() {
        assert_eq!(
            run(&segments(&["cli", "completion"]), &[], &layout()).err(),
            Some(
                "cli.completion is an object, not a function\nUse completion.help to see the available properties"
                    .to_string()
            )
        );
    }

    #[test]
    fn callable_nodes_can_also_have_properties() {
        // 可调用 + 有子属性：路径走完会调用函数本身。
        assert!(dispatch(SAMPLE_ROOTS, &segments(&["cli", "hello"]), &[], &layout()).is_ok());
        // 继续下钻则访问它的子属性。
        assert!(
            dispatch(
                SAMPLE_ROOTS,
                &segments(&["cli", "hello", "run"]),
                &[],
                &layout()
            )
            .is_ok()
        );
        assert_eq!(
            dispatch(
                SAMPLE_ROOTS,
                &segments(&["cli", "hello", "nope"]),
                &[],
                &layout()
            )
            .err(),
            Some("Unknown property: nope (on cli.hello)\nAvailable properties: run".to_string())
        );
    }
}
