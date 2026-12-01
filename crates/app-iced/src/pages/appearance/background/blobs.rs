//! 背景**修饰色块**（M603）：没设背景图、整窗也完全不透明时，按当前主题在左上 / 右上铺两层软光斑。
//!
//! ## 为什么是「CPU 生成一张 RGBA 贴图」，而不是渐变 / 叠圆
//!
//! 官网用 `radial-gradient` + `filter:blur(70px)` 画两个 `div.blob`（量出来的数字见
//! `DevDocs/00-短期清单.md` 追加十一 §31）。iced 0.14 **没有**径向渐变（`Gradient` 只有
//! `Linear`）也**没有** blur，所以抄 CSS 的写法在这里不成立。选贴图路线的理由只有一条但很硬：
//! **它在 wgpu 与 tiny-skia（软件渲染）两套渲染器上出的是同一张图**——自定义 shader 会让软渲染
//! 路径掉队，而叠几十个半透明圆在低 α 下会叠出可见的环带。
//!
//! ## 观感参数（照官网口径，单位是 dp）
//!
//! | 档 | 直径 | 位置 | 径向 α 上限 | 衰减到 0 |
//! |---|---|---|---|---|
//! | a（primary） | `46% × 内容区宽`，封顶 [`BLOB_A_MAX`] | 内容区左上（`-10%` / `-18%`） | [`BLOB_A_ALPHA`] | 内切圆边缘 |
//! | b（tertiary） | `38% × 内容区宽`，封顶 [`BLOB_B_MAX`] | 内容区右上（右越出 `8%`、顶 `4%`） | [`BLOB_B_ALPHA`] | 同上 |
//!
//! 深色主题整体乘 [`DARK_ALPHA_SCALE`]（= 官网 `.34/.55`）：深色底上同样的 α 会明显更亮。
//!
//! **强度上限是量出来的，不是拍的**：官网浅色左块中心 Δ≈29/255、右块 ≈21，而本仓浅色
//! `primary` / `tertiary` 与 `surface` 的对比度是 140 / 151（均值通道）⇒ 峰值 α 取
//! [`BLOB_A_ALPHA`] = 0.16（max-channel Δ≈26）、[`BLOB_B_ALPHA`] = 0.12（Δ≈21）；深色档再乘 0.62。
//! 两档都低于「峰值 Δ ≤ 28」的硬顶（深色最紧：26×0.62 ≈ 16）。
//!
//! ## 边界：以**可见内容区**为原点 + 四边羽化
//!
//! 色块层垫在最下面，导航轨与页头带是**不透明**的 `MaterialLayer::Canvas` 填充
//! （`shell/nav.rs` / `pages/frame.rs`），它们会把色块切出一条直边（M603 复审实测：x≈88 竖边、
//! y≈130 横边）。所以几何的 (0,0) 不取窗口左上角，而取**可见内容区**的原点
//! （[`origin`]：导航轨宽 × 页头带底），并在四条边各留 [`BLOB_FEATHER`] dp 的羽化带——
//! α 在边界上**恰为 0**、向内 [`BLOB_FEATHER`] dp 升到满值，于是「轨/页头」的直边上没有台阶。
//! 这是「整窗铺 + 边界羽化」而不是「只生成内容区那张小图」：布局不动（贴图仍铺满窗口、左上角对齐），
//! 少一处定位偏移就不会在缩放/分桶时错位。
//!
//! ⚠️ 色块层自己带一层画布底色（见 [`layer`]）：`shell::window_frame` 见到 `Some(background)`
//! 就不再铺根容器底色。**若将来根底色改到别的层/别的角色，这里要跟着换**（否则光斑之间会露窗口 surface）。
//!
//! ## 三条「不然就难看」的实现细节
//!
//! 1. **衰减用 smoothstep，不用线性**：线性衰减在边缘有一阶导数跳变，肉眼是一条淡淡的光晕边；
//!    `t²(3−2t)` 在两端导数都为 0，边缘是「化开」的。
//! 2. **叠 ±1 的抖动**：8 位 α 在深色主题（α 上限 × 0.62 ≈ 0.34）下只有 ~80 级，大片同值区域会
//!    出现色带。抖动来自**确定性哈希**（`dither`），同输入同输出——D30 要的「同一份代码出同一张图」
//!    不能被一个随机源破坏。
//! 3. **贴图只有 1/3 分辨率**（[`TEXTURE_DIVISOR`]）：它本来就是软的，降采样看不出来；换来的是
//!    1180×760 的窗口（分桶后 1216×768）只要 **405×256×4 ≈ 414 KB** 像素，而不是 3.6 MB。
//!
//! ## 缓存与开销
//!
//! 贴图只在「**配色指纹 × 视口分桶尺寸 × 右侧栏分桶 × 右边界**」变化时重生（[`TextureKey`]）：
//! 视口按 [`VIEWPORT_BUCKET`] 向上取整，拖窗口时只有跨过 64 dp 才重算一次；侧栏按
//! [`RAIL_BUCKET`]（32 dp）分桶，展开动画只重烤个位数张；配色指纹取的是 primary / tertiary 两个
//! **实际颜色**的位模式（自定义强调色、取色方案、深浅切换都会改它），不是主题名。
//! 缓存是**单槽**（[`Cache`]），语义与 `picture.rs` 的模糊缓存一致（`BLUR_CACHE`，同样只留一条）。
//!
//! ## 触发条件（三条全满才画）
//!
//! [`should_paint`]：`!bg_enabled && window_opacity == 1.0 && decor_blobs`。用户设了背景图或调了整窗
//! 透明度，色块就让位——两种「背景」叠在一起只会互相干扰。

