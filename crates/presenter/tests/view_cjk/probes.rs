//! N2 守门（`view_cjk.rs`）的**探针与夹具**：从 `view_cjk.rs` 拆出来（M392）。
//!
//! 为什么要拆：白名单在 M392 从 3 条 `Diagnosis.*` 降到 1 条具名透传之后，探针要覆盖的新字段
//! 变多（`cause_key` / `severity` / `groups` / `system_text`），`view_cjk.rs` 一路长到 465 行，
//! 撞上了全仓 400 行红线（`.github/workflows/guards.yml` 的 `file-size` job 按 `git ls-files` 判）。
//!
//! 拆的缝是「**造探针**」和「**断言**」：本文件只造（类型、判据、夹具），`view_cjk.rs` 只断言。
//! 判据 `is_cjk` 留在 `view_cjk.rs`（它有一条自己的边界用例），本文件用 `super::is_cjk`。

use std::collections::BTreeMap;

use unlucky_presenter::dto::{
    Diagnosis, DiagnosisReport, DiagnosisSeverity, LaunchFailureStage, LaunchFailureView, LogLevel,
    LogLine, LogOutcome, LogSession, NoticeLevel, NoticeView, VersionKind, VersionSummary,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::is_cjk;

/// 一条上屏字符串的探针。
pub(super) struct Probe {
    /// 具名字段（`<类型>.<字段>`），白名单按它匹配。
    field: &'static str,
    /// 实际要检查的文本（拿走所有权：夹具在函数里造，探针要活得比它久）。
    text: String,
}

/// 判定：返回所有「含 CJK 且不在白名单里」的字段（`(字段, 首个 CJK 字符)`）。
///
/// 白名单作为参数传进来是**故意的**：红样本用例要能传一份空白名单，证明判据本身会红。
pub(super) fn violations(probes: &[Probe], allowed: &[&str]) -> Vec<(&'static str, char)> {
    let mut found = Vec::new();
    for probe in probes {
        if allowed.contains(&probe.field) {
            continue;
        }
        if let Some(ch) = probe.text.chars().find(|ch| is_cjk(*ch)) {
            found.push((probe.field, ch));
        }
    }
    found
}

/// 一条 `DiagnosisReport` 的探针（**穷尽解构**：`Diagnosis` 加字段时这里编译不过 ⇒ 逼一次判断）。
pub(super) fn diagnosis_probes(report: &DiagnosisReport) -> Vec<Probe> {
    let DiagnosisReport { session, diagnosis } = report;
    let Diagnosis {
        rule,
        cause_key,
        severity,
        confidence: _,
        groups,
        system_text,
        fix,
    } = diagnosis;
    let mut probes = vec![
        Probe {
            field: "DiagnosisReport.session",
            text: session.to_string(),
        },
        Probe {
            field: "Diagnosis.rule",
            text: rule.to_string(),
        },
        Probe {
            field: "Diagnosis.cause_key",
            text: cause_key.to_string(),
        },
        Probe {
            field: "Diagnosis.severity",
            text: severity.as_str().to_string(),
        },
        Probe {
            field: "Diagnosis.groups",
            text: groups
                .iter()
                .flat_map(|(key, value)| [key.clone(), value.clone()])
                .collect::<Vec<String>>()
                .join(" "),
        },
    ];
    if let Some(system_text) = system_text {
        probes.push(Probe {
            field: "Diagnosis.system_text",
            text: system_text.to_string(),
        });
    }
    if let Some(fix) = fix {
        probes.push(Probe {
            field: "Diagnosis.fix",
            text: fix.to_string(),
        });
    }
    probes
}

/// 一条**内置结论**（`signal.*`，目录里没有条目）：`system_text` 是 core 拼好的中文句子。
///
/// 故意用真规则的措辞（`signal.silent_failure` 那条），而不是 `"中文"` 这种假样本——
/// 假样本证明不了「今天真的会红」。
pub(super) fn chinese_diagnosis() -> DiagnosisReport {
    DiagnosisReport {
        session: "2026-11-18T10-00-00-abc123".to_string(),
        diagnosis: Diagnosis {
            rule: "signal.silent_failure".to_string(),
            cause_key: "diagnose.cause.signal.silent_failure".to_string(),
            severity: DiagnosisSeverity::Warning,
            confidence: 40,
            groups: BTreeMap::new(),
            system_text: Some(
                "退出码为 0 但疑似静默失败（3 条错误行）：游戏可能刚起来就被 mod 异常终止"
                    .to_string(),
            ),
            fix: Some("diagnostics.report".to_string()),
        },
    }
}

/// 一条**规则结论**（`graphics.*`，目录里有条目）：英文/机器串，`system_text` 也留中文
/// —— 它只是 core 的原话备份，界面在目录命中时**不画**它。
pub(super) fn rule_diagnosis() -> DiagnosisReport {
    DiagnosisReport {
        session: "2026-11-18T10-05-00-def456".to_string(),
        diagnosis: Diagnosis {
            rule: "integrity.unsatisfied_link".to_string(),
            cause_key: "diagnose.cause.integrity.unsatisfied_link".to_string(),
            severity: DiagnosisSeverity::Critical,
            confidence: 85,
            groups: BTreeMap::from([("name".to_string(), "lwjgl_opengl.dll".to_string())]),
            system_text: Some("找不到原生库（natives）：lwjgl_opengl.dll 没解压出来".to_string()),
            fix: Some("component.reinstall".to_string()),
        },
    }
}

/// 全绿的夹具：每个被守字段都是英文/机器串（白名单之外的字段一律不许有 CJK）。
pub(super) fn clean_probes() -> Vec<Probe> {
    // M681：与生产同一个形状——失败页要画的那一份住在 `reason`（码 + 参数），`detail` 只是回退/取证。
    let launch = LaunchFailureView::with_reason(
        LaunchFailureStage::Spawn,
        "The system cannot find the file specified. (os error 2)",
        unlucky_presenter::dto::launch_failure_reason(
            unlucky_presenter::dto::LAUNCH_FAILURE_SPAWN_CODE,
            vec![(
                "error",
                "The system cannot find the file specified. (os error 2)".to_string(),
            )],
        ),
    );
    let LaunchFailureView {
        stage: _,
        detail,
        reason,
    } = &launch;
    let reason = reason.as_ref().expect("夹具必须带 reason");
    let reason_code = reason.code.clone().unwrap_or_default();
    let reason_args = reason
        .args
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join(";");
    let session = LogSession {
        id: "2026-11-18T10-00-00-abc123".to_string(),
        instance: "survival".to_string(),
        when: "11-18 10:00".to_string(),
        outcome: LogOutcome::Ok,
        // M608：新加的位（不是字符串字段，探针只要穷尽解构就行）。
        stopped: false,
        terminated_externally: false,
        running: false,
        duration_secs: 42,
    };
    let LogSession {
        id,
        instance,
        when,
        outcome: _,
        stopped: _,
        terminated_externally: _,
        running: _,
        duration_secs: _,
    } = &session;
    let line = LogLine {
        text: "[10:00:01] [main/INFO]: Loading Minecraft 1.20.4".to_string(),
        level: LogLevel::Info,
    };
    let LogLine { text, level: _ } = &line;
    let version = VersionSummary {
        id: "1.20.4".to_string(),
        kind: VersionKind::Release,
        released: "2023-12-07".to_string(),
        installed: false,
    };
    let VersionSummary {
        id: version_id,
        kind: _,
        released,
        installed: _,
    } = &version;
    let toast = Toast {
        id: 1,
        // M475：`key` / `args` 也要进探针——它们是**新长出来的**两条过界通道，`view_cjk` 的白名单
        // 里没有（也不该有）它们的条目 ⇒ 任何一条带上中文就红。这里用的正是崩密导入的形状。
        key: Some(unlucky_presenter::toast::CRASH_NOT_FOUND_CODE.to_string()),
        args: vec![("name".to_string(), "hs_err_pid1.log".to_string())],
        ..Toast::text_only(ToastKind::Info, "Installing Fabric 0.16.5")
    };
    let Toast {
        text: toast_text,
        key: toast_key,
        args: toast_args,
        ..
    } = &toast;
    // M673：与生产同一个形状（标题落稳定码，`key` 落同一码）。
    let notice = NoticeView::keyed(
        "isolation-switched",
        NoticeLevel::Warn,
        unlucky_presenter::dto::ISOLATION_SWITCHED_CODE,
        Vec::new(),
        "This instance now runs in its own game directory.",
    );
    let NoticeView {
        id: notice_id,
        level: _,
        title,
        body,
        key: notice_key,
        args: notice_args,
    } = &notice;

    vec![
        Probe {
            field: "LaunchFailureView.detail",
            text: detail.to_string(),
        },
        // M681：`reason` 是 9 句启动失败句键化后的过界通道；白名单里没有它（带中文就红）。
        Probe {
            field: "LaunchFailureView.reason.code",
            text: reason_code,
        },
        Probe {
            field: "LaunchFailureView.reason.prose",
            text: reason.prose.clone(),
        },
        Probe {
            field: "LaunchFailureView.reason.args",
            text: reason_args,
        },
        Probe {
            field: "LogSession.id",
            text: id.to_string(),
        },
        Probe {
            field: "LogSession.instance",
            text: instance.to_string(),
        },
        Probe {
            field: "LogSession.when",
            text: when.to_string(),
        },
        Probe {
            field: "LogLine.text",
            text: text.to_string(),
        },
        Probe {
            field: "VersionSummary.id",
            text: version_id.to_string(),
        },
        Probe {
            field: "VersionSummary.released",
            text: released.to_string(),
        },
        Probe {
            field: "Toast.text",
            text: toast_text.to_string(),
        },
        Probe {
            field: "Toast.key",
            text: toast_key.clone().unwrap_or_default(),
        },
        Probe {
            field: "Toast.args",
            text: toast_args
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join(";"),
        },
        Probe {
            field: "NoticeView.id",
            text: notice_id.to_string(),
        },
        Probe {
            field: "NoticeView.title",
            text: title.to_string(),
        },
        Probe {
            field: "NoticeView.body",
            text: body.to_string(),
        },
        // M673：`key` / `args` 是新的过界通道，白名单里**没有**它们（带中文就红）。
        Probe {
            field: "NoticeView.key",
            text: notice_key.clone().unwrap_or_default(),
        },
        Probe {
            field: "NoticeView.args",
            text: notice_args
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join(";"),
        },
    ]
}
