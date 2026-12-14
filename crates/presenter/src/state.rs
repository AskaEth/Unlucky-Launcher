//! UI 状态与 reducer：UI 框架只负责渲染，所有状态变更都汇聚到 [`AppState::apply`]。
//!
//! 数据流向：mock/host 后端 → [`crate::dto::AppEvent`] 队列 → `apply` → 状态字段 → UI 属性。
//! 偏好项在 [`crate::prefs`] 里登记了持久化键名，core::setting 的 schema 落地后按这些键读写。

use crate::agent::AgentRail;
use crate::dialogs::DialogQueue;
use crate::dto::{
    // 主线（M105 的 `LoaderKind` / M113 的 `PackState`）与 M114 的 `AuthlibLoginView` 并集。
    AccountView,
    AdoptState,
    AuthlibLoginView,
    DeviceLoginView,
    DiagnosisReport,
    InstallProgressView,
    InstancePhase,
    InstanceSummary,
    JavaPageView,
    LaunchFinished,
    LoaderKind,
    LogLine,
    LogSession,
    NoticeView,
    PackState,
    SettingGroupView,
    UpdateView,
    VersionSummary,
};
use crate::prefs::UiPrefs;
// 内容库的视图态与其 DTO 放一起（`dto/content.rs`），路径 `state::ContentState` 不变。
pub use crate::dto::ContentState;
use crate::router::{AiPanelMode, Route, Router};
use crate::toast::ToastCenter;
use crate::wizard::WizardState;

// 账户/登录状态（倒计时、上屏前二次脱敏）拆在 `state/accounts.rs`，守 400 行硬线。
//
// `AiSession` 不再存在：M104 把它换成了 `crate::agent::AgentRail`（agent 栏的视图模型），
// 所以这里没有 `mod ai;` / `pub use ai::AiSession;`——M114 r1 曾把旧结构搬到 `state/ai.rs`，
// 该文件已随 rebase 删除，**以 main 的 agent 契约为准**。
mod accounts;
// M223：AI 栏的事件投递与可见性（纯搬移，守 400 行硬线）
mod agent;
mod live;
// M546: 事件落地（`apply` / `apply_core`，纯搬移）
mod reduce;
// M224: 本地 Mod 列表与启停的视图态（状态落地 + 在飞标记）
mod mods;
// M235: 实例存档 / 截图的只读快照（状态落地 + 迟到丢弃）
mod saves;
mod tiles;

pub use live::MAX_LIVE_LINES;
pub use log_view::LogView;
pub use mods::ModsState;
pub use saves::{RenameDraft, SavesOp, SavesState};
pub use tiles::{grid_positions, TileCell};

/// 一份加载器版本清单查询的结果（`Ok` = 最新在前；`Err` = 人读原因）。
pub type LoaderVersions = Result<Vec<String>, String>;

