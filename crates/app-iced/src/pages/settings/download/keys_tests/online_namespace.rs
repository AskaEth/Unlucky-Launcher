//! 本组接线表里每一条码的**命名空间**（M735 从 `keys_tests.rs` 拆出：那边贴 400 行）。
//!
//! 本组今天住着两个域：下载调优 `SettingsDownloads*` 与 CurseForge API Key 行 `SettingsOnline*`。
//! 这条判据保证「码名以域开头」——grep 与 review 时能从码直接找到目录文件。
//!
//! 抓得住：把某条码指到别的域的句子（例如给 Key 行接了下载调优的文案）；也抓得住 M201 的
//! 「提交按钮那条不是行文案」（`SettingsDownloadsApply` 不能被当成任何一行的标题）。
//! 抓不住：域内具体是哪一句（那是各域目录与 `keys_tests` 其余用例的事）。

use unlucky_i18n::Key;

use super::super::keys;

/// 本组码允许的命名空间前缀。
const NAMESPACES: &[&str] = &["SettingsDownloads", "SettingsOnline"];

#[test]
fn the_section_keys_all_live_in_this_groups_namespaces() {
    for &(code, key) in keys::TABLE {
        assert!(
            NAMESPACES
                .iter()
                .any(|prefix| key.name().starts_with(prefix)),
            "{code} → {} 不在本组的命名空间里（可用的前缀：{NAMESPACES:?}）",
            key.name()
        );
        assert_ne!(key, Key::SettingsDownloadsApply, "提交按钮那条不是行文案");
    }
}
