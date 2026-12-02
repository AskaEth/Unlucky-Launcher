//! 单测用的**扫描探针**（M302 r2 P2-1；M505 扩成「按根登记 + 并发峰值」）。
//!
//! ## 为什么要它
//!
//! 上一轮那条「刷新返回时快照还没到」证明不了**扫盘不在调用方线程**——把
//! `spawn("instances", job)` 换成直接 `job()`（inline），事件照样要等 `tick` 才进 host 队列，
//! 那条断言仍然绿（复审 r2 实测整棵树全绿）。真正的判据只能是「扫描体在另一条线程上跑、
//! 而且调用方返回时它还没跑完」，于是这里给它一个可注入的闸门。
//!
//! M505 又要一个判据：**同一时刻在飞的扫描 ≤ 1**（去重闸门的守门用例）。那要数的不是「跑了
//! 几趟」而是「**同时**有几趟」，所以这里再加两个计数：进闸门时 +1 的 `active`、它见过的最大
//! 值 `peak`。闸门同时给了用例「把第一趟按住，再连着请求三趟」的机会——旧实现会真的起四条线程。
//!
//! ## 为什么按根登记（M505 顺带修的 M499 单槽问题）
//!
//! 原先探针是 `Mutex<Option<Arc<Probe>>>` 一个槽：同时只允许一个用例装。现在有两条用例要用
//! 探针（线程判据、并发上限），libtest 默认并行跑 ⇒ 后装的会把先装的顶掉，两条用例互相看不
//! 见对方的闸门。改成 `Vec` 按**数据根**匹配（每个用例的临时根都不同），谁装谁的、互不干扰。
//!
//! **只在 `cfg(test)` 里存在**：产品路径没有这个模块，也读不到它。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use super::super::super::HostEnv;

/// 闸门的等待上限：够大到「inline 变异一定超时」（那时用例本来也要靠它才不挂死），
/// 又够小到不会把门禁拖慢（正常路径毫秒级就放行）。
pub(crate) const GATE: std::time::Duration = std::time::Duration::from_secs(2);

/// 扫描探针：记录扫描体跑在哪条线程上、跑完了几趟、**同时**有几趟在跑、有没有被闸门拦住。
#[derive(Debug)]
pub(crate) struct Probe {
    /// 只有这个数据根起的扫描才会经过本探针（别的用例并发跑扫描时不受影响）
    root: PathBuf,
    /// 扫描体进入时记下的线程 id（每趟一条）
    threads: Mutex<Vec<std::thread::ThreadId>>,
    /// 已经跑完几趟
    finished: AtomicUsize,
    /// 此刻在跑（进了闸门、还没 `leave`）的扫描体条数
    active: AtomicUsize,
    /// `active` 见过的**最大**值 = 历史并发峰值（判据「≤ 1」读它）
    peak: AtomicUsize,
    /// 闸门：扫描体在这里等「放行」（带超时，免得 inline 变异把用例挂死）
    gate: Mutex<mpsc::Receiver<()>>,
    /// 闸门有没有被放行过
    released: AtomicBool,
}

/// 装着的探针（按根登记；同一时刻可以有好几条用例各装各的）。
static PROBES: Mutex<Vec<Arc<Probe>>> = Mutex::new(Vec::new());

impl Probe {
    /// 扫描体进入：记线程、记并发、在闸门下等放行（最多 [`GATE`]，超时自行离开而不是把用例挂死）。
    pub(super) fn enter(&self) {
        self.threads
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(std::thread::current().id());
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        let receiver = self.gate.lock().unwrap_or_else(|error| error.into_inner());
        if receiver.recv_timeout(GATE).is_ok() {
            self.released.store(true, Ordering::SeqCst);
        }
    }

    pub(super) fn leave(&self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.finished.fetch_add(1, Ordering::SeqCst);
    }

    /// 跑过扫描的线程 id。
    pub(super) fn threads(&self) -> Vec<std::thread::ThreadId> {
        self.threads
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// 进过闸门的扫描体条数（= 真起了几条扫描线程）。
    pub(super) fn spawned(&self) -> usize {
        self.threads
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }

    /// 跑完了几趟。
    pub(super) fn finished(&self) -> usize {
        self.finished.load(Ordering::SeqCst)
    }

    /// 此刻在跑的扫描体条数。
    pub(super) fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    /// 历史并发峰值（「同一时刻在飞 ≤ 1」读它）。
    pub(super) fn peak(&self) -> usize {
        self.peak.load(Ordering::SeqCst)
    }

    /// 闸门被放行过没有。
    pub(super) fn released(&self) -> bool {
        self.released.load(Ordering::SeqCst)
    }
}

/// 装一个探针（返回放行端）。同一个根重复装会以新的为准，用例自己负责先卸再装。
pub(crate) fn install_probe(root: PathBuf) -> (Arc<Probe>, mpsc::Sender<()>) {
    let (tx, rx) = mpsc::channel();
    let probe = Arc::new(Probe {
        root,
        threads: Mutex::new(Vec::new()),
        finished: AtomicUsize::new(0),
        active: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        gate: Mutex::new(rx),
        released: AtomicBool::new(false),
    });
    let mut probes = PROBES.lock().unwrap_or_else(|error| error.into_inner());
    probes.retain(|existing| existing.root != probe.root);
    probes.push(Arc::clone(&probe));
    (probe, tx)
}

/// 卸掉这个根上的探针（用例结束前必调，否则那之后同一个根起的扫描会卡在闸门下）。
pub(crate) fn clear_probe(root: &Path) {
    PROBES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .retain(|probe| probe.root != root);
}

/// 等「扫描体真的进闸门」的上限：线程创建 + 调度是毫秒级，1 s 只是给 CI 抖动留余量。
/// 超时意味着**真没起线程**（闸门没拦住任何东西 ⇒ 「并发 ≤ 1」会假绿），所以直接断言失败。
const ENTER: std::time::Duration = std::time::Duration::from_secs(1);

/// 放行端排进去的许可数：**比预期趟数多**，这样变异（真起了四条线程）时它们也不会卡在闸门下
/// 等满 [`GATE`]，用例该红的地方立刻红、而不是慢成 8 秒。
const PERMITS: usize = 8;

/// 等「此刻有 `count` 条扫描体在跑」（没等到就直接断言失败——后面那些「并发 ≤ 1」会假绿）。
pub(super) fn wait_active(probe: &Probe, count: usize) {
    let deadline = std::time::Instant::now() + ENTER;
    while probe.active() < count && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        probe.active() >= count,
        "扫描体没进闸门（此刻 active = {}）：后面「并发 ≤ 1」的断言会假绿",
        probe.active()
    );
}

/// 放行闸门（排一串许可，多给几个防变异时挂死）。
pub(super) fn release_all(release: &mpsc::Sender<()>) {
    for _ in 0..PERMITS {
        let _ = release.send(());
    }
}

/// 这一趟扫描要不要过闸门（只有「装了探针 + 数据根相同」才拦）。
pub(crate) fn probe_for(env: &HostEnv) -> Option<Arc<Probe>> {
    PROBES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .find(|probe| probe.root == env.game.root())
        .cloned()
}
