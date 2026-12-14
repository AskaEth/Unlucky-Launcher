//! 崩溃报告窗：**触发 / 去重 / 开窗 / 关闭**（M604 / PlanDoc/15 §4）。
//!
//! ## 只有一扇窗 + 一份状态
//!
//! 崩溃窗不是「第二个 App」：它读的是同一份 `App` 状态（presenter 快照 → [`pages::Logs`] 投影），
//! 不自己发网络请求、不读盘（PlanDoc/15 §2.4）。窗口身份在 [`super::windows::Windows`]，
//! 这里只负责「什么时候开、开的是哪一场、关了怎么办」。
//!
//! ## 触发判据（PlanDoc/15 §4.1；M604 r2 按复审补「主动停止不是崩溃」）
//!
//! app 层能拿到的只有 presenter 的 `LaunchFinished`（三值 `LogOutcome` + 退出码 + `failure` +
//! `uptime_ms` + **`killed`**）。**完整对照表**（读 `core::launch::exit_analysis::ExitType` 与
//! `presenter::dto::LogOutcome` 的投影量出来）：
//!
//! | `ExitType` | `LogOutcome`（presenter 投影） | 进程起来过？ | 开崩溃窗？ |
//! |---|---|---|---|
//! | `Normal`（正常关窗 / exit 0 且窗口见过） | `Ok` | 是 | 否 |
//! | `Normal` + `silent_failure`（exit 0 没起来；**看门狗「停止等待」也落这一档**） | `SilentFail` | 是 | 否 |
//! | `ApplicationError`（非 0 或有崩溃关键字） | `Crashed` | 是 | **是** |
//! | `JvmError`（JVM 参数 / 内存起不来） | `Crashed` | 是 | **是** |
//! | `SigKill` / `SigTerm`（POSIX 137/143，外部结束） | `Crashed` | 是 | **是**（非 Normal；不是用户点停止） |
//! | `Killed`（**我们**发的结束：用户点停止 / `tree_kill` 兜底，`killed == true`） | `Crashed` | 是 | **否** |
//! | `Killed`（**Windows 任务管理器 / 外部强杀**：`terminated_externally`，`killed == false`） | `Crashed` | 是 | **否**（M671：外部结束不是崩溃） |
//! | `Interrupted`（等待被中断；`killed == true`，当前无生产写入点） | `Crashed` | 是 | **否**（不可达） |
//! | 装配 / spawn 失败（`failure: Some`，进程没起来；presenter 填 `Crashed`） | `Crashed` | **否** | **否** |
//! | `session.finish()` 的 `Err` 出口（含**看门狗**，presenter 填 `SilentFail` + `failure`） | `SilentFail` | **否** | **否** |
//!
//! **`killed` / `terminated_externally` 两位从哪来（M607 / M671）**：`Killed` 与
//! `ApplicationError` 在三值里都是 `Crashed`，拿退出码当判据也不成立（真崩溃 exit 1 + 错误输出与
//! taskkill 的 exit 1 同形）。所以 presenter 直接把 core 的 `ExitAnalysis` 投影成
//! `LaunchFinished.killed`（`launcher_stopped()`：`Killed` 且非 `terminated_externally`，或
//! `Interrupted`）与 `LaunchFinished.terminated_externally`（D10）；app 侧消费者（本文件的开窗
//! 判据、M187 失败框、Toast 文案、磁贴原因、日志页）只读这两位，不再自己推。
//!
//! **外部强杀**（任务管理器 / `taskkill /F`）落 `Killed` 但 `killed == false`；M671 起
//! `terminated_externally == true` 的场次**不开崩溃窗**——它不是游戏崩了，是外面有人结束了它。
//!
//! **覆盖边界**：D10 的判据是「Windows 退出码 1 + 零错误输出」。stderr 里只要有过一行噪声，
//! 外部强杀就会落成 `ApplicationError`（`terminated_externally == false`），**仍然按崩溃开窗**。
//! 本修只对 D10 命中的场次生效；更强的判据（例如按父进程 / 句柄）需要另开一单。
//!
//! **看门狗**：`core::launch::startup_watch` 的判据只「停止等待、不杀进程」
//! （`LaunchSession::finish` 返回 `LaunchError::Watchdog` ⇒ presenter 落 `SilentFail` + `failure`），
//! 本表最后一行覆盖了它。`RunningProcess::force_kill`（注释里的「看门狗/崩溃兜底」）
//! 在全仓**没有调用点**；若将来接上，它走 `tree_kill` ⇒ `Killed`，有登记 ⇒ `killed == true`
//! ⇒ 按用户停止处理（不弹失败框 / 不开分离窗）。
//!
//! ## 去重（§4.2）
//!
//! 键是 **session id**（`App::crash_opened`）。同一场再来事件（诊断晚到、
//! 收尾事件重复）⇒ 不开第二扇窗，只聚焦已有窗；用户手动关掉之后同一场也**不会自己弹回来**
//! （主窗标题栏那枚入口才是重开的路）。变异证明在 `app/tests` 的
//! `a_second_event_for_the_same_session_does_not_reopen_a_closed_window`。
//! 崩溃窗已经开着时又崩了**另一场**：复用同一扇窗（内容换成最新那一场），不新增窗口——
//! 本进程只有一个崩溃窗身份。
//!
//! ## 生命周期（§4.3 / §4.4）
//!
//! - 主窗 `Closed` ⇒ `iced::exit()`（崩溃窗开着也一样）——落点在 `update/window.rs`；
//! - 崩溃窗 `Closed` ⇒ 只清 `windows.crash`，内容（[`CrashWindow`]）留着，主窗入口可重开。
//!
//! ## M605：崩溃页的 AI 入口在哪
//!
//! **判据**（六条门槛 / 提示词 / 按钮两态 / 失败提示）在 `app/crash_analysis.rs`；崩溃窗的树与
//! 页脚那颗按钮在 `crash_window/view.rs`。本文件只多存两样：这一场的原始 `LaunchFinished`
//! 与分析状态（`analysis`）。AI 关着时 `crash_logs_for` 的结果与 M604 逐字段相同。
//!
//! ## M645：正文从哪来（取证）
//!
//! M644 之前的三处判据都读**共享身份**（`live_session` / `selected_session`）：
//!
//! | 位置 | 旧判据 | 结果 |
//! |---|---|---|
//! | `state_owns_session`（旧） | `live_session == session \|\| selected_session == session` | `sync_crash_report` 只在共享状态还描述这一场时刷新 |
//! | `view/logs.rs::logs_model_for` 的 `owns_lines`（旧） | 同上两条 | 不成立 ⇒ **清空正文** |
//! | `note_launch_end` → `crash_logs_for` | 上面那条 `owns_lines` | 开窗那一刻共享缓冲里是谁的行就画谁；不是崩溃那一场就空白 |
//!
//! **正文为空的输入**（M644 之后是常态，不是边角）：A 在跑、页面在看 A（`live_session = A`），
//! B 收尾崩溃。`finish_log_session(B)` 不再移动 `selected_session`（M644 的正确修复），于是
//! `state_owns_session(B) == false`、`owns_lines == false`：崩溃窗正文清空、`sync_crash_report`
//! 永远跳过（诊断晚到也进不来）。旧行为在 M644 之前是「把 A 的行挂到 B 的页头」——同样错。
//!
//! 现在：正文来自 presenter 的只读入口（按会话 id 读盘上的 JSONL + 落盘结论），共享缓冲只提供
//! **页头与按会话过滤后的结论**；`sync_crash_report` 不再有「共享状态还描述这一场吗」这条门。
//!
//! ## M645 r2：读盘**不在 UI 线程上**
//!
//! 崩溃是游戏刚挂的那一刻：M587 实测 24 MB / 20 万行的会话整份读取要 3.7~4.3 s，压在 UI 线程上
//! 就是「启动器好像一起死了」。所以生产路径是**后台作业**：崩溃收尾那一拍只起作业、把正文位置成
//! 加载态（`pages::Logs.loading` 的既有渲染），窗口照常出壳（页头已立好）；`advance` 每拍
//! `try_recv` 一次，作业回程后填正文。读失败 / 空文件 ⇒ 收起加载态、退化成「无正文」的空态，
//! 不是一整扇空白窗。
//!
//! 收结果用的是 presenter `host::logs_load` 起的后台作业 + 一条**独立回程通道**
//! （`CoreHost::spawn_session_snapshot`，与 M587 同一个 `job::spawn` / `logs::open`）：
//! 崩溃窗不是主窗日志页，读回来的行不能落进共享 `log_lines`，也不该改 `selected_session`；
//! 一次请求一条通道，旧请求的结果从构造上就到不了新请求的接收端（比请求代次更强）。
//! 复现在 `app/view/logs/tests/crash.rs`。

