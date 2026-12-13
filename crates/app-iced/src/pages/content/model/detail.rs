//! 详情通道的视图模型：选中项目 → 版本列表 + 一句说明（从 `model.rs` 拆出，M691）。
//!
//! `model.rs` 当时贴 400 行硬线，而 M691 要给 `detail_failed` 接「原因键化渲染」；这一段
//! 本来就是独立的「选中项 → 版本行」转换，整体搬出，`model.rs` 的调用点只改成 `detail::detail_view`。

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::ContentState;

use crate::app::view::toast::{failure_detail, FailureDomain};

use super::{capitalize, VersionRow};

/// 选中项目的版本列表 + 一句说明（详情通道；迟到结果按项目 id 丢）。
///
/// 三条优先级：**有结果就画结果** → 在飞就画「正在取」 → 失败才画原因。选中项变了而结果是
/// 上一个项目的，一律当「没有」（`detail.project != selected`）——否则会画着 A 的版本列表
/// 却高亮着 B。
pub(super) fn detail_view(
    content: &ContentState,
    selected: Option<&str>,
    catalog: Catalog,
) -> (Vec<VersionRow>, Option<String>) {
    let Some(selected) = selected else {
        return (Vec::new(), None);
    };
    if let Some(detail) = content.detail.as_ref().filter(|d| d.project == selected) {
        let rows = detail
            .versions
            .iter()
            .map(|version| VersionRow {
                number: version.number.clone(),
                kind: version.kind.clone(),
                file_name: version.file_name.clone(),
                line: catalog.render(
                    Key::ContentDetailVersionLine,
                    &[
                        ("number", version.number.as_str()),
                        ("kind", capitalize(&version.kind).as_str()),
                        ("date", version.published.as_str()),
                    ],
                ),
            })
            .collect();
        return (rows, None);
    }
    if content.detail_pending {
        return (
            Vec::new(),
            Some(catalog.text(Key::ContentDetailFetching).to_string()),
        );
    }
    match &content.detail_failed {
        // M691：原因先键化渲染，缺码才回退 `detail`（与 Failed / Offline 同一条判据）。
        Some(failure) => (
            Vec::new(),
            failure_detail(
                failure.reason.as_deref(),
                &failure.detail,
                FailureDomain::Content,
                catalog,
            )
            .map(|reason| {
                catalog.render(
                    Key::ContentDetailFetchFailed,
                    &[("reason", reason.as_str())],
                )
            }),
        ),
        None => (Vec::new(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unlucky_i18n::Lang;
    use unlucky_presenter::dto::{
        content_failure_reason, ContentFailure, ContentFailureKind, ContentState,
        ONLINE_OFFLINE_CODE,
    };

    /// **M691：详情失败也画键化原因，不画 `ContentFailure.detail`**。
    ///
    /// 变异证明：把 `failure_detail(..)` 换回 `failure.detail.clone()` ⇒ 中文句断言 red，
    /// 且 `raw detail` 会重新上屏。
    #[test]
    fn a_detail_failure_is_keyed_and_the_raw_detail_stays_off_screen() {
        let state = ContentState {
            detail_failed: Some(
                ContentFailure::new(ContentFailureKind::Offline, "raw core detail（中文原文）")
                    .with_reason(content_failure_reason(
                        ONLINE_OFFLINE_CODE,
                        "raw core detail（中文原文）",
                        Vec::new(),
                    )),
            ),
            ..ContentState::default()
        };
        let (rows, note) = detail_view(&state, Some("p1"), Lang::ZhCn.catalog());
        assert!(rows.is_empty());
        assert_eq!(
            note.as_deref(),
            Some("版本列表取不到：连不上内容站点，检查网络后重试。")
        );
        assert!(!note
            .as_deref()
            .unwrap_or_default()
            .contains("raw core detail"));
    }
}
