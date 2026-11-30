use super::common::{before_d43, flavors, hue_gap};
use unlucky_design::color::{Hct, Role, Scheme, SchemeFlavor};
use unlucky_design::palette::card::card_scheme_is_readable;
use unlucky_design::palette::{Card, CARDS, TEXT_PAIRS};

/// 八张卡的 `surface` 共用同一个中性调色板：色相一致（±1°）、彩度落在窄带（±1.5）。
#[test]
fn preset_cards_share_one_neutral_hue_and_chroma() {
    for flavor in flavors() {
        let hcts: Vec<(&str, Hct)> = CARDS
            .iter()
            .map(|card| {
                (
                    card.key,
                    Hct::from_color(card.scheme(flavor).get(Role::Surface)),
                )
            })
            .collect();
        let reference = hcts[0].1;
        for (key, hct) in &hcts {
            assert!(
                hue_gap(hct.hue, reference.hue) <= 1.0,
                "{key} / {} 的 surface 色相 {:.2}° 偏离基线 {:.2}° 超过 ±1°",
                flavor.name(),
                hct.hue,
                reference.hue
            );
            assert!(
                (hct.chroma - reference.chroma).abs() <= 1.5,
                "{key} / {} 的 surface 实测彩度 {:.2} 偏离基线 {:.2} 超过 ±1.5",
                flavor.name(),
                hct.chroma,
                reference.chroma
            );
        }
        // 更强的口径：八张卡的 surface 是**同一个色值**（不只是「相近」）。
        let surfaces: Vec<String> = CARDS
            .iter()
            .map(|card| card.scheme(flavor).get(Role::Surface).to_hex())
            .collect();
        assert!(
            surfaces.iter().all(|hex| hex == &surfaces[0]),
            "{} 模式下八张卡的 surface 不再逐值相同：{surfaces:?}",
            flavor.name()
        );
    }
}

/// 反证：上面那条断言**量得出**问题。改前的路径浅色档彩度差 9 倍，改成固定中性后只剩 1 倍。
///
/// 没有这条的话，「±1.5 的带宽」只是一句自我声明：谁把断言写松（比如改成 ±20），
/// `preset_cards_share_one_neutral_hue_and_chroma` 照样绿，而窗口又开始逐卡染色。
///
/// ⚠️ **9 倍差只出现在浅色档**：tone 98（近白）的暖相色域装不下彩度 12，rose 只兑现到 1.29；
/// 深色档的 tone 6 反而每张卡都装得下（11.63~12.45，只差 1.07 倍）。深色档的问题不是彩度，
/// 而是**色相**（14.66°~300.57°，整整一个色环）——它在深底上表现为「有的卡偏紫、有的偏绿」。
/// 所以两个模式的反证分开断言，别用一条 `> 8` 覆盖两个模式（那样深色档会红，且说不清为什么）。
#[test]
fn the_old_per_card_tinting_really_was_a_ninefold_gap() {
    let surface_hct = |scheme: &dyn Fn(Card) -> Scheme| {
        CARDS
            .iter()
            .map(|card| Hct::from_color(scheme(*card).get(Role::Surface)))
            .collect::<Vec<_>>()
    };
    let chroma_ratio = |hcts: &[Hct]| {
        let max = hcts.iter().map(|h| h.chroma).fold(f64::MIN, f64::max);
        let min = hcts.iter().map(|h| h.chroma).fold(f64::MAX, f64::min);
        max / min
    };
    let hue_span = |hcts: &[Hct]| {
        // 色相是环：这里只关心「跨了多少」，用最大凸包跨度（简单排序后首尾差）就够粗判。
        let mut hues: Vec<f64> = hcts.iter().map(|h| h.hue).collect();
        hues.sort_by(|a, b| a.partial_cmp(b).expect("有限色相"));
        hues[hues.len() - 1] - hues[0]
    };

    // 浅色档：彩度 9 倍差（改前）→ 1 倍（改后）。
    let old_light = surface_hct(&|card| before_d43(card, SchemeFlavor::Light));
    assert!(
        chroma_ratio(&old_light) > 8.0,
        "改前（浅色）的 surface 彩度差应当能量出「9 倍级」跳变，实测 {:.2} 倍——\
         这条反证已经失效，上面的 ±1.5 带宽就不可信了",
        chroma_ratio(&old_light)
    );
    let new_light = surface_hct(&|card| card.scheme(SchemeFlavor::Light));
    assert!(
        chroma_ratio(&new_light) < 1.5,
        "固定中性后（浅色）八张卡的 surface 彩度差还有 {:.2} 倍",
        chroma_ratio(&new_light)
    );

    // 深色档：彩度本来就一致，问题是色相跨了整个环 → 改后色相跨度收敛到 0。
    let old_dark = surface_hct(&|card| before_d43(card, SchemeFlavor::Dark));
    assert!(
        hue_span(&old_dark) > 180.0,
        "改前（深色）的 surface 色相应当横跨大半个色环，实测 {:.2}°",
        hue_span(&old_dark)
    );
    assert!(
        chroma_ratio(&old_dark) < 1.5,
        "改前（深色）的彩度本来就一致（tone 6 装得下彩度 12），实测 {:.2} 倍",
        chroma_ratio(&old_dark)
    );
    let new_dark = surface_hct(&|card| card.scheme(SchemeFlavor::Dark));
    assert!(
        hue_span(&new_dark) < 1.0,
        "改后（深色）色相跨度 {:.2}°",
        hue_span(&new_dark)
    );
    assert!(chroma_ratio(&new_dark) < 1.5);
}

/// 8 张卡 × 浅/深 × 26 对：换中性色相后仍全部过 WCAG AA（`wcag::check` 全表），
/// 并把最受中性色相影响的一对（on-surface / surface）钉在实测量级上。
#[test]
fn every_card_scheme_meets_wcag_aa_under_the_fixed_neutral() {
    for card in CARDS {
        for flavor in flavors() {
            let scheme = card.scheme(flavor);
            assert!(
                card_scheme_is_readable(card, flavor),
                "{} / {} 未过 WCAG AA 全表（{} 对逐对断言在 `palette::wcag::check`）",
                card.key,
                flavor.name(),
                TEXT_PAIRS.len()
            );
            // 中性色相变了，最受影响的一对是 on-surface / surface（改前逐卡 16.23~16.44 浅 /
            // 14.30~14.42 深）。改后八张卡同一个底色，这一对也逐卡相同，钉住量级免得漂移。
            // 区间按模式分开：写成 `(浅区间) || (深区间)` 会让浅/深两个值互换也照样绿。
            let body = scheme.contrast(Role::OnSurface, Role::Surface);
            let band = match flavor {
                SchemeFlavor::Light => 16.30..=16.40,
                SchemeFlavor::Dark => 14.28..=14.36,
            };
            assert!(
                band.contains(&body),
                "{} / {}：on-surface/surface = {body:.3}，超出 {} 模式的实测区间 {band:?}",
                card.key,
                flavor.name(),
                flavor.name()
            );
        }
    }
}
