//! M465：「导入崩溃日志」**真派发了没有**——载荷、取消、没有后端三档。
//!
//! 判据落在 `logs_import::on_result`（对话框**后面**那一层）：对话框是同步阻塞的原生模态、
//! 不可注入，所以判据只能收在这一层。断的是 `AppCommand` 队列的**内容**，不是「渲染了一个按钮」——
//! 后者在把消息接成别的命令、把路径写死、或只打一行日志时照样全绿。
//!
//! 列表：①选中 ⇒ `ImportCrashLog(那个路径)`；②取消 ⇒ 队列空 + 正文不动 + 不弹提示；
//! ③本机没有对话框后端 ⇒ 恰好一条 Warn（不是静默）。夹具在 `logs_import_fixture`，
//! 另两条边界（选错文件 / 读不了）与 M458·M459 的归属断言在 `logs_import_attr_tests`。
//!
//! 抓不住：`rfd` 的真对话框起不起得来（见报告「没验的部分」）；presenter 真的读到了文件。

use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::toast::ToastKind;

use super::logs_import;
use super::logs_import_fixture::{headless_with, live_line};

// ---------------------------------------------------------------- 判据：真派发了

/// **选中文件 ⇒ `AppCommand::ImportCrashLog(那个路径)`**（断言载荷，不是断言按钮）。
///
/// 抓得住：①`on_result` 只打日志 / 只改本地状态（队列空）；②载荷写死成某个路径 / 空串；
/// ③把导入接成 `RefreshLogSessions` 或别的命令（内容不等）。
/// 抓不住：presenter 收到后真的读到了那份文件。
///
/// **期望红的变异**（逐条剪一句再跑本用例）：
/// - 把 `logs_import.rs` 的 `app.dispatch(AppCommand::ImportCrashLog(…))` 换成
///   `app.dispatch(AppCommand::RefreshLogSessions)` ⇒ 队列内容不符，红；
/// - 把载荷换成 `String::new()` ⇒ 第二次断言（换一个路径）红；
/// - 把整句 `dispatch` 注释掉（只留 `diag!`）⇒ 队列为空，红。
#[test]
fn picking_a_file_dispatches_import_crash_log_with_that_path() {
    let (mut app, log) = headless_with(Vec::new(), None);

    logs_import::on_result(&mut app, Some("D:/logs/hs_err_pid4242.log".into()), false);
    assert_eq!(
        *log.borrow(),
        vec![AppCommand::ImportCrashLog(
            "D:/logs/hs_err_pid4242.log".to_string()
        )],
        "选中文件必须派生一条 ImportCrashLog，且路径原样带走"
    );

    // 换一个路径：载荷必须来自这次选择，不是上一次 / 写死的那个。
    logs_import::on_result(
        &mut app,
        Some("D:/logs/crash-2026-11-21-client.txt".into()),
        false,
    );
    assert_eq!(
        *log.borrow(),
        vec![
            AppCommand::ImportCrashLog("D:/logs/hs_err_pid4242.log".to_string()),
            AppCommand::ImportCrashLog("D:/logs/crash-2026-11-21-client.txt".to_string()),
        ],
        "第二条载荷必须跟着这次选择走"
    );

    assert!(
        app.watch_until.is_some(),
        "命令必须经过 `App::dispatch`（那里开观察窗等 host 回事件）；直接改本地状态不会有它"
    );
}

// ---------------------------------------------------------------- 边界①'：没有后端

