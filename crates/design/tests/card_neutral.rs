//! D43：内置色卡的**固定中性色相**——切卡只换强调色，窗口底色的冷暖不跟着换。
//!
//! ## 这条测试要钉住的五件事
//!
//! 1. **天蓝卡（出厂默认）逐值不变**：固定的中性色相等于天蓝档的中性色相，所以天蓝卡必须与
//!    [`Scheme::baseline`] 的 49 个角色**逐个相等**（M70 定案的不动点，p1 级硬约束）。
//! 2. **八张卡的表面色完全相同**：`surface` 的 CAM16 色相一致（±1°）、实测彩度落在窄带内
//!    （±1.5），且改前那条「9 倍差」被同时量出来当反证（见 `the_old_per_card_tinting...`）。
//! 3. **动态路径不许被顺手改成固定中性**：这条必须走 **`resolve_source` 公开入口**测——
//!    `Card::scheme` 那一层根本没有「取色」这回事，测它等于测空气（复审 r1 p1-1 就是这个：
//!    把 `resolve::try_level` 的取色分支改成固定中性，8 条测试全绿）。见
//!    `resolved_image_scheme_keeps_tinting_from_the_seed`。
//! 4. **WCAG 不因换中性色相而掉档**：8 张卡 × 浅/深两套 × 26 对文字/图标对全部 ≥ 4.5:1。
//! 5. 想让「八卡同底色」的带宽松掉，`the_old_per_card_tinting...` 会红（它量的是改前路径）。
//!
//! ## 为什么容差是这个带宽（不是随手取整）
//!
//! - **色相 ±1°**：八张卡现在共用一个中性调色板，`surface` 是**同一个 hex**，跨卡差实测 0.00°。
//!   容差留 1° 是为了挡住「将来某张卡偷偷换回 TonalSpot」——那种回退的最小偏离是 **43°**
//!   （dusk 280.31° vs 236.86°），1° 的带宽足以把 0 与 43° 分开，同时不误报 8 bit 量化。
//! - **彩度 ±1.5（CAM16，单位与请求值 12 同刻度）**：tone 98 的 8 bit 量化会把「请求 12」
//!   读回成 6.41（浅）/11.70（深），这层压缩是**同一个 hex 的常数偏移**，跨卡比较时抵消；
//!   真正的危险是暖相回退——rose 1.29、amber 1.89，比基线低 4.5~5.1，远超 1.5 的带宽；
//!   紫相（lavender 5.87）只低 0.54，靠上面的色相断言抓（298° 偏 61°）。带宽取 1.5 = 请求
//!   彩度的 1/8，比「改前最小的一张卡偏离基线」还小，所以「9 倍差回来了」一定红。
//!
//! 改前/改后的 `surface` 实测表在子模块 [`dump`]（那里同时是验收图的数据源）。

// 子模块放在 `tests/card_neutral/` 目录里（cargo 只把 `tests/*.rs` 顶层文件当一个 target，
// 目录里的文件不会被当成独立 target；crate 根的子模块默认在 `tests/` 下找，所以显式 `#[path]`）。
#[path = "card_neutral/accent.rs"]
mod accent;
#[path = "card_neutral/common.rs"]
mod common;
#[path = "card_neutral/dump.rs"]
mod dump;
#[path = "card_neutral/image.rs"]
mod image;
#[path = "card_neutral/neutral_hue.rs"]
mod neutral_hue;

use common::{flavors, hue_gap};
use unlucky_design::color::{Hct, Role, Scheme, SchemeFlavor, NEUTRAL_HUE_DEG};
use unlucky_design::palette::{resolve_source, CardKey, ImageInput, Level, DEFAULT_CARD};

/// 天蓝卡就是产品默认色：固定的中性色相**沿用**它，所以 49 个角色必须一位不差。
///
/// 这条是 M88 的 p1 级硬约束。它红了只说明一件事：把「沿用天蓝的中性」实现成了「另选一个中性」。
#[test]
fn sky_card_is_bit_identical_to_the_product_baseline() {
    for flavor in flavors() {
        let baseline = Scheme::baseline(flavor);
        let sky = DEFAULT_CARD.scheme(flavor);
        for (role, got) in sky.iter() {
            assert_eq!(
                got,
                baseline.get(role),
                "天蓝卡（出厂默认）的 {} / {} 变了：{} → {}",
                role.name(),
                flavor.name(),
                baseline.get(role).to_hex(),
                got.to_hex()
            );
        }
    }
}

/// **接线的**守护测试（复审 r1 p1-1）：走产品公开入口 [`resolve_source`]，不是 `Card::scheme`。
///
/// 上一版只有生成器层那条用例：实测把 `palette::resolve::try_level` 的取色分支改成固定中性
/// 时**8 条测试全绿**，而同一张 `#B23A48` 图的 `surface` 已从 `#FFF8F7`（暖白，跟着图走）
/// 退化成 `#F6FAFF`（色卡冷白）。断言测 A 层、接线在 B 层——这条把整条链跑通。
#[test]
fn resolved_image_scheme_keeps_tinting_from_the_seed() {
    // 4×4 纯 `#B23A48`：种子色相 15.5°（底色 8 bit 量化后读回 22.09°），离 239.51° 很远。
    let pixels = [0xB2u8, 0x3A, 0x48, 0xFF].repeat(16);
    let flavor = SchemeFlavor::Light;
    let mut resolved: Vec<(CardKey, Scheme)> = Vec::new();
    for key in [CardKey::Sky, CardKey::Teal] {
        let (scheme, provenance) = resolve_source(
            Some(ImageInput::pixels(&pixels, 4, 4)),
            None,
            Some(key),
            flavor,
        );
        assert_eq!(
            provenance.level,
            Level::BackgroundImage,
            "{key:?}：背景图这一级没被用上（回落链本身变了）"
        );
        resolved.push((key, scheme));
    }

    let surface = resolved[0].1.get(Role::Surface);
    // ① 底色在按图染色：必须是暖白，而不是色卡那条冷调中性。这一格就是「变异检测器」。
    assert_eq!(
        surface.to_hex(),
        "#FFF8F7",
        "取色方案的 surface 被拉回了色卡中性色相"
    );
    let surface_hue = Hct::from_color(surface).hue;
    assert!(
        hue_gap(surface_hue, 22.0) < 5.0,
        "surface 色相 {surface_hue:.2}° 没跟着图走"
    );
    assert!(
        hue_gap(surface_hue, NEUTRAL_HUE_DEG) > 100.0,
        "surface 色相 {surface_hue:.2}° 贴到了色卡固定的 {NEUTRAL_HUE_DEG:.2}°"
    );
    // ② 两张卡下强调色与底色都相同：底色只由图像决定，色卡只贡献中性彩度。
    assert_eq!(
        (resolved[0].1.get(Role::Primary), surface),
        (
            resolved[1].1.get(Role::Primary),
            resolved[1].1.get(Role::Surface)
        ),
        "同一张图在两张卡下的主色与底色都该相同（八张卡的中性彩度都是 12）"
    );
    // ③ 与色卡路径明确不同：否则「取色」就等于「色卡 + 换强调色」。
    assert_ne!(
        surface,
        DEFAULT_CARD.scheme(flavor).get(Role::Surface),
        "取色方案的 surface 与天蓝卡的相同——取色路径退化成色卡路径了"
    );
}
