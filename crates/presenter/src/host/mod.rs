//! 真实后端：把 core（game/launch/install/auth/java/diagnose/setting）装配成 GUI 的 host。
//!
//! 边界：本模块是**整个 presenter crate 里唯一**允许 `use unlucky_core::…` 的地方（连同
//! `settings_bridge`）；出口只有 [`crate::dto`] 的快照/事件。线程模型：
//!
//! ```text
//! dispatch(AppCommand) ──► 立即动作（读盘/写设置）或 spawn 后台线程
//! 后台线程 ──HostTask──► rx ──tick()──► CoreEvent ──► state.apply()
//! tick() 另外每 ~600ms 尾随一次**所有**运行中会话的 JSONL（实时日志滚动；M672 逐会话游标）
//! ```
//!
//! AI 对话暂时仍由 [`MockBackend`] 提供脚本回复（agent 的 GUI host 是后续 mission）；
//! 其余页面全部走真实 core。

mod accounts;
mod addon;
// M223：导入已有版本（扫描 / 预检 / 确认三条后台线程）
mod adopt;
mod dispatch;
mod engine;
pub mod env;
mod game;
mod handle;
mod identity;
mod install;
mod install_journal;
mod install_processors;
// M625：实例目录两个命令（打开 / 删除）的实现体与四道路径闸门（`dispatch.rs` 贴 400 行硬线）。
mod instance_actions;
mod java;
mod job;
mod launch;
mod launch_args;
mod loader_versions;
mod logs;
mod logs_load;
mod meter;
mod mods;
mod opener;
pub use opener::{open_url, validate_url};
// M648：启动刷新的四段分工与可延后两段的后台回程（`host/mod.rs` 贴 400 线，落点在 logs/ 下）。
#[path = "logs/refresh.rs"]
mod refresh;
mod saves;
mod settings;
// M673：发 keyed Toast 的唯一入口（从 `dispatch.rs` 拆出，守 400 行）。
mod toast_keyed;
// M653：启动联网三段（版本清单 / 自更新 / 皮肤）的发起闸与回执（`tick` 里首帧之后才发车）。
// 文件落在 `accounts/` 下是 scope 限制（内容与账户无关，模块路径仍是 `host::startup_net`）。
#[path = "accounts/startup_net.rs"]
mod startup_net;
mod update;
mod update_state;
mod versions;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use crate::dto::{
    AccountView, AppCommand, AppEvent, Backend, CoreEvent, DiagnosisReport, InstallProgressView,
    InstanceSummary, JavaChainStep, LaunchFailureCause, NoticeView, SkinImage,
};
use crate::mock::MockBackend;
use crate::toast::{Toast, ToastKind};

// M304：`running_pid` 搬进了 `launch::accept`，本文件不再用它；但 `launch_state_tests`（`use super::*`）
// 仍然拿 `InstanceRuntime` 写断言，所以只在单测里引一次（与 `game::refresh` 里 `Backend` 同一个写法）。
#[cfg(test)]
use crate::dto::InstanceRuntime;

use accounts::LoginJob;
pub use env::HostEnv;
// M653：启动联网三段的计数端口（app-iced 的离线用例读它）。
use job::{HostTask, JobReceiver, JobSender};
pub use startup_net::StartupNetProbe;

/// 每拍最多处理的后台消息数（防止一次 tick 吃掉整帧预算）。
const MAX_TASKS_PER_TICK: usize = 64;

/// 实时日志尾随间隔（拍数，33ms/拍 → 约 600ms 一次）。
const TAIL_POLL_TICKS: u64 = 18;

/// 一次在跑的启动（并发启动时按实例 id 区分，停止/尾随都不会串到别的实例）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveLaunch {
    instance: String,
    session: String,
    pid: u32,
}

