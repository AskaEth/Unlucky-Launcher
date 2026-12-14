//! M608：会话「是不是用户停的」（[`ending_of`](super::stopped::ending_of)）的用例。
//!
//! 盘面走**生产同一条写链**（`SessionWriter`：真索引 + 真 JSONL，`session_end.reason` 由收尾
//! 那一处写），不手搓半份夹具——判据吃的是落盘字节，夹具与生产各自自洽就永远绿（M211/D2 的
//! 老教训）。判据表见 `crate::dto::LogSession::stopped` 的文档。

use super::*;
use unlucky_core::launch::exit_analysis::{self, ExitSignals};
use unlucky_core::launch::pump::{LogLine as CoreLine, Stream};
use unlucky_core::launch::redact::Redactor;
use unlucky_core::launch::session::{EndReason, SessionMeta, SessionWriter};

/// 一个临时数据根（`<root>/.ULL` + `<root>/.minecraft`）。
fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m608-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// 收尾形态（与判据表一一对应）。
#[derive(Clone, Copy)]
enum Ending {
    /// 用户点停止 / `tree_kill` 兜底：`signals.killed` ⇒ `Killed` + `session_end: killed`
    UserStop,
    /// 外部强杀（D10）：Windows 退出码 1 + 零错误输出，`terminated_externally`
    ExternalKill,
    /// 真崩溃：非 0 + 崩溃关键字 ⇒ `ApplicationError`
    Crash,
    /// JVM 起不来：非 0 + JVM 失败关键字 ⇒ `JvmError`
    JvmError,
    /// 等待被中断 ⇒ `Interrupted`（当前无生产写入点，派生逻辑要挡住它）
    Interrupted,
}

/// 用生产写链落一场会话，返回索引条目。
fn write_session(env: &HostEnv, id: &str, ending: Ending) -> SessionIndexEntry {
    let mut writer = SessionWriter::create_with_id(
        &env.sessions_root(),
        id,
        SessionMeta::new("inst", "1.20.1", "1.20.1"),
        Redactor::new(),
    )
    .expect("建会话");
    writer.session_start().expect("session_start");
    let lines = match ending {
        Ending::Crash => vec![CoreLine::new(
            Stream::Stderr,
            "Exception in thread \"main\" java.lang.NullPointerException",
        )],
        Ending::JvmError => vec![CoreLine::new(
            Stream::Stderr,
            "Could not create the Java Virtual Machine.",
        )],
        Ending::UserStop | Ending::ExternalKill | Ending::Interrupted => Vec::new(),
    };
    for line in &lines {
        writer.line(line).expect("写行");
    }
    let mut signals = ExitSignals::new(1, 60_000, &lines);
    signals.killed = matches!(ending, Ending::UserStop);
    signals.interrupted = matches!(ending, Ending::Interrupted);
    // Windows 语义：外部强杀那条判据（`WINDOWS_TERMINATED_CODE` + 零错误输出）只在非 POSIX 上成立。
    signals.is_posix = false;
    let analysis = exit_analysis::analyze(&signals);
    writer.exit(&analysis).expect("exit");
    let reason = if matches!(ending, Ending::UserStop) {
        EndReason::Killed
    } else {
        EndReason::Exit
    };
    writer.finish(reason).expect("finish")
}

/// **用户点停止** ⇒ 派生为 true；同一份列表里这一位跟着走。
///
/// 变异证明：把 [`ending_of`](super::stopped::ending_of) 的 `end_reason` 那半段删掉（只看索引 `exit_type`）⇒ 第二条用例
/// （外部强杀）红；把整个函数恒置 `false` ⇒ 本条红。
#[test]
fn a_user_stop_is_derived_from_the_session_end_reason() {
    let root = temp_root("stop");
    let env = HostEnv::at_root(&root);
    let entry = write_session(&env, "stop-1", Ending::UserStop);

    // 前提：索引只有 `exit_type == killed`——它**分不出**用户停止与外部强杀（那正是要读尾行的原因）。
    assert_eq!(entry.exit_type.as_deref(), Some("killed"));
    assert!(
        stopped::ending_of(&env, &entry).0,
        "用户停止必须派生为 true"
    );

    let listed = sessions(&env);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].stopped, "列表那一行要带上这一位：{listed:?}");
    assert_eq!(listed[0].outcome, LogOutcome::Crashed, "三值结局不变");
    std::fs::remove_dir_all(&root).ok();
}

/// **外部强杀**（`killed == false`）⇒ 派生为 false（按崩溃显示）。
///
/// 与上一条的索引逐字相同（`exit_type == "killed"`）：只有尾行的 `reason` 能分辨 ——
/// 把 [`ending_of`](super::stopped::ending_of) 改成「索引是 killed 就算用户停的」⇒ 本条红。
#[test]
fn an_external_kill_is_not_a_user_stop() {
    let root = temp_root("extern");
    let env = HostEnv::at_root(&root);
    let entry = write_session(&env, "extern-1", Ending::ExternalKill);

    assert_eq!(
        entry.exit_type.as_deref(),
        Some("killed"),
        "前提：外部强杀的索引与用户停止同形"
    );
    assert!(
        !stopped::ending_of(&env, &entry).0,
        "外部强杀不是用户停止（按崩溃处理）"
    );
    // M671：同一份落盘字节的**另一位**——日志页据此说「被外部结束」而不是「游戏崩溃」。
    let listed = sessions(&env);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(
        listed[0].terminated_externally,
        "外部强杀要派生为「被外部结束」：{listed:?}"
    );
    assert!(!listed[0].stopped);
    std::fs::remove_dir_all(&root).ok();
}

