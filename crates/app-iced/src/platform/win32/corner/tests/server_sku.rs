//! M599：Server SKU 档的确定性判据（不靠真机）。
//!
//! [`classify_system`] 是纯函数：输入「平台 + `ProductName` + 版本号」，输出
//! `Option<CornerExclusion>`。四条用例对应任务书的 ①~④，每条都写明抓得住 / 抓不住什么。
//!
//! 变异证明：删掉 `CornerExclusion::ServerSku` 那一臂（或把 `is_server_sku` 改成恒 `false`）
//! ⇒ [`windows_server_2025_is_its_own_exclusion`] 立刻红。

use super::{win10, win11};
use crate::platform::host::HostOs;
use crate::platform::win32::corner::{
    classify_system, plan_corner_for, CornerExclusion, CornerSource,
};
use crate::Backend;
use unlucky_presenter::prefs::{WindowCorner, WindowsVersion};

/// 本机真实型别（`reg query ... /v ProductName` 读到的值）。
const SERVER_2025: &str = "Windows Server 2025 Datacenter";
const WIN11_PRO: &str = "Windows 11 Pro";
const WIN10_PRO: &str = "Windows 10 Pro";

/// ① 客户端 Win11（build ≥ 22000）：不排除，来源是 DWM。
///
/// 抓得住：把「含 `Server`」写成「非空」之类（`Windows 11 Pro` 会被误判成 Server）。
/// 抓不住：这台 Win11 客户端上 DWM 到底画不画（本轮没有那种机器）。
#[test]
fn windows_11_client_keeps_the_dwm_tier() {
    assert_eq!(
        classify_system(HostOs::Windows, Some(WIN11_PRO), Some(win11())),
        None
    );
    let plan = plan_corner_for(
        WindowCorner::System,
        HostOs::Windows,
        Some(WIN11_PRO),
        Some(win11()),
        Backend::Gpu,
    );
    assert_eq!(plan.source, CornerSource::Dwm);
    assert_eq!(plan.excluded, None);
}

/// ② `Windows Server 2025 Datacenter`（build 26100）：`ServerSku`，不是 `Dwm`。
///
/// 抓得住：删除 `ServerSku` 分支 / 只按 build 判（Server 2025 与 Win11 同 build，会掉回 `Dwm`）。
/// 抓不住：Server SKU 的 DWM 真的不画圆角——那要活动桌面的像素取样，本轮仍是解释（M593 取证
/// 的 `S_OK` + 屏幕直角只能说明「请求被接受但看不见」，不是像素级因果）。
#[test]
fn windows_server_2025_is_its_own_exclusion() {
    assert_eq!(
        classify_system(HostOs::Windows, Some(SERVER_2025), Some(win11())),
        Some(CornerExclusion::ServerSku)
    );
    // 大小写不敏感（注册表值一般是英文，但判据不许挑大小写）。
    assert_eq!(
        classify_system(HostOs::Windows, Some("WINDOWS SERVER 2025"), Some(win11())),
        Some(CornerExclusion::ServerSku)
    );
    let plan = plan_corner_for(
        WindowCorner::System,
        HostOs::Windows,
        Some(SERVER_2025),
        Some(win11()),
        Backend::Gpu,
    );
    assert_eq!(plan.source, CornerSource::Square);
    assert_eq!(plan.excluded, Some(CornerExclusion::ServerSku));
    // 日志里必须能看见 `excluded_reason=server_sku`（M599 的唯一现场线索）。
    let line = plan.log_line(WindowCorner::System);
    assert!(line.contains("excluded_reason=server_sku"), "{line}");
    assert!(line.contains("source=square"), "{line}");
}

/// ③ 旧 build（Win10 22H2 / `Windows 10 Pro`）：保持原优先级，落 `OsBuild`（CPU 档落 `CpuTier`）。
///
/// 抓得住：把 `ServerSku` 判在 build 之前（Server 2016/2019/2022 会被误报成 `server_sku`，
/// 而它们的问题其实是「DWM 没有这个属性」）。
/// 抓不住：Server 2019 / 2022 真机（本轮拿不到），这里只钉判据顺序。
#[test]
fn old_builds_keep_os_build_priority() {
    assert_eq!(
        classify_system(HostOs::Windows, Some(WIN10_PRO), Some(win10())),
        Some(CornerExclusion::OsBuild)
    );
    // 型别含 Server 但 build 旧：仍先报 os-build（优先级与旧真值表一致）。
    assert_eq!(
        classify_system(
            HostOs::Windows,
            Some("Windows Server 2022 Datacenter"),
            Some(WindowsVersion::new(10, 0, 20_348))
        ),
        Some(CornerExclusion::OsBuild)
    );
    assert_eq!(
        plan_corner_for(
            WindowCorner::System,
            HostOs::Windows,
            Some(WIN10_PRO),
            Some(win10()),
            Backend::Cpu
        )
        .excluded,
        Some(CornerExclusion::CpuTier)
    );
}

/// ④ 版本读不到 / 型别为空：`UnknownOs`（版本读不到时连 build 都没有，不许猜）。
///
/// 抓得住：把 `os = None` 写成「客户端 ⇒ 不排除」。
/// 抓不住：「版本读得到、`ProductName` 读不到」的机器——那会落回 `Dwm`（与旧行为一致：
/// 判据只认 `Server`，读不到就不猜 Server；代价是 Server SKU 上 `ProductName` 读失败时日志
/// 仍写 `excluded_reason=none`）。
#[test]
fn unreadable_version_is_unknown_os() {
    assert_eq!(
        classify_system(HostOs::Windows, None, None),
        Some(CornerExclusion::UnknownOs)
    );
    assert_eq!(
        classify_system(HostOs::Windows, Some(""), None),
        Some(CornerExclusion::UnknownOs)
    );
    // 版本能读到、型别读不到：不猜 Server（诚实分类，不是自欺）。
    assert_eq!(classify_system(HostOs::Windows, None, Some(win11())), None);
}
