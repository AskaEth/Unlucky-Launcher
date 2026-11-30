//! `edges` 的采样工具：dp 坐标 → 双线性取样贴图 → 合成到画布/覆盖层上，以及三条边界上的台阶扫描。
//!
//! 从 `edges.rs` 纯搬移（那边加完侧栏两条判据之后撞 400 行硬线）。口径不变。

use super::super::state;
use crate::pages::appearance::background::blobs;

use iced::widget::image;

/// 一屏的三条覆盖层（dp）。`rail` 同时用来算「侧栏真的在那儿」，与贴图自己的 inset 分开传。
pub(super) struct Covers {
    /// 导航轨宽（左边界）。
    pub nav: f32,
    /// 页头带下缘（上边界）。
    pub header: f32,
    /// 右侧栏宽（右边界 inset）。
    pub rail: f32,
}

pub(super) fn viewport() -> (f32, f32) {
    (1180.0, 760.0)
}

/// 取一张**真**贴图（走 `blobs::texture` 的完整路径 + 缓存），抽出 RGBA 像素。
pub(super) fn texture_of(ui: &crate::theme::Ui, viewport: (f32, f32), rail: f32) -> Vec<u8> {
    let state = state();
    let (handle, _, _) = blobs::texture(ui, &state, viewport, rail).expect("贴图");
    match handle {
        image::Handle::Rgba { pixels, .. } => pixels.to_vec(),
        other => panic!("应该是 CPU 生成的 RGBA 句柄，实际 {other:?}"),
    }
}

pub(super) fn texture_alpha(texture: &[u8], geometry: &blobs::Layout, x: u32, y: u32) -> u8 {
    texture[((y * geometry.width + x) * 4 + 3) as usize]
}

/// `x ∈ [from, from + width)` 这条带里有没有非零 α。
pub(super) fn has_alpha_within(
    texture: &[u8],
    geometry: &blobs::Layout,
    from: f32,
    width: f32,
) -> bool {
    let first = (from / blobs::TEXTURE_DIVISOR).max(0.0) as u32;
    let last = ((from + width) / blobs::TEXTURE_DIVISOR) as u32;
    (first..=last.min(geometry.width.saturating_sub(1)))
        .any(|column| (0..geometry.height).any(|y| texture_alpha(texture, geometry, column, y) > 0))
}

pub(super) fn worst_step(
    texture: &[u8],
    geometry: &blobs::Layout,
    canvas: iced::Color,
    covers: &Covers,
    viewport: (f32, f32),
) -> (f32, (f32, f32)) {
    let mut worst = 0.0_f32;
    let mut at = (0.0_f32, 0.0_f32);
    let mut bump = |step: f32, x: f32, y: f32| {
        if step > worst {
            worst = step;
            at = (x, y);
        }
    };
    let (nav, nav_at) = worst_vertical(texture, geometry, canvas, covers, viewport, covers.nav);
    bump(nav, nav_at.0, nav_at.1);
    let (header, header_at) =
        worst_horizontal(texture, geometry, canvas, covers, viewport, covers.header);
    bump(header, header_at.0, header_at.1);
    if covers.rail > 0.0 {
        let (rail, rail_at) = worst_vertical(
            texture,
            geometry,
            canvas,
            covers,
            viewport,
            viewport.0 - covers.rail,
        );
        bump(rail, rail_at.0, rail_at.1);
    }
    (worst, at)
}

pub(super) fn worst_vertical(
    texture: &[u8],
    geometry: &blobs::Layout,
    canvas: iced::Color,
    covers: &Covers,
    viewport: (f32, f32),
    edge: f32,
) -> (f32, (f32, f32)) {
    let mut worst = 0.0_f32;
    let mut at = (0.0_f32, 0.0_f32);
    let mut y = covers.header + 4.0;
    while y < viewport.1 - 4.0 {
        let mut x = edge - 6.0;
        while x <= edge + 6.0 {
            let here = composited(texture, geometry, canvas, covers, viewport, x, y);
            let left = composited(texture, geometry, canvas, covers, viewport, x - 1.0, y);
            let step = channel_gap(here, left);
            if step > worst {
                worst = step;
                at = (x, y);
            }
            x += 1.0;
        }
        y += 3.0;
    }
    (worst, at)
}

fn worst_horizontal(
    texture: &[u8],
    geometry: &blobs::Layout,
    canvas: iced::Color,
    covers: &Covers,
    viewport: (f32, f32),
    edge: f32,
) -> (f32, (f32, f32)) {
    let mut worst = 0.0_f32;
    let mut at = (0.0_f32, 0.0_f32);
    let mut x = covers.nav + 4.0;
    while x < viewport.0 - 4.0 {
        let mut y = edge - 6.0;
        while y <= edge + 6.0 {
            let here = composited(texture, geometry, canvas, covers, viewport, x, y);
            let above = composited(texture, geometry, canvas, covers, viewport, x, y - 1.0);
            let step = channel_gap(here, above);
            if step > worst {
                worst = step;
                at = (x, y);
            }
            y += 1.0;
        }
        x += 7.0;
    }
    (worst, at)
}

/// dp 坐标 → 双线性取样贴图 → 合成到画布上；落在覆盖层下面的像素直接返回画布色。
fn composited(
    texture: &[u8],
    geometry: &blobs::Layout,
    canvas: iced::Color,
    covers: &Covers,
    viewport: (f32, f32),
    x_dp: f32,
    y_dp: f32,
) -> [f32; 3] {
    let base = [canvas.r * 255.0, canvas.g * 255.0, canvas.b * 255.0];
    if x_dp < covers.nav || y_dp < covers.header || x_dp >= viewport.0 - covers.rail {
        return base;
    }
    let texel = sample_bilinear(
        texture,
        geometry.width,
        geometry.height,
        x_dp / blobs::TEXTURE_DIVISOR - 0.5,
        y_dp / blobs::TEXTURE_DIVISOR - 0.5,
    );
    let alpha = texel[3] / 255.0;
    [
        base[0] * (1.0 - alpha) + texel[0] * alpha,
        base[1] * (1.0 - alpha) + texel[1] * alpha,
        base[2] * (1.0 - alpha) + texel[2] * alpha,
    ]
}

fn sample_bilinear(texture: &[u8], width: u32, height: u32, x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, width as f32 - 1.0);
    let y = y.clamp(0.0, height as f32 - 1.0);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let mut out = [0.0_f32; 4];
    for (index, item) in out.iter_mut().enumerate() {
        let at =
            |xx: u32, yy: u32| f32::from(texture[((yy * width + xx) * 4 + index as u32) as usize]);
        let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        *item = top * (1.0 - fy) + bottom * fy;
    }
    out
}

fn channel_gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}
