//! 节拍：推进一拍 / 派发指令 / 抽干事件（M119 从 `update.rs` 拆出来守 400 行硬线；纯搬不改）。
//!
//! ## 为什么这三件必须在一起
//!
//! `advance` → `pump` → `apply` → `refresh_view` 是同一条链：时间推进、事件抽干、状态落地、
//! 视图重建。拆开看每一段都无害，合起来才是「presenter 的异步事件在 UI 侧怎么被消费」的答案。
//!
//! ## 两个时钟的相位（M90 r3 / P2-2 的老账，代码里有细节）
//!
//! | 场景 | 时钟 | 周期 |
//! |---|---|---|
//! | 截图 / 有 Busy-Running 实例 / 有 toast / 派发后 3 s 观察窗 | `window::frames()` + 闸门 | 33 ms |
//! | 其余（空闲） | `Heartbeat` 自续链 | 1 s |
//!
//! ## M119 增加了什么
//!
//! [`App::pump`] 里多了一行 [`App::drain_agent`]：AI 助手的事件队列和 core 的事件队列同拍抽干，
//! 于是「右栗的未读/流式状态」和页面快照共享同一个刷新节奏（不会一个 30 Hz、一个 1 Hz）。

use crate::app::diag::diag;
use std::time::{Duration, Instant};

use unlucky_presenter::dto::{AppCommand, AppEvent, CoreEvent};
use unlucky_presenter::router::Route;
use unlucky_presenter::theme::CONFIG_POLL_TICKS;

use super::super::state::TICK_MS;
use super::*;

impl App {
    /// 推进一拍：后端消化时间 → 抽干事件 → 过期 toast → 偶发重读配置文件。
    ///
    /// `elapsed` 是真实流逝时间（毫秒级抖动是正常的：`MockBackend` 的脚本按累计时长走）。
    pub(in crate::app) fn advance(&mut self, elapsed: Duration) {
        let _span = crate::app::perf::span("advance");
        self.backend.tick(elapsed);
        self.pump();
        // M645：崩溃窗的读盘是后台作业，回程不经过 presenter 事件流（那条流会改共享正文）；
        // 每拍非阻塞收一次，落进崩溃窗自己的模型（`view/logs/crash_read.rs`）。
        self.poll_crash_snapshots();

        self.state
            .toasts
            .expire(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX));
        // M298 r1（复审 P2-1）：toast **退场腿**的唯一触发点。
        //
        // 进场腿自己续帧（`observe` 返回 moving ⇒ `refresh_view` 末尾重新置脏），但进场走完
        // 之后 `view_dirty` 是假的；等 3.6 s 后 `remaining_ms` 掉进退场窗口时**没有任何代码**
        // 把它重新置脏 ⇒ 那 150 ms 的收缩从不发生，`expire` 一抹胶囊就整块消失。
        //
        // 判据无副作用（`ToastTracks::needs_frame` 只读），置脏之后落到下面**既有的**
        // `if self.view_dirty { refresh_view() }` 上采样 —— `refresh_view` 没有变成每帧无条件
        // 调用，静止态（无提示 / 提示都在位）本行为假，M192「空闲不烧帧」不受影响。
        if self.toast_tracks.needs_frame(self.state.toasts.items()) {
            self.view_dirty = true;
        }

        // 设备码/授权码的倒计时（M114）：等待态每秒都要重画一次，否则「剩 900s」永远不动，
        // 用户会以为卡死了——这正是任务里「不得只转圈」的那一条。
        if self.state.device_login.phase == unlucky_presenter::dto::DeviceLoginPhase::Waiting {
            self.view_dirty = true;
        }
        // 中文字体下载（M168 / M641）：后台线程推进，这里只比对快照。变了就重建视图模型 ⇒ 设置页
        // 那一行从「正在获取中文字体…（16.9 MB）」翻到「已就绪 / 获取失败」，不需要用户再点一下；
        // 失败还会弹一条 Toast（`note_font_status`，M641）。
        self.note_font_status(crate::fonts::install::status());
        // Java 扫描（M175）：同一条「后台线程 + 快照」路数。进度（3/7）与结论都在里面，
        // 扫描期间按帧跑（见 `subscription::needs_frames`），扫完回到 1 Hz。
        self.hydrate_java_scan();
        // `ticks` 的单位是**33 ms 的一拍**，不是「advance 被调了几次」：空闲心跳一次跨 1 s，
        // 要记 30 拍，这样 `theme::config_poll_due`（30 拍 ≈ 1 秒）在两种时钟下语义一致。
        let ticks = elapsed.as_millis().div_euclid(u128::from(TICK_MS));
        let ticks = u64::try_from(ticks).unwrap_or(u64::MAX).max(1);
        let bucket_before = self.ticks / 30;
        self.ticks += ticks;
        let bucket_after = self.ticks / 30;

