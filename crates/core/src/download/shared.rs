//! 进程级共享引擎：**一个数据根一个 `DownloadEngine`**，跨请求复用。
//!
//! # 为什么要有这一层（M165）
//!
//! 在此之前，宿主侧每处理一次「请求」（一次检索 / 一次详情 / 一次装文件 / 一次拉清单）都会
//! 现建一个引擎（`DownloadEngine::new`）。建的时候什么都会重新来一遍，于是下面这些**跨请求
//! 本该积累的状态每次都清零**：
//!
//! | 引擎里的东西 | 每建一次就丢什么 |
//! |--------------|------------------|
//! | `reqwest::Client`（`http::build_client`） | 整条连接池：每个请求重新 TCP + TLS 握手 |
//! | `Semaphore`（`max_concurrency`） | 限流变成「每请求 64」，N 个并发请求 = 64×N 条在飞 |
//! | `HealthRegistry`（`open_in`） | 从盘上重读 `health.json`；`last_save_ms` 被重置成「现在」⇒ 收尾那次 `flush()` 落在 5s 节流窗口里直接返回，**这个短命引擎记下的失败数一并丢掉**（只有「进/出冷却」会立刻落盘） |
//! | `ContentCache`（`open`） | 从盘上重读并解析整份 `index.json`；`persist()` 用**本请求这一份内存索引**覆写全文件 ⇒ 两个并发请求各自覆写，后写的把先写的登记条目冲掉 |
//! | `MirrorTable::builtin()` | 重新解析一遍内置 `mirrors.json` |
//! | 地区档案 + `Jitter` | 重读 `region.json`；抖动序列重新播种 |
//!
//! 失败分类、镜像回退、`Retry-After` 语义一概不动——复用只改「谁来建、建几次」，不改
//! [`DownloadEngine`] 内部的任何判定。
//!
//! # 边界（谁持有 / 活多久 / 并发多少）
//!
//! * **谁持有**：本模块的进程级登记处（`OnceLock<Mutex<…>>`），键是**数据根的缓存目录**
//!   （`<launcher_home>/cache`）。同一数据根的多次请求拿到同一个 `Arc<DownloadEngine>`；
//!   不同数据根各有一份，缓存/健康度不会串味（有测试钉住这一条）。
//! * **活多久**：跟随进程。登记处**不做淘汰**——淘汰会让后续请求建出第二个引擎，同一个根上
//!   同时存在两条连接池，等于把要修的问题换个地方复现。要让地区判定等「一次性派生值」重算，
//!   用 [`forget`] 显式失效（设置页「重新检测地区」就这么做）。
//! * **`forget` 到什么范围**：只让登记处不再持有那一份。**已经拿到 `Arc` 的人继续用旧的**：
//!   短命请求自然结束（它们的窗口只有一次下载），但**长命持有者必须自己重建**——presenter 的
//!   自更新子系统（`host::update::Factory`）从 `CoreHost::build` 起就把引擎存在字段里，
//!   只 forget 的话它会一直用旧实例（含旧地区档案）直到进程结束。所以「重新检测地区」那条
//!   设置动作除了 [`forget`] 还调 `CoreHost::refresh_update_factory()` 把新引擎接过去
//!   （M165 复审 P2-1：这是本模块文档原先说漏的一半）。
//! * **并发多少**（M193）：容量来自设置 `download.concurrency`（出厂 16、硬上限 64，见 [`set_tuning`]），
//!   而且是**进程级**上限——多请求并发时分摊这批许可，不是「每请求 8」。
//! * **镜像切换 / 失效**：一律走引擎原有的候选规划 + 健康度冷却 + 本次会话的不可达封禁
//!   （`download::failover`，M598：连不上的源直接剔出候选，不再每个文件撞一次），本模块不参与判定；
//!   唯一可见的差别是健康度记忆现在真的跨请求累积（这本就是它存在的理由）。
//!
//! # 与 [`super::blocking::block_on`] 的绑定关系
//!
//! `reqwest` 的连接池绑在**驱动连接的运行时**上：引擎复用了而每次 `block_on` 都新起一个运行时，
//! 池里的空闲连接就属于已销毁的运行时，复用会退化成「拿到的都是死连接」。所以引擎复用必须配
//! 运行时常驻（`blocking` 那一头一并改成进程内唯一运行时）。两者是同一件事的两半。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use super::cache::{now_ms, ContentCache};
use super::config::{publish, wanted, DownloadTuning, EngineConfig};
use super::engine::DownloadEngine;
use super::health::HealthRegistry;
use super::mirrors::MirrorTable;
use super::region::{decide_from, load_cached, store_cached};
use super::region_system::detect_signals;

