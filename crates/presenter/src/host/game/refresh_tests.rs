//! M302 的判据：**扫盘搬后台线程之后，谁的结果说了算**（M505 之后只剩「纵深防御」与账本本身）。
//!
//! ## 为什么这组用例必须在 `game/` 下
//!
//! 本 mission 的 scope 只开到 `host/mod.rs`、`host/game.rs`、`host/game/**`、`host/job.rs`、
//! `host/dispatch.rs`、`host/handle.rs`（外加 `launch_state_tests.rs`），所以「host 级刷新编排」
//! 的判据落在 `game/refresh.rs` 的子模块里——判据对象是 host，不是 `game::instances` 的盘面判据
//! （后者由 `game/tests*` 那几份守着，这里**一个字节都没动**）。
//!
//! ## M505 之后还剩下什么
//!
//! M505 给扫描加了去重闸门（并发上限 1，判据在 `dedupe_tests`），于是「两条扫描同时在飞、先发
//! 后到」这种交错**在结构上不可能发生**了 —— 原先那两条用例（`two_refreshes_in_flight…` 与
//! `a_launch_end_refresh_beats_the_two_that_were_in_flight`）的前提本身就是 M505 要消灭的 bug，
//! 跟着退场；收尾那一路的语义改由 `dedupe_tests::a_launch_end_refresh_is_merged_and_still_lands…`
//! 守着。这一份只剩三件事：
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`a_refresh_returns_before_the_scan_is_done`] | 扫盘又跑回调用方线程（或干脆不扫了） |
//! | [`a_stale_epoch_result_is_dropped_instead_of_overwriting_the_snapshot`] | 代次判据没了（纵深防御；正常路径已产生不出旧代次回程） |
//! | [`the_ledger_only_admits_the_current_epoch`] | 账本本身：换代 / 采纳 / 丢弃 / 合并意图 / 回执 |
//!
//! 全都是**真构造**：真临时数据根、真 `profiles.json` 写入、真后台线程跑真 `game::instances`。
//!
//! 每条用例的「抓不住」写在各自文档里；共同的一条：**不量真实耗时**（进程内可能只有几百微秒），
//! 也不证明用户能感知的快慢——那要真盘上的 236 ms / 1.35 s 场景（M297 的实测口径）。

use std::time::Duration;

use unlucky_core::game::install::instance::write_profiles;
use unlucky_core::game::{InstanceProfile, ProfileId, ProfileList};

use crate::dto::{AppEvent, Backend, CoreEvent, InstanceSummary};
use crate::host::{CoreHost, HostEnv, HostTask};

use super::{Ask, Scan};

/// 取任务的等待上限（真线程 + 临时根，毫秒级就回来；超时说明真的坏了）
const WAIT: Duration = Duration::from_secs(5);
// ------------------------------------------------------------------ 夹具

