//! 视图模型：**presenter 快照 → 页面要画的东西**的唯一转换产物。
//!
//! ## 为什么页面不直接吃 presenter 的快照
//!
//! 页面层（`pages/*`）要能用**两套数据源**喂同一个渲染函数：
//!
//! | 数据源 | 谁转 | 用途 |
//! |---|---|---|
//! | presenter 的 `AppState` 快照 | `app/view.rs` 的自由函数 `model(&AppState, width, forced)` | 产品运行时的真页面 |
//! | `pages/instances/data.rs` 的演示条目 | [`crate::pages::demo_model`] | M84 骨架图的可复现基线、`pages_demo` example |
//!
//! 如果页面直接读 `InstanceSummary`，演示数据就得先伪造成 `InstanceSummary`（含 core 语义字段），
//! 基线图会跟着业务 DTO 的每次改动漂。所以中间加一层**纯展示字段**的模型：它只含「要画什么」。
//!
//! 文本都是 `String`/`&'static str`，没有框架类型——这一层可以纯单测（见 `pages/tests.rs`）。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::InstanceSource;
use unlucky_presenter::router::NavSection;

use crate::app::components::interaction::Interaction;

use super::content::Content;
use super::logs::Logs;
use super::update::Update;
use super::{Download, Screen};

/// 实例列表的一行（`ListItem` 的槽位：overline = 来源角标 / 运行状态，headline = 名字，supporting = 版本）。
///
/// ## 来源为什么在 overline 而不在 `supporting` 行尾（M656）
///
/// min 窗口（880×560）的磁贴 Medium 只有 4 列，每格文本区 **93px**（页面实收 832 宽 ⇒ 可用 696；
/// 格宽 165 − pad 32 − icon 24 − gap 16）；`1.21.1 · NeoForge 21.1.172`
/// 本身就 **178px**，再拼一个「· 官方启动器」只会把来源推到裁切线外（M646 做的能力在最小窗口
/// 看不见）。所以来源改成**独立一行**的短角标，与运行状态共用 overline 槽位：来源在前（窄窗先
/// 看到它），状态在后。`supporting` 只留「版本 · 加载器」。
///
/// 这一行**不按宽度分支**：只要来源不是本启动器，角标在任何宽度都在。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// 实例 id（点行 → `Route::Detail(id)`）
    pub id: String,
    /// 显示名
    pub name: String,
    /// 副文案（`1.20.4 · Fabric 0.16.5`）
    pub supporting: String,
    /// 行上方的 overline（`None` = 两行项）：`来源角标 [· 运行状态]`，由视图层拼成一整句。
    ///
    /// 例：`官方` / `其他 · 运行中 · pid 1234`。来源角标用**短词**（与筛选 chip 同一批），
    /// 完整说法留在详情页的 SOURCE 卡。
    pub overline: Option<String>,
    /// 来源（M646）：来源筛选读它；非本启动器的行由视图层拼出 `overline` 里的角标。
    pub source: InstanceSource,
}

/// 元信息卡：标签 + 值（`VERSION` / `Fabric 0.16.5`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// 卡片上排的标签（`LabelMedium`）
    pub label: String,
    /// 卡片下排的值（`BodyMedium`）
    pub value: String,
}

/// 详情列要画的东西。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    /// 实例 id（启动/停止命令要用它）
    pub id: String,
    /// 标题（`TitleLarge`）
    pub name: String,
    /// 标题下的一行（`BodySmall`）
    pub subtitle: String,
    /// 元信息网格（顺序 = 展示顺序；列数仍由 `layout::meta_columns` 决定）
    pub meta: Vec<Meta>,
    /// 正文档（演示数据有；真实快照没有对应字段时为 `None`）
    pub note: Option<String>,
    /// 运行状态行（`None` = 空闲，不占版面）
    pub status: Option<String>,
    /// 「Play」可用
    pub can_launch: bool,
    /// 「Stop」可用
    pub can_stop: bool,
    /// 启动参数区的只读事实（M157）
    pub launch: LaunchFacts,
    /// 所属根的目录（M646；**只展示**，`None` = 不画这一行）。
    pub root_path: Option<String>,
}