use iced::{window as iced_window, window, Task};

use unlucky_presenter::dto::{LaunchFinished, LogOutcome};
use unlucky_presenter::host::HostEnv;

use crate::app::diag::diag;
use crate::pages;

use super::message::{CrashChrome, Message};
use super::state::App;
use super::windows::WindowKind;
use super::{CRASH_OFFSET, CRASH_WINDOW_SIZE};

// M605：崩溃窗的树与出图夹具（纯搬出，守 400 行硬线）
mod view;

/// 崩溃报告窗的**内容**（窗口 id 在 `Windows` 里，这里只有「显示什么」）。
#[derive(Debug, Clone)]
pub(super) struct CrashWindow {
    /// 这一份报告属于哪一场会话（去重键、页头身份、`--screenshot-window crash` 的日志都用它）。
    pub(super) session: String,
    /// 崩溃窗的逻辑尺寸（跟随它自己的 `Resized`；主窗的 `width/height` 不受影响）。
    pub(super) size: (f32, f32),
    /// 只读的诊断页模型（`pages/logs` 的同一套组件；**不是**第二套崩溃 UI）。
    ///
    /// M645：正文来自**这一场自己的**后台读盘作业（`view/logs/crash_read.rs`），不是页面当前那
    /// 一场的 `log_lines`；作业在飞时 `logs.loading` 为真（先出壳 + 加载态）。`sync_crash_report`
    /// 只刷新页头与按会话过滤后的结论，不再把正文换掉。
    pub(super) logs: pages::Logs,
    /// 这一场收尾的原始事实（退出码 / 结局 / 失败阶段）：AI 提示词的第一段（M605）。
    ///
    /// 为什么存一份而不在分析时读 `state.last_launch_end`：用户可能在崩溃后又启动了别的实例，
    /// 那一刻的「最近一次收尾」已经换成别人了；崩溃窗保留的是**这一场**的现场。
    pub(super) finished: LaunchFinished,
    /// 这一场崩溃的 AI 分析状态（起没起过、失败提示展开没有）。
    pub(super) analysis: super::crash_analysis::CrashAnalysis,
}

