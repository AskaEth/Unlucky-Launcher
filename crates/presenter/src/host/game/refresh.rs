//! 实例快照的**扫描账**（M302）：扫盘搬进后台线程之后，「哪一份结果说了算」由这里的代次管。
//!
//! ## 为什么要有这一层
//!
//! [`super::instances`] 是纯 `env` 函数（只读盘），但它慢：官方根 200 个版本约 236 ms，
//! 叠加 10 份外部档案到 1.35 s（仓库内实测，见 M297 报告）。它原来跑在 `dispatch(RefreshAll)`
//! 的那条 `match` 里——即 UI 线程上——于是列表在那段时间里不动。
//!
//! 搬进线程之后**顺序**就成了新问题：先发出的扫描可能后回来。那时它的结果已经过期（可能带着
//! 刚被删掉的实例、漏掉刚装好的），采纳它等于把新快照盖回旧的样子——用户看到「删掉的实例又
//! 回来了」「刚装好的版本不见了」。所以每次刷新领一个**只增不减的代次**，随任务进线程、随结果
//! 回来；[`super::super::handle::CoreHost::apply_instances`] 只采纳当代次的那一份。
//!
//! ## 为什么不做「取消」
//!
//! 没有可取消的东西：扫描是**纯读**（不建目录、不写 `profiles.json`、不碰 `versions/` 一个字节），
//! 提前掐断它省下的只是它自己那点 CPU，而掐断的代价是一个可能永远不回来的快照。
//! 于是一条路口：**不取消线程，只丢弃过期结果**（丢掉的是那一份，不是一个状态）。
//!
//! ## 为什么是「合并」，不是「丢掉后一条请求」（M505）
//!
//! 冷启动那几拍会连着来两条刷新请求（`CoreHost::build` 的 `refresh_all`、界面 `on_boot` 的
//! `AppCommand::RefreshAll`），每一趟都是**全量扫盘**（一个 200 版本的根约 236 ms，叠外部档案
//! 到 1.35 s，见 M297）。原先每条请求各 `spawn` 一条线程、各领一个代次，于是先发出的那趟注定
//! 被代次丢掉——盘被白读了一遍，`[instances]` 日志里表现为「丢旧代次 1 份」（实测：合成根
//! 150 个版本，两趟各约 200 ms，第一趟整个白扫）。
//!
//! **但后一条请求不能简单丢**：`HostTask::Accounts` 落地时那一趟是**有意义**的——账户列表换了，
//! 快照必须按换完之后的状态重建（`handle.rs` 的 `Accounts` 分支），丢掉它就等于「换了账户磁贴
//! 不更新」。所以闸门只做**合并**：已有扫描在飞 ⇒ 不派第二条线程（并发上限硬定在 **1**：两趟
//! 同时扫同一个盘不会多出任何信息，只会让其中一趟注定被丢掉）。
//!
//! ## 合并之后要不要补一趟：看请求的**分量**（[`Ask`]）
//!
//! 在飞那一趟的**盘面读在请求之前**，所以：
//!
//! - [`Ask::Unchanged`]（纯「再看看」：冷启动的 `refresh_all` / `AppCommand::RefreshAll`）：请求方
//!   没有改过任何东西，在飞那趟的结果**就是答案** ⇒ 合并不补跑。冷启动因此只扫一趟。
//! - [`Ask::AfterChange`]（变更之后：账户列表换了、装完/导入完、改过隔离档或启动参数、游戏收尾）：
//!   在飞那趟可能读在变更之前 ⇒ 记下「完成后要再来一趟」的意图（[`Scan::again`]），被合并的
//!   几条请求**只补一趟**。回执是 [`Scan::finish`]（**采纳与丢弃两条路都要走**）。
//!
//! ## 闸门**可破**（M505 r1 复审 P1）：恢复路径与自愈
//!
//! 闸门收的是「安静的重复」，**不能收掉恢复路径**：
//!
//! - 「扫描超时 · 重新扫描」（`AppCommand::RefreshInstances`）走 `CoreHost::retry_scan`：
//!   [`Scan::release`] 放弃在飞那一轮（不动代次）+ 立刻派新一趟。它既不是纯刷新（会被在飞那趟
//!   直接满足）也不是变更后（没有东西刚被改）——它唯一的用武之地就是「那一趟可能永远不回来」。
//! - `CoreHost::request_scan` 另有**自愈**：在飞那趟已经超过 [`SCAN_STALL`] 还没回来 ⇒ 当它挂了，
//!   放开重派。**它覆盖按钮的每一个 UI 可达状态**（按钮只在 `Stalled` 里画 ⇒ 能点到时必然已
//!   overdue）；只靠按钮不够，因为 `check_scan_stall` 在已就绪之后故意不报 `Stalled`
//!   （M302 r2 P2-2），那时面板上没有按钮可点。
//! - 回执 `CoreHost::settle_scan` **带代次**：被放弃那一轮的迟到结果不许清掉新那趟的闸门。
//!
//! 判据：`dedupe_tests`（并发 ≤ 1 且变更后只补一趟 / 纯刷不补跑 / Accounts 那趟真的扫）与
//! `retry_tests`（超时后重试真重扫 / 放弃那轮迟到不许放闸 / 超时后自愈）。
//!
//! 下一个人最容易顺手改错的三处：
//!
//! 1. 「代次会兜底，多派一条线程无所谓」——代次兜的是**结果的新旧**，不是**盘被白读两遍**的成本；
//! 2. 「反正合并了，那条请求不要了」——那会把「换了账户/装完版本，磁贴不更新」重新引回来
//!    （所以 [`Ask::AfterChange`] 必须补一趟，**默认**走的就是它）；
//! 3. 「纯刷新也补一趟更稳妥」——那就是原先的白扫：冷启动两趟全量盘（实测 2 × 约 200 ms），
//!    而两趟之间**没有任何东西变过**。
//!
//! 反过来也有一条：**别把「合并」做成「闸门永不可破」**——扫描线程挂死时，用户点「重新扫描」
//! 必须真能再扫一趟，否则整个会话的实例列表静默冻结（那是 M505 初版被打回的 P1）。