use iced::widget::{container, image as image_widget, space};
use iced::{Color, ContentFit, Element, Length};

use unlucky_design::elevation::MaterialLayer;

use crate::pages::frame;
use crate::pages::Message;
use crate::theme::Ui;

use super::super::state::State;

// M603：缓存与贴图句柄这一块搬进 `blobs/cache.rs`（纯搬移），`blobs.rs` 贴 400 行硬线。
// `pub use` 保住 `blobs::{texture, Cache, TextureKey}` 三条既有路径。
mod cache;
pub use cache::{texture, Cache, TextureKey};
// M603 三轮：几何与 rail 分桶搬进 `blobs/geometry.rs`（纯搬移），`blobs.rs` 贴 400 行硬线。
mod geometry;
pub use geometry::{dp_size, layout, origin, Blob, Layout, RAIL_BUCKET};

/// 可见边界上的羽化带宽（dp）：α 在边界上为 0，向内这条带升到满值。
///
/// 24~28 是复审给的区间；取上限是因为贴图只有 1/3 分辨率——羽化带折算成 9.3 个贴图像素，
/// 放大到 dp 后相邻像素的台阶足够小（[`crate::pages::appearance::background::blobs`] 的
/// `the_blob_layer_has_no_step_at_the_panel_edges` 按 ≥3 倍内插算台阶）。
pub const BLOB_FEATHER: f32 = 28.0;

/// 视口分桶（dp）：拖窗口时每跨过它才重算一次贴图。
pub const VIEWPORT_BUCKET: f32 = 64.0;

/// 贴图降采样倍数：贴图边长 = 分桶后的视口 / 它（至少 1 px）。
pub const TEXTURE_DIVISOR: f32 = 3.0;

/// a 的直径 = 窗宽 × 它（官网 46vw）。
pub const BLOB_A_DIAMETER: f32 = 0.46;
/// a 的直径上限（官网 620px）。
pub const BLOB_A_MAX: f32 = 620.0;
/// b 的直径 = 窗宽 × 它（官网 38vw）。
pub const BLOB_B_DIAMETER: f32 = 0.38;
/// b 的直径上限（官网 520px）。
pub const BLOB_B_MAX: f32 = 520.0;

