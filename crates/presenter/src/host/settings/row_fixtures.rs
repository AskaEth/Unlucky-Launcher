//! M479 四段（data / java / ai / mcp）的**测试夹具**——M520 之后只剩 `mcp` 一段在用
//! （其余三段的生产者随各自的分组一起删了，见 `host/settings.rs` 的 `groups()`）。
//!
//! 为什么要抽出来：这四个 builder 的守门用例形状一致（临时数据根 → 一组行 → 断言 prose 零 CJK /
//! 码齐 / args 在白名单里），而 `download_tests.rs` 那份同名夹具是**下载段自己的**
//! （它还要 `env_with` 之外的调优翻译、被 `settings_tests.rs` 复用），搬过来会把那一组的行为面
//! 一起搬走。这里只放四段都要的最小三件：造环境、取行、判 CJK。
//!
//! 为什么是真的写盘（不是 mock）：`HostEnv::store()` 每次现读 `launcher.json`，手改坏值绕不过
//! `store.set` 的 schema 校验——与 `download_tests.rs` 同一条理由。

use std::path::PathBuf;

use crate::dto::{find_row, SettingGroupView, SettingRowView};

use super::super::env::HostEnv;

/// 一个装好「手写 `launcher.json`」的数据根。`json` 是整个文件的顶层对象。
pub(super) fn env_with(tag: &str, json: serde_json::Value) -> (PathBuf, HostEnv) {
    let dir = std::env::temp_dir().join(format!("ull-row-group-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config 目录");
    std::fs::write(
        dir.join(".ULL/config/launcher.json"),
        serde_json::to_string_pretty(&json).expect("序列化"),
    )
    .expect("写 launcher.json");
    let env = HostEnv::at_root(&dir);
    (dir, env)
}

/// 某一行（走页面同一条 `find_row`）。
pub(super) fn row<'a>(group: &'a SettingGroupView, key: &str) -> &'a SettingRowView {
    find_row(std::slice::from_ref(group), key).unwrap_or_else(|| panic!("{key} 这一行不在组里"))
}

/// 按**标题码**找行。
///
/// 为什么要它：只读行的构造器是 `SettingRowView::read_only(..)`，它的 `key` 是**空串**（那一行没有
/// schema 键，画的就是值本身），`find_row` 按 schema 键找 ⇒ 永远找不到。只读行的身份只有码。
pub(super) fn row_by_label<'a>(group: &'a SettingGroupView, code: &str) -> &'a SettingRowView {
    group
        .rows
        .iter()
        .find(|row| row.label_key.as_deref() == Some(code))
        .unwrap_or_else(|| panic!("没有标题码为 {code} 的行"))
}

/// 一行的模板参数（`<缺参>` 会让断言直接红，比 `unwrap` 好读）。
pub(super) fn arg<'a>(row: &'a SettingRowView, name: &str) -> &'a str {
    row.args.get(name).map_or("<缺参>", String::as_str)
}

/// 一处上屏文本里不许有 CJK。
pub(super) fn assert_no_cjk(text: &str, where_: &str) {
    if let Some(ch) = text.chars().find(|ch| is_cjk(*ch)) {
        panic!("{where_} 里还有中文「{ch}」：{text}");
    }
}

/// 宽松 CJK 判据（汉字 / 全角标点；与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）。
pub(super) fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
