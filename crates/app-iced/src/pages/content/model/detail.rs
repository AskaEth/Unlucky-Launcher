//! 详情通道的视图模型：选中项目 → 版本列表 + 一句说明（从 `model.rs` 拆出，M691）。
//!
//! `model.rs` 当时贴 400 行硬线，而 M691 要给 `detail_failed` 接「原因键化渲染」；这一段
//! 本来就是独立的「选中项 → 版本行」转换，整体搬出，`model.rs` 的调用点只改成 `detail::detail_view`。

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{ContentState, ContentVersionView};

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
            .map(|version| {
                let number = version_number(version, catalog);
                VersionRow {
                    number: version.number.clone(),
                    kind: version.kind.clone(),
                    file_name: version.file_name.clone(),
                    line: catalog.render(
                        Key::ContentDetailVersionLine,
                        &[
                            ("number", number.as_str()),
                            ("kind", capitalize(&version.kind).as_str()),
                            ("date", version.published.as_str()),
                        ],
                    ),
                }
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

/// 版本行的 `{number}`：站点没给版本号时画一句兜底，**不露空段**。
///
/// CurseForge 的文件没有独立版本号（`ContentVersionView.number` 恒为 `""`）。模板是
/// `{number} · {kind} · {date}` / `{number}（{kind}）· {date}`，直接填空串会得到
/// ` · Release · …` / `（Release）· …`。这里用目录里的「无版本号」替代，**不**从文件名猜。
fn version_number(version: &ContentVersionView, catalog: Catalog) -> String {
    let number = version.number.trim();
    if number.is_empty() {
        catalog.text(Key::ContentDetailNoVersionNumber).to_string()
    } else {
        number.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unlucky_i18n::Lang;
    use unlucky_presenter::dto::{
        content_failure_reason, ContentDetail, ContentFailure, ContentFailureKind, ContentState,
        ContentVersionView, ONLINE_OFFLINE_CODE,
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

    /// **C：CF 的版本行没有版本号时画兜底句，不露空段**。
    ///
    /// 变异证明：把 `version_number` 换回 `version.number.as_str()` ⇒ EN 行变成
    /// `" · Beta · …"`、ZH 行变成 `"（Beta）· …"`，两条断言 red；把兜底句硬编码给所有行
    /// ⇒ 第二行（有版本号）red。
    #[test]
    fn a_version_without_a_number_renders_a_fallback_instead_of_an_empty_slot() {
        let state = ContentState {
            detail: Some(Box::new(cf_detail())),
            ..ContentState::default()
        };
        let (rows, note) = detail_view(&state, Some("394468"), Lang::En.catalog());
        assert!(note.is_none());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].line, "no version number · Beta · 2024-09-10");
        assert!(!rows[0].line.starts_with(" ·"), "空段：{}", rows[0].line);
        assert_eq!(rows[1].line, "1.2.3 · Release · 2025-01-02");

        let (rows, _) = detail_view(&state, Some("394468"), Lang::ZhCn.catalog());
        assert_eq!(rows[0].line, "无版本号（Beta）· 2024-09-10");
        assert!(!rows[0].line.contains("（）"), "空括号：{}", rows[0].line);
        assert_eq!(rows[1].line, "1.2.3（Release）· 2025-01-02");
    }

    fn cf_detail() -> ContentDetail {
        ContentDetail {
            project: "394468".to_string(),
            title: "Sodium".to_string(),
            description: "Modern rendering engine".to_string(),
            body: String::new(),
            source_url: Some("https://www.curseforge.com/minecraft/mc-mods/sodium".to_string()),
            versions: vec![
                ContentVersionView {
                    id: "4455668".to_string(),
                    name: "jei-1.21.1-neoforge-19.0.0.1.jar".to_string(),
                    number: String::new(),
                    kind: "beta".to_string(),
                    game_versions: vec!["1.21.1".to_string()],
                    loaders: vec!["neoforge".to_string()],
                    published: "2024-09-10".to_string(),
                    file_name: Some("jei-1.21.1-neoforge-19.0.0.1.jar".to_string()),
                    file_size: Some(1_300_000),
                },
                ContentVersionView {
                    id: "4455667".to_string(),
                    name: "jei-1.20.1-forge-15.2.0.27".to_string(),
                    number: "1.2.3".to_string(),
                    kind: "release".to_string(),
                    game_versions: vec!["1.20.1".to_string()],
                    loaders: vec!["forge".to_string()],
                    published: "2025-01-02".to_string(),
                    file_name: Some("jei-1.20.1-forge-15.2.0.27.jar".to_string()),
                    file_size: Some(1_234_567),
                },
            ],
        }
    }
}
