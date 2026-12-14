//! 消息目录：`Key` 枚举 + 中英两套常量表 + 取词 / 占位符渲染 / 缺译诊断。
//!
//! ## 为什么 key 是枚举而不是字符串
//!
//! 字符串 key（`"nav.instances"`）拼错了编译器一声不响，运行时才知道——本仓的说法是「运行时静默回落」。
//! 枚举 key 把这类错误前移到**编译期**：`Key::NavInstance`（真名是 `NavInstances`）直接
//! `error[E0599]`，不可能跑到运行时。
//!
//! **这里没有守卫测试**：曾经写过一个 `compile_fail` 文档测试想守这条，但复审实测它对
//! 「把 `Key` 换成字符串包装类型」这类变异仍然全绿——它守的是「这段代码编译不过」，而不是
//! 「编译期校验还在」。说不清真假的守卫比没有更糟，所以删了；这条纪律只靠枚举这个事实本身。
//!
//! ## 为什么两套译文写在**同一行**
//!
//! ```ignore
//! NavInstances => ("Instances", "实例"),
//! ```
//!
//! 一行就是「一个 key 的全部语言」。于是「加了 key 忘了译文」在结构上不可能发生——这比「运行时发现
//! 缺译再诊断」更强。缺译诊断（[`Catalog::diagnose`]）因此有两个真实用途：
//!
//! 1. **注入目录**：后续 mission 用 [`Catalog::from_entries`] 加第三套（繁体 / 更多语言）时，
//!    表格是手写的，缺条目的风险回来了；
//! 2. **回归守门**：万一有人把这张表改回「两套各写一遍」，[`Catalog::missing`] 的守卫测试立刻红。
//!
//! ## 按域拆开（M99 `SETTINGSFRAME`）
//!
//! 条目表原先整张写在本文件里，而**设置页正文接下来由四条 mission 并行接**（java / download /
//! language+appearance / ai+about），每条都要往这张表里加一批 key——同一张表就是四条线的冲突点。
//! 现在一个域一个文件（`catalog/<域>.rs`），本文件只留：`catalog!` 宏、装配链、[`Catalog`] 与对外 API。
//!
//! | 文件 | 域 | 谁会长它 |
//! |---|---|---|
//! | [`nav`] / [`instances`] / [`loader`] / [`launch`] / [`font`] / [`core_text`] | 页面与运行时文案 | 各自页面 |
//! | [`download`] / [`logs`] | 下载页 / 日志页（M94 / M95） | 那两页 |
//! | `settings/`（`general` / `appearance` / `java` / `download` / `ai`） | 设置页，**一个分组一个文件** | 设置页四条线 |
//! | [`general`] | 设置页 General 分组的**真控件**文案（语言选择器三档 + 主题/启动页/关闭三行） | M106 `I18NFOLLOW`（挂在链尾，既有顺序不动） |
//! | [`diagnose`] + [`diagnose_keys`] | 64 条诊断规则的标题/提示（128 条）与 rule id→key 接线 | M392 `DIAGI18N`（挂在链尾） |
//!
#![doc = include_str!("catalog/domain_shape.md")]
//!
//! ### 拆开之后仍然只有一个真相源
//!
//! 装配顺序写在下面那条调用里，**它等于 `Key` 的声明顺序**；[`golden`] 把拆分前那份
//! `key -> (en, zh-CN)` 全量逐字节钉住（连顺序一起钉），所以「搬丢一条 / 两条互抄 / 顺序被调换」
//! 都会红。
//!
//! ## 缺译时给什么
//!
//! **不回落**（绝不拿另一种语言顶替，用户会看到「一半英文一半中文」的界面而不自知）：
//!
//! - [`Catalog::get`] → `None`（严格调用方用它）；
//! - [`Catalog::text`] → [`MISSING`]（`⟪missing⟫`，UI 上刺眼但一眼可辨）；
//! - [`Catalog::render`] → `⟪missing:KeyName⟫`（带上 key 名，方便照着日志补译）。
use crate::lang::Lang;
/// 缺译占位符（`text()` 的返回；故意刺眼——宁可难看，也不许静默顶替）。
pub const MISSING: &str = "⟪missing⟫";
/// 生成 `Key` 枚举 + 两套常量表（一行 = 一个 key 的全部语言）。
macro_rules! catalog {
    ($($variant:ident => ($en:literal, $zh:literal)),+ $(,)?) => {
        /// 可翻译文案的 key。**不存在时编译失败**（枚举变体名即契约）。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Key {
            $(
                #[doc = concat!("en: `", $en, "` / zh-CN: `", $zh, "`")]
                $variant,
            )+
        }

        impl Key {
            /// 全部 key（缺译诊断与完整性测试的遍历源）。
            pub const ALL: &'static [Key] = &[$(Key::$variant),+];
            /// 变体名（日志 / 缺译诊断里用来指认 key；不是文案）。
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Key::$variant => stringify!($variant),)+
                }
            }
        }

        const EN: &[(Key, &str)] = &[$((Key::$variant, $en)),+];
        const ZH_CN: &[(Key, &str)] = &[$((Key::$variant, $zh)),+];
    };
}

