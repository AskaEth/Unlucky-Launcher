//! `SettingsError*` 那十六条码的目录侧守卫（M484 建，M486 加 `Io` 一族）。判据清单见 [`super::error_keys`] 的文件头。

use crate::catalog::{placeholders, Catalog, Key};
use crate::lang::Lang;

use super::ROWS;

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// `setting.error.read_only` → `SettingsErrorReadOnly`（命名约定就是契约）。
///
/// M486：码尾可以带 `io.` 这一段，**点也是分隔符**——`setting.error.io.disk_full` →
/// `SettingsErrorIoDiskFull`。
fn key_name_of(code: &str) -> String {
    let tail = code
        .strip_prefix("setting.error.")
        .expect("码的前缀必须是 setting.error.");
    let mut name = String::from("SettingsError");
    for part in tail.split(['.', '_']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            name.extend(first.to_uppercase());
            name.push_str(chars.as_str());
        }
    }
    name
}

/// ① 码 ↔ `Key`：推出来的名字必须等于表里那一条（改名 / 抄错一行都会红）。
#[test]
fn every_code_paints_the_key_of_its_own_name() {
    assert_eq!(
        ROWS.len(),
        16,
        "core 的 SettingError 出十六条码（Io 一族七条）"
    );
    for (code, key, _) in ROWS {
        assert_eq!(
            key_name_of(code),
            key.name(),
            "{code} 应该画 {} 那一句",
            key_name_of(code)
        );
    }
}

/// ①b `Io` 一族的分工（M486）：**只有**通用码带 `{reason}`，六条分化的码只带 `{path}`。
///
/// 抓得住：有人图省事把 `{reason}` 加回某条分化码（中文界面上就又多一句英文，也就是 M484 的缺陷
/// 回来了一半）；或者反过来把兜底码的 `{reason}` 删掉（`kind` 认不得时用户连 errno 都看不到）。
#[test]
fn the_io_family_keeps_reason_only_on_the_generic_code() {
    let mut family = 0;
    for (code, _, args) in ROWS {
        let Some(tail) = code.strip_prefix("setting.error.io") else {
            continue;
        };
        family += 1;
        if tail.is_empty() {
            assert_eq!(*args, ["path", "reason"], "兜底码必须带 {{reason}}");
        } else {
            assert!(
                tail.starts_with('.'),
                "Io 一族的码要长成 setting.error.io.<kind>：{code}"
            );
            assert_eq!(*args, ["path"], "{code} 不该带 {{reason}}");
        }
    }
    assert_eq!(family, 7, "Io 一族应当是 1 条兜底 + 6 条分化的");
}

/// ② 覆盖：`SettingsError*` 一条不漏、一条不重。
#[test]
fn every_error_key_is_claimed_exactly_once() {
    let claimed: Vec<Key> = ROWS.iter().map(|(_, key, _)| *key).collect();
    let mut unique = claimed.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), claimed.len(), "同一条 key 被登记了两次");

    let unclaimed: Vec<&str> = Key::ALL
        .iter()
        .filter(|key| key.name().starts_with("SettingsError"))
        .filter(|key| !claimed.contains(key))
        .map(|key| key.name())
        .collect();
    assert!(
        unclaimed.is_empty(),
        "目录里有没人认领的 key：{unclaimed:?}"
    );
}

/// ③ 占位符 ↔ args：**每套语言**都要，且集合恰好等于 core 给这个码的参数。
///
/// 多一个 = 界面上印出一个没人替换的 `{x}`；少一个 = core 的那个值白填。两套语言必须一致——
/// 这既是本表的要求，也是 `catalog/tests.rs::placeholder_sets_match_across_languages` 那条
/// 全仓判据的要求（英文用 A、中文用 B 这种「各取所需」在本仓是不允许的）。
#[test]
fn every_template_asks_exactly_for_the_args_of_its_code() {
    let en = Catalog::of(Lang::En);
    let zh = Catalog::of(Lang::ZhCn);
    for (code, key, args) in ROWS {
        for catalog in [en, zh] {
            let text = catalog.text(*key);
            let mut wanted = placeholders(text);
            wanted.sort_unstable();
            let mut given = args.to_vec();
            given.sort_unstable();
            assert_eq!(
                wanted,
                given,
                "{} 的 {code} 与 core 的 args 对不上：{text}",
                catalog.lang().tag()
            );
        }
    }
}

/// ④ 语言：英文侧零 CJK、中文侧有汉字、两侧不同句。
#[test]
fn the_templates_are_english_on_one_side_only() {
    let en = Catalog::of(Lang::En);
    let zh = Catalog::of(Lang::ZhCn);
    for (code, key, _) in ROWS {
        let english = en.text(*key);
        assert!(
            !english.chars().any(is_cjk),
            "{code} 的英文里还有 CJK：{english}"
        );
        assert!(
            zh.text(*key).chars().any(is_cjk),
            "{code} 的中文里一个汉字都没有（大概率抄串了）：{}",
            zh.text(*key)
        );
        assert_ne!(english, zh.text(*key), "{code} 两侧是同一句");
    }
}

/// ⑤ 渲染一遍：每个参数都被填掉，不留 `{name}`（`Catalog::render` 缺参时会把占位符原样留下）。
#[test]
fn every_template_renders_without_leftover_placeholders() {
    for lang in Lang::ALL {
        let catalog = Catalog::of(*lang);
        for (code, key, args) in ROWS {
            let pairs: Vec<(&str, &str)> = args.iter().map(|name| (*name, "X4040")).collect();
            let rendered = catalog.render(*key, &pairs);
            assert!(
                !rendered.contains('{'),
                "{} 的 {code} 渲染后还有花括号：{rendered}",
                lang.tag()
            );
            assert!(rendered.contains("X4040"), "参数没进句子：{rendered}");
        }
    }
}