use std::time::{Duration, Instant};

use crate::dto::{CoreEvent, InstancePhase};

use super::super::job::{spawn, HostTask, JobSender};
use super::super::HostEnv;

/// M304：快照条目的「现在」——这一条**还**在不在盘上（判据见 `live` 的模块文档）。
///
/// 它能在 `game` 外面被调到，是因为挂成了 [`Scan`] 的关联函数：`host` 其它地方只够得着
/// `game` 转出的那几个名字（`Scan` / `instances` / `game_for` …），私有子模块够不着。
mod live;

/// 首个实例快照的等待上限（M302 的**有界兜底**）。
///
/// ## 取值依据（不是随手挑的）
///
/// 仓库内最坏的一次实测扫盘是 **1.35 s**（官方根 200 个版本 + 10 份外部档案，M297/M274 r1）；
/// 15 s ≈ 它的 11 倍，足够盖住慢盘 / 网络盘上的一次 `read_dir` 抖动，又不至于让用户在
/// 「正在扫描实例…」上等到放弃。真正该防的不是「慢一点」，而是**线程 panic / 永远不回来**——
/// 那种情况下没有兜底，占位永远不会消失。
///
/// ## 超时之后发生什么
///
/// **不取消扫描线程**（理由见模块文档）：面板先翻到「扫描实例比平时久」+ 可点的「重新扫描」，
/// 而那一轮的线程仍在跑、迟到的结果照样落地（代次没变，`admit` 照放）⇒ 占位自己消失。
/// 只有「永远不回来」那种才需要用户点重试。
pub const SCAN_STALL: Duration = Duration::from_secs(15);

/// 扫描账（代次 / 去重闸门 / 观测）：纯数据结构，单独一份文件，见 [`ledger`]。
mod ledger;
pub use ledger::{Ask, Epoch, Scan};