/// 真实 host。
pub struct CoreHost {
    env: HostEnv,
    events: VecDeque<AppEvent>,
    tx: JobSender,
    rx: JobReceiver,
    ticks: u64,
    /// 当前启动账户 id（内存态；跨会话持久化要 core schema 增键，见 handoff）
    active_account: Option<String>,
    accounts: Vec<AccountView>,
    login: Option<LoginJob>,
    /// 第三方轨（authlib）登录任务句柄（与微软两条流共用取消语义，但**不复用槽位**：
    /// 两条轨同时点「登录」时各自的结果不能互相踩）
    authlib: Option<LoginJob>,
    /// 已抓到的皮肤（账户 id → 原图；`None` = 试过但没取到，不再重试）
    skins: BTreeMap<String, Option<SkinImage>>,
    /// 已经发起过皮肤抓取的账户 id（防每次刷新都重新抓一遍）
    skin_requested: BTreeSet<String>,
    java_chain: Vec<JavaChainStep>,
    java_busy: bool,
    java_message: String,
    install: Option<InstallProgressView>,
    notices: Vec<NoticeView>,
    /// 在跑的启动（实例 → 会话 → pid；支持多个实例同时启动，停止按 id 找正确的 pid）
    launches: Vec<LiveLaunch>,
    /// 已受理但后台线程还没回报 `LaunchStarted` 的实例（防「启动中重复点启动」起第二个进程）
    pending: BTreeSet<String>,
    /// 上次启动失败的实例与原因（刷新快照时保住磁贴的「失败/重试」外观）
    /// 上次启动失败（阶段 + 原文；磁贴的「失败/重试」外观靠它重建）
    failed: BTreeMap<String, LaunchFailureCause>,
    /// 实时日志尾随器
    tail: logs::Tail,
    /// 历史会话读取的**请求代次**（M587）：每次 `OpenLogSession` +1，后台作业带回代次，
    /// 对不上的整份丢（同一个 id 连点两次也要把前一次读作废）。
    log_epoch: u64,
    /// 是否有一次后台读取在飞（`false` = 没有；作废时要据此决定要不要发 `LogSessionLoading(None)`）。
    log_pending: bool,
    /// AI 对话的临时后端（agent GUI host 落地前的占位）
    chat: MockBackend,
    /// 当前安装任务的取消标记（`execute_with_cancel` 与段边界检查共同消费）。
    ///
    /// **它同时也是「现在有一趟安装在跑」的唯一权威判据**（M619，见 `install::in_flight`）：
    /// 成功 / 失败由 `handle` 收到当代次的 `InstallDone` 清空，取消由 `CancelInstall` 当场清空。
    /// 有句柄时再来 `InstallVersion` / `CreateInstance` 一律拒绝，**不覆盖**它。
    install_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// 当前安装任务的代次。
    ///
    /// 开工（`InstallVersion` / `CreateInstance`）与取消都 +1：还在飞的后台线程把事件带回来时
    /// 一眼能看出「这是旧任务的」，于是既不会被取消掉的安装重新点亮面板，也不会串到下一轮安装
    /// （两轮安装同时存在时，旧任务的事件曾经把新任务的进度条顶掉）。
    ///
    /// **不是**「忙不忙」的判据：它是只增计数器，开工与取消都会 +1，0 只表示「从没装过」。
    /// 判断有没有安装占住槽位只看 `install_cancel`。
    install_epoch: u64,
    /// 「导入已有版本」的代次（M223）：每条 scan/preview/confirm 命令 +1，关面板也 +1。
    ///
    /// 只认最新代次的回程事件——用户连点或点了关闭之后，旧线程带回来的结果不许再把面板点亮。
    adopt_epoch: u64,
    /// 自更新（M159）：检查结论 / 应用状态 / 更新域偏好。
    update: update_state::Runtime,
    /// 实例快照的代次 + 去重闸门 + 观测账（M302 / M505）。
    ///
    /// 代次只由**真派出去的那一趟**领（合并掉的请求不换代次）；理论上只有一趟在飞，所以
    /// 「旧代次的回程」在正常路径上不存在——判据仍留着（`handle::apply_instances`），那是纵深防御。
    /// 账目（实例数 / 扫盘耗时 / 丢了几份）在 [`game::Scan`] 里，单测直接读它。
    instances_scan: game::Scan,
    /// 最近一次**发给界面**的实例快照（M304：启动/停止的实例解析读它，不再扫盘）。
    ///
    /// 由 [`CoreHost::send`] 发 `InstancesChanged` 时顺手留一份——于是「host 认为的列表」与
    /// 「界面上的列表」永远是同一份，不会再出现「扫盘那一刻的列表」这种第三份真相。
    ///
    /// 它可能**落后于盘面**（用户在两拍之间删了实例 / 改了版本）：落点的正确性由
    /// `game::Scan::revalidate` 在受理那一刻复核单条实例，理由与判据见 `launch::target` 模块文档。
    published: Vec<InstanceSummary>,
    /// 启动刷新的运行时账（M648）：可延后两段的代次与回程槽、四段请求账本。
    ///
    /// 分工、file:line 取证与「为什么不是新的 `HostTask` 变体」都在
    /// `crates/presenter/src/host/logs/refresh.rs` 的模块文档里。
    startup: refresh::Startup,
    /// 启动联网三段的发起闸与回执账（M653）：`RefreshAll` 只记账，首个 `tick`（首帧之后）
    /// 才发版本清单 / 自更新检查 / 皮肤；失败聚合成一条 Toast。
    startup_net: startup_net::StartupNet,
}

impl CoreHost {
    /// 按便携数据根装配；解析不出数据根返回 `None`（调用方退回 mock）。
    pub fn open() -> Option<Self> {
        HostEnv::resolve().map(Self::new)
    }

