//! 横幅通知 DTO：实例页/下载页顶部的「需要注意」提示条。
//!
//! 与 Toast 的分工：Toast 是「刚才发生了什么」（3 秒消失），通知条是
//! 「现在需要你处理」（用户点了才收）。隔离模式切换提示（M30 `ModeChangeWarning`）
//! 与启动失败都用它。
//!
//! ## M673 键化 / M722 上屏
//!
//! M673 先把标题键化（`key` / `args` 是**契约先行**），但 iced 侧当时没有渲染点。M722 接通了：
//! `AppState.notices` 被实例页顶部的通知条渲染（`app-iced` 的 `pages/instances/notices.rs` +
//! `components/notice.rs`），两处构造点（`host/game.rs` 的 `mode_change_notice`、
//! `host/launch.rs` 的启动警告）发的稳定码现在按目录取词。`title` 仍落码本身（与
//! [`crate::toast::Toast::keyed`] 同一手法）——认不出码时用户至少看见一个可 grep 的串。
//!
//! `body` 仍然是 core 的透传原文（`ModeChangeWarning::message()` / 启动警告），不在本单的
//! 结构化范围内（第二段：37 个透传函数）。

use serde::{Deserialize, Serialize};

/// 隔离档位切换通知的稳定码（`title` 用）。
pub const ISOLATION_SWITCHED_CODE: &str = "notice.isolation.switched";
/// 启动警告通知的稳定码（`title` 用）。
pub const LAUNCH_WARNING_CODE: &str = "notice.launch.warning";

/// 通知级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeLevel {
    /// 一般信息
    Info,
    /// 需要留意（黄条）
    Warn,
    /// 失败（红条）
    Error,
}

/// 一条通知。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeView {
    /// 稳定 id（关闭时按它移除）
    pub id: String,
    /// 级别
    pub level: NoticeLevel,
    /// 标题（键化后 = 稳定码本身，见模块文档）
    pub title: String,
    /// 正文（仍是 core 的透传原文）
    pub body: String,
    /// 标题的稳定码；`None` = 老事件 / 没有键（照旧画 `title`）。
    #[serde(default)]
    pub key: Option<String>,
    /// `key` 指向的模板参数。
    #[serde(default)]
    pub args: Vec<(String, String)>,
}

impl NoticeView {
    /// 建一条**只有原文**的通知（没有 key）。
    pub fn new(id: &str, level: NoticeLevel, title: &str, body: &str) -> Self {
        Self {
            id: id.to_string(),
            level,
            title: title.to_string(),
            body: body.to_string(),
            key: None,
            args: Vec::new(),
        }
    }

    /// 建一条**标题带稳定码**的通知；`title` 落码本身（认不出时用户至少看见一个可 grep 的串）。
    pub fn keyed(
        id: &str,
        level: NoticeLevel,
        code: &str,
        args: Vec<(String, String)>,
        body: &str,
    ) -> Self {
        Self {
            id: id.to_string(),
            level,
            title: code.to_string(),
            body: body.to_string(),
            key: Some(code.to_string()),
            args,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_serde_round_trip_safe() {
        let notice = NoticeView::new(
            "isolation:demo",
            NoticeLevel::Warn,
            "Isolation mode changed",
            "旧目录里还有 mods/saves（透传原文）",
        );
        let text = serde_json::to_string(&notice).expect("序列化");
        let back: NoticeView = serde_json::from_str(&text).expect("反序列化");
        assert_eq!(back, notice);
    }

    #[test]
    fn keyed_notice_carries_the_code_in_both_title_and_key() {
        let notice = NoticeView::keyed(
            "isolation:demo",
            NoticeLevel::Warn,
            ISOLATION_SWITCHED_CODE,
            Vec::new(),
            "body passthrough",
        );
        assert_eq!(notice.title, ISOLATION_SWITCHED_CODE);
        assert_eq!(notice.key.as_deref(), Some(ISOLATION_SWITCHED_CODE));
        // 老 JSON（没有 key / args）反序列化仍成立。
        let old: NoticeView =
            serde_json::from_str(r#"{"id":"x","level":"Info","title":"old","body":"b"}"#)
                .expect("老事件仍可反序列化");
        assert_eq!(old.key, None);
        assert!(old.args.is_empty());
    }
}
