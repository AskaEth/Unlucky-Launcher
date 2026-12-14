//! 金表第二十二段：M734 内容详情页版本行「无版本号」兜底。
//!
//! 顺序 = `catalog/content_detail.rs` 的声明顺序 = [`super::rows`] 链尾（`tail21` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[(
    "ContentDetailNoVersionNumber",
    "no version number",
    "无版本号",
)];
