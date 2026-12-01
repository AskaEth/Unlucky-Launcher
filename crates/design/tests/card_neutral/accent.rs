use super::common::flavors;
use unlucky_design::color::{Role, Scheme, DEFAULT_NEUTRAL_CHROMA};
use unlucky_design::palette::{CardKey, CARDS, DEFAULT_CARD};

/// 换卡只换强调族：不随强调色变的角色必须逐值相同，强调族必须真的换。
///
/// 「哪些角色属于强调族」不靠手抄清单，而是**实测**：拿另一个强调色再生成一套方案，值会变的
/// 那些角色就是强调族（primary/secondary/tertiary 全族 + `surface-tint` + `inverse-primary` +
/// 12 个 `*-fixed*` = 26 个），不随强调色变的 23 个（中性表面、描边、error、shadow/scrim）
/// 则必须留在基线——这样将来往 tone 表里加角色也不会漏掉分类。
///
/// ⚠️ 浅色档只有 **23** 个会变：`on-primary` / `on-secondary` / `on-tertiary` 的 tone 是 100，
/// 任何色相都解析成纯白，所以强调色换了它们也不变（深色档的 tone 是 20，会变）。
#[test]
fn cards_only_change_the_accent_families() {
    for flavor in flavors() {
        let baseline = Scheme::baseline(flavor);
        let recolored = Scheme::from_accent(flavor, CardKey::Teal.card().seed);
        let (mut accent_roles, mut neutral_roles) = (Vec::new(), Vec::new());
        for role in Role::ALL {
            if recolored.get(role) == baseline.get(role) {
                neutral_roles.push(role);
            } else {
                accent_roles.push(role);
            }
        }
        assert_eq!(
            (accent_roles.len(), neutral_roles.len()),
            if flavor.is_dark() { (26, 23) } else { (23, 26) },
            "强调族 / 中性族的划分变了（{} 模式下换强调色会动 {} 个）",
            flavor.name(),
            accent_roles.len()
        );

        let sky = DEFAULT_CARD.scheme(flavor);
        for card in CARDS {
            let scheme = card.scheme(flavor);
            for role in &neutral_roles {
                assert_eq!(
                    scheme.get(*role),
                    sky.get(*role),
                    "{} / {} 的 {}（不随强调色变的角色）不该跟着卡变",
                    card.key,
                    flavor.name(),
                    role.name()
                );
            }
            if card.key != DEFAULT_CARD.key {
                assert_ne!(
                    scheme.get(Role::Primary),
                    sky.get(Role::Primary),
                    "{} / {} 的主色与天蓝卡相同：卡没生效",
                    card.key,
                    flavor.name()
                );
            }
        }
    }
}

/// 卡方案 = 用该卡种子做「自定义强调色」：中性表面留在基线，强调族与官方 `from_seed` 对得上。
///
/// 这条把 D43 接到已有的 `tests/official_accent.rs`（192 项官方对账）上：色卡的强调族不是
/// 另一套算法，就是那条已经对过账的路径。
#[test]
fn card_scheme_matches_from_accent_when_chroma_is_the_default() {
    for card in CARDS {
        if card.neutral_chroma != DEFAULT_NEUTRAL_CHROMA {
            continue; // 将来的卡可以带别的中性彩度；那时它的表面色与 baseline 不同是有意的
        }
        for flavor in flavors() {
            assert_eq!(
                card.scheme(flavor),
                Scheme::from_accent(flavor, card.seed),
                "{} / {} 的色卡方案与 from_accent 不一致",
                card.key,
                flavor.name()
            );
        }
    }
}