/// a 的位置：左边界 `-10% 窗宽`、上边界 `-18% 窗高`（负 = 越出窗口，官网 `-18% / -10%`）。
pub const BLOB_A_INSET: (f32, f32) = (-0.10, -0.18);
/// b 的位置：上边界 `4% 内容区高`、右边界**向内** `8%`（本项目的取舍；官网是 `right:-8%` 越出）。
pub const BLOB_B_INSET: (f32, f32) = (0.04, -0.08);
/// a 的径向中心在它自己盒子里的相对位置（官网 `circle at 35% 35%`）。
pub const BLOB_A_CENTER: (f32, f32) = (0.35, 0.35);

/// a 的 α 上限：浅色下 max-channel Δ≈26/255（官网左块 29 是上限，别超过它）。
///
/// 为什么不是官网的 `.55`：官网那 0.55 是和 `blur(70px)` 一起用的——糊把能量摊开成一大片低对比，
/// 我们没有 blur，同样的峰值会读成「一块实心污渍」。0.16 是「峰值 ≤ 28 + `|Δ|>12` 面积 ≤ 8%」
/// 两条量测约束下的取值（推导见模块文档「强度上限是量出来的」）。
pub const BLOB_A_ALPHA: f32 = 0.16;
/// b 的 α 上限：浅色下 Δ≈18/255（官网右块 21）。
pub const BLOB_B_ALPHA: f32 = 0.12;
/// 深色主题的整体系数（官网深色 `opacity:.34` ÷ 浅色 `.55`）。
pub const DARK_ALPHA_SCALE: f32 = 0.62;

/// 合成一张 RGBA8 贴图（透明底 + 两个色块按 source-over 叠）。
///
/// `colors` = `[primary, tertiary]`；`dark` = 是否乘 [`DARK_ALPHA_SCALE`]。
#[must_use]
pub fn compose(layout: &Layout, colors: [Color; 2], dark: bool) -> Vec<u8> {
    let mut pixels = vec![0_u8; layout.width as usize * layout.height as usize * 4];
    let scale = if dark { DARK_ALPHA_SCALE } else { 1.0 };

    for (index, blob) in layout.blobs.iter().enumerate() {
        let color = colors[index];
        let (r, g, b) = (
            to_byte(color.r * 255.0),
            to_byte(color.g * 255.0),
            to_byte(color.b * 255.0),
        );
        let limit = blob.radius * blob.radius;
        let x0 = (blob.center.0 - blob.radius).floor().max(0.0) as u32;
        let y0 = (blob.center.1 - blob.radius).floor().max(0.0) as u32;
        let x1 = ((blob.center.0 + blob.radius).ceil().max(0.0) as u32).min(layout.width);
        let y1 = ((blob.center.1 + blob.radius).ceil().max(0.0) as u32).min(layout.height);
        let peak = (blob.alpha * scale * 255.0).clamp(0.0, 255.0);

        for y in y0..y1 {
            let dy = y as f32 + 0.5 - blob.center.1;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - blob.center.0;
                let distance = dx * dx + dy * dy;
                if distance >= limit {
                    continue;
                }
                let inner = mask(layout, x, y);
                if inner <= 0.0 {
                    continue;
                }
                // smoothstep（两端导数为 0）：线性衰减在边缘会留一圈看得见的光晕。
                let t = 1.0 - (distance / limit).sqrt();
                let smooth = t * t * (3.0 - 2.0 * t);
                // 再平方一次：没有 blur 时全靠「峰值低 + 衰减快」把 |Δ|>12 的面积压进预算
                // （推导见模块文档「强度上限是量出来的」）。两端导数仍是 0，光晕边不会回来。
                let alpha = (peak * smooth * smooth + dither(x, y)) * inner;
                if alpha < 1.0 {
                    continue;
                }
                blend(&mut pixels, layout.width, x, y, (r, g, b), to_byte(alpha));
            }
        }
    }

    pixels
}

