//! DES-1：对比度三档的**可测量**判据。
//!
//! 这里的数不是「看着更深」——全部是 WCAG 2.x 对比度比值（`Color::contrast_ratio`）。
//! 三组前景-背景对：
//!
//! - 正文：[`Role::OnSurface`] 对 [`Role::Surface`]；
//! - 次要：[`Role::OnSurfaceVariant`] 对 [`Role::Surface`]；
//! - 禁用：`state::disabled_content`（38% alpha）对 `state::disabled_container`（10% alpha）。
//!
//! 每档一组**上下界**：下界防「档位没生效」，上界防「为了高档好看而过度偏移」。
//! 另外三条结构性约束：
//!
//! 1. `Standard` 与旧 `Scheme` 逐值相同（不能把标准档降级）；
//! 2. 26 组文字/图标对在三档下都 ≥ 4.5:1（提高对比度不能反过来把别处压坏）；
//! 3. 对比度随档位**单调不减**，正文/次要**严格增加**。

use unlucky_design::color::state::{disabled_container, disabled_content};
use unlucky_design::color::{Color, ContrastLevel, Role, Scheme, SchemeFlavor};

/// WCAG AA 正文阈值。
const AA_TEXT: f32 = 4.5;

/// 文字/图标对（前景, 承载色），与 `tests/contrast_aa.rs` 同一张表。
const TEXT_PAIRS: [(Role, Role); 26] = [
    (Role::OnPrimary, Role::Primary),
    (Role::OnPrimaryContainer, Role::PrimaryContainer),
    (Role::OnSecondary, Role::Secondary),
    (Role::OnSecondaryContainer, Role::SecondaryContainer),
    (Role::OnTertiary, Role::Tertiary),
    (Role::OnTertiaryContainer, Role::TertiaryContainer),
    (Role::OnError, Role::Error),
    (Role::OnErrorContainer, Role::ErrorContainer),
    (Role::OnSurface, Role::Surface),
    (Role::OnSurfaceVariant, Role::SurfaceVariant),
    (Role::OnBackground, Role::Background),
    (Role::InverseOnSurface, Role::InverseSurface),
    (Role::InversePrimary, Role::InverseSurface),
    (Role::OnPrimaryFixed, Role::PrimaryFixed),
    (Role::OnPrimaryFixedVariant, Role::PrimaryFixedDim),
    (Role::OnSecondaryFixed, Role::SecondaryFixed),
    (Role::OnSecondaryFixedVariant, Role::SecondaryFixedDim),
    (Role::OnTertiaryFixed, Role::TertiaryFixed),
    (Role::OnTertiaryFixedVariant, Role::TertiaryFixedDim),
    (Role::OnSurface, Role::SurfaceContainerLowest),
    (Role::OnSurface, Role::SurfaceContainerLow),
    (Role::OnSurface, Role::SurfaceContainer),
    (Role::OnSurface, Role::SurfaceContainerHigh),
    (Role::OnSurface, Role::SurfaceContainerHighest),
    (Role::OnSurfaceVariant, Role::SurfaceContainerHighest),
    (Role::OnSurfaceVariant, Role::SurfaceContainerLow),
];

/// 一档 × 一个模式的实测带宽（下界, 上界）。
struct Case {
    flavor: SchemeFlavor,
    level: ContrastLevel,
    body: (f32, f32),
    secondary: (f32, f32),
    disabled: (f32, f32),
}

/// 由 `Scheme::baseline` 实测；`tests/color/contrast.rs` 的模块文档抄的就是这张表。
const CASES: [Case; 6] = [
    Case {
        flavor: SchemeFlavor::Light,
        level: ContrastLevel::Standard,
        body: (16.24, 16.44),
        secondary: (8.88, 9.08),
        disabled: (2.17, 2.37),
    },
    Case {
        flavor: SchemeFlavor::Light,
        level: ContrastLevel::Medium,
        body: (18.35, 18.55),
        secondary: (10.89, 11.09),
        disabled: (2.32, 2.52),
    },
    Case {
        flavor: SchemeFlavor::Light,
        level: ContrastLevel::High,
        body: (19.94, 20.14),
        secondary: (13.18, 13.38),
        disabled: (2.50, 2.70),
    },
    Case {
        flavor: SchemeFlavor::Dark,
        level: ContrastLevel::Standard,
        body: (14.22, 14.42),
        secondary: (10.73, 10.93),
        disabled: (2.83, 3.03),
    },
    Case {
        flavor: SchemeFlavor::Dark,
        level: ContrastLevel::Medium,
        body: (16.63, 16.83),
        secondary: (12.75, 12.95),
        disabled: (3.07, 3.27),
    },
    Case {
        flavor: SchemeFlavor::Dark,
        level: ContrastLevel::High,
        body: (18.39, 18.59),
        secondary: (15.00, 15.20),
        disabled: (3.27, 3.47),
    },
];

fn disabled_ratio(scheme: &Scheme) -> f32 {
    let container = disabled_container(scheme);
    disabled_content(scheme, container).contrast_ratio(container)
}

