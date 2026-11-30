//! 内容寻址缓存：两级分片 + 「记录信任」命中快路径。
//!
//! 布局承设计文档 `04 §2` 与 analyse/03 §5.7：`<cache>/sha1/<hash[0..2]>/<hash>`（两级分片，
//! 避开 NTFS 单目录几十万条目塌陷）。
//!
//! 修 HMCL 的坑（analyse/03 §8.2 第 7 点）：它每次命中都重算整个文件的 SHA-1，
//! 3000 个资源对象意味着启动期几百 MB 的无谓读盘。这里写入时记录 `{hash, size, mtime}`，
//! **此后信任记录**：size/mtime 都没变就直接命中；只有元数据变了才重算一次摘要并刷新记录。
//!
//! 记录信任的前提是**记录本身可信**（DL-01）：[`ContentCache::register`] 先核 size + 哈希才写
//! 记录，[`ContentCache::insert`] 遇到目标位已有同名文件也重核、核不过就重放。索引里没有
//! 「没核过的条目」，所以 `lookup` 比 size + mtime 才不是拍脑袋。
//!
//! **存量索引**：上面这条只对新记录成立——旧版本（`INDEX_VERSION` 1）的 `register` 无条件登记，
//! 旧索引里可以有「size/mtime 指向半截 blob」的记录，而命中路径不会再走 `insert`，永不自愈。
//! 所以 [`ContentCache::open`] 按 [`INDEX_VERSION`] 校验：版本不认就**整份丢弃 entries**，
//! 缓存本来随时可丢，代价只是下一次重算/重下。

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::atomic::write_atomic;
use super::types::{HashAlgo, Integrity};
use super::verify;

/// 索引文件名（放在缓存根下）。
pub const INDEX_FILE: &str = "index.json";
/// 索引格式版本。
///
/// **2（M611 / DL-01）**：1 及以前，`register` 不核哈希就登记，「有记录」不等于「内容核过」；
/// `lookup` 因此会把半截 blob 当命中，且命中后不再回 `insert`（永不自愈）。2 起记录只由
/// 核过摘要的 `register` 产生。旧索引由 [`ContentCache::open`] 整份丢弃，不迁移：
/// 缓存是纯加速层，重建的代价是重算一次摘要（文件还在时）或重下一次（文件已坏），
/// 比「带着未核记录跑」便宜得多。
pub const INDEX_VERSION: u32 = 2;

/// 一条缓存记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheRecord {
    /// 算法。
    pub algo: HashAlgo,
    /// 摘要（小写十六进制）。
    pub hash: String,
    /// 字节数。
    pub size: u64,
    /// 文件修改时间（unix 毫秒）——记录信任的锚点。
    pub mtime_ms: u64,
    /// 写入缓存时间。
    pub cached_at_ms: u64,
    /// 最近一次真正校验的时间（0 = 从未校验，走记录信任）。
    pub last_verified_ms: u64,
}

/// 缓存统计（诊断页）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStats {
    /// 条目数。
    pub entries: usize,
    /// 总字节数。
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheIndex {
    version: u32,
    #[serde(default)]
    entries: BTreeMap<String, CacheRecord>,
}

