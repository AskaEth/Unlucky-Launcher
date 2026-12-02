//! `engine_mock/failover` 的共用夹具（M598）：两个源的引擎、限速健康源。
//!
//! 拆成子文件只为守 400 行硬线（用例正文在 `engine_mock/failover.rs` 与
//! `engine_mock/failover/tried_and_failed.rs`）。
//!
//! **不提供墙钟基线**：判据只用结构事实（hits / 事件 / 候选数 / 封禁表），耗时只打印。
//! M584 已经踩过「负载下墙钟断言既假红也假绿」这个坑，这里不再重复。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use unlucky_core::download::backoff::BackoffPolicy;
use unlucky_core::download::cache::ContentCache;
use unlucky_core::download::chunked::ChunkedConfig;
use unlucky_core::download::config::EngineConfig;
use unlucky_core::download::engine::DownloadEngine;
use unlucky_core::download::health::HealthRegistry;
use unlucky_core::download::mirrors::{MirrorTable, PrefixRule};
use unlucky_core::download::progress::ProgressEmitter;
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::types::DownloadRequest;

use super::super::support::{sha1_hex, temp_dir, MockResponse, MockServer};

pub(super) const PAYLOAD_BYTES: usize = 128 * 1024;
/// 外层「不挂死」上界（本模块专用，10s）：判据不依赖墙钟，它只兜「完全无界」。
pub(super) const GATE: Duration = Duration::from_secs(10);
/// 健康源的限速（字节/秒）：128 KiB 的文件约 1s（只为让「成功下载」不是瞬时，与判据无关）。
pub(super) const HEALTHY_RATE: u64 = 128 * 1024;

pub(super) fn payload() -> Vec<u8> {
    (0..PAYLOAD_BYTES)
        .map(|index| (index % 251) as u8)
        .collect()
}

pub(super) fn paced(body: &[u8]) -> MockResponse {
    MockResponse::ok(body.to_vec()).paced(8192, HEALTHY_RATE)
}

/// 两个候选时的引擎配置：探测窗口 1s、正常等头 2s、每源 3 次尝试。
///
/// 3 次尝试是故意的：不可达源若被同源重试，mock 计数与事件条数会一起红。
/// 1s 是给 `localhost` 的首包留的余量：本机实测首次 `localhost` 连接（回环 `::1` 尝试 + 回落）
/// 在 300ms 级窗口下会偶发超时，那会把「活着但回 500」的 mock 误判成不可达。正常上界 2s：
/// **最后一个候选**等不到响应头时也会被判不可达（见 `engine/sources.rs::source_unreachable` 的表）。
pub(super) fn config() -> EngineConfig {
    EngineConfig {
        max_attempts_per_source: 3,
        backoff: BackoffPolicy {
            base_ms: 1,
            max_ms: 2,
            jitter_ratio: 0.0,
            max_attempts: 3,
        },
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        source_probe_timeout: Duration::from_secs(1),
        read_timeout: Duration::from_secs(2),
        chunked: ChunkedConfig::disabled(),
        ..EngineConfig::default()
    }
}

pub(super) struct Harness {
    pub(super) engine: DownloadEngine,
    pub(super) dir: PathBuf,
}

pub(super) fn engine(
    cfg: EngineConfig,
    table: MirrorTable,
    region: RegionProfile,
    progress: ProgressEmitter,
    tag: &str,
) -> Harness {
    let dir = temp_dir(tag);
    let cache = Arc::new(ContentCache::open(dir.join("cache")));
    let engine = DownloadEngine::new(
        cfg,
        Arc::new(table),
        Arc::new(region),
        Arc::new(HealthRegistry::in_memory()),
        cache,
    )
    .with_progress(progress);
    Harness { engine, dir }
}

/// 把官方前缀重写到一个用 `localhost` 拼的镜像上（两个 host 造出两个不同的源 id）。
pub(super) fn table_mirror_of(official: &MockServer, mirror: &MockServer) -> MirrorTable {
    let mut table = MirrorTable::builtin();
    table.add_custom_rule(PrefixRule::new(
        "mock-mirror",
        format!("http://127.0.0.1:{}", official.port()),
        format!("http://localhost:{}", mirror.port()),
    ));
    table
}

pub(super) fn file_request(url: &str, dest: PathBuf, body: &[u8]) -> DownloadRequest {
    DownloadRequest::new(
        unlucky_core::download::types::ResourceKind::ClientJar,
        url,
        dest,
    )
    .with_sha1(sha1_hex(body))
    .with_size(body.len() as u64)
}
