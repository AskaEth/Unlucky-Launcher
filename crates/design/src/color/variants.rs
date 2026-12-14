//! 配色变体（DES-2）：同一套 tone 表，换**调色板彩度档**。
//!
//! ## 本模块只做两个变体
//!
//! | 变体 | primary | secondary | tertiary | neutral | neutral-variant |
//! |---|---|---|---|---|---|
//! | [`SchemeVariant::TonalSpot`] | 36 | 16 | 24（色相 +60°） | 6 | 8 |
//! | [`SchemeVariant::Vibrant`] | 200 | 24 | 40（色相 +60°） | 10 | 12 |
//!
//! TonalSpot 档**直接委托** [`Palettes::from_seed`]（官方 neutral 6 / neutral-variant 8），
//! 所以 `from_variant(flavor, 种子, TonalSpot)` 与 `Scheme::from_seed(flavor, 种子)` **逐值相同**；
//! Vibrant 只换上面五个彩度数与两条派生色相（primary/secondary 同种子色相、tertiary +60°），
//! tone 表（[`super::scheme`] 的 49 行）、error 档（25° / 84）与角色顺序一行未动。
//!
//! 数值出处：`material-color-utilities` 的 `ColorSpec2021` 变体分支（Apache-2.0，见 `NOTICE`）。
//! 本 crate 只搬这两个分支；其余 `Expressive` / `Fidelity` / `Content` / `Monochrome` /
//! `Neutral` / `Rainbow` / `FruitSalad` / `CMF` 没有产品调用者，不做（登记见 [`super`]）。
//!
//! **口径边界**：`tests/official_baseline.rs` 只覆盖 TonalSpot（官方 Java 逐角色抄本）。
//! Vibrant 没有官方输出抄本，所以 `tests/variants.rs` 钉的是「同结构 + 可核差异」，
//! **不宣称** Vibrant 逐通道对齐官方——要升级到「逐值对齐」得先补一张官方期望值表。
//!
//! ## 同输入、同结构、可核的差异
//!
//! 两个变体吃**同一个种子**、产出**同一组六个调色板**、走**同一张 tone 表**，所以：
//!
//! - 角色的 tone（`L*`）不变——`tests/variants.rs` 对 primary/secondary/tertiary 逐角色断言
//!   `Hct::from_color(变体色).tone ≈ Scheme::tone_of(...)`；
//! - 色值因彩度档不同而不同——同一测试量出 Vibrant 的实测 CAM16 彩度**严格更大**。
//!
//! 这里刻意**不**接 UI：变体是纯函数入口，产品选哪一档由上层决定，本 crate 不猜。
//!
//! ## 与产品默认色的关系
//!
//! [`SchemeVariant::TonalSpot`] 用的是**官方**中性彩度 6；产品取色链的默认中性彩度是 12
//! （[`super::palettes::DEFAULT_NEUTRAL_CHROMA`]，有意偏离，见 [`super`] 的偏离登记）。
//! 两者不是同一条口径：变体入口对齐官方算法，产品外观走 `DesignTokens::brand` / 取色链。

use super::palettes::Palettes;
use super::scheme::{Scheme, SchemeFlavor};
use super::{Color, Hct, TonalPalette};

/// Vibrant 的 primary 彩度（官方常数，与种子彩度无关）。
const VIBRANT_PRIMARY_CHROMA: f64 = 200.0;
/// Vibrant 的 secondary 彩度。
const VIBRANT_SECONDARY_CHROMA: f64 = 24.0;
/// Vibrant 的 tertiary 彩度。
const VIBRANT_TERTIARY_CHROMA: f64 = 40.0;
/// Vibrant 的 neutral 彩度。
const VIBRANT_NEUTRAL_CHROMA: f64 = 10.0;
/// Vibrant 的 neutral-variant 彩度（官方是绝对值，不跟 neutral 联动）。
const VIBRANT_NEUTRAL_VARIANT_CHROMA: f64 = 12.0;
/// tertiary 相对种子的色相偏移（与 Tonal Spot 相同）。
const TERTIARY_HUE_SHIFT_DEG: f64 = 60.0;
/// error 的固定色相 / 彩度（与 Tonal Spot 相同）。
const ERROR_HUE_DEG: f64 = 25.0;
const ERROR_CHROMA: f64 = 84.0;

