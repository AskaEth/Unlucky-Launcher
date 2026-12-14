//! 对比度三档（DES-1）：在 [`Scheme`] 的 tone 表上做**可测量**的偏移。
//!
//! ## 为什么不是官方 `ContrastCurve`
//!
//! 官方 ColorSpec2021 的对比度是一张 `ContrastCurve`：每个角色四档 tone（low / normal /
//! medium / high），按 `contrastLevel` 在 `-1..=1` 上插值。本 crate 的 tone 表是**静态 49 行**
//! （[`super::scheme`] 的 `TONE_TABLE`），官方那 49 × 4 个数值没有逐角色抄本可对账；硬搬一半
//! 只会得到「看起来像 M3」的第二套真源。所以这里是**有意偏离**，登记口径与 M3 的差别：
//!
//! - 只有三个**离散**档（[`ContrastLevel::Standard`] / `Medium` / `High`），不做 `-1..1` 插值；
//! - 每档的偏移是**固定 tone 步长**（`TONE_STEP`），方向由角色在 tone 表里的语义决定
//!   （前景远离背景 / 填色容器远离其上文字），不是官方的逐角色曲线；
//! - [`ContrastLevel::Standard`] 是**恒等**映射：色值与 M659 之前逐值相同（`with_contrast`
//!   直接返回 `self`），因此既有对齐测试不受影响。
//!
//! 偏离的理由不是「官方太麻烦」，而是**判据底线**：设计的对比度必须可测量。下面这张表就是
//! `tests/contrast_levels.rs` 钉住的 WCAG 比值（标准 sRGB、WCAG 2.x 相对亮度公式），
//! 每档一组上下界；「看着深一点」不算实现。
//!
//! ## WCAG 对比度数值表（实测，`tests/contrast_levels.rs` 逐档钉上下界）
//!
//! 三组前景-背景对：
//!
//! | 名称 | 前景 | 背景 | 说明 |
//! |---|---|---|---|
//! | 正文 | [`Role::OnSurface`] | [`Role::Surface`] | 窗口底上的主体文字（AA 正文 4.5:1） |
//! | 次要 | [`Role::OnSurfaceVariant`] | [`Role::Surface`] | 次级文字/字段标签 |
//! | 禁用 | [`super::state::disabled_content`] 38% | [`super::state::disabled_container`] 10% | M3 禁用态 alpha 叠加，刻意低于 AA |
//!
//! | 档 | 模式 | 正文 | 次要 | 禁用 |
//! |---|---|---|---|---|
//! | Standard | light | 16.34:1 | 8.98:1 | 2.27:1 |
//! | Standard | dark | 14.32:1 | 10.83:1 | 2.93:1 |
//! | Medium | light | 18.45:1 | 10.99:1 | 2.42:1 |
//! | Medium | dark | 16.73:1 | 12.85:1 | 3.17:1 |
//! | High | light | 20.04:1 | 13.28:1 | 2.60:1 |
//! | High | dark | 18.49:1 | 15.10:1 | 3.37:1 |
//!
//! 口径：`Scheme::baseline`（出厂取色链锚点），`disabled_*` 走 [`super::state`] 的现行 alpha。
//! 表里的数由测试实测并**双向**钉住（下界防「没生效」、上界防「过度偏移」）；改 tone 步长或方向
//! 会先红在这张表上，再红在 26 组文字对的门禁上。
//!
//! ## 顺序约定
//!
//! `with_contrast` 是**最后一道**：它按当前色值重解 tone，不记录档位。先 `with_accent` 再
//! `with_contrast` 才能让强调族也吃到偏移；反过来（先对比度后强调色）强调族会被
//! [`Scheme::with_accent`] 按标准 tone 表重算，对比度档位对它们失效。

use super::roles::Role;
use super::scheme::{Scheme, SchemeFlavor};
use super::{Color, Hct, TonalPalette};

/// 每一档的 tone 步长（tone 单位；tone 差 50 对应约 4.5:1，所以 6 是「一个可测量的台阶」）。
const TONE_STEP: f64 = 6.0;

/// 对比度档位（DES-1 的三档）。
///
/// 三档都是**纯函数输入**：同一个 `Scheme` + 同一个档位必然得到同一套色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContrastLevel {
    /// 现行 tone 表（等价官方 `contrastLevel = 0`；与 M659 之前逐值相同）。
    Standard,
    /// 在标准表上偏移一个 `TONE_STEP`。
    Medium,
    /// 在标准表上偏移两个 `TONE_STEP`。
    High,
}

impl ContrastLevel {
    /// 稳定字符串名（`standard` / `medium` / `high`），写配置与日志用。
    pub const fn name(self) -> &'static str {
        match self {
            ContrastLevel::Standard => "standard",
            ContrastLevel::Medium => "medium",
            ContrastLevel::High => "high",
        }
    }

    /// 偏移步数（`Standard` 0 / `Medium` 1 / `High` 2）。
    pub const fn steps(self) -> u8 {
        match self {
            ContrastLevel::Standard => 0,
            ContrastLevel::Medium => 1,
            ContrastLevel::High => 2,
        }
    }
}

