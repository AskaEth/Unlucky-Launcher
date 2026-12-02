//! 崩溃窗正文的**异步读盘**（M645 r2）：后台作业 + 回程通道 + 加载态。
//!
//! ## 为什么必须异步
//!
//! 崩溃是游戏刚挂的那一刻。M587 实测 24 MB / 20 万行的会话整份读取 3.7~4.3 s；压在 UI 线程上
//! 就是「启动器好像一起死了」。这里把读盘交给 presenter `host::logs_load` 的后台作业
//! （`CoreHost::spawn_session_snapshot`，与 M587 同一个 `job::spawn` / `logs::open`），
//! UI 线程只做发起与 `try_recv`。
//!
//! ## 为什么是「一条请求一条通道」
//!
//! 崩溃窗不是主窗日志页：读回来的行不能落进共享 `log_lines`，也不该改 `selected_session`。
//! 每次请求一条独立通道（发送端在 presenter 的作业线程，接收端在这条线程），旧请求的结果
//! 从构造上就到不了新请求——不需要请求代次，也不会串到别的崩溃场。
//!
//! ## 中间态
//!
//! 发起那一拍只把 `pages::Logs.loading` 置位（页面画加载块，见 `pages/logs.rs` 的 `body`）；
//! 窗口照常出壳（页头来自 `view::logs::crash_model`）。作业回程或线程失败 ⇒ 收起加载态：
//! 成功填正文/结论，失败退化成「无正文」空态，不是一整扇空白窗。
//!
//! ## 线程归属
//!
//! 注册表是 `thread_local`：发起（`note_launch_end` → `refresh_view`）与轮询
//! （`advance` → `poll_crash_snapshots`）都在 UI 线程（用例里是各自的测试线程，互不串台）。
//! 后台线程只负责 `send`。

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, TryRecvError};

use unlucky_presenter::dto::{DiagnosisReport, LogLine, SessionId};
use unlucky_presenter::host::CoreHost;

use crate::app::diag::diag;
use crate::app::state::App;

use super::{diagnosis_of, line_of};

/// 一条回程载荷：`(解析出的真 id, 行, 结论)`——与 presenter 的
/// `host/logs_load.rs::SessionSnapshotResult` 同形（那边是元组，不依赖私有模块里的结构体）。
pub(in crate::app) type CrashSnapshotWire =
    (Option<SessionId>, Vec<LogLine>, Option<DiagnosisReport>);

/// 一条在飞的「崩溃窗按会话读盘」作业。
struct PendingCrashRead {
    session: String,
    rx: Receiver<CrashSnapshotWire>,
}

thread_local! {
    /// 在飞的读盘作业（只放发起/轮询的那条线程）。
    static CRASH_READS: RefCell<Vec<PendingCrashRead>> = const { RefCell::new(Vec::new()) };
}

impl App {
    /// 开窗那一拍：起后台作业、把正文位置成加载态。
    ///
    /// 拿不到读盘环境（mock / 内存桥 / 出图通道）⇒ 什么都不做：崩溃窗保持 M645 之前的
    /// 共享投影（那一类进程根本没有盘可读）。**这里不读盘**——同步读会把 M587 的 3.7 s 卡顿
    /// 搬回 UI 线程。
    pub(in crate::app) fn start_crash_snapshot(&mut self, session: &str) {
        let Some(env) = self.crash_logs_env() else {
            return;
        };
        let rx = CoreHost::spawn_session_snapshot(env, session.to_owned());
        // 先清掉别的场（崩溃窗已经换成这一场了）；旧通道随 Drop 关闭，作业线程 send 失败即退出。
        CRASH_READS.with(|reads| {
            let mut reads = reads.borrow_mut();
            reads.retain(|job| job.session == session);
            reads.push(PendingCrashRead {
                session: session.to_owned(),
                rx,
            });
        });
        if let Some(crash) = self.crash.as_mut() {
            crash.logs.loading = true;
        }
        diag!("[crash] 读盘作业已派出 session={session}");
    }

    /// 每拍一次：把已回程的作业落进崩溃窗（非阻塞）。
    ///
    /// 成功 ⇒ 正文/结论整份换上、收起加载态；线程失败（发送端断开且没有结果）⇒ 同样收起加载态，
    /// 退化成「无正文」的空态。两种情况都置 `view_dirty`，下一拍重建页头。
    pub(in crate::app) fn poll_crash_snapshots(&mut self) {
        let Some(session) = self.crash.as_ref().map(|crash| crash.session.clone()) else {
            return;
        };
        let finished = take_finished(&session);
        if finished.is_empty() {
            return;
        }
        let Some(crash) = self.crash.as_mut() else {
            return;
        };
        for result in finished {
            match result {
                Ok((_resolved, lines, diagnosis)) => {
                    crash.logs.lines = lines.iter().map(line_of).collect();
                    if let Some(report) = diagnosis
                        .as_ref()
                        .filter(|report| !report.diagnosis.rule.is_empty())
                    {
                        crash.logs.findings = vec![diagnosis_of(&report.diagnosis)];
                    }
                }
                Err(()) => {
                    diag!("[crash] 读盘作业没有回程（后台线程失败）session={session}");
                }
            }
            // 成功 / 失败都收起加载态：失败是「正文不可用」，不是永远转圈。
            crash.logs.loading = false;
        }
        self.view_dirty = true;
    }
}

/// 取走这一场**已经回程**的作业结果（没有就返回空；还在飞的原样留在注册表里）。
fn take_finished(session: &str) -> Vec<Result<CrashSnapshotWire, ()>> {
    CRASH_READS.with(|reads| {
        let mut reads = reads.borrow_mut();
        let mut finished = Vec::new();
        let mut index = 0;
        while index < reads.len() {
            if reads[index].session != session {
                index += 1;
                continue;
            }
            match reads[index].rx.try_recv() {
                Ok(snapshot) => {
                    finished.push(Ok(snapshot));
                    reads.remove(index);
                }
                // 发送端断了却没有结果：后台线程 panic / 没来得及 send。
                Err(TryRecvError::Disconnected) => {
                    finished.push(Err(()));
                    reads.remove(index);
                }
                Err(TryRecvError::Empty) => index += 1,
            }
        }
        finished
    })
}
