//! 边界判据（M603 复审 A / 三轮侧栏）：色块层在三条不透明覆盖层的边界上没有台阶，且**遮罩本身**
//! 能在色块越界时把它关掉。
//!
//! | 边界 | 覆盖层 | 判据 |
//! |---|---|---|
//! | `x = 88`（导航轨右缘） | `shell/nav.rs` 的 Canvas 填充 | 边界列 α 恰好 0 + 相邻像素差 ≤3 |
//! | `y = 132`（页头带下缘） | `pages/frame.rs` 的 Canvas 填充 | 边界行 α 恰好 0 + 相邻像素差 ≤3 |
//! | `x = 窗宽 − 侧栏宽`（侧栏左缘） | 助手栏的 Canvas 填充（展开 280~360） | 右侧每列 α=0 **且** 左侧紧邻处有 α>0 + 相邻差 ≤3 |
//!
//! 侧栏那条为什么要「两侧都断」：几何回流本身就会把色块收在侧栏之前，只看「右侧为 0」的话，
//! 遮罩写错（用分桶贴图宽 / 干脆不看 rail）也照样绿。所以另有一组**合成越界色块**的用例，
//! 直接把 α 分布压在遮罩上判。采样与合成工具在 [`sample`]。

use super::{origin, ui};
use crate::pages::appearance::background::blobs;

use unlucky_design::color::Role;
use unlucky_design::elevation::MaterialLayer;
use unlucky_design::spacing::LayoutMetrics;

mod sample;
use sample::{
    has_alpha_within, texture_alpha, texture_of, viewport, worst_step, worst_vertical, Covers,
};

/// **边界判据（M603 复审 A）**：导航轨右缘与页头带下缘没有台阶，且边界两侧「该有 / 不该有」都对。
///
/// 抓得住：①羽化被拿掉/改小；②几何又按整窗算（a 的中心压到导轨底下，边界上 α 不再为 0）。
/// 抓不住：右侧助手栏那条（下面单独的用例）。
///
/// 变异（实测）：`BLOB_FEATHER` 临时改成 `0.0` ⇒ 本条红（红句：边界列漏色）。
#[test]
fn the_blob_layer_has_no_step_at_the_panel_edges() {
    let ui = ui();
    let viewport = viewport();
    let covers = Covers {
        nav: origin().0,
        header: origin().1,
        rail: 0.0,
    };
    let geometry = blobs::layout(viewport, origin(), 0.0);
    let texture = texture_of(&ui, viewport, 0.0);
    let canvas = ui.layer(MaterialLayer::Canvas);

    let boundary_x = geometry.origin.0.floor() as u32;
    let boundary_y = geometry.origin.1.floor() as u32;
    for y in 0..geometry.height {
        let alpha = texture_alpha(&texture, &geometry, boundary_x, y);
        assert_eq!(
            alpha, 0,
            "x={boundary_x} 那一列在导航轨右缘漏色（α={alpha}）"
        );
    }
    for x in 0..geometry.width {
        let alpha = texture_alpha(&texture, &geometry, x, boundary_y);
        assert_eq!(
            alpha, 0,
            "y={boundary_y} 那一行在页头带下缘漏色（α={alpha}）"
        );
    }
    // 边界两侧该有的那边要有：紧邻导轨右缘的 80 dp 内必须有色（否则色块被收得过头）。
    assert!(
        has_alpha_within(&texture, &geometry, covers.nav + 8.0, 80.0),
        "导航轨右缘右侧 80 dp 内一个有色像素都没有：色块没画出来或被裁过头"
    );

    let (worst, at) = worst_step(&texture, &geometry, canvas, &covers, viewport);
    println!(
        "nav/header 边界最大台阶 {worst:.2}/255 @ ({:.0}, {:.0})",
        at.0, at.1
    );
    assert!(
        worst <= 3.0,
        "({:.0}, {:.0}) 处相邻像素每通道差 {worst:.2}/255（> 3）：色块层在面板边界上留下了台阶",
        at.0,
        at.1
    );
}

