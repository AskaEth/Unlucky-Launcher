//! M505 r1（复审 P1）：**闸门必须可破** —— 「扫描超时 · 重新扫描」是真恢复路径，不是空操作。
//!
//! ## 为什么要这一份
//!
//! 去重闸门把并发压到 1，于是「已经有一趟在飞」时的请求一律走合并。而**恢复按钮**唯一的用武之地
//! 恰恰是「那一趟可能永远不回来」：初版把它归成 `Ask::Unchanged`（被在飞那趟直接满足）⇒ 用户点了
//! 没有任何动静（不派线程、不换代次、连 `Scanning` 相位都不发），扫描线程一挂死，本会话的实例
//! 列表就再也不更新、且无提示。修法是 [`CoreHost::retry_scan`]：**放弃在飞那一轮**
//! （`Scan::release`，不动代次）+ 立刻派新一趟。
//!
//! ## 三条判据各自的「改坏就该红」（**实测**原文，复审 r2 P2-1 校正过 ①）
//!
//! | 用例 | 变异 | 实测红在哪句 |
//! |---|---|---|
//! | [`a_retry_after_a_stall_starts_a_fresh_scan_with_the_next_epoch`] | **两处**：`dispatch.rs` 的 `AppCommand::RefreshInstances` 改回 `self.refresh_instances_unchanged()`，**并且**删掉 `request_scan` 里 `if overdue { release }` 那四行 | 第 78 行 `assert_eq!(host.instances_scan.epoch(), 2, "超时后点「重新扫描」必须领一个新代次（实际 {}）")`（`left: 1, right: 2`） |
//! | [`an_abandoned_rounds_late_result_must_not_release_the_new_rounds_gate`] | `settle_scan` 里删掉 `if epoch != self.instances_scan.epoch() { return; }` | 第 164 行：`assert!(host.instances_scan.in_flight(), "被放弃那一轮的迟到结果把**新那趟**的闸门放开了 …")`（被清成 false） |
//! | [`an_overdue_scan_does_not_wedge_the_session`] | `request_scan` 里删掉那四行自愈 | 第 221 行：`assert_eq!(host.instances_scan.epoch(), 2, "在飞那趟已经超时 ⇒ 纯刷新必须放开闸门重派…")`（`left: 1, right: 2`） |
//!
//! ### 用例 ① 为什么是「两处」而不是「一处」（复审 r2 P2-1）
//!
//! 自 r1 起有**两条独立机制**保证「超时之后的请求一定拿到新一趟」：`retry_scan` 的 `release()`
//! 与 `request_scan` 的 `overdue()` 自愈。用例 ① 先把这一轮上限压到 0 再 `tick` 报超时 ⇒ 那一刻
//! 扫描**已经是 overdue**，所以**只**把 `RefreshInstances` 改回纯刷新时，自愈会先接住（照样
//! `release` + 领新代次 + 起第二条线程）——实测用例 ① 仍绿，整套红在
//! [`an_abandoned_rounds_late_result_must_not_release_the_new_rounds_gate`] 的**前提**断言
//! （第 148 行「前提：重试领了代次 2」，`2 passed; 1 failed`）。
//!
//! ⇒ 用例 ① 钉的是**结果**：「超时之后一定有新一趟」（走哪条入口都行），**不是**
//! 「`RefreshInstances` 走的是哪个入口」。后者由 `retry_scan` 这个语义入口保证，而它在 UI 上与自愈
//! **等价**：面板上的「重新扫描」只画在 `ScanPhase::Stalled` 里（`app-iced/src/pages/instances/
//! detail/scan.rs`），`Stalled` 只在判超时之后发 ⇒ 用户能点到按钮时扫描必然 overdue。
//! 详见 `CoreHost::retry_scan` 的文档。
//!
//! 三条都**不量**真实 15 s：超时用 `shorten_budget(Duration::ZERO)` 压到 0 再 `tick`
//! （阈值本身仍是 `SCAN_STALL`），扫描体用探针按在闸门下，于是「在飞」是可控的。

use std::time::Duration;

use crate::dto::{AppCommand, Backend};

use super::probe::{clear_probe, install_probe, release_all, wait_active};
use super::tests::{epoch_of, host_with, next_scan, snapshots};

// ------------------------------------------------------------------ 判据 ①：超时后的重试真的重扫

