//! DES-2：配色变体的**同输入、同结构、可核差异**判据。
//!
//! `SchemeVariant::TonalSpot` 是既有口径的别名（必须与 [`Scheme::from_seed`] 逐值相同）；
//! `SchemeVariant::Vibrant` 只换调色板彩度档。这里钉三件事：
//!
//! 1. **同结构**：tone（`L*`）仍由 `Scheme::tone_of` 决定，primary / secondary / tertiary
//!    的实测 tone 与标准表相差 ≤ 1；
//! 2. **有差异**：secondary / tertiary 的色值在两变体下必然不同，且 Vibrant 的实测 CAM16
//!    彩度**严格更大**；primary 至少不更小（极端色相在 tone 40 会撞色域上限，允许相等）；
//! 3. **不破坏对比度**：关键文字对在三档变体下仍 ≥ 4.5:1（tone 表没动，这条是结构性保证）。

use unlucky_design::color::{Color, Hct, Role, Scheme, SchemeFlavor, SchemeVariant};

const AA_TEXT: f32 = 4.5;

fn seeds() -> [Color; 6] {
    [
        Color::from_hex("#6750A4").expect("基线紫"),
        Color::from_hex("#0078D4").expect("蓝"),
        Color::from_hex("#006A5C").expect("青"),
        Color::from_hex("#E8710A").expect("橙"),
        Color::from_hex("#FFD400").expect("黄"),
        Color::from_hex("#6E6E6E").expect("灰"),
    ]
}

#[test]
fn tonal_spot_variant_is_bit_identical_to_from_seed() {
    for seed in seeds() {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let direct = Scheme::from_seed(flavor, seed);
            let variant = Scheme::from_variant(flavor, seed, SchemeVariant::TonalSpot);
            for (role, color) in direct.iter() {
                assert_eq!(
                    variant.get(role),
                    color,
                    "TonalSpot 变体偏离 from_seed：{} / {} / {}",
                    seed.to_hex(),
                    flavor.name(),
                    role.name()
                );
            }
        }
    }
}

#[test]
fn vibrant_keeps_the_same_tone_structure() {
    for seed in seeds() {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let scheme = Scheme::from_variant(flavor, seed, SchemeVariant::Vibrant);
            for role in [
                Role::Primary,
                Role::Secondary,
                Role::Tertiary,
                Role::PrimaryContainer,
                Role::OnPrimary,
                Role::OnSurface,
            ] {
                let measured = Hct::from_color(scheme.get(role)).tone;
                let expected = Scheme::tone_of(role, flavor);
                assert!(
                    (measured - expected).abs() < 1.0,
                    "{} / {} / {} 的 tone {measured:.2} 偏离标准表 {expected}",
                    seed.to_hex(),
                    flavor.name(),
                    role.name()
                );
            }
            // 49 个角色一个不少、全部不透明。
            for role in Role::ALL {
                assert!(scheme.get(role).is_opaque(), "{} 缺失", role.name());
            }
        }
    }
}

#[test]
fn vibrant_differs_on_the_accent_families() {
    for seed in seeds() {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let spot = Scheme::from_seed(flavor, seed);
            let vibrant = Scheme::from_variant(flavor, seed, SchemeVariant::Vibrant);
            for role in [Role::Secondary, Role::Tertiary] {
                let a = spot.get(role);
                let b = vibrant.get(role);
                assert_ne!(
                    a,
                    b,
                    "{} / {} / {} 两个变体一模一样（{}），变体映射回 TonalSpot 了",
                    seed.to_hex(),
                    flavor.name(),
                    role.name(),
                    a.to_hex()
                );
                let ca = Hct::from_color(a).chroma;
                let cb = Hct::from_color(b).chroma;
                assert!(
                    cb > ca + 1.0,
                    "{} / {} / {} 的彩度没有拉开：TonalSpot {ca:.2} vs Vibrant {cb:.2}",
                    seed.to_hex(),
                    flavor.name(),
                    role.name()
                );
            }
            // primary 请求 200 彩度，gamut 装不下时只压彩度——所以允许相等，但不许更低。
            let ca = Hct::from_color(spot.get(Role::Primary)).chroma;
            let cb = Hct::from_color(vibrant.get(Role::Primary)).chroma;
            assert!(
                cb + 0.5 >= ca,
                "{} / {}：Vibrant 的 primary 彩度反而更低（{ca:.2} → {cb:.2}）",
                seed.to_hex(),
                flavor.name()
            );
        }
    }
}

#[test]
fn vibrant_primary_differs_for_the_official_seed() {
    // 代表性种子（官方基线紫）下 primary 也必须可核地不同——上一条允许色域饱和时的相等，
    // 这一条防「整个 Vibrant 只有 secondary/tertiary 在动」。
    let seed = Color::from_hex("#6750A4").expect("基线紫");
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let spot = Scheme::from_seed(flavor, seed);
        let vibrant = Scheme::from_variant(flavor, seed, SchemeVariant::Vibrant);
        assert_ne!(spot.get(Role::Primary), vibrant.get(Role::Primary));
        let ca = Hct::from_color(spot.get(Role::Primary)).chroma;
        let cb = Hct::from_color(vibrant.get(Role::Primary)).chroma;
        assert!(
            cb > ca,
            "{}：primary 彩度没提高（{ca:.2} → {cb:.2}）",
            flavor.name()
        );
    }
}

#[test]
fn vibrant_keeps_key_text_pairs_above_aa() {
    let pairs = [
        (Role::OnPrimary, Role::Primary),
        (Role::OnPrimaryContainer, Role::PrimaryContainer),
        (Role::OnSecondary, Role::Secondary),
        (Role::OnTertiary, Role::Tertiary),
        (Role::OnSurface, Role::Surface),
        (Role::OnSurfaceVariant, Role::Surface),
    ];
    for seed in seeds() {
        for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
            let scheme = Scheme::from_variant(flavor, seed, SchemeVariant::Vibrant);
            for (fg, bg) in pairs {
                let ratio = scheme.contrast(fg, bg);
                assert!(
                    ratio >= AA_TEXT,
                    "{} / {} / {} on {} = {ratio:.2}",
                    seed.to_hex(),
                    flavor.name(),
                    fg.name(),
                    bg.name()
                );
            }
        }
    }
}
