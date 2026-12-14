//! 启动刷新的四段分工与**可延后两段**的后台回程（M648）。
//!
//! ## 取证：四段里谁真的挡在首帧前
//!
//! 判据只有一条：**默认启动路由的首帧会把它画出来、且影响首帧可见内容**。
//! 「代码路径在首帧读过它」不算——克隆进 `pages::Model` 与「画到屏幕上」是两件事
//! （`pages::render` 只渲染当前屏）。
//!
//! | 段 | 首帧可见性（file:line） | 判定 |
//! |---|---|---|
//! | `refresh_accounts` | 导航轨底部头像位：`app/view.rs:167` → `app/view/rail.rs:37` → `presenter/src/state/accounts.rs:76`；头像位每屏每帧都画 | **必需** |
//! | `logs::sessions` | 只有日志屏画（`app/view/logs.rs:84` 起）；默认首屏是实例页 | **可延后** |
//! | `settings::groups` | `app/view.rs:345` 每帧克隆，但消费方只有设置屏（`pages/settings/download.rs:215` / `mcp/mod.rs:234`）；默认首屏不渲染它 | **可延后** |
//! | `refresh_java` | 只有「启动被 Java 拦下」的弹窗读（`app/dialog.rs:202`），默认首屏不画 | **可延后** |
//!
//! **M648 r1 订正**：上一版把 `settings::groups` 判成必需，依据是 `app/view.rs:345` 每帧克隆——
//! 那把尺子与 `logs::sessions` / `refresh_java` 的结论自相矛盾（那两段也有首帧代码路径读到它们）。
//! 按「首帧**画到**」这把尺子，settings 同样可延后。本 mission **仍把它留在同步**，理由与影响：
//!
//! 1. **成本不是问题**：`settings::groups` 只有三个小分组（download + mcp + M697 的 account），不扫盘、不起子进程；
//!    M648 之后 `cmd RefreshAll` 实测 < 50ms 已包含它（与 M580 的 530–757ms 不是同一量级）。
//! 2. **既有同步契约在 scope 外**：`App::dispatch(RefreshAll)` 一返回就读 `app.settings_snapshot()`
//!    的接线用例在 `app/update/settings/{download,mcp,actions}_tests.rs`；把 settings 改异步会改这些
//!    用例的语义，而它们不在 M648 的 scope 内。
//! 3. **影响**：若将来也搬走，设置屏若在首拍就被打开会先画演示行（`pages/settings/state.rs:81-89`）
//!    再换真控件——那是**非默认首屏**的一次内容闪换；默认启动路径（实例页）看不到。
//!
//! 所以 M648 搬的是两段**又贵又能延后**的：`java::page` 逐个候选跑 `java -version`
//! （`core/src/game/java/probe.rs:131`）与可能很大的会话索引。账户留在同步是因为它是每屏都画的
//! 导航轨。主题/外观**不从 `settings::groups` 来**：`apply_config_theme` 读 `SettingsBridge::load`
//! （`app/state/theme.rs:171-175`，构造期 `app/state/construct.rs:95` 已读过一次），与
//! `CoreEvent::SettingsChanged` 无关。
//!
//! ## 冷启动只发起一次
//!
//! `CoreHost::build` 不再调 `refresh_all`（M648 删掉双跑的一半）；唯一入口是界面 `Message::Boot`
//! 的 `AppCommand::RefreshAll`（`app/update.rs` 的 `on_boot` → `host/dispatch.rs`）。四段的请求
//! 次数记在 `Startup::requests`（仅测试），给「冷启动全程各只一次」留判据。
//!
//! ## 回程为什么是一条窄槽而不是新的 `HostTask` 变体
//!
//! `HostTask` 的穷尽 match 在 `host/handle.rs`，不在 M648 的文件作用域内；给枚举加变体必然把
//! 那个 match 撑成 E0004。所以两段走 [`job::spawn`] + 这条窄槽：后台线程塞进
//! `(代次, 发车时的已发计数, 整份快照)`，`tick` 认领后经**同一个** `CoreHost::send` 发既有
//! `CoreEvent`。代次口径与 `log_epoch` / `adopt_epoch` / `HostTask::Instances` 是同一套：每轮
//! 启动刷新 +1，对不上整份丢。
//!
//! `sent` 计数补的是**同代次里的插队**：`AppCommand::RefreshLogSessions` 与安装回程
//! (`HostTask::Java`) 持有更新的事实，但它们不在本文件里，没法替它们换代次；它们经
//! `CoreHost::send` 发过同类事件这件事由 `logs_sent` / `java_sent` 记着，发车时读数与认领时
//! 不一致 ⇒ 启动结果已过期，丢掉。
//!
//! ## 骨架与首帧
//!
//! 两段未到时页面画的是各自**已有的空态**：日志页会话卡的空态是一句话（`pages/logs/sessions.rs`
//! 模块文档的「0 场 → 不能是一块空白」），Java 的「全是待尝试」在拦截弹窗里判成**没有结论**
//! （`app/dialog/guard.rs:112`）。主题/外观与这两段无关（见上表），所以不存在「先深后浅」。

use std::sync::{Arc, Mutex};

use crate::dto::{CoreEvent, JavaPageView, LogSession};

use super::{java, job, logs, settings, CoreHost};

/// 四段在账本里的稳定下标（测试按它读次数，不按名字比）。
pub(super) const LOGS: usize = 0;
/// 账户段（同步，见模块文档的表）。
pub(super) const ACCOUNTS: usize = 1;
/// 设置组段（同步）。
pub(super) const SETTINGS: usize = 2;
/// Java 页段（可延后）。
pub(super) const JAVA: usize = 3;