/// 启动参数区（M157）的**只读事实**：门槛、生效值、三态词表。
///
/// 可编辑的值不在这里——它们在页面状态 [`super::instances::LaunchForm`]（由 `App` 持有）。
/// 这样「每来一条事件就重建视图模型」不会把用户正在输入的内容冲掉。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchFacts {
    /// 这个版本能不能下发 `--graphicsBackend`（core 的版本门槛判定）。
    pub allowed: bool,
    /// 判定依据的游戏版本（提示文案里给出）。
    pub mc_version: String,
    /// 门槛的最低版本（`26.2-snapshot-2`；提示与测试共用一份来源）。
    pub min_version: String,
    /// 生效最大堆（三级回落之后）。
    pub memory_effective_mb: u32,
    /// 生效 Java（空 = 自动挑）。
    pub java_effective: String,
    /// 生效图形后端。
    pub backend_effective: String,
    /// 三态词表（`default` / `opengl` / `vulkan`）。
    pub options: Vec<String>,
}

/// 实例列表的**首屏三态**（M302）：区分「还没扫完」和「确实一个都没有」。
///
/// 页面**不许**用 `rows.is_empty()` 猜状态（复审 r1 P2-1 的假空态就是这么来的：冷启动首帧
/// 列表必然为空，猜出来就是「还没有实例」+ 一个导入 CTA，而那句话是假的）。
/// 真源是 presenter 的 `dto::InstancePhase`，转换只有 [`ScanPhase::of`] 一处。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScanPhase {
    /// 首个快照还没到 ⇒ 画占位（不写计数、不画空态 CTA）
    Scanning,
    /// 超时兜底 ⇒ 占位 + 可点的「重新扫描」
    Stalled,
    /// 收到过快照 ⇒ `rows` 就是真数据（可能是空，那才轮到「还没有实例」）
    #[default]
    Ready,
}

impl ScanPhase {
    /// presenter 的快照位 → 页面三态（**唯一**转换点，`app/view.rs` 只调它）。
    ///
    /// 默认值 `Ready` 是故意的：演示数据 / 空壳模型（`Model::new`）没有「正在扫」这回事，
    /// 它们必须保持改前的行为（`pages/tests.rs` 的构图用例都从空壳起步）。
    #[must_use]
    pub fn of(phase: unlucky_presenter::dto::InstancePhase) -> Self {
        match phase {
            unlucky_presenter::dto::InstancePhase::Scanning => Self::Scanning,
            unlucky_presenter::dto::InstancePhase::Stalled => Self::Stalled,
            unlucky_presenter::dto::InstancePhase::Ready => Self::Ready,
        }
    }
}

/// 实例页要画的东西。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Instances {
    /// 列表列（顺序稳定 = 实例列表顺序）
    pub rows: Vec<Row>,
    /// 当前选中的实例详情（`None` = 没选中 → 空态）
    pub detail: Option<Detail>,
    /// 首屏三态（M302）：只有 `Ready` 才允许把「零行」解释成「还没有实例」
    pub scan: ScanPhase,
    /// 页头那颗「重新扫描」正处在**在飞**状态（M655）：已经派发，结果快照还没回来。
    ///
    /// 为什么不是 `scan` 的第四态：已就绪之后的重扫**故意**不把相位打回 `Scanning`
    /// （M302 r2：有数据的一屏不许退回占位），所以「在飞」只能由 UI 侧单独记一位。
    /// 页面只拿它画**页头那颗按钮**的禁用/忙碌态；清它的两个来源见
    /// `app/update/instances/rescan.rs`（快照落地 / 观察窗到期）。
    pub rescan_pending: bool,
    /// **还在退场的行**（M313）：已经不在这份模型的 `rows` 里，但淡出还没走完。
    ///
    /// 为什么数据要留在这里：`motion::rows::drawn(List::Instances)` 会吐出这些 id（退场行钉在
    /// 原位、可见度一路走 0），而它们的 `Row` 已经从 `rows` 里消失了——不留一份，那一路只能画
    /// 一个空壳。池子由 `app/view.rs::model` 在**同一次** update 里从快照重建（与下载页的
    /// `Download::leaving` 同一个做法）。
    pub leaving: Vec<Row>,
}

