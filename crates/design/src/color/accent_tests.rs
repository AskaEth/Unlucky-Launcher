//! 用户强调色 × 品牌色板（M610 / DES-01）：**只换强调族 26 个角色**，其余 23 个留在板上。
//!
//! 病根（旧口径）：产品路径 `DesignTokens::with_accent` → `Scheme::from_accent` 拿
//! [`Palettes::baseline`](super::palettes::Palettes::baseline) 当底色 ⇒ 设任意强调色，Silver 的窗口底
//! `#F9F9FA` 变成基线天蓝 `#F6FAFF`。旧文档（`palettes.rs` 的 `with_accent`）与 app-iced 的
//! `accent.rs` 用例都把这件事故意写成了「既定语义」——这里把真语义钉住：
//!
//! - **有品牌板**：中性 19 + error 4 逐值等于板；强调族 26 按强调色重解（[`Scheme::with_accent`]）。
//! - **没有品牌板**：`Scheme::from_accent` 保持旧口径（中性 = 基线），给 D38 取色链 / 色卡档用。
//!
//! 单独一个文件是因为 `scheme.rs` 贴着 400 行硬线，而这条判据要覆盖 49 个角色 × 2 块板。

use super::boards::BrandBoard;
use super::scheme::is_accent_role;
use super::{Color, Role, Scheme, SchemeFlavor};

/// 青绿：与两套板的图标紫、与基线天蓝都拉开距离（色相差足够大，强调族一定变）。
const TEAL: Color = Color::rgb(0x00, 0x6A, 0x5C);

/// 强调族恰好是三个强调槽位的 26 个角色；error / 中性一个都不许混进来。
///
/// 抓得住：有人把某个中性角色（例如 `outline`）的槽位改成 primary，或者把 error 槽位接进
/// 强调族——那样「换强调色不动底色」当场破。
#[test]
fn accent_family_is_exactly_the_three_accent_slots() {
    assert_eq!(Role::ALL.len(), 49);
    let accent = Role::ALL
        .iter()
        .filter(|role| is_accent_role(**role))
        .count();
    assert_eq!(
        accent, 26,
        "强调族必须是 26 个角色（10 primary + 8 secondary + 8 tertiary）"
    );
    assert_eq!(49 - accent, 23, "非强调族必须是 23 个（中性 19 + error 4）");

    for role in [
        Role::Primary,
        Role::InversePrimary,
        Role::SurfaceTint,
        Role::OnTertiaryFixed,
    ] {
        assert!(is_accent_role(role), "{} 属于强调族", role.name());
    }
    for role in [
        Role::Error,
        Role::OnError,
        Role::ErrorContainer,
        Role::OnErrorContainer,
        Role::Surface,
        Role::OnSurface,
        Role::SurfaceContainerHighest,
        Role::SurfaceVariant,
        Role::OnSurfaceVariant,
        Role::Outline,
        Role::OutlineVariant,
        Role::InverseSurface,
        Role::InverseOnSurface,
        Role::Shadow,
        Role::Scrim,
    ] {
        assert!(!is_accent_role(role), "{} 不是强调族", role.name());
    }
}

/// 设强调色后，**23 个非强调角色逐值等于当前品牌板**（不是基线）——M610 的核心判据。
///
/// 抓得住：把 `with_accent` 的非强调分支改回 `Palettes::baseline()`（变异测试就是这个），
/// 两块板各 23 条断言里至少 surface 那条当场红。
#[test]
fn accent_override_keeps_all_23_non_accent_roles_on_the_board() {
    for board in BrandBoard::ALL {
        let base = board.scheme();
        let custom = base.with_accent(TEAL);
        assert_eq!(custom.flavor(), board.flavor(), "强调色不改深浅");
        let mut kept = 0;
        for role in Role::ALL {
            if is_accent_role(role) {
                continue;
            }
            assert_eq!(
                custom.get(role),
                base.get(role),
                "{} 的 {} 被强调色改了：应留在板上（{}）",
                board.name(),
                role.name(),
                base.get(role).to_hex()
            );
            kept += 1;
        }
        assert_eq!(kept, 23, "{} 的非强调角色数不是 23", board.name());
    }
}

/// 强调族的色值与「无板回落」的 `Scheme::from_accent` 逐个相同：只换了非强调族的来源，
/// 强调调色板的推导一行没动（官方 `from_seed` 的对账仍是 `tests/official_accent.rs` 那张）。
#[test]
fn accent_family_matches_the_fallback_derivation() {
    for board in BrandBoard::ALL {
        let base = board.scheme();
        let custom = base.with_accent(TEAL);
        let fallback = Scheme::from_accent(board.flavor(), TEAL);
        for role in Role::ALL {
            if is_accent_role(role) {
                assert_eq!(
                    custom.get(role),
                    fallback.get(role),
                    "{} 的 {} 与 from_accent 的强调族不一致",
                    board.name(),
                    role.name()
                );
            }
        }
        // 强调色确实生效（否则上面全是自证）。
        for role in [Role::Primary, Role::Secondary, Role::Tertiary] {
            assert_ne!(
                custom.get(role),
                base.get(role),
                "{} 的 {} 没跟强调色变",
                board.name(),
                role.name()
            );
        }
    }
}

/// M610 的实测坐标：两套板的窗口底在设强调色后逐值不变。
///
/// 反证同时钉住旧路径的坏结果：`Scheme::from_accent` 的浅色 `surface` 是基线天蓝 `#F6FAFF`，
/// 与 Silver 的 `#F9F9FA` 不同——「两条路等价」为假，所以产品路径必须走板。
#[test]
fn board_surfaces_survive_the_accent() {
    let silver = BrandBoard::Silver.scheme().with_accent(TEAL);
    let ink = BrandBoard::Ink.scheme().with_accent(TEAL);
    assert_eq!(silver.get(Role::Surface), Color::rgb(0xF9, 0xF9, 0xFA));
    assert_eq!(ink.get(Role::Surface), Color::rgb(0x0F, 0x15, 0x0F));
    assert_eq!(
        BrandBoard::Silver.get(Role::Surface),
        Color::rgb(0xF9, 0xF9, 0xFA)
    );
    let fallback = Scheme::from_accent(SchemeFlavor::Light, TEAL);
    assert_ne!(
        fallback.get(Role::Surface),
        Color::rgb(0xF9, 0xF9, 0xFA),
        "旧口径的 surface 若也等于 #F9F9FA，这条反证就失效了（基线常量换了？）"
    );
}

/// 无品牌板的回落口径原样保留：`Scheme::baseline(..).with_accent(..)` 与 `from_accent` 逐值相等。
///
/// 这条保护的是本 mission **不该动**的东西——D38 取色链、色卡档与 `tests/official_accent.rs`
/// 的对账都建立在 `from_accent` 的表面色 = 基线之上。
#[test]
fn without_a_board_the_baseline_fallback_is_unchanged() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        assert_eq!(
            Scheme::baseline(flavor).with_accent(TEAL),
            Scheme::from_accent(flavor, TEAL),
            "{flavor:?}: 无板回落口径被改动了"
        );
    }
}
