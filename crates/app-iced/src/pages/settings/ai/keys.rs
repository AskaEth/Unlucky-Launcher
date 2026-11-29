//! **稳定码 → 目录 `Key`** 的接线表（M479 起，M484 扩到 core 的 `SettingError`，M485 换成结构体）。
//!
//! ## 为什么这里需要一张表（而下载段那张在 `pages/settings/download/keys.rs`）
//!
//! `pages/settings/ai/store.rs` 的 `commit` 要知道「`SettingStore::save` 为什么没写盘」，而那句话要按
//! 界面语言现求。core 交出来的是**码**（`SettingError::code()` 与 `store::skip_code`）——core 不认识
//! `i18n` 的 `Key`（依赖方向不允许），本模块就是那些码在 UI 侧唯一的落点。
//!
//! ## 一条失败长什么样（M485 起）
//!
//! [`SettingFailure`] 装三段，各归各位：
//!
//! - `code`：稳定码——`SettingError` 的十六条（`Io` 一族七条：通用兜底 + 六条按 `kind` 分化）或
//!   `SkipReason` 的三条，按当前语言现求目录句子；
//!   `None` = 这条失败**根本不是码**（本页自己写的一句原话，例如内存态设置桥没有文件路径）；
//! - `prose`：core 的 `Display` 原文——**认不出码**时画它（见下面「认不出会怎样」）；不是码的那些失败，
//!   整句就住在这里；
//! - `args`：参数名与模板里的 `{name}` 逐字相同，UI **原样透传**——不拆句子、不映射中文（M480 的硬规矩）。
//!
//! 为什么不是「只过去一个码」：句子要用 args（`{path}` 是哪个文件、`{reason}` 是底层说了什么），
//! 只过去一个码，界面上就只能印出 `{path}` 这种生占位符。
//!
//! ## 为什么 M484 当时编成了一个字符串（历史；留着是为了别再走回去）
//!
//! M484 的边界是 `SaveNotice::Failed(String)` / `Result<_, String>`，而「码 + args + core 原文」三种真相
//! 塞进一个字符串就只能自己定格式（`\u{1f}` 分隔的自描述串：`\u{1f}ull-setting-error\u{1f}<code>`，
//! 后面接原文、再接 `name=value`），解码端再拆回来。那时把编码当成「边界过不去」的代价——
//! **核实后不成立**：边界另一头是 `app/update/settings/ai_about.rs` 的两处
//! `Err(reason) => SaveNotice::Failed(reason)`（`:107` 的 `toggle_ai_yolo`、`:163` 的
//! `save_ai_settings`），纯转发、从不碰 `reason` 的类型，换成结构体**一行都不用改**（M485 照这条做完了）。
//!
//! 换来的是什么：编码 / 解码那一对函数**删掉了**（留着不用就是两套真相）；「畸形串」整类消失——没有
//! 解码器，就没有半截串、没有分隔符撞车、没有「前缀认不出所以整句当散文」；码接没接上目录由
//! `Option<&'static str>` 直接查表决定，不再取决于一个字符串前缀猜对没猜对；`{:?}` 也不再打出 `\u{1f}`
//! 这种控制字符。
//!
//! MCP 的令牌行（`pages/settings/mcp/token.rs`）也走这一条：同一个 [`SettingFailure`]，同一张表。它是
//! `core::setting` 的**跨分组**事实，两个页面必须说同一句话（`pages/settings/mod.rs` 不在 scope 里，
//! 所以共享面落在助手页——与 `catalog/settings/ai.rs` 收 MCP 的 key 同一条理由）。
//!
//! ## 认不出会怎样：**画原文**（这一条与设置行的「画空」不同，别照抄）
//!
//! 码不在表里 ⇒ 画 core 的**原文**（`Display` 那句）。为什么不是画空：这条通道的原文**就是** core 给的
//! 错误句子，而「保存失败」这件事**必须让用户看见**——把它吞成空白比露出中文更糟。
//!
//! 也就是说三种坏法各自有主：①漏翻（目录里没有那条）⇒ `Catalog::text` 给 `⟪missing⟫`，一眼可见；
//! ②漏接线（本表没有那条码）⇒ 用户看见 core 原文（能 grep、能报 bug）；③core 自己的原文是中文
//! （`{reason}` 那一族，见 core `setting/error.rs` 的文件头）⇒ 照旧，那是另一个 crate 的债。
//!
//! **与设置行那条契约 (a) 的差别**：`download/keys.rs` / `mcp/keys.rs` 的迁移行原文是**空串**，
//! 认不出码就只剩空白（那是既定的、可接受的代价，由「漏接线」用例守着）。这条通道的原文非空，
//! 所以**认不出画原文**；反过来，这条通道也**不画稳定码**（设置行认不出时画的是空，不是码）；只有
//! 「裸码连原文都没有」那一档退回画码本身。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**（`keys_tests.rs`）：三档 `SkipReason` 与 core 的十六条 `SettingError` 码全在表里（逐个
//!   常量查，码直接引 core 的常量 ⇒ 那边改名编译就红）；**`Io` 那一族按 core 的 `IO_CODES` 遍历**
//!   （M486：core 加了 kind 却没加目录 / 没加接线 ⇒ 那条红）；每条码在两套语言里都求得出**非码、非
//!   `⟪missing⟫`、中英不同**的句子；**每个参数都被填掉**（渲染后不留 `{name}`）；认不出的码原样交回；
//!   结构体装的三段与 core 的交出来的一致（没有编解码这一步）。
//! - **抓不住**：core 将来加**第十七条码**而这里没接线——那会走「认不出 ⇒ 画 core 原文」这条兜底，
//!   界面上是中文而不是空白，没有编译器能替它报错；同步靠 `catalog/settings/error_keys.rs` 那张
//!   字面清单（条数是硬编码的）+ 复审读 diff。