fn assert_between(label: &str, got: f32, bounds: (f32, f32)) {
    assert!(
        got >= bounds.0 && got <= bounds.1,
        "{label} = {got:.4}，不在实测带宽 {:.2}..={:.2} 内（下界防没生效，上界防过度偏移）",
        bounds.0,
        bounds.1
    );
}

#[test]
fn each_level_has_a_measured_wcag_band() {
    for case in CASES {
        let scheme = Scheme::baseline(case.flavor).with_contrast(case.level);
        let label = format!("{:?}/{:?}", case.flavor, case.level);
        assert_between(
            &format!("{label} 正文"),
            scheme.contrast(Role::OnSurface, Role::Surface),
            case.body,
        );
        assert_between(
            &format!("{label} 次要"),
            scheme.contrast(Role::OnSurfaceVariant, Role::Surface),
            case.secondary,
        );
        assert_between(
            &format!("{label} 禁用"),
            disabled_ratio(&scheme),
            case.disabled,
        );
    }
}

#[test]
fn standard_is_bit_identical_to_the_existing_scheme() {
    // 低档不能低于现有值：Standard 必须是恒等映射（逐角色 hex 相同，不只是「差不多」）。
    for seed in [
        Color::from_hex("#6750A4").unwrap(),
        Color::from_hex("#3C8DBC").unwrap(),
        Color::from_hex("#E8710A").unwrap(),
    ] {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let base = Scheme::from_seed(flavor, seed);
            let same = base.with_contrast(ContrastLevel::Standard);
            for (role, color) in base.iter() {
                assert_eq!(
                    same.get(role),
                    color,
                    "Standard 档动了 {} / {} / {}",
                    seed.to_hex(),
                    flavor.name(),
                    role.name()
                );
            }
        }
    }
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        assert_eq!(
            Scheme::baseline(flavor).with_contrast(ContrastLevel::Standard),
            Scheme::baseline(flavor)
        );
    }
}

#[test]
fn every_text_pair_stays_above_aa_at_every_level() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let base = Scheme::baseline(flavor);
        for level in [
            ContrastLevel::Standard,
            ContrastLevel::Medium,
            ContrastLevel::High,
        ] {
            let scheme = base.with_contrast(level);
            for (fg, bg) in TEXT_PAIRS {
                let ratio = scheme.contrast(fg, bg);
                assert!(
                    ratio >= AA_TEXT,
                    "{:?}/{:?} 的 {} on {} 只有 {ratio:.2}（< {AA_TEXT}）",
                    flavor,
                    level,
                    fg.name(),
                    bg.name()
                );
            }
        }
    }
}

#[test]
fn contrast_is_monotonic_and_strictly_rises_for_text() {
    for seed in [
        Color::from_hex("#6750A4").unwrap(),
        Color::from_hex("#0078D4").unwrap(),
        Color::from_hex("#FFD400").unwrap(),
    ] {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let standard = Scheme::from_seed(flavor, seed);
            let medium = standard.with_contrast(ContrastLevel::Medium);
            let high = standard.with_contrast(ContrastLevel::High);
            for (fg, bg) in TEXT_PAIRS {
                let s = standard.contrast(fg, bg);
                let m = medium.contrast(fg, bg);
                let h = high.contrast(fg, bg);
                assert!(
                    m >= s && h >= m,
                    "{} / {flavor:?} / {} on {}：{s:.3} → {m:.3} → {h:.3} 出现回落",
                    seed.to_hex(),
                    fg.name(),
                    bg.name()
                );
            }
            assert!(
                medium.contrast(Role::OnSurface, Role::Surface)
                    > standard.contrast(Role::OnSurface, Role::Surface),
                "{} / {flavor:?}：Medium 没把正文对比度拉开",
                seed.to_hex()
            );
            assert!(
                high.contrast(Role::OnSurfaceVariant, Role::Surface)
                    > medium.contrast(Role::OnSurfaceVariant, Role::Surface),
                "{} / {flavor:?}：High 没把次要文字对比度拉开",
                seed.to_hex()
            );
            assert!(
                disabled_ratio(&medium) > disabled_ratio(&standard)
                    && disabled_ratio(&high) > disabled_ratio(&medium),
                "{} / {flavor:?}：禁用态没有随档位提高",
                seed.to_hex()
            );
        }
    }
}

#[test]
fn only_the_named_roles_move() {
    // 表面层、描边、阴影与固定角色是「跨模式稳定 / 不参与文字对比度」的锚点，任何档位都不许动。
    let base = Scheme::baseline(SchemeFlavor::Light);
    for level in [ContrastLevel::Medium, ContrastLevel::High] {
        let shifted = base.with_contrast(level);
        for role in [
            Role::Surface,
            Role::SurfaceContainerHighest,
            Role::Outline,
            Role::OutlineVariant,
            Role::Scrim,
            Role::Shadow,
            Role::PrimaryFixed,
            Role::OnTertiaryFixedVariant,
        ] {
            assert_eq!(
                shifted.get(role),
                base.get(role),
                "{:?} 不该移动 {}（{}）",
                level,
                role.name(),
                base.get(role).to_hex()
            );
        }
        assert_ne!(shifted.get(Role::OnSurface), base.get(Role::OnSurface));
        assert_ne!(shifted.get(Role::Primary), base.get(Role::Primary));
    }
}