/// 单测用的**扫描探针**（闸门 + 线程 id + 并发峰值）：见 `probe` 子模块的文档。
///
/// 拆成独立文件只为守 400 行硬线（本文件是「账 + 闸门 + 线程入口」，探针是用例看进去的窗口）。
#[cfg(test)]
mod probe;
#[cfg(test)]
use probe::probe_for;
#[cfg(test)]
pub(super) use probe::{clear_probe, install_probe, GATE};

/// 后台扫一遍实例目录，把结果连代次一起送回 host（[`HostTask::Instances`]）。
///
/// 与 `versions::spawn_list` / `loader_versions::spawn_list` 同一条形状：线程里只做 core 调用，
/// 出来的已经是 [`crate::dto::InstanceSummary`]（跨线程传的东西在 `HostTask` 一处看全）。
///
/// **私有**（M505）：唯一的调用点是 [`super::super::CoreHost::refresh_instances`]，即闸门本身。
/// 转出去（或让它 `pub`）等于给「绕过闸门再起一条线程」留一条路——那条路上的结果注定被代次丢掉。
fn spawn_scan(env: HostEnv, tx: JobSender, epoch: Epoch) {
    spawn("instances", move || scan_body(env, tx, epoch));
}

/// 扫描体的本体（**从 `spawn_scan` 里提出来**，好让单测证明它跑在另一条线程上）。
fn scan_body(env: HostEnv, tx: JobSender, epoch: Epoch) {
    #[cfg(test)]
    let probe = probe_for(&env);
    #[cfg(test)]
    if let Some(probe) = &probe {
        probe.enter();
    }
    let started = Instant::now();
    let instances = super::instances(&env);
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    // 探针的「跑完了」记在**发送之前**（M505）：`settle_scan` 收到这一份就会补下一趟，若这时
    // 本趟还被算作「在跑」，并发峰值会短暂变成 2——那是**记数的先后**，不是真有两趟在扫。
    // 于是先结账、再交付：探针里的 `active` 只数「扫描体真的在做活」的那一段。
    #[cfg(test)]
    if let Some(probe) = &probe {
        probe.leave();
    }
    // 接收端没了（host 已销毁）也不必报错：这条线程的活儿本来就作废了
    let _ = tx.send(HostTask::Instances {
        epoch,
        instances,
        elapsed_ms,
    });
}

impl super::super::CoreHost {
    /// 每拍看一眼「首个快照」有没有超时（有界兜底）。
    ///
    /// 为什么要兜底：扫描线程若 panic 或卡在慢盘上，`ready` 就永远是 `false` ⇒ 用户永远看着
    /// 「正在扫描实例…」。这里只**报**超时（面板翻到可点的「重新扫描」），**不**掐线程——
    /// 判据与取值理由在 [`Scan::stall`] / [`SCAN_STALL`]。
    pub(crate) fn check_scan_stall(&mut self) {
        // **已就绪之后不再报超时**（复审 r2 P2-2）：列表里已经有真数据，一轮慢刷新不该把界面
        // 打回「扫描实例比平时久 + 重新扫描」——那会把有数据的一屏换成占位。判据与
        // `refresh_instances` 发 `Scanning` 的那道守卫**同一个**（`adopted().is_none()`）。
        if self.instances_scan.adopted().is_some() {
            return;
        }
        if !self.instances_scan.stall() {
            return;
        }
        eprintln!(
            "[instances] 首个快照 {SCAN_STALL:?} 内没回来：报超时（扫描线程仍在跑，迟到的结果照样落地）"
        );
        self.send(CoreEvent::InstancePhaseChanged(InstancePhase::Stalled));
    }

