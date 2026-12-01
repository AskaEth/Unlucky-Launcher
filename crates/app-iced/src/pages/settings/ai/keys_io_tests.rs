//! M486：`Io` 一族「core 的码 ↔ 它声称的 kind ↔ 接线表 ↔ 目录句子」的四面对账。
//!
//! ## 为什么单开一个文件
//!
//! 这条用例要同时看见三样东西：core 的 `SettingError::IO_CODES`（core 说「这个 `kind` 归这条码」）、
//! 本页的 `ERROR_TABLE`（码 → 目录 `Key`）、目录里的句子（`Catalog`）——只有 app-iced 同时依赖 core 与
//! i18n。而 `keys_tests.rs` 加了它就到 428 行、越 400 行红线，所以按仓库既有惯例（`golden/tail2..6.rs`、
//! `catalog/settings/tail*.rs`）拆到同目录的这个文件，**不删既有用例的说明去硬塞**。
//!
//! ## 它守的是任务书点名的那条
//!
//! 「加了 kind 但忘了加目录」在结构上没有任何编译器能报错：`i18n` 零依赖、看不见 core 的码表，core 也
//! 看不见目录。这条用例把两头钉在一起——遍历 core 的表，逐条查目录与接线；再反向数一遍目录里的
//! `SettingsErrorIo*`，多一条没人认领也红。
//!
//! 分工：`keys_tests.rs` 守「每个码都接得上目录」「中英各说各的话」；`core/src/setting/error/tests.rs`
//! 的 `every_io_kind_paints_the_code_it_claims` 守「kind → 精确的码」（纯函数、无平台因素）；这里守
//! **两头对得上**。

use unlucky_core::setting::error::SettingError;
use unlucky_i18n::{Catalog, Key, Lang};

use super::{of, reason, SettingFailure};

/// **M486 的核心守卫**：core 的「码 ↔ 它声称的 kind」与目录的「码 ↔ 句子」必须对得上。
///
/// 按 `SettingError::IO_CODES` 遍历：每条码都在接线表里、两套语言都有句子、英文侧零 CJK、中文侧有
/// 汉字、渲染后不留 `{name}`；反向再数一遍目录里的 `SettingsErrorIo*`——**必须恰好是 core 认领的这七条**
/// （「加了 kind 忘了加目录」与「加了目录 core 没有那个 kind」两头都红）。
#[test]
fn every_io_kind_in_core_paints_a_catalogue_sentence() {
    let (en, zh) = (Catalog::of(Lang::En), Catalog::of(Lang::ZhCn));
    let mut claimed = vec![of(SettingError::CODE_IO).expect("兜底码也要接线")];
    for (code, kind) in SettingError::IO_CODES {
        let error = SettingError::Io {
            path: "/tmp/launcher.json".into(),
            source: std::io::Error::new(*kind, "denied"),
        };
        assert_eq!(error.code(), *code, "{kind:?} 的码与 core 的表对不上");
        claimed.push(of(code).unwrap_or_else(|| panic!("{code} 没接线")));
        let failure = SettingFailure::from(&error);
        let (english, chinese) = (reason(en, &failure), reason(zh, &failure));
        for text in [&english, &chinese] {
            assert!(
                !text.starts_with('⟪') && !text.contains('{'),
                "{code}：{text}"
            );
        }
        assert!(
            !english.chars().any(is_cjk),
            "{code} 的英文里有中文：{english}"
        );
        assert!(
            chinese.chars().any(is_cjk),
            "{code} 的中文里没汉字：{chinese}"
        );
        assert_ne!(english, chinese, "{code} 两侧同一句（抄串或没翻）");
        assert!(!english.contains(code), "{code} 的码上了屏");
    }
    let mut in_catalogue: Vec<Key> = Key::ALL
        .iter()
        .copied()
        .filter(|key| key.name().starts_with("SettingsErrorIo"))
        .collect();
    claimed.sort_unstable();
    in_catalogue.sort_unstable();
    assert_eq!(
        in_catalogue, claimed,
        "目录的 SettingsErrorIo* 要与 core 的 IO_CODES 一一对应"
    );
}

/// CJK 判据（与 `keys_tests.rs` / `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
