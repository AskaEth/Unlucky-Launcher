//! M599：圆角的**系统层分类**（纯函数，零 FFI、零环境读取）。
//!
//! 输入是「平台 + 版本型别字符串 + 版本号」，输出「为什么系统本身不给圆角」：
//! `None` = 系统本身不排除（Windows 客户端 SKU 且 build ≥ `WIN11_MIN_BUILD`）。
//! 「用户选直角」与「CPU 档」不在这里：前者是策略，后者是渲染档，都在 [`super::plan_corner_for`]
//! 里先/后处理。
//!
//! ## 为什么型别必须进判据
//!
//! Server 2025 与 Win11 共用 build 26100。只看 build，本机（Server 2025）的日志永远写
//! `excluded_reason=none`，而屏幕上是直角——两边的证据永久对不上（M593 取证：请求已下发、
//! DWM 回 `S_OK`，但 Server SKU 的 DWM 不画客户端圆角）。判据只认 `ProductName` 里有没有
//! `Server`（大小写不敏感），**不拿 build 号猜**：Server 2016/2019/2022 的 build 都低于
//! Win11 线，按 build 猜会把它们和 Win10 混成一格。
//!
//! ## 优先级（旧真值表不变，只插入一档）
//!
//! ① 版本读不到 → `unknown-os`；② build < 22000 → `os-build`（CPU 档由调用处映射成
//! `cpu-tier`）；③ build 够新但 `ProductName` 含 `Server` → `server_sku`；④ 其余不排除。
//! ③ 排在 ② 之后是刻意的：Server 2016/2019/2022 也报 `os-build`（它们本来就没有这个属性），
//! 本轮没有那些机器，不改变既有分类。

use unlucky_core::platform::windows_version::is_server_sku;
use unlucky_presenter::prefs::{WindowsVersion, WIN11_MIN_BUILD};

use crate::platform::host::HostOs;

use super::CornerExclusion;

/// 平台 + 版本号 + 版本型别 → 系统层排除原因（`None` = 不排除）。
///
/// 非 Windows 两行**不看** `os` / `product_name`：那两栏是 Windows 的版本事实。
#[must_use]
pub fn classify_system(
    host: HostOs,
    product_name: Option<&str>,
    os: Option<WindowsVersion>,
) -> Option<CornerExclusion> {
    match host {
        HostOs::Windows => match os {
            // 版本读不到：不许猜「Win11」，也不许猜「客户端」。
            None => Some(CornerExclusion::UnknownOs),
            // 旧 build：DWM 连这个属性都没有，型别是什么先不管（保持原优先级）。
            Some(os) if os.build < WIN11_MIN_BUILD => Some(CornerExclusion::OsBuild),
            // build 够新：只有型别串能分出「DWM 不画」的 Server SKU。
            Some(_) if product_name.is_some_and(is_server_sku) => Some(CornerExclusion::ServerSku),
            Some(_) => None,
        },
        HostOs::MacOs => Some(CornerExclusion::BorderlessFrame),
        HostOs::Linux => Some(CornerExclusion::ClientSideFrame),
        HostOs::Other => Some(CornerExclusion::Unsupported),
    }
}
