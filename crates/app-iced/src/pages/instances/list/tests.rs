//! M519 的**等价性 + 调用次数**判据：把「同一帧里重复算的那几遍」收成一遍之后，结果逐项不变。
//!
//! ## 为什么这四条必须一起在
//!
//! 这次改的是「算几遍」，而**改错的形态恰好是看不出来的**：行高少算一行 ⇒ 裁切线切在字中间几个
//! 像素；过滤少筛一次 ⇒ 搜索时某一行该隐没隐；视口多高一档 ⇒ 滚动条与末行差半个字。所以每条
//! 判据都拿一个**独立算出来的参考值**（不是把新实现再抄一遍）：
//!
//! | 用例 | 参考值 | 抓的是 |
//! |---|---|---|
//! | [`the_derived_line_count_is_what_the_row_widget_says`] | 真的 `row_item(...).lines()` | 行数改由 `Row.overline.is_some()` 推之后，与组件画出来的行数是否还对得上 |
//! | [`the_filter_is_the_same_predicate_as_before`] | 改前那段 `matches` 的**原样**抄写 | needle 只降一次小写之后，判定结果有没有变（空查询 / 大小写混合 / 首尾空白） |
//! | [`the_row_order_and_filter_hold_for_two_hundred_rows`] | 同上参考实现 + 模型序 | 行序与过滤结果**逐项**相同（200 行） |
//! | [`the_viewport_budget_is_the_same_pixels_as_the_widget_heights`] | 逐行 `row_item(...).lines()` 累加 | 视口定高（= 裁切线位置）有没有动 |
//! | [`one_frame_builds_the_row_source_exactly_once`] | `#[cfg(test)]` 计数器 | 每帧还偷偷算第二遍（改前：列表 **3**、磁贴 **2**） |
//!
//! ## 变异与期望红（只改一处）
//!
//! | 变异 | 改哪里 | 期望红在哪句 |
//! |---|---|---|
//! | 行数改错了档（两行档当成三行） | `list.rs::lines_of` 的 `2 + usize::from(…)` → `3` | [`the_derived_line_count_is_what_the_row_widget_says`]（第一处 `overline: None`）+ 视口那条 |
//! | 忘了 `trim`（首尾空白算进 needle） | `search.rs::Filter::new` 去掉 `.trim()` | 过滤等价那条的 `"  demo-1  "` 与 `" "` 两档 |
//! | needle 不再降小写 | `Filter::new` 去掉 `.to_lowercase()` | 过滤等价那条的 `"DEMO"` 一档 |
//! | 每帧又算第二遍（**M519 之前的形状**） | `column.rs::list_column` 里再加一句 `let _ = list::Drawn::new(ui, block, &filter);` | [`one_frame_builds_the_row_source_exactly_once`]：`drawn` 跑了 2 次（列表档） |
//! | 视口重新自己造 `ListItem` 数行数 | `whole_rows_height` 换回 `row_item(...).lines()` 的写法 | **抓不住**（结果逐位相同）——这条只由调用次数那条守 |

use std::hint::black_box;

use unlucky_design::color::SchemeFlavor;
use unlucky_design::typography::Platform;
use unlucky_presenter::dto::LaunchArgsView;
use unlucky_presenter::prefs::{InstanceView, TileSize};
use unlucky_presenter::router::NavSection;

use crate::app::components::motion;
use crate::pages::frame;
use crate::pages::layout::{self, PaneKit};
use crate::pages::model::{Instances, Model, Row, ScanPhase};
use crate::pages::{LaunchForm, Screen};
use crate::theme::{Families, Ui};

use super::super::search::{self, Filter};
use super::{Drawn, HEAD_HEIGHT};
use crate::app::components::interaction::Interaction;
use crate::pages::instances::{row_item, view, ViewMode, LIST_BOTTOM_INSET};

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn ui() -> Ui {
    Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
}

/// 一行夹具：`index` 偶数带 overline（三行档 76），奇数不带（两行档 60）——**行高不等**是量高
/// 这条链的真实处境，全是两行档的话「按档算错」看不出来。
fn row(index: usize) -> Row {
    Row {
        id: format!("i{index}"),
        // 每 7 条换一个名字前缀：关键词过滤因此有「命中一部分」的真实分布（不是全中 / 全不中）。
        name: if index.is_multiple_of(7) {
            format!("Redstone Lab {index}")
        } else {
            format!("demo-{index}")
        },
        supporting: "1.20.4 · Fabric 0.16.5".to_string(),
        overline: index.is_multiple_of(2).then(|| "Running".to_string()),
        source: unlucky_presenter::dto::InstanceSource::Configured,
    }
}

