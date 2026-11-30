use super::common::hue_gap;
use unlucky_design::color::{Hct, Role, Scheme, SchemeFlavor, NEUTRAL_HUE_DEG};
use unlucky_design::palette::CardKey;

/// **生成器层**：同一张图，两张不同色卡下强调色相同、底色由图像 seed 决定。
///
/// ⚠️ 只测 `Seed::scheme` 这一层，**不覆盖接线**：取色分支在实际入口
/// `palette::resolve::try_level` 里，接线由 `resolved_image_scheme_keeps_tinting_from_the_seed`
/// 守（复审 r1 p1-1 的病根就是这条用例看着像守护、其实测不到接线）。
#[test]
fn image_scheme_ignores_the_preset_neutral_hue() {
    // 4×4 纯 `#B23A48`（rose 卡的种子色）——色相远离固定的 239.5°，好坏都能分辨。
    let pixels = [0xB2u8, 0x3A, 0x48, 0xFF].repeat(16);
    let seed = unlucky_design::palette::seed_from_rgba(&pixels, 4, 4).expect("纯色图有种子");

    let cards = [CardKey::Sky.card(), CardKey::Teal.card()];
    let schemes: Vec<Scheme> = cards
        .iter()
        .map(|card| seed.scheme(SchemeFlavor::Light, card.neutral_chroma))
        .collect();

    assert_eq!(
        schemes[0].get(Role::Primary),
        schemes[1].get(Role::Primary),
        "取色方案的主色只由图像种子决定，不该跟着当前色卡变"
    );
    assert_eq!(
        schemes[0].get(Role::Surface),
        schemes[1].get(Role::Surface),
        "取色方案的底色由图像种子决定（当前八张卡的中性彩度相同，所以两套方案的表面色相同）"
    );
    let surface_hue = Hct::from_color(schemes[0].get(Role::Surface)).hue;
    // 精确口径：中性**调色板**的色相必须来自图像种子（不是量化后的表面色——tone 98 的
    // 8 bit 量化会让实测色相漂 2.7°~7°，见模块文档；拿它做等式断言只会引入假红）。
    for card in cards {
        let neutral_hue = seed.palettes(card.neutral_chroma).neutral.hue_deg();
        assert!(
            (neutral_hue - seed.hue).abs() < 1.0e-9,
            "取色路径的中性色相 {neutral_hue:.2}° 没有跟着图像种子 {:.2}° 走",
            seed.hue
        );
        assert!(
            hue_gap(neutral_hue, NEUTRAL_HUE_DEG) > 100.0,
            "取色路径的中性色相被拉到了色卡的固定中性色相——动态路径的逐色染色被弄丢了（D43 保留它）"
        );
    }
    // 观感层：实测的表面色相明显靠近图像种子，而不是靠色卡的冷调中性色相。
    assert!(
        hue_gap(surface_hue, seed.hue) < hue_gap(surface_hue, NEUTRAL_HUE_DEG),
        "取色方案的 surface 色相 {surface_hue:.2}° 更接近色卡中性色相而不是图像种子 {:.2}°",
        seed.hue
    );
    for card in cards {
        assert_ne!(
            schemes[0].get(Role::Surface),
            card.scheme(SchemeFlavor::Light).get(Role::Surface),
            "取色方案的表面色与色卡路径相同，说明取色路径没在按图染色"
        );
    }
}
