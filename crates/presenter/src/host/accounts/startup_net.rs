//! M653：启动联网三段的发起闸与回执（**首帧之后**才发车）。
//!
//! ## 为什么落在这里
//!
//! 文件内容与账户无关，但 M653 的 scope 只开了 `host/accounts/**`（除 `host/mod.rs` /
//! `versions.rs` / `update_state.rs`）；放这里是为了不越界，模块路径仍是 `host::startup_net`。
//!
//! ## 三段与它们的时点
//!
//! | 段 | 构造期（`CoreHost::build`） | `RefreshAll`（`on_boot`） | 首个 `tick`（首帧之后） |
//! |---|---|---|---|
//! | 版本清单（12h 缓存） | 不碰 | 只记账 | `versions::spawn_startup`（缓存命中时零 HTTP） |
//! | 自更新静默检查 | 只读开关 | 只记账（`should_check_on_start` 门控） | `start_update_check(false)` |
//! | authlib 皮肤 | 不碰 | 账户快照照发，皮肤只记账 | `request_skins`（装饰性，失败静默） |
//!
//! M697 起三段各有独立开关：版本清单看 `download.prefetch_versions`（关 ⇒ 本表这一格整段不发，
//! 用户进版本管理页时由 app 补 `ListVersions`）、自更新看 `update.auto_check`、皮肤看
//! `account.skin_fetch`（`request_skins` 自己判，关时连计数都不记）。
//!
//! 构造期今天已经零网络（M648 删掉了 `build → refresh_all`）；本模块把「boot 那一拍同步
//! dispatch 的 RefreshAll」里的三条发起也挪到 `tick`。判据：`RefreshAll` 返回时计数端口
//! 全是 0，首个 `tick` 之后各 1（`crates/presenter/src/host/tests/startup_net.rs`）。
//!
//! ## 取证：构造期还剩哪些盘读写（网络 = 0）
//!
//! | 入口（file:line） | 做什么 | 判定 / 可核判据 |
//! |---|---|---|
//! | `host/mod.rs:198` `game::ensure_root` → `host/game.rs:361` | 建 `.ULL` 与游戏根目录 | **必需**：首帧实例扫描与后续写盘都落在这两个根下 |
//! | `host/mod.rs:201` `logs::note_location` → `host/logs/location.rs:97` | 读旧日志目录、写 `session-log-location.json` | **可后置**：只有诊断/支持包读它，默认首屏不画；本单不动（scope 是三条网络） |
//! | `host/mod.rs:204` `update_state::Runtime::for_env` → `update_state.rs:48` | 读 `launcher.json`、迁旧 `cache/update/prefs.json` | **必需**：首帧设置页/提示条要 `UpdateView`（当前版本 + 开关）；迁移一次性且幂等 |
//! | `host/mod.rs:239` `addon::log_curseforge_state` → `host/addon.rs:88` | 读设置里的 CF key，打一行日志 | **可后置**：只影响日志；不读则 CF 页仍可用（key 没配就是不可用） |
//! | `app/state/construct.rs:95/108` `bridge.load*` | 读 `launcher.json`（主题 / 外观 / 语言） | **必需**：首帧主题与外观直接读它；不读会先闪一次出厂配色 |
//! | `app/state/construct.rs:127` `LangState::boot` | 读 `ui.language` + 系统 locale | **必需**：首帧文案语言 |
//! | `app/state/construct/fields.rs:25/33/93` | 读导航折叠 / 动效 / 四个 UI 档位键 | **必需**：首帧版面与列表视图 |
//! | `app/state/construct/fields.rs:61/64/65` `hydrate_*` | 读 AI / 导入 / Java 设置；Java 还会**起一次后台扫盘**（`java -version`） | AI/导入**必需**（设置页首帧值）；Java 扫盘**可后置**（默认首屏不画 Java 页），但它不是网络、且 scope 不含 `update/settings`，不动 |
//! | `app/state/construct/fields.rs:69` `lang.log_cjk` | 系统字体探测（M641） | **必需且零网络**：只探测；下载在 `Message::Boot` 的 `font_step` |
//! | `app/state/construct.rs:65` `rollback::reconcile_before_boot` | 读/写 `cache/update/trial.json` | **必需**：崩循环与回滚判据（见调用点注释），不能挪到 boot 之后 |
//!
//! `RefreshAll` 里仍有同步盘读：账户库读两遍（`accounts/refresh.rs:13-18`，首帧导航轨头像位要它）、
//! `settings::groups`（三个小分组，设置页首帧输入）、实例扫描（后台）。M648 已判为「必需 / 成本小」。
//!
//! ## 失败只弹一条
//!
//! 版本清单与自更新检查的失败**聚合**成一条 Toast（带既有重试入口的指引：版本管理页「刷新」/
//! 设置 → 更新「立即检查」）。不走 `handle.rs` 的逐条失败 Toast：那条路径会给版本清单单独弹
//! 一条，离线启动就变成两条。**皮肤不计入**：它是头像，缺了界面仍然完整（见
//! `accounts/refresh.rs` 的 `request_skins`），且 `HostTask::Avatar` 把「没皮肤」与「网络失败」
//! 折成同一个 `None`，从 host 侧无法可靠区分——为装饰性数据扩 scope 不值得。
//!
//! M687：一句话按「哪一段失败」拆成三条稳定码（版本清单 / 自更新 / 两者），参数为空——中文的
//! `{names}` / `{hint}` 不再由 presenter 拼进 args（见 `dto::startup_net_reasons`）。
//!
//! ## 不承诺自动重试
//!
//! 失败后不自动重发；重试入口就是上面两条既有 UI。提示语只写这两条路。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::dto::{
    CoreEvent, STARTUP_NET_BOTH_CODE, STARTUP_NET_UPDATE_CODE, STARTUP_NET_VERSIONS_CODE,
};
use crate::toast::ToastKind;

