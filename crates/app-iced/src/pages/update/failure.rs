//! 失败提示条的**文案与按钮**（M308：按 `retryable` 分流；K6b：优先画码化原因）。
//!
//! 判据来自 core：`UpdateErrorKind::is_retryable` 只有字节层（摘要 / 长度）、网络、IO 算可重试；
//! 签名五兄弟（漏签 / 签名坏 / 表里没这把钥 / 签名对不上）与归档三兄弟（没有唯一本体 / 本体不是
//! 本平台的可执行文件 / 本体大小不合规）都**不可重试**——成因在发布侧，重放一千次还是同一个坏包。
//!
//! | `retryable` | 正文 | 按钮 |
//! |---|---|---|
//! | `true` | 原因本身（「隔一会儿再试可能就过了」） | 一颗「重试」 |
//! | `false` | 「这次更新已被拒绝（重试没用）：原因」 | **没有**（空表） |
//!
//! 正文的原因**优先读 `reason`**（K6b：码 + 中立参数 → 目录句子），老事件没有 `reason` 才回退
//! `message`（core 原文）。两个页面（提示条 / 设置页）共用 [`failure_text`]，不各拼一套。
//!
//! 为什么拆到本文件：`pages/update.rs` 贴着 400 行硬线（AGENTS §3-1），而「失败了该说什么、
//! 还能不能点」是独立的一块问题（与 `busy.rs` 同一取舍）。拆开之后正文那一半还能被单测直接喂——
//! `text` 控件在 iced 0.14 里是 stateless 的（`tag() == Tag::stateless()`），真控件树里读不到字符串，
//! 所以「哪句话」只能在取词入口断、「按钮在不在」才在真控件树上断（`tests.rs`）。

use iced::Element;

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::Reason;

use crate::app::components::buttons::{self, Button};
use crate::app::view::toast::render_reason;
use crate::pages::message::UpdateAction;
use crate::pages::Message;
use crate::theme::Ui;

/// 失败的原因句：**码化原因优先**，没有（或渲染为空）才回退 core 原文。
///
/// `message` 只在这里当兜底；新事件的 `detail` 不参与渲染。
#[must_use]
pub fn failure_text(catalog: Catalog, reason: Option<&Reason>, message: &str) -> String {
    let Some(reason) = reason else {
        return message.to_string();
    };
    let rendered = render_reason(catalog, reason);
    if rendered.is_empty() {
        message.to_string()
    } else {
        rendered
    }
}

/// 失败提示条的正文。
#[must_use]
pub fn failed_body(
    catalog: Catalog,
    reason: Option<&Reason>,
    message: &str,
    retryable: bool,
) -> String {
    let reason = failure_text(catalog, reason, message);
    if retryable {
        return reason;
    }
    catalog.render(Key::UpdateBannerFailedFinal, &[("reason", &reason)])
}

/// 失败提示条的按钮：**只有可重试才画「重试」**。
///
/// 不可重试时返回空表：那颗键根本不在控件树里（M307 抓到的第二处不一致——此前不论
/// `retryable` 都画一颗「重试」，而 `error.rs` 早就把验签类标成不可重试了）。
pub(super) fn failed_actions<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    retryable: bool,
) -> Vec<Element<'a, Message>> {
    if !retryable {
        return Vec::new();
    }
    vec![buttons::text(
        ui,
        Button::new(
            catalog.text(Key::UpdateBannerRetry),
            Message::Update(UpdateAction::CheckNow),
        ),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use unlucky_i18n::Lang;

    #[test]
    fn an_old_event_without_reason_falls_back_to_the_message() {
        let catalog = Catalog::of(Lang::ZhCn);
        assert_eq!(
            failure_text(catalog, None, "取更新清单失败：连接被重置"),
            "取更新清单失败：连接被重置"
        );
    }

    #[test]
    fn a_keyed_reason_replaces_the_core_detail() {
        let code = unlucky_presenter::dto::UPDATE_FAILURE_CODES[5];
        let reason = Reason::keyed(
            code,
            "取更新清单失败：连接被重置（https://example.com/stable.json）",
            vec![(
                "url".to_string(),
                "https://example.com/stable.json".to_string(),
            )],
        );
        let text = failure_text(
            Catalog::of(Lang::ZhCn),
            Some(&reason),
            "取更新清单失败：连接被重置（https://example.com/stable.json）",
        );
        assert!(text.contains("连不上更新源"), "{text}");
        assert!(
            !text.contains("连接被重置"),
            "码化之后 core 的 detail 不该上屏：{text}"
        );
    }

    #[test]
    fn an_unknown_code_falls_back_to_its_prose() {
        let reason = Reason::keyed("update.mystery", "一句原文", Vec::new());
        assert_eq!(
            failure_text(Catalog::of(Lang::ZhCn), Some(&reason), "message"),
            "一句原文"
        );
    }

    #[test]
    fn a_chinese_path_fills_the_placeholder_instead_of_leaving_it() {
        // P2-1 回归：中文路径曾被 `is_neutral_arg_value` 整条丢掉，模板把 `{path}` 原样上屏。
        let reason = Reason::keyed(
            "size_mismatch",
            "包体大小与清单不符",
            vec![(
                "path".to_string(),
                "D:/游戏/暂存/unlucky-launcher.zip".to_string(),
            )],
        );
        let text = failure_text(Catalog::of(Lang::ZhCn), Some(&reason), "原文");
        assert!(
            !text.contains("{path}"),
            "中文路径必须填进占位符，不能留下 {{path}}：{text}"
        );
        assert!(text.contains("D:/游戏/暂存/unlucky-launcher.zip"), "{text}");
    }

    #[test]
    fn a_refused_update_wraps_the_rendered_reason() {
        let code = unlucky_presenter::dto::UPDATE_FAILURE_CODES[13];
        let reason = Reason::keyed(
            code,
            "清单签名验不过",
            vec![("key".to_string(), "key-2026a".to_string())],
        );
        let text = failed_body(Catalog::of(Lang::ZhCn), Some(&reason), "原文", false);
        assert!(text.contains("这次更新已被拒绝"), "{text}");
        assert!(text.contains("签名验不过（key-2026a）"), "{text}");
    }
}