mod tuned;
pub use tuned::{engine_with_tuning, engine_with_tuning_and_region_cache};

/// 引擎构造时**地区档案**写不写回 `region.json`。
///
/// 只读命令（`ull update check` / `ull java vendors`）不取数据根锁，因此也不能写数据根；
/// 它们用 [`RegionCache::ReadOnly`]：缓存照读（有就用），**miss 只探测、不落盘**。参数显式
/// 传给构造函数，不藏在环境变量或全局开关里——调用点一眼能看出这次会不会写盘。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCache {
    /// 正常路径：miss 时探测并 `store_cached`（与 M294 之前一致）。
    Store,
    /// 只读路径：miss 时探测但**不写** `region.json`。
    ReadOnly,
}

/// 登记处里的一格：**`epoch` 活得比引擎长**——[`forget`] 只清 `engine`、保留并递增 `epoch`。
#[derive(Default)]
struct Slot {
    /// 这一格被显式改动过几次（[`forget`] / [`set_tuning`] 各 +1）。在飞的构造拿它对账，见 [`engine_for`]。
    epoch: u64,
    /// 当前登记的那一份。`None` = 已被 [`forget`] / [`set_tuning`] 清掉，但 `epoch` 还留着。
    engine: Option<Arc<DownloadEngine>>,
}

/// 登记处（缓存根 → 引擎）：**返回的是已经加好锁的句柄**，调用方拿到的临界区就是它活着的表达式那一段。
fn registry_lock() -> MutexGuard<'static, HashMap<PathBuf, Slot>> {
    static ENGINES: OnceLock<Mutex<HashMap<PathBuf, Slot>>> = OnceLock::new();
    ENGINES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 「这个根建过几次引擎」的账本（守卫/诊断用，**不**随 [`forget`] 清零）。
///
/// 与 [`registry_lock`] **分两把锁**：记账在 `DownloadEngine::new` 里（见 [`record_build`]），构造在登记处锁**外**（M553）。
fn ledger() -> &'static Mutex<HashMap<PathBuf, usize>> {
    static BUILDS: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
    BUILDS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 缓存根的键：去掉尾部分隔符（`D:/x/cache` 与 `D:/x/cache/` 视作同一根）。
fn key_of(cache_root: &Path) -> PathBuf {
    let text = cache_root.to_string_lossy();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        cache_root.to_path_buf()
    } else {
        PathBuf::from(trimmed)
    }
}

/// 同一根上最多连续构造几次就**放弃登记**（见 [`engine_for`] 的「重试上界与收敛」）。
const MAX_BUILD_ATTEMPTS: usize = 3;

