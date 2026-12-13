//! 本机 UTC 偏移：只服务**人眼读**的日志行首（`launcher.log`）。
//!
//! 只回答一个问题：**此刻**本机墙上时间比 UTC 快多少秒。回答来自 OS 自己：
//! Windows 读时区注册表里 OS 维护的当前 bias，Unix 问 `date +%z`——
//! **不自己算 DST 规则表**，也不引任何时区库。
//!
//! ## 为什么是子进程，而不是 `GetLocalTime` / `localtime_r`
//!
//! core 是 `#![forbid(unsafe_code)]`（`crates/core/src/lib.rs:15`，workspace lint
//! `unsafe_code = "deny"`，CI 的 `unsafe-scope` job 守门「显式放行 unsafe 的文件集合
//! 恰好等于期望集合」）。`forbid` 不能被模块内 `#[allow(unsafe_code)]` 覆盖，所以
//! 两个 FFI 都调不动。于是沿用本仓既有的口径「系统自带工具 + 安静子进程」
//! （见 [`super::windows_version`] 的 `reg query`、[`crate::download::region_system`] 的
//! `tzutil /g`）：`platform::child::quiet` 保证 Windows 上不闪控制台黑框。
//!
//! ## 两处已知边界（有意的取舍）
//!
//! - **进程内缓存一次**：进程活过 `DST` 切换点的那一小时后，行首偏移会陈旧一小时。
//!   日志行首的值不值得一个定时器，所以不纠正。
//! - **探不到就退 `+00:00`**：日志照写（best-effort，见 [`crate::launch::launcher_log`]），
//!   此时行首渲染 `+00:00`——至少不会假装成 UTC 的 `Z`。退化只在第一行进日志说明一次。

use std::sync::OnceLock;

/// Windows 时区信息的注册表键（`ActiveTimeBias` / `Bias` 都在这里）。
#[cfg(target_os = "windows")]
const TIME_ZONE_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation";

/// 本机此刻相对 UTC 的偏移（秒，整分钟）；探不到为 `None`。
///
/// 只探一次：成功与失败都缓存（失败也缓存，避免每行日志都 spawn 一次子进程）。
pub fn probed_utc_offset_secs() -> Option<i32> {
    static OFFSET: OnceLock<Option<i32>> = OnceLock::new();
    *OFFSET.get_or_init(|| probe_utc_offset_secs().filter(|secs| plausible(*secs)))
}

/// 偏移是否落在真实时区可能的范围内：**整分钟**、`|offset| ≤ 14h`。
///
/// 探测层能自己判定的只有这一件事——不猜 DST 规则，只挡掉明显坏掉的值
/// （解析错位、符号反了、把毫秒当秒之类）。
pub fn plausible(offset_secs: i32) -> bool {
    offset_secs % 60 == 0 && offset_secs.unsigned_abs() <= 14 * 3_600
}

/// 真探（**不**缓存）；非 Windows / 非 Unix 恒为 `None`。
#[cfg(target_os = "windows")]
pub fn probe_utc_offset_secs() -> Option<i32> {
    // `ActiveTimeBias` 是 OS 维护的**当前** bias（切进夏令时那一刻它自己就变了），
    // 老系统或某些策略下可能没有这一条 → 退到 `Bias`（标准时间 bias）。
    let minutes = query_reg_value("ActiveTimeBias").or_else(|| query_reg_value("Bias"))?;
    Some(offset_secs_from_bias_minutes(minutes))
}

/// 真探（**不**缓存）；非 Windows / 非 Unix 恒为 `None`。
#[cfg(unix)]
pub fn probe_utc_offset_secs() -> Option<i32> {
    let output = super::child::quiet("date").arg("+%z").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_posix_offset(&String::from_utf8_lossy(&output.stdout))
}

/// 真探（**不**缓存）；非 Windows / 非 Unix 恒为 `None`。
#[cfg(not(any(target_os = "windows", unix)))]
pub fn probe_utc_offset_secs() -> Option<i32> {
    None
}

/// `reg query … /v <value>` 的输出 → DWORD（按有符号分钟解读）。
#[cfg(target_os = "windows")]
fn query_reg_value(value: &str) -> Option<i32> {
    let output = super::child::quiet("reg")
        .args(["query", TIME_ZONE_KEY, "/v", value])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_reg_value(&String::from_utf8_lossy(&output.stdout), value)
}