/// **真崩溃** ⇒ false；`crash_found` 那些判据不参与这一位。
#[test]
fn a_real_crash_is_not_a_user_stop() {
    let root = temp_root("crash");
    let env = HostEnv::at_root(&root);
    let entry = write_session(&env, "crash-1", Ending::Crash);

    assert_eq!(entry.exit_type.as_deref(), Some("application_error"));
    assert!(!stopped::ending_of(&env, &entry).0);
    let listed = sessions(&env);
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].stopped);
    assert!(
        !listed[0].terminated_externally,
        "真崩溃不许被派生为「被外部结束」：{listed:?}"
    );
    assert_eq!(listed[0].outcome, LogOutcome::Crashed, "真崩溃仍是崩溃");
    std::fs::remove_dir_all(&root).ok();
}

/// **JVM 起不来**（`JvmError`）⇒ 两位都是 false：不是用户停止，也不是外部结束。
///
/// 变异证明：删掉 [`ending_of`](super::stopped::ending_of) 的 `exit_type != "killed"` 早退
/// ⇒ 本条红（`jvm_error` + `reason=exit` 会被误派生为「被外部结束」）。
#[test]
fn a_jvm_error_is_not_externally_terminated() {
    let root = temp_root("jvm");
    let env = HostEnv::at_root(&root);
    let entry = write_session(&env, "jvm-1", Ending::JvmError);

    assert_eq!(entry.exit_type.as_deref(), Some("jvm_error"));
    assert!(!stopped::ending_of(&env, &entry).0);
    let listed = sessions(&env);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(!listed[0].stopped);
    assert!(
        !listed[0].terminated_externally,
        "JVM 起不来不是被外部结束：{listed:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// **等待被中断**（`Interrupted`）⇒ 两位都是 false。
///
/// 变异证明：删掉 [`ending_of`](super::stopped::ending_of) 的 `exit_type != "killed"` 早退
/// ⇒ 本条红（`interrupted` + `reason=exit` 会被误派生为「被外部结束」）。
#[test]
fn an_interrupted_wait_is_not_externally_terminated() {
    let root = temp_root("interrupted");
    let env = HostEnv::at_root(&root);
    let entry = write_session(&env, "interrupted-1", Ending::Interrupted);

    assert_eq!(entry.exit_type.as_deref(), Some("interrupted"));
    assert!(!stopped::ending_of(&env, &entry).0);
    let listed = sessions(&env);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(!listed[0].stopped);
    assert!(
        !listed[0].terminated_externally,
        "等待被中断不是被外部结束：{listed:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// 推不出来的三种残留（文件被删 / 尾行截断 / 旧索引指向不存在的文件）⇒ **按崩溃**（这一位 false）。
///
/// 理由见 `dto::LogSession::stopped` 的「旧数据 / 读不出来的退回行为」一节：把真崩溃说成「已停止」
/// 会藏起用户该看的证据，把一次停止说成「崩溃」只是多说一句失败——两种错的代价不对称。
///
/// 变异证明：把 [`ending_of`](super::stopped::ending_of) 的 `None` 分支改成 `true`（读不出来就当停止）⇒ 本条红。
#[test]
fn an_unreadable_session_is_not_claimed_as_stopped() {
    let root = temp_root("missing");
    let env = HostEnv::at_root(&root);
    let index = session_index::index_path(&env.sessions_root());
    let entry = SessionIndexEntry {
        session_id: "gone".to_string(),
        instance_id: "inst".to_string(),
        started_at: "2026-11-02T18:40:00.000Z".to_string(),
        ended_at: "2026-11-02T18:41:00.000Z".to_string(),
        exit_code: Some(1),
        exit_type: Some("killed".to_string()),
        log_path: "game/gone.jsonl".to_string(),
        ..SessionIndexEntry::default()
    };
    session_index::append(&index, &entry).expect("写索引");
    assert!(
        !stopped::ending_of(&env, &entry).0,
        "文件没了就不许猜「用户停止」"
    );
    let listed = sessions(&env);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(
        !listed[0].terminated_externally,
        "文件没了也不许猜「被外部结束」"
    );

    // 半截尾行（写到一半被杀）：只有 stdout 行、没有 `session_end`。
    let file = env.sessions_root().join("game/gone.jsonl");
    std::fs::create_dir_all(file.parent().expect("父目录")).expect("建目录");
    std::fs::write(
        &file,
        "{\"kind\":\"stdout\",\"payload\":{\"line\":\"partial\"}}\n",
    )
    .expect("写");
    assert!(
        !stopped::ending_of(&env, &entry).0,
        "没有 session_end 就不许猜"
    );
    std::fs::remove_dir_all(&root).ok();
}
