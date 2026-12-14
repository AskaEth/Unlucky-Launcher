//! Mod 列表 / 启停的**视图形状**（从 `dto/mods.rs` 拆出：那边已 399 行，加码表前先拆）。
//!
//! 契约与文案纪律见父模块文档：结构不带人读散文，失败句走 [`Reason`]（码 + 参数），
//! 由 app 层按 i18n key 现求。

use serde::{Deserialize, Serialize};

use crate::dto::{InstanceId, Reason};

/// 列表里的一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModEntryView {
    /// 磁盘文件名（含 `.disabled` / `.old`，UI 的开关消息原样带回去）。
    pub file: String,
    /// 展示名（去掉两个后缀）。
    pub name: String,
    /// 是否启用。
    pub enabled: bool,
    /// 字节数（UI 自己格式化，不在这里拼 "1.2 MiB"）。
    pub bytes: u64,
    /// 是否带 `.old`（旧版本残留，只展示不清理）。
    pub old: bool,
}

/// 没列出来的一条（UI 只需计数 + 一句"为什么"）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModSkipView {
    /// 文件名。
    pub file: String,
    /// 跳过原因（结构，不翻译）。
    pub reason: ModSkipKind,
}

/// 跳过的原因（与 core 的 `addon::mods::SkipReason` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModSkipKind {
    /// 符号链接（不跟随）。
    SymbolicLink,
    /// 不是普通文件（目录 / 设备）。
    NotAFile,
    /// 名字过不了路径规则。
    UnsafeName,
    /// 元数据读不出来。
    Unreadable,
}

/// 一次列目录的完整快照（**整体替换**，不做增量）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModListView {
    /// 实例 id
    pub instance: InstanceId,
    /// 被列的 `mods/` 目录（绝对路径，UI 的"打开文件夹"用）。
    pub dir: String,
    /// 目录存不存在（`false` = 这个实例还没装过 mod）。
    pub exists: bool,
    /// 列表（按展示名排序）。
    pub entries: Vec<ModEntryView>,
    /// 跳过条目。
    pub skipped: Vec<ModSkipView>,
    /// 这一份快照采样的时刻，游戏是否在该实例上运行（运行中开关只读）。
    pub running: bool,
    /// 采样时的实例快照里有没有这个实例（`false` = 实例被删了，页面该退回列表）。
    pub known: bool,
    /// 重复 / 前置的报告（M312）。**默认空**：老快照反序列化回来时不会因为缺这一段而炸。
    #[serde(default)]
    pub problems: ModProblemView,
}

/// 重复 mod 与前置问题的报告（M312 · MODDUP）。
///
/// 与 [`ModListView`] 同一个纪律：**结构 + 原文，不拼中文**。页面按 i18n key 现求文案，
/// 所以这里没有一个字是给人读的成品句子。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ModProblemView {
    /// 同一个 modid 装了多份不同版本（问题）。
    pub duplicates: Vec<ModDuplicateView>,
    /// 必需前置没装（问题）。
    pub missing: Vec<ModPrerequisiteView>,
    /// 必需前置装了、但版本区间判不了（**不是问题**，只作提示）。
    pub unverifiable: Vec<ModPrerequisiteView>,
    /// 可选前置没装（作者说"推荐"，缺失不影响启动）。
    pub optional: Vec<ModPrerequisiteView>,
    /// 元数据读不出来的文件数（"这份报告少看了几个文件"要直说）。
    pub opaque: usize,
}

impl ModProblemView {
    /// 问题的条数（重复组数 + 必需缺失项数）——UI 的计数徽标用。
    #[must_use]
    pub fn problem_count(&self) -> usize {
        self.duplicates.len() + self.missing.len()
    }

