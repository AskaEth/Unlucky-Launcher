//! 截图的**后台解码 + 进程级 memo**（M251 · SAVESHOTS，落地 D54 第 3/4/5/6 条）。
//!
//! ## 为什么解码在后台线程
//!
//! 一屏 60 张 PNG 解码是几百毫秒量级的工作。D54 明写「**不许**在渲染回调里解码」：把这段放进
//! `iced` 的 `view()` 会直接把帧率打穿。所以解码发生在 [`super::spawn_list`] 那条后台线程里
//! （`job::spawn`，与 `host/saves.rs` 同一模式），UI 那一侧只收一份**带像素的快照**。
//!
//! ## 缓存键为什么必须是三段
//!
//! `(路径, mtime, 大小)`——**只按路径**是错的，而且是那种「测试不会红」的错：
//!
//! | 场景 | 只按路径的后果 |
//! |---|---|
//! | 游戏又存了一张同名截图（覆盖） | 永远显示上一张的缩略图 |
//! | 用户拿同名文件替换（修图后放回） | 同上，且没有任何日志 |
//!
//! 带上 mtime 与大小之后，覆盖 ⇒ 键变了 ⇒ 重解。这条由
//! `tests::a_changed_file_is_decoded_again` 钉住（把 mtime 从键里去掉，它必红）。
//!
//! ## 为什么是**进程级** memo 而不是状态字段
//!
//! 解码发生在 `spawn_list` 起的线程里，而那条线程拿到的东西只有 `HostEnv` + `tx`（见
//! `host/saves.rs`）。把缓存挂到 `CoreHost` 上要改 `host/mod.rs`（贴着 400 行）与
//! `host/dispatch.rs`（M251 的 scope 外），换来的语义与这里**完全一样**：键是全路径，多实例
//! 共享一份不会串味；它也不是业务状态，只是一份「同样的键不再重解」的记忆。
//!
//! ## 生产路径的守门用例（M502）
//!
//! [`attach_with`] 的缓存是参数，所以「加锁 + 交表」这一步在**被测函数之外**（就在 [`attach`] 里）。
//! 为了不让它掉成无覆盖的死角，`tests::the_production_attach_uses_the_process_cache` 走的是真
//! 产品路径：调 [`attach`] 一次（真 PNG 夹具），断言**进程级表里真有那个键**；再把源文件删掉、
//! 走第二拍，断言缩略图仍然出来（命中才可能 —— 没命中的话真解码器撞 IO 错）。
//! 把 [`attach`] 改成传一份局部 `Cache::new()`，两条断言都会红。
//!
//! 这条用例**不需要独占**进程级表：它只查自己那个唯一键（临时目录带进程 id + 序号），既不清表
//! 也不断言表的长度，所以能与别的用例并行。前提只有一条：**没有别的用例往进程级表里灌超过**
//! [`MAX_CACHE_ENTRIES`] **条**（灌满了才会触发 [`prune`]，把不属于本拍的键淘汰掉）。
//!
//! ## 两条硬上限（D54 第 5 条）
//!
//! | 上限 | 值 | 为什么 |
//! |---|---|---|
//! | 单张字节数 | [`MAX_SOURCE_BYTES`] = 8 MiB | 一张 200MB 的 PNG 解码要几 GB 内存；**解码前**查大小，超了就不进解码器，并留一条可见原因 |
//! | 每次刷新张数 | [`MAX_PER_REFRESH`] = 60 | 按 mtime 倒序只解前 60 张（最近玩的那几屏最有用），其余给「未生成预览」占位 |
//!
//! 上限是**逐条可见**的：跳过的那张在快照里带 [`ScreenshotPreview::Failed`] 或
//! [`ScreenshotPreview::NotGenerated`]，不是静默少一张（D54 第 6 条）。
//!
//! ## 缓存不会无限长
//!
//! 键里有 mtime，覆盖一次就多一个键。所以超过 [`MAX_CACHE_ENTRIES`] 时只保留**这一次刷新碰到
//! 的键**（换目录、删截图之后旧键一起掉）。代价是极端情况下重解一次，收益是常驻内存有界。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use unlucky_palette_extract::{thumbnail, ExtractError, THUMBNAIL_MAX_EDGE};

