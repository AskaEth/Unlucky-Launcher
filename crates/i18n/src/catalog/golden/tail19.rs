//! 金表第十九段：M725 的两颗外链按钮文案。
//!
//! 顺序 = `catalog.rs` 链尾 `content_link_entries` 的声明顺序 = [`super::rows`] 链尾
//! （`tail18` 之后）：`ContentOpenProjectPage` → `ContentMcmodSearch`。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    ("ContentOpenProjectPage", "Open project page", "打开项目页"),
    ("ContentMcmodSearch", "MC Mod", "在 MC百科搜索"),
];