/// **超时之后点「重新扫描」必须真起第二趟（新代次）**，被放弃那一轮的迟到结果不许落地。
///
/// 抓得住（**两处一起拆**，见文件头）：`retry_scan` 的 `release()` 与 `request_scan` 的 `overdue()`
/// 自愈都拆掉 ⇒ 代次停在 1、`probe.spawned()` 停在 1，第 78 行红。
/// **抓不住**（复审 r2 实测）：光把 `RefreshInstances` 改回纯刷新——那一刻扫描已经 overdue，自愈
/// 先接住，本条仍绿；整套红在另一条用例的前提断言上。本条验的是**结果**（超时之后一定有新一趟）。
/// 抓不住（本来就）：真实 15 s 阈值合不合适（那要真盘压测）；线程真的 panic 时的行为（这里是
/// 「回不来看起来一样」，用探针模拟）。
#[test]
fn a_retry_after_a_stall_starts_a_fresh_scan_with_the_next_epoch() {
    let (mut host, env, _ids, _guard) = host_with("retry-stall", 1);
    let _ = host.drain_events();
    let root = env.game.root().to_path_buf();
    let (probe, release) = install_probe(root.clone());

    // 第一趟：真线程，停在探针闸门下（= 在飞，而且「回不来」）
    host.refresh_instances();
    wait_active(&probe, 1);
    assert_eq!(host.instances_scan.epoch(), 1, "前提：第一趟就是代次 1");

    // 把这一轮的上限压到 0，下一拍就该报超时（阈值本身仍是 SCAN_STALL，这里只是不等 15 s）
    host.instances_scan.shorten_budget(Duration::ZERO);
    host.tick(Duration::from_millis(1));
    let _ = host.drain_events();
    assert!(
        host.instances_scan.in_flight(),
        "前提：报超时**不掐线程**，那一趟仍然在飞（这正是「按钮必须有破闸能力」的现场）"
    );

    // 用户点「扫描超时 · 重新扫描」
    host.dispatch(AppCommand::RefreshInstances);

    assert_eq!(
        host.instances_scan.epoch(),
        2,
        "超时后点「重新扫描」必须领一个新代次（实际 {}）",
        host.instances_scan.epoch()
    );
    assert!(
        host.instances_scan.in_flight(),
        "重试之后闸门必须被新那趟占住"
    );
    wait_active(&probe, 2);
    assert_eq!(
        probe.spawned(),
        2,
        "必须**真**起第二条扫描线程（实际 {} 条）——这条请求不是纯刷新",
        probe.spawned()
    );

    // 放行两条：被放弃那一轮（代次 1）先回来，新那趟（代次 2）后回来
    release_all(&release);
    let a = next_scan(&host);
    let b = next_scan(&host);
    let (stale, fresh) = if epoch_of(&a) < epoch_of(&b) {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(epoch_of(&stale), 1);
    assert_eq!(epoch_of(&fresh), 2);

    host.handle(stale);
    assert!(
        snapshots(host.drain_events()).is_empty(),
        "被放弃那一轮的迟到结果不许落地（它的盘面可能已经过期）"
    );
    assert_eq!(
        host.instances_scan.dropped(),
        1,
        "那一份要记成丢弃（恢复路径的正常代价，不是交错）"
    );

    host.handle(fresh);
    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        1,
        "新那趟照常落地（实际 {} 份）",
        published.len()
    );
    clear_probe(&root);
}

// ------------------------------------------------------------------ 判据 ②：迟到结果不许放掉新闸门

