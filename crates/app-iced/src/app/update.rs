//! `update`：消息分支的**唯一**落点（含「用户动作 → 后端指令」的派发与事件回流）。
//!
//! ## 数据流的三个入口（presenter crate 文档 §2）
//!
//! ```text
//! 用户动作 ──dispatch(AppCommand)──► backend ──► drain_events() ──► AppState::apply ──► 视图模型
//!      ▲                                                    ▲
//!      └── pages::Message（导航/启动/停止）──────────────────┘  忙碌 33 ms / 空闲 1 Hz
//! ```
//!
//! 三条纪律：
//!
//! 1. **不做乐观回显**：点了「Play」不改本地状态，等 `InstanceRuntimeChanged` 事件回来才变
//!    （否则事件与本地状态打架时，磁贴与进度条会各说一套）；
//! 2. **状态只有一个写入口**：`AppState::apply`（事件）与 `AppState::navigate`（路由）；
//! 3. **只在状态变了才重建视图模型**：`refresh_view()` 是快照 → 页面的唯一转换点，
//!    由 `view_dirty` 门控（M90 r2/P2-1 起；此前是每拍无条件重建）。
//!
//! ## 两个时钟（M90 r3 / P2-2）
//!
//! | 场景 | 时钟 | 周期 | 谁触发 |
//! |---|---|---|---|
//! | 截图 / **有动画在跑（M192）** / 有 Busy-Running 实例 / 有 toast / 派发后 3 s 观察窗 | `window::frames()` + 闸门 | 33 ms | [`App::needs_frames`] |
//! | 其余（空闲） | `Heartbeat` 自续链 | 1 s | [`heartbeat`]（本模块的自由函数，不是 `App` 的方法） |
//!
//! 两条时钟不会同时干活：心跳在 `needs_frames()` 为真时**只续排、不推进**，忙碌结束自动接回。
//! 动效那条**不新开循环**：它只是给同一个布尔加一个分支（有轨道才为真），轨道到期当场清空，
//! 下一拍就退回心跳（见 `components::motion`）。

use crate::app::components::motion;
use crate::app::diag::diag;
use std::time::Instant;

use iced::{window as iced_window, Task};

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::prefs::ThemeMode;
use unlucky_presenter::router::Route;

use crate::pages;

use super::message::{route_of, Message};
use super::state::{App, IDLE_TICK, WATCH_WINDOW};

mod account;
// M223：导入已有版本向导（扫描 / 预检 / 确认 / 关闭 / 退回）
mod adopt;
mod agent;
mod appearance;
pub(super) mod boot_env;
// M602：截图闸门与落盘（`on_frame` / `on_captured`，纯搬出）
mod capture;
mod clock;
mod content;
mod content_pack;
mod dialog;
mod dialog_fixture;
mod download;
// M697：启动预取关掉时，第一次进版本管理页补一次 `ListVersions`。
mod download_versions;
// M641：中文字体就绪这一步（构造之后显式发起；构造期零网络，债务台账 P18）
mod font;
mod instances;
mod motion_sync;
// M722：通知条 / 隔离档 / 运行态的出图夹具（`ULL_NOTICE_FIXTURE` 等；产品路径零影响）。
mod notice_fixture;
mod page_messages;
mod perf_walk; // M580：`ULL_PERF_WALK` 取证钩子（按拍发真实消息）
               // M309：新版起不来就退回上一版的壳层接线（启动对账 / 首帧确认 / 文案）
pub(super) mod rollback;
// M300：左侧导航轨折叠 / 展开（`Message::ToggleNav` 的落点；`update.rs` 只留 3 行转发）
mod nav;
mod settings;
// M740：启动页两键的运行期落点（启动落点判定 + 导航记录）。
mod startup;
mod update_action;
// M602：窗口事件 + 自绘标题栏三键（纯搬出）
mod window;

/// 这一条键盘事件是不是 `Esc` 按下。
fn is_escape(event: &iced::keyboard::Event) -> bool {
    matches!(
        event,
        iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }
    )
}

