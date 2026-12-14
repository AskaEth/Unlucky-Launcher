//! 「这个 pid 是我们主动结束的」的进程内登记簿（D10）。
//!
//! M208 实机：挂死的 1.12.2 被强杀后记成「退出码 1（application_error）」，而那一局
//! `error_lines 0`。问题不在判定表，在**信息丢失**：谁发的结束请求只有调用方知道，
//! 进程自己只会回一个 1。
//!
//! 所以把「我们杀过它」变成一条有据可查的事实：
//!
//! - 发送侧（[`crate::launch::tree_kill`]）在发信号前登记 pid，**所有**结束路径都经过那里
//!   （`RunningProcess::stop` / GUI 的 `host::launch::stop` / 看门狗兜底），不需要每个调用点
//!   自己记得标记；
//! - 判定侧（[`crate::launch::launch_session`]）在收尾时取走登记，据此判
//!   [`ExitType::Killed`](crate::launch::exit_analysis::ExitType::Killed) 而不是应用错误。
//!
//! 两条纪律：
//!
//! 1. [`take`] 是**取走**语义（判完就忘）：pid 会被复用，留着旧登记会把别的进程误判成
//!    「我们杀的」；
//! 2. 登记表有上限（[`MAX_TRACKED`]），登记了却没人消费（进程自己先退了）的条目按 FIFO 淘汰，
//!    不随运行时长无限增长。
//!
//! 登记逻辑本身是对 `VecDeque` 的纯操作（`*_in` 私有函数），公开函数只是「取全局锁 + 调纯函数」
//! 的薄包装；测试各持一份自己的表，不共享进程级全局状态。

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

/// 最多同时记住多少个 pid。
pub const MAX_TRACKED: usize = 64;

fn registry() -> &'static Mutex<VecDeque<u32>> {
    static REGISTRY: OnceLock<Mutex<VecDeque<u32>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// 登记逻辑的纯函数版本：只动调用方给的表。
fn note_in(tracked: &mut VecDeque<u32>, pid: u32) {
    if pid == 0 {
        return;
    }
    if tracked.contains(&pid) {
        return;
    }
    while tracked.len() >= MAX_TRACKED {
        tracked.pop_front();
    }
    tracked.push_back(pid);
}

/// 取走逻辑的纯函数版本：命中则删除并返回 `true`。
fn take_in(tracked: &mut VecDeque<u32>, pid: u32) -> bool {
    match tracked.iter().position(|entry| *entry == pid) {
        Some(index) => {
            tracked.remove(index);
            true
        }
        None => false,
    }
}

/// 撤销逻辑的纯函数版本。
fn forget_in(tracked: &mut VecDeque<u32>, pid: u32) {
    if let Some(index) = tracked.iter().position(|entry| *entry == pid) {
        tracked.remove(index);
    }
}

/// 登记「我们正在结束 `pid`」（重复登记不叠加）。
pub fn note(pid: u32) {
    let Ok(mut guard) = registry().lock() else {
        return;
    };
    note_in(&mut guard, pid);
}

/// 取走登记，返回此前是否登记过。
pub fn take(pid: u32) -> bool {
    let Ok(mut guard) = registry().lock() else {
        return false;
    };
    take_in(&mut guard, pid)
}

/// 撤销登记（结束动作没送达、进程其实还在时用，避免下一次误判）。
pub fn forget(pid: u32) {
    let Ok(mut guard) = registry().lock() else {
        return;
    };
    forget_in(&mut guard, pid);
}

#[cfg(test)]
mod tests {
    use super::{forget_in, note_in, take_in, MAX_TRACKED};
    use std::collections::VecDeque;

    fn table() -> VecDeque<u32> {
        VecDeque::new()
    }

    #[test]
    fn noted_pid_is_taken_exactly_once() {
        let mut tracked = table();
        note_in(&mut tracked, 4242);
        assert!(take_in(&mut tracked, 4242), "登记过的 pid 应判成我们杀的");
        assert!(
            !take_in(&mut tracked, 4242),
            "取走语义：判完就忘，避免 pid 复用误伤"
        );
    }

    #[test]
    fn forgetting_a_pid_clears_the_note() {
        let mut tracked = table();
        note_in(&mut tracked, 4243);
        forget_in(&mut tracked, 4243);
        assert!(!take_in(&mut tracked, 4243));
    }

    #[test]
    fn pid_zero_is_never_tracked() {
        // 0 在 POSIX 上是「当前进程组」，绝不能出现在登记表里。
        let mut tracked = table();
        note_in(&mut tracked, 0);
        assert!(!take_in(&mut tracked, 0));
        assert!(tracked.is_empty(), "0 不应留下任何登记");
    }

    #[test]
    fn registry_is_bounded_and_drops_the_oldest() {
        let mut tracked = table();
        let base = 900_000;
        for offset in 0..u32::try_from(MAX_TRACKED).unwrap() + 5 {
            note_in(&mut tracked, base + offset);
        }
        assert!(!take_in(&mut tracked, base), "最早的一条应被 FIFO 淘汰");
        assert!(take_in(&mut tracked, base + 5), "上限之后的条目仍在表里");
    }

    // 守卫①：纯函数钉住 FIFO 与上限边界（表满 + 1）。
    #[test]
    fn full_table_drops_exactly_the_oldest_on_overflow() {
        let mut tracked = table();
        let base = 700_000;
        for offset in 0..u32::try_from(MAX_TRACKED).unwrap() {
            note_in(&mut tracked, base + offset);
        }
        assert_eq!(tracked.len(), MAX_TRACKED, "正好填满时不应提前淘汰");
        assert_eq!(tracked.front(), Some(&base), "填满时最早一条仍在");
        note_in(&mut tracked, base + 1000);
        assert_eq!(tracked.len(), MAX_TRACKED, "溢出后仍不超过上限");
        assert_eq!(tracked.front(), Some(&(base + 1)), "溢出只淘汰最早的一条");
        assert_eq!(tracked.back(), Some(&(base + 1000)), "新条目入表尾");
    }

    // 守卫②：全局 API 的薄验证。用不会与真实 pid 冲突的大哨兵，且只登记一条，
    // 不把全局表推满。挡不住什么：只证明「加锁 + 调纯函数」这条路能走通一次；
    // 不覆盖 FIFO 淘汰与并发互斥正确性，也不证明全局表在用例间隔离（隔离靠其余
    // 用例各自持表，是构造性的）。
    #[test]
    fn global_api_round_trip_is_thin() {
        const PROBE: u32 = 0xFFFF_FF01;
        super::note(PROBE);
        assert!(super::take(PROBE), "全局包装应把 note 落到全局表");
        assert!(!super::take(PROBE), "取走语义经全局包装仍成立");
    }
}
