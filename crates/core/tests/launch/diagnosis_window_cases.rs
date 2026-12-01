//! M622 证据窗口用例：长会话里挂钩与收尾兜底必须看**同一份**尾窗（r1 复审 P2-1）。
//!
//! 从 `diagnosis_wiring_cases` 拆出（守 400 行硬线）；两个用例都靠那边导出的 `pub(crate)`
//! 夹具（`production_launcher` / `shell_request` / `fixture_script` / `stored_diagnosis` /
//! `candidate_ids` / `exit_only_record` / `without_signals`）。

use crate::prelude::*;

use super::diagnosis_wiring_cases::{
    candidate_ids, exit_only_record, fixture_script, production_launcher, shell_request,
    stored_diagnosis, without_signals,
};

/// 长会话里不许拿「开局就被挤出尾窗」的证据下结论（M622 r1 复审 P2-1）。
///
/// 夹具：第 1 行是可命中的 `NoSuchMethodError`，随后 2500 行 filler，退出码 1。
/// 尾窗 = 最后 2000 行 ⇒ 第 1 行不在里面，与 M622 之前的兜底同口径（无结论）。
/// 变异：挂钩改回吃 `process.lines()`（retained 无行数上限）⇒ 这一条立刻红——
/// 第 1 行会被喂进规则，`integrity.no_such_method` 冒出来。
#[test]
fn a_long_session_does_not_judge_from_lines_outside_the_tail_window() {
    let sessions = temp_sessions_root("diagwire-long-outside");
    let run_dir = temp_dir("diagwire-long-outside-run");
    #[cfg(windows)]
    let body = "echo java.lang.NoSuchMethodError: net.example.Gone\r\n\
                for /L %%i in (1,1,2500) do @echo filler line %%i\r\n\
                exit /B 1\r\n";
    #[cfg(not(windows))]
    let body = "echo 'java.lang.NoSuchMethodError: net.example.Gone'\n\
                i=0\n\
                while [ $i -lt 2500 ]; do echo \"filler line $i\"; i=$((i+1)); done\n\
                exit 1\n";
    let script = fixture_script(&run_dir, body);

    let handle = production_launcher(&sessions)
        .launch(&shell_request(&script, &run_dir))
        .expect("启动应成功");
    assert!(
        stored_diagnosis(&handle).is_none(),
        "开局的证据在尾窗外，不许据此下结论：{}",
        handle.log_path.display()
    );
    assert!(
        exit_only_record(&handle).is_none(),
        "兜底路径（最后 2000 行）同样不该有结论：这条独立期望也该是 None"
    );
}

/// 对照：证据落在最后 2000 行以内 ⇒ 照旧命中（证明上一条不是「长会话一律不诊断」）。
#[test]
fn a_long_session_still_sees_evidence_inside_the_tail_window() {
    let sessions = temp_sessions_root("diagwire-long-inside");
    let run_dir = temp_dir("diagwire-long-inside-run");
    #[cfg(windows)]
    let body = "for /L %%i in (1,1,1000) do @echo filler line %%i\r\n\
                echo java.lang.NoSuchMethodError: net.example.Gone\r\n\
                for /L %%i in (1,1,1000) do @echo filler line %%i\r\n\
                exit /B 1\r\n";
    #[cfg(not(windows))]
    let body = "i=0\n\
                while [ $i -lt 1000 ]; do echo \"filler line $i\"; i=$((i+1)); done\n\
                echo 'java.lang.NoSuchMethodError: net.example.Gone'\n\
                i=0\n\
                while [ $i -lt 1000 ]; do echo \"filler line $i\"; i=$((i+1)); done\n\
                exit 1\n";
    let script = fixture_script(&run_dir, body);

    let handle = production_launcher(&sessions)
        .launch(&shell_request(&script, &run_dir))
        .expect("启动应成功");
    let payload = stored_diagnosis(&handle).expect("尾窗内的证据应命中");
    let ids = candidate_ids(&payload);
    assert!(
        ids.iter().any(|id| id == "integrity.no_such_method"),
        "尾窗内的 NoSuchMethodError 必须命中：{ids:?}\n{payload:#}"
    );
    assert_eq!(
        without_signals(&payload),
        exit_only_record(&handle).expect("兜底路径同样会命中"),
        "两条路的证据面一致 ⇒ 结论也一致"
    );
}
