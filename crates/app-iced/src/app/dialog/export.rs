//! 失败卡片的三个动作：导出诊断包 / 打开文件夹 / 复制路径。
//!
//! 与 [`super`] 分开是因为职责不同：那边管**弹窗与事实**，这边管**把事实带出界面**。
//! 打包本体在 `unlucky_core::launch::crash_bundle`（脱敏、上限、清单都在那一处），
//! 本文件只负责「放哪、叫什么名字、怎么打开」。

use std::path::PathBuf;

use unlucky_core::launch::crash_bundle::{self, BundleEntry, BundleError, BundleSpec};
use unlucky_core::launch::crash_report::CrashReport;
use unlucky_i18n::catalog::{Catalog, Key};
use unlucky_i18n::Lang;
use unlucky_presenter::dto::Reason;

use crate::app::view::toast::render_reason;

/// 一次导出的结论（**成功也带事实**：路径、字节数、有没有文件被截断）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exported {
    /// 给用户看的那一句（已本地化）。
    pub text: String,
    /// 是否成功。
    pub ok: bool,
    /// 有几个文件被截断（`>0` 时界面要明说「证据是残的」）。
    pub truncated: usize,
}

/// 导出诊断包：打到「启动器日志目录 / exports / 一场一个文件名」。
///
/// 返回的那句话说清**落到哪、多少字节**（用户要的第一件事就是「文件在哪」）；
/// 有文件被截断时再补一句——别让用户以为包里的证据是完整的。
pub(crate) fn export(report: &CrashReport, lang: Lang) -> Exported {
    let catalog = Catalog::of(lang);
    let Some(logs) = &report.launcher_logs else {
        return Exported {
            text: catalog.render(
                Key::CrashDialogExportFailed,
                &[("error", "no launcher log dir")],
            ),
            ok: false,
            truncated: 0,
        };
    };
    let stamp =
        unlucky_core::launch::time::format_rfc3339_millis(unlucky_core::launch::time::now())
            .replace([':', '.', 'T'], "-")
            .trim_end_matches('Z')
            .to_string();
    let name = if report.session.is_empty() {
        &report.instance
    } else {
        &report.session
    };
    let target = crash_bundle::default_target_dir(logs).join(format!("crash-{name}-{stamp}.zip"));
    match crash_bundle::write_bundle(&spec_of(report), &target) {
        Ok(bundle) => {
            let mut text = catalog.render(
                Key::CrashDialogExportDone,
                &[
                    ("bytes", &bundle.bytes.to_string()),
                    ("path", &bundle.path.display().to_string()),
                ],
            );
            if bundle.truncated > 0 {
                text.push('\n');
                text.push_str(&catalog.render(
                    Key::CrashDialogExportTruncated,
                    &[("count", &bundle.truncated.to_string())],
                ));
            }
            Exported {
                text,
                ok: true,
                truncated: bundle.truncated,
            }
        }
        Err(error) => Exported {
            text: failed_text(catalog, &error),
            ok: false,
            truncated: 0,
        },
    }
}

/// 导出的失败句：`BundleError` 的 `effective_code()` + `args()` 投影成 [`Reason`]，再走与
/// Toast / 页内红字**同一条**渲染路（[`render_reason`]）。
///
/// `Reason.prose` 仍是 core 的 `Display` 中文旧句，但只当「码认不出」时的兜底与日志材料：
/// 四条码都已在接线表里，所以英文界面画的是英文句、中文界面画的是本目录的句子，旧原文不上屏。
fn failed_text(catalog: Catalog, error: &BundleError) -> String {
    let reason = Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    );
    let rendered = render_reason(catalog, &reason);
    catalog.render(Key::CrashDialogExportFailed, &[("error", &rendered)])
}

