//! 判据的执行者（M641）：**已核验**的缓存命中就地注册；没有缓存或缓存坏了才起后台线程。
//!
//! ## 为什么单独一个文件
//!
//! `install.rs` 是「状态 + 判据」，已经贴着 400 行硬线；这里只放「判据之后做什么」。
//!
//! ## 三条路（判据在 [`crate::fonts::install::plan_with_offline`]，不在这里）
//!
//! | 当前状态 × 策略 | 这一步 | 起线程？ | 联网？ |
//! |---|---|---|---|
//! | 下载中 / 已就绪 | 什么都不做 | 否 | 否 |
//! | 英文 / 系统已有 / 探测不出 | 只写状态 | 否 | 否 |
//! | 需要下载 + 出图通道 | 什么都不做 | 否 | 否 |
//! | 需要下载 + **已核验的缓存** | 注册（`from_cache: true`） | **否** | 否 |
//! | 需要下载 + 没有缓存 / 缓存坏了 | 交给 [`crate::fonts::install::worker::start_with`] | 是 | 是 |
//!
//! 「已核验」是 [`crate::fonts::cdn::CdnFetcher::cached_verified`]（sha256 + sfnt 魔数），**不是** `has_cached()`：
//! 后者只是 stat，坏缓存也会说 true（M641 r1 P2-3）。
//!
//! ## 锁的边界（M641 r1 P2-3）
//!
//! 进程级 `gate()` 只圈「看一眼状态 → 决定走哪条路」：
//!
//! * 缓存命中：先在锁内 `publish(Downloading)`（并发 Task 随后会 `Skip`），**锁外**读盘 + 复验 +
//!   注册。16.9 MiB 的 IO 不在锁里，不会把并发切语言 / 重试堵在执行器线程上。
//! * 没有缓存：锁内 `spawn`（`start_with` 同步写 `Downloading` 再起线程，没有 IO）。
//! * 缓存坏了：核验在锁外失败 ⇒ 锁外 `spawn`（下载线程自愈重下）。状态已经是 `Downloading`，
//!   「正在获取」全程可见。
//!
//! 锁内剩下的 IO 只有建下载器时**一次设置键读取**（`ui.font_cdn`，`CdnFetcher::new → spec_of`
//! 走 `platform::data::font_cdn_override`，一次小 JSON 读）与一次 `stat`；字体字节的读/哈希/注册
//! 都不在里面。
//!
//! ## 端口（[`crate::fonts::install::run::Ports`]）：为什么是四个闭包
//!
//! 单测要证明四件事而**一次网络都不发**：下载可达、状态可见、命中不起线程、命中先写
//! `Downloading` 再写终态。生产路径把这四个端口绑到真下载器 / 真线程 / 注册器 / 全局状态槽上。
//!
//! ## 线程语义（M641 的「不阻塞首帧」）
//!
//! 调用方是 `app/update/font.rs::font_step` 返回的 `Task`，跑在 **iced 执行器**线程上，不是 UI
//! 线程。命中路径的读盘 + 哈希 + 注册也在执行器线程上（不新起线程）。

use unlucky_i18n::font::{self, FetchError};

use super::{plan_with_offline, status, update, CjkInstall, FetchClass, Step};
use crate::fonts::cdn::CdnFetcher;
use crate::platform::data;

/// 执行端口（生产 = 真件；单测 = 记录器）。
pub(super) struct Ports<'a> {
    /// 按 pin 建下载器（生产：真实缓存根；单测：临时缓存根）。
    pub(super) open: &'a dyn Fn(&'static font::CjkFont) -> Result<CdnFetcher, FetchError>,
    /// 注册进 iced 的字体系统（单测：记录器）。
    pub(super) register: &'a dyn Fn(Vec<u8>) -> Result<String, String>,
    /// 起后台下载线程（命中路径**不**调用它）。
    pub(super) spawn: &'a dyn Fn(&'static font::CjkFont, CdnFetcher),
    /// 写状态槽（生产 = [`update`]；单测 = 记录器，用来断言「状态可见」）。
    pub(super) publish: &'a dyn Fn(CjkInstall),
}

/// 生产入口：按本进程的联网开关（出图通道 = 关）执行判据。
pub(crate) fn prepare(strategy: font::Strategy) -> CjkInstall {
    prepare_with_offline(strategy, super::offline())
}