/// 取该数据根上的共享引擎（第一次调用时构造，之后一律复用）。
///
/// **形状：锁内查 / 锁外 build / 锁内复核后再落位**（M553）。构造只做本地 I/O、**不联网**；M719 本机
/// 复测冷启 `engine_for` 中位 **0.47 ms**（debug test profile）/ **0.23 ms**（release test profile，
/// 预置 `region.json`），历史注释里的 1.9–10.2 s 未复现。慢盘 / 并发争用下构造仍会变慢，持锁构造仍不划算。
///
/// # 竞态窗口，与它换来的两个后果（r1 复审 P2-1）
///
/// 窗口在两次加锁之间：同一 key 的 N 个调用方可能同时发现「还没有」，各自 `build` 一份。这份**多建是
/// 可接受的**（窗口只在首次构造出现；多余那份只读盘、唯一的写 `region.json` 内容相同；换来排队上限
/// 从「别人的构造时间」降到「一次哈希查找」）。
///
/// **不可接受的是另一种交错**：A 在锁外构造时读到的是**旧**调优 / 旧地区，而这 1–10 s 里 B 调了
/// [`set_tuning`]（或 [`forget`]）——那一刻登记处还是空的，B 的清理什么都没删到，A 随后把**带旧参数的
/// 引擎**插进来并活到进程结束。后果是「改了设置要重启才生效」，以及 `forget` 之后重新检测地区被静默
/// 覆盖。守卫就是上面那个 `epoch`：第一次进锁时记下该格的 `epoch`，构造完**在同一把锁里**复核；不等
/// 就说明这期间有人显式改过这一格 ⇒ **这一份丢弃、不插**，回循环顶部重来。
///
/// # 重试上界与收敛
///
/// 最多 `MAX_BUILD_ATTEMPTS` 次。一次显式变更只让**在飞的那一次**白建一次；连续变更（设置页拖着
/// 滑块走）用满上界后**返回手上这一份但不登记**——调用方照常工作，登记处保持干净，下一个调用方按
/// 最新调优重建。宁可多建，也不把可能过期的引擎钉进登记处（那正是本条要修的）。
#[must_use]
pub fn engine_for(cache_root: impl AsRef<Path>) -> Arc<DownloadEngine> {
    let key = key_of(cache_root.as_ref());
    #[cfg(test)]
    test_hooks::wait_before_lookup(&key);
    let mut attempts = 0;
    loop {
        let engines = registry_lock();
        if let Some(engine) = engines.get(&key).and_then(|slot| slot.engine.clone()) {
            return engine;
        }
        let epoch = engines.get(&key).map_or(0, |slot| slot.epoch);
        drop(engines); // ← 锁外构造：临界区到此为止
        let engine = Arc::new(build(&key));
        let mut engines = registry_lock(); // ← 再锁内：复核 epoch 与落位必须在同一次临界区里
        if engines.get(&key).map_or(0, |slot| slot.epoch) == epoch {
            let slot = engines.entry(key.clone()).or_default();
            return Arc::clone(slot.engine.get_or_insert(engine));
        }
        drop(engines);
        attempts += 1;
        if attempts >= MAX_BUILD_ATTEMPTS {
            return engine; // 连续变更超出上界：不登记（见上「重试上界与收敛」）
        }
    }
}

/// 让该数据根的共享引擎失效（下次 [`engine_for`] 重新构造）。
///
/// **只让登记处不再持有那一份**：已经拿到 `Arc` 的人继续用旧的。短命请求自然结束；长命持有者
/// （presenter 的自更新 `Factory`）必须自己重建——「重新检测地区」那条设置动作就补调了
/// `CoreHost::refresh_update_factory()`。返回是否真淘汰了一份。
///
/// 顺带把该格的 `epoch` 递增：**在飞的构造会看到它对不上账而丢弃自己那一份**，否则刚删掉
/// `region.json` 的这次「重新检测地区」会被它插回来的旧地区引擎静默覆盖（r1 复审 P2-1）。
pub fn forget(cache_root: impl AsRef<Path>) -> bool {
    let mut engines = registry_lock();
    let slot = engines.entry(key_of(cache_root.as_ref())).or_default();
    slot.epoch += 1;
    slot.engine.take().is_some()
}

