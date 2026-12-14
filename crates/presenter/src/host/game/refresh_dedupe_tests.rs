//! M505：**去重闸门**的判据 —— 同一时刻在飞的扫描 ≤ 1，而被合并掉的请求一条都不许丢。
//!
//! ## 为什么单开一份文件
//!
//! `refresh_tests.rs`（交错 + 账本）与 `refresh_stall_tests.rs`（线程 / 相位 / 超时）都已经贴着
//! 400 行硬线；这一组是 M505 新加的第三件事：**同时**有几趟在跑、合并掉的请求最后跑了几趟。
//! 判据对象还是 host（真线程、真扫盘），只是观测窗口换成了探针的 `active` / `peak`
//! （见 [`super::probe`]）。
//!
//! ## 三条判据各自的「改坏就该红」
//!
//! | 用例 | 变异（只改一处） | 红在哪句 |
//! |---|---|---|
//! | [`at_most_one_scan_is_in_flight_and_merged_requests_run_exactly_once_more`] | `Scan::begin_with` 里把 `if self.in_flight { … return None }` 整段删掉（不再合并） | `probe.spawned() == 1`（实测 `left: 4, right: 1`，第 89 行） |
//! | [`a_pure_refresh_merges_into_the_scan_in_flight_and_never_runs_again`] | 合并分支的 `self.again \|= ask == Ask::AfterChange` 改成 `self.again = true`（纯刷新也补一趟） | `!host.instances_scan.again()`（实测它被置 true，第 181 行；若删掉这条断言，末尾 `probe.spawned() == 1` 会以 2 趟接住） |
//! | [`an_accounts_arrival_with_nothing_in_flight_still_scans`] | `handle.rs` 的 `HostTask::Accounts` 分支删掉 `self.refresh_instances()` | 代次断言先红（`left: 1, right: 2`，第 237 行）；下一条 `in_flight()` 同样为假 |
//!
//! 各自的「抓不住」写在用例文档里。

use std::time::Duration;

use crate::dto::{Backend, InstanceRuntime, LaunchFinished, LogOutcome};
use crate::host::{HostTask, LiveLaunch};

use super::probe::{clear_probe, install_probe, release_all, wait_active};
use super::tests::{epoch_of, host_with, next_scan, snapshots};

// ------------------------------------------------------------------ 判据 ①：并发上限 = 1

/// **同一时刻在飞的扫描 ≤ 1**；在飞期间来的请求被**合并**成「完成后再补一趟」（只补一趟）。
///
/// 现场就是冷启动的形状：`CoreHost::build` 的 `refresh_all` 先起一趟，界面 `on_boot` 的
/// `RefreshAll` 与 `HostTask::Accounts` 在它还没跑完时又各请求一趟——M493 读码结论是「三路
/// 全量扫盘并发，前两趟注定被代次丢掉」。这里把那三条请求**真的**压在一条在飞的扫描后面。
///
/// 抓得住：① 闸门没了（每条请求各起一条线程）⇒ `spawned()` 变成 4；② 合并写成「丢掉」⇒ 只补
/// 0 趟、`spawned()` 停在 1，最后那段「补的那趟照样落地」红；③ 合并记成「补无限趟」⇒
/// `spawned()` 超过 2（`pump_instances` 会一直停在「有扫描在飞」直到超时 panic）。
/// 抓不住：真实盘上的扫盘耗时（探针把扫描体按在闸门下，量的是**并发结构**不是速度）。
#[test]
fn at_most_one_scan_is_in_flight_and_merged_requests_run_exactly_once_more() {
    let (mut host, env, _ids, _guard) = host_with("dedupe-cap-one", 2);
    let _ = host.drain_events();
    let root = env.game.root().to_path_buf();
    let (probe, release) = install_probe(root.clone());

    // 第 1 趟：进闸门停住（这就是「在飞」）
    host.refresh_instances();
    wait_active(&probe, 1);
    let first_epoch = host.instances_scan.epoch();
    assert_eq!(first_epoch, 1, "前提：第一趟就是代次 1");

    // 在飞期间连着请求三趟（冷启动那三路的形状；直接调用 `refresh_instances` 与
    // `refresh_all` / `HostTask::Accounts` 走的是**同一条**入口）
    host.refresh_instances();
    host.refresh_instances();
    host.refresh_instances();
    // 给「万一真起了线程」一点时间进闸门：变异时它们会立刻进来并被数到
    std::thread::sleep(Duration::from_millis(50));

    assert_eq!(
        probe.spawned(),
        1,
        "并发上限是 1：在飞期间再请求三趟，只许有这一条扫描线程（实际 {} 条）",
        probe.spawned()
    );
    assert_eq!(
        probe.peak(),
        1,
        "同一时刻在飞的扫描必须 ≤ 1（实测并发峰值 {}）",
        probe.peak()
    );
    assert!(
        host.instances_scan.again(),
        "被合并的请求要**记在账上**（完成后补一趟），不是丢掉"
    );
    assert_eq!(
        host.instances_scan.epoch(),
        first_epoch,
        "合并不换代次：在飞那一趟的结果仍然作数（否则它就白扫了）"
    );

    // 放行：在飞那趟落地 ⇒ 补整整一趟 ⇒ 再落地
    release_all(&release);
    host.pump_instances();
    clear_probe(&root);

    assert_eq!(
        probe.spawned(),
        2,
        "总趟数 = 在飞那一趟 + 合并掉的请求补的**一趟**（实际 {} 趟）",
        probe.spawned()
    );
    assert_eq!(
        probe.peak(),
        1,
        "补的那一趟是在第一趟**跑完之后**才起的（峰值仍为 1，实际 {}）",
        probe.peak()
    );
    assert_eq!(probe.finished(), 2, "两趟都真跑完了");
    assert_eq!(
        host.instances_scan.dropped(),
        0,
        "M302 时期的「冷启动必然丢 1 份」是双刷新的产物；合并之后一份都不该丢"
    );
    assert_eq!(
        host.instances_scan.adopted().map(|adopted| adopted.epoch),
        Some(first_epoch + 1),
        "补的那一趟才是最后的账"
    );
    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        2,
        "两趟各落地一份快照（实际 {} 份）：头一份让首屏有数据，第二份读的是请求到达之后的盘面",
        published.len()
    );
}

