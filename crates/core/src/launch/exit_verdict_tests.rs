//! M588：正常关窗不许被日志里的 ERROR 行说成「启动失败」。
//!
//! 表驱动四类输入（任务书 D1~D4）+ 四条对照。每条都写清「抓得住什么 / 抓不住什么」：
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | ① 有窗口 + 0 + ERROR | 正常关窗里的 401 / 无音频设备 ERROR 行不再触发静默失败 | 硬崩溃（由 ⑤ 兜） |
//! | ② 有窗口 + 0 + 零输出 | 成功不依赖「有输出」 | 真静默失败（由 ③ 兜） |
//! | ③ 无窗口 + 0 | 窗口从未出现就是静默失败（哪怕跑了很久、没输出） | 日志启发式假阴（日志被静音的游戏会被误报） |
//! | ④ 有窗口 + 1 | 窗口出现过也不能把非 0 退出洗成成功 | 具体崩溃原因（那是诊断引擎的事） |
//! | ⑤ 有窗口 + 0 + panic | 硬崩溃信号不被「窗口 + 0」放过 | `hs_err` 文件（这里只认日志里的转储头） |
//! | ⑥ 无窗口证据(None) + 0 + ERROR | 离线/测试构造沿用旧判据 | 真实启动永远给 `Some`，走不到这条 |
//! | ⑦ 无窗口证据(None) + 0 + 零输出 | `None` 不等于「没窗口」 | 同上 |
//! | ⑧ 有窗口 + 秒退 0 | 「秒退仍要报」优先于窗口证据 | 真·两秒正常游玩会被误报 |
//!
//! 两个变异：
//! - **删 `window_detected` 条件**（把 `ran` 恒置 `false`）⇒ ① 红：它退回
//!   `error_output` 分支，ERROR 行一出现就判静默失败；
//! - **新分支恒不命中**（把 `window_missing` 从 `Some` 条件里删掉）⇒ ③ 红：无窗口 + 0
//!   且无输出时落回 `None`，与「静默失败」的期望相反。

use crate::launch::exit_analysis::{analyze, ExitSignals, ExitType};
use crate::launch::pump::{LogLine, Stream};

fn error_line(text: &str) -> LogLine {
    LogLine::new(Stream::Stderr, text)
}

struct Case {
    name: &'static str,
    window: Option<bool>,
    code: i32,
    uptime_ms: u64,
    lines: &'static [&'static str],
    exit: ExitType,
    silent: bool,
    window_missing: bool,
    hard_crash: bool,
}

