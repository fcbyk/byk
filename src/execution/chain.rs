//! 别名调用链与深度保护。

use crate::i18n::trf;

/// 调用链标记：逗号分隔的别名身份，随环境变量下发给子进程。
///
/// 环境变量是唯一能被任意 shell 透传的通道。`env -i` 或常驻交互 shell 会让标记丢失或滞留，
/// 由深度上限兜底。
pub(super) const ENV_ALIAS_STACK: &str = "BYK_ALIAS_STACK";

/// 调用链深度上限，覆盖标记被包装器清除的场景。
///
/// 32 层留给「别名套别名」的正常编排绰绰有余，又远小于把机器打死所需的量级。
pub(super) const MAX_ALIAS_DEPTH: usize = 32;

/// 别名链路检查失败的原因。
#[derive(Debug)]
pub(super) struct ChainError {
    chain: Vec<String>,
}

impl ChainError {
    /// 面向用户的错误正文（不含 `Error: ` 前缀）。
    pub(super) fn message(&self) -> String {
        trf!(
            "alias call depth limit ({}) exceeded: {}",
            "别名调用深度超过上限（{}）：{}",
            MAX_ALIAS_DEPTH,
            format_chain(&self.chain)
        )
    }
}

/// 读取从父进程继承下来的调用链。
///
/// 空段直接丢掉；别名 key 可以含逗号，那种情况下拆出的身份对不上，深度上限仍在后面兜着。
pub(super) fn inherited_stack() -> Vec<String> {
    match std::env::var(ENV_ALIAS_STACK) {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// 把本级别名压入链路，返回压栈后的新链路。
///
/// 允许同一别名在链路上重复出现，超过深度上限时拒绝继续执行。
pub(super) fn push_identity(stack: &[String], identity: &str) -> Result<Vec<String>, ChainError> {
    let mut chain = stack.to_vec();
    chain.push(identity.to_string());
    if chain.len() > MAX_ALIAS_DEPTH {
        return Err(ChainError { chain });
    }
    Ok(chain)
}

/// 链路太长时折叠中段，只留头尾两段便于定位。
pub(super) fn format_chain(chain: &[String]) -> String {
    const HEAD: usize = 2;
    const TAIL: usize = 4;
    if chain.len() <= HEAD + TAIL + 1 {
        return chain.join(" -> ");
    }
    let mut parts: Vec<String> = chain[..HEAD].to_vec();
    parts.push(trf!(
        "... ({} more)",
        "…（还有 {} 个）",
        chain.len() - HEAD - TAIL
    ));
    parts.extend_from_slice(&chain[chain.len() - TAIL..]);
    parts.join(" -> ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn chain_first_entry_is_allowed() {
        let chain = push_identity(&[], "@f build").unwrap();
        assert_eq!(chain, ids(&["@f build"]));
    }

    #[test]
    fn chain_nested_different_aliases_allowed() {
        let chain = push_identity(&ids(&["@f build"]), "@f test").unwrap();
        assert_eq!(chain, ids(&["@f build", "@f test"]));
    }

    #[test]
    fn chain_self_reference_is_allowed() {
        let chain = push_identity(&ids(&["@f loop"]), "@f loop").unwrap();
        assert_eq!(chain, ids(&["@f loop", "@f loop"]));
    }

    #[test]
    fn chain_depth_limit_is_enforced() {
        let stack: Vec<String> = (0..MAX_ALIAS_DEPTH).map(|i| format!("@f a{}", i)).collect();
        let err = push_identity(&stack, "@f last").unwrap_err();
        assert!(err.message().contains("depth limit"));
    }

    #[test]
    fn chain_allows_exactly_max_depth() {
        let stack: Vec<String> = (0..MAX_ALIAS_DEPTH - 1)
            .map(|i| format!("@f a{}", i))
            .collect();
        let chain = push_identity(&stack, "@f last").unwrap();
        assert_eq!(chain.len(), MAX_ALIAS_DEPTH);
    }

    #[test]
    fn chain_format_keeps_short_chain_intact() {
        assert_eq!(format_chain(&ids(&["a", "b", "c"])), "a -> b -> c");
    }

    #[test]
    fn chain_format_folds_long_chain() {
        let long: Vec<String> = (0..20).map(|i| format!("a{}", i)).collect();
        let rendered = format_chain(&long);
        assert!(rendered.starts_with("a0 -> a1 -> ... (14 more) -> "));
        assert!(rendered.ends_with("a19"));
        // 中间那段被折叠掉，长度不会随深度线性膨胀
        assert!(!rendered.contains("a10"));
    }
}
