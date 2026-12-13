//! 用户可见时间的本机时区渲染（M724）。
//!
//! 详情页「上次游玩」与存档行的时间只应有一个格式化入口：[`format_local`]。
//! 偏移由调用方注入（`Some` = 本机比 UTC 快多少秒；`None` = 探不到），所以用例可以
//! 钉死偏移，不依赖跑测试那台机器的时区。
//!
//! - 有偏移：`2026-10-30 03:22`
//! - 探不到：`2026-10-29 19:22 UTC`（保留 `UTC` 标记，与 M724 之前的显示一致）
//!
//! 偏移探测走 core 既有能力（[`probe`]），不在这里 spawn 任何命令。时间的换算与
//! 公历拆解复用 `unlucky_core::launch::time`，本模块只负责「切成年月日 + 时分」和
//! 「有没有偏移」这一个分支。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use unlucky_core::launch::time::{
    civil_from_days, days_from_civil, format_rfc3339_local_millis, format_rfc3339_millis,
};

/// 本机此刻相对 UTC 的偏移（秒）；探不到为 `None`。
///
/// 唯一探测口：core 侧进程内缓存一次（成功与失败都缓存），两处调用点共用。
pub(crate) fn probe() -> Option<i32> {
    unlucky_core::platform::localtime::probed_utc_offset_secs()
}

/// `SystemTime` → `YYYY-MM-DD HH:MM`（有偏移）或 `YYYY-MM-DD HH:MM UTC`（无偏移）。
///
/// 纯函数：不读时钟、不探时区，输出只由 `time` 与 `offset_secs` 决定。
pub(crate) fn format_local(time: SystemTime, offset_secs: Option<i32>) -> String {
    let text = match offset_secs {
        Some(offset) => format_rfc3339_local_millis(time, offset),
        None => format_rfc3339_millis(time),
    };
    // 两个格式化函数都产出 `YYYY-MM-DDTHH:MM:…`；切不出来就把原文交回去（不 panic、不猜）。
    let (Some(date), Some(hm)) = (text.get(0..10), text.get(11..16)) else {
        return text;
    };
    if offset_secs.is_some() {
        format!("{date} {hm}")
    } else {
        format!("{date} {hm} UTC")
    }
}

/// presenter 的 `YYYY-MM-DDTHH:MM:SS[.fff]Z` → `SystemTime`（UTC）。
///
/// 只认本仓 `format_rfc3339_millis` 的产出形状；短串、非 ASCII、越界日期一律 `None`
/// （调用方原样上屏）。日期用 [`days_from_civil`] 换算，并由 [`civil_from_days`] 回环
/// 验一遍（`2026-02-30` 这类不存在的日期不会被悄悄归一化成 3 月 2 日）。
pub(crate) fn parse_iso_utc(text: &str) -> Option<SystemTime> {
    let bytes = text.as_bytes();
    let at = |index: usize| bytes.get(index).copied();
    if at(4) != Some(b'-')
        || at(7) != Some(b'-')
        || !matches!(at(10), Some(b'T' | b' '))
        || at(13) != Some(b':')
        || at(16) != Some(b':')
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = std::str::from_utf8(bytes.get(range)?).ok()?;
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let year = number(0..4)?;
    let month = u32::try_from(number(5..7)?).ok()?;
    let day = u32::try_from(number(8..10)?).ok()?;
    let hour = number(11..13)?;
    let minute = number(14..16)?;
    let second = number(17..19)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?;
    let secs = u64::try_from(secs).ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::{format_local, parse_iso_utc};
    use std::time::Duration;

    const HOUR: i32 = 3_600;

    /// 判据 A：钉 `+08:00`，UTC 晚上 19:22 必须落到**次日** 03:22。
    ///
    /// 抓得住：偏移没注入 / 加反 / 丢掉跨日；抓不住：真机 DST 与半小时时区
    /// （那由 offset 的取值覆盖，不由本函数覆盖）。
    #[test]
    fn plus_eight_shifts_the_clock_and_the_date() {
        let at = parse_iso_utc("2026-10-29T19:22:00Z").expect("RFC3339 夹具");
        assert_eq!(format_local(at, Some(8 * HOUR)), "2026-10-30 03:22");
    }

    /// 判据 B：偏移探不到时退回 `… UTC`，标记必须留着。
    #[test]
    fn missing_offset_falls_back_to_utc_with_the_marker() {
        let at = parse_iso_utc("2026-10-29T19:22:00Z").expect("RFC3339 夹具");
        assert_eq!(format_local(at, None), "2026-10-29 19:22 UTC");
    }

    /// 半时区也按分钟渲染（偏移不是整小时时，别被截成整点）。
    #[test]
    fn half_hour_offsets_keep_their_minutes() {
        let at = parse_iso_utc("2026-10-29T19:22:00Z").expect("RFC3339 夹具");
        assert_eq!(format_local(at, Some(5 * HOUR + 2_700)), "2026-10-30 01:07");
    }

    /// 解析器只认自家形状：短串 / 非 ASCII / 不存在的日期一律 `None`。
    #[test]
    fn malformed_stamps_are_rejected() {
        assert!(parse_iso_utc("2026-10-29T19:22:00Z").is_some());
        assert!(parse_iso_utc("2026-10-29T19:22:00.123Z").is_some());
        assert!(parse_iso_utc("2026-10").is_none());
        assert!(parse_iso_utc("昨天").is_none());
        assert!(parse_iso_utc("2026-02-30T00:00:00Z").is_none());
        assert!(parse_iso_utc("2026-10-29T25:00:00Z").is_none());
    }

    /// 判据 C：两处调用点共用 [`format_local`]（调用点计数）。
    ///
    /// 抓得住：其中一处另起一份格式化实现；抓不住：未来新增第三处调用点。
    #[test]
    fn both_user_facing_timestamps_share_this_formatter() {
        let instances = include_str!("instances.rs");
        let saves = include_str!("../../pages/instances/saves/rows.rs");
        assert_eq!(
            instances.matches("format_local(").count(),
            1,
            "详情页应恰好有一个格式化入口"
        );
        assert_eq!(
            saves.matches("format_local(").count(),
            1,
            "存档行应恰好有一个格式化入口"
        );
    }

    /// `format_local` 不读时钟：同一时刻 + 同一偏移恒等（防将来偷偷塞 `SystemTime::now`）。
    #[test]
    fn formatting_is_pure() {
        let at = parse_iso_utc("2026-10-29T19:22:00Z").expect("RFC3339 夹具");
        let first = format_local(at, Some(8 * HOUR));
        let second = format_local(at + Duration::from_secs(0), Some(8 * HOUR));
        assert_eq!(first, second);
    }
}