/// 临时数据根守卫：测试结束（含断言 panic）时删掉目录。
pub(super) struct TempRoot(std::path::PathBuf);

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 建一个空数据根（`HostEnv::at_root` ⇒ 不做多根发现，盘面只有我们写的东西）。
///
/// **M514**：行号取**调用点**（`#[track_caller]` + `Location::caller()`，整条
/// `用例 → host_with → root` 链都标了）。旧写法 `line!()` 在函数体里是常量 ⇒ 目录名只靠
/// `label` 区分；两条用例复制时忘改 `label` 就共用目录，开头的 `remove_dir_all` 会抹掉另一条。
#[track_caller]
fn root(label: &str) -> (HostEnv, TempRoot) {
    let dir = std::env::temp_dir().join(format!(
        "ull-m302-{label}-{}-{}",
        std::process::id(),
        std::panic::Location::caller().line()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let env = HostEnv::at_root(&dir);
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    (env, TempRoot(dir))
}

/// 把盘上的档案**写成** `ids` 这几条（真读写的唯一真相源是 `profiles.json`），返回它们。
fn seed(env: &HostEnv, ids: &[String]) {
    let profiles: Vec<InstanceProfile> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| InstanceProfile {
            id: ProfileId::new(id),
            name: format!("demo-{index}"),
            version_id: "1.20.1".to_string(),
            game_dir: None,
            running_dir: None,
            java_path: None,
            created_at: None,
            last_played_at: None,
            extra: std::collections::BTreeMap::new(),
        })
        .collect();
    write_profiles(
        &env.layout,
        &ProfileList {
            profiles,
            ..ProfileList::default()
        },
    )
    .expect("写 profiles.json");
}

/// `count` 条新档案的 id（落盘用 [`seed`]）。
fn ids(count: usize) -> Vec<String> {
    (0..count)
        .map(|_| ProfileId::generate().as_str().to_string())
        .collect()
}

/// 建好 `count` 条档案的 host（headless：不跑 `refresh_all`，不起版本清单网络线程）。
#[track_caller]
pub(super) fn host_with(label: &str, count: usize) -> (CoreHost, HostEnv, Vec<String>, TempRoot) {
    let (env, guard) = root(label);
    let ids = ids(count);
    seed(&env, &ids);
    (CoreHost::headless(env.clone()), env, ids, guard)
}

// ------------------------------------------------------------------ 取件

/// 从通道里等下一份扫盘任务（**不经过 `tick`**：这里要自己按住顺序）。
pub(super) fn next_scan(host: &CoreHost) -> HostTask {
    host.rx.recv_timeout(WAIT).expect("扫盘任务要在 5 s 内回来")
}

/// 任务的代次。
pub(super) fn epoch_of(task: &HostTask) -> u64 {
    match task {
        HostTask::Instances { epoch, .. } => *epoch,
        other => panic!("这不是实例扫描任务：{other:?}"),
    }
}

/// 一份任务里的实例 id（排好序，方便比集合）。
pub(super) fn ids_of(task: &HostTask) -> Vec<String> {
    match task {
        HostTask::Instances { instances, .. } => {
            let mut ids: Vec<String> = instances.iter().map(|item| item.id.clone()).collect();
            ids.sort();
            ids
        }
        other => panic!("这不是实例扫描任务：{other:?}"),
    }
}

/// 事件队列里所有 `InstancesChanged` 快照（按先后）。
pub(super) fn snapshots(events: Vec<AppEvent>) -> Vec<Vec<InstanceSummary>> {
    events
        .into_iter()
        .filter_map(|event| match event {
            AppEvent::Core(CoreEvent::InstancesChanged(list)) => Some(list),
            _ => None,
        })
        .collect()
}

/// 快照里的实例 id（排好序）。
fn sorted_ids(snapshot: &[InstanceSummary]) -> Vec<String> {
    let mut ids: Vec<String> = snapshot.iter().map(|item| item.id.clone()).collect();
    ids.sort();
    ids
}

// ------------------------------------------------------------------ 判据 ①：真的不在 UI 线程

/// `refresh_instances()` 返回时，**host 的事件队列里**还没有快照。
///
/// 抓得住：谁把「扫盘 + `handle` 落地」整条塞进调用方线程（那样 `drain_events()` 立刻有快照）；
/// 也抓得住「干脆不扫了」（后半段要求它照样会到）。
/// **抓不住**：扫盘本身跑在哪条线程——inline 之后 `HostTask` 仍然要等 `tick` 才进队列，这条照样绿
/// （复审 r2 实测）。「不在调用方线程」由
/// `refresh_stall_tests::a_refresh_returns_while_the_scan_body_is_still_parked` 证明（那里有闸门与线程 id）。
#[test]
fn a_refresh_returns_before_the_scan_is_done() {
    let (mut host, _env, _ids, _guard) = host_with("inline", 1);
    let _ = host.drain_events();

    host.refresh_instances();

    assert!(
        snapshots(host.drain_events()).is_empty(),
        "刷新返回时快照已经到了 ⇒ 扫盘又跑回调用方线程了（M302 要的就是它不在那儿）"
    );

    // 结果照样会到（不是把功能删掉换成「什么都不发」）
    host.pump_instances();
    assert_eq!(
        snapshots(host.drain_events()).len(),
        1,
        "等一代之后必须有且只有一份快照"
    );
}

// ------------------------------------------------------------------ 判据 ②：旧代次一律丢（纵深防御）

/// **旧代次的回程仍然要被丢掉**：不许拿过期盘面盖掉当前快照，也不许「发一条空快照」。
///
/// M505 之后并发上限是 1 ⇒ 正常路径产生不出「旧代次还在飞」这种回程，所以本条只能**手工喂**
/// 一份旧代次任务（这是判据的唯一可达入口）。它守的是纵深防御那一层：万一将来有人在别处又
/// `spawn_scan` 了一条、或忘了走 [`Scan::begin`]，代次判据与丢弃计数仍然是硬的。
///
/// 抓得住：`admit` 改成恒真（旧盘面会把删掉的实例放回来）；丢旧代次那一步做成「发一条空快照」
/// （把卡顿换成白屏）；`dropped` 计数漏掉。**不**抓：把 `==` 写成 `>=`（代次只增不减 ⇒ 等价，
/// 复审 r1 实测变异③全绿，M302 的 docstring 原先声称会红，是错的）。抓不住：真实交错的时序
/// （那种交错已被闸门从结构上消掉，判据在 `dedupe_tests`）。
#[test]
fn a_stale_epoch_result_is_dropped_instead_of_overwriting_the_snapshot() {
    let (mut host, _env, _ids, _guard) = host_with("stale-epoch", 3);
    let _ = host.drain_events();

    host.refresh_instances();
    let live = next_scan(&host);
    let current = epoch_of(&live);
    assert_eq!(current, 1, "前提：第一趟就是代次 1");
    let expected = ids_of(&live);
    assert_eq!(expected.len(), 3, "前提：盘上就是三条");

    // 手工造一份「旧代次」回程（只有判据能造出来：闸门不让两趟同时在飞）
    let stale = HostTask::Instances {
        epoch: current - 1,
        instances: match &live {
            HostTask::Instances { instances, .. } => instances.clone(),
            other => panic!("这不是实例扫描任务：{other:?}"),
        },
        elapsed_ms: 7,
    };
    host.handle(stale);
    assert!(
        snapshots(host.drain_events()).is_empty(),
        "旧代次的快照不许落地，也不许发空快照（那只是把卡顿换成白屏）"
    );
    assert_eq!(
        host.instances_scan.dropped(),
        1,
        "丢掉的那一份要记账（> 0 = 代次判据真的在挡）"
    );

    // 当代次那一份照样落地
    host.handle(live);
    let published = snapshots(host.drain_events());
    assert_eq!(published.len(), 1, "当代次的快照必须落地，且只有一份");
    assert_eq!(sorted_ids(&published[0]), expected);
}

// ------------------------------------------------------------------ 账本（纯单元）

/// `Scan` 的账目：换代 → 只认当代次 → 旧代次计数 → 记账 → **合并意图（按分量）→ 回执**。
///
/// 抓得住：把 `admit` 去掉（或改成恒真）、把丢弃计数漏掉、把 `adopt` 记到别的代次上；
/// M505 加的闸门部分：在飞期间 `begin` 居然换代次（在飞那趟白扫）、变更后的请求被合并却没置意图
/// （请求丢了）、纯刷新的合并居然置了意图（又回去白扫一趟）、`finish` 不清在飞标记（补齐的趟永远
/// 起不来）、意图交出去之后还在（补无穷多趟）。
/// **不**抓：把 `==` 写成 `>=`（代次只增不减 ⇒ 两种写法等价，复审 r1 变异③实测全绿）。
/// 抓不住：真实交错的时序（那是 `dedupe_tests` 与面上那条旧代次用例的事）。
#[test]
fn the_ledger_only_admits_the_current_epoch() {
    let mut scan = Scan::default();
    assert_eq!(scan.epoch(), 0, "初值 = 还没刷新过");
    assert!(scan.adopted().is_none());
    assert!(!scan.in_flight(), "初值 = 没有扫描在飞");

    let first = scan.begin(Ask::AfterChange).expect("没有在飞 ⇒ 现在就派");
    assert_eq!(first, 1);
    assert!(scan.in_flight(), "派出去就得记「在飞」");

    // 在飞期间的**纯刷新**：合并，且不要求在飞那趟之后补跑（那一趟的结果就是答案）
    assert_eq!(
        scan.begin(Ask::Unchanged),
        None,
        "在飞期间的请求只合并、不换代次"
    );
    assert!(!scan.again(), "纯刷新被在飞那趟直接满足 ⇒ 不必补跑");
    // 在飞期间的**变更后刷新**：继续合并，但记下「完成后再来一趟」
    assert_eq!(scan.begin(Ask::AfterChange), None, "变更后的请求也只合并");
    assert_eq!(scan.begin(Ask::AfterChange), None, "合并几条都是同一趟补");
    assert_eq!(scan.epoch(), 1, "合并不换代次：在飞那趟的结果仍然作数");
    assert!(scan.again(), "变更后的请求要记在账上（不是丢掉）");

    assert!(scan.admit(first), "当代次必须放行");
    scan.adopt(first, 3, 236);
    let adopted = scan.adopted().expect("刚记的账");
    assert_eq!(
        (adopted.epoch, adopted.count, adopted.elapsed_ms),
        (1, 3, 236)
    );

    // 回执：在飞标记清掉，意图交出去**一次**
    assert!(scan.finish(), "在飞期间有变更后的请求 ⇒ 回执要求补一趟");
    assert!(!scan.in_flight(), "回执之后闸门是空的");
    assert!(!scan.again(), "意图已经交给调用方了");
    assert!(!scan.finish(), "再问一次没有了（不许补无穷多趟）");

    // 第二趟
    let second = scan.begin(Ask::AfterChange).expect("闸门空着 ⇒ 现在就派");
    assert_eq!(second, 2);
    assert!(!scan.admit(first), "旧代次必须丢");
    assert_eq!(scan.dropped(), 1);
    assert_eq!(
        scan.adopted().map(|adopted| adopted.epoch),
        Some(1),
        "丢掉的旧结果不该改写账本"
    );
    assert!(scan.admit(second));
    assert!(!scan.finish(), "第二趟期间没有合并 ⇒ 不用补");
}
