//! 地区判定的**系统级**信号补充：环境变量之外的那一半（D23「国内用户默认都走镜像」）。
//!
//! 为什么需要它：`Signals::from_env` 只读 `TZ` / `LANG` / `LC_*`。Windows 上这三个通常**全是空的**
//! ——中文版 Windows 既不设 `TZ` 也不设 `LANG`，于是「国内机器」被误判成国外，
//! D23 定下的国内默认序（Temurin→Oracle→MS）就拿不到了。本机实测就是这个现象。
//!
//! 补法（按需做：环境变量已经给出答案的项不再探测；读不到就静默跳过）：
//!
//! | 平台 | 时区 | 语言 |
//! | --- | --- | --- |
//! | Windows | `tzutil /g` → `China Standard Time` | `reg query` 的 `LocaleName` → `zh-CN` |
//! | 其它 | 不补（Unix 一般都有 `LANG`，`/etc/localtime` 解析成本不划算） | 同左 |
//!
//! 两个纪律：①**不引依赖**——`tzutil` / `reg` 都是系统自带，`discover.rs` 早就有 `reg query`
//! 的先例；②**不做网络探测**——探测（google 可达性）仍由调用方决定开不开。

use crate::platform::child::quiet;

use super::region::{Signals, GREATER_CHINA_TIMEZONES};

/// Windows 时区显示名里能判成「大中华区」的关键词（`tzutil /g` 的输出形态）。
const GREATER_CHINA_ZONE_HINTS: &[&str] = &[
    "China Standard Time",
    "Taipei Standard Time",
    "Hong Kong Standard Time",
    "Ulaanbaatar",
];

/// 系统级信号（环境变量之外；读不到就是空信号）。
///
/// 本函数**无条件探测**（它是 [`detect_signals`] 的底层原语）。需要按环境变量省掉探测的
/// 调用方用 [`detect_signals`]。
#[must_use]
pub fn system_signals() -> Signals {
    if !cfg!(windows) {
        return Signals::default();
    }
    merge_system_signals(Signals::default(), windows_timezone, windows_locale)
}

/// 环境变量信号 + 系统级信号（系统级只补空缺，不覆盖环境变量）。
///
/// **按需探测**：环境变量已经给出时区时不再跑 `tzutil`；环境语言已经落在大中华区时不再跑
/// `reg query`（再追加一个 locale 不会改变 [`Signals::language_in_greater_china`] 的结论）。
#[must_use]
pub fn detect_signals() -> Signals {
    if !cfg!(windows) {
        return Signals::from_env();
    }
    merge_system_signals(Signals::from_env(), windows_timezone, windows_locale)
}

/// 把系统级信号并进已有信号：时区只补空缺，语言只追加。
///
/// 两个门控都**不改变判定结果**：
/// * 时区：原实现先取系统时区、再仅在环境时区空缺时采用，等价于「空缺时才探测」；
/// * 语言：判定只看 [`Signals::language_in_greater_china`]，它已经为真时追加任何 locale 都
///   不会把它变回假。
fn merge_system_signals(
    mut signals: Signals,
    timezone: impl FnOnce() -> Option<String>,
    locale: impl FnOnce() -> Option<String>,
) -> Signals {
    if signals.timezone.is_none() {
        if let Some(zone) = timezone() {
            if zone_in_greater_china(&zone) {
                // 折成 IANA 名，和 `Signals::from_env` 的取值空间保持一致。
                signals.timezone = Some("Asia/Shanghai".to_string());
            }
        }
    }
    if !signals.language_in_greater_china() {
        if let Some(locale) = locale() {
            if !signals.languages.contains(&locale) {
                signals.languages.push(locale);
            }
        }
    }
    signals
}