use crate::dto::{
    ScreenshotPreview, ScreenshotThumbFailure, ScreenshotThumbKind, ScreenshotView, ThumbnailView,
};

/// 单张截图的解码上限（字节）。超过就**不解码**（D54 第 5 条）。
pub const MAX_SOURCE_BYTES: u64 = 8 * 1024 * 1024;

/// 每次刷新最多解几张（按 mtime 倒序取前这么多）。
pub const MAX_PER_REFRESH: usize = 60;

/// 缓存的条目上限（超过就只留这一拍碰到的键）。
///
/// **算过内存**：一张缩略图最多 `160×160×4 = 102.4 KB`，120 条 ⇒ **上限 ≈ 12 MB**；
/// 一次刷新最多碰 60 张（≈6 MB），所以 120 = 「当前这一屏 + 上一屏」的余量。
/// 定这条上限的背景：缓存是**进程级静态**（见 [`cache`]），不随实例/数据根释放，
/// 所以要有一个能算出来的天花板，而不是「反正删了就少一张」。
pub const MAX_CACHE_ENTRIES: usize = 120;

/// 缓存键：**(完整路径, mtime 毫秒, 字节数)**。
///
/// 三段缺一不可，理由见模块文档的表格。`mtime` 是 `Option`：取不到时间的文件用 `None` 占位
/// （那种文件本来就没有「变了」的可靠判据，大小仍然兜住一部分）。
type Key = (String, Option<u64>, u64);

/// 缓存里存的是**结局**（成功或失败）。
///
/// 失败也缓存：一张坏 PNG 不该每次刷新都重解一遍（那是「滚动一次卡一次」的另一种来源）。
/// 键里带 mtime ⇒ 用户修好文件（mtime 变）之后自然会重解。
type Cache = HashMap<Key, Result<ThumbnailView, ScreenshotThumbFailure>>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 缓存键的成形：`(完整路径, mtime, 字节数)`。
///
/// 生产路径与守门用例共用这一份，于是用例手里的键与 [`attach_with`] 真正用的键不可能抄岔。
fn key_of(path: &Path, modified: Option<u64>, bytes: u64) -> Key {
    (path.display().to_string(), modified, bytes)
}

/// **进程级表**里有没有这个键（只有 [`tests::the_production_attach_uses_the_process_cache`] 用）。
///
/// 它读的是 [`cache`] 那张真表 —— 也就是 [`attach`] 唯一的写入对象。所以「把 `attach` 改成传
/// `Cache::new()`」这条变异会让它答 `false`：这正是本观察口存在的理由（M502）。
#[cfg(test)]
fn process_cache_contains(key: &Key) -> bool {
    let store = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    store.contains_key(key)
}

/// 给一批截图挂上预览（**在后台线程里调**，`super::view` 的唯一调用点）。
///
/// 这一层做两件事：锁全局表、把表交给 [`attach_with`]。M492 把表变成参数之后，这两步就落在
/// **被测函数之外**了 ⇒ 一旦有人在这儿改成传一份局部的 `Cache::new()`，9 条 `attach_with` 用例
/// 会全绿而生产缓存静默失效。所以它有自己的守门用例：
/// `tests::the_production_attach_uses_the_process_cache`（调的是本函数，不是 `attach_with`）。
pub(super) fn attach(dir: &Path, views: &mut [ScreenshotView]) {
    let mut store = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    attach_with(dir, views, &mut decode, &mut store);
}