/// 结局是不是「崩溃类」（见模块文档的表）。
///
/// 抽成纯函数：这一层只答「`ExitType` 投影到三值之后是不是崩溃类」，**不答**「用户是否主动
/// 停止 / 进程是否起来过」——那两条在 [`opens_crash_window`] 里，用例直接喂三值。
pub(super) fn is_crash_class(outcome: LogOutcome) -> bool {
    matches!(outcome, LogOutcome::Crashed)
}

/// 这一刻要不要开崩溃报告窗（PlanDoc/15 §4.1 + M604 r2 / M671 的四条排除）。
///
/// 四个条件全满足才开：①进程**真的起来过**（`failure == None`；装配 / spawn / 收尾失败不在这里
/// 开窗）②三值结局是崩溃类 ③**不是启动器自己结束的**（`!finished.killed`）④**不是被外部程序
/// 结束的**（`!finished.terminated_externally`）。③④由 presenter 从 core 的 `ExitAnalysis`
/// 直接投影，app 侧不再自己推。
///
/// 变异证明：删掉 `!finished.killed` ⇒ `a_user_stopped_session_does_not_open_the_crash_window` 红；
/// 删掉 `!finished.terminated_externally` ⇒
/// `an_externally_terminated_session_does_not_open_the_crash_window` 红；
/// 删掉 `failure.is_none()` ⇒ `a_launch_failure_that_never_started_does_not_open_the_crash_window` 红。
pub(super) fn opens_crash_window(finished: &LaunchFinished) -> bool {
    finished.failure.is_none()
        && is_crash_class(finished.outcome)
        && !finished.killed
        && !finished.terminated_externally
}