/// 一屏的视图模型。
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// 当前路由落在哪个页面上
    pub screen: Screen,
    /// 窗口宽度（**含外壳**：布局档位判据就是它）
    pub window_width: f32,
    /// 窗口高度（**含外壳**）。
    ///
    /// 只有「矮窗口要换版面」这一类判据用它（M161：内容库在低高度下不能把列表压扁）——
    /// 宽度档位仍只看 [`Self::window_width`]。
    pub window_height: f32,
    /// 导航轨高亮项（`None` = 没有高亮，如 AI 独立页）
    pub active: Option<NavSection>,
    /// 实例页的数据（其它三页还是占位视觉，不读）
    pub instances: Instances,
    /// 下载页的数据（M94：版本列表 / 选中 / 安装进度，全部来自 presenter 快照）
    pub download: Download,
    /// 日志页的数据（M95：presenter 快照 → 日志行 + 诊断结论，见 [`super::logs::Logs`]）。
    pub logs: Logs,
    /// 内容库页的数据（M109：检索条件 / 命中项 / 装入闸门，见 [`super::content`]）。
    pub content: Content,
    /// 自更新的展示状态（M159：设置页「更新」区 + 顶部提示条，见 [`super::update`]）。
    pub update: Update,
    /// **设置组快照**（M201）：presenter 的 `CoreEvent::SettingsChanged` 回流的那一份
    /// （`AppState::settings_groups`，由 `presenter::host::settings::groups` 产出）。
    ///
    /// 谁填：`app/view.rs` 的 `model()`（`state.settings_groups.clone()`）。用途只有一处——
    /// 设置页各组的 `body` 按 schema 键从它里面 `dto::find_row` 取**当前值**，画成可改的控件；
    /// 写回走 `AppCommand::SetSetting`，落盘后 host 重新发一次 `SettingsChanged` ⇒ 这里换新的一份。
    ///
    /// 为什么放在 `Model` 而不是别处：它就是「这一帧要画的设置值」，与 `update` 同一条形状
    /// （页面只认 `Model`，presenter 的快照不直接进页面层）。
    pub settings: Vec<unlucky_presenter::dto::SettingGroupView>,
    /// 界面语言（M106）：页面文案走 i18n key，语言由 app 层决定后灌进来。
    ///
    /// 谁填：`app/state.rs` 的 `App::refresh_view`（`LangState::lang()` → `view::model(..)`），
    /// 即「用户档位 / 系统 locale → 生效语言」这条链的结论。**不是**基线值：M95 以前这里是
    /// `Lang::En` 占位，M106 之后中文系统上灌进来的是 `Lang::ZhCn`。
    pub lang: Lang,
    /// 本地 Mod（M224）：详情页 MODS 区的列表 / 启停（见 [`super::instances::Mods`]）。
    ///
    /// 谁填：`app/view/instances.rs` 的 `mods_of`（presenter 的 `AppState::mods` → 展示字段）。
    /// 空态（不在详情页 / 还没请求）是 `Mods::default()`，页面不画这一区。
    pub mods: super::instances::Mods,
    /// 存档 / 截图（M235）：详情页 SAVES 区的只读列表（见 [`super::instances::Saves`]）。
    ///
    /// 谁填：`app/view/instances.rs` 的 `saves_of`（presenter 的 `AppState::saves` → 展示字段）。
    /// 空态（不在详情页 / 还没请求）是 `Saves::default()`，页面照旧画这一次请求前的样子。
    pub saves: super::instances::Saves,
    /// 取证用的强制交互态（`--force-state`）：`Some` 时页面里的控件按该态画。
    ///
    /// M90 r2（P3-1）之前这个开关只作用到 `shell` 回退路径，产品页是**静默失效**的；
    /// 现在由 `app/view.rs` 把 `cli::ForcedState` 翻成 `Interaction` 灌进模型。
    pub forced: Option<Interaction>,
}

impl Model {
    /// 空模型（只有外壳参数，页面数据全空）——窄窗退化与空态的构造入口。
    pub fn new(
        screen: Screen,
        window_width: f32,
        window_height: f32,
        active: Option<NavSection>,
    ) -> Self {
        Self {
            screen,
            window_width,
            window_height,
            active,
            instances: Instances::default(),
            download: Download::loading(),
            logs: Logs::default(),
            // 演示模型也从这个空壳起步（`demo_model` 再按页面填数据）
            content: super::content::demo(unlucky_presenter::dto::ContentKind::Mod, Lang::En),
            update: Update::default(),
            // 空快照 = 这一帧没有设置数据（harness / `pages_demo`；`demo_model` 也不伪造一份，
            // 见 `pages/settings/download.rs` 的「没有快照就画演示行」）。
            settings: Vec::new(),
            mods: super::instances::Mods::default(),
            saves: super::instances::Saves::default(),
            lang: Lang::En,
            forced: None,
        }
    }
}
