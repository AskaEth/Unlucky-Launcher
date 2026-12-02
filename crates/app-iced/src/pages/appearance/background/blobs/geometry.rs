//! 修饰色块的**几何**：视口 → 贴图尺寸 + 两个色块的圆心/半径/α，以及右侧栏 inset 的分桶。
//!
//! M603 三轮从 `blobs.rs` 纯搬移（那边加完 rail 之后 404 行，越过 400 硬线）。口径没改：
//! 比例按**可见内容区**（窗口 − 左轨/页头 − 侧栏）算，坐标最后换算到贴图像素；`rail = 0` 时
//! **几何**各项与「没有侧栏」逐位相同（`x − 0.0` 是精确减法）；**遮罩右边界**另有条件说明（见 `layout`）。

use crate::theme::Ui;

use super::{
    BLOB_A_ALPHA, BLOB_A_CENTER, BLOB_A_DIAMETER, BLOB_A_INSET, BLOB_A_MAX, BLOB_B_ALPHA,
    BLOB_B_DIAMETER, BLOB_B_INSET, BLOB_B_MAX, TEXTURE_DIVISOR, VIEWPORT_BUCKET,
};

/// 右侧栏 inset 的**缓存分桶**（dp）：侧栏拖拽/展开动画里宽度逐帧变化，不量化就会每帧重烤。
///
/// 取 **32**（复审三轮要求的 32~48 档）：48→320 的展开动画只跨 9 档，逐帧插值（约 22.7 dp/帧）
/// 基本一帧一档，而不是「每帧一档」。边缘按 32 dp 跳，落在 28 dp 羽化带外侧的平坦段上，
/// 肉眼看不出来（数字见报告「一次展开动画的实际重建张数」）。
pub const RAIL_BUCKET: f32 = 32.0;

/// 一个色块（坐标与半径都在**贴图像素**里）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blob {
    /// 径向中心。
    pub center: (f32, f32),
    /// 衰减半径：到这个距离 α 归零。
    pub radius: f32,
    /// α 上限（还没乘深色系数）。
    pub alpha: f32,
}

/// 一帧贴图的几何：尺寸 + 可见区原点 + 两个色块。`PartialEq` 给单测用（同输入必须同几何）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// 贴图宽（px）。
    pub width: u32,
    /// 贴图高（px）。
    pub height: u32,
    /// **可见内容区原点**（贴图像素）：导航轨右缘 / 页头带下缘。羽化带从这里开始。
    pub origin: (f32, f32),
    /// **右侧栏当前占用的宽度（dp，已按 [`RAIL_BUCKET`] 量化）**；`0` = 未占用（拆出页 / 没有侧栏）。
    /// 它是**右边界 inset**：贴图的 α 在这条边之前归零，侧栏左缘才不会切出一条竖边。
    pub rail: f32,
    /// **右边界**（dp）：`真实视口宽 − rail`。注意是**真实**视口，不是分桶后的贴图宽——
    /// 贴图比窗口大 0~63 dp（分桶向上取整），但侧栏贴在真实窗口的右边。
    pub right: f32,
    /// `[a, b]`。
    pub blobs: [Blob; 2],
}

/// 侧栏宽度 → 缓存分桶（[`RAIL_BUCKET`] dp 一档；`0` 与非有限值都归 0）。
///
/// 为什么量化：`AgentUi::rail_width` 在展开/收起那 200 ms 里逐帧插值（约 22.7 dp/帧），不量化
/// 就会每帧重烤一张贴图。量化后边缘按 [`RAIL_BUCKET`] 跳，拖动停下即固定。
fn quantize_rail(rail: f32) -> f32 {
    if !rail.is_finite() || rail <= 0.0 {
        0.0
    } else {
        (rail / RAIL_BUCKET).round() * RAIL_BUCKET
    }
}

/// 可见内容区的原点（dp）：导航轨宽 × （标题栏 + 页头带）底。
///
/// 两个量都从 [`unlucky_design::spacing::LayoutMetrics`] 取，**不写字面量**：轨宽会随折叠态变
/// （这里取展开档 `LayoutMetrics::nav_rail_width`——收起时轨更窄，羽化起点留在 88 只会多一条
/// 平坦过渡带，不会出现台阶），页头取带副标题的那一档（两行页头是多数页面的形态；单行页头下
/// 只会多一条平坦带，同样不会出边）。
#[must_use]
pub fn origin(ui: &Ui) -> (f32, f32) {
    let metrics = ui.metrics();
    (
        metrics.nav_rail_width,
        metrics.titlebar_height + metrics.header_height(true),
    )
}