impl App {
    /// 一条消息进来，改状态并返回后续任务。
    ///
    /// **分两段**：先派发（[`App::route_message`]），再同步一次动效的内容标识。第二段必须在
    /// `update` 里而不是 `view` 里：iced 求值订阅表**早于**建视图（`app/update/motion.rs` 的模块
    /// 文档有源码行号），在 `view` 里起跑的轨道当拍订阅不上，动画会退化成「一帧偏移 + 闪跳」。
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        let _span = super::perf::message_span(&message); // M580：ULL_PERF_LOG 计时（关着零开销）
        let task = self.route_message(message);
        self.sync_motion();
        // M604：`refresh_view` 只判「这一拍要不要开崩溃窗」，真的 `window::open` 排在这里
        // （`Task` 只能从 `update` 的返回位置出去）。
        Task::batch([task, self.drain_crash_window()])
    }

    /// 把一条消息派发到它的落点（`update` 的正文；拆出来只为让 [`App::sync_motion`] 收尾）。
    fn route_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Boot => self.on_boot(),
            Message::WindowReady(id) => {
                // M602：`window::open_events()` 的落点。每开一扇窗一行 —— 这行日志的条数就是
                // 本进程开过几扇窗（对价清单 §1 的「窗口数恰好 1」）。
                //
                // M604：**只认领、不猜**。身份在 `window::open` 那一拍就写进 `windows` 了；
                // 这里只报告「这扇窗是 main / crash / 未知」，绝不把第一个未知窗口当主窗
                // （PlanDoc/15 §2.2）。
                match id {
                    Some(id) => diag!(
                        "[window] open id={id} kind={} main={} crash={}",
                        self.windows
                            .kind_of(id)
                            .map_or("unknown", super::windows::WindowKind::name),
                        self.windows.id(super::windows::WindowKind::Main) == Some(id),
                        self.windows.id(super::windows::WindowKind::Crash) == Some(id),
                    ),
                    None => diag!("[window] open id=none（拿不到窗口身份）"),
                }
                Task::none()
            }
            Message::WindowHandle(id, hwnd) => {
                // 句柄按 `Id` 落到对应那扇窗（M604）：主窗与崩溃窗各有一份 α / 圆角落点。
                let Some(kind) = self.windows.kind_of(id) else {
                    diag!("[appearance] hwnd 来自未知窗口 id={id}（忽略）");
                    return Task::none();
                };
                self.windows.set_hwnd(kind, hwnd);
                match hwnd {
                    Some(_) => self.apply_window_alpha("boot"),
                    None => {
                        diag!(
                            "[appearance] window={} hwnd=none（拿不到窗口句柄：整窗 α 无法下发）",
                            kind.name()
                        );
                        self.log_appearance_window(kind, "boot", None);
                    }
                }
                // M116：圆角放在 α **之后**——α < 1 时那一步才补上 `WS_EX_LAYERED`，
                // 先打圆角日志会把 `layered=` 记成 `off`（那正是我们要分辨的那一位）。
                self.apply_window_corner("boot");
                self.probe_frame("boot"); // M580（B）：记录样式位（仅 ULL_PERF_LOG）
                Task::none()
            }
            Message::SystemTheme(mode) => {
                let flavor = match mode {
                    iced::theme::Mode::Dark => SchemeFlavor::Dark,
                    iced::theme::Mode::None | iced::theme::Mode::Light => SchemeFlavor::Light,
                };
                diag!("[theme] 系统主题 = {mode:?}");
                // 优先级：`--theme` > 配置文件里的 `appearance.theme_mode` > 系统。
                // 早先这里无条件盖掉，于是「配置文件写 dark、系统是浅色」会出现
                // `light -> dark -> light` 的一次抖动，配置永远不生效（M90 r3 顺手修）。
                if self.options.theme.is_none() && self.theme_mode == ThemeMode::Auto {
                    self.set_flavor(flavor);
                }
                Task::none()
            }
            Message::Frame => self.on_frame(),
            Message::Heartbeat => self.on_heartbeat(),
            // M641：中文字体就绪步骤回来了（状态槽已由 `install` 写好，这里只做可见性收尾）
            Message::FontPrepared(state) => {
                self.on_font_prepared(state);
                Task::none()
            }
            Message::Window(id, event) => self.on_window(id, event),
            Message::WindowClosed(id) => self.on_window_closed(id),
            Message::Page(message) => self.on_page(message),
            Message::Dialog(message) => dialog::on_dialog(self, message),
            // M223：导入已有版本向导（打开 / 选版本 / 选目标 / 预检 / 确认 / 退回 / 关闭）
            Message::Adopt(message) => self.on_adopt(message),
            Message::Agent(message) => {
                // `Esc` 先给弹窗：有弹窗时它属于「关掉这一层」，不属于 AI 栏的收起。
                if let crate::shell::agent::Message::Key(event) = &message {
                    if is_escape(event) && dialog::escape(self) {
                        return Task::none();
                    }
                }
                self.on_agent(message)
            }
            // 外壳导航轨（`src/shell/nav.rs`）发来的点选：翻成同一次路由跳转
            Message::Select(nav) => {
                // M457 的「离开实例页就清搜索关键词」不在这里了（M461）：它挪进了
                // `refresh_view`（那次调用就在下面两行内），于是 `Route::Agent` / `Route::Content` /
                // 弹窗里「去设置」那几条直接 `state.navigate` 的通路也一并覆盖。
                self.state.navigate(route_of(nav));
                self.remember_startup_page();
                self.view_dirty = true;
                self.refresh_view();
                Task::none()
            }
            // M300：左侧导航轨折叠 / 展开（正文在 `update/nav.rs`：`update.rs` 贴 400 行硬线）
            Message::ToggleNav => self.on_toggle_nav(),
            Message::DragWindow => self.on_drag_window(),
            Message::ResizeStart(direction) => self.on_resize_start(direction),
            Message::Minimize => self.on_minimize(),
            Message::ToggleMaximize => self.on_toggle_maximize(),
            Message::Close => self.on_close_window(),
            Message::CrashChrome(chrome) => self.on_crash_chrome(chrome),
            Message::OpenCrashReport => self.open_crash_report(),
            // M605：崩溃页的 AI 按钮 / 失败提示。判据与提示词在 `app/crash_analysis.rs`。
            Message::CrashAssistant => self.on_crash_assistant(),
            Message::CrashToggleFailure => {
                self.on_crash_toggle_failure();
                Task::none()
            }
            Message::Captured(target, screenshot) => self.on_captured(target, &screenshot),
            Message::Demo(message) => {
                // gallery 只是 harness：按下只打日志，不接业务（组件库要能脱离业务验收）
                diag!("[gallery] {} pressed", message.id());
                Task::none()
            }
        }
    }

    /// 启动：问窗口句柄 → 让后端发布首屏快照 → 决定主题。
    ///
    /// **首屏快照在 `Boot` 就抽干**（不是等第一拍）：截图通道在第 3 帧落盘，33 ms 的节拍
    /// 未必来得及到达，等节拍会把空页面拍进图里。
    fn on_boot(&mut self) -> Task<Message> {
        // M602：主窗身份由 boot 闭包里的 `window::open` 写进状态（daemon 的 boot 拿不到 `Id`，
        // 只能自己开窗）。句柄探测排在这里，不再问 `window::latest()`（PlanDoc/15 §2.2：
        // 不许猜「第一个 / 最新一窗」）。
        let mut tasks = Vec::new();
        match self.windows.id(super::windows::WindowKind::Main) {
            Some(id) => tasks.push(
                iced_window::run(id, super::window_alpha::probe_hwnd)
                    .map(move |hwnd| Message::WindowHandle(id, hwnd)),
            ),
            None => diag!(
                "[window] boot 时没有主窗身份：跳过句柄探测（整窗 α / 圆角会如实报 no-window）"
            ),
        }

        // M192：给动效帧泵定档（截图档关、CPU 档半速、GPU 档正常；`ULL_MOTION*` 可覆盖）。
        // 必须在第一次 `view()` 之前：页面主体的入场由 `pages/render.rs::render` 采样，配置晚了首屏就没有动效。
        self.configure_motion();

        // M117：启动日志一行 —— `[auth] msa client_id=configured|missing source=env|build|none`。
        // 判据（配没配 + 从哪来）在 `core::auth::microsoft::client_id_status()`，零网络；
        // 本 crate 不直接依赖 core，所以经 `unlucky_cli`（已是本 crate 的依赖）出面，
        // 免得 UI 侧把判据重算一遍、两份口径漂。日后看日志能一眼分辨
        // 「没配置」与「配了但登录失败」。
        diag!("{}", unlucky_cli::commands::msa_client_id_log_line());

        // 主题优先级：显式 `--theme` / `--screenshot-theme` > 设置文件 > 系统。
        // 截图通道**不读设置文件**（D30 可复现：同一份代码在两台机器上要出同一张图）。
        self.apply_config_theme();

        // M740：关闭按钮档位（`ui.window.close`）与启动页两键（`ui.startup.*`）从设置文件读回；
        // 截图通道不读（同 D30）。
        if self.options.screenshot.is_none() {
            let path = self.bridge.path();
            self.settings.language_appearance.close = pages::settings::general::close::read(path);
            self.settings.language_appearance.startup =
                pages::settings::general::startup::read(path);
        }

        // M93 外观取证开关（`ULL_APPEARANCE_*`）+ 启动那一行数值日志。
        // 必须在 `refresh_view` 之前：设置页要画的就是这份状态。
        self.appearance.apply_env();
        self.rebuild_ui();
        self.log_appearance("boot", None);
        // M187（r1 复审 P2-4）：启动这一拍的事实进启动器日志的缓冲（第一次启动时落盘）。
        boot_env::record_boot_log(self);

        // 交互模式且没显式指定主题 → 探系统；截图模式永不等（见 cli 模块文档）
        if self.options.wants_system_theme() {
            tasks.push(iced::system::theme().map(Message::SystemTheme));
        }

        // M104：助手栏的启动尾巴（窗口尺寸 adopt + 「拆出档直接落到独立页」）在 update/agent.rs。
        // **必须在 RefreshAll 之前**：那次 dispatch 会 `pump → auto_select`，把路由拉到实例详情，
        // 而 `sync_agent_route` 看到「不在 Agent 页却还是 Detached」就会把档位收回来——顺序反了
        // 就会出现「`ULL_AGENT_RAIL=detached` 启动后停在实例页」（r2 实测踩到）。
        self.boot_agent();

        // 「重新扫描实例目录 + 全部页面快照」：真 host 在这里发首批事件，mock 在构造时已预置。
        // M648：这是冷启动**唯一**的刷新发起入口（`CoreHost::build` 不再自带一次）；其中会话列表
        // 与 Java 页在后台跑，骨架先出、到货后各自填（取证见 `host/logs/refresh.rs` 的模块文档）。
        self.dispatch(AppCommand::RefreshAll);
        // M722：出图夹具（通知条 / 隔离档 / 运行态）。必须在 `RefreshAll` 的 pump 之后——
        // mock 的实例快照正是在那一拍落地的（产品路径读不到这些变量）。
        notice_fixture::apply(self);

        // 启动直达：取证开关 `ULL_START_ROUTE`（最高优先级，测试/取证用）> `ui.startup.*` 配置 >
        // 默认实例页（不导航，交给 `auto_select`）。未知环境值忽略。
        if let Some(route) = self.boot_route(boot_env::env_start_route()) {
            diag!("[boot] startup route → {route:?}");
            self.state.navigate(route);
            // 直达某一页时不要再被「自动选中第一条实例」拉回详情页。
            self.auto_selected = true;
            // M109：直达内容库时补一次检索（与页面内切换同一个入口）
            self.ensure_content_loaded();
        }
        account::force_account_state(self);
        // M187：启动失败弹窗的取证夹具（`ULL_DIALOG_FIXTURE`），必须在 `refresh_view` 之前。
        if let Some(mode) = dialog_fixture::apply(self) {
            diag!("[boot] ULL_DIALOG_FIXTURE → {mode}");
        }

        self.auto_select();
        self.view_dirty = true;
        self.refresh_view();
        // M641：构造之后的**显式**字体就绪步骤（债务台账 P18）。这里是唯一的产品入口：
        // 窗口已经开出来（`on_boot` 由开窗后的 `Task` 触发），首帧不被 17 MiB 的下载挡住；
        // 构造期（`App::with_presenter`）一次网络都不发。缓存命中时这一步就地注册、不起线程。
        tasks.push(self.font_step());
        // M604 取证夹具：不真崩溃也能出「主窗 + 崩溃窗同屏」的证据图（产品路径不设这个变量）。
        if boot_env::crash_window_fixture() {
            self.open_crash_fixture();
        }
        // M461 出图夹具：第一帧之后**真的**点一次尺寸 chip（同一条消息通路），于是
        // `ULL_MOTION_AT` 钉住的相位上有一张「逐格淡入走到一半」的图（见
        // `app/update/instances/view_mode.rs::grid_fixture`）。产品路径读不到这个变量。
        tasks.push(self.grid_fixture());

        // 空闲心跳从这里开始自续（它是唯一能在「没有帧事件」时戳醒 app 的时钟）
        tasks.push(heartbeat());

        Task::batch(tasks)
    }

    /// M192：给帧泵定档（策略全在 [`boot_env::motion_scale`]，这里只搬输入）。
    fn configure_motion(&mut self) {
        let pin = boot_env::env_motion_pin();
        let gpu = matches!(
            super::backend::effective_kind(),
            Some(crate::renderer::Kind::Wgpu)
        );
        let scale = boot_env::motion_scale(self.options.screenshot.is_some(), gpu, pin.is_some());
        motion::configure(scale, pin);
        // 打**帧泵实际拿到的**档位（不是刚算出的那个）：配置没生效时这一行会露馅。
        diag!(
            "[motion] scale={:.2} pin={:?} gpu={} screenshot={}",
            motion::scale().factor(),
            pin,
            gpu,
            self.options.screenshot.is_some()
        );
    }

    /// 空闲心跳：只有「不需要帧节拍」时才推进一拍，然后**无条件续排**下一拍。
    ///
    /// 为什么无条件续排：忙碌结束（游戏退出、toast 过期、观察窗关闭）之后没有别的东西会叫醒
    /// app，心跳链必须一直在，才能把低频时钟接回去。忙碌期间它只是每秒醒一次、什么都不做。
    fn on_heartbeat(&mut self) -> Task<Message> {
        // 动效时间轴也吃这一拍：窗口被遮挡 / 最小化 / 合成器不送绘制时，帧一个都不来，而
        // 「有轨道」又让下面的 1 Hz 推进整段停摆——那会让 `needs_frames()` 永远为真。心跳把
        // 轨道按单次上限（[`components::motion::pump::MAX_STEP_MS`]）推几步收尾，最坏的「没有帧」
        // 情况下 5 拍内自然退订；有帧时它只多推 64 ms/秒，看不出来。
        motion::advance();
        if !self.needs_frames() {
            let now = Instant::now();
            let elapsed = now.saturating_duration_since(self.last_tick).max(IDLE_TICK);
            self.last_tick = now;
            self.advance(elapsed);
        }
        // M192 真机取证（`ULL_MOTION_FIXTURE_AT`）：到点就**真的**导航一次。放在 advance 之后 ⇒
        // 这一拍是货真价实的空闲态；跳转后由 `update` 收尾的 `sync_motion` 起跑（与点击同一条路）。
        self.motion_fixture_after_idle();
        self.perf_walk();
        heartbeat()
    }
}

/// 空闲心跳的一拍：睡 1 秒再发 [`Message::Heartbeat`]。
///
/// 用 `Task::perform` + `std::thread::sleep` 而不是 `iced::time::every`：后者只在 tokio/smol
/// 后端提供（本 crate 的执行器是 thread-pool，Cargo.toml 不在 scope）。代价是每拍让线程池里
/// 一个线程阻塞 1 秒——按 1 Hz 算，对线程池（默认 = CPU 数）是可接受的占用。
fn heartbeat() -> Task<Message> {
    Task::perform(async { std::thread::sleep(IDLE_TICK) }, |()| {
        Message::Heartbeat
    })
}

#[cfg(test)]
mod download_wiring;

/// M722（NAVDEAD）：安装成功 → 实例页并选中新实例；取消 / 失败不跳。
#[cfg(test)]
mod install_nav_tests;

// M653：启动联网三段后置与离线失败的界面判据（真 host + 临时数据根）。
#[cfg(test)]
#[path = "tests/startup_net.rs"]
mod startup_net_tests;
