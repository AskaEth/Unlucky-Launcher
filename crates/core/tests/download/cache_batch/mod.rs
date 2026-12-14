//! 批量落盘的行为判据（M638）：合并真的发生、`lookup` 不变、被杀最多丢一个窗口、退出补齐。
//!
//! 计量结论与代价写在 `crates/core/src/download/cache/index.rs` 模块头；这里只钉行为。
//! 时间判据一律用显式时钟（`flush_if_due(now)`），不睡墙钟。

use std::path::Path;

use unlucky_core::download::cache::{ContentCache, BATCH_INTERVAL_MS, BATCH_MAX_ENTRIES};
use unlucky_core::download::types::Integrity;

const NOW: u64 = 5_000_000;

fn cache_dir(tag: &str) -> std::path::PathBuf {
    crate::support::temp_dir(tag)
}

/// 造一个内容唯一的小文件并 `insert`（缓存写入路径与生产同一条：核摘要后才进索引）。
fn insert_file(cache: &ContentCache, src: &Path, index: u64) -> Integrity {
    let mut payload = [0_u8; 32];
    payload[..8].copy_from_slice(&index.to_le_bytes());
    let _ = std::fs::remove_file(src);
    std::fs::write(src, payload).expect("写合成文件失败");
    let integrity = Integrity::sha1(crate::support::sha1_hex(&payload));
    cache.insert(src, &integrity, NOW).expect("写缓存失败");
    integrity
}

/// 判据主体：3000 次 insert 只产生 ≤ `3000 / BATCH_MAX_ENTRIES + 1` 次索引写。
///
/// 变异：把 `flush_if_due` 改成 `pending > 0` 就写（去掉合并判据）⇒ 本条红在
/// `assert!(writes <= full_windows, …)`（实测 writes = 3000）。
///
/// **注意**：把下载收尾（`engine/finish.rs`）的调用改回 `persist()` **不会**让本条红——
/// 它直接调 `flush_if_due`，不经过引擎收尾。那个生产调用点由
/// `engine/finish.rs::the_engine_finish_path_batches_index_writes` 钉住（M639）。
#[test]
fn three_thousand_inserts_collapse_into_a_bounded_number_of_index_writes() {
    let dir = cache_dir("cache-batch-count");
    let cache = ContentCache::open(&dir);
    let src = dir.join("src.bin");

    let mut last = None;
    for index in 0..3000_u64 {
        last = Some(insert_file(&cache, &src, index));
        cache.flush_if_due(0).expect("批量落盘失败");
    }
    let full_windows = 3000 / BATCH_MAX_ENTRIES;
    let writes = cache.index_writes();
    assert!(
        writes <= full_windows,
        "3000 次 insert 只该有 ≤{full_windows} 次窗口落盘，实际 {writes} 次"
    );

    // 显式补齐最后一次不满的窗口。
    cache.flush().expect("显式 flush 失败");
    let writes = cache.index_writes();
    assert!(
        writes <= full_windows + 1,
        "补齐后索引写次数应 ≤{}，实际 {writes}",
        full_windows + 1
    );

    // lookup 行为不变（记录信任：size/mtime 未变直接命中），最后一个条目也在。
    let integrity = last.expect("至少插入一条");
    let hit = cache
        .lookup(&integrity, NOW + 1)
        .expect("最后一个条目应命中");
    assert!(hit.is_file());

    // 批量写出的索引仍可跨进程加载：条目全在，lookup 仍命中。
    let reopened = ContentCache::open(&dir);
    assert_eq!(reopened.len(), 3000, "批量落盘不得丢条目");
    assert!(reopened.lookup(&integrity, NOW + 2).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

/// 代价判据：进程被杀（不跑 `Drop` 收尾）时最多丢一个合并窗口，其余条目下次启动仍在。
///
/// 变异：把 `flush_if_due` 改成永远 `Ok(false)`（从不合并落盘）⇒ 丢 133 条 > 64，本条红。
#[test]
fn a_kill_without_the_final_flush_loses_at_most_one_batch() {
    let dir = cache_dir("cache-batch-kill");
    let cache = ContentCache::open(&dir);
    let src = dir.join("src.bin");

    let inserted = BATCH_MAX_ENTRIES * 2 + 5;
    for index in 0..inserted {
        insert_file(&cache, &src, index);
        cache.flush_if_due(0).expect("批量落盘失败");
    }
    // 模拟被强杀：不跑 `Drop` 里的收尾 flush。
    std::mem::forget(cache);

    let reopened = ContentCache::open(&dir);
    let lost = inserted - reopened.len() as u64;
    assert!(
        lost <= BATCH_MAX_ENTRIES,
        "被杀最多丢一个合并窗口（{BATCH_MAX_ENTRIES} 条），实际丢 {lost} 条"
    );
    assert!(!reopened.is_empty(), "窗口之前的条目必须已经落盘");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 退出补齐：不满一个窗口的条目由 `Drop` 收尾写入。
///
/// 变异：删掉 `cache/index.rs` 的 `impl Drop for ContentCache`（或让 `flush` 变空）
/// ⇒ 本条红在 `assert_eq!(reopened.len(), 5)`（重开读到 0 条）。
#[test]
fn dropping_the_cache_flushes_the_last_partial_batch() {
    let dir = cache_dir("cache-batch-drop");
    let integrities = {
        let cache = ContentCache::open(&dir);
        let src = dir.join("src.bin");
        let mut integrities = Vec::new();
        for index in 0..5_u64 {
            integrities.push(insert_file(&cache, &src, index));
            cache.flush_if_due(0).expect("批量落盘失败");
        }
        assert_eq!(cache.index_writes(), 0, "5 条不足一个窗口，不该落盘");
        integrities
    };

    let reopened = ContentCache::open(&dir);
    assert_eq!(reopened.len(), 5, "退出时待落盘的条目必须补齐");
    assert!(reopened.lookup(&integrities[4], NOW + 1).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

/// 时间窗：不足一个条目窗口时，距上次落盘超过 `BATCH_INTERVAL_MS` 也补写一次。
#[test]
fn the_interval_forces_a_flush_even_below_the_entry_batch() {
    let dir = cache_dir("cache-batch-interval");
    let cache = ContentCache::open(&dir);
    let src = dir.join("src.bin");
    insert_file(&cache, &src, 1);

    assert!(!cache.flush_if_due(BATCH_INTERVAL_MS - 1).unwrap());
    assert_eq!(cache.index_writes(), 0, "窗口未到不得落盘");
    assert!(cache.flush_if_due(BATCH_INTERVAL_MS).unwrap());
    assert_eq!(cache.index_writes(), 1, "窗口到点必须落盘");

    let _ = std::fs::remove_dir_all(&dir);
}