/// 可见区遮罩：在导轨/页头那四条边界上为 0，向内 [`BLOB_FEATHER`] dp 升到 1。
///
/// 只做「乘法」而不是另生一张贴图：几何已经在内容区坐标系里，乘完这一层，边界上就是**恰好 0**
/// ——轨与页头是覆盖层，它们下面的 α 本来也看不见，于是直边两侧的像素再也对不上台阶。
fn mask(layout: &Layout, x: u32, y: u32) -> f32 {
    let feather = BLOB_FEATHER / TEXTURE_DIVISOR;
    let x = x as f32 + 0.5;
    let y = y as f32 + 0.5;
    // 右边界 = **真实窗口**右缘 − 侧栏占用宽（`Layout.right` 已经是 dp；除 3 换到贴图像素）。
    let right = layout.right / TEXTURE_DIVISOR;
    ramp((x - layout.origin.0) / feather)
        * ramp((y - layout.origin.1) / feather)
        * ramp((right - x) / feather)
        * ramp((layout.height as f32 - y) / feather)
}

/// 0→1 的 smoothstep（超出区间钳位）。
fn ramp(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 确定性抖动：`-1 / 0 / +1`，只由像素坐标决定（同输入同输出；不用随机源）。
fn dither(x: u32, y: u32) -> f32 {
    let hash = x
        .wrapping_mul(0x9E37_79B9)
        .rotate_left(5)
        .wrapping_add(y.wrapping_mul(0x85EB_CA6B));
    let hash = hash ^ (hash >> 15);
    ((hash % 3) as f32) - 1.0
}

/// 一个像素的 source-over 合成（straight alpha）。
fn blend(pixels: &mut [u8], width: u32, x: u32, y: u32, color: (u8, u8, u8), alpha: u8) {
    let index = ((y as usize * width as usize) + x as usize) * 4;
    let source = u32::from(alpha);
    let destination = u32::from(pixels[index + 3]);
    let keep = destination * (255 - source) / 255;
    let out = source + keep;
    if out == 0 {
        return;
    }
    let (r, g, b) = color;
    for (offset, channel) in [(0, r), (1, g), (2, b)] {
        let old = u32::from(pixels[index + offset]) * keep;
        pixels[index + offset] = ((u32::from(channel) * source + old) / out) as u8;
    }
    pixels[index + 3] = out as u8;
}

fn to_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// 三条触发条件全满才画（见模块文档）。
#[must_use]
pub fn should_paint(state: &State) -> bool {
    !state.bg_enabled && state.window_opacity == 1.0 && state.decor_blobs
}

/// 背景层：色块本身 + 它自己那层画布底色（垫在色块下面）。
///
/// 为什么把画布底色一起画回来：`shell::window_frame` 一旦看见 `Some(background)` 就不再铺根容器
/// 底色（那是给背景图让路的既有决定）。色块层铺满整个窗口 ⇒ 它必须自己带底色，否则光斑之间的
/// 区域会露出窗口 surface（浅色主题上会是一块说不清的颜色）。
#[must_use]
pub fn layer(
    ui: &Ui,
    state: &State,
    viewport: (f32, f32),
    rail: f32,
) -> Option<Element<'static, Message>> {
    let (handle, _, _) = texture(ui, state, viewport, rail)?;
    let canvas = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style({
            let color = ui.layer(MaterialLayer::Canvas);
            move |_theme| frame::filled(color)
        });
    // 贴图是 1/[`TEXTURE_DIVISOR`] 分辨率（见模块文档第 3 条），所以**在这里放大回分桶后的 dp**：
    // 尺寸写 dp 而不是贴图 px，`Fill` 就是那次等比还原（两个方向同一个除数，不会变形）。
    let (width_dp, height_dp) = dp_size(viewport);
    let art = image_widget(handle)
        .content_fit(ContentFit::Fill)
        .width(Length::Fixed(width_dp))
        .height(Length::Fixed(height_dp));

    Some(
        iced::widget::stack![canvas, art]
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    )
}