        // 外部（AI / CLI）改了配置文件：主题跟着换，其余外观项等玻璃/背景 mission。
        //
        // 判据用**跨越**而不是 presenter 的 `config_poll_due(ticks)`（整除）：两个时钟的相位不同
        // （帧节拍按 33 ms 累加、空闲心跳按 30 拍累加），整除判定一旦错过一次就**再也命中不了**
        // ——实测 ticks=137 之后每拍 +30 永远不整除，配置轮询静默死掉。间隔真源仍是
        // `CONFIG_POLL_TICKS`（30 拍 × 33 ms ≈ 1 秒）。截图通道不轮询（D30 可复现）。
        let poll_due = self.ticks >= self.config_due_at;
        if poll_due {
            // 追到「当前 ticks 之后的第一个间隔点」，避免心跳把相位拖飞
            self.config_due_at = self.ticks + CONFIG_POLL_TICKS;
        }
        let reloaded =
            !self.has_screenshot() && poll_due && self.bridge.reload_if_changed().is_some();
        if reloaded {
            diag!("[settings] 配置文件变了，重读主题 + 外观");
            self.apply_config_theme();
            // M93：外观也热切（面板 α / 背景图 / 配色来源 / 整窗 α 都在里面）。
            self.reload_appearance();
            // M174：助手那四项也一样（`ull config set ai.* …` 改完 1 秒内可见；脏草稿不覆盖）。
            self.hydrate_ai_settings();
            // M175：Java 三键同理（外部改了内存 / JVM 参数 / 默认 JDK，设置页 1 秒内跟上）。
            self.hydrate_java_settings();
        }

        // M655：重扫观察窗的**兜底放行**。与「快照落地」那条清标记（`pump`）是两个来源，
        // 日志与语义都分开（见 `update/instances/rescan.rs`）：已就绪之后 presenter 不再报
        // `Stalled`，扫描挂死时这是按钮唯一的出路。
        if self.expire_rescan_if_due(Instant::now()) {
            self.view_dirty = true;
        }
        if self.view_dirty {
            self.refresh_view();
        }

        // M309：**首帧真的画出来了** ⇒ 这一版「进得了主界面」，清掉「升级尝试」标记 + 删旧备份。
        // 判据是 `frames > 0`（至少一条帧事件走完 = view() 构建 + 绘制都成功过）且 `ticks > 0`
        // （落在这第一拍之后）——只认「事件循环起来了」会把「一画界面就崩」的坏版本判成成功。
        // 未登记数据根时（单测 / 出图通道）它整个是空操作，一个盘文件都不碰。
        super::rollback::confirm_after_first_frame(self);