// ------------------------------------------------------------------ 判据 ②：纯刷新不补跑（冷启动只扫一趟）

/// **纯刷新被在飞那一趟直接满足**：合并不补跑 —— 冷启动因此只扫一趟全量盘。
///
/// 现场（实测，合成根 150 个版本）：`CoreHost::build` 的 `refresh_all` 在 t≈0 起一趟扫描
/// （约 200 ms），界面的 `on_boot` 在 t≈0.8~1.9 s 又派一次 `RefreshAll`；两趟之间**没有任何东西
/// 变过**，原先第二趟把第一趟顶成旧代次（日志：`丢弃旧代次扫描（epoch 1 ≠ 当代次 2 …）`），
/// 整个第一趟白扫。合并之后只扫一趟。
///
/// 抓得住：合并分支把 `again` 无条件置 true（纯刷新也补一趟）⇒ `spawned()` 变成 2。
/// 抓不住：真实冷启动两个请求相隔近一秒的时序（这里把两条请求挤在一条在飞扫描后面，
/// 验的是**规则**；真机上的版本由报告里的 `[instances]` 日志对比给出）。
#[test]
fn a_pure_refresh_merges_into_the_scan_in_flight_and_never_runs_again() {
    let (mut host, env, _ids, _guard) = host_with("dedupe-pure", 2);
    let _ = host.drain_events();
    let root = env.game.root().to_path_buf();
    let (probe, release) = install_probe(root.clone());

    host.refresh_instances();
    wait_active(&probe, 1);

    // 冷启动的第二条请求：`refresh_all` / `AppCommand::RefreshInstances` 走的就是这条
    host.refresh_instances_unchanged();
    host.refresh_instances_unchanged();
    std::thread::sleep(Duration::from_millis(50));

    assert_eq!(
        probe.spawned(),
        1,
        "纯刷新合并之后不许再起线程（实际 {} 条）",
        probe.spawned()
    );
    assert!(
        !host.instances_scan.again(),
        "纯刷新不需要在飞那趟之后补跑：那一趟的结果就是答案"
    );

    release_all(&release);
    host.pump_instances();
    clear_probe(&root);

    assert_eq!(
        probe.spawned(),
        1,
        "冷启动只扫一趟全量盘（实际 {} 趟）",
        probe.spawned()
    );
    assert_eq!(probe.peak(), 1, "并发峰值仍是 1");
    assert_eq!(host.instances_scan.dropped(), 0, "一趟都不许白扫");
    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        1,
        "只有一趟 ⇒ 一份快照（实际 {} 份）",
        published.len()
    );
    assert_eq!(published[0].len(), 2, "盘上就是两条档案");
}

// ------------------------------------------------------------------ 判据 ③：Accounts 到达仍然要重扫

