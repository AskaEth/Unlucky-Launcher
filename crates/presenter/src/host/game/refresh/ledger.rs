//! 扫描账：**代次 + 去重闸门 + 观测**（M302 的账，M505 加的闸门与分量）。
//!
//! 从 [`super`] 拆出来只为守 400 行硬线：`refresh.rs` 那边是「模块文档 + 线程入口 + 五个
//! `CoreHost` 入口」，这一份是纯数据结构（不碰 `CoreHost`、不 spawn、不读盘），可以单独读懂。
//!
//! ## 三条不变量
//!
//! 1. **代次只由真派出去的那一趟领**（[`Scan::begin`] 返回 `Some` 时 +1）；合并掉的请求不换代次
//!    ——否则在飞那趟的结果会变成「旧代次」，白扫；
//! 2. **同一时刻在飞 ≤ 1**（[`Scan::in_flight`]）：闸门只在两件事上放开——[`Scan::finish`]
//!    （那一趟真的回来了）与 [`Scan::release`]（**放弃**这一轮）。`release` 有**两个**调用点：
//!    ①用户显式点「扫描超时 · 重新扫描」（`CoreHost::retry_scan`）；②在飞那趟超过 `SCAN_STALL`
//!    之后有请求进来的**自愈**（`CoreHost::request_scan`）。**别删 ②**：它覆盖「已就绪之后挂住、
//!    面板上没有按钮」的形态（`check_scan_stall` 在已就绪时故意不报 `Stalled`，M302 r2 P2-2）
//!    ——删掉就退回 M505 初版那个「会话级静默冻结」；
//! 3. **被合并的请求不许丢**：`Ask::AfterChange` 记成 [`Scan::again`]，由 [`Scan::finish`] 交还，
//!    `Ask::Unchanged` 由在飞那一趟直接满足。
//!
//! # 为什么要「放弃一轮」而不换代次（[`Scan::release`]，M505 r1）
//!
//! 「扫描超时 · 重新扫描」这条恢复路径的唯一用武之地就是「在飞那趟可能永远不回来」。若它只是
//! 合并（甚至不置意图），线程真挂住时用户点不动任何东西——M505 之前每点一次都会真起一条新线程，
//! 挂死因此可自愈。`release` 只放开闸门、**不动代次**：新的一趟由紧接着的 `begin` 领下一个代次，
//! 被放弃那一趟迟到的结果会因代次不符被 `admit` 丢掉（丢弃日志的两种成因之一）。

use std::time::{Duration, Instant};

use super::SCAN_STALL;

/// 一次刷新领到的代次（`0` 是「还没刷新过」的初值，第一次刷新从 `1` 开始）。
pub type Epoch = u64;

/// 一条刷新请求的**分量**：请求方是不是刚刚改过东西（M505 的合并规则靠它分流）。
///
/// 在飞那一趟的盘面**读在请求之前**，所以合并之后要不要补跑，只看这一格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// 纯「再看看」：没有东西刚被改过（冷启动的 `refresh_all` / `AppCommand::RefreshAll`）。
    ///
    /// 在飞那一趟的结果**就是答案** ⇒ 合并不补跑。冷启动因此只扫一趟（原先白扫一趟全量盘）。
    ///
    /// **别把「用户点『重新扫描』」算进这一类**（M505 r1 P1）：那条请求的用武之地恰恰是「在飞
    /// 那趟可能永远不回来」，合并不补跑等于把恢复路径吞成空操作。它走
    /// `CoreHost::retry_scan`（[`Scan::release`] 破闸门），不是这里。
    Unchanged,
    /// **变更之后**：账户列表换了、装完/导入完、改过隔离档或启动参数、游戏收尾，以及
    /// **磁贴与盘面已分叉**（「点启动被过期拒绝」那种：快照与盘面已经不一致了）。
    ///
    /// 在飞那一趟可能读在变更之前 ⇒ 完成时必须补一趟（[`Scan::again`]）。**这是默认**：
    /// 拿不准就问自己「这条请求背后有没有东西刚变」——有、或者不确定，就选它。
    AfterChange,
}

