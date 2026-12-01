//! `catalog/settings/rows.rs` 那四条守卫（M483 从那里拆出来：加完 MCP 令牌那 5 条码，那边到 416 行，
//! 撞了 400 行硬线。拆法照同目录 `ai.rs` / `download.rs` 的测试小节：**纯搬移**，
//! 测试一个断言都没改）。

use std::collections::BTreeSet;

use crate::catalog::{placeholders, Catalog, Key};
use crate::lang::Lang;

use super::ROWS;

/// 四段的 `Row` 族与条数（漏一段 = 那张清单不再覆盖它）。
///
/// **M520**：只剩 `mcp` 一族。`SettingsJavaRow`（16 条）与 `SettingsAiRow`（12 条）的 `Key` 已连同
/// 生产者一起删；`SettingsDataRow`（9 条）的 `Key` 还在目录里（「通用」页自绘那一节直接读），只是
/// 不再有 presenter 的行码指向它们，所以**不列在这里**——列进来会逼出一个「清单里 0 条、目录里 9 条」
/// 的假断言。
const FAMILIES: [(&str, usize); 1] = [("SettingsMcpRow", 14)];

/// 码 → 约定的 `Key` 名：`settings.<段>.title` → `Settings<段>RowTitle`；
/// `settings.<段>.row.<a>.<b>` → `Settings<段>Row<A><B>`（每段首字母大写、下划线去掉）。
///
/// 约定写在这里（而不是散在四个 builder 里）就是这条用例的判据：**码与 `Key` 名只能按这条规则对上**，
/// 谁把码改成别的形状、或把 `Key` 改名，推出来的名字当场对不上。
fn key_name_of(code: &str) -> Option<String> {
    let rest = code.strip_prefix("settings.")?;
    let mut parts = rest.split('.');
    let section = match parts.next()? {
        "java" => "Java",
        "data" => "Data",
        "ai" => "Ai",
        "mcp" => "Mcp",
        _ => return None,
    };
    let rest: Vec<&str> = parts.collect();
    let tail = match rest.as_slice() {
        ["title"] => "Title".to_string(),
        ["row", segments @ ..] if !segments.is_empty() => segments
            .iter()
            .map(|segment| {
                segment
                    .split('_')
                    .map(|word| {
                        let mut chars = word.chars();
                        match chars.next() {
                            Some(first) => {
                                first.to_uppercase().collect::<String>() + chars.as_str()
                            }
                            None => String::new(),
                        }
                    })
                    .collect::<String>()
            })
            .collect::<String>(),
        _ => return None,
    };
    Some(format!("Settings{section}Row{tail}"))
}

/// **码 ↔ `Key`**：每条按约定推出的名字必须就是表里那条；四族 46 条不漏不重。
///
/// 抓得住：①`Key` 改名 / 删除（推出来的名字对不上 `Key::ALL`）；②码写成别的形状
/// （`settingsdata.row.mode.hint` / 少一段）；③有人新加一条 `Settings*Row*` key 却不登记
/// （unclaimed）；④两条码指向同一条 `Key`（duplicates）。
#[test]
fn every_row_code_paints_the_key_of_its_own_name() {
    let mut codes: BTreeSet<&str> = BTreeSet::new();
    let mut keys: BTreeSet<Key> = BTreeSet::new();
    for (code, key, _) in ROWS {
        let expected = key_name_of(code)
            .unwrap_or_else(|| panic!("{code} 不符合 `settings.<段>.row.<…>` 的命名约定"));
        assert_eq!(
            key.name(),
            expected,
            "{code} 指向的 key 名与约定不符（码与 Key 必须按同一条规则对上）"
        );
        assert!(
            Key::ALL.contains(key),
            "{code} → {} 不在 Key::ALL 里",
            key.name()
        );
        assert!(codes.insert(code), "{code} 在那张清单里出现了两次");
        assert!(keys.insert(*key), "{} 被两条码指向", key.name());
    }

    for (prefix, expected) in FAMILIES {
        let claimed = keys
            .iter()
            .filter(|key| key.name().starts_with(prefix))
            .count();
        assert_eq!(claimed, expected, "{prefix} 那族在清单里的条数变了");
        let declared = Key::ALL
            .iter()
            .filter(|key| key.name().starts_with(prefix))
            .count();
        assert_eq!(
            declared, expected,
            "{prefix} 在目录里的条数变了（清单没跟 ⇒ 会画空）"
        );
    }
    assert_eq!(
        ROWS.len(),
        14,
        "只剩 mcp 那段 14 条码（M520：java 16 + data 9 + ai 12 随生产者删）"
    );
}

/// **占位符 ↔ args**：每条模板在两套语言里的占位符集合，恰好等于 presenter 给该码的 args。
///
/// 抓得住（这是复审那个变异）：给任意一条模板加一个 `{region}` 而清单没跟 ⇒ 集合多一个名字，
/// 当场红。也抓得住「模板漏了占位符，presenter 还在发」（集合少一个名字）、位置参数 `{}`
/// （`placeholders` 给出空名字 `""`，集合同样对不上）。
/// 抓不住：presenter 真的把那几个值填进去了没有（那是各段 `*_tests.rs` 的事）。
#[test]
fn every_row_template_asks_exactly_for_the_args_the_presenter_supplies() {
    for lang in Lang::ALL {
        let catalog = Catalog::of(*lang);
        for (code, key, args) in ROWS {
            let text = catalog.text(*key);
            let mut found = placeholders(text);
            let mut wanted: Vec<&str> = args.to_vec();
            found.sort_unstable();
            wanted.sort_unstable();
            assert_eq!(
                found,
                wanted,
                "{} 的 {}（{code}）占位符与 presenter 的 args 不一致：模板 `{text}`",
                lang.tag(),
                key.name()
            );
        }
    }
}