/// 启动刷新的运行时账（M648）。
#[derive(Default)]
pub(super) struct Startup {
    /// 本轮启动刷新的代次：`refresh_all` 每轮 +1，旧轮的回程整份丢。
    pub(super) epoch: u64,
    /// 两段可延后回程的窄槽（见模块文档）。
    pub(super) outbox: Arc<Mutex<Vec<Reply>>>,
    /// 启动段派出以来，`LogSessionsChanged` 经 `CoreHost::send` 发出去过几次。
    pub(super) logs_sent: u64,
    /// 同上，`JavaChanged` 的次数。
    pub(super) java_sent: u64,
    /// 四段各自被请求的次数（M648：冷启动必须各 1 次）。
    #[cfg(test)]
    pub(super) requests: [usize; 4],
}

/// 可延后两段的后台回执（经 [`Startup::outbox`] 回到 host 线程）。
pub(super) enum Reply {
    /// 会话索引整份快照。
    Logs {
        /// 派发时的 [`Startup::epoch`]。
        epoch: u64,
        /// 派发时的 [`Startup::logs_sent`]。
        sent: u64,
        /// 扫出来的会话列表。
        sessions: Vec<LogSession>,
    },
    /// Java 页整份快照。
    Java {
        /// 派发时的 [`Startup::epoch`]。
        epoch: u64,
        /// 派发时的 [`Startup::java_sent`]。
        sent: u64,
        /// 发行版 / 回退链 / 本地运行时。
        page: Box<JavaPageView>,
    },
}

impl CoreHost {
    /// 立刻重发一份 Java 页（用户动作触发的同步路径：装 Java / 改设置之后）。
    ///
    /// 启动段在飞时这一份比它新：`send` 会推高 [`Startup::java_sent`]，于是那份迟到的启动
    /// 快照在 [`CoreHost::settle_startup_replies`] 里被认出过期（不需要换代次，也就不会
    /// 顺手把还没到的会话列表一起作废）。
    pub(super) fn refresh_java(&mut self) {
        let page = java::page(
            &self.env,
            self.java_chain.clone(),
            self.java_busy,
            &self.java_message,
        );
        self.send(CoreEvent::JavaChanged(page));
    }

    /// 认领可延后两段的后台回执（`tick` 每拍一次；没有回执时是一次空 `take`）。
    pub(super) fn settle_startup_replies(&mut self) {
        let replies = {
            let mut slot = self
                .startup
                .outbox
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            std::mem::take(&mut *slot)
        };
        for reply in replies {
            match reply {
                Reply::Logs {
                    epoch,
                    sent,
                    sessions,
                } if epoch == self.startup.epoch && sent == self.startup.logs_sent => {
                    self.send(CoreEvent::LogSessionsChanged(self.with_running(sessions)));
                }
                Reply::Java { epoch, sent, page }
                    if epoch == self.startup.epoch && sent == self.startup.java_sent =>
                {
                    self.send(CoreEvent::JavaChanged(*page));
                }
                _ => {}
            }
        }
    }

    /// 开一轮启动刷新的代次（两段共用；见模块文档「代次口径」）。
    pub(super) fn next_refresh_epoch(&mut self) -> u64 {
        self.startup.epoch = self.startup.epoch.wrapping_add(1);
        self.startup.epoch
    }

    /// 记一次请求（M648 的「冷启动四段各只一次」账本）。
    fn note_startup_request(&mut self, _segment: usize) {
        #[cfg(test)]
        {
            self.startup.requests[_segment] += 1;
        }
    }

    /// 账户段：同步（导航轨头像位首帧就读，见模块文档）。
    pub(super) fn request_accounts(&mut self) {
        self.note_startup_request(ACCOUNTS);
        self.refresh_accounts();
    }

    /// 设置组段：同步——**不是首帧必需**（M648 r1 订正把它判成可延后），留在同步是因为成本小
    /// （三个小分组）且 `RefreshAll` 返回即快照可见是 scope 外接线用例的既有契约。理由与影响见
    /// 模块文档「M648 r1 订正」那一段。
    pub(super) fn request_settings(&mut self) {
        self.note_startup_request(SETTINGS);
        self.send(CoreEvent::SettingsChanged(settings::groups(&self.env)));
    }

    /// 会话列表段：后台读索引（`logs::sessions`），回程带代次与已发计数。
    pub(super) fn request_log_sessions(&mut self, epoch: u64) {
        self.note_startup_request(LOGS);
        let env = self.env.clone();
        let outbox = Arc::clone(&self.startup.outbox);
        let sent = self.startup.logs_sent;
        job::spawn("startup-logs", move || {
            let sessions = logs::sessions(&env);
            push(
                &outbox,
                Reply::Logs {
                    epoch,
                    sent,
                    sessions,
                },
            );
        });
    }

    /// Java 页段：后台探测（`java::page` 会跑若干次 `java -version`），回程带代次与已发计数。
    pub(super) fn request_java(&mut self, epoch: u64) {
        self.note_startup_request(JAVA);
        let env = self.env.clone();
        let outbox = Arc::clone(&self.startup.outbox);
        let sent = self.startup.java_sent;
        job::spawn("startup-java", move || {
            let page = java::page(&env, Vec::new(), false, "");
            push(
                &outbox,
                Reply::Java {
                    epoch,
                    sent,
                    page: Box::new(page),
                },
            );
        });
    }
}

/// 塞一条回执（后台线程侧；毒锁不丢回执）。
fn push(outbox: &Mutex<Vec<Reply>>, reply: Reply) {
    outbox
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(reply);
}

#[cfg(test)]
impl CoreHost {
    /// 四段被请求次数的账本（顺序见 [`LOGS`] / [`ACCOUNTS`] / [`SETTINGS`] / [`JAVA`]）。
    pub(crate) fn startup_requests(&self) -> [usize; 4] {
        self.startup.requests
    }
}

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;
