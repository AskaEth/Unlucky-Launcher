//! `core::setting::error::SettingError` 的十六条码 ↔ 目录 `Key` ↔ args（M484 建表，M486 加 `Io` 一族）。
//!
//! ## 这张表补的是哪个洞
//!
//! `i18n` 零依赖（D28），`presenter` 也不依赖它，而码是 core 里的**裸字符串**（
//! `SettingError::CODE_*`）。于是「core 加了一条码 / 改了一个参数名」与「目录里的模板」之间没有
//! 任何编译器能拉的那根线——两侧只能各写一份字面表，再用一张清单把它们钉在一起（与
//! `settings/rows.rs` 对 presenter 那四段的做法**同一套**）。
//!
//! | 钉子 | 断言（`error_keys_tests.rs`） |
//! |---|---|
//! | 码 ↔ `Key` | 每个码按命名约定推出的 `Key` 名必须等于表里那一条（`setting.error.read_only` → `SettingsErrorReadOnly`；M486 起码尾可以带 `io.` 这一段，点也当分隔符：`setting.error.io.disk_full` → `SettingsErrorIoDiskFull`） |
//! | 覆盖 | 目录里 `SettingsError*` 共十六条（`Io` 一族七条 + 其余九条），**一条不漏、一条不重** |
//! | 占位符 ↔ args | 每条模板在两套语言里的占位符集合，必须**恰好等于** core 给这个码的 args |
//! | 语言 | 英文侧零 CJK、中文侧有汉字 |
//!
//! `Io` 一族的分工（M486）：通用码 `setting.error.io` 带 `{path}` `{reason}`（兜底：`kind` 认不得时
//! 至少说出 errno），六条按 `kind` 分化的码只带 `{path}`。**哪六条由 core 的
//! `SettingError::IO_CODES` 说了算**——`i18n` 看不见那个表（零依赖），所以「core 加了 kind 却忘了
//! 加目录」这条由 app-iced 的 `keys_tests.rs` 按 core 的表遍历着守（那边两边都看得见）。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：①模板新加占位符而 core 不提供（那条会印出一个没人替换的 `{x}`）；②core 加了一个
//!   参数而模板没接（值白填）；③`Key` 被改名 / 删除（推出来的名字对不上）；④有人新加一条
//!   `SettingsError*` key 却忘了登记（unclaimed）；⑤某条译文抄成了另一条（英文侧会冒出汉字）。
//! - **抓不住**：**core 单侧改了码字符串**（码在 `SettingError::CODE_*` 里，本表是字面副本，两边
//!   必须一起改）。UI 侧那张接线表（`app-iced/src/pages/settings/ai/keys.rs`）直接引 core 的常量，
//!   所以「core 改码 ⇒ UI 跟着改」那一半是编译器管的；剩下这一半靠 `error_keys_tests.rs` 的清单。
//!
//! 为什么住在 `catalog/settings/`（而不是 app-iced）：它是**目录侧的清单**，需要 `Key::ALL` 与
//! `Catalog` 才能查占位符。`mod error_keys;` 挂在 `settings/mod.rs` 的 `#[cfg(test)]` 里，产品构建里
//! 这个文件不存在。

use crate::catalog::Key;

/// 一条错误的契约：`(稳定码, 目录 key, 该码的 args 名单)`。
///
/// `args` 是 core 侧 `SettingError::args()` 的**字面副本**（顺序也照抄：`code()` 那条 `match` 与
/// `args()` 那条 `match` 在同一个 `impl` 里，两边一起改）。
pub(super) const ROWS: &[(&str, Key, &[&str])] = &[
    // ── `Io` 一族（M486）：通用兜底码带 `{reason}`，按 `kind` 分化的六条只带 `{path}`
    // （它们的句子自己说清了是什么事；再塞一句英文 errno 等于把 M484 的缺陷请回来）。
    (
        "setting.error.io",
        Key::SettingsErrorIo,
        &["path", "reason"],
    ),
    (
        "setting.error.io.permission_denied",
        Key::SettingsErrorIoPermissionDenied,
        &["path"],
    ),
    (
        "setting.error.io.not_found",
        Key::SettingsErrorIoNotFound,
        &["path"],
    ),
    (
        "setting.error.io.disk_full",
        Key::SettingsErrorIoDiskFull,
        &["path"],
    ),
    (
        "setting.error.io.read_only_volume",
        Key::SettingsErrorIoReadOnlyVolume,
        &["path"],
    ),
    (
        "setting.error.io.is_a_directory",
        Key::SettingsErrorIoIsADirectory,
        &["path"],
    ),
    (
        "setting.error.io.invalid_filename",
        Key::SettingsErrorIoInvalidFilename,
        &["path"],
    ),
    (
        "setting.error.json",
        Key::SettingsErrorJson,
        &["path", "reason"],
    ),
    (
        "setting.error.read_only",
        Key::SettingsErrorReadOnly,
        &["path"],
    ),
    (
        "setting.error.unreadable",
        Key::SettingsErrorUnreadable,
        &["path", "compat"],
    ),
    (
        "setting.error.unknown_key",
        Key::SettingsErrorUnknownKey,
        &["key"],
    ),
    (
        "setting.error.invalid_value",
        Key::SettingsErrorInvalidValue,
        &["key", "reason"],
    ),
    (
        "setting.error.deprecated_key",
        Key::SettingsErrorDeprecatedKey,
        &["key", "replaced_by"],
    ),
    (
        "setting.error.chain_broken",
        Key::SettingsErrorChainBroken,
        &["reason"],
    ),
    (
        "setting.error.migration",
        Key::SettingsErrorMigration,
        &["from", "to", "reason"],
    ),
    (
        "setting.error.platform",
        Key::SettingsErrorPlatform,
        &["reason"],
    ),
];

#[cfg(test)]
#[path = "error_keys_tests.rs"]
mod tests;
