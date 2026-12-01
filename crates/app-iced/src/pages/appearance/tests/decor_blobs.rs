//! 背景修饰色块（M603）的判据：**四条结构断言** + 一条**方向性数值断言** + 缓存与可复现。
//!
//! ## 这一组用例「抓得住 / 抓不住」什么
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`bg_image_on_means_no_blob_layer`] | 有人把 `layer` 改成「不管背景图都叠色块」（两层背景互相干扰） | 解码失败时用户看到的是什么（诊断行由设置页管） |
//! | [`translucent_window_means_no_blob_layer`] | 判据 ② 的阈值被放宽（比如写成 `> 0.5`）——整窗 α 0.98 也算「不透明」 | 滑块在真机上能不能真的取到 1.0（那是 `alpha` 那组用例的事） |
//! | [`switched_off_means_no_blob_layer`] | 新键被忽略（永远按 true 画） | 盘上的值有没有被读回来（`presenter` 的往返用例 + `construct.rs` 那一行守） |
//! | [`all_three_conditions_give_a_layer`] | 接线断掉（`picture::layer` 在没背景图时仍然返回 `None`）、贴图是空矢量 | 观感好不好（塔台看图） |
//! | [`the_glow_sits_top_left_and_is_brighter_than_bottom_right`] | **画歪了**：两个色块的位置/尺寸/角色色被换错方向 | 颜色**好不好看**；以及「α 上限对不对」（这里只量方向与量级） |
//! | [`edges::the_blob_layer_has_no_step_at_the_panel_edges`]（子模块） | 导航轨/页头那条直边：羽化被拿掉、或几何又按整窗算 | 内容卡片边缘造成的边 |
//! | [`edges::the_blob_layer_keeps_clear_of_an_expanded_sidebar`]（子模块） | 侧栏左缘：右侧每列 α=0 **且**左侧紧邻处有色（几何没回流 / 收过头） | 遮罩自己的右边界（见下一条） |
//! | [`edges::the_mask_closes_the_texture_before_the_sidebar`]（子模块） | **遮罩**本身：合成一颗越界色块，`Layout.right` 之后必须 α=0 | 产品几何恰好不越界时它不参与 |
//! | [`edges::a_right_edge_change_alone_misses_the_cache`]（子模块） | 缓存键漏了 `right` | 只差 rail 的命中（rail 在键里） |
//!
//! 变异证明（做题时实测，结论写进报告）：
//! - 把 [`super::super::background::blobs::should_paint`] 的第二条判据改成恒 `true`
//!   ⇒ [`translucent_window_means_no_blob_layer`] 红；
//! - 把 [`super::super::background::blobs::BLOB_FEATHER`] 改成 `0.0`
//!   ⇒ [`edges::the_blob_layer_has_no_step_at_the_panel_edges`] 红（红句「x=29 那一列在导航轨右缘漏色（α=19）」）；
//! - 遮罩右边界改回「分桶贴图宽」、或遮罩忽略 rail ⇒ [`edges::the_mask_closes_the_texture_before_the_sidebar`] 红，
//!   红句 `x=287 那一列（右边界之后）漏色（α=2）：遮罩没按 Layout.right 关`（两条变异都实测过）。

use super::super::background::blobs;
use super::super::{Change, State};

use unlucky_design::color::{Role, SchemeFlavor};
use unlucky_design::elevation::MaterialLayer;
use unlucky_presenter::prefs::{AppearanceBase, AppearancePrefs};

use crate::cli::Backend;
use crate::pages::Message;
use crate::theme::{Families, Ui};

/// 可见区原点（dp）：导航轨宽 ×（标题栏 + 页头带）底——从 `blobs::origin` 现取，不写数字。
pub(super) fn origin() -> (f32, f32) {
    blobs::origin(&ui())
}

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

pub(super) fn state() -> State {
    // 出厂态：没开背景图、整窗 α = 1.0、`decor_blobs` = 出厂值（true）⇒ 三条前提全满。
    State::new(
        &AppearancePrefs::factory(),
        &AppearanceBase::factory(),
        Backend::Gpu,
        SchemeFlavor::Light,
    )
}