        // 取证开关（`ULL_TICK_TRACE=1`）：每跨过 30 拍（≈1 秒）打一行。
        // 忙碌态由帧节拍跨桶（≈1 行/秒），空闲态由心跳一次 +30 跨桶（**也是 1 行/秒**）——
        // 两种时钟都用同一把尺子，所以 trace 的密度本身就是「时钟在跑」的证据。
        if bucket_after != bucket_before && std::env::var_os("ULL_TICK_TRACE").is_some() {
            diag!(
                "[tick] n={} frames={} refreshes={} clock={} motion={}",
                self.ticks,
                self.frames,
                self.refreshes,
                if self.needs_frames() {
                    "frames"
                } else {
                    "idle-1hz"
                },
                // M192：动效时间轴已结算的帧数（每秒一行 ⇒ 这一列的增长速度就是动画的实际帧率，
                // 也是「动画期间重绘成本」的记账口径，见报告）
                crate::app::components::motion::samples()
            );
        }
    }

    /// 派发一条指令并**立刻**抽干它带出来的事件（不本地回显，等价于 Slint 版的 `dispatch`）。
    pub(in crate::app) fn dispatch(&mut self, command: AppCommand) {
        let span = crate::app::perf::command_span(&command);
        self.backend.dispatch(command);
        drop(span);
        // 观察窗：命令发出后 3 秒内保持帧订阅，等后端把第一条事件交回来
        // （真 host 是异步的，派发瞬间状态还没变；不设这个窗口，空闲态的帧订阅永远不会打开）。
        self.watch_until = Some(Instant::now() + WATCH_WINDOW);
        self.pump();
    }

    /// 抽干事件队列并逐条 `apply`（**唯一**的状态写入口）。
    pub(in crate::app) fn pump(&mut self) {
        let _span = crate::app::perf::span("pump");
        // M119：AI 助手的事件队列与 core 的事件队列**同拍**抽干（顺序无关：两个队列互不依赖）。
        // 抽出来的这批事件经 `Message::Agent(Events)` 回流，见 `update/agent.rs`。
        self.drain_agent();

        let events = self.backend.drain_events();
        if events.is_empty() {
            return;
        }
        let mut clean_scan = false;
        for event in events {
            // M160：预检之后**没有冲突**就不打扰用户——直接带着"全部保留"往下导。
            if matches!(
                &event,
                unlucky_presenter::dto::AppEvent::Core(unlucky_presenter::dto::CoreEvent::Pack(
                    pack
                )) if matches!(&**pack, unlucky_presenter::dto::PackEvent::Scan(scan) if scan.is_clean())
            ) {
                clean_scan = true;
            }
            // M223：导入向导「在等回程」只认事件到达（派发时置位、这里解除），
            // 于是连点「确认」不会写两条实例记录，界面也不会一直转圈。
            let settled_adopt = matches!(
                &event,
                unlucky_presenter::dto::AppEvent::Core(unlucky_presenter::dto::CoreEvent::Adopt(_))
            );
            // M655：重扫的**正常完成**信号（清标记的来源 ①；来源 ②「观察窗到期」在 `advance`）。
            // 两条刻意分开：排障时要能分辨「完成了」与「超时放开的」（见 `instances/rescan.rs`）。
            let rescan_finished = matches!(
                &event,
                unlucky_presenter::dto::AppEvent::Core(
                    unlucky_presenter::dto::CoreEvent::InstancesChanged(_)
                )
            );
            // M722（NAVDEAD ①-B）：**安装成功**才发 `InstanceInstalled`（presenter 在登记成功之后
            // 才发；取消 / 失败没有这条事件）。跳到实例页并选中新实例：先落一级页再压详情，
            // 于是返回栈是「实例列表 ← 详情」，不是「下载 ← 详情」。
            if let AppEvent::Core(CoreEvent::InstanceInstalled(id)) = &event {
                self.state.navigate(Route::Instances);
                self.state.navigate(Route::Detail(id.clone()));
                self.auto_selected = true;
                self.view_dirty = true;
            }
            self.state.apply(event);
            if settled_adopt {
                self.settle_adopt();
            }
            if rescan_finished {
                self.settle_rescan_on_snapshot();
            }
        }
        self.view_dirty = true;
        self.auto_select();
        self.refresh_view();
        // 派发放在循环之后：`dispatch` 自己会再 pump 一次，在循环里调会把事件顺序搅乱。
        if clean_scan {
            self.continue_import_after_clean_scan();
        }
    }

    /// 首屏快照到位后**自动选中第一行**（桌面 list-detail 的惯例：右栏不该开局就是空的）。
    ///
    /// 只做一次：用户点「返回」回到列表后，再刷新实例列表也不会把他弹回详情页。
    /// 选中这件事走的是 `AppState::navigate`（路由栈），不是本地选中字段——于是「当前选中」
    /// 永远等于「路由栈顶」，用户点返回时栈语义自然成立。
    pub(in crate::app) fn auto_select(&mut self) {
        if self.auto_selected || self.state.route() != &Route::Instances {
            return;
        }
        let Some(first) = self
            .state
            .tiles()
            .first()
            .map(|cell| cell.instance.id.clone())
        else {
            return;
        };
        self.auto_selected = true;
        self.state.navigate(Route::Detail(first));
        self.view_dirty = true;
    }
}