/// 代次 + 去重闸门 + 观测账：「最近一次被采纳的扫描多大、花了多久、之前丢了几份旧代次」。
///
/// 这一份账是 M302 的可观测口径（[`Adopted`] 给断言用，`[instances]` 日志行给人看）：
/// 没有它，回归时只能说「感觉快了」，说不清「扫了几条、扫了多久、有没有丢包」。
/// M505 又给它加了一条闸门（`in_flight` / `again`）与分量（[`Ask`]），理由见模块文档。
#[derive(Debug, Default)]
pub struct Scan {
    /// 当前代次（最近一次刷新的编号）
    epoch: Epoch,
    /// 最近一次被采纳的扫描
    adopted: Option<Adopted>,
    /// 被丢掉的**旧代次**结果条数。两种成因（`handle::apply_instances` 的日志按代价分开写）：
    ///
    /// 1. **被放弃那一轮迟到了**（正常路径，M505 r1 起）：用户点了「重新扫描」⇒ [`Scan::release`]
    ///    放开闸门、新的一趟领了新代次，旧那趟回来时代次不符。代价是那趟白扫的 CPU，换来的是
    ///    「挂死的扫描不再把整个会话冻住」；
    /// 2. **有人绕过了闸门**：在别处又 `spawn_scan` 了一条，或忘了走 [`Scan::begin`]——这一条是
    ///    回归，`> 0` 时要查调用点。
    ///
    /// （M302 时期的第三种「冷启动双刷新必然丢 1 份」被 M505 的合并消掉了。）
    dropped: u64,
    /// 本轮扫描的起跑时刻（超时兜底的唯一时钟来源；`None` = 结果已经落地 / 还没起跑）
    started: Option<Instant>,
    /// 本轮是否已经报过超时（`tick` 每拍都会问，只报一次，否则面板/日志会被刷成噪音）
    stalled: bool,
    /// 本轮的超时上限（生产恒为 [`SCAN_STALL`]；单测可以调小，不必等真实的 15 s）
    budget: Duration,
    /// 有没有一趟扫描在飞（**并发上限 = 1 的闸门**；`true` 期间 [`Scan::begin`] 只合并、不派线程）。
    in_flight: bool,
    /// 在飞期间被合并掉的请求：这一趟跑完之后**还要再来一趟**（只补一趟，不管合并了几条）。
    again: bool,
}

/// 一次被采纳的扫描：代次、实例数、纯扫盘耗时（毫秒）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adopted {
    /// 这次扫描的代次
    pub epoch: Epoch,
    /// 快照里的实例条数（磁贴数）
    pub count: usize,
    /// 后台线程里 `game::instances` 的耗时（不含线程创建与排队——那是主机的事，不是扫盘的成本）
    pub elapsed_ms: u64,
}

impl Scan {
    /// 请求一趟扫描：`Some(代次)` = 现在就派线程；`None` = **已有一趟在飞，这一条被合并了**。
    ///
    /// 只增不减（`wrapping_add` 与 `install_epoch` 同款）：**代次相等才是当代次**，
    /// 于是「上一轮还在飞的那份」无论什么时候回来都进不了门。
    ///
    /// ## 为什么返回 `Option`（M505）
    ///
    /// `None` **不是**「这条请求作废了」：它已经在账上——[`Ask::AfterChange`] 会让
    /// [`Scan::finish`] 把「补一趟」交回来；[`Ask::Unchanged`] 则是**被在飞那一趟直接满足**
    /// （请求方没改过任何东西，那一趟的结果就是答案）。调用方拿到 `None` 就什么都不做，
    /// **不许**再 spawn 第二条线程——并发上限是 1，两趟扫同一个盘不会多出任何信息。
    pub fn begin(&mut self, ask: Ask) -> Option<Epoch> {
        self.begin_with(ask, SCAN_STALL)
    }

    /// 同 [`Scan::begin`]，但显式给上限（单测用；生产只有上面那一个入口）。
    pub fn begin_with(&mut self, ask: Ask, budget: Duration) -> Option<Epoch> {
        if self.in_flight {
            // 合并：只有「变更之后」的请求才需要在飞那趟结束之后再补一趟；纯刷新被它直接满足。
            self.again |= ask == Ask::AfterChange;
            return None;
        }
        self.in_flight = true;
        self.epoch = self.epoch.wrapping_add(1);
        self.started = Some(Instant::now());
        self.stalled = false;
        self.budget = budget;
        Some(self.epoch)
    }

    /// **放弃这一轮**：放开闸门，**不动代次**。
    ///
    /// **两个调用点**（都在用户可达的路径上，都对应「那一趟可能永远不回来」）：
    ///
    /// 1. `CoreHost::retry_scan`——用户显式点「扫描超时 · 重新扫描」；
    /// 2. `CoreHost::request_scan` 的 `overdue()` 自愈——在飞那趟超过 `SCAN_STALL` 之后，任何一条
    ///    请求进来都把它当挂了放掉。**这一处覆盖 ①**：面板上的按钮只画在 `Stalled` 里，而
    ///    `Stalled` 只在判超时之后发 ⇒ 用户能点到按钮时扫描必然已经 overdue；只有「没超时就点
    ///    重试」那种 UI 不可达的情形（只有单测能造）才只经 ①。
    ///
    /// 紧跟其后的 `begin` 会领一个新代次派新线程。
    ///
    /// **不改代次的理由**：被放弃那趟迟到的结果回来了也不该被采纳（它可能带着旧盘面），
    /// 而保持代次不变 + 新那趟 `begin` 时 +1 就自然把它挡在门外（`admit` 丢掉并计数）。
    /// **代价**：极少数情况下会真出现两条线程同时在扫（旧那趟还活着 + 新那趟），
    /// 这是「宁可多扫一趟，也不能让列表永远不刷新」的取舍。
    /// **不清 [`Scan::again`]**：在飞期间合并过的「变更后补一趟」意图仍留着，新那趟落地时会多补
    /// 一趟全量盘——**保守**选择（数据正确，只多花一趟）；要省就清，但那要多一条判据，本 mission 不做。
    pub fn release(&mut self) {
        self.in_flight = false;
        // 停表：这一轮不再算「在飞」，之后的 `tick` 不该再拿它报超时（新一轮 `begin` 会重新起表）。
        self.started = None;
    }