/// 注册表 bias 分钟 → UTC 偏移秒。
///
/// **符号是这条链上最容易写反的一处**：注册表里的语义是「`UTC = 本地 + bias`」，
/// 所以 `offset = -bias`。本机 `+08:00` 的 `ActiveTimeBias` 是 `0xfffffe20` = **-480**
/// 分钟，取反后 `+28_800` 秒。
pub fn offset_secs_from_bias_minutes(bias_minutes: i32) -> i32 {
    i32::try_from(-i64::from(bias_minutes) * 60).unwrap_or(0)
}

/// 从 `reg query … /v <value>` 的输出取那个 DWORD（`    ActiveTimeBias    REG_DWORD    0xfffffe20`）。
///
/// 只认名字匹配的那一行；DWORD 一律按 `0x…` 十六进制输出，也容错纯十进制写法。
/// 取不到（键/值不存在、输出是错误文本）返回 `None`。
pub fn parse_reg_value(stdout: &str, value: &str) -> Option<i32> {
    stdout.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let name = fields.next()?;
        if !name.eq_ignore_ascii_case(value) {
            return None;
        }
        let kind = fields.next()?;
        if !kind.eq_ignore_ascii_case("REG_DWORD") {
            return None;
        }
        parse_dword(fields.next()?)
    })
}

/// `0xfffffe20`（`reg query` 的 DWORD 写法）或 `-480`（十进制）→ 有符号 DWORD。
fn parse_dword(token: &str) -> Option<i32> {
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        return u32::from_str_radix(hex, 16).ok().map(u32::cast_signed);
    }
    token.parse::<i32>().ok()
}

/// `date +%z` 的输出（`+0800` / `-0500` / `+0000`）→ 偏移秒。
///
/// 容错带冒号的写法（`+08:00`）；看不懂（空串、`Z`、越界）返回 `None`。
pub fn parse_posix_offset(text: &str) -> Option<i32> {
    let text = text.lines().next()?.trim();
    let sign = match text.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = text[1..].chars().filter(|ch| *ch != ':').collect();
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hour: i32 = digits.get(0..2)?.parse().ok()?;
    let minute: i32 = digits.get(2..4)?.parse().ok()?;
    if hour > 14 || minute > 59 {
        return None;
    }
    Some(sign * (hour * 3_600 + minute * 60))
}

#[cfg(test)]
mod tests {
    use super::{
        offset_secs_from_bias_minutes, parse_posix_offset, parse_reg_value, plausible,
        probed_utc_offset_secs,
    };
    use crate::launch::time::{days_from_civil, format_rfc3339_local_millis};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// 真机 `reg query "HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation" /v ActiveTimeBias`
    /// 的形态（本机 `+08:00`：`0xfffffe20` = -480 分钟）。
    const REG_ACTIVE_BIAS: &str = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\\
                                   TimeZoneInformation\r\n    ActiveTimeBias    REG_DWORD    \
                                   0xfffffe20\r\n\r\n";

    #[test]
    fn posix_offsets_parse_to_seconds() {
        assert_eq!(parse_posix_offset("+0800\n"), Some(28_800));
        assert_eq!(parse_posix_offset("-0500"), Some(-18_000));
        assert_eq!(parse_posix_offset("+0000"), Some(0));
        assert_eq!(parse_posix_offset("+0545"), Some(20_700));
        assert_eq!(parse_posix_offset("-0330"), Some(-12_600));
        // `%z` 不带冒号，但别的实现可能带：同一份语义两种写法都认。
        assert_eq!(parse_posix_offset("+08:00"), Some(28_800));
        // 看不懂的一律 `None`：空串、Z、越界（时区最大 ±14h）。
        assert_eq!(parse_posix_offset(""), None);
        assert_eq!(parse_posix_offset("Z"), None);
        assert_eq!(parse_posix_offset("UTC"), None);
        assert_eq!(parse_posix_offset("+1500"), None);
        assert_eq!(parse_posix_offset("+0860"), None);
        assert_eq!(parse_posix_offset("8"), None);
    }

