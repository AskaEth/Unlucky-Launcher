//! 案②：`read_step` 的**内部**是否真的用传入的 `idle` 建 timer（M575）。
//!
//! 案①（`engine_mock` / `chunked` 里的 `assert_eq!(stall.idle, 配置值)`）钉的是调用点把哪个值
//! 传进来；这里钉的是 `read_step` 拿到它之后有没有拿它建 `tokio::time::timeout`。把
//! `timeout(idle, step)` 改成常量（例如 5s）而现场仍写传入值 ⇒ 案①全绿，本文件红。
//!
//! 用假时钟（`#[tokio::test(start_paused = true)]`，`tokio::time::pause` 的那套语义）推进
//! 时间：不需要网络，也不受 M551 那种墙钟抖动影响。`tokio` 的 `test-util` feature 只挂在
//! `crates/core/Cargo.toml` 的 `[dev-dependencies]`，不进生产构建。
//!
//! 这里**手动 poll** 而不是 spawn：`advance` 之后必须立刻用 `Poll` 判断「到点没到点」，
//! 不能 `await`——`await` 会把任务挂起，暂停时钟会直接跳到下一个 timer（哪怕它是写死的 5s），
//! 于是「写死一个更大的常量」这种变异反而能绿。手动 poll 让「299ms 仍 pending / 300ms 已
//! ready」成为同步事实。

use std::future::{pending, Future};
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tokio::time::advance;

use super::super::read_step;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

/// idle = 300ms：299ms 时必须还 pending，再推进 1ms 才超时，且现场里的数就是**这个** idle。
#[tokio::test(start_paused = true)]
async fn read_step_fires_exactly_at_the_idle_it_was_given() {
    let mut task = pin!(read_step(
        pending::<Option<u8>>(),
        ms(300),
        0,
        None,
        "fake-clock",
    ));
    let mut cx = Context::from_waker(Waker::noop());

    // 第一次 poll 注册 timer（不用网络）。
    assert!(task.as_mut().poll(&mut cx).is_pending());
    advance(ms(299)).await;
    assert!(
        task.as_mut().poll(&mut cx).is_pending(),
        "idle=300ms 的 timer 在 299ms 就响了：read_step 没用传入的 idle"
    );

    advance(ms(1)).await;
    match task.as_mut().poll(&mut cx) {
        Poll::Ready(Err(error)) => {
            assert_eq!(error.stall.expect("超时错误必须带失速现场").idle, ms(300))
        }
        Poll::Ready(Ok(_)) => panic!("`step` 是 `pending`，不可能读到下一块"),
        Poll::Pending => {
            panic!("idle=300ms 到点仍 pending：read_step 内部的 timer 不是用传入的 idle 建的")
        }
    }
}

/// 任务书点名的形状：**同一个 now 序列**下，`idle=300ms` 还没超、`idle=200ms` 已经超了。
///
/// 两个界在同一个假时钟上并排 poll ⇒ 差异只可能来自 `read_step` 收到的那个参数，抓得住
/// 「两个界都读同一个值」或「内部写死一个常量」。
#[tokio::test(start_paused = true)]
async fn a_300ms_idle_is_still_waiting_where_a_200ms_idle_has_fired() {
    let mut long = pin!(read_step(
        pending::<Option<u8>>(),
        ms(300),
        0,
        None,
        "fake-clock-long",
    ));
    let mut short = pin!(read_step(
        pending::<Option<u8>>(),
        ms(200),
        0,
        None,
        "fake-clock-short",
    ));
    let mut cx = Context::from_waker(Waker::noop());

    assert!(long.as_mut().poll(&mut cx).is_pending());
    assert!(short.as_mut().poll(&mut cx).is_pending());
    advance(ms(250)).await;

    assert!(
        long.as_mut().poll(&mut cx).is_pending(),
        "idle=300ms 的 timer 在 250ms 就响了"
    );
    match short.as_mut().poll(&mut cx) {
        Poll::Ready(Err(error)) => {
            assert_eq!(error.stall.expect("超时错误必须带失速现场").idle, ms(200))
        }
        Poll::Ready(Ok(_)) => panic!("`step` 是 `pending`，不可能读到下一块"),
        Poll::Pending => panic!("idle=200ms 在 250ms 仍未超：read_step 没用传入的 idle"),
    }

    advance(ms(50)).await;
    match long.as_mut().poll(&mut cx) {
        Poll::Ready(Err(error)) => {
            assert_eq!(error.stall.expect("超时错误必须带失速现场").idle, ms(300))
        }
        Poll::Ready(Ok(_)) => panic!("`step` 是 `pending`，不可能读到下一块"),
        Poll::Pending => panic!("idle=300ms 到 350ms 仍未超"),
    }
}
