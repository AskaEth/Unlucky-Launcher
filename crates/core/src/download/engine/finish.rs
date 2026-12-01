//! 一次尝试成功后的收尾：缓存写入 → 原子落盘 → 完成事件；外加两个小工具。
//!
//! 从 `engine.rs` 拆出只为守 400 行硬线（M289 r1 复审又给 engine 加了许可上界与
//! 预算耗尽短路，贴线了）。搬出来的代码逐字节未改，只有可见性从私有放宽到
//! `pub(super)` / `pub(crate)`（跨模块调用需要）。

use std::path::Path;
use std::time::{Duration, Instant};

use super::super::atomic::PartFile;
use super::super::cache::now_ms;
use super::super::error::{DownloadError, DownloadErrorKind};
use super::super::progress::ProgressEvent;
use super::super::types::{Candidate, DownloadId, DownloadOutcome, DownloadRequest};
use super::{AttemptOk, DownloadEngine};

impl DownloadEngine {
    pub(super) fn finish(
        &self,
        req: &DownloadRequest,
        part: PartFile,
        id: DownloadId,
        candidate: &Candidate,
        ok: AttemptOk,
        started: Instant,
    ) -> Result<DownloadOutcome, DownloadError> {
        if let Some(integrity) = &req.integrity {
            // 缓存写入失败不影响交付（缓存纯属加速）。落盘按合并窗口节流（M638）：
            // 连续装 3000 个文件不再每个都全量重写索引 + fsync。
            let now = now_ms();
            let _ = self.cache.insert(part.path(), integrity, now);
            let _ = self.cache.flush_if_due(now);
        }
        part.commit(&req.dest).map_err(|err| {
            DownloadError::new(
                DownloadErrorKind::Io,
                format!("原子落盘失败（{}）：{err}", req.dest.display()),
            )
        })?;
        let elapsed = started.elapsed();
        self.emit(ProgressEvent::Completed {
            id,
            bytes: ok.bytes,
            from_cache: false,
            source: candidate.source.clone(),
            elapsed_ms: millis(elapsed),
        });
        Ok(DownloadOutcome {
            id,
            path: req.dest.clone(),
            bytes: ok.bytes,
            from_cache: false,
            source: candidate.source.clone(),
            resumed_from: ok.resumed_from,
            elapsed,
        })
    }
}

/// 缓存命中时把文件变成工作副本（硬链接优先，跨卷退化为复制）。
pub(super) fn materialize(source: &Path, dest: &Path) -> std::io::Result<u64> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    if std::fs::hard_link(source, dest).is_err() {
        std::fs::copy(source, dest)?;
    }
    Ok(std::fs::metadata(dest)?.len())
}

pub(crate) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use crate::download::atomic::PartFile;
    use crate::download::cache::{ContentCache, BATCH_INTERVAL_MS, BATCH_MAX_ENTRIES};
    use crate::download::config::EngineConfig;
    use crate::download::health::HealthRegistry;
    use crate::download::mirrors::MirrorTable;
    use crate::download::region::RegionProfile;
    use crate::download::types::{
        Candidate, DownloadId, DownloadRequest, HashAlgo, Integrity, ResourceKind,
    };
    use crate::download::verify;

    use super::{AttemptOk, DownloadEngine};

    /// 走**引擎收尾**的写次数兜底（M639）。
    ///
    /// 为什么不能只靠 `cache_batch` 那条：它直接调 `flush_if_due(0)`，钉的是合并判据本身；
    /// 生产里真正决定「每个文件收尾写不写索引」的是本文件的 `finish`。M638 复审实测把它换回
    /// `persist()`（每文件即写）后全部用例仍绿——生产调用点没有守卫，所以这里补一条。
    ///
    /// 变异：把 `finish` 里的 `self.cache.flush_if_due(now)` 换回 `self.cache.persist()`
    /// ⇒ 索引写次数 = 3000（每次全量重写 + fsync，实测 64 s，所以上界公式给到约 80），
    /// 红在 `writes <= windows + interval_writes`。
    #[test]
    fn the_engine_finish_path_batches_index_writes() {
        const ITEMS: u64 = 3000;

        let dir = std::env::temp_dir().join(format!(
            "ull-finish-batch-{}-{}",
            std::process::id(),
            crate::download::cache::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录失败");

        let cache = Arc::new(ContentCache::open(dir.join("cache")));
        let engine = DownloadEngine::new(
            EngineConfig::default(),
            Arc::new(MirrorTable::builtin()),
            Arc::new(RegionProfile::direct(0)),
            Arc::new(HealthRegistry::in_memory()),
            Arc::clone(&cache),
        );
        let dest = dir.join("payload.bin");
        let candidate = Candidate::new("official", "http://127.0.0.1/unused");
        let started = Instant::now();
        for index in 0..ITEMS {
            let mut payload = [0_u8; 32];
            payload[..8].copy_from_slice(&index.to_le_bytes());
            let integrity = Integrity::sha1(verify::digest_bytes(HashAlgo::Sha1, &payload));
            let mut req = DownloadRequest::new(
                ResourceKind::Library,
                "http://127.0.0.1/unused",
                dest.clone(),
            );
            req.integrity = Some(integrity);
            let part = PartFile::for_dest(&dest);
            std::fs::write(part.path(), payload).expect("写中间文件失败");
            engine
                .finish(
                    &req,
                    part,
                    DownloadId::next(),
                    &candidate,
                    AttemptOk {
                        bytes: payload.len() as u64,
                        resumed_from: 0,
                    },
                    started,
                )
                .expect("收尾应成功");
        }

        // 上界 = 条目窗口数（首个文件立即落盘，故 +1）+ 这段时间里可能到点的时钟窗口。
        // 这里用真实时钟（`finish` 内部取 `now_ms()`），所以时间窗口按实际耗时给足。
        let windows = ITEMS / BATCH_MAX_ENTRIES + 1;
        let interval_writes = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
            / BATCH_INTERVAL_MS
            + 1;
        let writes = cache.index_writes();
        assert!(
            writes <= windows + interval_writes,
            "3000 次引擎收尾只该有 ≤{} 次窗口落盘，实际 {writes} 次（每文件即写 = 3000）",
            windows + interval_writes
        );

        // 显式补齐最后一窗（宿主退出路径没有接 flush，见 `cache/index.rs` 模块头）。
        cache.flush().expect("补齐最后一窗失败");
        let reopened = ContentCache::open(dir.join("cache"));
        assert_eq!(
            reopened.len(),
            usize::try_from(ITEMS).unwrap_or(usize::MAX),
            "批量落盘不得丢条目"
        );

        drop(engine);
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
