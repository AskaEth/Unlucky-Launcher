//! `scan_phase.rs` 那条真 host 用例的两件等待工具（M650）。
//!
//! 单独一份只为守 400 行硬线：`scan_phase.rs` 是「三态接线 + 重试落点」的判据文件，等快照 /
//! 临时根这两件事是用例的脚手架，不必挤在同一个文件里（与 `presenter/host/game/refresh/pump.rs`
//! 同一个分工）。**只在 `#[cfg(test)]` 里存在**：产品路径没有这个模块。

use std::time::{Duration, Instant};

use crate::app::state::App;

/// 等一次实例快照落地的上限（**真实时间**）。
///
/// 临时根里只有一条档案，扫盘是毫秒级；20 s 是给 CI 抖动（冷 target / 并发用例抢 CPU）留的
/// 余量。超时意味着真的坏了（线程没起 / 事件没人抽 / 快照没发布），不是「慢了一点」。
pub(super) const SNAPSHOT_WAIT: Duration = Duration::from_secs(20);

/// 收尾时等启动线程回报失败的上限（真实时间）：只影响临时根什么时候删，不进判据。
pub(super) const CLEANUP_WAIT: Duration = Duration::from_secs(10);

/// 临时数据根：**进程内唯一**（`<pid>` + 原子序号）。
///
/// `<pid>` 只区分进程：libtest 默认并行，同一进程里的并发用例若共用一个目录，一条用例的
/// `remove_dir_all` 会撕掉另一条刚写好的 `profiles.json` / 实例目录（M650 之前就是这样）。
/// 序号由进程内的静态计数器发，目录名因此与「哪条用例先跑」无关。
pub(super) fn temp_root() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ull-m304-launch-beat-{}-{seq}", std::process::id()))
}

/// 推进到 `done(app)` 为真；判据是**状态真的变了**，上限是**真实时间**。
///
/// ## 为什么不能按拍数等（M650 的根因）
///
/// `App::advance(elapsed)` 只把 `elapsed` 喂给 presenter 当**仿真**时长，它自己一毫秒都不睡：
/// 「200 拍」在真实时间上是微秒级。而扫盘跑在**真线程**上（`host/game/refresh.rs::spawn_scan`
/// 就是 `std::thread::spawn`），两者之间**没有任何同步原语**——按拍数等等于赌「线程在我跑完
/// 这 200 次循环之前已经读完盘」，并发用例一多 / 冷 target 一抖就输。
///
/// ## 为什么轮询到条件为止不是碰运气
///
/// 判据（快照已落进 `AppState`）的成立需要三段全部完成：线程读完盘 → `HostTask` 入通道 →
/// `tick` 抽进 host → `pump` 落到状态。条件不成立就继续等（每拍之间真的 `sleep` 让线程跑），
/// 上限远大于一次临时根扫盘的真实耗时；慢只改变**等多久**，不改变**判不判绿**。这与 M648 的
/// `app/tests/refresh_segments.rs::advance_until` 是同一个口径。
pub(super) fn advance_until(app: &mut App, wait: Duration, done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        if done(app) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        app.advance(crate::app::state::TICK);
        std::thread::sleep(Duration::from_millis(5));
    }
}