    /// 用给定环境装配（截图/单测通道）。
    ///
    /// **不跑 `refresh_all`**（M648）：唯一发起入口是界面 `Message::Boot` 的
    /// `AppCommand::RefreshAll`。装配期扫盘/探测会把「双击图标」的那半秒原样留在窗口出现之前。
    pub fn new(env: HostEnv) -> Self {
        Self::build(env)
    }

    /// 单测用：与 [`Self::new`] 同一装配（M648 起两者不再有「跑不跑刷新」的差异）。
    #[cfg(test)]
    pub(crate) fn headless(env: HostEnv) -> Self {
        Self::build(env)
    }

    fn build(env: HostEnv) -> Self {
        let (tx, rx) = job::channel();
        // M653：计数端口必须在 build 的**最前面**登记——构造期任何联网调用（包括 M648 删掉的
        // `if refresh { host.refresh_all(); }` 那种落在 `Self { ... }` 之后的回归）都数得到。
        let startup_net = startup_net::StartupNet::default();
        startup_net::register(&env, &startup_net.probe());
        game::ensure_root(&env);
        // M188：把「会话日志换了家」这件事记一笔（旧目录还在不在、有几个文件、搬了什么）。
        // 策略是**不搬**，所以这份记录是「我们没动你的数据」的唯一凭据。
        logs::note_location(&env);
        // M159：更新状态要在构造时就有一份（提示条/设置页都读它），静默检查在 `refresh_all`
        // 里按开关派发——M648 起装配不跑刷新，单测不 dispatch 就一条网络都不发。
        let update = update_state::Runtime::for_env(&env);
        let host = Self {
            env,
            events: VecDeque::new(),
            tx,
            rx,
            ticks: 0,
            active_account: None,
            accounts: Vec::new(),
            login: None,
            authlib: None,
            skins: BTreeMap::new(),
            skin_requested: BTreeSet::new(),
            java_chain: Vec::new(),
            java_busy: false,
            java_message: String::new(),
            install: None,
            notices: Vec::new(),
            launches: Vec::new(),
            pending: BTreeSet::new(),
            failed: BTreeMap::new(),
            tail: logs::Tail::default(),
            log_epoch: 0,
            log_pending: false,
            chat: MockBackend::default(),
            install_cancel: None,
            install_epoch: 0,
            adopt_epoch: 0,
            update,
            instances_scan: game::Scan::default(),
            published: Vec::new(),
            startup: refresh::Startup::default(),
            startup_net,
        };
        // M109：CF 源可用与否只在装配时打一行（**不含密钥内容**，见 `addon` 模块文档）。
        addon::log_curseforge_state(host.env());
        host
    }

    /// 数据根（截图/诊断展示用）。
    pub fn env(&self) -> &HostEnv {
        &self.env
    }

    fn send(&mut self, event: CoreEvent) {
        // M304：**已发布快照**在这里留一份（启动/停止的实例解析读它，不再扫盘）。
        // 选这里而不是扫描回程：这里发出去的就是界面上的那一份，两者不可能分叉——所以运行时态事件
        // 也必须同时落进快照（app 侧 `apply` 会把它**就地**写进自己的列表，只认扫描回程就会分叉）。
        match &event {
            CoreEvent::InstancesChanged(instances) => self.published.clone_from(instances),
            CoreEvent::InstanceRuntimeChanged { id, runtime } => {
                if let Some(instance) = self.published.iter_mut().find(|entry| &entry.id == id) {
                    instance.runtime.clone_from(runtime);
                }
            }
            // M648：可延后两段的后台回执靠这两个计数判断「发车之后有没有更新的同类事件」。
            CoreEvent::LogSessionsChanged(_) => {
                self.startup.logs_sent = self.startup.logs_sent.wrapping_add(1);
            }
            CoreEvent::JavaChanged(_) => {
                self.startup.java_sent = self.startup.java_sent.wrapping_add(1);
            }
            _ => {}
        }
        self.events.push_back(AppEvent::Core(event));
    }

    /// 开一轮安装：代次 +1 并把新代次交出去（后台线程随每条进度带回来）。
    ///
    /// 返回**新**代次而不是旧代次：调用方拿它去 `spawn_install`，于是「谁是新任务」只有一处答案。
    fn next_install_epoch(&mut self) -> u64 {
        self.install_epoch = self.install_epoch.wrapping_add(1);
        self.install_epoch
    }

    fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.events
            .push_back(AppEvent::Toast(Toast::text_only(kind, text)));
    }

    /// 全量刷新：实例 / 会话 / 账户 / 设置 / Java 快照，并把启动联网三段记账
    /// （版本清单 / 自更新检查 / 皮肤在首个 `tick`、也就是首帧之后才发车，M653）。
    ///
    /// 首帧必需的**账户**同步发；设置组段也留在同步（成本小 + scope 外的同步契约，见
    /// `crates/presenter/src/host/logs/refresh.rs` 的 r1 订正）；**会话列表与 Java 页**可延后，
    /// 走后台作业（分工与 file:line 证据见同一份模块文档）。实例扫描走的是
    /// **纯刷新**（`CoreHost::refresh_instances_unchanged`）：「全量刷新」的语义是「把各页快照重新
    /// 发一遍」，它本身不改盘，所以若已有一趟扫描在飞，那一趟的结果就是答案。
    ///
    /// **改完盘之后**要重扫实例，请走 `CoreHost::refresh_instances`（变更后：会补一趟），
    /// 别在这里加调用——那样新实例可能要等下一次无关刷新才出现。
    pub fn refresh_all(&mut self) {
        self.refresh_instances_unchanged();
        let epoch = self.next_refresh_epoch();
        // M653：三段网络只记账（皮肤抓取由 `request_accounts` 里的 `skins_deferred` 跳过），
        // 首个 `tick` 才发车。构造期与 `RefreshAll` 本身一条网络都不发。
        self.startup_net.arm(epoch);
        self.request_accounts();
        self.request_settings();
        self.request_log_sessions(epoch);
        self.request_java(epoch);
        // M159：更新快照先发一份（设置页首帧就有「当前版本 / 上次结果」），
        // 再按开关决定要不要静默查一次。关掉开关 ⇒ 这里一行网络都不发。
        self.publish_update();
        if self.update.should_check_on_start() {
            self.startup_net.arm_update();
        }
    }

    fn push_notice(&mut self, notice: NoticeView) {
        self.notices.retain(|existing| existing.id != notice.id);
        self.notices.push(notice);
        self.send(CoreEvent::NoticesChanged(self.notices.clone()));
    }
}

/// 「没有结论」的占位报告（`rule` 为空 ⇒ 日志页不画它，见 `pages/logs` 的说明）。
///
/// `system_text` 是 `None` 而不是一句中文：没有结论就没有原话可透传。`CoreEvent::DiagnosisReady`
/// 不是 Option，host 只能这样表达「没有结论」；正在跑的那一场与不在索引里的 id 都用它。
fn no_conclusion(session: &str) -> DiagnosisReport {
    DiagnosisReport {
        session: session.to_string(),
        diagnosis: crate::dto::Diagnosis {
            rule: String::new(),
            cause_key: String::new(),
            severity: crate::dto::DiagnosisSeverity::Warning,
            confidence: 0,
            groups: std::collections::BTreeMap::new(),
            system_text: None,
            fix: None,
        },
    }
}

impl Backend for CoreHost {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        self.events.drain(..).collect()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatch_command(command);
    }

    fn tick(&mut self, elapsed: Duration) {
        self.chat.tick(elapsed);
        for event in self.chat.drain_events() {
            self.events.push_back(event);
        }
        for _ in 0..MAX_TASKS_PER_TICK {
            let Ok(task) = self.rx.try_recv() else {
                break;
            };
            self.handle(task);
        }
        // M648：可延后两段（会话列表 / Java 页）的回执；代次或已发计数不符的整份丢。
        self.settle_startup_replies();
        // M653：首帧之后的启动联网三段（版本清单 / 自更新 / 皮肤）在这里发车与收账。
        self.pump_startup_net();
        self.ticks += 1;
        // M302 的有界兜底：首个快照太久没到就报超时（面板翻到「重新扫描」，线程不掐）
        self.check_scan_stall();
        if self.ticks.is_multiple_of(TAIL_POLL_TICKS) {
            self.poll_tail();
        }
    }
}

#[cfg(test)]
#[path = "cancel_tests.rs"]
mod cancel_tests;
#[cfg(test)]
#[path = "launch_state_tests.rs"]
mod launch_state_tests;
// M608：`killed` → 磁贴 `Stopped` 的唯一那行接线（拆文件守 400 行硬线）。
#[cfg(test)]
#[path = "launch_stopped_tests.rs"]
mod launch_stopped_tests;
#[cfg(test)]
#[path = "logs_async_tests.rs"]
mod logs_async_tests;
#[cfg(test)]
#[path = "logs_liveback_tests.rs"]
mod logs_liveback_tests;
#[cfg(test)]
#[path = "logs_open_fixture.rs"]
mod logs_open_fixture;
#[cfg(test)]
#[path = "logs_open_tests.rs"]
mod logs_open_tests;
// M644：多实例并跑的槽位与停止归属（拆文件守 400 行硬线）。
#[cfg(test)]
#[path = "logs_slots_tests.rs"]
mod logs_slots_tests;