impl App {
    /// 一条启动收尾进来（`refresh_view` 的 `launch_ends` 分支调用）。
    ///
    /// 只判「要不要开 / 要不要聚焦」，真的开窗在 [`App::drain_crash_window`]（`update` 边界）。
    ///
    /// 判据只读 `finished.killed` / `finished.terminated_externally`（presenter 从 core 的
    /// `ExitAnalysis` 投影的权威事实）：失败框（[`App::open_failure_dialog`]）、Toast 文案、
    /// 磁贴原因与日志页读的也是这两位，各处不再各推一遍。
    pub(in crate::app) fn note_launch_end(&mut self, finished: &LaunchFinished) {
        let opens = opens_crash_window(finished);
        diag!(
            "[crash] launch-end session={} instance={} outcome={:?} exit={:?} failure={} killed={} ext={} open={} main={:?} crash={:?}",
            finished.session,
            finished.id,
            finished.outcome,
            finished.exit_code,
            finished.failure.is_some(),
            finished.killed,
            finished.terminated_externally,
            opens,
            self.windows.id(WindowKind::Main),
            self.windows.id(WindowKind::Crash)
        );
        if !opens {
            return;
        }
        let session = finished.session.as_str();
        if self.crash_opened.contains(session) {
            // §4.2：同一场再来事件 ⇒ 不开新窗；窗还开着就聚焦一次（用户关掉之后不自动弹回）。
            diag!(
                "[crash] session={session} 已开过 ⇒ 不开新窗{}",
                if self.windows.id(WindowKind::Crash).is_some() {
                    "（聚焦已有窗）"
                } else {
                    "（崩溃窗已由用户关闭；主窗入口可重开）"
                }
            );
            self.pending_crash_focus = self.windows.id(WindowKind::Crash).is_some();
            return;
        }
        self.crash_opened.insert(session.to_owned());
        let logs = self.crash_logs_for(session);
        self.crash = Some(CrashWindow {
            session: session.to_owned(),
            size: (CRASH_WINDOW_SIZE.width, CRASH_WINDOW_SIZE.height),
            logs,
            finished: finished.clone(),
            analysis: super::crash_analysis::CrashAnalysis::default(),
        });
        self.pending_crash = true;
        // 崩溃窗的内容与主窗日志页共用同一套转换（页头/结论）；正文走后台作业（M645 r2）：
        // 这一拍只起作业 + 置加载态，窗口照常出壳。主窗**不导航**、不抢焦点。
        diag!("[crash] 开窗排入本拍：session={session}");
        self.start_crash_snapshot(session);
        // M605：诊断可能已经到了（单测直接注入；真机是 host 收尾后补发的那一条）就当场判一次；
        // 没到就等 `sync_crash_report` 里下一次。
        self.maybe_auto_analyze();
    }

    // `crash_logs_for`（这一场的诊断页模型）在 `view/logs.rs`：页头/结论的会话投影与日志页
    // 共用同一套 DTO → 页面转换（`log_level` / `diagnosis_of` 只在 `view` 子树里可见）。

    /// 崩溃窗读盘用的环境（M645）：**与 `build_backend` 同源**，不另造一套路径解析。
    ///
    /// - 钉了数据根（`--data-dir`）：`HostEnv::at_data_root`，与 `backend::host_env_for` 逐字相同；
    /// - 没钉：只在**真的有一份设置文件**时走 `HostEnv::resolve`（即 `CoreHost::open` 的那条）；
    ///   内存桥（单测 / 出图通道）没有设置文件 ⇒ `None`：退回旧投影、一个盘文件都不碰。
    pub(in crate::app) fn crash_logs_env(&self) -> Option<HostEnv> {
        match self.options.data_dir.as_deref() {
            Some(root) => Some(HostEnv::at_data_root(root)),
            None => self.bridge.path().and_then(|_| HostEnv::resolve()),
        }
    }