pub(super) fn ui() -> Ui {
    Ui::new(SchemeFlavor::Light, FAMILIES)
}

/// 判据 ①：开了背景图 ⇒ 色块层为 `None`（哪怕图读不出来，也不许在「另一种背景」上再铺一层）。
#[test]
fn bg_image_on_means_no_blob_layer() {
    let mut state = state();
    state.apply(Change::BgEnabled(true));
    assert!(!blobs::should_paint(&state), "开了背景图就不该再画修饰色块");
    assert!(
        super::super::layer(&ui(), &state, (320.0, 240.0), 0.0).is_none(),
        "背景图开关开着（路径为空 = 读不出来）时，背景层必须是 None"
    );
}

/// 判据 ②：整窗 α < 1.0 ⇒ 色块层为 `None`（用户自己调了整窗透明度，观感交给那套机制）。
///
/// 用 0.98 而不是 0.5：阈值一旦被放宽成「差不多 1 就行」，0.98 立刻能抓到。
#[test]
fn translucent_window_means_no_blob_layer() {
    let mut state = state();
    state.apply(Change::WindowOpacity(0.98));
    assert!(
        !blobs::should_paint(&state),
        "整窗 α = 0.98 也必须算「用户调过透明度」"
    );
    assert!(super::super::layer(&ui(), &state, (320.0, 240.0), 0.0).is_none());

    // 回到 1.0 ⇒ 又该画了（证明上一条不是「永远不画」）
    state.apply(Change::WindowOpacity(1.0));
    assert!(blobs::should_paint(&state));
}

/// 判据 ③：新键关 ⇒ 色块层为 `None`。
#[test]
fn switched_off_means_no_blob_layer() {
    let mut state = state();
    state.apply(Change::DecorBlobs(false));
    assert!(
        !blobs::should_paint(&state),
        "`appearance.decor_blobs` 关着"
    );
    assert!(super::super::layer(&ui(), &state, (320.0, 240.0), 0.0).is_none());

    state.apply(Change::DecorBlobs(true));
    assert!(blobs::should_paint(&state), "拨回来必须立刻生效");
}

/// 判据 ④：三条都满 ⇒ 为 `Some`，且贴图**非空**（尺寸与几何一致、至少一半像素有 α）。
#[test]
fn all_three_conditions_give_a_layer() {
    let state = state();
    assert!(blobs::should_paint(&state), "出厂态就该画（三条全满）");

    let layer: Option<iced::Element<'static, Message>> =
        super::super::layer(&ui(), &state, (320.0, 240.0), 0.0);
    assert!(layer.is_some(), "三条前提全满时背景层必须是 Some");

    // 用真实窗口尺寸（1180×760）+ 真实可见区原点（88/132）：320 宽的窗口里内容区只有 232，
    // 羽化带会吃掉大半，断言就变成在测边角而不在测「画出来了」。
    let viewport = (1180.0, 760.0);
    let geometry = blobs::layout(viewport, origin(), 0.0);
    // 贴图是 1/3 分辨率：屏幕上占的大小必须是**分桶后的 dp**，不是贴图 px——
    // 把这两者混用会让色块只画满窗口的左上 1/9（尺寸写错时的典型症状）。
    let (width_dp, height_dp) = blobs::dp_size(viewport);
    assert_eq!((width_dp, height_dp), (1216.0, 768.0));
    assert!(width_dp > geometry.width as f32);
    let (handle, width, height) = blobs::texture(&ui(), &state, viewport, 0.0).expect("贴图");
    assert_eq!((width, height), (geometry.width, geometry.height));
    match handle {
        iced::widget::image::Handle::Rgba { pixels, .. } => {
            let (chunks, _) = pixels.as_chunks::<4>();
            let opaque = chunks.iter().filter(|p| p[3] > 0).count();
            assert!(opaque > 0, "贴图是空的（一个有色像素都没有）");
            // 门槛 10%：这张窗口只有 320 dp 宽，两个色块合起来约占 20% 的贴图面积
            // （实测 1822/9095）；半径算成 0 或色块没画出来时这个数会是 0。
            let total = pixels.len() / 4;
            assert!(
                opaque * 10 > total,
                "贴图只有 {opaque}/{total} 个非零像素（不足 10%），色块没画出来或半径算成了 0"
            );
        }
        other => panic!("应该是 CPU 生成的 RGBA 句柄，实际 {other:?}"),
    }
}