/// 现场 → 诊断包清单（**进包的东西必须与弹窗上列出的路径一致**）。
fn spec_of(report: &CrashReport) -> BundleSpec {
    let mut entries: Vec<BundleEntry> = Vec::new();
    let push = |entries: &mut Vec<BundleEntry>, group: &'static str, path: &std::path::Path| {
        if path.exists() {
            entries.push(BundleEntry::new(group, path));
        }
    };
    if let Some(logs) = &report.launcher_logs {
        push(&mut entries, "launcher", &logs.join("launcher.log"));
        push(&mut entries, "launcher", &logs.join("launcher.1.log"));
        push(&mut entries, "launcher", &logs.join("install.log"));
    }
    if let Some(session) = &report.session_log {
        // 源文件名就是会话 id：钉成 `session.jsonl`，包内名与清单名同时不再泄漏 id，
        // 也不会出现「清单写 <redacted:token> 而包里是原始 id」（r1 复审 P2-2）。
        if session.exists() {
            entries.push(BundleEntry::named("session", session, "session.jsonl"));
        }
    }
    for artifact in &report.artifacts {
        // `latest.log` 在下面单独收一次（它同时是扫描结果与固定项，重复收会变成两份）。
        if artifact.source != "latest_log" {
            push(&mut entries, "game", &artifact.path);
        }
    }
    if let Some(latest) = report.latest_log_path() {
        push(&mut entries, "game", &latest);
    }
    if let Some(json) = &report.version_json {
        push(&mut entries, "instance", json);
    }
    let mut secrets = vec![report.session.clone()];
    secrets.retain(|secret| !secret.is_empty());
    BundleSpec {
        instance: report.name.clone(),
        version: report.version.clone(),
        session: report.session.clone(),
        exit_code: report.exit_code,
        exit_type: report.exit_type.clone(),
        uptime_ms: report.uptime_ms,
        command: report.command.clone(),
        java: report.java.clone(),
        system: report.system.clone(),
        notes: report.note_lines(),
        missing: report.missing_lines(),
        entries,
        secrets,
        home: std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .ok()
            .map(PathBuf::from),
    }
}

/// 打开「日志文件夹」：有现场就开实例运行目录，否则开启动器日志目录。
///
/// 平台差异只在这里一处（`explorer` / `open` / `xdg-open`），不往业务代码里散写 `cfg`。
pub(crate) fn open_folder(report: &CrashReport, lang: Lang) -> String {
    let catalog = Catalog::of(lang);
    let target = report
        .run_dir
        .clone()
        .filter(|dir| dir.is_dir())
        .or_else(|| report.launcher_logs.clone().filter(|dir| dir.is_dir()));
    let Some(dir) = target else {
        return catalog.render(
            Key::CrashDialogOpenFailed,
            &[("error", "no folder on disk")],
        );
    };
    match open_dir(&dir) {
        Ok(()) => String::new(),
        Err(error) => catalog.render(Key::CrashDialogOpenFailed, &[("error", &error)]),
    }
}

/// 打开一个目录（M188：设置页/日志页的「打开日志文件夹」也走这里，**不再另写一套 `cfg`**）。
///
/// 失败文本带完整路径：调用方把它显示/记日志出来，用户至少能照着路径去找。
pub(crate) fn open_dir(dir: &std::path::Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("{}（目录不存在）", dir.display()));
    }
    spawn_opener(dir).map_err(|error| format!("{}（打开失败：{error}）", dir.display()))
}

/// 平台各自的「打开这个目录」实现。
///
/// ## 为什么这三处**至今**还是裸构造（M469 订正理由）
///
/// 这里原先写的是「`quiet` 的语义是把子进程的窗口抑制掉，用在这里是把目的本身抑制掉」——
/// **那句话是假的**。`quiet` 给的是 `CREATE_NO_WINDOW`，它只抑制**控制台**窗口（口径见
/// `crates/core/src/platform/child.rs` 的模块文档），管不到文件管理器自己的窗口：M386 把日志页
/// 迁到 `unlucky_core::platform::opener::open_dir`（**走 `quiet`**）之后实测，目录窗口照旧弹出。
///
/// 事实是两条：
///
/// 1. `explorer.exe` / `open` / `xdg-open` 都是 GUI 侧程序，由无控制台的 GUI 父进程 spawn 时本来
///    就不新建控制台 ⇒ 在这三处加 `quiet` **一个像素都不变**，它不解决任何问题。
/// 2. 同一件事已经有收敛实现：`unlucky_core::platform::opener::open_dir`（M235 搬的目录那一支）。
///    日志页 M386 已迁过去；**这三处还没迁**——那是待办，不是「故意不复用」。
///
/// 所以眼下保持裸构造的唯一理由是**那次迁移还没做**：`crates/core/tests/child_quiet_guard.rs` 的
/// `ALLOWED_ROLES` 把本文件钉在 `sites: Some(3)`，迁移与那张表必须同一次提交（否则守卫红）。
/// 别在这里添第四份实现，也别只改这三处中的一处。
#[cfg(target_os = "windows")]
fn spawn_opener(dir: &std::path::Path) -> Result<(), String> {
    // `explorer` 不用 shell：路径里的空格与 `&` 不会被当成命令分隔符。
    std::process::Command::new("explorer")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn spawn_opener(dir: &std::path::Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn spawn_opener(dir: &std::path::Path) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// 「复制路径」的一段文本（每条一行，标签 + 路径）。
pub(crate) fn paths_text(report: &CrashReport) -> String {
    report
        .path_lines()
        .into_iter()
        .map(|(label, path)| format!("{label}: {}", path.display()))
        .collect::<Vec<_>>()
        .join("\n")
}