/// 记一笔「这个缓存根上又造了一个引擎」。
///
/// **唯一调用点是 [`DownloadEngine::new`]**（不是 [`engine_for`]）：记账卡在构造这个卡口上，
/// [`constructions`] 才是「进程里真实构造过几次」，与谁造的无关（M165 复审备注 2）。
pub(crate) fn record_build(cache_root: &Path) {
    *ledger()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(key_of(cache_root))
        .or_default() += 1;
}

/// 该数据根在本进程里**实际构造过几次引擎**（不论谁构造的）：复用成立时停在 `1`（`forget`
/// 之后每重建一次 +1）。只断言「结果一样」测不出复用——引擎建几次都能下同一个文件。
#[must_use]
pub fn constructions(cache_root: impl AsRef<Path>) -> usize {
    ledger()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&key_of(cache_root.as_ref()))
        .copied()
        .unwrap_or(0)
}

/// 真实构造（**共享引擎**这一处的宿主装配：presenter 主路径与 CLI 都走它，CLI 经 [`engine_with_tuning`]）。
/// 发布版 GUI 的 JDK 下载页另有一处装配（`app-iced` 的 `…/java/downloads/engine.rs`，要 `with_progress` 拿走引擎）；两处共用同一个源选择翻译层。
/// 装配参数从该数据根的 [`wanted`] 取，不用裸 `EngineConfig::default()`（M193）：并发 → `Semaphore`
/// 容量、尝试次数 → `attempts_for()` 上限、gh_proxy/地区/镜像偏好 → 地区档案（`expand()` 只认它）。
fn build(cache_root: &Path) -> DownloadEngine {
    build_with(cache_root, RegionCache::Store)
}

/// [`build`] 的显式缓存策略版本：只有 [`RegionCache::Store`] 会在 miss 时写 `region.json`。
///
/// 不登记进进程级登记处（`engine_for` 那一格）：登记处按缓存根共享一份引擎，一旦把
/// 「本次不写盘」的变体插进去，下一次写命令会复用它（或反过来）。只读变体是一次性的。
pub(super) fn build_with(cache_root: &Path, region_cache: RegionCache) -> DownloadEngine {
    let now = now_ms();
    let tune = wanted(cache_root);
    #[cfg(test)]
    test_hooks::pause_after_tuning_read(cache_root);
    let region_path = cache_root.join("region.json");
    let region = load_cached(&region_path, now).unwrap_or_else(|| {
        let profile = decide_from(&detect_signals(), now);
        if region_cache == RegionCache::Store {
            let _ = store_cached(&region_path, &profile);
        }
        profile
    });
    DownloadEngine::new(
        tune.apply_to(EngineConfig::default()),
        Arc::new(MirrorTable::builtin()),
        Arc::new(tune.apply_source_selection(region)),
        Arc::new(HealthRegistry::open_in(cache_root, now)),
        // 这一份登记在静态登记处 ⇒ 进程退出时不走 `ContentCache::drop` 的收尾；宿主也没有
        // 退出钩子调 `flush()`。所以正常退出同样丢索引最后一窗（≤ `BATCH_MAX_ENTRIES` +
        // 并发在飞数，默认 16 路约 80 条），下次重算即可，见 `cache/index.rs` 模块头。
        Arc::new(ContentCache::open(cache_root)),
    )
}

/// 换该数据根的下载调优（宿主取引擎前 / 设置变更时调用），返回**是否真的变了**。变了就清掉该根的
/// 登记项，下次 [`engine_for`] 按新参数重建——否则「改了设置要重启才生效」。已拿到 `Arc` 的长命
/// 持有者继续用旧的（与 [`forget`] 同一条边界）；自更新 `Factory` 由 dispatch 侧换引擎。
/// **锁序**：`publish` 的锁先释放再拿登记处的锁；`build` 里那次 `wanted` 也不在登记处锁内（M553）。
pub fn set_tuning(cache_root: impl AsRef<Path>, next: DownloadTuning) -> bool {
    let key = key_of(cache_root.as_ref());
    if !publish(&key, next) {
        return false;
    }
    let mut engines = registry_lock();
    let slot = engines.entry(key).or_default();
    slot.epoch += 1; // 在飞的构造看到它就丢弃自己那份（r1 复审 P2-1）
    slot.engine = None;
    true
}