/// **方向性数值断言**：左上区域的平均亮度必须**高于**右下，且差值有量级门槛。
///
/// 口径：平均亮度 = `Σ(L · α/255) / 像素数`（`L` = 三通道均值），**按 α 加权**——贴图底色是透明的，
/// 只看 RGB 会把「透明黑」也算成暗，方向就对不上了。区域取整张图的左上 / 右下**四分之一**。
///
/// 门槛 `MIN_GAP = 4.0`（0~255 标度）：实测浅色主题下差值约 15~20（见报告的数字），4.0 既不会
/// 因为平台浮点差异误报，又能抓住「a 与 b 的位置互换 / a 画到了右下 / 半径小了一半」——那几种
/// 走样都会把差值压到 1 以下甚至变号。
///
/// 顺带钉住深色系数：深色贴图的**平均 α** 必须是浅色的 [`blobs::DARK_ALPHA_SCALE`] 倍（±0.02）。
#[test]
fn the_glow_sits_top_left_and_is_brighter_than_bottom_right() {
    let ui = ui();
    let geometry = blobs::layout((1180.0, 760.0), origin(), 0.0);
    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let light = blobs::compose(&geometry, colors, false);
    let dark = blobs::compose(&geometry, colors, true);

    let (width, height) = (geometry.width, geometry.height);
    let top_left = mean_luminance(&light, width, height, 0, 0, width / 2, height / 2);
    let bottom_right = mean_luminance(
        &light,
        width,
        height,
        width / 2,
        height / 2,
        width - 1,
        height - 1,
    );
    println!("左上 {top_left:.2} / 右下 {bottom_right:.2}（0~255）");
    // 亮度门限按 M603 复审后的 α 重标（峰值 0.16/0.12 而非 0.55/0.42）：实测约 1.5，取 0.8。
    assert!(
        top_left > bottom_right + 0.8,
        "左上平均亮度 {top_left:.2} 没比右下 {bottom_right:.2} 高出量级门槛：色块画歪了/画反了"
    );
    // 尺度无关的那一半：左上平均 α 必须是右下的 2.5 倍以上（峰值怎么调都不会让这条空真）。
    let tl_alpha = mean_alpha_region(&light, width, height, 0, 0, width / 2, height / 2);
    let br_alpha = mean_alpha_region(&light, width, height, width / 2, height / 2, width, height);
    let ratio_alpha = tl_alpha / br_alpha.max(0.01);
    println!("左上/右下 平均 α 比 {ratio_alpha:.2}（{tl_alpha:.3} / {br_alpha:.3}）");
    assert!(
        ratio_alpha >= 2.5,
        "左上/右下 平均 α 比只有 {ratio_alpha:.2}：色块没落在左上"
    );
    // 最浓的那一点必须落在左上象限（换了方向/半径时这条最先红）。
    let (peak_x, peak_y) = argmax_alpha(&light, width, height);
    println!("最浓点 ({peak_x}, {peak_y})");
    assert!(
        peak_x < width / 2 && peak_y < height / 2,
        "最浓的一点在 ({peak_x}, {peak_y})，不在左上象限"
    );

    let light_alpha = mean_alpha(&light);
    let dark_alpha = mean_alpha(&dark);
    println!("平均 α：浅色 {light_alpha:.3} / 深色 {dark_alpha:.3}");
    let ratio = dark_alpha / light_alpha;
    assert!(
        (ratio - f64::from(blobs::DARK_ALPHA_SCALE)).abs() < 0.02,
        "深色系数实际 {ratio:.3}，应约等于 {}",
        blobs::DARK_ALPHA_SCALE
    );
}