// --------------------------------------------------------------- 域装配

/// 链的终点：把累积起来的所有条目交给 [`catalog!`]，生成 `Key` 与两张表。
macro_rules! finish {
    ({ $($acc:tt)* }) => { catalog! { $($acc)* } };
}

mod account;
// K8 + M711：导入已有版本失败的 25 条码（12 条候选问题 + 11 条整次失败 + 2 条缺参码）。挂在链尾。
mod adopt_failure;
mod agent;
mod content;
mod content_detail;
mod content_failure;
mod content_link;
mod core_text;
// K6c：诊断包导出失败（四码）。挂在链尾（金表只追加）。
mod crash_bundle;
mod diagnose;
mod diagnose_keys;
mod download;
// M713 / M714：`{program}` / `{log_path}` / `{entry}` 与 update / install 字段级缺参码。挂在链尾。
mod field_missing;
mod font;
mod font_install;
mod general;
mod instances;
// K8：安装错误 + installer 处理器错误的 12 条码（尾段，挂在链尾）。
mod install_failure;
mod java_guard;
mod java_install;
// K7：Java / Termux 回退链与安装失败的稳定码（六类 + 四结局）。挂在链尾。
mod java_failure;
mod launch;
// K6a：启动失败链的 core 稳定码（装配 / 启动 / natives / 游戏 / 身份分支）。挂在链尾。
mod launch_failure;
mod loader;
mod logs;
// M707 + M711：本地 Mod 读写失败（6 码）+ 存档目录两条可达原因（2 码）+ 两条缺参码。挂在链尾。
mod mods_saves_failure;
mod nav;
// M697：启动联网开关（通用页皮肤 / 下载组预取 / 更新组适用范围）。挂在链尾。
mod net_startup;
mod pack_host;
mod pack_import;
mod pack_java;
mod pack_processor;
// M709：写路径三类可达失败 + 读/写缺参码。挂在链尾。
mod instance_missing;
mod saves_io_failure;
mod saves_write_prose;
mod settings;
mod settings_online;
mod settings_roots;
mod toast;
mod toast_m690;
mod update;
// K6b：自更新失败 17 个 kind 的通用句。挂在链尾（金表只追加）。
mod update_failure;

