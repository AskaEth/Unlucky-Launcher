//! 内容寻址缓存的单测：两级分片、记录信任（命中不重算）、损坏检测、索引持久化。

mod cache_batch;
mod support;

use std::time::Duration;

use unlucky_core::download::cache::ContentCache;
use unlucky_core::download::types::{HashAlgo, Integrity};

const NOW: u64 = 5_000_000;

fn cache_dir(tag: &str) -> std::path::PathBuf {
    support::temp_dir(tag)
}

#[test]
fn sharded_path_follows_layout() {
    let dir = cache_dir("cache-path");
    let cache = ContentCache::open(&dir);
    let integrity = Integrity::sha1("abcdef0123456789abcdef0123456789abcdef01");
    let path = cache.path_for(integrity.algo, &integrity.hex);
    assert!(path.ends_with("sha1/ab/abcdef0123456789abcdef0123456789abcdef01"));
    assert!(path.starts_with(cache.root()));
    // SHA-256 单独一棵子树。
    let sha256_path = cache.path_for(HashAlgo::Sha256, "00112233445566778899aabbccddeeff");
    assert!(sha256_path.ends_with("sha256/00/00112233445566778899aabbccddeeff"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn insert_then_lookup_hits_without_rehashing() {
    let dir = cache_dir("cache-hit");
    let cache = ContentCache::open(&dir);

    let payload = b"hello unlucky launcher".to_vec();
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let source = dir.join("download.bin");
    std::fs::write(&source, &payload).unwrap();

    let cached = cache
        .insert(&source, &integrity, NOW)
        .expect("写入缓存失败");
    assert!(cached.is_file());
    assert_eq!(cache.len(), 1);

    // 第二次命中：size/mtime 未变 → 记录信任，直接返回（不重算摘要）。
    let hit = cache.lookup(&integrity, NOW + 10).expect("应命中缓存");
    assert_eq!(hit, cached);

    // 文件被删 → 记录作废。
    std::fs::remove_file(&cached).unwrap();
    assert!(cache.lookup(&integrity, NOW + 20).is_none());
    assert_eq!(cache.len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn truncated_cache_file_is_a_miss() {
    let dir = cache_dir("cache-truncate");
    let cache = ContentCache::open(&dir);

    let payload = vec![7_u8; 256];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let source = dir.join("payload.bin");
    std::fs::write(&source, &payload).unwrap();
    let cached = cache.insert(&source, &integrity, NOW).unwrap();

    // 半损坏（长度变了）必须立刻视为未命中。
    std::fs::write(&cached, &payload[..128]).unwrap();
    assert!(cache.lookup(&integrity, NOW + 1).is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn metadata_change_forces_a_rehash() {
    let dir = cache_dir("cache-rehash");
    let cache = ContentCache::open(&dir);

    let payload = vec![3_u8; 128];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let source = dir.join("data.bin");
    std::fs::write(&source, &payload).unwrap();
    let cached = cache.insert(&source, &integrity, NOW).unwrap();
    // 硬链接/复制都可能让源文件与缓存同 inode，先断开再改缓存内容。
    let _ = std::fs::remove_file(&source);

    // 等 mtime 变化（部分文件系统时间戳精度 10ms）。
    std::thread::sleep(Duration::from_millis(30));
    let mut tampered = payload.clone();
    tampered[0] = 9;
    std::fs::write(&cached, &tampered).unwrap();

    // 内容变了 → 摘要不符 → 记录作废。
    assert!(cache.lookup(&integrity, NOW + 100).is_none());
    assert_eq!(cache.len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lookup_verified_rejects_wrong_content_with_same_size() {
    let dir = cache_dir("cache-verified");
    let cache = ContentCache::open(&dir);

    let payload = vec![1_u8; 64];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let path = cache.path_for(integrity.algo, &integrity.hex);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &payload).unwrap();
    cache.register(&path, &integrity, NOW).unwrap();
    // 直接放到缓存位后内容是错的（模拟外部篡改 / 镜像写坏）：同一长度、不同字节。
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&path, vec![2_u8; 64]).unwrap();

    assert!(
        cache.lookup_verified(&integrity, NOW + 1).is_none(),
        "强制校验必须发现内容不符"
    );

    // 内容对了就能通过。
    std::fs::write(&path, &payload).unwrap();
    cache.register(&path, &integrity, NOW).unwrap();
    assert!(cache.lookup_verified(&integrity, NOW + 2).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

/// DL-01 的根因用例：目标位已经有**半截文件**时，`insert` 不能「见同名就跳过复制」。
///
/// 造法：先在缓存位放半截内容，再 `insert` 同一摘要的完整文件。修好之后 insert 会发现内容
/// 核不过、删掉重放，于是缓存里是完整内容，`lookup` 才敢命中；修之前它跳过复制、把半截文件
/// 的 size/mtime 记成「已验证」，`lookup` 会把半截 blob 当命中交出去（数据损坏传到实例里）。
///
/// 变异：把 `cache.rs` 的 `insert` 里 `if target.is_file() && !self.content_matches(...)` 那一行
/// 换回 `if !target.is_file()` ⇒ 本条红在
/// `assert_eq!(std::fs::read(&hit).unwrap(), payload, "缓存里必须是完整内容")`。
#[test]
fn insert_repairs_a_half_written_entry_at_the_target() {
    let dir = cache_dir("cache-half-insert");
    let cache = ContentCache::open(&dir);

    let payload = vec![4_u8; 512];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let target = cache.path_for(integrity.algo, &integrity.hex);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &payload[..128]).expect("先放半截 blob");

    let source = dir.join("full.bin");
    std::fs::write(&source, &payload).unwrap();

    let cached = cache.insert(&source, &integrity, NOW).expect("重放应成功");
    assert_eq!(cached, target);
    assert_eq!(std::fs::read(&cached).unwrap().len(), payload.len());
    assert_eq!(cache.len(), 1);
    let hit = cache.lookup(&integrity, NOW + 1).expect("修好的条目应命中");
    assert_eq!(
        std::fs::read(&hit).unwrap(),
        payload,
        "缓存里必须是完整内容（半截 blob 不许被当成已验证）"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-1 回归：**存量索引**里的旧记录（`version: 1`，由旧 `register` 无条件写入）不得再被
/// `lookup` 信任——旧记录可以让半截 blob 被当成命中，而命中路径不会再走 `insert`，永不自愈。
///
/// 造法正是旧版本会写下的形状：64 字节半截 blob + `index.json` 记录（`size: 64` 与半截文件的
/// `mtime_ms` 完全对得上）。`open` 必须按 [`INDEX_VERSION`] 丢弃 entries。
///
/// 变异：删掉 `cache.rs` 的 `open` 里 `.filter(|index| index.version == INDEX_VERSION)` 那一行
/// ⇒ 本条红在 `assert!(reopened.lookup(...).is_none(), …)`（旧记录被信任，返回 `Some`）。
#[test]
fn a_legacy_unverified_index_is_discarded_so_a_half_blob_is_never_a_hit() {
    use std::time::UNIX_EPOCH;

    let dir = cache_dir("cache-legacy-index");
    let payload = vec![6_u8; 4096];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let cache = ContentCache::open(&dir);
    let target = cache.path_for(integrity.algo, &integrity.hex);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &payload[..64]).expect("先写半截 blob");

    let mtime_ms = std::fs::metadata(&target)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let legacy = format!(
        r#"{{"version": 1, "entries": {{"sha1:{}": {{"algo": "sha1", "hash": "{}", "size": 64, "mtime_ms": {mtime_ms}, "cached_at_ms": 0, "last_verified_ms": 0}}}}}}"#,
        integrity.hex, integrity.hex
    );
    std::fs::write(dir.join("index.json"), legacy).expect("写旧版索引");

    let reopened = ContentCache::open(&dir);
    assert_eq!(
        reopened.len(),
        0,
        "版本不认的索引必须整份丢弃，不留一条未核记录"
    );
    assert!(
        reopened.lookup(&integrity, NOW + 3).is_none(),
        "旧记录（size/mtime 与半截文件一致）不得再让 lookup 命中半截 blob"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// DL-01 的另一半：`register` 的门槛必须与 `lookup` 的信任阈值对齐——**核不过摘要就不写索引**。
///
/// 索引里没有记录 ⇒ `lookup` 连「有这条」都不知道，半截文件**永远不会**被它命中。这条是
/// 「register 有条件」的直接断言：修之前 register 无条件登记，半截文件的 size/mtime 成了
/// 「已验证」的锚点，lookup 命中它。
///
/// 变异：把 `cache.rs` 的 `register` 里摘要比对那一段删掉（`record(...)` 前直接返回 `Ok(())`）
/// ⇒ 本条红在 `assert!(cache.register(&target, &integrity, NOW).is_err())`
/// 与随后的 `assert_eq!(cache.len(), 0)`（两处都在说同一件事：核不过就不许进索引）。
#[test]
fn register_refuses_a_half_file_so_lookup_never_sees_it() {
    let dir = cache_dir("cache-half-register");
    let cache = ContentCache::open(&dir);

    let payload = vec![9_u8; 256];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));
    let target = cache.path_for(integrity.algo, &integrity.hex);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &payload[..64]).unwrap();

    let error = cache
        .register(&target, &integrity, NOW)
        .expect_err("半截文件不得登记");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{error}");
    assert_eq!(cache.len(), 0, "核不过就不许写索引");
    assert!(
        cache.lookup(&integrity, NOW + 1).is_none(),
        "索引里没有记录 ⇒ lookup 永远不会把半截文件当命中"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn index_persists_across_reopen() {
    let dir = cache_dir("cache-persist");
    let payload = vec![5_u8; 32];
    let integrity = Integrity::sha1(support::sha1_hex(&payload));

    {
        let cache = ContentCache::open(&dir);
        let source = dir.join("src.bin");
        std::fs::write(&source, &payload).unwrap();
        cache.insert(&source, &integrity, NOW).unwrap();
        cache.persist().expect("持久化索引失败");
        assert_eq!(cache.stats().entries, 1);
        assert_eq!(cache.stats().total_bytes, 32);
    }

    let reopened = ContentCache::open(&dir);
    assert_eq!(reopened.len(), 1);
    assert!(reopened.lookup(&integrity, NOW + 1).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}
