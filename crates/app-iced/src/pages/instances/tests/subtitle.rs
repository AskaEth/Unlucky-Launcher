//! M656 的判据：来源在最小窗口也看得见——它是**独立一行**的短角标，不再挤在副标题行尾。
//!
//! ## 量测（为什么必须换行）
//!
//! 880×560 的窗口，页面实际拿到 **832**（窗口 880 − 助手栏折叠 48；出图时实测），
//! available = 832 − rail 88 − gutter 48 = 696；磁贴 Medium 4 列、格间距 12 ⇒ 格宽 165；
//! `ListItem` 的 pad 16×2 + leading 24 + gap 16 ⇒ **文本区 93px**。BodyMedium 实测步进
//! 0.4323em ≈ 6.05px/字符（`pages/layout.rs::CHAR_ADVANCE_EM`），而
//! `1.21.1 · NeoForge 21.1.172` 本身 ≈178px > 93px（1180 下 168px、列表 224px 也放不下
//! 「178 + 来源」）⇒ 三个信息同一行在 min 宽度**必然**丢掉来源。
//!
//! | 用例 | 抓什么 |
//! |---|---|
//! | [`the_source_moves_out_of_the_subtitle_into_a_short_badge`] | 非本启动器行：`supporting` 仍是「版本 · 加载器」、`overline` 是短角标；本启动器行没有角标 |
//! | [`both_window_tiers_keep_the_source_badge`] | 880×560 与 1180×760 两档的模型逐字相同（不存在「只在宽窗有来源」的分支） |
//!
//! 抓不住：真像素与角标颜色（出图 + 组件几何各管一段）；磁贴格高（`grid/tests.rs` 的
//! `every_tile_size_with_a_subtitle_reserves_a_line_for_the_tag`）。

use unlucky_i18n::{Key, Lang};
use unlucky_presenter::dto::InstanceSource;
use unlucky_presenter::router::NavSection;

use crate::pages::Screen;

use super::super::{demo, Model, DEMO};

fn model_at(width: f32, height: f32, lang: Lang) -> Model {
    let mut model = Model::new(
        Screen::Instances,
        width,
        height,
        Some(NavSection::Instances),
    );
    model.instances = demo(lang);
    model
}

/// 来源的（短角标 key，完整说法 key）；本启动器返回 `None`（它不占角标）。
fn keys(source: InstanceSource) -> Option<(Key, Key)> {
    match source {
        InstanceSource::Configured => None,
        InstanceSource::Official => {
            Some((Key::InstancesFilterOfficial, Key::InstancesSourceOfficial))
        }
        InstanceSource::Extra => Some((Key::InstancesFilterExtra, Key::InstancesSourceExtra)),
    }
}

/// **M656**：来源搬到 `overline` 的短角标，副标题只剩「版本 · 加载器」（不丢字段）。
///
/// 抓得住：`supporting_line` 又把完整来源拼回行尾（窄窗必被裁）、`overline_line` 丢掉来源、
/// 角标用了完整说法（`Another launcher's folder` 在 93px 下被切）、本启动器那一档被加了噪音。
#[test]
fn the_source_moves_out_of_the_subtitle_into_a_short_badge() {
    for lang in [Lang::En, Lang::ZhCn] {
        let model = model_at(880.0, 560.0, lang);
        let catalog = lang.catalog();
        let (mut official, mut extra) = (0usize, 0usize);
        for row in &model.instances.rows {
            let Some((short, full)) = keys(row.source) else {
                assert_eq!(row.overline, None, "本启动器的空闲行不该占角标：{}", row.id);
                continue;
            };
            match row.source {
                InstanceSource::Official => official += 1,
                _ => extra += 1,
            }
            assert_eq!(
                row.overline.as_deref(),
                Some(catalog.text(short)),
                "{} 的来源角标不是短词：{:?}",
                row.id,
                row.overline
            );
            assert!(
                !row.supporting.contains(catalog.text(full)),
                "{} 的完整来源被拼回副标题行尾了（窄窗会被裁掉）：{}",
                row.id,
                row.supporting
            );
            let entry = DEMO
                .iter()
                .find(|entry| entry.name == row.id)
                .expect("演示行的 id 就是条目名");
            assert_eq!(
                row.supporting,
                format!("{} · {}", entry.version, entry.loader),
                "{} 的副标题丢了版本或加载器",
                row.id
            );
        }
        // 夹具必须同时含官方与其它来源，否则上面的循环可能只跑本启动器那一支（退化）。
        assert!(
            official >= 1 && extra >= 1,
            "夹具退化了：official={official} extra={extra}"
        );
    }
}

/// **两档窗口的模型逐字相同**：来源角标不按宽度分支（M656 的硬约束——不许「宽窗才有来源」）。
///
/// 抓得住：谁在 `app/view` 或 `demo` 里按窗口宽度决定要不要拼角标；也抓「880 下模型里少了 field」。
#[test]
fn both_window_tiers_keep_the_source_badge() {
    for lang in [Lang::En, Lang::ZhCn] {
        let narrow = model_at(880.0, 560.0, lang);
        let wide = model_at(1180.0, 760.0, lang);
        assert_eq!(
            narrow.instances.rows, wide.instances.rows,
            "880×560 与 1180×760 的行模型不一致——来源/副标题被宽度分支改了"
        );
        // 两档都真的带角标（不是两边一样地丢）。
        assert!(
            narrow
                .instances
                .rows
                .iter()
                .any(|row| row.overline.is_some() && row.source != InstanceSource::Configured),
            "窄窗模型里一条来源角标都没有"
        );
    }
}