/// **侧栏判据（M603 三轮）**：侧栏左缘**右侧每列 α 都是 0**，**左侧紧邻处必须还有色**。
///
/// 两条缺一不可：只看右侧为 0，遮罩写错也能绿（几何回流已经把色块收在边界之前）；只看左侧有色，
/// 遮罩根本不存在时也绿。两条同时成立，才说明「色块进了可见区、且停在侧栏之前」。
///
/// 抓得住：①几何没回流（右块仍伸到侧栏底下 ⇒ 右侧出现非零 α）；②收缩过头（左侧 80 dp 内全 0）。
/// 抓不住：遮罩自己的右边界用错宽度——那要看 `the_mask_closes_the_texture_before_the_sidebar`。
#[test]
fn the_blob_layer_keeps_clear_of_an_expanded_sidebar() {
    let ui = ui();
    let viewport = viewport();
    let sidebar = LayoutMetrics::DESKTOP.ai_panel_width;
    let covers = Covers {
        nav: origin().0,
        header: origin().1,
        rail: sidebar,
    };
    let geometry = blobs::layout(viewport, origin(), sidebar);
    let texture = texture_of(&ui, viewport, sidebar);
    let canvas = ui.layer(MaterialLayer::Canvas);

    assert_eq!(geometry.rail, sidebar, "侧栏宽度要原样进几何");
    let edge = viewport.0 - sidebar;
    let first_covered = (edge / blobs::TEXTURE_DIVISOR).ceil() as u32;
    for column in first_covered..geometry.width {
        for y in 0..geometry.height {
            let alpha = texture_alpha(&texture, &geometry, column, y);
            assert_eq!(
                alpha, 0,
                "x={column} 那一列（侧栏左缘之后）漏色（α={alpha}）：色块伸到了侧栏底下"
            );
        }
    }
    assert!(
        has_alpha_within(&texture, &geometry, edge - 80.0, 80.0),
        "侧栏左缘左侧 80 dp 内一个有色像素都没有：色块被收过头（右块等于没画）"
    );

    let (worst, at) = worst_vertical(&texture, &geometry, canvas, &covers, viewport, edge);
    println!(
        "侧栏边界最大台阶 {worst:.2}/255 @ ({:.0}, {:.0})",
        at.0, at.1
    );
    assert!(
        worst <= 3.0,
        "({:.0}, {:.0}) 处相邻像素每通道差 {worst:.2}/255（> 3）：侧栏展开时色块在它左缘切出了竖边",
        at.0,
        at.1
    );
}

/// **遮罩判据**：就算色块**越界**，`compose` 也必须把 `Layout.right` 之后的 α 全部关掉。
///
/// 用合成几何（把 b 挪到边界上并放大），所以这条判据不依赖「产品几何刚好不越过边界」——
/// 它直接判遮罩用的是不是 `Layout.right`。这一条才是「右边界用错宽度」与「遮罩忽略 rail」的
/// 特异判据（产品那张图在两种变异下都可能照样合规）。
///
/// 变异（实测，两条都红在本条）：遮罩右边界改回分桶贴图宽 / 遮罩忽略 rail ⇒
/// `x=287 那一列（右边界之后）漏色（α=2）：遮罩没按 Layout.right 关`。
#[test]
fn the_mask_closes_the_texture_before_the_sidebar() {
    let ui = ui();
    let viewport = viewport();
    let sidebar = LayoutMetrics::DESKTOP.ai_panel_width;
    let mut geometry = blobs::layout(viewport, origin(), sidebar);
    let boundary = geometry.right / blobs::TEXTURE_DIVISOR;
    // 合成一颗**明确越界**的色块：圆心在边界上、半径 60 texel（≈180 dp）。
    geometry.blobs[1].center = (boundary, geometry.blobs[1].center.1);
    geometry.blobs[1].radius = 60.0;
    geometry.blobs[1].alpha = 0.5;

    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let texture = blobs::compose(&geometry, colors, false);

    let first_covered = boundary.ceil() as u32;
    for column in first_covered..geometry.width {
        for y in 0..geometry.height {
            let alpha = texture_alpha(&texture, &geometry, column, y);
            assert_eq!(
                alpha, 0,
                "x={column} 那一列（右边界之后）漏色（α={alpha}）：遮罩没按 Layout.right 关"
            );
        }
    }
    assert!(
        has_alpha_within(&texture, &geometry, boundary - 40.0, 40.0),
        "边界之内没有任何 α>0：合成色块没画出来，这条判据会空真"
    );
}

