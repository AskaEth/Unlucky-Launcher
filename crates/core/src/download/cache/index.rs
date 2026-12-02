//! 索引的加载、批量落盘与生命周期收尾（`cache.rs` 的持久化半边，拆出只为守 400 行硬线）。
//!
//! # 批量落盘（M638）
//!
//! 旧版每个文件收尾都 `persist()`：全量重写整份 `index.json` + `fsync`。3000 个 1 KiB
//! 合成文件逐个 `insert` + `persist` 的实测：**索引累计写出 1 170 501 000 B（约 1.09 GiB）**，
//! 其中 `persist` 累计 50.0 s（`insert` 本身 20.5 s）；同机「3000 次 insert + 一次落盘」
//! 只要 16.4 s、索引写一次 780 037 B。改成合并后同一夹具是 **47 次写 / 18 625 211 B
//! （17.76 MiB）**——写量约 1/63。计量方式：累加每次 `index.json` 落盘后的文件长度，
//! 墙钟只作参考。索引是纯加速层，每个文件都保证「进程一死也不丢」不值这个价。
//!
//! 现在由 [`ContentCache::flush_if_due`] 决定是否写：**距上次落盘攒够
//! [`BATCH_MAX_ENTRIES`] 条**或**超过 [`BATCH_INTERVAL_MS`]** 才写一次。进程被杀时最多丢
//! 「最后一次合并范围」：不超过 `BATCH_MAX_ENTRIES` 条，**再加并发在飞数**——每个正在收尾的
//! 文件都可能在快照之后插进一条记录；默认 16 路并发时实际量级是 64 + 16 ≈ 80 条。
//! 丢的只是加速记录——下次重算摘要（文件还在）或重下（文件已坏），**不会**把没核过的
//! 内容当命中：记录仍然只在 [`ContentCache::register`] 核过摘要后才进索引（DL-01）。
//!
//! # 正常退出也补不齐最后一窗（M639）
//!
//! [`ContentCache::flush`] 只有 [`Drop`] 一个调用点，而**登记处里的那一份缓存不会跑到析构**：
//! `download/shared.rs` 把 `Arc<ContentCache>` 挂在进程级 `OnceLock` 登记处（`engine_for`），
//! 静态不跑析构，宿主（presenter / CLI / app-iced）也没有现成的退出钩子调 `flush()`。
//! 所以走共享引擎时**正常退出与被杀同价**：同样是丢最后一窗（≤ `BATCH_MAX_ENTRIES` + 并发
//! 在飞数，默认 16 路约 80 条加速记录），下次重算即可——正确性不受影响（DL-01 与落盘时机
//! 解耦），只是首次命中的那几个文件要多算一次摘要。（直接构造的短命引擎在析构时会补齐自己
//! 那一窗，但它们的窗口只有本请求那几个文件。）
//!
//! 这里选择**如实写文档**而不是新造全局退出钩子：仓里没有现成的宿主收尾点可挂，`atexit`
//! 一类全局钩子要在一个静态活到进程末尾的前提下抢在运行时销毁之前跑，风险与代价都远大于
//! 「重算 ≤80 条摘要」。将来宿主真的有了收尾路径，在那里调一次 `flush()` 即可，本模块不必改。
//! `persist()` 保留为「无条件写」的显式口子，语义与旧版一致。
//!
//! `flush_if_due` 的调用点是下载收尾（`engine/finish.rs`），也就是每个新条目落地的时刻；
//! 空闲时不需要额外定时器。`last_persist_ms` 从 0 起算 ⇒ 真实时钟下**第一个文件立即落盘**，
//! 之后才进入合并窗口（单个小下载的持久性与旧版一致）。

use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};

use super::super::atomic::write_atomic;
use super::{now_ms, CacheRecord, ContentCache, BATCH_INTERVAL_MS, BATCH_MAX_ENTRIES, INDEX_FILE};

/// 落盘用的索引快照（`version` 必须是 [`super::INDEX_VERSION`]）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct CacheIndex {
    pub(super) version: u32,
    #[serde(default)]
    pub(super) entries: BTreeMap<String, CacheRecord>,
}