/// `tzutil /g` 的输出（失败为 `None`）。
#[must_use]
pub fn windows_timezone() -> Option<String> {
    let output = quiet("tzutil").arg("/g").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// 系统的 locale 名（`HKCU\Control Panel\International` 的 `LocaleName`）。
#[must_use]
pub fn windows_locale() -> Option<String> {
    let output = quiet("reg")
        .args([
            "query",
            "HKCU\\Control Panel\\International",
            "/v",
            "LocaleName",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    parse_reg_locale_name(&stdout)
}

/// 从 `reg query` 的输出里取 `LocaleName` 的值（`    LocaleName    REG_SZ    zh-CN`）。
#[must_use]
pub fn parse_reg_locale_name(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let line = line.trim();
        if !line.starts_with("LocaleName") {
            continue;
        }
        let value = line.rsplit("REG_SZ").next()?.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// Windows 时区显示名是否落在大中华区。
#[must_use]
pub fn zone_in_greater_china(zone: &str) -> bool {
    let zone = zone.trim();
    GREATER_CHINA_ZONE_HINTS
        .iter()
        .any(|hint| zone.eq_ignore_ascii_case(hint))
        || GREATER_CHINA_TIMEZONES
            .iter()
            .any(|known| known.eq_ignore_ascii_case(zone))
}

#[cfg(test)]
mod tests {
    use super::{
        detect_signals, merge_system_signals, parse_reg_locale_name, zone_in_greater_china,
    };
    use crate::download::region::{decide_from, Signals};

    #[test]
    fn windows_zone_names_map_to_the_greater_china_list() {
        assert!(zone_in_greater_china("China Standard Time"));
        assert!(zone_in_greater_china("Taipei Standard Time"));
        assert!(zone_in_greater_china("Asia/Shanghai"), "IANA 名同样要认");
        assert!(!zone_in_greater_china("Pacific Standard Time"));
        assert!(!zone_in_greater_china(""));
    }

    #[test]
    fn reg_output_yields_the_locale_name() {
        // 真机 `reg query "HKCU\Control Panel\International" /v LocaleName` 的形态。
        let stdout = "\r\nHKEY_CURRENT_USER\\Control Panel\\International\r\n    \
                      LocaleName    REG_SZ    zh-CN\r\n\r\n";
        assert_eq!(parse_reg_locale_name(stdout).as_deref(), Some("zh-CN"));
        assert_eq!(
            parse_reg_locale_name("    LocaleName    REG_SZ    \r\n"),
            None
        );
        assert_eq!(parse_reg_locale_name("没有这一行"), None);
    }

    #[test]
    fn detect_layers_system_signals_under_the_environment() {
        // 环境变量优先：这里能断言的只有「不 panic 且返回一个 Signals」，
        // 具体取值取决于跑测试的机器（CI 上没有 tzutil/reg 也要安静退化）。
        let signals = detect_signals();
        // 无论哪种情况，都不该凭空造出「大中华区」以外的时区值。
        if let Some(zone) = &signals.timezone {
            assert!(!zone.trim().is_empty());
        }
    }

    /// 门控等价性：同一组环境 / 系统输入，改前（无条件探测 + 合并）与改后（按需探测 + 合并）
    /// 必须得到同一个 [`RegionProfile`]。
    ///
    /// 抓得住：把 [`merge_system_signals`] 的两个门控删掉 ⇒ 下面 `tz_calls` / `locale_calls`
    /// 的断言红。**抓不住**：分类断言本身仍绿——分类只看最终的 `is_greater_china()`，这正是
    /// 「门控错了但分类没变」需要单独计数断言的原因。
    /// 抓不住：`windows_timezone` / `windows_locale` 的真实输出（那是系统命令，单测不跑）。
    #[test]
    fn gated_probes_keep_the_same_classification() {
        fn legacy_system(raw_tz: Option<&str>, raw_locale: Option<&str>) -> Signals {
            let timezone = match raw_tz {
                Some(zone) if zone_in_greater_china(zone) => Some("Asia/Shanghai".to_string()),
                _ => None,
            };
            let languages = raw_locale
                .map(|locale| vec![locale.to_string()])
                .unwrap_or_default();
            Signals {
                timezone,
                languages,
                ..Signals::default()
            }
        }

        fn legacy_merge(mut signals: Signals, system: Signals) -> Signals {
            if signals.timezone.is_none() {
                signals.timezone = system.timezone;
            }
            for language in system.languages {
                if !signals.languages.contains(&language) {
                    signals.languages.push(language);
                }
            }
            signals
        }

        #[derive(Clone, Copy)]
        struct Case {
            label: &'static str,
            env_timezone: Option<&'static str>,
            env_languages: &'static [&'static str],
            system_timezone: Option<&'static str>,
            system_locale: Option<&'static str>,
            probes_timezone: bool,
            probes_locale: bool,
        }

        let cases = [
            Case {
                label: "env tz 非大中华区 + 非中文，系统时区大中华区",
                env_timezone: Some("America/New_York"),
                env_languages: &["en-US"],
                system_timezone: Some("China Standard Time"),
                system_locale: Some("en-US"),
                probes_timezone: false,
                probes_locale: true,
            },
            Case {
                label: "env tz + 中文",
                env_timezone: Some("Asia/Shanghai"),
                env_languages: &["zh-CN"],
                system_timezone: Some("China Standard Time"),
                system_locale: Some("zh-CN"),
                probes_timezone: false,
                probes_locale: false,
            },
            Case {
                label: "env tz + 非中文",
                env_timezone: Some("America/New_York"),
                env_languages: &["en-US"],
                system_timezone: Some("China Standard Time"),
                system_locale: Some("zh-CN"),
                probes_timezone: false,
                probes_locale: true,
            },
            Case {
                label: "无 tz + 非中文，系统中文",
                env_timezone: None,
                env_languages: &["en-US"],
                system_timezone: Some("China Standard Time"),
                system_locale: Some("zh-CN"),
                probes_timezone: true,
                probes_locale: true,
            },
            Case {
                label: "无 tz + 中文，系统非大中华区",
                env_timezone: None,
                env_languages: &["zh-CN"],
                system_timezone: Some("Pacific Standard Time"),
                system_locale: Some("en-US"),
                probes_timezone: true,
                probes_locale: false,
            },
            Case {
                label: "无 tz + 非中文，系统非大中华区",
                env_timezone: None,
                env_languages: &["en-US"],
                system_timezone: Some("Pacific Standard Time"),
                system_locale: Some("en-US"),
                probes_timezone: true,
                probes_locale: true,
            },
            Case {
                label: "env tz + 非中文，系统无输出",
                env_timezone: Some("Asia/Shanghai"),
                env_languages: &["en-US"],
                system_timezone: None,
                system_locale: None,
                probes_timezone: false,
                probes_locale: true,
            },
        ];
        let now = 1_700_000_000_000;
        for case in &cases {
            let env = Signals {
                timezone: case.env_timezone.map(str::to_string),
                languages: case
                    .env_languages
                    .iter()
                    .map(|item| (*item).to_string())
                    .collect(),
                ..Signals::default()
            };

            let before = legacy_merge(
                env.clone(),
                legacy_system(case.system_timezone, case.system_locale),
            );

            let mut tz_calls = 0usize;
            let mut locale_calls = 0usize;
            let after = merge_system_signals(
                env,
                || {
                    tz_calls += 1;
                    case.system_timezone.map(str::to_string)
                },
                || {
                    locale_calls += 1;
                    case.system_locale.map(str::to_string)
                },
            );

            assert_eq!(
                tz_calls,
                usize::from(case.probes_timezone),
                "{}：时区探测次数",
                case.label
            );
            assert_eq!(
                locale_calls,
                usize::from(case.probes_locale),
                "{}：locale 探测次数",
                case.label
            );
            assert_eq!(
                decide_from(&before, now),
                decide_from(&after, now),
                "{}：分类必须不变",
                case.label
            );
        }
    }
}