use unlucky_core::setting::error::SettingError;
use unlucky_i18n::{Catalog, Key};

/// `SkipReason::NotDirty` 的稳定码（「没有任何改动，因此没有写文件」）。
pub(super) const CODE_NOT_DIRTY: &str = "settings.ai.skip.not_dirty";
/// `SkipReason::ReadOnly` 的稳定码（只读文件：被更新版本的启动器写过 / 被标记不可信）。
pub(super) const CODE_READ_ONLY: &str = "settings.ai.skip.read_only";
/// `SkipReason::Unreadable` 的稳定码（文件不可信，按只读处理）。
pub(super) const CODE_UNREADABLE: &str = "settings.ai.skip.unreadable";

/// `SkipReason` 三档 → 目录 key。
///
/// 三条 key 住在 `catalog/settings/java.rs`（`SettingsJavaSkip*`）而**不是**在 AI 域里再抄一份：
/// 它们说的是**同一个文件层面的事实**（`SettingStore::save` 的 `SkipReason`），两个页面各抄一份，
/// 迟早会说两种话。名字里的 `Java` 是历史包袱（M197 先建的），值没说错。
///
/// M484 起这三条与下面 [`ERROR_TABLE`] 的十六条**并存**，不是两套真相：这是两条通道——`Skipped`
/// 说的是「保存被**跳过**了」（`$schema` 判档的结论，另有 Java 页这个消费者），`Err` 说的是「这次
/// **写被拒了**」（core 的 `SettingError`）。同一个只读文件两条都可能报到，而写路径上 `store.set`
/// 先于 `store.save` 失败，所以用户实际看到的是 core 那条（`setting.error.read_only`）。
const SKIP_TABLE: &[(&str, Key)] = &[
    (CODE_NOT_DIRTY, Key::SettingsJavaSkipNotDirty),
    (CODE_READ_ONLY, Key::SettingsJavaSkipReadOnly),
    (CODE_UNREADABLE, Key::SettingsJavaSkipUnreadable),
];

/// **`SettingError` 十六条码 → 目录**（M484 建表，M486 加 `Io` 一族）。码直接引 core 的常量，不抄字面量：
/// core 改名 / 删码 ⇒ 这里编译就红（那一半编译器管得着）。
///
/// M486：`Io` 那一支的七条**必须**与 core 的 [`SettingError::IO_CODES`] 对齐——`keys_tests.rs` 有一条
/// 按 `IO_CODES` 遍历的用例（core 加了 kind 却忘了这里 / 忘了目录，那条就红）。
const ERROR_TABLE: &[(&str, Key)] = &[
    (SettingError::CODE_IO, Key::SettingsErrorIo),
    (
        SettingError::CODE_IO_PERMISSION_DENIED,
        Key::SettingsErrorIoPermissionDenied,
    ),
    (
        SettingError::CODE_IO_NOT_FOUND,
        Key::SettingsErrorIoNotFound,
    ),
    (
        SettingError::CODE_IO_DISK_FULL,
        Key::SettingsErrorIoDiskFull,
    ),
    (
        SettingError::CODE_IO_READ_ONLY_VOLUME,
        Key::SettingsErrorIoReadOnlyVolume,
    ),
    (
        SettingError::CODE_IO_IS_A_DIRECTORY,
        Key::SettingsErrorIoIsADirectory,
    ),
    (
        SettingError::CODE_IO_INVALID_FILENAME,
        Key::SettingsErrorIoInvalidFilename,
    ),
    (SettingError::CODE_JSON, Key::SettingsErrorJson),
    (SettingError::CODE_READ_ONLY, Key::SettingsErrorReadOnly),
    (SettingError::CODE_UNREADABLE, Key::SettingsErrorUnreadable),
    (SettingError::CODE_UNKNOWN_KEY, Key::SettingsErrorUnknownKey),
    (
        SettingError::CODE_INVALID_VALUE,
        Key::SettingsErrorInvalidValue,
    ),
    (
        SettingError::CODE_DEPRECATED_KEY,
        Key::SettingsErrorDeprecatedKey,
    ),
    (
        SettingError::CODE_CHAIN_BROKEN,
        Key::SettingsErrorChainBroken,
    ),
    (SettingError::CODE_MIGRATION, Key::SettingsErrorMigration),
    (SettingError::CODE_PLATFORM, Key::SettingsErrorPlatform),
];

