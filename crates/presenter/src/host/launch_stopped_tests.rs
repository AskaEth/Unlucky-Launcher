//! M608：`LaunchFinished.killed` → 磁贴 `Failed { cause: Stopped }` 的**唯一那行接线**的回归网。
//!
//! ## 为什么必须走 `host.handle(HostTask::LaunchEnd(..))`
//!
//! `host/handle.rs` 里的 `LaunchFailureCause::of(.., finished.killed)` 是 `killed` 进入磁贴的
//! **唯一**入口。直接调 `of(.., true)` 的用例（`app-iced` 的 `a_user_stopped_tile_is_not_a_crash`）
//! 绕过这个 call site —— 把它写成常量，那边照样绿（M608 r1 复审的 P2-1 实测：`killed && false`
//! 之后 presenter 559 条全绿、app-iced 1707 条全绿，症状会静默回归）。
//!
//! ## 夹具为什么借 `launch_state_tests`
//!
//! 那边的 `host_with_instance` / `instances_from_events` 就是「真盘面 + 真事件流」的同一份夹具；
//! 两条都只被本 crate 的用例用，所以收成 `pub(super)` 而不是各抄一份（抄一份就是两个会漂的真相
//! 源）。本文件独立成篇是因为 `launch_state_tests.rs` 已 382 行，贴着 400 行硬线。

use super::launch_state_tests::{host_with_instance, instances_from_events};
use super::*;
use crate::dto::{LaunchFailureCause, LaunchFinished, LogOutcome};

/// **用户点停止（`killed: true`）⇒ 磁贴落 `Stopped`**，且经得住一次刷新。
///
/// 抓得住：`of` 的**第四个实参**被写成常量（`true` / `false`）、传错位（与 `exit_code` 互换）、
/// 或者干脆忘记传 —— 三种写法本条都会红。
/// 抓不住：core 那三行 `reason` 映射（`if killed { Killed } else { Exit }`）——那要真进程
/// （本 mission 的「没验的部分」第 1 条）。
/// 反向锚（同形 `killed: false` ⇒ `Crashed{exit_code}`）在
/// `launch_state_tests::a_launch_end_without_a_stage_reports_the_outcome_not_a_start_failure`，
/// 不在这里重写。
#[test]
fn a_user_stopped_launch_end_reaches_the_tile_as_stopped() {
    let (mut host, id, _root) = host_with_instance("stopped-tile");
    // 与真崩溃逐字段同形，只差 `killed`（M607 的权威事实：核心层 `launcher_stopped()`）。
    host.handle(HostTask::LaunchEnd(Box::new(LaunchFinished {
        killed: true,
        terminated_externally: false,
        id: id.clone(),
        session: "20261031T120000-5eed01".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 3_000,
        failure: None,
    })));

    let stopped = InstanceRuntime::Failed {
        cause: LaunchFailureCause::Stopped { exit_code: Some(1) },
    };

    // ① 收尾那一拍发出的事件（磁贴的实时更新源）。
    let sent = host
        .drain_events()
        .into_iter()
        .find_map(|event| match event {
            AppEvent::Core(CoreEvent::InstanceRuntimeChanged {
                id: changed,
                runtime,
            }) if changed == id => Some(runtime),
            _ => None,
        })
        .expect("LaunchEnd 必须发 InstanceRuntimeChanged");
    assert_eq!(sent, stopped, "killed 在收尾那一拍就要落成 Stopped");

    // ② 随后的刷新快照（刷新不许把它打回 Crashed / Idle）。
    let tile = instances_from_events({
        host.refresh_instances();
        host.pump_instances();
        host.drain_events()
    })
    .into_iter()
    .find(|instance| instance.id == id)
    .expect("实例存在");
    assert_eq!(
        tile.runtime, stopped,
        "用户停止在磁贴上要落成 Stopped（不是「游戏崩溃」），且经得住一次刷新"
    );
}