    /// 一趟扫描的**回执**：清在飞标记，返回「有没有被合并掉的请求要补一趟」。
    ///
    /// **采纳与丢弃两条路都要调**（`handle` 的 `HostTask::Instances` 分支末尾）：结果是旧代次
    /// 就丢掉，但「这一趟跑完了」这件事仍然成立，挂在它上面的意图必须兑现——否则那条被合并的
    /// 请求会永远悬着（账户名改了、磁贴不更新，而且闸门再也不会放行）。
    pub fn finish(&mut self) -> bool {
        self.in_flight = false;
        // 这一轮结束了（不管结果有没有被采纳），超时告警的时钟也停：否则一轮被判超时之后
        // 那份没人要的结果还会让 `tick` 反复问一个已经不在飞的扫描。
        self.started = None;
        std::mem::take(&mut self.again)
    }

    /// 有没有一趟扫描在飞（并发上限的读口）。
    ///
    /// **只用例读**（`#[cfg(test)]`）：产品路径不需要问这件事——它只经 [`Scan::begin`] 与
    /// [`Scan::finish`]，两处自己就知道闸门开没开。挂在测试上是为了让「≤ 1」有可断言的口。
    #[cfg(test)]
    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// 有没有被合并掉、等在飞那一趟落地后补跑的请求（判据：合并 ≠ 丢弃）。
    #[cfg(test)]
    pub fn again(&self) -> bool {
        self.again
    }

    /// 单测专用：把**当前这一轮**的上限调小（生产路径的上限只由 [`SCAN_STALL`] 定）。
    ///
    /// 存在的理由：超时路径要能在单测里真跑一遍（事件发出去 / 只发一次 / 迟到结果清掉它），
    /// 而等 15 s 会让整个门禁慢十几秒。**调小不等于换阈值**：阈值本身仍只有 [`SCAN_STALL`]。
    #[cfg(test)]
    pub fn shorten_budget(&mut self, budget: Duration) {
        self.budget = budget;
    }

    /// 这一轮**还要不要**报超时（有界兜底，判据是 [`SCAN_STALL`]）。
    ///
    /// `true` 只在「有扫描在飞 + 已经超过上限 + 这一轮还没报过」时返回一次；报过之后
    /// 每拍再问都是 `false`（`tick` 每帧都会问，重复报会把面板刷成噪音）。
    /// 结果落地（[`Scan::adopt`]）会停表，之后永远 `false`。
    pub fn stall(&mut self) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        if self.stalled || started.elapsed() < self.budget {
            return false;
        }
        self.stalled = true;
        true
    }

    /// 在飞那一趟是不是**已经超过本轮上限**（只问不改：超时上报走 [`Scan::stall`]）。
    ///
    /// 给闸门自愈用（`CoreHost::request_scan`）：`tick` 的上报在「已就绪」时会故意早退
    /// （M302 r2 P2-2：不能把有数据的一屏换回占位），所以**报过没报过**不能当成「这一轮还活着」
    /// 的判据；时钟本身才是。
    pub fn overdue(&self) -> bool {
        self.started
            .is_some_and(|started| started.elapsed() >= self.budget)
    }

    /// 这份结果还是不是当代次的？不是的话记一笔丢包（可观测）并返回 `false`。
    ///
    /// 判据是**相等**而不是「更大」：代次是唯一的命名，只有最新一轮发出去的那份作数。
    pub fn admit(&mut self, epoch: Epoch) -> bool {
        if epoch == self.epoch {
            return true;
        }
        self.dropped = self.dropped.wrapping_add(1);
        false
    }

    /// 记下这一份（只在 [`Scan::admit`] 放行之后调）。
    pub fn adopt(&mut self, epoch: Epoch, count: usize, elapsed_ms: u64) {
        // 落地即停表：之后的 `tick` 不该再报超时
        self.started = None;
        self.adopted = Some(Adopted {
            epoch,
            count,
            elapsed_ms,
        });
    }

    /// 当前代次。
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// 最近一次被采纳的扫描（还没落地过 = `None`）。
    pub fn adopted(&self) -> Option<Adopted> {
        self.adopted
    }

    /// 已经丢掉的旧代次结果条数。
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}