/// **本机没有对话框后端 ⇒ 一条能读懂的提示，而不是「点了没反应」**（tower 2026-11-21 追加约束）。
///
/// 场景：Linux 裸 X11，既没有 `xdg-desktop-portal` 也没有 `zenity`。`rfd` 在这个组合下**不报错**，
/// 直接返回 `None`（`xdg_desktop_portal.rs:104` → `linux/zenity.rs:40`）——**与「用户取消」同一个
/// 返回值**。所以 `None` 必须再分一次：探测说后端不在 ⇒ 说一句「这台机器缺什么」。
///
/// 抓得住：①`None` 一律当取消（点下去什么都不发生，也没有任何解释）；②拿 `ToastKind::Error`
/// 骂用户（他没做错事，只是缺一个包）；③清空正文；④「有提示」但文案是空串。
/// 抓不住：真机上探到「没有后端」这件事——本机是 Windows，`logs_import::backend_missing`
/// 走的是 `cfg(not(target_os = "linux"))` 那条恒 `false` 的分支。这里注入的是 `missing_backend`
/// 那个**入参**，所以验的是「探到之后的行为」，不是「探测本身」。见报告「没验的部分」。
///
/// **期望红的变异**：
/// - 把 `logs_import.rs` 里 `if missing_backend { … }` 整块删掉 ⇒ 第二条断言红（toasts 空）；
/// - 把 `ToastKind::Warn` 换成 `ToastKind::Error` ⇒ 第三条红；
/// - 把提示文案换成 `""` ⇒ 第四条红（「有提示」与「有话说」是两件事）。
#[test]
fn a_missing_dialog_backend_is_explained_instead_of_going_silent() {
    let (mut app, log) = headless_with(vec![live_line()], None);
    let lines_before = app.state.log_lines.clone();

    logs_import::on_result(&mut app, None, true);

    assert!(log.borrow().is_empty(), "没有后端时一条命令都不该派");
    let toasts = app.state.toasts.items();
    assert_eq!(
        toasts.len(),
        1,
        "没有后端必须说一句：静默的「点了没反应」无法与「我点了取消」区分"
    );
    assert_eq!(
        toasts[0].kind,
        ToastKind::Warn,
        "缺后端是环境问题，不是用户错误（Error 档会让人以为自己做错了什么）"
    );
    assert!(
        !toasts[0].text.trim().is_empty(),
        "提示必须有内容——空串等于还是静默"
    );
    assert_eq!(
        app.state.log_lines, lines_before,
        "解释一句不许顺手把正文弄没"
    );
}

/// **取消 ⇒ 队列里没有任何 `ImportCrashLog`，且正文一行不少、不弹提示**。
///
/// 场景就是用户真会走的那条：打开了一场历史会话（正文有行），点「导入崩溃日志」，
/// 在系统对话框里按了取消。
///
/// 抓得住：①取消也派命令（presenter 会收到空路径 / 反过来读不了）；②顺手 `log_lines.clear()`
/// 或 `state.diagnosis = None`（「点了取消，正文没了」）；③给取消弹一条提示或错误。
/// 抓不住：rfd 真的弹出来过（那是对话框自己的事，见报告）。
///
/// **期望红的变异**：
/// - 把 `logs_import.rs` 的 `let Some(path) = picked else { … return; }` 改成
///   `let path = picked.unwrap_or_default();` ⇒ 队列里出现 `ImportCrashLog("")`，第一条断言红；
/// - 在 `None` 分支里加一句 `app.state.log_lines.clear();` ⇒ 第四条断言红；
/// - 在 `None` 分支里加 `app.state.toasts.push(ToastKind::Error, "取消失败");` ⇒ 第三条红。
#[test]
fn cancelling_the_picker_dispatches_nothing_and_keeps_the_body() {
    let (mut app, log) = headless_with(vec![live_line()], None);
    let lines_before = app.state.log_lines.clone();
    assert!(!lines_before.is_empty(), "夹具前提：正文里有一行日志");

    logs_import::on_result(&mut app, None, false);

    assert!(
        !log.borrow()
            .iter()
            .any(|command| matches!(command, AppCommand::ImportCrashLog(_))),
        "取消不许派 ImportCrashLog：{:?}",
        log.borrow()
    );
    assert!(
        log.borrow().is_empty(),
        "取消不该派任何命令：{:?}",
        log.borrow()
    );
    assert!(
        app.state.toasts.is_empty(),
        "取消不是错误：一条提示都不该弹（用户主动做的事不该被报错）"
    );
    assert_eq!(
        app.state.log_lines, lines_before,
        "取消不许清空 / 改动当前正文"
    );
}
