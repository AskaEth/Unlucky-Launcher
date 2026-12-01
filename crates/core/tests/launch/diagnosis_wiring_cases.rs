//! M622：生产收尾把五类信号接进诊断（M610 复核的 DIAG-01）。判据全部走**真启动 + 真收尾**
//! （shell 冒充 java）：
//!
//! 1. 磁盘信号（`logs/latest.log` / `crash-reports/*.txt`）里的规则现在能命中，证据来源就是
//!    那份文件——M622 之前生产挂的是 `NoopDiagnosis`，这些规则在 GUI/CLI 里永不命中；
//! 2. 三类磁盘信号全缺时，结论与「只喂 exit + stdout/stderr 尾窗」的今天**逐字节相同**
//!    （含 `exit.uptime_ms` 那个会话时长）：期望值由落盘事件流 + 尾窗口径独立重算，不复用
//!    挂钩的输入；
//! 3. 一类信号读不了（`crash-reports` 是个文件）只记进 `signals.errors`，诊断照常给出；
//! 4. 长会话的证据面与兜底一致：开局被挤出最后 2000 行的证据**不许**参与判断，尾窗内的照旧
//!    命中。
//!
//! 变异：默认挂钩改回 `NoopDiagnosis` ⇒ 第 1 条红在「latest.log 里的规则必须命中…」。

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use unlucky_core::diagnose::session::{conclude, RawFacts};

use crate::prelude::*;

/// 生产构造点：`Launcher::new`（不换挂钩）。
pub(crate) fn production_launcher(sessions_root: &Path) -> Launcher {
    let mut config = LauncherConfig::new(sessions_root);
    config.platform = PlatformCtx::new(OsFamily::Windows, "x86_64");
    config.process = ProcessConfig {
        graceful_stop: Duration::from_millis(200),
        ..ProcessConfig::default()
    };
    Launcher::new(config)
}

/// shell 冒充 java；`game_dir` 指到临时目录，natives 也落在那儿。
pub(crate) fn shell_request(script: &Path, run_dir: &Path) -> LaunchRequest {
    let (mut request, _ctx) = legacy_forge_request();
    #[cfg(windows)]
    {
        request.wrapper = vec![
            "cmd".to_string(),
            "/C".to_string(),
            script.display().to_string(),
        ];
    }
    #[cfg(not(windows))]
    {
        // 走 `sh <脚本>`，不是 `sh -c <脚本>`：`fixture_script` 用 `fs::write` 落盘，
        // 没有执行位（0644），`-c` 会把路径当命令去 exec ⇒「Permission denied」/退出码 126，
        // 进程根本没起来（Linux CI 上这四条就是死在这里）。`sh <路径>` 是让 sh 自己去读脚本，
        // 不 exec；路径是独立 argv 元素（`args_table` 原样入参），带空格也不会被拆开。
        request.wrapper = vec!["/bin/sh".to_string(), script.display().to_string()];
    }
    request.java = JavaSelection::new("fake-java", 17, 64);
    request.manifest.legacy_arguments = None;
    request.dirs.game_dir = run_dir.to_path_buf();
    request.dirs.natives_dir = run_dir.join("natives");
    request.user.jvm = Vec::new();
    request.user.game = Vec::new();
    request
}

/// 写一个启动夹具脚本（子进程 cwd = `run_dir`，所以脚本里的相对路径都落在 run 目录里）。
pub(crate) fn fixture_script(dir: &Path, body: &str) -> std::path::PathBuf {
    #[cfg(windows)]
    let (file, head) = (dir.join("fixture.bat"), "@echo off\r\n");
    #[cfg(not(windows))]
    let (file, head) = (dir.join("fixture.sh"), "#!/bin/sh\n");
    std::fs::write(&file, format!("{head}{body}")).expect("写启动夹具");
    file
}

/// 库里 `diagnosis` 事件的 payload（用户实际看到的那一份）。
pub(crate) fn stored_diagnosis(handle: &SessionHandle) -> Option<Value> {
    read_events(&handle.log_path)
        .into_iter()
        .rfind(|event| event["kind"] == "diagnosis")
        .map(|event| event["payload"].clone())
}

