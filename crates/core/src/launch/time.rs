//! 时间工具：RFC3339（毫秒）格式化与会话时钟。
//!
//! 两套口径，**别混用**：
//! - [`format_rfc3339_millis`]：UTC、固定 `Z` 结尾。会话事件流的 `ts` / `t_ms`、会话 id、
//!   `created_at` 走这条（schema 见 `DevDocs/SubAgentsTalk/launch-接口约定.md` §2）——
//!   它们是**机器可读**数据，跨机对拍与 schema 兼容都指望 `Z`。
//! - [`format_rfc3339_local_millis`]：按调用方注入的 UTC 偏移渲染、带 `±hh:mm`。只给人眼看
//!   （`launcher.log` 的行首），偏移由 [`crate::platform::localtime`] 从 OS 取。
//!
//! 只用 `std::time`，不引入 chrono/time 依赖。

use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// 把 `SystemTime` 格式化成 RFC3339 UTC 毫秒精度串，例 `2026-10-29T12:45:01.123Z`。
///
/// 早于 Unix 纪元的时间按纪元处理（不会 panic：事件流宁可有 1970 的时间戳也不能丢事件）。
pub fn format_rfc3339_millis(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since_epoch.as_secs();
    let millis = since_epoch.subsec_millis();
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX);
    let secs_of_day = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// 把 `SystemTime` 按**给定的 UTC 偏移**（秒）格式化成 RFC3339 毫秒串，例
/// `2026-11-29T17:22:11.000+08:00`。
///
/// 纯算术：同一个时刻 + 同一个偏移 ⇒ 同一个串。不读时钟、不碰时区库、不查 DST 规则——
/// 偏移由 OS 层（[`crate::platform::localtime::probed_utc_offset_secs`]）采样后注入，
/// 所以用例可以钉死偏移，不依赖跑测试那台机器的时区。
///
/// 三个有意的选择：
/// 1. **零偏移也写 `+00:00`，不写 `Z`**：`Z` 会让人以为「日志还是 GMT」，而这行字的存在意义
///    就是让人一眼看出本机偏移；
/// 2. 偏移按整分钟渲染（`±hh:mm`）——OS 层已把偏移归整到整分钟；
/// 3. 早于 Unix 纪元的时间按纪元处理，与 [`format_rfc3339_millis`] 同一条退化口径，不 panic。
pub fn format_rfc3339_local_millis(time: SystemTime, offset_secs: i32) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let millis = since_epoch.subsec_millis();
    let utc_secs = i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX);
    // 偏移可能把时刻推到纪元之前（例如 1970-01-01T00:00Z 配 `-05:00`），
    // 所以按 `div_euclid`/`rem_euclid` 取日与日内秒——负数也能落到正确的公历日期。
    let local_secs = utc_secs.saturating_add(i64::from(offset_secs));
    let days = local_secs.div_euclid(86_400);
    let secs_of_day = local_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let sign = if offset_secs.is_negative() { '-' } else { '+' };
    let abs = offset_secs.unsigned_abs();
    let offset_hour = abs / 3_600;
    let offset_minute = (abs % 3_600) / 60;
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}\
         {sign}{offset_hour:02}:{offset_minute:02}"
    )
}

/// 当前墙上时间（便于测试替换的单一入口）。
pub fn now() -> SystemTime {
    SystemTime::now()
}

/// 由“自 1970-01-01 起的天数”还原公历年月日（Howard Hinnant 的 civil_from_days）。
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// [`civil_from_days`] 的逆：公历年月日 → 自 1970-01-01 起的天数（Howard Hinnant 的
/// `days_from_civil`）。
///
/// 只在需要「把拆开的日期算回时刻」时用（OS 偏移采样的对拍、用例里造夹具）；生产格的
/// 格式化一律走 [`civil_from_days`]。
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 会话时钟：同时记录单调时刻（`t_ms`）与墙上时刻（`ts`）。
#[derive(Debug, Clone)]
pub struct SessionClock {
    start_instant: Instant,
    started_at: SystemTime,
}

impl SessionClock {
    /// 以“现在”为起点创建时钟。
    pub fn start_new() -> Self {
        Self {
            start_instant: Instant::now(),
            started_at: now(),
        }
    }

    /// 用给定的墙上时间与单调时刻创建（测试可注入）。
    pub fn started_at(start_instant: Instant, started_at: SystemTime) -> Self {
        Self {
            start_instant,
            started_at,
        }
    }

    /// 会话开始的墙上时间。
    pub fn started_at_wall(&self) -> SystemTime {
        self.started_at
    }

    /// 会话开始时刻的 RFC3339 串。
    pub fn started_at_iso(&self) -> String {
        format_rfc3339_millis(self.started_at)
    }

    /// 距会话开始的毫秒数（`t_ms`）。
    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.start_instant.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// 当前墙上时间的 RFC3339 串（`ts`）。
    pub fn now_iso(&self) -> String {
        format_rfc3339_millis(now())
    }
}

impl Default for SessionClock {
    fn default() -> Self {
        Self::start_new()
    }
}

/// 生成会话 id：`YYYYMMDDTHHMMSS-<6 位十六进制>`。
///
/// 十六进制段由墙上时间与 pid 混合而来——不引入 rand 依赖，同一秒同一进程内也能区分
/// （调用方可在冲突时追加序号）。
pub fn make_session_id(wall: SystemTime, pid: u32) -> String {
    let since_epoch = wall.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since_epoch.as_secs();
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(days);
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let mut hash: u64 = u64::from(since_epoch.subsec_nanos()).wrapping_add(u64::from(pid));
    hash ^= secs.rotate_left(17);
    hash = hash.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let suffix = (hash >> 40) & 0xFF_FFFF;
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}-{suffix:06x}")
}