impl Default for CacheIndex {
    fn default() -> Self {
        Self {
            version: INDEX_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

/// 内容寻址缓存。
#[derive(Debug)]
pub struct ContentCache {
    root: PathBuf,
    index: Mutex<CacheIndex>,
}

impl ContentCache {
    /// 打开（或初始化）缓存根目录；索引损坏时从空表重建（缓存随时可丢，不阻断启动）。
    ///
    /// **版本不认 = 整份丢弃**（DL-01 的存量面）：旧索引里的记录是旧 `register` 无条件写的，
    /// 「记录存在」不代表「内容核过摘要」，而命中路径不会再走 `insert` 去核——留着它就是一个
    /// 永不自愈的静默损坏源。丢弃后 `persist` 会把索引重写成当前 [`INDEX_VERSION`]。
    #[must_use]
    pub fn open(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let index_path = root.join(INDEX_FILE);
        let index = std::fs::read(&index_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<CacheIndex>(&bytes).ok())
            .filter(|index| index.version == INDEX_VERSION)
            .unwrap_or_default();
        Self {
            root,
            index: Mutex::new(index),
        }
    }

    /// 缓存根目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 某个摘要对应的缓存路径（两级分片）。
    #[must_use]
    pub fn path_for(&self, algo: HashAlgo, hash: &str) -> PathBuf {
        let shard = hash.get(..2).unwrap_or(hash);
        self.root.join(algo.as_str()).join(shard).join(hash)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CacheIndex> {
        self.index
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn key(algo: HashAlgo, hash: &str) -> String {
        format!("{}:{hash}", algo.as_str())
    }

    /// 命中查询（记录信任：size + mtime 未变则**不重算**摘要）。
    ///
    /// 凭什么敢信任一条索引项：**索引项只在 [`Self::register`] 逐字节核过摘要之后才存在**
    /// （见那边的文档）。所以 size + mtime 与索引一致 ⇒ 这是一份「内容核过、此后没被人动过」
    /// 的文件；被删 / 被截断 / 被改写（mtime 跟着变）都在下面当场作废或重算一次。
    ///
    /// 已知边界：**原地**改写内容又把 mtime 原样按回去（`filetime` 一类工具）时本函数看不见——
    /// 那已经超出「缓存自己坏了」的范围；要强判据请用 [`Self::lookup_verified`]。
    #[must_use]
    pub fn lookup(&self, integrity: &Integrity, now_ms: u64) -> Option<PathBuf> {
        let path = self.path_for(integrity.algo, &integrity.hex);
        let record = self
            .lock()
            .entries
            .get(&Self::key(integrity.algo, &integrity.hex))
            .cloned()?;
        let Ok(meta) = std::fs::metadata(&path) else {
            // 文件被删：记录作废，避免每次命中都白查一次磁盘。
            self.forget(integrity);
            return None;
        };
        if !meta.is_file() || meta.len() != record.size {
            // 文件被删/被截断：记录作废。
            self.forget(integrity);
            return None;
        }
        let mtime_ms = mtime_ms(&meta);
        if mtime_ms == record.mtime_ms {
            return Some(path);
        }
        // 元数据变了（外部动过文件）：重算一次摘要再决定。
        let Ok(actual) = verify::digest_file(&path, integrity.algo) else {
            self.forget(integrity);
            return None;
        };
        if !verify::matches(&integrity.hex, &actual) {
            self.forget(integrity);
            return None;
        }
        self.refresh_record(integrity, &meta, now_ms);
        Some(path)
    }

    /// 强制校验的命中查询（抽样/定期后台校验用，慢但可信）。
    #[must_use]
    pub fn lookup_verified(&self, integrity: &Integrity, now_ms: u64) -> Option<PathBuf> {
        let path = self.path_for(integrity.algo, &integrity.hex);
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() {
            self.forget(integrity);
            return None;
        }
        let actual = verify::digest_file(&path, integrity.algo).ok()?;
        if !verify::matches(&integrity.hex, &actual) {
            self.forget(integrity);
            return None;
        }
        self.refresh_record(integrity, &meta, now_ms);
        Some(path)
    }

    /// 把已校验通过的文件放进缓存（硬链接优先，跨卷退化为复制）。
    ///
    /// **目标位已有同名文件时不能当作「已经有了」**（DL-01 的根因）：一次被打断的复制会在那里
    /// 留下半截 blob，跳过复制再登记就等于把它记成「已验证」，之后 [`Self::lookup`] 会拿它当命中
    /// 交付给调用方。所以这里先按期望摘要把已有文件核一遍，核不过就删掉重放；最后统一走
    /// [`Self::register`]——那条路自己也要核 size + 哈希。于是「索引里有这条」恒等于
    /// 「这份内容被逐字节核过」，[`Self::lookup`] 的 size + mtime 信任才站得住。
    ///
    /// 代价：每次 `insert` 多算一遍摘要（调用方通常刚在下载流里算过）。放在写缓存这一次，
    /// 换来的是此后每次命中都不必重算——与模块头「写入时记账、此后信任记录」同一取舍。
    ///
    /// # Errors
    ///
    /// 建目录 / 删旧条目 / 复制失败，或**新内容仍核不过摘要**时返回 IO 错误（后者是
    /// [`io::ErrorKind::InvalidData`]，由 [`Self::register`] 把关）。
    pub fn insert(&self, source: &Path, integrity: &Integrity, now_ms: u64) -> io::Result<PathBuf> {
        let target = self.path_for(integrity.algo, &integrity.hex);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if target.is_file() && !self.content_matches(&target, integrity) {
            // 半截 / 被污染的同名条目：先删再放。`link_or_copy` 落在已存在的目标上会直接失败。
            match std::fs::remove_file(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if !target.is_file() {
            link_or_copy(source, &target)?;
        }
        self.register(&target, integrity, now_ms)?;
        Ok(target)
    }

    /// 登记一个已在缓存位的文件（`assets` 已在游戏目录里的补登记场景）。
    ///
    /// **登记前必须核得过摘要**（DL-01 的根因就在这条缺失）：索引一旦有记录，
    /// [`Self::lookup`] 此后只比 size + mtime，所以「记录」必须与「核过的内容」一一对应。
    /// 半截 / 内容不符时返回 [`io::ErrorKind::InvalidData`] 且**不写索引**——索引里没有记录，
    /// [`Self::lookup`] 就永远不会把它当命中。
    ///
    /// 摘要覆盖全部字节，所以「哈希对」必然「size 也对」；先取 metadata 再算摘要，是为了让
    /// 记录里的 mtime 不晚于被核的内容：之后任何改动都会让 mtime 偏离记录 ⇒ 命中路径重算摘要。
    ///
    /// # Errors
    ///
    /// 文件不存在 / 不是普通文件 / 读不出来，或内容与 `integrity` 不符。
    pub fn register(&self, path: &Path, integrity: &Integrity, now_ms: u64) -> io::Result<()> {
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("缓存条目不是普通文件：{}", path.display()),
            ));
        }
        let actual = verify::digest_file(path, integrity.algo)?;
        if !verify::matches(&integrity.hex, &actual) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "缓存条目内容与摘要不符，拒绝登记：{}（期望 {}，实得 {actual}）",
                    path.display(),
                    integrity.hex
                ),
            ));
        }
        self.record(&meta, integrity, now_ms);
        Ok(())
    }