    /// 重扫实例目录（M302：**扫盘在后台线程**，回程由 `handle::apply_instances` 落地）。
    ///
    /// 两半分家：`game::instances(&env)` 只读盘（纯函数，可搬线程）；「把运行时态盖回去」要读
    /// host 自己的 `launches/pending/failed`，**必须留在 host 线程**，并且在**结果回来那一刻**盖
    /// ——判断理由见 `handle::apply_instances`。
    ///
    /// 代次只增不减：连点刷新 / 收尾触发的刷新 / 扫描途中删实例这三种交错下，先发出的扫描可能
    /// 后回来，它的结果已经过期，一律丢（[`Scan`]）。**不做线程取消**：扫描是纯读，
    /// 掐断它省不下什么，却可能让一份快照永远不回来。
    ///
    /// ## M505：闸门在 [`Scan::begin`] 里，不在这里
    ///
    /// 已有扫描在飞时 `begin` 返回 `None`（这条请求被**合并**了），本函数于是直接返回、不派第二
    /// 条线程，也**不发** `Scanning` 相位（同一轮报两次是噪音）。要不要补一趟由 [`Ask`] 决定，
    /// 补的那一趟由 `CoreHost::settle_scan` 在回执里发起。
    pub(crate) fn refresh_instances(&mut self) {
        self.request_scan(Ask::AfterChange);
    }

    /// **纯刷新**：请求方没有改过任何东西（冷启动的 `refresh_all` / `AppCommand::RefreshAll`）。
    ///
    /// 与 `CoreHost::refresh_instances` 只差 [`Ask`] 那一格：在飞期间合并**不补跑**——在飞那趟
    /// 的结果就是答案，再扫一遍盘只会得到同一份结果（那正是 M505 要消掉的冷启动白扫）。
    pub(crate) fn refresh_instances_unchanged(&mut self) {
        self.request_scan(Ask::Unchanged);
    }

    /// **「扫描超时 · 重新扫描」专用**：用户显式说不信在飞那一趟（M505 r1 P1）。
    ///
    /// 与两个 `refresh_instances*` 的分量都不同：它不是 `Ask::AfterChange`（没有任何东西刚被改），
    /// 也不是纯刷新（纯刷新会被在飞那趟**直接满足**）。这条请求的语义是「我怀疑那一趟永远回不来」，
    /// 所以它**直接破闸门**（[`Scan::release`]）再派一趟，不走 `again`——`again` 要等那一趟自己
    /// 回来，而这里的前提正是它可能不会回来。
    ///
    /// 修的是 M505 初版的一个会话级回归：这条恢复路径被 `Ask::Unchanged` 吞成空操作（不派线程、
    /// 不换代次、连意图都不置），于是扫描线程一旦挂死，本会话的实例列表再也不更新、且无提示。
    ///
    /// ## 与自愈的关系（复审 r2 P2-1，实测）
    ///
    /// 面板上的「重新扫描」只画在 `ScanPhase::Stalled` 里，而 `Stalled` 只在判超时之后发 ⇒ 用户能
    /// 点到它时扫描**必然已经 overdue**，于是 `CoreHost::request_scan` 的 `overdue()` 自愈本可以
    /// 替他做完同一件事（**超时状态下两者等效**）。这条入口仍然保留：它是**语义入口 + 纵深防御**
    /// （「我不信这一趟」不必依赖时钟），只有「没超时就点重试」那种 UI 不可达的情形（只有单测能造）
    /// 才与纯刷新有区别。⇒ 判据不能只钉「`RefreshInstances` 走哪个入口」：`retry_tests` 的用例 ①
    /// 钉的是**结果**（超时之后一定有新一趟），两处机制一起拆才会红，详见那个文件头。
    /// M654 起多一个参数 `env`：**显式重扫会先重跑根发现**，调用方必须把「换进 host 的那一份」
    /// 原样交给这一趟扫描。若这里再读 `self.env`，重发现就可能只落在展示侧（列表看得见、启动
    /// 反查看不见）——那正是 r1 复审点过的分叉。
    pub(crate) fn retry_scan(&mut self, env: HostEnv) {
        self.instances_scan.release();
        // 破闸门之后走纯刷新：这一跳没有「刚被改过的东西」，补跑语义不适用。
        self.request_scan_with(Ask::Unchanged, env);
    }