fn block(rows: usize) -> Instances {
    Instances {
        rows: (0..rows).map(row).collect(),
        detail: None,
        scan: ScanPhase::Ready,
        rescan_pending: false,
        leaving: Vec::new(),
    }
}

fn model(rows: usize) -> Model {
    let mut model = Model::new(
        Screen::Instances,
        1180.0,
        760.0,
        Some(NavSection::Instances),
    );
    model.instances = block(rows);
    model
}

/// 改前那段判定（M519 之前 `search::matches` 的**原样**）：判据拿它当参考实现。
fn before_matches(name: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    name.to_lowercase().contains(&needle)
}

/// 行数是**推出来的**（`Row.overline.is_some()`），必须与组件自己数出来的 `ListItem::lines()` 一致。
///
/// 这一条是 `whole_rows_height` 不再造 200 个 `ListItem` 的前提：只要它绿，几何就从同一个数出发。
#[test]
fn the_derived_line_count_is_what_the_row_widget_says() {
    for overline in [None, Some("Running".to_string())] {
        let row = Row {
            id: "i".to_string(),
            name: "demo-0".to_string(),
            supporting: "1.20.4".to_string(),
            overline,
            source: unlucky_presenter::dto::InstanceSource::Configured,
        };
        let expected = super::lines_of(&row);
        // 选中态与强制视觉态都不改行数（`row_item` 只往槽位里填东西）——一起钉，防止将来
        // 「某个状态多画一行」时这条推导悄悄失配。
        for selected in [false, true] {
            for forced in Interaction::ALL.map(Some) {
                assert_eq!(
                    row_item(&row, selected, forced).lines(),
                    expected,
                    "`lines_of` 与 `ListItem::lines()` 失配（overline 有无 = {}）",
                    row.overline.is_some()
                );
            }
        }
    }
    // 两行 / 三行两档都得出现，否则上式可能对着一档空转（夹具退化）。
    assert_eq!(super::lines_of(&row_with(None)), 2);
    assert_eq!(super::lines_of(&row_with(Some("Running"))), 3);
}

fn row_with(overline: Option<&str>) -> Row {
    Row {
        id: "i".to_string(),
        name: "demo-0".to_string(),
        supporting: "1.20.4".to_string(),
        overline: overline.map(str::to_string),
        source: unlucky_presenter::dto::InstanceSource::Configured,
    }
}

/// needle 只降一次小写之后，判定结果与改前**逐项相同**（含空查询 / 全空白 / 大小写混合 / 中文）。
#[test]
fn the_filter_is_the_same_predicate_as_before() {
    let names = [
        "demo-0",
        "Demo-1",
        "DEMO-10",
        "Redstone Lab",
        "实例 3",
        "",
        "1.20.4 · Fabric",
    ];
    let queries = [
        "",
        " ",
        "\t",
        "  ",
        "demo",
        "DEMO",
        "Demo-1",
        "  demo-1  ",
        "1",
        "xyz",
        "实例",
        "·",
    ];
    for query in queries {
        let filter = Filter::new(query);
        for name in names {
            let probe = Row {
                id: String::new(),
                name: name.to_string(),
                supporting: String::new(),
                overline: None,
                source: unlucky_presenter::dto::InstanceSource::Configured,
            };
            assert_eq!(
                filter.hit(&probe),
                before_matches(name, query),
                "query = {query:?} / name = {name:?} 的判定结果变了"
            );
        }
    }
    // 空查询这一档单独钉一次：它不许把任何名字筛掉（改前那条 `return true` 的短路）。
    let empty = Filter::new("");
    for name in names {
        let probe = Row {
            id: String::new(),
            name: name.to_string(),
            supporting: String::new(),
            overline: None,
            source: unlucky_presenter::dto::InstanceSource::Configured,
        };
        assert!(empty.hit(&probe));
    }
}