    /// 某条已有文件的内容是不是期望的那一份（[`Self::insert`] 的重放判据）。
    fn content_matches(&self, path: &Path, integrity: &Integrity) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() {
            return false;
        }
        verify::digest_file(path, integrity.algo)
            .map(|actual| verify::matches(&integrity.hex, &actual))
            .unwrap_or(false)
    }

    /// 写一条记录（**只在内容已被核过**时调用；唯一调用点是 [`Self::register`]）。
    fn record(&self, meta: &std::fs::Metadata, integrity: &Integrity, now_ms: u64) {
        let record = CacheRecord {
            algo: integrity.algo,
            hash: integrity.hex.clone(),
            size: meta.len(),
            mtime_ms: mtime_ms(meta),
            cached_at_ms: now_ms,
            last_verified_ms: now_ms,
        };
        self.lock()
            .entries
            .insert(Self::key(integrity.algo, &integrity.hex), record);
    }

    /// 删除一条缓存（含文件）。
    pub fn remove(&self, integrity: &Integrity) -> io::Result<()> {
        let path = self.path_for(integrity.algo, &integrity.hex);
        self.forget(integrity);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }

    fn forget(&self, integrity: &Integrity) {
        self.lock()
            .entries
            .remove(&Self::key(integrity.algo, &integrity.hex));
    }

    fn refresh_record(&self, integrity: &Integrity, meta: &std::fs::Metadata, now_ms: u64) {
        if let Some(record) = self
            .lock()
            .entries
            .get_mut(&Self::key(integrity.algo, &integrity.hex))
        {
            record.size = meta.len();
            record.mtime_ms = mtime_ms(meta);
            record.last_verified_ms = now_ms;
        }
    }

    /// 统计。
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        let index = self.lock();
        CacheStats {
            entries: index.entries.len(),
            total_bytes: index.entries.values().map(|record| record.size).sum(),
        }
    }

    /// 索引条目数（`stats` 的便捷版本）。
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    /// 索引是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 原子持久化索引（`cache/index.json`）。
    pub fn persist(&self) -> io::Result<()> {
        let json = {
            let index = self.lock();
            serde_json::to_vec_pretty(&*index).map_err(io::Error::other)?
        };
        write_atomic(&self.root.join(INDEX_FILE), &json)
    }
}

/// 硬链接优先，失败退化为复制（跨卷/权限不足时）。
fn link_or_copy(source: &Path, target: &Path) -> io::Result<()> {
    match std::fs::hard_link(source, target) {
        Ok(()) => Ok(()),
        Err(_) => std::fs::copy(source, target).map(|_| ()),
    }
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// 当前 unix 毫秒（引擎统一取一次再往下传，避免测试里到处读时钟）。
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}