    /// 三个入口（变更后 / 纯刷新 / 重试）的共同体：闸门自愈 → 过闸门 → 相位 → 派线程。
    ///
    /// ## 闸门自愈（M505 r1，复审 P1 点到的第二种形态）
    ///
    /// 在飞那一趟已经超过 [`SCAN_STALL`] 还没回来 ⇒ **当它挂了**，放开闸门重派。只靠「用户点
    /// 重新扫描」是不够的：`check_scan_stall` 在**已就绪**之后故意不报 `Stalled`（M302 r2 P2-2：
    /// 不能把有数据的一屏换回占位），那面板上就没有按钮可点 ⇒ 一次挂住的刷新会让本会话的实例
    /// 列表静默冻结。这里让**任何**一条后续刷新（`RefreshAll`、装完、换账户…）都能把它救回来。
    ///
    /// 代价与 `retry_scan` 相同：那一轮迟到的结果会被代次丢掉（白扫一趟），只在「已经超过 15 s」
    /// 这个病态窗口里发生——M505 之前每一条请求都是这个行为。**这一处覆盖 `retry_scan` 的每一个
    /// UI 可达状态**（按钮只在 `Stalled` 里画 ⇒ 能点到时必然 overdue），别把它当成可删的兜底。
    fn request_scan(&mut self, ask: Ask) {
        self.request_scan_with(ask, self.env.clone());
    }

    /// [`Self::request_scan`] 的本体：**env 由调用方给**（M654：重扫那一趟用的是刚刚换进 host
    /// 的那份，不是在这里重新 clone 一次——两者必须是同一个值）。
    fn request_scan_with(&mut self, ask: Ask, env: HostEnv) {
        if self.instances_scan.overdue() {
            eprintln!("[instances] 在飞那一趟超过 {SCAN_STALL:?} 没回来：放弃它并重派（闸门自愈）");
            self.instances_scan.release();
        }
        let Some(epoch) = self.instances_scan.begin(ask) else {
            return;
        };
        // 还没有任何快照落地（冷启动 / 超时后点「重新扫描」）⇒ 面板回到「正在扫描实例…」。
        // **已就绪时绝不发这条**：那会让列表在每次刷新时退回占位——把卡顿换成闪屏，正是本 mission 禁止的。
        if self.instances_scan.adopted().is_none() {
            self.send(CoreEvent::InstancePhaseChanged(InstancePhase::Scanning));
        }
        spawn_scan(env, self.tx.clone(), epoch);
    }

    /// 一趟扫描落地之后的**回执**：清在飞标记；被合并掉的请求只补**一趟**。
    ///
    /// 调用点只有 `handle` 的 `HostTask::Instances` 分支，而且**无论那份结果被采纳还是丢弃**都要
    /// 走到这里（理由在 [`Scan::finish`]）。
    ///
    /// ## 为什么带代次（M505 r1 P1）
    ///
    /// 有了 [`Scan::release`]（用户点「重新扫描」会放弃在飞那一轮），**被放弃那一趟的迟到结果**
    /// 会晚于新一轮回来。它若照样调 `finish`，清掉的是**新那趟**的闸门——紧跟着一条请求就能再派
    /// 一条线程，真出现两条在飞（正是本 mission 要消灭的东西），`dropped` 也会被算乱。
    /// 所以「你是当代次吗」是回执的前置条件：旧代次的回执什么都不做（那一轮的闸门早被
    /// `release` 放掉了）。
    pub(crate) fn settle_scan(&mut self, epoch: Epoch) {
        if epoch != self.instances_scan.epoch() {
            return;
        }
        if self.instances_scan.finish() {
            self.refresh_instances();
        }
    }
}

/// 单测专用：抽通道等「账本停稳」（`#[cfg(test)]`；文件与它的事由见 `pump` 模块文档）。
#[cfg(test)]
mod pump;

#[cfg(test)]
#[path = "refresh_dedupe_tests.rs"]
mod dedupe_tests;

#[cfg(test)]
#[path = "refresh_retry_tests.rs"]
mod retry_tests;

// M654：显式重扫要重跑根发现（判据同时用本模块的扫描账与 `game::rediscover` 的计数探针）。
#[cfg(test)]
#[path = "tests_rescan.rs"]
mod rescan_tests;

#[cfg(test)]
#[path = "refresh_stall_tests.rs"]
mod stall_tests;

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;