/// 200 行的行序与过滤结果**逐项**相同（不是只比个数）：把 `drawn` 收成每帧一次之后，
/// 行源仍是「模型序 + 参考实现的过滤」。
#[test]
fn the_row_order_and_filter_hold_for_two_hundred_rows() {
    motion::reset();
    let ui = ui();
    let block = block(200);

    for query in ["", "demo-1", "DEMO", "Redstone"] {
        let drawn = Drawn::new(&ui, &block, &Filter::new(query));
        let expected: Vec<&str> = block
            .rows
            .iter()
            .filter(|row| before_matches(&row.name, query))
            .map(|row| row.id.as_str())
            .collect();
        let actual: Vec<&str> = drawn.rows().iter().map(|row| row.id.as_str()).collect();
        assert_eq!(actual, expected, "query = {query:?} 的行序 / 过滤结果变了");
        assert_eq!(drawn.len(), expected.len(), "query = {query:?} 的行数变了");
    }
    // 夹具本身要有非平凡的中间值，否则「全中 / 全不中」两种退化都能让上式通过。
    let middle = Drawn::new(&ui, &block, &Filter::new("demo-1")).len();
    assert!(
        middle > 0 && middle < 200,
        "关键词夹具退化了（命中 {middle} / 200）"
    );
}

/// 视口定高（= 裁切线位置）逐像素相同：参考值用**真的 `ListItem`** 逐行数行高累加。
///
/// 这条是「`whole_rows_height` 不再造 200 个 `ListItem`」的等价性判据：左边是新算法，右边是
/// M519 之前那条（造 `ListItem` → `lines()` → 几何 → `whole_rows_by`）逐字复刻。
#[test]
fn the_viewport_budget_is_the_same_pixels_as_the_widget_heights() {
    motion::reset();
    let ui = ui();
    let block = block(200);
    let drawn = Drawn::new(&ui, &block, &Filter::new(""));

    for body in [304.0_f32, 484.0, 644.0] {
        // M594：卡片上内距（`card_padding`）也要扣掉，与 `viewport_height` 的算式同源。
        let room = body
            - ui.metrics().card_padding
            - HEAD_HEIGHT
            - ui.space(LIST_BOTTOM_INSET)
            - search::row_height(&ui);
        let geometry = crate::app::components::navigation::geometry::ListItemGeometry::of(&ui);
        // M519 之前 `whole_rows_height` 的形状：逐行造 `ListItem`、读它自己的 `lines()`。
        let before = frame::whole_rows_by(
            room,
            block.rows.iter().flat_map(|row| {
                let item = row_item(row, false, None);
                [geometry.height(item.lines()), 0.0]
            }),
        );
        assert_eq!(
            super::viewport_height(&ui, &drawn, body),
            before,
            "正文高 {body} 下视口定高变了（裁切线会落进行中间）"
        );
    }

    // 逐行高度也逐项钉一次：只比「和」会漏掉「两行档与三行档互相补偿」的错。
    let geometry = crate::app::components::navigation::geometry::ListItemGeometry::of(&ui);
    for row in &block.rows {
        let item = row_item(row, false, None);
        assert_eq!(
            Drawn::new(&ui, &block, &Filter::new("")).height(row),
            geometry.height(item.lines()),
            "行 `{}` 的高度与组件自己的行数不一致",
            row.id
        );
    }
}

/// **调用次数**：一次列表构建里行源只许算一次（改前列表档 **3** 次：列头计数 / 画行 / 量视口；
/// 磁贴档 **2** 次：命中数 / 网格）。
///
/// 为什么只能是 1：`drawn` 每跑一次就把泵给的 200 个 id 重新克隆一遍、再把 200 个名字重新降一遍
/// 小写。200 行待机时那是每帧多出来的 ≈400 次分配 / ≈120k 次字符比较（M493 的口径）。
#[test]
fn one_frame_builds_the_row_source_exactly_once() {
    let ui = ui();
    let form = LaunchForm::from_view(None, &LaunchArgsView::default());
    let model = model(200);
    let metrics = layout::frame_metrics(PaneKit::ListDetail, model.window_width);

    for (mode, label) in [(InstanceView::List, "列表"), (InstanceView::Tiles, "磁贴")] {
        for query in ["", "demo-1"] {
            super::forget_calls();
            let element = view(
                &ui,
                metrics,
                &model,
                &form,
                ViewMode {
                    mode,
                    tile_size: TileSize::Medium,
                    query,
                    source: None,
                    isolation: None,
                    busy: false,
                    notices: &[],
                },
            );
            black_box(&element);
            assert_eq!(
                super::calls(),
                1,
                "{label}档（query = {query:?}）一帧里 `drawn` 跑了 {} 次：改前 {label}档是 {}",
                super::calls(),
                if mode == InstanceView::List { 3 } else { 2 }
            );
        }
    }
}