/// 提高对比度时该角色的 tone 移动方向：`-1` 变暗、`+1` 变亮、`0` 不动。
///
/// 方向按「前景远离背景」取：
///
/// - **浅色**：文字与填色容器变暗（`on-*` 已是 tone 100 的情况靠容器变暗拉开）；
/// - **深色**：文字与填色容器变亮；
/// - **固定角色**（`*-fixed*`）、阴影/遮罩、描边与表面层不动：它们要么跨模式同值，要么不参与
///   文字对比度门禁。
const fn tone_direction(role: Role, flavor: SchemeFlavor) -> i8 {
    match flavor {
        SchemeFlavor::Light => match role {
            Role::Primary
            | Role::Secondary
            | Role::Tertiary
            | Role::Error
            | Role::OnPrimaryContainer
            | Role::OnSecondaryContainer
            | Role::OnTertiaryContainer
            | Role::OnErrorContainer
            | Role::OnSurface
            | Role::OnBackground
            | Role::OnSurfaceVariant
            | Role::InverseSurface => -1,
            _ => 0,
        },
        SchemeFlavor::Dark => match role {
            Role::Primary
            | Role::Secondary
            | Role::Tertiary
            | Role::Error
            | Role::OnPrimaryContainer
            | Role::OnSecondaryContainer
            | Role::OnTertiaryContainer
            | Role::OnErrorContainer
            | Role::OnSurface
            | Role::OnBackground
            | Role::OnSurfaceVariant
            | Role::InverseSurface => 1,
            _ => 0,
        },
    }
}

impl Scheme {
    /// 返回该方案的指定对比度档位（DES-1）。
    ///
    /// - [`ContrastLevel::Standard`]：`self` 原样返回，**逐值不差**（不能为了「高档更好看」把
    ///   标准档降级）；
    /// - `Medium` / `High`：只移动 `tone_direction` 判定参与的角色，目标 tone =
    ///   标准 tone ± `TONE_STEP` × 步数（夹在 `0..=100`），再按该色当前的 HCT 色相/彩度重解
    ///   成 8 bit 色值。所以「tone 表偏移」不是改表本身，而是产出一套新的 [`Scheme`]。
    ///
    /// 偏移只提高对比度：26 组文字/图标对的比值逐档**不减**，Medium/High 对正文与次要两对
    /// **严格增加**。数值表见模块文档，`tests/contrast_levels.rs` 双向钉住。
    /// 目标 tone 从**标准表**计算，重复套用同一档不会逐次累积（不会越套越高）。
    pub fn with_contrast(self, level: ContrastLevel) -> Self {
        let steps = f64::from(level.steps());
        if steps == 0.0 {
            return self;
        }
        let flavor = self.flavor();
        let colors = std::array::from_fn(|i| {
            let role = Role::ALL[i];
            let delta = f64::from(tone_direction(role, flavor)) * TONE_STEP * steps;
            if delta == 0.0 {
                return self.get(role);
            }
            let target = (Scheme::tone_of(role, flavor) + delta).clamp(0.0, 100.0);
            recolor(self.get(role), target)
        });
        Self::from_colors(flavor, colors)
    }
}

/// 保持色相/彩度，把色值重解到目标 tone。
fn recolor(color: Color, tone: f64) -> Color {
    let hct = Hct::from_color(color);
    TonalPalette::new(hct.hue, hct.chroma).tone(tone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_steps_are_zero_one_two() {
        assert_eq!(ContrastLevel::Standard.steps(), 0);
        assert_eq!(ContrastLevel::Medium.steps(), 1);
        assert_eq!(ContrastLevel::High.steps(), 2);
        assert_eq!(ContrastLevel::Standard.name(), "standard");
        assert_eq!(ContrastLevel::Medium.name(), "medium");
        assert_eq!(ContrastLevel::High.name(), "high");
    }

    #[test]
    fn offset_roles_move_in_the_right_direction() {
        // 浅色收暗、深色提亮；不参与的角色一眼看得出是 0。
        assert_eq!(tone_direction(Role::OnSurface, SchemeFlavor::Light), -1);
        assert_eq!(tone_direction(Role::OnSurface, SchemeFlavor::Dark), 1);
        assert_eq!(tone_direction(Role::Primary, SchemeFlavor::Light), -1);
        assert_eq!(tone_direction(Role::Primary, SchemeFlavor::Dark), 1);
        assert_eq!(tone_direction(Role::Outline, SchemeFlavor::Light), 0);
        assert_eq!(tone_direction(Role::PrimaryFixed, SchemeFlavor::Dark), 0);
    }
}