/// [`attach`] 的可测内核：解码器与缓存都是参数。
///
/// 解码器是参数，于是用例能数「到底进了几次解码器」——这类断言正是 D54 要求的那条
/// 「**缓存命中不重复解码**」：数的是解码器的调用次数，不是「界面上看起来一样」。
///
/// 缓存是参数（M492 · 台账 §FLAKE-1），理由和 M251 把 [`prune`] 从共享状态解耦一样：进程级的
/// `static CACHE` 一旦被用例共享，一条用例的两拍之间就可能被**别的**用例清表/淘汰掉键 ⇒
/// 「缓存命中」这件事在并行下不可测。生产路径传的是全局表锁内的那份，用例各传自己的一份。
fn attach_with(
    dir: &Path,
    views: &mut [ScreenshotView],
    decode: &mut impl FnMut(&Path, u64) -> Result<ThumbnailView, ScreenshotThumbFailure>,
    store: &mut Cache,
) {
    if views.is_empty() {
        return;
    }
    // ① 排序：mtime 倒序（取不到的排最后），同刻按文件名倒序兜底（两次刷新之间不抖）。
    let mut order: Vec<usize> = (0..views.len()).collect();
    order.sort_by(|&left, &right| {
        views[right]
            .modified_ms
            .cmp(&views[left].modified_ms)
            .then_with(|| views[right].file.cmp(&views[left].file))
    });

    let mut touched: Vec<Key> = Vec::with_capacity(order.len().min(MAX_PER_REFRESH));
    for (rank, &index) in order.iter().enumerate() {
        // ② 超出这一拍的解码预算：占位，不碰盘、不进解码器。
        if rank >= MAX_PER_REFRESH {
            views[index].preview = ScreenshotPreview::NotGenerated;
            continue;
        }
        let (file, bytes, modified) = {
            let shot = &views[index];
            (shot.file.clone(), shot.bytes, shot.modified_ms)
        };
        // ③ 单张太大：**解码前**就拒，理由逐条可见。
        if bytes > MAX_SOURCE_BYTES {
            views[index].preview = ScreenshotPreview::Failed(ScreenshotThumbFailure {
                kind: ScreenshotThumbKind::TooLarge,
                detail: format!("{bytes} > {MAX_SOURCE_BYTES}"),
            });
            continue;
        }
        // ④ 缓存 → 解码 → 回填。
        let path = dir.join(&file);
        let key = key_of(&path, modified, bytes);
        let outcome = match store.get(&key) {
            Some(cached) => cached.clone(),
            None => {
                let computed = decode(&path, bytes);
                store.insert(key.clone(), computed.clone());
                computed
            }
        };
        touched.push(key);
        views[index].preview = match outcome {
            Ok(view) => ScreenshotPreview::Ready(view),
            Err(failure) => ScreenshotPreview::Failed(failure),
        };
    }
    // ⑤ 有界：只留这一拍碰到的键（旧的一律掉）。
    prune(store, &touched);
}

/// 淘汰策略：超过 [`MAX_CACHE_ENTRIES`] 时只留这一拍碰到的键。
///
/// 单独成函数是为了**能在本地 `Cache` 上测**（M251）：策略与「共享状态」解耦之后，两条判据各自
/// 确定。M492 又把缓存本身也变成 [`attach_with`] 的参数，于是这条 `retain` 再也不可能把**别的**
/// 用例的键淘汰掉——这正是台账 §FLAKE-1 的第二条诱因（第一条是别的用例清表）。
fn prune(store: &mut Cache, touched: &[Key]) {
    if store.len() > MAX_CACHE_ENTRIES {
        store.retain(|key, _| touched.contains(key));
    }
}

/// 真解码（唯一碰 `image` 的地方；错都在 `palette-extract` 里分好类了）。
fn decode(path: &Path, _bytes: u64) -> Result<ThumbnailView, ScreenshotThumbFailure> {
    match thumbnail(path, THUMBNAIL_MAX_EDGE) {
        Ok(image) => Ok(ThumbnailView {
            width: image.width(),
            height: image.height(),
            pixels: image.pixels().to_vec(),
        }),
        Err(error) => Err(failure(&error)),
    }
}

/// `palette-extract` 的错误 → 预览失败的大类 + 原文（不翻译，翻译在 app 层）。
fn failure(error: &ExtractError) -> ScreenshotThumbFailure {
    let kind = match error {
        ExtractError::Io(_) => ScreenshotThumbKind::Unreadable,
        // 取色失败那条支在本路径上不可能出现（`thumbnail` 不做量化），但穷尽 match 比
        // 通配兜底诚实：真出现了也算「解不出来」，不会被当成读到了。
        ExtractError::Decode(_) | ExtractError::Palette(_) => ScreenshotThumbKind::Decode,
    };
    ScreenshotThumbFailure {
        kind,
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests;