/// 一次「保存没写盘」：**码 / 原文 / 参数**三段各归各位（M485：不再编成一个字符串过界）。
///
/// 三段由构造点直接给出，**没有任何编解码**：`SettingFailure::from(&error)` 装进去的就是 core 交出来的
/// 那三样（`code()` / `Display` / `args()`）。于是「码串格式」这件事不再存在，也就没有畸形串。
///
/// `Debug` 是 `derive` 出来的，装的内容与 M484 那条字符串逐字相同（码 / core 的 `Display` / args），
/// 所以 M483 的「明文不许出现在 `{:?}` 里」那几条扫描断言口径不变。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingFailure {
    /// 稳定码（`SettingError` 十六条 / `SkipReason` 三条）；`None` = 这条失败本来就不是码。
    code: Option<&'static str>,
    /// 原文：core 的 `Display`（认不出码时画它），或本页自己写的那句整话。
    prose: String,
    /// 目录参数（`{name}` → 值）。名字与模板里的占位符逐字相同，UI 原样透传。
    args: Vec<(&'static str, String)>,
}

impl SettingFailure {
    /// 「保存被**跳过**了」的三档（`SkipReason`）：只有码，原文与参数都空着。
    ///
    /// `code` 由 [`super::store::skip_code`] 给（那是它与 core 之间唯一的映射，用例逐个档位钉着）。
    /// 表外的裸码会退回「画码本身」——旧解码器对裸码也是这条兜底，行为没变。
    #[must_use]
    pub(crate) fn skipped(code: &'static str) -> Self {
        Self {
            code: Some(code),
            prose: String::new(),
            args: Vec::new(),
        }
    }

    /// **不是码**的一整句话（内存态设置桥没有文件路径 / 取不到 OS 熵）。原样上屏，不猜它是码。
    #[must_use]
    pub(crate) fn prose(text: impl Into<String>) -> Self {
        Self {
            code: None,
            prose: text.into(),
            args: Vec::new(),
        }
    }
}

impl From<&SettingError> for SettingFailure {
    /// core 的 `SettingError` → 三段。**零编解码**：core 给什么就装什么。
    fn from(error: &SettingError) -> Self {
        Self {
            code: Some(error.code()),
            prose: error.to_string(),
            args: error.args(),
        }
    }
}

/// `SkipReason` 三档 → **稳定码**（M479 的口径；`store.rs` 的 `skip_code` 是唯一调用点）。
pub(super) fn skip_of(code: &str) -> Option<Key> {
    lookup(SKIP_TABLE, code)
}

/// `SettingError` 的码 → 目录 key（M484）。
fn error_of(code: &str) -> Option<Key> {
    lookup(ERROR_TABLE, code)
}

fn lookup(table: &'static [(&'static str, Key)], code: &str) -> Option<Key> {
    table
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, key)| *key)
}

/// 认识的码 → 目录 key（两张表合起来查）。
pub(super) fn of(code: &str) -> Option<Key> {
    skip_of(code).or_else(|| error_of(code))
}

/// 界面上那一整行回执（`SaveNotice::Failed` 的画法）：`SettingsAiRefused` 的 `{reason}` 槽。
///
/// 为什么把这句**拼装**也放在本模块：`view.rs` 的 `notice_line` 是唯一调用点，而它活在控件树里、
/// 用例读不回来（AI 组没有下载段那个 `marker` 装置）。把「模板 + reason」这一段抽成纯函数之后，
/// 用例能断言**画出去的那句话**（英文侧零 CJK、两侧不同），而不只是断言表里有条 key。
pub(super) fn refused_line(catalog: Catalog, failure: &SettingFailure) -> String {
    let reason = reason(catalog, failure);
    catalog.render(Key::SettingsAiRefused, &[("reason", reason.as_str())])
}

/// 一句「保存为什么没写盘」：认识的码按当前语言现求，认不出**画原文**（见模块头）。
///
/// 三条路：①码在接线表里 ⇒ 目录模板 + `args`；②码不在表里（core 加了第十七条而这里没接线）⇒
/// core 的原文；③压根没有码（内存态桥那句原话 / 取不到熵）⇒ 那句原话。**任何一条都不画空白**：
/// 连原文都没有的裸码退回画码本身（旧解码器对裸码的兜底，逐字节不变）。
pub(crate) fn reason(catalog: Catalog, failure: &SettingFailure) -> String {
    let Some(key) = failure.code.and_then(of) else {
        // 认不出码 ⇒ 画 core 的原文（错误场景画白比画中文更糟；这条与设置行「认不出画空」不同）。
        return if failure.prose.is_empty() {
            failure.code.unwrap_or_default().to_string()
        } else {
            failure.prose.clone()
        };
    };
    let pairs: Vec<(&str, &str)> = failure
        .args
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    catalog.render(key, &pairs)
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;

// M486：`IO_CODES` ↔ 接线表 ↔ 目录的四面对账。单开一个文件是因为 `keys_tests.rs` 贴着 400 行红线。
#[cfg(test)]
#[path = "keys_io_tests.rs"]
mod io_tests;