use super::versions;
use super::CoreHost;

/// 计数端口：三段各被调用了几次（生产只记不读）。
///
/// 每台 `CoreHost` 一份（`Arc` 计数），于是 app-iced 的用例可以并行跑，不必像 M641 的
/// 进程级尺子那样换子进程。
#[derive(Clone, Debug, Default)]
pub struct StartupNetProbe {
    counters: Arc<[AtomicU64; 4]>,
}

impl StartupNetProbe {
    fn read(&self, slot: usize) -> u64 {
        self.counters[slot].load(Ordering::Relaxed)
    }

    /// 版本清单被发起过几次。
    pub fn version(&self) -> u64 {
        self.read(0)
    }

    /// 自更新检查被发起过几次。
    pub fn update(&self) -> u64 {
        self.read(1)
    }

    /// authlib 皮肤批次被发起过几次（一批 = 一次调用，不按账户计）。
    pub fn skin(&self) -> u64 {
        self.read(2)
    }

    /// 聚合失败 Toast 弹过几条。
    pub fn failure_toasts(&self) -> u64 {
        self.read(3)
    }

    fn note_failure_toast(&self) {
        self.counters[3].fetch_add(1, Ordering::Relaxed);
    }
}

/// 进程内的 `数据根 cache 路径 → 计数端口` 登记（M653 测试端口）。
///
/// 为什么不在 `versions::spawn_list` 上加参数：那个调用点在 `dispatch.rs`（scope 外），
/// 但**回归风险恰恰是有人把 `spawn_list` 搬回 `refresh_all`**——计数必须落在网络发起点，
/// 而不是新路径的 `begin_version`，否则搬回去也数不到。登记键用 `layout.cache()`：
/// 生产只有一个数据根；测试的临时根各自唯一，互不串。
type Counters = [AtomicU64; 4];
static REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Vec<Weak<Counters>>>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<PathBuf, Vec<Weak<Counters>>>> {
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 把一台 host 的计数端口登记进来（`CoreHost::build` 调）。
pub(super) fn register(env: &super::HostEnv, probe: &StartupNetProbe) {
    let mut reg = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // 顺手清掉已 drop 的 host（用例一个进程里会造很多临时根）。
    reg.retain(|_, probes| {
        probes.retain(|weak| weak.strong_count() > 0);
        !probes.is_empty()
    });
    reg.entry(env.layout.cache())
        .or_default()
        .push(Arc::downgrade(&probe.counters));
}

fn note(env: &super::HostEnv, slot: usize) {
    let key = env.layout.cache();
    let reg = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(probes) = reg.get(&key) {
        for weak in probes {
            if let Some(counters) = weak.upgrade() {
                counters[slot].fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// 版本清单发起了（`versions::spawn_list` / `spawn_startup` 调；缓存命中也算「动作发起」，
/// 零 HTTP 由 core 的 TTL 短路保证）。
pub(super) fn note_version(env: &super::HostEnv) {
    note(env, 0);
}

/// 自更新检查发起了（`spawn_update_check` 成功派发后调）。
pub(super) fn note_update(env: &super::HostEnv) {
    note(env, 1);
}

/// 皮肤批次发起了（`request_skins` 没被延迟时调；没有 authlib 账户也算一次调用）。
pub(super) fn note_skin(env: &super::HostEnv) {
    note(env, 2);
}

/// 启动段要不要预取版本清单（`download.prefetch_versions`，出厂 `true`）。
///
/// 读的是设置文件里的显式值 / schema 默认值；手改坏值回落 `true`（与 M292 的读法一致：
/// 读侧只兜底、不报错）。
fn prefetch_versions(env: &super::HostEnv) -> bool {
    env.store()
        .doc()
        .effective_bool(unlucky_core::download::config::KEY_PREFETCH_VERSIONS)
        .unwrap_or(true)
}

/// 一轮启动联网的账（`CoreHost` 的字段）。
#[derive(Default)]
pub(super) struct StartupNet {
    probe: StartupNetProbe,
    /// 本轮代次（复用 `logs::refresh` 的代次；旧轮回执整份丢）。
    epoch: u64,
    /// `RefreshAll` 已记账、还没在 `tick` 里发车。
    armed: bool,
    /// 本轮的静默更新检查已记账（只在 `should_check_on_start` 为真时置位）。
    update_armed: bool,
    /// 账户段刷新时跳过皮肤抓取（等 `tick` 之后与本批一起发）。
    skins_armed: bool,
    /// 版本清单在飞的那一轮（`None` = 不在飞）。
    version_pending: Option<u64>,
    /// 自更新检查在飞。
    update_pending: bool,
    /// 本批版本清单失败了。
    version_failed: bool,
    /// 本批自更新检查失败了。
    update_failed: bool,
    /// 本批已经弹过提示（同一批只弹一条）。
    reported: bool,
    /// 后台线程的窄槽回执（`versions::spawn_startup` 写入）。
    versions: Arc<Mutex<Vec<versions::StartupReply>>>,
}

impl StartupNet {
    /// 记一轮启动联网（`RefreshAll` 里调；**不发车**）。
    pub(super) fn arm(&mut self, epoch: u64) {
        self.epoch = epoch;
        self.armed = true;
        self.skins_armed = true;
        self.version_failed = false;
        self.update_failed = false;
        self.reported = false;
    }

    /// 记一次「本轮要静默查更新」（调用点仍是 `should_check_on_start` 门控）。
    pub(super) fn arm_update(&mut self) {
        self.update_armed = true;
    }

    /// 账户段是否应跳过皮肤抓取（`accounts/refresh.rs::request_skins` 读）。
    pub(super) fn skins_deferred(&self) -> bool {
        self.skins_armed
    }

    /// 这一轮「已记账、还没在 `tick` 发车」（M697 r1：预取即时补拉要避开这一拍，否则会发两次）。
    pub(super) fn armed(&self) -> bool {
        self.armed
    }

    /// 计数端口的一份句柄。
    pub(super) fn probe(&self) -> StartupNetProbe {
        self.probe.clone()
    }

    fn take_skins(&mut self) -> bool {
        std::mem::take(&mut self.skins_armed)
    }

    fn take_update(&mut self) -> bool {
        std::mem::take(&mut self.update_armed)
    }

    fn begin_version(&mut self, epoch: u64) {
        self.version_pending = Some(epoch);
    }

    fn take_replies(&mut self) -> Vec<versions::StartupReply> {
        let mut slot = self
            .versions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::take(&mut *slot)
    }

    fn settled(&self) -> bool {
        self.version_pending.is_none() && !self.update_pending
    }
}

impl CoreHost {
    /// 首帧之后的启动联网泵（`tick` 每拍调；没记账时是一次空转）。
    ///
    /// 顺序是「先发车、再认领」：后台线程若极快（缓存命中 / 本地失败），同一拍就能把回执
    /// 落进事件队列，界面不必多等一拍。
    pub(super) fn pump_startup_net(&mut self) {
        if std::mem::take(&mut self.startup_net.armed) {
            self.start_startup_net();
        }
        self.settle_startup_net();
    }

    /// 三段发车（只在 `RefreshAll` 之后的第一个 `tick` 里跑）。
    fn start_startup_net(&mut self) {
        let epoch = self.startup_net.epoch;
        // M697：`download.prefetch_versions=false` ⇒ 启动段不拉清单（用户第一次进版本管理页时
        // app 派既有的 `ListVersions`）。**不能只跳过 spawn**：`begin_version` 一旦置位而没有回执，
        // `version_pending` 永远挂着，本批的失败聚合就再也不会 `settled`。
        if prefetch_versions(&self.env) {
            self.startup_net.begin_version(epoch);
            versions::spawn_startup(
                self.env.clone(),
                epoch,
                Arc::clone(&self.startup_net.versions),
            );
        }
        if self.startup_net.take_skins() {
            self.request_skins();
        }
        // 开关语义不变：仍是 `should_check_on_start`（`update.auto_check` 默认 true），
        // 只是时点从 `RefreshAll` 挪到首帧之后。这里再判一次，防止记账与发车之间有人手动查过。
        if self.startup_net.take_update()
            && self.update.should_check_on_start()
            && self.start_startup_check()
        {
            self.startup_net.update_pending = true;
        }
    }

    /// 认领本轮回执，失败聚合后只弹一条提示。
    fn settle_startup_net(&mut self) {
        for (epoch, result) in self.startup_net.take_replies() {
            // 旧轮迟到的整份丢（与 M648 的代次口径一致）。
            if self.startup_net.version_pending != Some(epoch) {
                continue;
            }
            self.startup_net.version_pending = None;
            match result {
                Ok(list) => self.send(CoreEvent::VersionListChanged(list)),
                Err(reason) => {
                    eprintln!("[startup] 版本清单未取到（离线可继续用）：{reason}");
                    self.startup_net.version_failed = true;
                }
            }
        }
        if self.startup_net.update_pending && !self.update.snapshot().outcome.is_checking() {
            self.startup_net.update_pending = false;
            if self.update.snapshot().outcome.failure().is_some() {
                self.startup_net.update_failed = true;
            }
        }
        self.report_startup_failures();
    }

    /// 本批失败 → **一条** Toast（不弹模态、不阻塞；不承诺自动重试）。
    fn report_startup_failures(&mut self) {
        if !self.startup_net.settled() || self.startup_net.reported {
            return;
        }
        let code = match (
            self.startup_net.version_failed,
            self.startup_net.update_failed,
        ) {
            (false, false) => return,
            (true, false) => STARTUP_NET_VERSIONS_CODE,
            (false, true) => STARTUP_NET_UPDATE_CODE,
            (true, true) => STARTUP_NET_BOTH_CODE,
        };
        // 句子（含两条重试入口）全在目录；参数为空，中文一个都不进 args。
        self.toast_keyed(ToastKind::Warn, code, Vec::new());
        self.startup_net.reported = true;
        self.startup_net.probe.note_failure_toast();
    }

    /// 启动联网三段的计数端口（测试用；每台 host 一份）。
    #[must_use]
    pub fn startup_net_probe(&self) -> StartupNetProbe {
        self.startup_net.probe()
    }
}

#[cfg(test)]
#[path = "../tests/startup_net.rs"]
mod tests;