const CASES: &[Case] = &[
    // ① T10 实机形态：401 与无音频设备各打一条 ERROR，游戏正常关窗。
    Case {
        name: "① 有窗口 + 退出 0 + 含 ERROR 行 ⇒ 成功",
        window: Some(true),
        code: 0,
        uptime_ms: 40_400,
        lines: &[
            "[Render thread/ERROR]: Failed to authenticate: 401 Unauthorized",
            "[Render thread/ERROR]: Failed to open audio device",
        ],
        exit: ExitType::Normal,
        silent: false,
        window_missing: false,
        hard_crash: false,
    },
    // ② 窗口见过就够了：没有一行输出也仍是成功。
    Case {
        name: "② 有窗口 + 退出 0 + 无任何输出 ⇒ 仍成功",
        window: Some(true),
        code: 0,
        uptime_ms: 40_400,
        lines: &[],
        exit: ExitType::Normal,
        silent: false,
        window_missing: false,
        hard_crash: false,
    },
    // ③ 整场没见过窗口：这才是「没起来」。
    Case {
        name: "③ 无窗口 + 退出 0 ⇒ 静默失败",
        window: Some(false),
        code: 0,
        uptime_ms: 40_400,
        lines: &[],
        exit: ExitType::Normal,
        silent: true,
        window_missing: true,
        hard_crash: false,
    },
    // ④ 非 0 退出：窗口出现过也救不回来。
    Case {
        name: "④ 有窗口 + 退出 1 ⇒ 失败",
        window: Some(true),
        code: 1,
        uptime_ms: 40_400,
        lines: &[],
        exit: ExitType::ApplicationError,
        silent: false,
        window_missing: false,
        hard_crash: false,
    },
    // ⑤ 硬崩溃信号：不许被「窗口 + 0」放过（任务书：别把 ERROR 行整体排除）。
    Case {
        name: "⑤ 有窗口 + 退出 0 + panic ⇒ 仍是失败",
        window: Some(true),
        code: 0,
        uptime_ms: 40_400,
        lines: &["[main/ERROR]: panicked at 'attempt to subtract with overflow'"],
        exit: ExitType::Normal,
        silent: true,
        window_missing: false,
        hard_crash: true,
    },
    // ⑥ 没有窗口检测证据时沿用旧判据：错误输出仍算静默失败。
    Case {
        name: "⑥ 无窗口证据 + 退出 0 + ERROR ⇒ 沿用旧判据",
        window: None,
        code: 0,
        uptime_ms: 40_400,
        lines: &["java.lang.RuntimeException: mixin apply failed"],
        exit: ExitType::Normal,
        silent: true,
        window_missing: false,
        hard_crash: false,
    },
    // ⑦ `None` 不能当成「没窗口」：干净的长跑保持成功。
    Case {
        name: "⑦ 无窗口证据 + 退出 0 + 零输出 ⇒ 成功",
        window: None,
        code: 0,
        uptime_ms: 40_400,
        lines: &[],
        exit: ExitType::Normal,
        silent: false,
        window_missing: false,
        hard_crash: false,
    },
    // ⑧ 秒退仍要报：任务书明写「真静默失败（无窗口 / 秒退 / 非零退出）仍要报」。
    //    窗口启发式命中过不等于窗口真的来过，所以存活阈值优先于窗口证据。
    Case {
        name: "⑧ 有窗口 + 2 秒退出 0 ⇒ 仍报静默失败（秒退）",
        window: Some(true),
        code: 0,
        uptime_ms: 2_000,
        lines: &[],
        exit: ExitType::Normal,
        silent: true,
        window_missing: false,
        hard_crash: false,
    },
];

#[test]
fn the_launch_verdict_table() {
    for case in CASES {
        let lines: Vec<LogLine> = case.lines.iter().map(|text| error_line(text)).collect();
        let mut signals = ExitSignals::new(case.code, case.uptime_ms, &lines);
        signals.is_posix = true;
        signals.window_detected = case.window;
        let analysis = analyze(&signals);

        assert_eq!(analysis.exit_type, case.exit, "{}：exit_type", case.name);
        assert_eq!(
            analysis.silent_failure.is_some(),
            case.silent,
            "{}：silent_failure 实际 {:?}",
            case.name,
            analysis.silent_failure
        );
        if case.silent {
            let silent = analysis.silent_failure.expect("上面断言过 is_some");
            assert_eq!(silent.window_missing, case.window_missing, "{}", case.name);
            assert_eq!(silent.hard_crash, case.hard_crash, "{}", case.name);
            assert!(analysis.needs_diagnosis, "{} 必须进诊断流水线", case.name);
        }
    }
}

#[test]
fn silent_failure_describes_the_window_evidence() {
    let lines: Vec<LogLine> = Vec::new();
    let mut signals = ExitSignals::new(0, 40_400, &lines);
    signals.window_detected = Some(false);
    let silent = analyze(&signals).silent_failure.expect("无窗口应静默失败");
    assert!(
        silent.describe().contains("窗口从未出现"),
        "{}",
        silent.describe()
    );

    let panicked = [error_line("An error report file ... hs_err_pid4242.log")];
    let mut signals = ExitSignals::new(0, 40_400, &panicked);
    signals.window_detected = Some(true);
    let silent = analyze(&signals)
        .silent_failure
        .expect("hs_err 是硬崩溃信号");
    assert!(silent.hard_crash);
    assert!(
        silent.describe().contains("致命崩溃信号"),
        "{}",
        silent.describe()
    );
}