/// 同 [`prepare`]，联网开关由调用方给（单测不依赖进程级 [`super::set_offline`]）。
pub(crate) fn prepare_with_offline(strategy: font::Strategy, offline: bool) -> CjkInstall {
    let open = |font: &'static font::CjkFont| -> Result<CdnFetcher, FetchError> {
        let root = data::cache_root()
            .ok_or_else(|| FetchError::Disk("数据根解析不出来，字体无处可落".to_owned()))?;
        CdnFetcher::new(font, root)
    };
    let register = |bytes: Vec<u8>| super::worker::register_into_font_system(bytes);
    let spawn = |font: &'static font::CjkFont, fetcher: CdnFetcher| {
        super::worker::start_with(font, fetcher);
    };
    let publish = |state: CjkInstall| update(state);
    let ports = Ports {
        open: &open,
        register: &register,
        spawn: &spawn,
        publish: &publish,
    };
    execute(strategy, offline, &ports)
}

/// 「构造之后的显式字体就绪步骤」：按 `ui.language` 的显式值再判一次，然后执行。
///
/// `setting` 是配置里 `ui.language` 的原文（`None` = 跟随系统）。**探测与执行都在调用者的
/// 线程上**（生产 = iced 执行器）。构造期一次都不许走到这里（M641 / 债务台账 P18）。
pub(crate) fn install_for(setting: Option<&str>) -> CjkInstall {
    let report = super::super::cjk::probe_with(setting, super::super::system_faces().as_deref());
    prepare(report.strategy)
}

/// 进程内「同一时刻只有一次字体就绪决定」（见模块文档的「锁的边界」）。
///
/// 中毒（某个持锁线程 panic 过）时用 `into_inner()` 继续：临界区只做「读状态 + 写一次状态 /
/// 调一次 spawn」，`update` 内部是一次 `replace`，没有改到一半的结构体可被观察到；相比之下
/// 在这里 panic 会让字体就绪这一步永久失败。真正会 abort 的是注册路径的 panic（发布档
/// `panic = "abort"`），那由 `worker` 的 `catch_unwind` / 进程退出兜底，不靠这把锁。
fn gate() -> &'static std::sync::Mutex<()> {
    static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    &GATE
}

/// 锁内决定的下一段：直接返回终态，或把「核验缓存 + 注册」留给锁外。
enum Next {
    /// 已经处理完（`Skip` / `Apply` / 起线程 / 失败）。
    Done(CjkInstall),
    /// 缓存文件在盘上：锁外核验（可能发现是坏缓存），通过则就地注册。
    Inline(&'static font::CjkFont, CdnFetcher),
}

/// 执行判断：`plan_with_offline(strategy)` → 落状态 / 起线程 / 就地注册。
///
/// `offline = true`（出图通道）时判据只会给出 `Skip`，本函数一个端口都不碰（回归见
/// `the_screenshot_channel_skips_the_step_before_any_io`）。
pub(super) fn execute(strategy: font::Strategy, offline: bool, ports: &Ports<'_>) -> CjkInstall {
    let next = {
        let _gate = gate()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match plan_with_offline(strategy, &status(), offline) {
            Step::Skip => Next::Done(status()),
            Step::Apply(state) => {
                (ports.publish)(state.clone());
                Next::Done(state)
            }
            Step::Start(font) => match (ports.open)(font) {
                Err(error) => {
                    let state = CjkInstall::Failed {
                        class: FetchClass::from(&error),
                        message: error.message().to_owned(),
                    };
                    (ports.publish)(state.clone());
                    Next::Done(state)
                }
                Ok(fetcher) => {
                    if fetcher.has_cached() {
                        // 锁内只写「正在获取」（并发 Task 随后会 Skip）；读盘 + 复验 + 注册在锁外。
                        (ports.publish)(CjkInstall::Downloading {
                            bytes: pinned_bytes(font),
                        });
                        Next::Inline(font, fetcher)
                    } else {
                        // `start_with` 同步写 `Downloading` 再起线程（没有 IO），锁内完成。
                        (ports.spawn)(font, fetcher);
                        Next::Done(status())
                    }
                }
            },
        }
    };

    match next {
        Next::Done(state) => state,
        Next::Inline(font, fetcher) => match fetcher.cached_verified() {
            Some(bytes) => {
                let state = super::worker::register_cached(bytes, ports.register);
                (ports.publish)(state.clone());
                state
            }
            None => {
                // 坏缓存（stat 说有、核验不过）：交给下载线程自愈重下。`Downloading` 已在锁内
                // 写过 ⇒ 这段下载/重下全程可见（M641 r1 P2-3）。
                (ports.spawn)(font, fetcher);
                status()
            }
        },
    }
}

/// pin 里的期望字节数（「16.9 MB」那行字与 `Downloading` 的状态载荷）。
fn pinned_bytes(font: &'static font::CjkFont) -> u64 {
    let font::Source::Pinned { bytes, .. } = font.source;
    bytes
}