/// **被放弃那一轮的迟到结果，不许把新那趟的闸门放开**（否则紧接着就能再派一条线程 ⇒ 真两条在飞）。
///
/// 抓得住：`settle_scan` 不看代次就 `finish()` ⇒ 迟到结果之后 `in_flight()` 变 false，紧接着的
/// 纯刷新会再派第三条（`probe.spawned()` 变 3）。
/// 抓不住：真实线程 panic 的时序（这里用探针把两趟都按在闸门下，交付顺序由用例摆）。
#[test]
fn an_abandoned_rounds_late_result_must_not_release_the_new_rounds_gate() {
    let (mut host, env, _ids, _guard) = host_with("retry-late", 1);
    let _ = host.drain_events();
    let root = env.game.root().to_path_buf();
    let (probe, release) = install_probe(root.clone());

    // 两趟在飞：代次 1 被放弃，代次 2 是新那趟
    host.refresh_instances();
    wait_active(&probe, 1);
    host.dispatch(AppCommand::RefreshInstances);
    assert_eq!(host.instances_scan.epoch(), 2, "前提：重试领了代次 2");
    wait_active(&probe, 2);

    release_all(&release);
    let a = next_scan(&host);
    let b = next_scan(&host);
    let (stale, fresh) = if epoch_of(&a) < epoch_of(&b) {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(epoch_of(&stale), 1, "前提：先交付被放弃的那一轮");

    // 迟到结果先落地：它被丢弃，而且**不许**碰新那趟的闸门
    host.handle(stale);
    assert_eq!(host.instances_scan.dropped(), 1);
    assert!(
        host.instances_scan.in_flight(),
        "被放弃那一轮的迟到结果把**新那趟**的闸门放开了 ⇒ 紧接着就能再派一条线程（真两条在飞）"
    );

    // 于是期间来的纯刷新仍然被合并（不会派第三条）
    host.refresh_instances_unchanged();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        probe.spawned(),
        2,
        "新那趟还在飞时，纯刷新必须被合并（实际起了 {} 条线程）",
        probe.spawned()
    );

    // 新那趟回来：正常落地，闸门这时才放开
    host.handle(fresh);
    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        1,
        "新那趟照常落地（实际 {} 份）",
        published.len()
    );
    assert!(!host.instances_scan.in_flight(), "新那趟落地之后闸门才该空");
    clear_probe(&root);
}

// ------------------------------------------------------------------ 判据 ③：闸门自愈

/// **在飞那一趟超过上限还没回来时，任何后续刷新都能把会话救回来**（不必先看到「超时」面板）。
///
/// 现场（复审 P1 点到的第二种形态，比第一种更常见）：列表已经就绪，某次刷新扫到网络盘挂住。
/// `check_scan_stall` 在已就绪时故意不报 `Stalled`（M302 r2 P2-2：不能把有数据的一屏换回占位）
/// ⇒ 面板上没有「重新扫描」按钮可点，这一会话的实例刷新全被闸门吞掉、无提示无恢复。
/// 修法：`request_scan` 看到在飞那趟已经 [`super::SCAN_STALL`] 超时 ⇒ 当它挂了，放开重派。
///
/// 抓得住：删掉 `request_scan` 的 `if self.instances_scan.overdue() { release }` ⇒ 下面这条纯刷新
/// 被合并、代次停在 1、`probe.spawned()` 停在 1。
/// 抓不住：真实 15 s（用 `shorten_budget(0)` 把这一轮的上限压到 0，阈值本身仍是 15 s）；
/// 也不验「用户没做任何操作时会不会自己恢复」——自愈仍然需要**一条后续请求**。
#[test]
fn an_overdue_scan_does_not_wedge_the_session() {
    let (mut host, env, _ids, _guard) = host_with("retry-selfheal", 1);
    let _ = host.drain_events();
    let root = env.game.root().to_path_buf();
    let (probe, release) = install_probe(root.clone());

    // 一趟在飞，而且「回不来」；上限压到 0 ⇒ 它立刻算超时。
    // **注意这里不 tick**：模拟「已就绪之后挂住」——面板上不会出现「重新扫描」按钮。
    host.refresh_instances();
    wait_active(&probe, 1);
    host.instances_scan.shorten_budget(Duration::ZERO);

    // 任意一条后续刷新（这里是纯刷新；RefreshAll / 装完 / 换账户同理）都该把它救回来
    host.refresh_instances_unchanged();

    assert_eq!(
        host.instances_scan.epoch(),
        2,
        "在飞那趟已经超时 ⇒ 纯刷新必须放开闸门重派、领新代次（实际 {}）",
        host.instances_scan.epoch()
    );
    wait_active(&probe, 2);
    assert_eq!(
        probe.spawned(),
        2,
        "必须真起第二条扫描线程（实际 {} 条）",
        probe.spawned()
    );

    // 收尾：两趟都放行，新的那趟落地
    release_all(&release);
    let a = next_scan(&host);
    let b = next_scan(&host);
    let (stale, fresh) = if epoch_of(&a) < epoch_of(&b) {
        (a, b)
    } else {
        (b, a)
    };
    host.handle(stale);
    host.handle(fresh);
    assert_eq!(
        snapshots(host.drain_events()).len(),
        1,
        "只有当代次那一份落地"
    );
    assert!(!host.instances_scan.in_flight());
    clear_probe(&root);
}