pub(crate) fn candidate_ids(payload: &Value) -> Vec<String> {
    payload["candidates"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn strings_at(payload: &Value, path: &str) -> Vec<String> {
    payload
        .pointer(path)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 尾窗容量（口径在 `launch/session/raw_window.rs`：最后 2000 行，不含 retained）。
const WINDOW: usize = 2000;

/// **M622 之前兜底路径的独立期望**：从落盘事件流取证据（最后 2000 行 + 全量错误计数 +
/// `session_end.duration_ms` + `exit.code`），交给公共 `conclude`（兜底用的就是它）。
///
/// 刻意不复用挂钩的输入（那样只证明「挂钩 = 挂钩」）：时长取 `session_end.duration_ms`，
/// 不是 `handle.uptime_ms`（进程存活）。
pub(crate) fn exit_only_record(handle: &SessionHandle) -> Option<Value> {
    let events = read_events(&handle.log_path);
    let duration_ms = events
        .iter()
        .rfind(|event| event["kind"] == "session_end")
        .and_then(|event| event.pointer("/payload/duration_ms"))
        .and_then(Value::as_u64)
        .expect("会话里应有带 duration_ms 的 session_end");
    let exit_code = events
        .iter()
        .rfind(|event| event["kind"] == "exit")
        .and_then(|event| event.pointer("/payload/code"))
        .and_then(Value::as_i64)
        .map(|code| code as i32);
    let mut lines: Vec<(bool, String)> = Vec::new();
    let mut errors = 0u32;
    for event in &events {
        let kind = event
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if kind != "stdout" && kind != "stderr" {
            continue;
        }
        let Some(text) = event.pointer("/payload/line").and_then(Value::as_str) else {
            continue;
        };
        if event.pointer("/payload/level").and_then(Value::as_str) == Some("error") {
            errors = errors.saturating_add(1);
        }
        lines.push((kind == "stderr", text.to_string()));
    }
    let start = lines.len().saturating_sub(WINDOW);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    for (is_stderr, text) in &lines[start..] {
        if *is_stderr {
            stderr.push(text.clone());
        } else {
            stdout.push(text.clone());
        }
    }
    let facts = RawFacts {
        exit_code,
        duration_ms,
        error_lines: errors,
        stdout: &stdout,
        stderr: &stderr,
    };
    conclude(&facts)
}

/// 会话时长（`session_end.duration_ms`）：旧兜底算 exit-only 消费的就是这个值。
fn session_end_duration(handle: &SessionHandle) -> u64 {
    read_events(&handle.log_path)
        .into_iter()
        .rfind(|event| event["kind"] == "session_end")
        .and_then(|event| {
            event
                .pointer("/payload/duration_ms")
                .and_then(Value::as_u64)
        })
        .expect("会话里应有带 duration_ms 的 session_end")
}

pub(crate) fn without_signals(payload: &Value) -> Value {
    let mut copy = payload.clone();
    if let Some(object) = copy.as_object_mut() {
        object.remove("signals");
    }
    copy
}

/// 第 1 条：latest.log 与 crash-report 的规则命中，证据来源是那份文件。
#[test]
fn a_real_finish_hits_the_latest_log_and_crash_report_rules() {
    let sessions = temp_sessions_root("diagwire-disk");
    let run_dir = temp_dir("diagwire-disk-run");
    // 两个文件都由「游戏」在运行期写：与真崩溃时的形态一致（mtime 落在时间窗里）。
    #[cfg(windows)]
    let body = "mkdir logs\r\nmkdir crash-reports\r\n\
                echo The driver does not appear to support OpenGL> logs\\latest.log\r\n\
                echo java.lang.NoSuchMethodError: net.example.Gone> crash-reports\\crash-m622.txt\r\n\
                exit /B 1\r\n";
    #[cfg(not(windows))]
    let body = "mkdir -p logs crash-reports\n\
                echo 'The driver does not appear to support OpenGL' > logs/latest.log\n\
                echo 'java.lang.NoSuchMethodError: net.example.Gone' > crash-reports/crash-m622.txt\n\
                exit 1\n";
    let script = fixture_script(&run_dir, body);

    let handle = production_launcher(&sessions)
        .launch(&shell_request(&script, &run_dir))
        .expect("启动应成功");
    // 变异（默认挂钩改回 `NoopDiagnosis`）就红在这里：stdout 一行都没有，兜底路径也凑不出
    // 结论 ⇒ 整个 `diagnosis` 事件都不存在，latest.log 里的规则不可能命中。
    let Some(payload) = stored_diagnosis(&handle) else {
        panic!(
            "latest.log 里的规则必须命中：会话里没有 diagnosis 事件（{}）",
            handle.log_path.display()
        );
    };
    let ids = candidate_ids(&payload);
    assert!(
        ids.iter().any(|id| id == "graphics.opengl_not_supported"),
        "latest.log 里的规则必须命中（M622 之前不命中）：{ids:?}\n{payload:#}"
    );
    assert!(
        ids.iter().any(|id| id == "integrity.no_such_method"),
        "crash-report 里的规则必须命中：{ids:?}\n{payload:#}"
    );

    let evidence: Vec<String> = payload["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|item| strings_at(item, "/evidence"))
        .collect();
    assert!(
        evidence.iter().any(|line| line.starts_with("latest_log:")),
        "latest.log 的证据来源必须是 latest_log：{evidence:?}"
    );
    assert!(
        evidence
            .iter()
            .any(|line| line.starts_with("crash_report:")),
        "crash-report 的证据来源必须是 crash_report：{evidence:?}"
    );

    let collected = strings_at(&payload, "/signals/collected");
    for kind in ["exit", "log", "crash_report"] {
        assert!(
            collected.iter().any(|item| item == kind),
            "signals.collected 应含 {kind}：{collected:?}"
        );
    }
    let sources = strings_at(&payload, "/signals/sources");
    assert!(
        sources.iter().any(|path| path.ends_with("latest.log")),
        "signals.sources 应记下读过的 latest.log：{sources:?}"
    );
}

/// 第 2 条（回归护栏）：三类磁盘信号全缺 ⇒ 与今天一模一样的 exit-only 结论。
#[test]
fn a_finish_without_signal_files_keeps_the_exit_only_diagnosis() {
    let sessions = temp_sessions_root("diagwire-exit-only");
    let run_dir = temp_dir("diagwire-exit-only-run");
    #[cfg(windows)]
    let body = "echo java.lang.OutOfMemoryError: Java heap space\r\nexit /B 1\r\n";
    #[cfg(not(windows))]
    let body = "echo 'java.lang.OutOfMemoryError: Java heap space'\nexit 1\n";
    let script = fixture_script(&run_dir, body);

    let handle = production_launcher(&sessions)
        .launch(&shell_request(&script, &run_dir))
        .expect("启动应成功");
    let payload = stored_diagnosis(&handle).expect("这一局应有 diagnosis 事件");

    // 挂钩确实跑过（`signals` 段是它写的）：这条断言把「由兜底路径补出来」排除在外。
    let missing = strings_at(&payload, "/signals/missing");
    for kind in ["crash_report", "hs_err"] {
        assert!(
            missing.iter().any(|item| item == kind),
            "signals.missing 应标出缺失的 {kind}：{missing:?}"
        );
    }
    assert!(
        strings_at(&payload, "/signals/sources").is_empty(),
        "这一局不该读到任何磁盘信号：{payload:#}"
    );

    let expected = exit_only_record(&handle).expect("兜底路径也该给出结论");
    assert_eq!(
        without_signals(&payload),
        expected,
        "信号全缺时的结论必须与 M622 之前的 exit-only 逐字节相同"
    );
    // 时长同源（r1/r2 漏过的那个轴）：诊断里的会话时长 = `session_end.duration_ms`，
    // 不是进程存活 `handle.uptime_ms`。
    assert_eq!(
        payload["exit"]["uptime_ms"].as_u64(),
        Some(session_end_duration(&handle)),
        "诊断里的会话时长必须与会话记录同值：{payload:#}"
    );
    let ids = candidate_ids(&payload);
    assert!(
        ids.iter().any(|id| id == "memory.out_of_memory"),
        "stdout 上的规则仍应命中：{ids:?}"
    );
}

/// 第 3 条：一类信号读不了（`crash-reports` 是个文件）只降级，不拖垮诊断。
#[test]
fn a_broken_signal_path_degrades_without_changing_the_diagnosis() {
    let sessions = temp_sessions_root("diagwire-degraded");
    let run_dir = temp_dir("diagwire-degraded-run");
    std::fs::write(run_dir.join("crash-reports"), b"not a directory").expect("写占位文件");
    #[cfg(windows)]
    let body = "echo java.lang.OutOfMemoryError: Java heap space\r\nexit /B 1\r\n";
    #[cfg(not(windows))]
    let body = "echo 'java.lang.OutOfMemoryError: Java heap space'\nexit 1\n";
    let script = fixture_script(&run_dir, body);

    let handle = production_launcher(&sessions)
        .launch(&shell_request(&script, &run_dir))
        .expect("启动应成功");
    let payload = stored_diagnosis(&handle).expect("这一局应有 diagnosis 事件");

    let errors = strings_at(&payload, "/signals/errors");
    assert!(
        errors.iter().any(|line| line.contains("crash_report")),
        "读不了的 crash-reports 必须如实记进 signals.errors：{errors:?}"
    );
    assert!(
        strings_at(&payload, "/signals/missing")
            .iter()
            .any(|item| item == "crash_report"),
        "没采到的类要在 missing 里标出来：{payload:#}"
    );
    assert_eq!(
        without_signals(&payload),
        exit_only_record(&handle).expect("兜底路径也该给出结论"),
        "一类信号失败时诊断必须退回 exit-only，而不是整体失败/消失"
    );
}