    #[test]
    fn reg_dword_reads_as_signed_bias_minutes() {
        assert_eq!(
            parse_reg_value(REG_ACTIVE_BIAS, "ActiveTimeBias"),
            Some(-480)
        );
        // 注册表值名大小写不敏感；也不该被前缀相同的别的值名骗到。
        assert_eq!(
            parse_reg_value(REG_ACTIVE_BIAS, "activetimebias"),
            Some(-480)
        );
        assert_eq!(parse_reg_value(REG_ACTIVE_BIAS, "Bias"), None);
        // 「值不存在」时 reg 的 stdout 是错误文本（也可能走 stderr），不许从中抠出数字。
        assert_eq!(
            parse_reg_value("错误: 系统找不到指定的注册表项或值。", "Bias"),
            None
        );
        // REG_SZ 之类的不当 DWORD 解析。
        assert_eq!(
            parse_reg_value("    Bias    REG_SZ    0xfffffe20", "Bias"),
            None
        );
    }

    #[test]
    fn bias_minutes_negate_into_the_utc_offset() {
        // `UTC = 本地 + bias` ⇒ `offset = -bias`：-480 分钟 → +08:00。
        let bias = parse_reg_value(REG_ACTIVE_BIAS, "ActiveTimeBias").expect("应解析出 -480");
        assert_eq!(offset_secs_from_bias_minutes(bias), 8 * 3_600);
        assert_eq!(offset_secs_from_bias_minutes(300), -5 * 3_600);
        assert_eq!(offset_secs_from_bias_minutes(-210), 3 * 3_600 + 1_800);
        assert_eq!(offset_secs_from_bias_minutes(0), 0);
    }

    #[test]
    fn plausible_offsets_are_whole_minutes_within_fourteen_hours() {
        for good in [0, 28_800, -18_000, 20_700, 14 * 3_600, -12 * 3_600] {
            assert!(plausible(good), "{good} 应算合法偏移");
        }
        for bad in [59, -30, 14 * 3_600 + 60, i32::MIN, 100 * 3_600] {
            assert!(!plausible(bad), "{bad} 应被挡掉");
        }
    }

    /// 探测层的**范围断言**：真探一次，要求偏移是整分钟、`|offset| ≤ 14h`；
    /// 再把「本地串按同一个偏移解析回 UTC」与采样时刻比，差 < 2s。
    ///
    /// 这条抓的是**格式化与解析口径不一致**（漏加偏移、偏移加反）：两侧用的是同一个
    /// `offset`，所以它对「bias → offset 的符号写反」**不敏感**——把 `-bias` 的负号拿掉，
    /// 两边一起变，差值恒 0，本条照样绿。符号链由 `bias_minutes_negate_into_the_utc_offset`
    /// 钉住（`-480 → +28_800`）。
    #[test]
    fn probed_offset_round_trips_to_the_sampled_instant() {
        let Some(offset) = probed_utc_offset_secs() else {
            // 探不到（没有 reg/date，或被策略挡住）：没有可比对的偏移，只留一句说明；
            // 退化口径（`launcher_log` 行首渲染 `+00:00`）由生产代码兜底，见
            // `crate::launch::launcher_log::record`。
            eprintln!("本机探不到时区偏移（reg/date 失败）：跳过回环断言");
            return;
        };
        assert!(plausible(offset), "偏移越界：{offset}");
        let at = SystemTime::now();
        let text = format_rfc3339_local_millis(at, offset);
        let back = parse_local_into_utc(&text).expect("自己产出的串必须能解析回 UTC");
        let delta = back
            .duration_since(at)
            .unwrap_or_else(|error| error.duration());
        assert!(
            delta < Duration::from_secs(2),
            "格式化与解析的口径不一致（漏加或加反了偏移）：{text} 解析回的 UTC 与采样时刻差了 {delta:?}"
        );
    }

    /// 只给上一条用例用：`2026-11-29T17:22:11.123+08:00` → `SystemTime`。
    fn parse_local_into_utc(text: &str) -> Option<SystemTime> {
        let stamp = text.get(0..23)?;
        let offset = parse_posix_offset(text.get(23..)?)?;
        let part = |range: std::ops::Range<usize>| -> Option<i64> {
            stamp.get(range)?.parse::<i64>().ok()
        };
        let month = u32::try_from(part(5..7)?).ok()?;
        let day = u32::try_from(part(8..10)?).ok()?;
        let days = days_from_civil(part(0..4)?, month, day);
        let second_of_day = part(11..13)? * 3_600 + part(14..16)? * 60 + part(17..19)?;
        let secs = days * 86_400 + second_of_day - i64::from(offset);
        let millis = u64::try_from(part(20..23)?).ok()?;
        UNIX_EPOCH
            .checked_add(Duration::from_secs(u64::try_from(secs).ok()?))?
            .checked_add(Duration::from_millis(millis))
    }
}