    /// 页头 / 结论跟着共享快照刷新；**正文与已到手的结论不从这里重算**（M645）。
    ///
    /// 旧行为是错的：它按 `state_owns_session` 判「共享状态还描述这一场吗」——M644 之后非当前页
    /// 那一场收尾不会抢 `selected_session`，于是这一句永远为假：崩溃窗正文被清空、
    /// `sync_crash_report` 也永远跳过，诊断晚到同样进不来。现在：
    ///
    /// - 正文（盘上这一场的行）与盘上结论**保留**，共享状态不再能把它们换成别人的；
    /// - 页头身份（实例 / 时间 / 结局）按 `session` 从会话索引重新取（按 id 查行，不会串场）；
    /// - 共享状态里若已经有了**这一场**的结论（M605 `DiagnoseSession` 回程），用新的那一份
    ///   （`logs_model_for` 已按会话过滤，失败时保留盘上那份）。
    pub(in crate::app) fn sync_crash_report(&mut self) {
        let Some(session) = self.crash.as_ref().map(|crash| crash.session.clone()) else {
            return;
        };
        // 共享状态里**没有这一场的新事实**（会话索引里还没有它的行、也没有它的结论）⇒ 一个字段
        // 都不动：崩溃窗保留开窗那一刻的现场。出图夹具 `fixture:crash` 走的正是这一支——它不在
        // 会话索引里，重算只会把夹具的页头/正文换成空（D30 的取证图会跟着变）。
        let fresh = crate::app::view::logs_model_for(&self.state, &session, self.lang());
        if fresh.instance.is_none() && fresh.findings.is_empty() {
            return;
        }
        let (lines, findings, loading) = {
            let Some(crash) = self.crash.as_mut() else {
                return;
            };
            (
                std::mem::take(&mut crash.logs.lines),
                std::mem::take(&mut crash.logs.findings),
                crash.logs.loading,
            )
        };
        let mut logs = fresh;
        // 这一场已经收尾：`live` 描述的是「页面那一场还在跑」，不能拿别人的位来画崩溃页页头。
        logs.live = false;
        // 读盘作业还在飞时 `loading` 必须留着（否则重建会把加载态抹成空态）；作业落定由
        // `poll_crash_snapshots` 收起。
        logs.loading = loading;
        logs.lines = lines;
        if logs.findings.is_empty() {
            logs.findings = findings;
        }
        if let Some(crash) = self.crash.as_mut() {
            crash.logs = logs;
        }
    }

    /// `update` 的边界：把这一拍判出来的「开窗 / 聚焦」换成 `Task`。
    pub(in crate::app) fn drain_crash_window(&mut self) -> Task<Message> {
        let open = std::mem::take(&mut self.pending_crash);
        let focus = std::mem::take(&mut self.pending_crash_focus);
        if open {
            return self.open_crash_window();
        }
        if focus {
            if let Some(id) = self.windows.id(WindowKind::Crash) {
                return iced_window::gain_focus(id);
            }
        }
        Task::none()
    }