/// 视口 → 分桶后的 **dp 尺寸**（贴图在屏幕上要占多大，见 `blobs::layer` 的 `ContentFit::Fill`）。
#[must_use]
pub fn dp_size(viewport: (f32, f32)) -> (f32, f32) {
    (bucket(viewport.0), bucket(viewport.1))
}

/// 视口 + 可见区原点 + 右侧栏 inset → 几何（纯函数）。视口先按 [`VIEWPORT_BUCKET`] **向上**取整：
/// 贴图只会比窗口大一点，铺在左上角时多出来的部分被窗口裁掉，永远不会留缝（向下取整会）。
///
/// 两个色块的比例按**内容区**（视口 − 原点 − 右侧栏）算：官网的 `46vw` 是相对内容区说的，而我们的窗口
/// 左边有 88 dp 的轨、上边有 132 dp 的标题栏 + 页头带——按整窗算会把 a 的中心推到轨底下（这正是
/// 返工前「左块只见一条边」的原因）。
///
/// `rail` = 右侧栏当前占用宽度（`AgentUi::rail_width` 的真值；0 = 未占用）。它只进 `Layout.rail`
/// 与遮罩的**右边界**：`rail = 0` 时右边界是**真实视口宽**（不是分桶后的贴图宽）。
/// 产品尺寸（1180×760、1000×700、1153×760）实测与旧式逐位相同；非产品尺寸（如 900×760）当色块
/// 尾部正好落在右羽化带里时，可能有 **≤1 级 α 差**——这里不宣称「逐位相同」是通式。
#[must_use]
pub fn layout(viewport: (f32, f32), origin: (f32, f32), rail: f32) -> Layout {
    let (width_dp, height_dp) = dp_size(viewport);
    let width = texture_len(width_dp);
    let height = texture_len(height_dp);
    let scale = 1.0 / TEXTURE_DIVISOR;
    let rail = quantize_rail(rail);
    // 可见内容区 = 窗口 − 左轨/页头 − 右侧栏。侧栏展开时色块跟着收进剩下的那一块，
    // 否则右块整块落在侧栏底下（只剩 α≈0.003 的边角，等于消失）。`rail = 0` 时各项逐位不变。
    let content_width = (width_dp - origin.0 - rail).max(1.0);
    let content_height = (height_dp - origin.1).max(1.0);

    let a_diameter = (BLOB_A_DIAMETER * content_width).min(BLOB_A_MAX);
    let a_left = origin.0 + BLOB_A_INSET.0 * content_width;
    let a_top = origin.1 + BLOB_A_INSET.1 * content_height;
    let a_center = (
        (a_left + BLOB_A_CENTER.0 * a_diameter) * scale,
        (a_top + BLOB_A_CENTER.1 * a_diameter) * scale,
    );

    let b_diameter = (BLOB_B_DIAMETER * content_width).min(BLOB_B_MAX);
    // 内容区右缘（窗口右缘 − 侧栏）× 官网的 `right:-8%`（本项目取「向内 8%」，见 BLOB_B_INSET）。
    let b_right = (width_dp - rail) + BLOB_B_INSET.1 * content_width;
    let b_top = origin.1 + BLOB_B_INSET.0 * content_height;
    let b_center = (
        (b_right - b_diameter / 2.0) * scale,
        (b_top + b_diameter / 2.0) * scale,
    );

    Layout {
        width,
        height,
        origin: (origin.0 * scale, origin.1 * scale),
        rail,
        right: (viewport.0 - rail).max(1.0),
        blobs: [
            Blob {
                center: a_center,
                radius: 0.5 * a_diameter * scale,
                alpha: BLOB_A_ALPHA,
            },
            Blob {
                center: b_center,
                radius: 0.5 * b_diameter * scale,
                alpha: BLOB_B_ALPHA,
            },
        ],
    }
}

/// 视口边长 → 分桶后的 dp（向上取整到 [`VIEWPORT_BUCKET`] 的整数倍，至少一格）。
fn bucket(value: f32) -> f32 {
    let value = if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    };
    (value / VIEWPORT_BUCKET).ceil() * VIEWPORT_BUCKET
}

/// 分桶后的 dp → 贴图像素（至少 1）。
fn texture_len(dp: f32) -> u32 {
    ((dp / TEXTURE_DIVISOR).round() as u32).max(1)
}