/// 配色变体（DES-2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SchemeVariant {
    /// Tonal Spot（M3 默认，Material Theme Builder 默认；即 [`Scheme::from_seed`] 的口径）。
    TonalSpot,
    /// Vibrant：primary 彩度 200，secondary / tertiary / 中性族相应提高。
    Vibrant,
}

impl SchemeVariant {
    /// 稳定字符串名（`tonal-spot` / `vibrant`），写配置与日志用。
    pub const fn name(self) -> &'static str {
        match self {
            SchemeVariant::TonalSpot => "tonal-spot",
            SchemeVariant::Vibrant => "vibrant",
        }
    }
}

impl Palettes {
    /// 按变体从种子派生六条调色板。
    ///
    /// 两个变体的**唯一**差别是彩度档（见模块文档表格）；色相派生、error 档与调色板结构相同。
    pub fn from_variant(seed: Color, variant: SchemeVariant) -> Self {
        match variant {
            SchemeVariant::TonalSpot => Self::from_seed(seed),
            SchemeVariant::Vibrant => {
                let hue = Hct::from_color(seed).hue;
                Self {
                    primary: TonalPalette::new(hue, VIBRANT_PRIMARY_CHROMA),
                    secondary: TonalPalette::new(hue, VIBRANT_SECONDARY_CHROMA),
                    tertiary: TonalPalette::new(
                        hue + TERTIARY_HUE_SHIFT_DEG,
                        VIBRANT_TERTIARY_CHROMA,
                    ),
                    neutral: TonalPalette::new(hue, VIBRANT_NEUTRAL_CHROMA),
                    neutral_variant: TonalPalette::new(hue, VIBRANT_NEUTRAL_VARIANT_CHROMA),
                    error: TonalPalette::new(ERROR_HUE_DEG, ERROR_CHROMA),
                }
            }
        }
    }
}

impl Scheme {
    /// 按变体派生完整方案（同输入、同结构；纯函数，不接 UI）。
    ///
    /// [`SchemeVariant::TonalSpot`] 与 [`Scheme::from_seed`] **逐值相同**；
    /// [`SchemeVariant::Vibrant`] 只改调色板彩度档，49 个角色的 tone 表与顺序不变。
    pub fn from_variant(flavor: SchemeFlavor, seed: Color, variant: SchemeVariant) -> Self {
        Self::from_palettes(&Palettes::from_variant(seed, variant), flavor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_names_are_stable() {
        assert_eq!(SchemeVariant::TonalSpot.name(), "tonal-spot");
        assert_eq!(SchemeVariant::Vibrant.name(), "vibrant");
    }

    #[test]
    fn tonal_spot_is_the_official_chroma_profile() {
        let palettes =
            Palettes::from_variant(Color::rgb(0x67, 0x50, 0xA4), SchemeVariant::TonalSpot);
        assert_eq!(palettes.primary.chroma(), 36.0);
        assert_eq!(palettes.secondary.chroma(), 16.0);
        assert_eq!(palettes.tertiary.chroma(), 24.0);
        assert_eq!(palettes.neutral.chroma(), 6.0);
        assert_eq!(palettes.neutral_variant.chroma(), 8.0);
    }

    #[test]
    fn vibrant_uses_the_vibrant_chroma_profile() {
        let palettes = Palettes::from_variant(Color::rgb(0x67, 0x50, 0xA4), SchemeVariant::Vibrant);
        assert_eq!(palettes.primary.chroma(), 200.0);
        assert_eq!(palettes.secondary.chroma(), 24.0);
        assert_eq!(palettes.tertiary.chroma(), 40.0);
        assert_eq!(palettes.neutral.chroma(), 10.0);
        assert_eq!(palettes.neutral_variant.chroma(), 12.0);
        assert_eq!(palettes.error.chroma(), 84.0);
    }
}