/// `rail = 0` 时右边界必须落在**真实窗口**右缘（不是分桶后的贴图宽）。
///
/// 产品尺寸（1180×760、1000×700、1153×760）实测与旧式逐位相同；非产品尺寸（如 900×760）当
/// 色块尾部正好落在羽化带里时可能有 ≤1 级 α 差——这里只钉边界量本身。
#[test]
fn a_zero_rail_inset_leaves_the_right_edge_alone() {
    let viewport = viewport();
    let plain = blobs::layout(viewport, origin(), 0.0);
    assert_eq!(plain.rail, 0.0, "rail = 0 必须原样保留");
    assert_eq!(
        plain.right, viewport.0,
        "rail = 0 时右边界必须是真实窗口右缘"
    );

    let sidebar = LayoutMetrics::DESKTOP.ai_panel_width;
    let with_rail = blobs::layout(viewport, origin(), sidebar);
    assert_eq!(with_rail.rail, sidebar);
    assert_eq!(
        with_rail.right,
        viewport.0 - sidebar,
        "右边界要收到侧栏左缘"
    );

    let ui = ui();
    let rightmost = |rail: f32| {
        let geometry = blobs::layout(viewport, origin(), rail);
        let texture = texture_of(&ui, viewport, rail);
        (0..geometry.width)
            .rev()
            .find(|x| (0..geometry.height).any(|y| texture_alpha(&texture, &geometry, *x, y) > 0))
            .unwrap_or(0)
    };
    let plain_edge = rightmost(0.0);
    let rail_edge = rightmost(sidebar);
    println!("最右有色列：rail=0 → {plain_edge}；rail={sidebar} → {rail_edge}");
    assert!(
        plain_edge > rail_edge + 60,
        "rail=0 的最右有色列 {plain_edge} 与 rail={sidebar} 的 {rail_edge} 差得太少：inset 没生效"
    );
}

/// **分桶判据（复审三轮 P2-3）**：一次 48→320 的展开动画只能重烤「手数得过来」的几张。
///
/// 顺带打一行单次 `compose` 的耗时（debug 档；release 没跑，见报告「没验的部分」）。
#[test]
fn an_expand_animation_rebuilds_only_a_handful_of_textures() {
    let mut seen = std::collections::BTreeSet::new();
    let mut rail = 48.0_f32;
    while rail <= 320.0 {
        seen.insert(blobs::layout(viewport(), origin(), rail).rail as u32);
        rail += 0.25;
    }
    println!(
        "48→320 一次展开的分桶数 {}：{:?}（RAIL_BUCKET={}）",
        seen.len(),
        seen,
        blobs::RAIL_BUCKET
    );
    assert!(
        (3..=12).contains(&seen.len()),
        "一次展开重烤 {} 张（应落在 3~12）：分桶太细会把动画逐帧重烤",
        seen.len()
    );

    let ui = ui();
    let geometry = blobs::layout(viewport(), origin(), 0.0);
    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let started = std::time::Instant::now();
    for _ in 0..20 {
        let _ = blobs::compose(&geometry, colors, false);
    }
    let each = started.elapsed().as_secs_f64() * 1000.0 / 20.0;
    println!(
        "compose {}×{} 单次 {each:.2} ms（debug 档）",
        geometry.width, geometry.height
    );
}

/// **缓存键判据（复审三轮 P2-2）**：只有右边界不同的两张贴图不许互相命中。
///
/// 1160 与 1180 落进同一个 64 dp 分桶（贴图尺寸相同）、rail 都是 0，只有 `right` 不同。
#[test]
fn a_right_edge_change_alone_misses_the_cache() {
    let ui = ui();
    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let narrow = blobs::layout((1160.0, 760.0), origin(), 0.0);
    let wide = blobs::layout((1180.0, 760.0), origin(), 0.0);
    assert_eq!(
        (narrow.width, narrow.height, narrow.rail),
        (wide.width, wide.height, wide.rail),
        "这两个宽度必须落进同一个贴图分桶，否则这条判据测不到 right 这一维"
    );
    assert_ne!(narrow.right, wide.right);

    let first = blobs::TextureKey::new(&narrow, colors[0], colors[1], false);
    let second = blobs::TextureKey::new(&wide, colors[0], colors[1], false);
    let mut cache = blobs::Cache::new();
    let _ = cache.handle(first, || vec![0; 4]);
    let _ = cache.handle(second, || vec![0; 4]);
    assert_eq!(cache.builds(), 2, "只差右边界也必须重建一次");
}