/// **`HostTask::Accounts` 落地时，若没有扫描在飞，仍然要触发一趟**（别为了去重把功能去掉）。
///
/// 这一趟的语义在 `handle` 的 `Accounts` 分支：账户名会改变实例的显示（磁贴上的账户/皮肤
/// 那一侧），账户列表换了必须重建快照。M505 只许把**在飞期间**的重复请求合并成「补一趟」，
/// 不许把这一条请求本身吃掉。
///
/// 抓得住：删掉 `HostTask::Accounts` 分支里的 `self.refresh_instances()`（或把它挪进
/// 「已有快照就不重扫」之类的省事判据里）⇒ `in_flight()` 为假、`next_scan` 5 s 超时。
/// 抓不住：账户名到底怎么进磁贴（那是 `game::instances` 与 `handle` 的另一半，本条只说
/// 「该扫的时候扫了」）。
#[test]
fn an_accounts_arrival_with_nothing_in_flight_still_scans() {
    let (mut host, _env, _ids, _guard) = host_with("dedupe-accounts", 1);
    let _ = host.drain_events();

    // 先让首份快照落地、闸门空下来（这样本条验的是「没有在飞时」那一半）
    host.refresh_instances();
    host.pump_instances();
    let _ = host.drain_events();
    let before = host.instances_scan.epoch();
    assert!(
        !host.instances_scan.in_flight(),
        "前提：此刻没有扫描在飞（否则验的就成了合并那条路）"
    );

    host.handle(HostTask::Accounts(Vec::new()));

    assert_eq!(
        host.instances_scan.epoch(),
        before + 1,
        "Accounts 落地必须领一个新代次（= 真的派了一趟）"
    );
    assert!(
        host.instances_scan.in_flight(),
        "Accounts 落地必须真的触发一趟扫描：这一趟的意义是「账户名会改变实例的显示」，不是可省的重复"
    );
    let task = next_scan(&host);
    assert_eq!(epoch_of(&task), before + 1, "回程要带着刚领的那个代次");
    host.handle(task);
    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        1,
        "这一趟照样落地成快照（实际 {} 份）",
        published.len()
    );
}

// ------------------------------------------------------------------ 判据 ④：真实触发点（收尾）也走同一条路

/// **启动收尾触发的刷新在扫描在飞时被合并，并一定补跑一趟**（把 M302 那条交错用例搬到新结构里）。
///
/// 现场：首屏扫描还在飞 → 游戏退出（`LaunchEnd`）→ 收尾要刷新（运行态/最后游玩时间都变了）。
/// M302 时代这一趟会另起一条线程、把在飞那份顶成旧代次；M505 之后它被合并，等在飞那趟跑完
/// 再补一趟——**语义没变**：补的那一趟读的是收尾之后的盘面与启动表。
///
/// 抓得住：合并时忘了置意图（`again` 不亮 ⇒ 收尾那次刷新丢了，磁贴可能停在「运行中」）；
/// 把回执写在 `apply_instances` 的丢弃分支之外（收尾那趟永远不补）。
/// 抓不住：真实进程的收尾时序（这里喂的是 `HostTask::LaunchEnd`，与 `launch` 线程回报同形）。
#[test]
fn a_launch_end_refresh_is_merged_and_still_lands_after_the_scan_in_flight() {
    let (mut host, _env, ids, _guard) = host_with("dedupe-launch-end", 2);
    let id = ids[0].clone();
    let _ = host.drain_events();
    host.launches.push(LiveLaunch {
        instance: id.clone(),
        session: "20261123T120000-m505".to_string(),
        pid: 4_242,
    });

    // 在飞那一趟：扫的时候这个实例还在跑
    host.refresh_instances();
    let flying = next_scan(&host);
    assert_eq!(epoch_of(&flying), 1, "前提：在飞的是代次 1");

    // 收尾：清启动表 + 触发刷新（扫描在飞 ⇒ 合并）
    host.handle(HostTask::LaunchEnd(Box::new(LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: id.clone(),
        session: "20261123T120000-m505".to_string(),
        outcome: LogOutcome::Ok,
        exit_code: Some(0),
        uptime_ms: 2_000,
        failure: None,
    })));
    assert!(
        host.instances_scan.again(),
        "收尾那次刷新不许丢：它要记成「在飞那趟完成后补一趟」"
    );
    assert_eq!(
        host.instances_scan.epoch(),
        1,
        "合并不换代次（在飞那趟仍然作数）"
    );

    // 在飞那趟落地 ⇒ 结算 ⇒ 立刻补一趟
    host.handle(flying);
    let follow_up = next_scan(&host);
    assert_eq!(
        epoch_of(&follow_up),
        2,
        "收尾的请求必须在第一趟落地之后补跑"
    );
    host.handle(follow_up);

    let published = snapshots(host.drain_events());
    assert_eq!(
        published.len(),
        2,
        "两趟各落地一份（实际 {} 份）：第二份是在收尾之后读的盘面",
        published.len()
    );
    let tile = published
        .last()
        .and_then(|list| list.iter().find(|item| item.id == id))
        .expect("实例还在盘上");
    assert_eq!(
        tile.runtime,
        InstanceRuntime::Idle,
        "运行态是**落地那刻**按 host 当前表盖的：收尾已经清表，所以最后那份必须是 Idle"
    );
    assert!(!host.in_flight(&id), "收尾之后该实例不该还在飞行态");
}