    /// 打开崩溃窗（已有则聚焦）。
    ///
    /// `Settings` 来自 `boot/diagnostics.rs::crash_window_settings`（与主窗**同一个产地**：
    /// `decorations: false`、图标、`exit_on_close_request: true` 一个不落），再按崩溃窗的
    /// 尺寸 / 最小尺寸覆盖。
    fn open_crash_window(&mut self) -> Task<Message> {
        if let Some(id) = self.windows.id(WindowKind::Crash) {
            // 已经开着：只聚焦，不开第二扇（PlanDoc/15 §4.2）。
            diag!("[crash] 崩溃窗已开 id={id} ⇒ 只聚焦");
            return iced_window::gain_focus(id);
        }
        let Some(crash) = self.crash.as_ref() else {
            diag!("[crash] 没有可开的报告（crash=none）⇒ 不开窗");
            return Task::none();
        };
        let size = crash.size;
        let session = crash.session.clone();
        let settings = super::boot::crash_window_settings(size);
        let (id, open) = iced_window::open(settings);
        // 身份当场写进状态（与 boot 开主窗同一做法）：`view_for` 从下一帧就能按 id 分派。
        self.windows.set_id(WindowKind::Crash, Some(id));
        diag!(
            "[window] open request crash id={id} session={session} size={:.0}x{:.0}",
            size.0,
            size.1
        );

        let main = self.windows.id(WindowKind::Main);
        open.then(move |id| {
            diag!("[window] open crash id={id} session={session}");
            // 摆在主窗右下方一点（不知道主窗位置就交给系统级联——不猜坐标）。
            let place = match main {
                Some(main) => iced_window::position(main).then(move |origin| match origin {
                    Some(origin) => iced_window::move_to(
                        id,
                        iced::Point::new(origin.x + CRASH_OFFSET, origin.y + CRASH_OFFSET),
                    ),
                    None => Task::none(),
                }),
                None => Task::none(),
            };
            Task::batch([
                place,
                // 句柄探测与主窗同一条路：拿到就下整窗 α / DWM 圆角（`update.rs` 的
                // `WindowHandle` 分支按 id 落格）。
                iced_window::run(id, crate::app::window_alpha::probe_hwnd)
                    .map(move |hwnd| Message::WindowHandle(id, hwnd)),
            ])
        })
    }

    /// 主窗入口（标题栏 chip）：重新打开崩溃报告窗。
    pub(in crate::app) fn open_crash_report(&mut self) -> Task<Message> {
        if self.crash.is_none() {
            diag!("[crash] 主窗入口：没有可重开的报告（本场还没崩溃过）");
            return Task::none();
        }
        self.open_crash_window()
    }

    /// 主窗入口要不要画（报告在、窗不在、而且这一拍没有正在排队的开窗）。
    ///
    /// `pending_crash` 也要算进来：`refresh_view` 判出「该开窗」到 `update` 排 `Task` 之间，
    /// 窗口 id 还没写进状态——那一瞬不画，否则真开窗那一拍会闪一下「打开崩溃报告」。
    pub(in crate::app) fn crash_entry_available(&self) -> bool {
        self.crash.is_some() && self.windows.id(WindowKind::Crash).is_none() && !self.pending_crash
    }

    /// 崩溃窗自己的标题（OS 标题与自绘标题栏共用一个来源）。
    ///
    /// 返回 `&'static str`（目录条目是静态的）：`crash_view` 要把标题借给 `Element`，
    /// 每次现造一个 `String` 会让返回的树指向临时值（E0515）。
    pub(in crate::app) fn crash_title(&self) -> &'static str {
        use unlucky_i18n::catalog::{Catalog, Key};
        Catalog::of(self.lang()).text(Key::CrashWindowTitle)
    }

    /// 崩溃窗关闭：只清这一扇（内容留着，主窗入口可重开）。
    ///
    /// 日志那一行在 `update/window.rs::on_window_closed`（按 kind 统一打一次）。
    pub(in crate::app) fn on_crash_window_closed(&mut self, id: window::Id) {
        if self.windows.id(WindowKind::Crash) == Some(id) {
            self.windows.set_id(WindowKind::Crash, None);
        }
    }

    /// 崩溃窗自绘标题栏 / 缩放热区的动作。
    pub(in crate::app) fn on_crash_chrome(&mut self, chrome: CrashChrome) -> Task<Message> {
        let Some(id) = self.windows.id(WindowKind::Crash) else {
            diag!("[window] crash chrome ignored（崩溃窗身份为空）chrome={chrome:?}");
            return Task::none();
        };
        match chrome {
            CrashChrome::Drag => iced_window::drag(id),
            CrashChrome::ResizeStart(direction) => iced_window::drag_resize(id, direction),
            CrashChrome::Minimize => iced_window::minimize(id, true),
            CrashChrome::ToggleMaximize => iced_window::toggle_maximize(id),
            CrashChrome::Close => iced_window::close(id),
        }
    }
}
