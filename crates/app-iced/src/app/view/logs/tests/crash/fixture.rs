//! M645 崩溃窗用例的**真盘夹具**与共用 helper。
//!
//! 夹具走生产同一套落点（`HostEnv::at_data_root` → `<root>/.ULL/logs`），事件行格式与
//! `host::logs` 的读取侧逐字对应：`payload.line` 是展示行，最后一条 `kind=="diagnosis"` 是
//! 落盘结论。App 用 `Options { data_dir }` 走生产同一条 `crash_logs_env`。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{
    AppEvent, CoreEvent, Diagnosis, DiagnosisReport, DiagnosisSeverity, LaunchFinished,
    LiveLogBatch, LogLevel, LogLine, LogOutcome, LogSession,
};
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::state::AppState;

use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

pub(super) const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// A 与 B 是**两场不同的会话**：一条用例里页面看其中一场，崩的是另一场。
pub(super) const A: &str = "s-m645-a";
pub(super) const B: &str = "s-m645-b";

/// 临时数据根（Drop 时删掉；label 带 pid，避免并行用例互相删）。
pub(super) struct TempRoot(PathBuf);

impl TempRoot {
    pub(super) fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ull-m645-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时根");
        Self(dir)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 一条落盘诊断事件（格式 = `diagnosis::stored` 读的那一种）。
fn diagnosis_event(rule: &str) -> String {
    format!(
        "{{\"kind\":\"diagnosis\",\"payload\":{{\"candidates\":[{{\"id\":\"{rule}\",\
         \"message\":\"{rule} 的系统原话\",\"message_key\":\"diagnose.cause.{rule}\",\
         \"confidence\":0.9,\"severity\":\"critical\"}}]}}}}\n"
    )
}

/// 写一场会话的索引条目与事件流（返回事件流路径）。
fn seed_raw(root: &Path, id: &str, body: &str) -> PathBuf {
    use unlucky_core::launch::session_index::{self, SessionIndexEntry};

    let env = unlucky_presenter::host::HostEnv::at_data_root(root);
    let index = session_index::index_path(&env.sessions_root());
    let entry = SessionIndexEntry {
        session_id: id.to_string(),
        instance_id: "dev".to_string(),
        instance_name: "演示实例".to_string(),
        started_at: "2026-12-01T10:00:00.000Z".to_string(),
        ended_at: "2026-12-01T10:01:00.000Z".to_string(),
        duration_ms: 60_000,
        exit_code: Some(1),
        exit_type: Some("application_error".to_string()),
        log_path: format!("game/{id}.jsonl"),
        ..SessionIndexEntry::default()
    };
    session_index::append(&index, &entry).expect("写索引");

    let file = env.sessions_root().join(format!("game/{id}.jsonl"));
    std::fs::create_dir_all(file.parent().expect("父目录")).expect("建会话目录");
    std::fs::write(&file, body).expect("写事件流");
    file
}

/// 在临时数据根里写一场**历史会话**：真 JSONL（若干行 + 一条落盘诊断）。
pub(super) fn seed_session(root: &Path, id: &str, texts: &[&str], rule: &str) -> PathBuf {
    let mut body = String::new();
    for text in texts {
        body.push_str(&format!(
            "{{\"kind\":\"stdout\",\"payload\":{{\"line\":\"{text}\"}}}}\n"
        ));
    }
    body.push_str(&diagnosis_event(rule));
    seed_raw(root, id, &body)
}

/// 很大的会话（慢读夹具）：每行约 100 B，整份约 8 MB（`80_000` 行时）。
///
/// 为什么用大文件而不是 sleep 注入：这条用例要抓的是「**UI 线程上没有读**」——只要读还在
/// UI 线程上，这份 JSONL 的 `read_to_string` + 逐行 `serde_json` 不可能在开窗那一拍内跑完。
pub(super) fn seed_big_session(root: &Path, id: &str, lines: usize, marker: &str) {
    let mut body = String::with_capacity(lines * 100 + 200);
    for index in 0..lines {
        body.push_str(&format!(
            "{{\"kind\":\"stdout\",\"payload\":{{\"line\":\"[B] 崩溃现场 {index:06} · 一些填充文本让整份足够大\"}}}}\n"
        ));
    }
    body.push_str(&format!(
        "{{\"kind\":\"stdout\",\"payload\":{{\"line\":\"{marker}\"}}}}\n"
    ));
    body.push_str(&diagnosis_event("graphics.opengl_not_supported"));
    seed_raw(root, id, &body);
}

/// 与线上同一条代理：钉了数据根的 App（mock 后端、内存桥——崩溃窗的**读盘**只认数据根）。
pub(super) fn app_at(root: &Path) -> App {
    App::with_presenter(
        Options {
            data_dir: Some(root.to_path_buf()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    )
}

fn live_line(text: &str) -> LogLine {
    LogLine {
        text: text.to_string(),
        level: LogLevel::Info,
    }
}

/// 一条实时批次（与真 host 的 `LogAppended` 同形）：页面身份跟着它落到这一场。
pub(super) fn appended(session: &str, texts: &[&str]) -> CoreEvent {
    CoreEvent::LogAppended(LiveLogBatch {
        session: session.to_string(),
        lines: texts.iter().map(|text| live_line(text)).collect(),
        running: true,
    })
}

/// 一条崩溃收尾（`killed=false` + `failure=None` ⇒ 开崩溃窗）。
pub(super) fn crashed(session: &str) -> CoreEvent {
    CoreEvent::LaunchFinished(LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-1".to_string(),
        session: session.to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 60_000,
        failure: None,
    })
}

/// 一场共享状态里的结论（**故意喂给别的会话**：崩溃窗不许拿它冒充这一场）。
pub(super) fn report(session: &str, rule: &str) -> DiagnosisReport {
    DiagnosisReport {
        session: session.to_string(),
        diagnosis: Diagnosis {
            rule: rule.to_string(),
            cause_key: format!("diagnose.cause.{rule}"),
            severity: DiagnosisSeverity::Critical,
            confidence: 92,
            groups: std::collections::BTreeMap::new(),
            system_text: None,
            fix: None,
        },
    }
}

pub(super) fn session_row(id: &str) -> LogSession {
    LogSession {
        id: id.to_string(),
        instance: "演示实例".to_string(),
        when: "12-01 10:00".to_string(),
        outcome: LogOutcome::Crashed,
        stopped: false,
        terminated_externally: false,
        running: false,
        duration_secs: 60,
    }
}

pub(super) fn texts_of(state: &AppState) -> Vec<String> {
    state
        .log_lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

/// 崩溃窗正文（按顺序）。
pub(super) fn crash_texts(app: &App) -> Vec<String> {
    app.crash
        .as_ref()
        .expect("报告要在")
        .logs
        .lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

/// 把这一场的读盘作业推完（用例 seam；线上是 `advance` 每拍 `try_recv`）。
pub(super) fn wait_for_crash_body(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if !app.crash.as_ref().expect("报告要在").logs.loading {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "崩溃窗读盘作业 10 s 内没收口（后台作业没跑起来？）"
        );
        std::thread::sleep(Duration::from_millis(2));
        app.poll_crash_snapshots();
    }
    app.refresh_view();
}

/// 造「A 在跑、页面看 A，B 崩溃并收尾」的状态（B 的会话行随收尾事件补上）。
pub(super) fn crash_b_while_watching_a(app: &mut App) {
    app.state
        .apply(AppEvent::Core(appended(A, &["[A] 页面正在看的那一场"])));
    app.refresh_view();
    app.state.apply(AppEvent::Core(crashed(B)));
    app.state
        .apply(AppEvent::Core(CoreEvent::LogSessionsChanged(vec![
            session_row(B),
        ])));
    app.refresh_view();
}
