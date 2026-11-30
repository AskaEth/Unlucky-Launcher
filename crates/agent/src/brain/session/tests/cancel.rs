//! 取消会合（M567）：把「睡 40ms 赌主线程已经进了请求」换成 provider **第一次 poll** 发出的信号。
//!
//! ## 旧形状红在哪
//!
//! `Session::run_turn` 第一句就是 `cancel.reset()`（每轮清旗标，重试的前提）。旧用例让取消线程
//! `sleep(40ms)` 再 `cancel()`：主线程 40ms 内没走到那句 reset（重载 / 绑 1 核时完全可能），取消就
//! 先落地、随后被 reset 吃掉；取消线程只打一枪、已退出 ⇒ 本轮只剩 `request_timeout` 那条路，以
//! `Timeout` 收尾，断言等的是 `Cancelled`。
//!
//! ## 新形状为什么不会再错位
//!
//! provider 的 future 在**第一次被 poll** 时置位 [`Entered`]，取消线程等到它再 `cancel()`。第一次
//! poll 必然晚于 `reset`（请求是 `reset` 之后才发出去的），所以「谁先谁后」不再由调度决定。等待本身
//! 有上限：等不到就 [`Entered::wait`] 返回 `false`、`join` 把用例判红（诊断信息），不会变成新的无限等待。
//!
//! 生产路径一行不改：[`Entered`] 与 [`SilentOnce`] 都住在本文件，而本文件在
//! `crates/agent/src/brain/session.rs` 的 `#[cfg(test)] mod tests` 之下——生产构建里它们不存在。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::{block_on, session_with, TempDir};
use crate::brain::chat::{ChatProvider, ChatReply, ChatRequest, DeltaObserver, ProviderFuture};
use crate::brain::provider::{ProviderConfig, ProviderError};
use crate::brain::{BrainError, ProviderFactory};

/// 「请求已进入」会合点：provider future 第一次被 poll 时 [`Self::mark`]，取消线程 [`Self::wait`]。
struct Entered {
    flag: Mutex<bool>,
    cv: Condvar,
}

impl Entered {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            flag: Mutex::new(false),
            cv: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 置位并唤醒等着的那一个线程（一次性；这条用例只挂一个取消线程）。
    fn mark(&self) {
        *self.lock() = true;
        self.cv.notify_all();
    }

    /// 等到置位为止；`timeout` 是**诊断上限**（等不到返回 `false`），不是新的无限等待。
    fn wait(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut flag = self.lock();
        while !*flag {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            flag = self
                .cv
                .wait_timeout(flag, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        true
    }
}

/// 第一次挂住（模拟「请求发出去就没回来」），之后正常回一句（模拟「重试成功」）。
struct SilentOnce {
    config: ProviderConfig,
    calls: Arc<AtomicUsize>,
    /// 第一次请求的 future 进 poll 时置位（[`Entered`]）。
    entered: Arc<Entered>,
}

impl ChatProvider for SilentOnce {
    fn config(&self) -> &ProviderConfig {
        &self.config
    }

    fn complete<'a>(
        &'a self,
        _request: &'a ChatRequest,
        observer: &'a dyn DeltaObserver,
    ) -> ProviderFuture<'a> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            let entered = Arc::clone(&self.entered);
            return Box::pin(async move {
                // 第一次 poll = 「请求已发出、正在等回复」：`run_turn` 的 reset 只能比这更早。
                entered.mark();
                std::future::pending::<Result<ChatReply, ProviderError>>().await
            });
        }
        observer.on_delta("第二次就通了");
        Box::pin(async move { Ok(ChatReply::text("第二次就通了")) })
    }
}

#[test]
fn cancelling_ends_the_turn_and_the_next_turn_still_runs() {
    let temp = TempDir::new("cancel");
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Entered::new();
    let counter = Arc::clone(&calls);
    let signal = Arc::clone(&entered);
    let factory: ProviderFactory = Arc::new(move |config: &ProviderConfig| {
        Ok(Arc::new(SilentOnce {
            config: config.clone(),
            calls: Arc::clone(&counter),
            entered: Arc::clone(&signal),
        }) as Arc<dyn ChatProvider>)
    });
    // 时限给足（5 秒）：这条要证的是「取消」，不是超时。
    let mut session = session_with(temp.path(), &factory, Duration::from_secs(5));
    let cancel = session.cancel_handle();

    // 会合点：等 provider 真的进了第一次 poll（此时 `run_turn` 的 reset 早已过去）再取消。
    // 上限只是诊断：等不到就让 `join` 把这条用例判红，绝不无限等。
    let canceller = std::thread::spawn(move || {
        assert!(
            entered.wait(Duration::from_secs(5)),
            "provider 的第一次 poll 没在上限内到达：会合点失效（与「取消没生效」是两回事）"
        );
        cancel.cancel();
    });
    let error = block_on(session.run_turn("你好")).expect_err("取消必须让本轮结束");
    canceller.join().expect("取消线程不该 panic");
    assert_eq!(error, BrainError::Cancelled);
    assert!(session.history().is_empty(), "被取消的那一轮要回滚");

    // 重试：不重启、不手动清旗标（`run_turn` 每轮开头 reset）。
    let outcome = block_on(session.run_turn("再说一次")).expect("取消之后必须能立刻重试");
    assert_eq!(outcome.text, "第二次就通了");
    assert_eq!(session.history().len(), 2, "重试那一轮正常入历史");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
