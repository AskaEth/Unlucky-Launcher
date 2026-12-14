//! `engine_mock/concurrency` 的共用夹具与打印（M727）：真引擎批量驱动、样本结构与曲线表头。
//!
//! 拆成子文件只为守 400 行硬线；判据口径与层表见 `engine_mock/concurrency.rs` 文件头。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use unlucky_core::download::backoff::BackoffPolicy;
use unlucky_core::download::cache::ContentCache;
use unlucky_core::download::chunked::ChunkedConfig;
use unlucky_core::download::config::EngineConfig;
use unlucky_core::download::engine::DownloadEngine;
use unlucky_core::download::health::HealthRegistry;
use unlucky_core::download::mirrors::MirrorTable;
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::types::{DownloadOutcome, DownloadRequest, ResourceKind};

use super::super::support::{temp_dir, MockResponse, MockServer};

/// 一档实测结果。
pub(super) struct Sample {
    pub(super) concurrency: usize,
    pub(super) files: usize,
    pub(super) bytes: u64,
    pub(super) elapsed: Duration,
    /// 服务端看到的峰值在飞连接数（近似，见文件头）。
    pub(super) peak: usize,
    pub(super) hits: usize,
    pub(super) avg_download: Duration,
    /// 走过服务端栅栏的连接数（没开栅栏时恒为 0）。
    pub(super) gate_passed: usize,
    /// 服务端「至少一条连接在写正文」的墙钟并集（见 `support/busy.rs`）。
    pub(super) busy: Duration,
    /// 各连接发送时长之和（见 `support/busy.rs`）。
    pub(super) sending: Duration,
}

impl Sample {
    fn total_mib_per_s(&self) -> f64 {
        self.bytes as f64 / self.elapsed.as_secs_f64() / 1024.0 / 1024.0
    }

    /// 发送窗口吞吐：服务端真在发正文的那段时间里聚合吐了多少字节（报告列）。
    pub(super) fn window_mib_per_s(&self) -> f64 {
        self.bytes as f64 / self.busy.as_secs_f64().max(1e-9) / 1024.0 / 1024.0
    }

    /// **判据口径**：有效并行度 = Σ单连接发送时长 / 发送窗口并集（时间加权平均在飞连接数）。
    /// 限速夹具下每连接速率恒定 ⇒ 它与发送窗口吞吐只差夹具常数；停顿同时抬高分子与分母，约掉。
    pub(super) fn effective_parallelism(&self) -> f64 {
        self.sending.as_secs_f64() / self.busy.as_secs_f64().max(1e-9)
    }
}

pub(super) fn levels() -> Vec<usize> {
    let Ok(text) = std::env::var("ULL_NETCONC_LEVELS") else {
        return vec![4, 8, 16, 32];
    };
    text.split(',')
        .filter_map(|part| part.trim().parse().ok())
        .collect()
}

/// 本机「每文件本地成本」：下载路径上每次都要做的 `create_dir_all` + 写元数据 +
/// `sync_all` + `rename`（与 `atomic.rs` 的 `prepare` / `write_atomic` / `commit` 同形），
/// 取 16 个样本均值。**只用于打印**、不进任何断言：它是顺序、无争用、15 字节的写法，与批次里
/// 几百 KiB + 并发 fsync 的真实成本不是一回事（M652 取证）。
pub(super) fn disk_floor() -> Duration {
    const SAMPLES: u32 = 16;
    let dir = temp_dir("netconc-disk-floor");
    let started = Instant::now();
    for index in 0..SAMPLES {
        let target = dir.join(format!("d{index:02}")).join("f.bin");
        std::fs::create_dir_all(target.parent().expect("父目录")).expect("建目录");
        let tmp = target.with_extension("tmp");
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp).expect("建文件");
            file.write_all(b"{\"resume\":true}").expect("写");
            file.flush().expect("flush");
            file.sync_all().expect("sync");
        }
        std::fs::rename(&tmp, &target).expect("改名");
    }
    let per_file = started.elapsed() / SAMPLES;
    std::fs::remove_dir_all(&dir).ok();
    per_file
}

pub(super) fn print_header() {
    eprintln!(
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12}  {:>12}  {:>14}  {:>10}  {:>10}",
        "并发",
        "文件数",
        "请求数",
        "峰值连接",
        "墙钟(ms)",
        "总吞吐(MiB/s)",
        "发送窗口(ms)",
        "窗口吞吐(MiB/s)",
        "有效并行",
        "单次均(ms)"
    );
}