/// 测试注入点（M553 r1）：两处**确定性**停顿，只在测试构建里存在。
///
/// 为什么需要它：这一轮修的两件事（构造期间的登记处竞态、总预算的时钟起点）都是**时序**问题。M551
/// 已经证明「起 burner 多跑几发」这种撞法读数不稳（`--exact` 单测跑还假绿），所以改成在这里注入受控
/// 停顿：装闸 ⇒ 交错**必然**发生；不装 ⇒ 生产路径一行不差（整个模块在非测试构建里不存在，零开销）。
/// 两处都按缓存根精确匹配、都是**一次性**的，免得并发跑的别的用例误吃这次停顿。
#[cfg(test)]
pub(crate) mod test_hooks {
    use std::path::{Path, PathBuf};
    use std::sync::{Condvar, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// 下一次 [`super::engine_for`] 进门后先睡这么久（按根匹配，一次性）。
    static ENGINE_DELAY: Mutex<Option<(PathBuf, Duration)>> = Mutex::new(None);
    /// 下一次 [`super::build`] 读完调优后卡住：(按根匹配的键, 已进闸, 已放行)。
    static BUILD_GATE: Mutex<Option<(PathBuf, bool, bool)>> = Mutex::new(None);
    static GATE: Condvar = Condvar::new();

    fn lock<T>(slot: &'static Mutex<T>) -> MutexGuard<'static, T> {
        slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 给 `cache_root` 的下一次 [`super::engine_for`] 装一段延迟（总预算时钟的守卫用它）。
    pub(crate) fn delay_engine_for(cache_root: &Path, delay: Duration) {
        *lock(&ENGINE_DELAY) = Some((super::key_of(cache_root), delay));
    }

    /// [`super::engine_for`] 进门时调用：这一根装了延迟就睡掉它（一次性）。
    pub(super) fn wait_before_lookup(key: &Path) {
        let mut slot = lock(&ENGINE_DELAY);
        let armed = matches!(slot.as_ref(), Some((armed, _)) if armed == key);
        let delay = if armed {
            slot.take().map(|(_, delay)| delay)
        } else {
            None
        };
        drop(slot);
        if let Some(delay) = delay {
            std::thread::sleep(delay);
        }
    }

    /// 让 `cache_root` 的下一次 [`super::build`] 在读完调优后停在闸上，等 [`release_build_gate`]。
    pub(crate) fn arm_build_gate(cache_root: &Path) {
        *lock(&BUILD_GATE) = Some((super::key_of(cache_root), false, false));
    }

    /// [`super::build`] 读完调优后调用：这一根装了闸就停住（一次性）。
    pub(super) fn pause_after_tuning_read(cache_root: &Path) {
        let mut slot = lock(&BUILD_GATE);
        let armed = matches!(slot.as_ref(), Some((armed, _, _)) if armed == cache_root);
        if !armed {
            return;
        }
        if let Some((_, entered, _)) = slot.as_mut() {
            *entered = true;
        }
        GATE.notify_all();
        while !matches!(slot.as_ref(), Some((_, _, true))) {
            slot = GATE
                .wait(slot)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *slot = None;
    }

    /// 等 `build` 真的卡在闸上（超时返回 `false`，让用例报红而不是挂死）。
    pub(crate) fn wait_until_build_paused(timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if matches!(lock(&BUILD_GATE).as_ref(), Some((_, true, _))) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// 放行闸上那次构造，并摘掉闸（后续构造不再停）。
    pub(crate) fn release_build_gate() {
        if let Some((_, _, released)) = lock(&BUILD_GATE).as_mut() {
            *released = true;
        }
        GATE.notify_all();
    }
}

#[cfg(test)]
#[path = "shared/tests.rs"]
mod tests;