/// 金表（`Key::ALL` 的逐字节快照）。它是什么、抓得住什么、为什么按段拆开，
/// 全在 [`golden`] 的模块文档里；这里只留声明。
#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;
use account::account_entries;
use adopt_failure::{adopt_failure_entries, adopt_import_entries};
use agent::agent_entries;
use content::content_entries;
use content_detail::content_detail_entries;
use content_failure::content_failure_entries;
use content_link::content_link_entries;
use core_text::core_text_entries;
use crash_bundle::{crash_bundle_entries, crash_pm_entries};
use diagnose::diagnose_entries;
use download::{download_entries, version_entries};
use field_missing::{field_missing_entries, field_missing_m714_entries};
use font::font_entries;
use font_install::font_install_entries;
use general::general_entries;
use install_failure::install_failure_entries;
use instance_missing::instance_missing_entries;
use instances::instances_entries;
use java_failure::java_failure_entries;
use java_guard::java_guard_entries;
use java_install::java_install_entries;
use launch::{launch_entries, termination_entries};
use launch_failure::{launch_failure_entries, launch_instance_missing_entries, launch_pm_entries};
use loader::loader_entries;
use logs::logs_entries;
use mods_saves_failure::mods_saves_failure_entries;
use nav::nav_entries;
use net_startup::net_startup_entries;
use pack_host::pack_host_entries;
use pack_import::{pack_import_entries, pack_pm_entries};
use pack_java::pack_java_entries;
use pack_processor::pack_processor_entries;
use saves_io_failure::saves_io_failure_entries;
use saves_write_prose::saves_write_prose_entries;
use settings::{
    settings_accent_entries, settings_ai_entries, settings_appearance_entries,
    settings_bg_note_entries, settings_demo_label_entries, settings_download_entries,
    settings_general_entries, settings_java_entries, settings_window_startup_entries,
};
use toast::{
    toast_entries, toast_gates_entries, toast_instance_ops_entries, toast_notice_entries,
    toast_tail_entries,
};
use toast_m690::toast_m690_entries;
use update::update_entries;
use update_failure::{update_failure_entries, update_pm_entries};
use {settings_online::settings_online_entries, settings_roots::settings_roots_entries};
// 装配顺序 = `Key` 的声明顺序。**与拆分前逐条一致**，动它等于动 `Key` 的 `Ord` 与导出表顺序，
// 金表（`catalog/golden.rs`）会红。设置页那五个域按页面上的分组顺序排，中间三个现在是空的。
nav_entries! {
    instances_entries,
    loader_entries,
    launch_entries,
    font_entries,
    settings_general_entries,
    settings_appearance_entries,
    settings_java_entries,
    settings_download_entries,
    settings_ai_entries,
    core_text_entries,
    download_entries,
    logs_entries,
    agent_entries,
    general_entries,
    // M107：版本管理页的侧栏 / 搜索文案**追加在链尾**（金表只追加不重排，理由见
    // `catalog/download.rs` 里 `version_entries` 的文档）。M104 的 `agent_entries` 与 M106 的
    // `general_entries` 已经在 main 上占了链尾，所以本域排在它们**之后**：
    // `Key::ALL` 顺序 = 金表顺序 = 先 main 的全部域，再 version。
    version_entries,
    // M109：内容库页。与 M107 同一条纪律——本域排在 main 已占住的链尾**之后**，
    // 于是 `Key::ALL` 顺序 = 金表顺序 = 先 main 的全部域，再 version，最后 content。
    content_entries,
    // M114：账户页。同理**追加在 main 已占住的链尾之后**（先 content 再 account），
    // 金表只追加不重排。
    account_entries,
    // M159：自更新（设置页「更新」分组 + 顶部提示条）。同样只追加在链尾之后。
    update_entries,
    // M168：中文字体下载状态行（设置页 General 组）。同样只追加在链尾之后——
    // `catalog/font.rs` 那四条老文案在链中间，往那里追加会平移其后所有 key（金表整片红）。
    font_install_entries,
    // M250：强调色一族（设置页 Appearance 组的第一个控件）。同理追加在链尾——`appearance`
    // 那个域在链中间，往那里追加会平移其后所有 key（金表整片红）。
    settings_accent_entries,
    // M314：背景图两句自写诊断（外观页）。同上，挂在链尾。
    settings_bg_note_entries,
    // M314 r1：设置页六组「演示行」的**标签**（值仍是数据，不建 key）。同上，挂在链尾。
    settings_demo_label_entries,
    // M325：`pack import` 处理器汇总行那句「来源 {…}」的五个 Java 来源（P30 第 1 条）。
    // 逻辑上属于整合包域但那个域在链中间——挂链尾是为了不动 `Key::ALL` 的既有顺序（金表只追加）。
    pack_java_entries,
    // M328：整合包「加载器安装步骤」那一段（段头 / 汇总 / Java 来源行 / 单步两档 / 空态）。
    // 同理挂链尾——`content` 与 `pack_java` 已经占了既有的链尾位置。
    pack_processor_entries,
    // M331：启动前「Java 不符」的对话框（拦下时说的那几句话）。同上，挂在链尾。
    java_guard_entries,
    // M334：拦下对话框的第三个出口「下载 Java {major}」+ 发行版名。仍然挂在链尾（金表只追加）。
    java_install_entries,
    pack_host_entries,
    // M392：64 条诊断规则的标题/提示（`catalog/diagnose.rs`）；上面那些域已占住链尾位置，金表只追加不重排。
    diagnose_entries,
    // M671：外部结束（D10）三条文案。逻辑属启动域但在链中间，按纪律挂链尾。
    termination_entries,
    // M673：原生 Toast 句 + NoticeView 标题（横跨实例 / 启动 / 安装，任何一个既有域都在链中间）。
    // M731：贴到 400 行后按来源拆成五段（见 `catalog/toast/mod.rs` 的表格）；段序 = 拆分前单文件
    // 的声明顺序，条目逐字节未动，金表不变。
    toast_entries,
    toast_instance_ops_entries,
    toast_notice_entries,
    toast_gates_entries,
    toast_tail_entries,
    // M690：打开目录 / 启动参数 / 存档失败句（toast.rs 已贴 400 行，单开一段挂链尾）。
    toast_m690_entries,
    // M691：内容页检索 / 详情失败的原因句（码的产地是 core）。`content_entries` 在链中间，故挂链尾。
    content_failure_entries,
    pack_import_entries,
    // M697：启动联网三开关的文案。逻辑跨通用 / 下载 / 更新三域，按纪律挂链尾（金表只追加）。
    net_startup_entries,
    // K6c：诊断包导出失败四码。逻辑属启动失败弹窗（链中间），按纪律挂链尾。
    crash_bundle_entries,
    // K6a：启动失败链的稳定码（25 条码 + 看门狗两条子句）。同上，挂链尾（金表只追加）。
    launch_failure_entries,
    // K6b：自更新失败 17 个 kind 的通用句。同上，挂链尾（金表只追加）。
    update_failure_entries,
    // K7：Java / Termux 回退链与安装失败的十句。同上，挂链尾。
    java_failure_entries,
    // K8 + M711：导入已有版本失败的 25 条码（12 条候选问题 + 11 条整次失败 + 2 条缺参码）。同上，挂链尾。
    adopt_failure_entries,
    // M707 + M711：本地 Mod 读写失败（6 码）+ 存档目录两条可达原因（2 码）+ 两条缺参码。
    // 链尾顺序按序：`… → update_failure → java_failure → adopt_failure → mods_saves`。
    mods_saves_failure_entries,
    // K8：安装错误（6 码）+ installer 处理器错误（6 码）。同上，挂链尾（金表只追加）。
    install_failure_entries,
    // M709：写路径三类可达失败 + 读/写缺参码。同上，挂链尾。
    saves_io_failure_entries,
    // M712：四个域（launch / crash / update / pack）的缺参码；各域宏在链中间，按只追加纪律挂链尾。
    // M713：`{program}` / `{log_path}` / `{entry}` 的字段级缺参码（同样挂链尾）。
    // M714：update / install 四个字段级缺参码（单开一段，排在 M717 的 adopt 码之后）。
    // M717：显式 id 导入的两个失败码（`adopt_failure` 域在链中间，同样按只追加纪律挂链尾）。
    launch_pm_entries, crash_pm_entries, update_pm_entries, pack_pm_entries,
    field_missing_entries, adopt_import_entries, field_missing_m714_entries,
    // M725 / M730：内容详情页两颗外链按钮 + 存档写操作三句 + 实例缺参兜底两句（都按只追加挂链尾）。
    content_link_entries, saves_write_prose_entries, instance_missing_entries, content_detail_entries,
    settings_online_entries, launch_instance_missing_entries, settings_roots_entries,
    settings_window_startup_entries, finish,
    {}
}
/// 诊断规则的文案键接线表（M392）：`rule id` → (title, hint)。见 [`diagnose_keys`]。
pub use diagnose_keys::{diagnose_keys, diagnose_keys_from_cause, DiagnoseKeys};

