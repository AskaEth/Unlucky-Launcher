//! 从文案里抽 `{name}` 占位符（守门测试用：同一 key 的两套译文占位符必须一致）。
//!
//! M713 从 `catalog.rs` 搬出（那边正好 400 行，加字段级缺参码前先拆）。路径不变：
//! `catalog.rs` 用 `pub use placeholders::placeholders` 再导出。

/// 抽取文案里的 `{name}` 占位符。
#[must_use]
pub fn placeholders(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        found.push(&after[..close]);
        rest = &after[close + 1..];
    }
    found
}