/// 应用全局状态。
#[derive(Debug)]
pub struct AppState {
    /// UI 偏好（记忆项）
    pub prefs: UiPrefs,
    /// 导航栈
    pub router: Router,
    /// 实例列表快照
    pub instances: Vec<InstanceSummary>,
    /// 实例列表的**首屏三态**（M302）：`Scanning`（初值，首个快照还没到）/ `Stalled`（超时兜底）/
    /// `Ready`（收到过快照）。
    ///
    /// 为什么不从 `instances.is_empty()` 推：扫盘搬进后台线程之后，首帧拿到的必然是一个空
    /// `Vec`——那和「确实零实例」长得一模一样，用它去猜就会把「还没扫完」画成「还没有实例」
    /// （复审 r1 P2-1 的假空态）。真源必须是 host 自己报的这一位。
    pub instances_phase: InstancePhase,
    /// 当前分类的版本列表
    pub versions: Vec<VersionSummary>,
    /// 日志会话列表
    pub log_sessions: Vec<LogSession>,
    /// 当前会话日志行
    pub log_lines: Vec<LogLine>,
    /// 最近一次诊断结论
    pub diagnosis: Option<DiagnosisReport>,
    /// 选中的日志会话
    pub selected_session: Option<String>,
    /// AI 会话状态（右侧栏与独立页共享同一份，切换不丢）
    pub ai: AgentRail,
    /// 对话框队列（一次一条）
    pub dialogs: DialogQueue,
    /// Toast 中心
    pub toasts: ToastCenter,
    /// 实例页搜索词
    pub instance_query: String,
    /// 下载页「仅已装」过滤
    pub installed_only: bool,
    /// 下载页版本号筛选词
    pub download_query: String,
    /// 账户列表（三轨统一视图；凭据不在其中）
    pub accounts: Vec<AccountView>,
    /// 微软登录状态
    pub device_login: DeviceLoginView,
    /// 第三方轨（authlib-injector）登录/校验状态
    pub authlib_login: AuthlibLoginView,
    /// 设备码等待态的开始时刻（倒计时；`None` = 没有在等）
    pub device_login_started: Option<std::time::Instant>,
    /// 账户页横幅（一次性操作结果；页面渲染后由用户关掉）
    pub account_notice: Option<crate::dto::AccountNotice>,
    /// Java 页快照（发行版 / 回退链 / 运行时）
    pub java: JavaPageView,
    /// 安装进度（None = 没有安装任务）
    pub install: Option<InstallProgressView>,
    /// 用户取消安装的**次数**（M105）：每次 `CoreEvent::InstallCancelled` +1。
    ///
    /// 只是信号，不带文案：app 层比对前后值决定「要不要弹一条 i18n Toast」，
    /// 于是取消提示和页面用同一种语言（复审 P2-2）。
    pub install_cancelled: u64,
    /// 启动收尾次数（M161，每次 `LaunchFinished` +1）：与 `install_cancelled` 同一条纪律——
    /// presenter 只发信号，文案由 app 层按 i18n key 现求。
    pub launch_ends: u64,
    /// 最近一次启动收尾的结构（结局 + 退出码 + 失败阶段；文案在 app 层求）。
    pub last_launch_end: Option<Box<LaunchFinished>>,
    /// 启动被**拦下**的事件态（M331：Java 不符且用户没显式指定，根本没受理进程）。
    ///
    /// 与 `launch_ends` 是两件事（拦下 ≠ 失败），所以分成两个域；形状与读写收在
    /// [`LaunchGuard`]（`state/launch_guard.rs`），本文件只留这一个字段。
    pub launch_guard: LaunchGuard,
    /// 加载器版本清单（下载页「安装选项」的下拉；M105）
    ///
    /// 两段键：外层是加载器的**稳定 id**（`LoaderKind::as_str`，`LoaderKind` 没派生 `Hash`，
    /// 而 `as_str` 本来就是它在 CLI/GUI 两边的身份），内层是原版版本。
    /// **原版版本进键**，所以切到另一个 MC 版本时拿到的是另一条缓存，
    /// 不会把 A 版本的 Fabric 列表挂到 B 版本下面（M105 复审的硬要求）。
    /// 值是 `Result`：「取不到」与「官方没有版本」是两件事，前者要在页面上说清原因
    /// （并禁掉确认），不许显示成空列表。
    pub loader_versions:
        std::collections::HashMap<&'static str, std::collections::HashMap<String, LoaderVersions>>,
    /// 设置分组（设置页右栏）
    pub settings_groups: Vec<SettingGroupView>,
    /// 当前选中的设置分组（download / java / data / ai / mcp）
    pub settings_tab: String,
    /// 横幅通知
    pub notices: Vec<NoticeView>,
    /// 自更新（M159）：检查结论 / 就位状态 / 是否已拒绝（提示条与设置页共用）
    pub update: UpdateView,
    /// 新建实例向导
    pub wizard: WizardState,
    /// 页面当前正在实时尾随的那一场（M644：所有在跑会话的集合在 [`LogView`] 的 `live` 里，
    /// 这一位只表示「正文此刻跟着谁」；`None` = 页面不在实时尾随）
    pub live_session: Option<String>,
    /// 日志正文的视图归属（M459；M644 多实例按会话 id 键化）：历史视图位 + 被挡住的会话集合
    /// + 全部在跑会话，判据见 [`LogView`]
    pub log_view: LogView,
    /// 内容库（M109）：条件 / 结果 / 请求态
    pub content: ContentState,
    /// 整合包导入/导出：进度 / 结果 / 探测诊断 / 导出预检（M113）
    pub pack: PackState,
    /// 导入已有版本（M223）：扫描 / 预检 / 失败 / 完成（**只装事件态**，表单在页面本地态）
    pub adopt: AdoptState,
    /// 本地 Mod（M224）：当前实例的快照 / 失败 / 在飞启停
    pub mods: ModsState,
    /// 实例存档 / 截图（M235）：当前实例的只读快照 / 失败（可重试）
    pub saves: SavesState,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// 空状态（数据由后端事件填充，P0 是 mock）。
    pub fn new() -> Self {
        Self {
            prefs: UiPrefs::default(),
            router: Router::new(),
            instances: Vec::new(),
            instances_phase: InstancePhase::Scanning,
            versions: Vec::new(),
            log_sessions: Vec::new(),
            log_lines: Vec::new(),
            diagnosis: None,
            selected_session: None,
            ai: AgentRail::new(),
            dialogs: DialogQueue::new(),
            toasts: ToastCenter::new(),
            instance_query: String::new(),
            installed_only: false,
            download_query: String::new(),
            accounts: Vec::new(),
            device_login: DeviceLoginView::new(),
            authlib_login: AuthlibLoginView::new(),
            device_login_started: None,
            account_notice: None,
            java: JavaPageView::new(),
            install: None,
            install_cancelled: 0,
            launch_ends: 0,
            last_launch_end: None,
            launch_guard: LaunchGuard::default(),
            loader_versions: std::collections::HashMap::new(),
            settings_groups: Vec::new(),
            settings_tab: "download".to_string(),
            notices: Vec::new(),
            update: UpdateView::default(),
            wizard: WizardState::new(),
            live_session: None,
            log_view: LogView::default(),
            content: ContentState::default(),
            pack: PackState::default(),
            adopt: AdoptState::default(),
            mods: ModsState::default(),
            saves: SavesState::default(),
        }
    }