/// 一套语言的目录（不可变；`Copy`，随手传值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Catalog {
    lang: Lang,
    entries: &'static [(Key, &'static str)],
}

impl Catalog {
    /// 内置目录。
    #[must_use]
    pub const fn of(lang: Lang) -> Catalog {
        let entries: &'static [(Key, &'static str)] = match lang {
            Lang::En => EN,
            Lang::ZhCn => ZH_CN,
        };
        Catalog { lang, entries }
    }

    /// 用外部表构造目录（给后续 mission 的第三套语言 / 测试注入用）。
    #[must_use]
    pub const fn from_entries(lang: Lang, entries: &'static [(Key, &'static str)]) -> Catalog {
        Catalog { lang, entries }
    }

    /// 这套目录是哪种语言。
    #[must_use]
    pub const fn lang(&self) -> Lang {
        self.lang
    }

    /// 严格取词：缺译就是 `None`（**不回落**到别的语言）。
    #[must_use]
    pub fn get(&self, key: Key) -> Option<&'static str> {
        self.entries
            .iter()
            .find(|(entry, _)| *entry == key)
            .map(|(_, text)| *text)
    }

    /// 这套目录的全部条目（声明顺序）。给导出 / 校对工具与完整性守门测试用。
    #[must_use]
    pub const fn entries(&self) -> &'static [(Key, &'static str)] {
        self.entries
    }

    /// 取词（UI 便利路径）：缺译返回 [`MISSING`]。
    #[must_use]
    pub fn text(&self, key: Key) -> &'static str {
        self.get(key).unwrap_or(MISSING)
    }

    /// 带变量的句子：把 `{name}` 换掉。
    ///
    /// 参数没给全时**占位符原样留在文案里**（`Launch failed (exit {code})`），不 panic、不猜空串——
    /// 缺参在截图上一眼可见，比静默变成 `exit ` 好查。
    #[must_use]
    pub fn render(&self, key: Key, args: &[(&str, &str)]) -> String {
        let Some(template) = self.get(key) else {
            return format!("⟪missing:{}⟫", key.name());
        };

        let mut out = template.to_owned();
        for (name, value) in args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    /// 缺译的 key（自带语言里从来是空；注入目录与回归守门才用得上）。
    #[must_use]
    pub fn missing(&self) -> Vec<Key> {
        Key::ALL
            .iter()
            .copied()
            .filter(|key| self.get(*key).is_none())
            .collect()
    }

    /// 人话诊断（`None` = 没有缺译）。一条缺译一行，附带英文原文当参考。
    #[must_use]
    pub fn diagnose(&self) -> Option<String> {
        let missing = self.missing();
        if missing.is_empty() {
            return None;
        }

        let mut out = format!("{} 缺 {} 条译文：", self.lang.tag(), missing.len());
        for key in missing {
            let reference = Catalog::of(Lang::En)
                .get(key)
                .map_or_else(|| "<en 也缺>".to_owned(), |text| format!("\"{text}\""));
            out.push_str(&format!("\n  - {} · en={reference}", key.name()));
        }
        Some(out)
    }
}

mod placeholders;
pub use placeholders::placeholders;
