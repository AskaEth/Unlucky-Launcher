//! 「每条连接最多多快」与「所有连接到齐才放行」两件夹具行为。
//!
//! 从 `support/server.rs` 拆出只为守 400 行硬线（M584 r1：给服务端加栅栏之后那边到 453 行）。
//! 两个原件原先都是 `server.rs` 的私有函数/类型，搬出来逐字未改，只把可见性放宽到 `pub(super)`。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

/// 全连接栅栏的兜底时长：等不齐就当「许可没有放行这么多」。
///
/// 取值理由：正常路径上 16 个连接在毫秒级到齐，15s 是「绝不该等这么久」的量级；
/// 变异（许可被写死成 8）时每个等待者都会在这条线上红出来。
const GATE_TIMEOUT: Duration = Duration::from_secs(15);

/// 「到齐才放行」的闸门：每个连接自增，凑够 `expect` 个才一起继续。
///
/// 为什么不用 `tokio::sync::Barrier`：Barrier 一旦有一个等待者超时，这一代就再也凑不齐；
/// 而这里要的是「许可不够 ⇒ 每个等待者各自超时 ⇒ 每个请求都以失败收场」。用 5ms 轮询实现，
/// 简单到不需要推理代际语义（夹具里 16 个连接的轮询成本可以忽略）。
pub(super) struct Gate {
    expect: usize,
    arrived: AtomicUsize,
}

impl Gate {
    pub(super) fn new(expect: usize) -> Self {
        Self {
            expect: expect.max(1),
            arrived: AtomicUsize::new(0),
        }
    }

    /// 记一次到达，并等到凑够 `expect`（返回 `true`）或超时（`false`）。
    pub(super) async fn pass(&self) -> bool {
        self.arrived.fetch_add(1, Ordering::SeqCst);
        let deadline = std::time::Instant::now() + GATE_TIMEOUT;
        loop {
            if self.arrived.load(Ordering::SeqCst) >= self.expect {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

/// 按「每秒 `bytes_per_sec` 字节」发完 `body`：每片写完对齐到**它本该发完的时刻**。
///
/// 对齐而不是片间固定 sleep：sleep 的粒度（Windows 默认 ~15.6ms）只会让单次等待变长，对齐到时间轴
/// 之后这些多出来的等待被下一片的「已超时」吞掉，总时长仍 ≈ `body.len() / bytes_per_sec`。
///
/// **最后一片之后不再睡**（M584 r1）：上一版会无条件睡到 `offset/rate`，可客户端早已读完正文、
/// 释放了许可，服务端任务还挂着 ⇒ `peak_concurrency` 系统性虚高约 2×，那条「峰值连接」列量的
/// 是夹具自己的尾巴。
pub(super) async fn write_paced(
    stream: &mut TcpStream,
    body: &[u8],
    piece: usize,
    bytes_per_sec: u64,
    sent: &std::sync::atomic::AtomicU64,
) -> std::io::Result<()> {
    let started = std::time::Instant::now();
    let piece = piece.max(1);
    let rate = bytes_per_sec.max(1) as f64;
    let mut offset = 0;
    while offset < body.len() {
        let end = (offset + piece).min(body.len());
        stream.write_all(&body[offset..end]).await?;
        stream.flush().await?;
        sent.fetch_add((end - offset) as u64, Ordering::Relaxed);
        offset = end;
        if offset >= body.len() {
            break;
        }
        let due = Duration::from_secs_f64(offset as f64 / rate);
        let elapsed = started.elapsed();
        if due > elapsed {
            tokio::time::sleep(due - elapsed).await;
        }
    }
    Ok(())
}
