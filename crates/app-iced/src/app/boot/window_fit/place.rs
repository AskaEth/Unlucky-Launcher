//! 定位判据的**纯函数**（从 `app/boot/window_fit.rs` 纯搬出，M602：那个文件带着测试 394 行）。
//!
//! `window_fit.rs` 只留链（`task` → `probe_done` → `apply`）；本文件只算「居中到哪、为什么没定位」，
//! 不碰 iced 的 `Task`、不读窗口——所以四条判据都能在单测里直接喂矩形。

use crate::platform;
use crate::platform::win32::work_area::MonitorRects;
use crate::renderer::acceptance;

/// 定位决策（纯）：`(可用区矩形, 坐标)`，两者一起给出去是为了让日志与真动作**同源**。两者为 `None`
/// 都意味着「本次不定位」（理由见 [`place_reason`]）；矩形要**物理** `rcWork` + 显示器逻辑尺寸 +
/// 已解析的可用区三样齐全才算得出来。
pub(super) fn placement(
    size: (f32, f32),
    raw: Option<MonitorRects>,
    area: Option<(f32, f32)>,
    monitor: Option<(f32, f32)>,
) -> (Option<acceptance::fit::WorkRect>, Option<(f32, f32)>) {
    let rect = match (raw, area, monitor) {
        (Some(raw), Some(area), Some(monitor)) => work_rect(&raw, monitor, area),
        _ => None,
    };
    let pos = rect.and_then(|rect| acceptance::fit::place_in_work_area(size, rect));
    (rect, pos)
}

/// `rcWork` → 逻辑坐标下的矩形：起点 = 物理起点 × 这一维的 scale，尺寸 = 已解析的可用区。
///
/// 尺寸取 `area` 而不是 `rcWork × scale`：`ULL_WORK_AREA` 是**只改尺寸**的取证旋钮，若这里再用
/// `rcWork` 算一遍，覆盖生效时同一行会出现两个可用区（`work_area=1316x612` 而
/// `work_rect=0,0+2632x1224`），读日志的人没法判断哪个才是判据吃的那块。起点则必须用**真** scale
/// （`monitor_logical ÷ rcMonitor`）：覆盖只该改尺寸，不该把窗口挪到被缩放过的坐标上。
pub(super) fn work_rect(
    raw: &MonitorRects,
    monitor: (f32, f32),
    area: (f32, f32),
) -> Option<acceptance::fit::WorkRect> {
    let (monitor_w, monitor_h) = raw.monitor.size();
    let scale = (
        scale_of(monitor.0, monitor_w)?,
        scale_of(monitor.1, monitor_h)?,
    );
    let origin = (
        raw.work.left as f32 * scale.0,
        raw.work.top as f32 * scale.1,
    );
    Some((origin, area))
}

/// 这一维的 scale（`逻辑 ÷ 物理`）：物理值非正 / 结果不有限非正 ⇒ `None`。
pub(super) fn scale_of(logical: f32, physical: i32) -> Option<f32> {
    let value = logical / physical as f32;
    (physical > 0 && value.is_finite() && value > 0.0).then_some(value)
}

/// 本次没定位的原因（进日志 `reason=`）：四档定义在 `place.rs`（`centered` 由纯函数给），
/// 第五档 `no-window` 不经过这里——调用方没有主窗 `Id`（`window_fit::task(Some(id), …)` 之外）
/// 时由 [`super::task`] 的 `None` 臂直接写。
///
/// 「本平台没有」与「有探测但没拿到」必须分开（同 `work_area_source` 的 `monitor` vs
/// `probe-failed`）：前者是降级，后者是布局 / 句柄 bug。
pub(super) fn place_reason(pos: Option<(f32, f32)>, raw: Option<MonitorRects>) -> &'static str {
    use acceptance::fit::{
        PLACE_CENTERED, PLACE_NO_WORK_AREA, PLACE_PROBE_FAILED, PLACE_UNKNOWN_AREA,
    };
    if pos.is_some() {
        return PLACE_CENTERED;
    }
    // 有物理矩形却没算出坐标 ⇒ 尺寸 / 折算不合法，不许静默
    if raw.is_some() {
        return PLACE_UNKNOWN_AREA;
    }
    match platform::WORK_AREA_IMPLEMENTED {
        true => PLACE_PROBE_FAILED,
        false => PLACE_NO_WORK_AREA,
    }
}