#[cfg(test)]
mod tests {
    use super::{
        civil_from_days, days_from_civil, format_rfc3339_local_millis, format_rfc3339_millis,
    };
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const HOUR: i32 = 3_600;

    /// 造夹具：UTC 年月日时分秒 + 毫秒。
    ///
    /// 它自己由 [`days_from_civil`] 换算，正确性由 `fixtures_agree_with_the_utc_formatter`
    /// 用生产格的 [`format_rfc3339_millis`] 反证——夹具错了，那条先红。
    fn utc(
        year: i64,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
        millis: u32,
    ) -> SystemTime {
        let days = days_from_civil(year, month, day);
        let secs =
            days * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second);
        UNIX_EPOCH
            + Duration::from_secs(u64::try_from(secs).expect("夹具应是纪元之后的时刻"))
            + Duration::from_millis(u64::from(millis))
    }

    #[test]
    fn fixtures_agree_with_the_utc_formatter() {
        assert_eq!(
            format_rfc3339_millis(utc(2026, 11, 29, 9, 22, 11, 0)),
            "2026-11-29T09:22:11.000Z"
        );
        // `days_from_civil` 是 `civil_from_days` 的逆（含闰日与纪元前）。
        for (year, month, day) in [(1970, 1, 1), (2024, 2, 29), (2026, 11, 29), (1969, 12, 31)] {
            assert_eq!(
                civil_from_days(days_from_civil(year, month, day)),
                (year, month, day)
            );
        }
    }

    /// 任务书的既定例子：`2026-11-29T09:22:11.000Z` + `+08:00` → `17:22:11.000+08:00`。
    #[test]
    fn plus_eight_shifts_the_wall_clock() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 0), 8 * HOUR),
            "2026-11-29T17:22:11.000+08:00"
        );
    }

    #[test]
    fn negative_offset_shifts_the_wall_clock_backwards() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 0), -5 * HOUR),
            "2026-11-29T04:22:11.000-05:00"
        );
    }

    /// 零偏移必须是 `+00:00`：写成 `Z` 会让人以为「日志还是 GMT」，而这行字正是为了
    /// 让人一眼看出本机偏移。
    #[test]
    fn zero_offset_renders_explicit_plus_zero() {
        let text = format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 0), 0);
        assert_eq!(text, "2026-11-29T09:22:11.000+00:00");
        assert!(!text.ends_with('Z'));
    }

    #[test]
    fn local_date_can_be_one_day_ahead_of_utc() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 20, 5, 1, 0), 8 * HOUR),
            "2026-11-30T04:05:01.000+08:00"
        );
    }

    #[test]
    fn local_date_can_be_one_day_behind_utc() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 3, 0, 0, 0), -5 * HOUR),
            "2026-11-28T22:00:00.000-05:00"
        );
    }

    #[test]
    fn local_date_can_cross_month_and_year_boundaries() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 30, 20, 0, 0, 0), 8 * HOUR),
            "2026-12-01T04:00:00.000+08:00"
        );
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 12, 31, 20, 0, 0, 0), 8 * HOUR),
            "2027-01-01T04:00:00.000+08:00"
        );
    }

    #[test]
    fn millis_survive_the_shift() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 123), 8 * HOUR),
            "2026-11-29T17:22:11.123+08:00"
        );
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 0, 0, 0, 1), -5 * HOUR),
            "2026-11-28T19:00:00.001-05:00"
        );
    }

    /// 半小时/三刻钟时区（尼泊尔、纽芬兰）也要渲染对：偏移不是整小时。
    #[test]
    fn offsets_that_are_not_whole_hours_render_minutes() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 0), 5 * HOUR + 2_700),
            "2026-11-29T15:07:11.000+05:45"
        );
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 9, 22, 11, 0), -(3 * HOUR + 1_800)),
            "2026-11-29T05:52:11.000-03:30"
        );
    }

    /// 纪元本体配负偏移会退到 1969：日期回退也要算对（`div_euclid` 而不是 `/`）。
    #[test]
    fn epoch_with_a_negative_offset_lands_in_1969() {
        assert_eq!(
            format_rfc3339_local_millis(UNIX_EPOCH, -5 * HOUR),
            "1969-12-31T19:00:00.000-05:00"
        );
    }

    /// 早于纪元的时刻沿用 [`format_rfc3339_millis`] 的退化口径（按纪元处理），不 panic。
    #[test]
    fn pre_epoch_time_degrades_to_the_epoch() {
        let before_epoch = UNIX_EPOCH - Duration::from_secs(10);
        assert_eq!(
            format_rfc3339_local_millis(before_epoch, 8 * HOUR),
            "1970-01-01T08:00:00.000+08:00"
        );
    }

    /// 最大合法偏移（`+14:00`，基里巴斯）只占两位数小时位，不溢出。
    #[test]
    fn extreme_offsets_stay_well_formed() {
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 0, 0, 0, 0), 14 * HOUR),
            "2026-11-29T14:00:00.000+14:00"
        );
        assert_eq!(
            format_rfc3339_local_millis(utc(2026, 11, 29, 23, 59, 59, 999), -12 * HOUR),
            "2026-11-29T11:59:59.999-12:00"
        );
    }
}