    /// 有没有问题（重复 + 必需缺失）。
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.duplicates.is_empty() && self.missing.is_empty()
    }

    /// 某个文件是不是某一族重复里**建议保留**的那一份。
    #[must_use]
    pub fn is_kept(&self, file: &str) -> bool {
        self.duplicates.iter().any(|group| group.keep == file)
    }

    /// 某个文件属于哪一族重复（`None` = 不重复）。
    #[must_use]
    pub fn duplicate_of(&self, file: &str) -> Option<&ModDuplicateView> {
        self.duplicates
            .iter()
            .find(|group| group.copies.iter().any(|copy| copy.file == file))
    }
}

/// 一族的重复（同一个 modid 的多份安装）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModDuplicateView {
    /// modid（小写）。
    pub id: String,
    /// 展示名。
    pub display: String,
    /// 建议保留的磁盘文件名。
    pub keep: String,
    /// 建议保留那一份的版本。
    pub keep_version: Option<String>,
    /// 全部副本（含建议保留的那一份，新的在前）。
    pub copies: Vec<ModCopyView>,
}

/// 重复族里的一份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModCopyView {
    /// 磁盘文件名。
    pub file: String,
    /// 版本（读不出时为 `None`）。
    pub version: Option<String>,
    /// 是否启用。
    pub enabled: bool,
}

/// 一条前置的事（缺失 / 判不了 / 可选缺失）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModPrerequisiteView {
    /// 前置的 modid。
    pub id: String,
    /// 声明的版本范围原文。
    pub range: Option<String>,
    /// 盘上那一份的版本（"装了但判不了"才有）。
    pub installed_version: Option<String>,
    /// 谁声明了它（磁盘文件名）。
    pub required_by: Vec<String>,
}

impl ModListView {
    /// 启用中的条数。
    #[must_use]
    pub fn enabled_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.enabled).count()
    }

    /// 禁用中的条数。
    #[must_use]
    pub fn disabled_count(&self) -> usize {
        self.entries.len() - self.enabled_count()
    }
}

/// 一次启停失败的具名原因（app 按 key 现求文案）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFailureView {
    /// 实例 id（迟到/串台的结果靠它判）。
    pub instance: InstanceId,
    /// 涉及的文件（列表里没有时为空串）。
    pub file: String,
    /// 失败大类。
    pub kind: ModFailureKind,
    /// 底层原文（OS 错误 / 路径细节）。**M679 起只进日志/诊断，不上屏**：页面与 Toast 都读
    /// [`Self::reason`]。保留这一格是为了老事件反序列化与排障。
    pub detail: String,
    /// M679：失败句子（码 + 参数，句子在 `crates/i18n/src/catalog/mods_saves_failure.rs`）。
    ///
    /// 页内红字与 `refresh.rs` 的 Toast **读同一格**；`None` 只可能是老快照（字段缺失）——
    /// 那时 UI 退回 `detail` 并打一行 diag，不静默空白。
    ///
    /// `Box`：`Reason` 自带一个 `String` + `Vec`（约 70 字节），直接内嵌会把
    /// `Result<_, ModFailureView>` 的 `Err` 变体撑过 clippy 的 128 字节阈值
    /// （`result_large_err`）——视图本来就在失败路径上构造成一次，堆分配不影响热路径。
    #[serde(default)]
    pub reason: Option<Box<Reason>>,
}

/// 失败大类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModFailureKind {
    /// 文件名不是裸文件名。
    UnsafeName,
    /// `mods/` 不可用（不存在 / 符号链接 / 不是目录 / 读不了）。
    ModsDirUnusable,
    /// 文件不在了。
    NotFound,
    /// 目标不是普通文件。
    NotARegularFile,
    /// 目标名已被占用（不覆盖）。
    Collision,
    /// 改名失败。
    Rename,
    /// 实例不在了（快照里找不到），或隔离档位派生不出运行目录。
    InstanceUnavailable,
    /// 游戏正在这个实例上运行（host 侧主动挡：Windows 上 rename 会失败，别让用户猜）。
    Running,
}