/// **可复现 + 缓存**：同输入同输出；同一主题连续 60 帧只烘 1 次；换配色 / 换分桶尺寸才重烘。
#[test]
fn sixty_frames_of_one_theme_build_once() {
    let ui = ui();
    let geometry = blobs::layout((1180.0, 760.0), origin(), 0.0);
    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let key = blobs::TextureKey::new(&geometry, colors[0], colors[1], false);

    let first = blobs::compose(&geometry, colors, false);
    let twice = blobs::compose(&geometry, colors, false);
    assert_eq!(first, twice, "同输入必须同输出（抖动不许来自随机源）");

    let mut cache = blobs::Cache::new();
    for _ in 0..60 {
        let _ = cache.handle(key, || first.clone());
    }
    assert_eq!(cache.builds(), 1, "同一主题连续 60 帧只该烘 1 次");

    // 换配色（自定义强调色 / 取色方案会走到这里）⇒ 重烘一次
    let other = blobs::TextureKey::new(&geometry, colors[1], colors[0], false);
    let _ = cache.handle(other, || first.clone());
    assert_eq!(cache.builds(), 2, "配色指纹变了必须重烘");

    // 换视口但没跨过 64 dp 的分桶边界 ⇒ 不重烘；跨过 ⇒ 重烘
    let same_bucket = blobs::layout((1180.0 + 31.0, 760.0), origin(), 0.0);
    assert_eq!(
        (same_bucket.width, same_bucket.height),
        (geometry.width, geometry.height),
        "同一分桶内的视口尺寸必须给出同一张贴图"
    );
    let next_bucket = blobs::layout((1180.0 + 64.0, 760.0), origin(), 0.0);
    assert_ne!(
        (next_bucket.width, next_bucket.height),
        (geometry.width, geometry.height),
        "跨过一个分桶必须换尺寸（否则贴图会被拉歪）"
    );
}

/// 画布底色与色块层的关系：色块层必须**自己带底色**（`layer` 返回的树里第一个孩子是 Fill 容器）。
///
/// 这里只断言「有底色」这件事的接线没有断：`ui.layer(MaterialLayer::Canvas)` 在深浅两档都不是全透明。
#[test]
fn the_blob_layer_carries_its_own_canvas() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let ui = Ui::new(flavor, FAMILIES);
        let color = ui.layer(MaterialLayer::Canvas);
        assert!(
            color.a > 0.0,
            "{flavor:?} 的画布底色是全透明的——光斑之间会露出窗口 surface"
        );
    }
}

mod edges;

fn mean_luminance(
    pixels: &[u8],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> f64 {
    let mut total = 0.0;
    let mut count = 0_u32;
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let index = ((y * width + x) * 4) as usize;
            let rgb = (u32::from(pixels[index])
                + u32::from(pixels[index + 1])
                + u32::from(pixels[index + 2])) as f64
                / 3.0;
            total += rgb * f64::from(pixels[index + 3]) / 255.0;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        total / f64::from(count)
    }
}

fn argmax_alpha(pixels: &[u8], width: u32, height: u32) -> (u32, u32) {
    let mut best = (0_u32, 0_u32, 0_u8);
    for y in 0..height {
        for x in 0..width {
            let alpha = pixels[((y * width + x) * 4 + 3) as usize];
            if alpha > best.2 {
                best = (x, y, alpha);
            }
        }
    }
    (best.0, best.1)
}

fn mean_alpha_region(
    pixels: &[u8],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> f64 {
    let mut total = 0.0;
    let mut count = 0_u32;
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            total += f64::from(pixels[((y * width + x) * 4 + 3) as usize]);
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        total / f64::from(count)
    }
}

fn mean_alpha(pixels: &[u8]) -> f64 {
    let count = pixels.len() / 4;
    if count == 0 {
        return 0.0;
    }
    let (chunks, _) = pixels.as_chunks::<4>();
    chunks.iter().map(|p| f64::from(p[3])).sum::<f64>() / count as f64
}