pub(super) fn print_sample(sample: &Sample) {
    eprintln!(
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12.2}  {:>12}  {:>14.2}  {:>10.2}  {:>10}",
        sample.concurrency,
        sample.files,
        sample.hits,
        sample.peak,
        sample.elapsed.as_millis(),
        sample.total_mib_per_s(),
        sample.busy.as_millis(),
        sample.window_mib_per_s(),
        sample.effective_parallelism(),
        sample.avg_download.as_millis()
    );
}

/// 一批要下的文件：同尺寸、同限速（夹具按脚本顺序发同一份正文，所以不必按路径分发）。
pub(super) struct Batch {
    pub(super) files: usize,
    pub(super) size: usize,
    pub(super) pace: Option<(usize, u64)>,
    pub(super) kind: ResourceKind,
}

/// 用真引擎把 `batch` 按 `concurrency` 个文件在飞跑完，返回这一档的样本。
///
/// 驱动方式与生产一致：`buffer_unordered(concurrency)` 派 `engine.download(..)`，
/// 真正的闸门是引擎里的 `Semaphore`（同 `game/install/execute.rs` 的形状）。
///
/// `barrier` 是服务端的全连接栅栏（见 [`MockServer::start_barrier`]）。临时目录在返回前删掉：
/// 两批 × 四档 × 每档几十个文件，不删会在 `%TEMP%` 里持续累积。
pub(super) async fn run(
    concurrency: usize,
    batch: &Batch,
    barrier: Option<usize>,
    tag: &str,
) -> Sample {
    let body: Vec<u8> = (0..batch.size).map(|index| (index % 251) as u8).collect();
    let script: Vec<MockResponse> = (0..batch.files)
        .map(|_| {
            let response = MockResponse::ok(body.clone());
            match batch.pace {
                Some((piece, rate)) => response.paced(piece, rate),
                None => response,
            }
        })
        .collect();
    let server = match barrier {
        Some(parties) => MockServer::start_barrier(script, parties).await,
        None => MockServer::start(script).await,
    };
    let dir = temp_dir(tag);
    let cfg = EngineConfig {
        max_concurrency: concurrency,
        max_attempts_per_source: 1,
        backoff: BackoffPolicy::none(),
        connect_timeout: Duration::from_secs(5),
        read_timeout: Duration::from_secs(10),
        response_timeout: Duration::from_secs(10),
        chunked: ChunkedConfig::disabled(),
        ..EngineConfig::default()
    };
    let engine = DownloadEngine::new(
        cfg,
        Arc::new(MirrorTable::builtin()),
        Arc::new(RegionProfile::direct(0)),
        Arc::new(HealthRegistry::in_memory()),
        Arc::new(ContentCache::open(dir.join("cache"))),
    );
    let url = server.url("/payload.bin");
    // 每个文件一个子目录：真实布局就是散的（`assets/objects/<xx>/<hash>`），全挤一个目录会把
    // `PartFile` 的目录扫描放大成 O(n²)，量出来的就成了夹具的形状。
    let dests: Vec<PathBuf> = (0..batch.files)
        .map(|index| dir.join(format!("d{index:04}")).join("f.bin"))
        .collect();
    let started = Instant::now();
    let results: Vec<Result<DownloadOutcome, String>> = stream::iter(dests.iter().map(|dest| {
        let request = DownloadRequest::new(batch.kind, url.as_str(), dest.as_path())
            .with_size(batch.size as u64);
        engine.download(request)
    }))
    .buffer_unordered(concurrency)
    .map(|result| result.map_err(|err| err.to_string()))
    .collect()
    .await;
    let elapsed = started.elapsed();
    let mut durations = Vec::with_capacity(batch.files);
    for (index, result) in results.iter().enumerate() {
        match result {
            Ok(outcome) => durations.push(outcome.elapsed),
            Err(message) => panic!("第 {index} 个文件失败：{message}"),
        }
    }
    let total: Duration = durations.iter().sum();
    let (busy, sending) = server.send_stats();
    let sample = Sample {
        concurrency,
        files: batch.files,
        bytes: (batch.files * batch.size) as u64,
        elapsed,
        peak: server.peak_concurrency(),
        hits: server.hits(),
        avg_download: total / u32::try_from(durations.len().max(1)).unwrap_or(u32::MAX),
        gate_passed: server.gate_passed(),
        busy,
        sending,
    };
    server.stop();
    assert_eq!(
        sample.hits, batch.files,
        "每个文件恰好一次请求（不许重试/重下）"
    );
    std::fs::remove_dir_all(&dir).ok();
    sample
}