    /// 某 (加载器, 原版版本) 的加载器版本清单。
    ///
    /// `None` = 还没查过（页面据此派一次 `AppCommand::ListLoaderVersions` 并显示「正在获取…」）；
    /// `Some(Err(..))` = 查过但拿不到（页面显示具名原因并**禁掉确认**）。
    #[must_use]
    pub fn loader_versions_for(
        &self,
        kind: LoaderKind,
        mc_version: &str,
    ) -> Option<&LoaderVersions> {
        self.loader_versions.get(kind.as_str())?.get(mc_version)
    }

    /// 当前页面。
    pub fn route(&self) -> &Route {
        self.router.route()
    }

    /// 跳转（一级页替换、子页面压栈；去 AI 独立页时自动展开 AI 栏偏好）。
    pub fn navigate(&mut self, route: Route) {
        if route == Route::Agent {
            self.prefs.ai_collapsed = false;
            // 用户正在看 AI 页：攒下的未读立刻算已读（红点不该在眼前亮着）
            self.ai.mark_read();
        }
        self.router.navigate(route);
    }

    /// 回退一层。
    pub fn back(&mut self) -> bool {
        self.router.back()
    }

    /// AI 栏当前形态（跟着路由走）。
    pub fn ai_mode(&self) -> AiPanelMode {
        self.router.ai_mode()
    }

    /// 折叠/展开导航栏。
    pub fn toggle_nav(&mut self) {
        self.prefs.nav_collapsed = !self.prefs.nav_collapsed;
    }

    /// 折叠/展开 AI 栏；若正处在独立页形态则先收回侧栏。
    pub fn toggle_ai(&mut self) {
        if self.route() == &Route::Agent {
            self.router.back();
            self.prefs.ai_collapsed = false;
            return;
        }
        self.prefs.ai_collapsed = !self.prefs.ai_collapsed;
        if !self.prefs.ai_collapsed {
            // 展开常驻栏 = 用户在看它
            self.ai.mark_read();
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

mod content;
mod launch_guard;
mod log_view;
// M672：收尾后的页面发起交接（`log_view.rs` 贴 400 行硬线，落点拆文件）。
mod log_view_handoff;

pub use launch_guard::LaunchGuard;

#[cfg(test)]
mod content_tests;