impl Default for CacheIndex {
    fn default() -> Self {
        Self {
            version: super::INDEX_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

/// 索引 + 批量落盘状态：同一把锁保护，免得「取快照」与「清脏计数」被别的插入插队。
#[derive(Debug)]
pub(super) struct IndexState {
    pub(super) index: CacheIndex,
    /// 每次变更 +1；`generation - persisted_generation` = 待落盘的变更数。
    generation: u64,
    /// 最后一次**成功**落盘时快照到的 generation。
    persisted_generation: u64,
    /// 最后一次成功落盘的时钟（0 = 本进程还没写过）。
    last_persist_ms: u64,
    /// 实际落盘次数（诊断与「合并真的发生了」的判据）。
    writes: u64,
}

impl IndexState {
    pub(super) fn loaded(index: CacheIndex) -> Self {
        Self {
            index,
            generation: 0,
            persisted_generation: 0,
            last_persist_ms: 0,
            writes: 0,
        }
    }

    /// 尚未落盘的变更数。
    pub(super) fn pending(&self) -> u64 {
        self.generation.saturating_sub(self.persisted_generation)
    }

    /// 索引被改了一条：记一次待落盘。
    pub(super) fn touch(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}

impl ContentCache {
    /// 打开（或初始化）缓存根目录；索引损坏时从空表重建（缓存随时可丢，不阻断启动）。
    ///
    /// **版本不认 = 整份丢弃**（DL-01 的存量面）：旧索引里的记录是旧 `register` 无条件写的，
    /// 「记录存在」不代表「内容核过摘要」，而命中路径不会再走 `insert` 去核——留着它就是一个
    /// 永不自愈的静默损坏源。丢弃后第一次落盘会把索引重写成当前 [`super::INDEX_VERSION`]。
    #[must_use]
    pub fn open(root: impl Into<std::path::PathBuf>) -> Self {
        let root = root.into();
        let index_path = root.join(INDEX_FILE);
        let index = std::fs::read(&index_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<CacheIndex>(&bytes).ok())
            .filter(|index| index.version == super::INDEX_VERSION)
            .unwrap_or_default();
        Self {
            root,
            state: std::sync::Mutex::new(IndexState::loaded(index)),
            persist_gate: std::sync::Mutex::new(()),
        }
    }

    /// 索引实际落盘次数（诊断 / 用例用，进程内累计）。
    #[must_use]
    pub fn index_writes(&self) -> u64 {
        self.lock().writes
    }

    /// 无条件原子持久化索引（`cache/index.json`）：显式口子，语义与旧版一致。
    ///
    /// # Errors
    ///
    /// 序列化或写盘失败。失败不清待落盘计数，下一次还会重试。
    pub fn persist(&self) -> io::Result<()> {
        self.persist_at(now_ms())
    }

    /// 有待落盘变更就写一次（显式补齐用）。
    ///
    /// 宿主退出路径**没有**接它：生产共享缓存的 `Arc` 挂在 `shared.rs` 的静态登记处，
    /// 静态不跑 [`Drop`]，所以正常退出也会丢最后一窗（见模块头）。
    ///
    /// # Errors
    ///
    /// 写盘失败。
    pub fn flush(&self) -> io::Result<()> {
        if self.lock().pending() == 0 {
            return Ok(());
        }
        self.persist_at(now_ms())
    }

    /// 批量落盘判据：待落盘数达到 [`BATCH_MAX_ENTRIES`]，或距上次落盘超过
    /// [`BATCH_INTERVAL_MS`] 时写一次；否则返回 `Ok(false)`。
    ///
    /// 调用点放在每个条目落地之后（下载收尾），所以「多久写一次」既有条数上界也有时间上界，
    /// 空闲时不产生写。被杀时最多丢最后一次合并范围（见模块文档）。
    ///
    /// # Errors
    ///
    /// 写盘失败（待落盘计数保留，下次重试）。
    pub fn flush_if_due(&self, now_ms: u64) -> io::Result<bool> {
        let due = {
            let state = self.lock();
            let pending = state.pending();
            pending > 0
                && (pending >= BATCH_MAX_ENTRIES
                    || now_ms.saturating_sub(state.last_persist_ms) >= BATCH_INTERVAL_MS)
        };
        if due {
            self.persist_at(now_ms).map(|()| true)
        } else {
            Ok(false)
        }
    }

    fn persist_at(&self, now_ms: u64) -> io::Result<()> {
        let _gate = self
            .persist_gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (json, generation) = {
            let state = self.lock();
            let json = serde_json::to_vec_pretty(&state.index).map_err(io::Error::other)?;
            (json, state.generation)
        };
        write_atomic(&self.root.join(INDEX_FILE), &json)?;
        let mut state = self.lock();
        state.writes = state.writes.saturating_add(1);
        if generation > state.persisted_generation {
            state.persisted_generation = generation;
        }
        state.last_persist_ms = now_ms;
        Ok(())
    }
}

impl Drop for ContentCache {
    fn drop(&mut self) {
        // 尽力而为：这一份缓存真的被析构时补齐最后一窗（直接构造的短命缓存 / 用例）。
        // 生产共享缓存的 `Arc` 挂在 `shared.rs` 的静态登记处、静态不跑析构 ⇒ 正常退出同样
        // 丢最后一窗（见模块头）；被强杀时这条也不会跑。根目录已不在（用例收尾删了临时目录）
        // 就不再凭空重建一个，免得给下次留下无主索引。
        if self.root.is_dir() {
            let _ = self.flush();
        }
    }
}
