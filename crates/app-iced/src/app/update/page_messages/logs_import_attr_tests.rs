//! M465：两条**边界**（选错文件 / 读不了）＋ M458·M459 的**归属**断言。
//!
//! 三条一起放这里是因为它们都要「命令派出去 + presenter 的回执回来了」才算完：
//! ①选了一份不是崩溃日志的文件 ②选了一个读不了的文件 ③导入不许弄脏 `selected_session`、
//! 也不许被历史视图当成「被挡住那一场」。
//!
//! 第①②条守的是「不许静默」：本层不做任何文件预检（后缀 / `is_file()` 都是第二份真相，
//! 还会把 presenter 的三条提示短路成「点了没反应」），所以命令照发，presenter 的 Warn 必须上屏。
//! 第③条守的是 M458 定的形状（`file:<文件名>` 的会话 id 不在索引里）与 M459 的判据边界。
//!
//! 抓不住：规则引擎在那份文本上到底认出什么；真·权限失败（EACCES）在 presenter 里走哪条文案。
//! 夹具在 `logs_import_fixture`（假后端 + 事件构造器）。

use unlucky_presenter::dto::{AppCommand, AppEvent, CoreEvent, LogOutcome, LogSession};
use unlucky_presenter::toast::ToastKind;

use super::logs_import;
use super::logs_import_fixture::{diagnosis_reply, headless_with, live_line, warn_reply};

// ---------------------------------------------------------------- 边界②：选错文件

/// **选了一份不是崩溃日志的文件 ⇒ 照样派命令，且 presenter 的「没认出来」变成看得见的提示**。
///
/// 为什么「照样派」：判「像不像崩溃日志」只能靠规则引擎（读内容），按文件名 / 扩展名预筛会把
/// `hs_err_pid1234.log`、`crash-2024-…-client.txt`、用户改过名的 `.txt` 一起挡掉。所以本层的
/// 责任是**不吞**，以及**把答复显示出来**——`不允许静默空白` 就是这条。
///
/// 这里用一份真实的**非崩溃日志**文本（临时文件）当载荷，让「选错文件」不是空谈。
///
/// 抓得住：①`on_result` 里加一层扩展名白名单（队列空，第一条红）；②presenter 的 Warn 答复被吞
/// （toasts 空，第三条红）；③失败时把正文清掉（第四条红）。
/// 抓不住：规则引擎在这份文本上到底认出什么（presenter 的事）。
///
/// **期望红的变异**：
/// - 在 `on_result` 里加 `if !path.ends_with(".log") { return; }` ⇒ 第一条红（本夹具是 `.txt`）；
/// - 把 `page_messages.rs` 的 `LogsImportCrash` 分支改成 `false`⇒ 与本用例无关；要红第三条，
///   把 `state.rs` 的 `AppEvent::Toast` 分支改成丢弃（那是 M464 的接线，本用例守它别回退）。
#[test]
fn a_file_that_is_not_a_crash_log_is_dispatched_and_the_warn_is_visible() {
    let dir = std::env::temp_dir().join(format!("ull-m465-notcrash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let path = dir.join("notes.txt");
    std::fs::write(&path, "这是我的笔记，不是崩溃日志。\n").expect("写临时文件");

    let (mut app, log) = headless_with(
        vec![live_line()],
        Some(warn_reply("规则引擎没有从这份日志里认出已知问题")),
    );
    let lines_before = app.state.log_lines.clone();

    logs_import::on_result(&mut app, Some(path.clone()), false);

    assert_eq!(
        *log.borrow(),
        vec![AppCommand::ImportCrashLog(
            path.to_string_lossy().into_owned()
        )],
        "不是崩溃日志的文件也要交给 presenter 判（本层不许预筛）"
    );
    let toasts = app.state.toasts.items();
    assert_eq!(
        toasts.len(),
        1,
        "presenter 说了「没认出来」，界面上必须有提示"
    );
    assert_eq!(toasts[0].kind, ToastKind::Warn, "「没认出来」是警告档");
    assert!(
        !toasts[0].text.trim().is_empty(),
        "提示不能是空串——那就是静默空白"
    );
    assert_eq!(
        app.state.log_lines, lines_before,
        "导入失败不许把当前正文弄没"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- 边界③：读不了

/// **选了一个读不了的文件 ⇒ 照样派命令，且失败提示变成用户看得见的东西**。
///
/// 这里用「路径已经不存在」（ENOENT）代表这一档：presenter 对「不是文件」与「读失败」是两条文案
/// （`找不到崩溃日志` / `读崩溃日志失败`），但**本层的反应对两者一样**——派命令、等答复、把答复
/// 显示出来。所以不为 EACCES 另开一条用例（那会是在 presenter 的判据上再造一份）。
///
/// 抓得住：①本层做 `is_file()` 预检并静默 return（队列空）；②失败答复被吞（toasts 空）。
/// 抓不住：真·权限失败（EACCES）在 presenter 里走哪条文案。
///
/// **期望红的变异**：
/// - 在 `on_result` 里加 `if !path.is_file() { return; }` ⇒ 第一条断言红（本夹具的路径不存在）；
/// - 把 `Scripted` 的答复去掉（`reply: None`）⇒ 第三条红（toasts 空）——那正是「静默」。
#[test]
fn an_unreadable_file_is_dispatched_and_the_warn_is_visible() {
    let missing = std::env::temp_dir().join(format!(
        "ull-m465-missing-{}/hs_err_pid9999.log",
        std::process::id()
    ));
    let (mut app, log) = headless_with(
        vec![live_line()],
        Some(warn_reply("找不到崩溃日志：存在感为零")),
    );

    logs_import::on_result(&mut app, Some(missing.clone()), false);

    assert_eq!(
        *log.borrow(),
        vec![AppCommand::ImportCrashLog(
            missing.to_string_lossy().into_owned()
        )],
        "读不了的文件也要交给 presenter（它才有「找不到 / 读失败」那两条文案）"
    );
    let toasts = app.state.toasts.items();
    assert_eq!(toasts.len(), 1, "读不了必须有提示，不许静默");
    assert_eq!(toasts[0].kind, ToastKind::Warn);
    assert!(!toasts[0].text.trim().is_empty(), "提示不能是空串");
}

// ---------------------------------------------------------------- 归属：M458 / M459

/// **导入不弄脏 `selected_session`，也不会被历史视图当成「被挡住那一场」**。
///
/// 夹具就是用户真会撞上的那一种：一场在跑（`s-live`），用户点开一场跑完的历史会话（`s-hist`）
/// ⇒ 正文切到历史、实时那一场被 `LogView` 挡着（`held() == Some("s-live")`、`in_history()`）。
/// 这时候他导入一份别人的崩溃日志，presenter 回 `DiagnosisReady { session: "file:hs_err.log" }`。
///
/// 两条断言各钉一件事：
/// - `selected_session` **仍是 `s-hist`**：`file:<文件名>` 不在会话索引里（M458 定的形状），
///   真把它写进选中项，选择器里一行都配不上 ⇒ 整列看着「都没选中」；
/// - 结论**上屏**，且 `held()` 仍是 `s-live`：M459 那条「历史视图期间不认被挡住那一场的报告」
///   只该挡 live，不该把导入也一起挡掉（那会把这条功能画成空页）。
///
/// 抓得住：①导入路径顺手写 `selected_session = Some(format!("file:…"))`（第一条红）；
/// ②`view/logs.rs` 的 M459 判据把 `!known(id)` 那条兜底删掉 / 写成 `held != Some(id)` 之外的样子
/// （第三条红：结论被当成串场挡掉）；③导入把 `log_view` 推进/退出历史视图（第二、五条红）。
///
/// **期望红的变异**：
/// - 在 `presenter/host/dispatch.rs` 的 `ImportCrashLog` 成功臂里加
///   `self.send(CoreEvent::LogSessionOpened(format!("file:…")))` ⇒ 第二条断言红
///   （`selected_session` 变成 file:…，选择器高亮丢失）——这也是那一行注释「别把它补齐」的守卫；
/// - 把 `view/logs.rs` 历史视图分支的 `|| !known(id)` 删掉 ⇒ 第四条红（finding 为空）。
#[test]
fn importing_never_dirties_the_selection_and_is_not_the_held_session() {
    let seed = vec![
        // 1. 一场在跑
        live_line(),
        // 2. 会话索引里有那一场历史（`known(s-hist)` 为真）
        AppEvent::Core(CoreEvent::LogSessionsChanged(vec![LogSession {
            id: "s-hist".to_string(),
            instance: "survival".to_string(),
            when: "11-21 20:00".to_string(),
            outcome: LogOutcome::Crashed,
            stopped: false,
            terminated_externally: false,
            running: false,
            duration_secs: 300,
        }])),
        // 3. 用户点开那场历史 ⇒ 进入历史视图，实时那一场被挡住
        AppEvent::Core(CoreEvent::LogSessionOpened("s-hist".to_string())),
    ];
    let (mut app, log) = headless_with(seed, Some(diagnosis_reply("file:hs_err_pid4242.log")));
    // M580：日志页模型只在**日志页**上建（见 `view/model_build.rs` 的 `Reuse`）——先站到那一页。
    let _ = app.update(crate::app::message::Message::Page(
        crate::pages::Message::Navigate(unlucky_presenter::router::Route::Logs),
    ));

    // 夹具前提（这三条不成立的话，下面的断言就没有意义）
    assert_eq!(
        app.state.selected_session.as_deref(),
        Some("s-hist"),
        "夹具前提：选中项停在打开的历史会话上"
    );
    assert!(
        app.state.log_view.in_history(),
        "夹具前提：打开历史会话后应当处于历史视图"
    );
    assert_eq!(
        app.state.log_view.held(),
        Some("s-live"),
        "夹具前提：被挡住的是实时那一场"
    );

    logs_import::on_result(
        &mut app,
        Some("C:/Users/x/hs_err_pid4242.log".into()),
        false,
    );

    assert_eq!(
        *log.borrow(),
        vec![AppCommand::ImportCrashLog(
            "C:/Users/x/hs_err_pid4242.log".to_string()
        )],
        "导入走的是既有命令通道（不新增命令）"
    );
    assert_eq!(
        app.state.selected_session.as_deref(),
        Some("s-hist"),
        "导入不许把 selected_session 改成 `file:<文件名>`（它不在会话索引里）"
    );
    assert_eq!(
        app.state.log_view.held(),
        Some("s-live"),
        "导入不许改动「被挡住那一场」——它只发结论、不发身份"
    );
    assert_eq!(
        app.view.logs.findings.len(),
        1,
        "导入的结论必须画出来（M459 那条只该挡实时那一场，不该挡 `file:` 开头的报告）"
    );
    assert_eq!(
        app.view.logs.selected.as_deref(),
        Some("s-hist"),
        "选择器高亮仍是历史那一场（`file:` 不参与高亮）"
    );
    assert!(
        app.state.log_view.in_history(),
        "导入不许把历史视图踢掉——用户看的是哪一场，不该因为导入一份文件而变"
    );
}
