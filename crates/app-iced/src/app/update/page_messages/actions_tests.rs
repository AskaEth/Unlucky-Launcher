//! M625：实例动作行真按钮的判据（不必开真窗口）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`open_folder_dispatches_the_selected_instance`] | 「打开文件夹」回到 `diag!` 兜底 / 派错实例 / 不派命令 |
//! | [`duplicate_dispatches_the_selected_instance`] | M634：Duplicate 又变回假按钮（`diag!` 占位）/ 派错实例 |
//! | [`deleting_needs_a_confirm_and_lists_the_version_path`] | 点一下直接删（没有二次确认）/ 确认后不派命令 / 正文不列路径 |
//! | [`cancelling_the_delete_confirm_dispatches_nothing`] | 取消（次按钮）也发了删除——破坏性操作的零副作用承诺 |
//! | [`a_foreign_confirm_cannot_trigger_the_instance_delete`] | 别的框的主按钮误兑掉删除目标（「认框不认人」） |
//! | [`the_discovered_note_reaches_the_prompt`] | 自动发现型在确认框里没说清「删的是版本目录」 |
//! | [`the_delete_prompt_has_its_own_body_and_does_not_borrow_the_saves_one`] | 正文改回复用世界删除的 key（它承诺删除全部内容，与 M629 的共用保护相反） |
//!
//! 抓不住：真实鼠标点击（`Button::on_press`）、presenter 真的删掉了文件（那在
//! `host/instance_actions.rs` 的端到端用例里，判据落在**快照**上）。

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dialogs::{DialogKind, DialogSource};
use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, CoreEvent, InstanceRuntime, InstanceSummary, LaunchArgsView,
    LoaderInfo,
};
use unlucky_presenter::router::Route;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::dialog::Message as DialogMessage;
use crate::app::state::App;
use crate::app::update::dialog::on_dialog;
use crate::cli::Options;
use crate::pages;
use crate::pages::Action;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 只记账的后端（`drain_events` 恒空 ⇒ 状态只可能被我们自己的动作改）。
struct Ledger {
    commands: Rc<RefCell<Vec<AppCommand>>>,
}

impl Backend for Ledger {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.commands.borrow_mut().push(command);
    }
}

fn instance() -> InstanceSummary {
    InstanceSummary {
        id: "abc".to_string(),
        name: "One".to_string(),
        mc_version: "1.20.1".to_string(),
        loader: LoaderInfo::default(),
        last_played: None,
        runtime: InstanceRuntime::Idle,
        icon: None,
        isolation: "isolated".to_string(),
        version_id: "1.20.1".to_string(),
        version_present: true,
        launch: LaunchArgsView::default(),
        source: unlucky_presenter::dto::InstanceSource::Configured,
        root_path: std::path::PathBuf::from("/tmp/ull/.minecraft"),
    }
}

fn app_with_instance() -> (App, Rc<RefCell<Vec<AppCommand>>>) {
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(Ledger {
            commands: Rc::clone(&commands),
        }),
        SettingsBridge::memory_only(),
    );
    app.state.apply(AppEvent::Core(CoreEvent::InstancesChanged(
        vec![instance()],
    )));
    app.state.navigate(Route::Detail("abc".to_string()));
    app.refresh_view();
    // 进详情页会顺带请求 Mods / Saves 列表（产品行为，与本条纪律无关）：账本从**动作之后**起算。
    commands.borrow_mut().clear();
    (app, commands)
}

fn act(app: &mut App, action: Action) {
    let _ = app.on_page(pages::Message::Action(action));
}

/// M722（NAVDEAD ①-A）：页头「新建实例」不再是占位动作。
///
/// 抓得住：删掉 `Action::NewInstance` 的导航臂（它会落回 `diag!("[page] 占位动作 …")`，路由停在
/// 原处）——这条红在 `Route::Download` 断言上。
#[test]
fn new_instance_navigates_to_download() {
    let (mut app, commands) = app_with_instance();
    assert_eq!(
        app.state.route(),
        &Route::Detail("abc".to_string()),
        "前提：动作行在详情页上"
    );
    act(&mut app, Action::NewInstance);
    assert_eq!(
        app.state.route(),
        &Route::Download,
        "「新建实例」必须跳到版本管理（先选版本再装），而不是只写一行日志"
    );
    assert!(
        commands.borrow().is_empty(),
        "导航本身不派业务命令（安装是用户在下载页确认之后的事）"
    );
}

#[test]
fn open_folder_dispatches_the_selected_instance() {
    let (mut app, commands) = app_with_instance();
    act(&mut app, Action::OpenFolder);
    let opened: Vec<AppCommand> = commands
        .borrow()
        .iter()
        .filter(|command| matches!(command, AppCommand::OpenInstanceFolder(_)))
        .cloned()
        .collect();
    assert_eq!(
        opened,
        vec![AppCommand::OpenInstanceFolder("abc".to_string())],
        "开目录必须走 presenter 的 `OpenInstanceFolder`（平台打开器由它选）"
    );
}

/// M634：Duplicate 按钮必须发**真命令**（M625 时它是 `diag!` 占位，复发的形态就是又变回假按钮）。
#[test]
fn duplicate_dispatches_the_selected_instance() {
    let (mut app, commands) = app_with_instance();
    act(&mut app, Action::Duplicate);
    let duplicated: Vec<AppCommand> = commands
        .borrow()
        .iter()
        .filter(|command| matches!(command, AppCommand::DuplicateInstance(_)))
        .cloned()
        .collect();
    assert_eq!(
        duplicated,
        vec![AppCommand::DuplicateInstance("abc".to_string())],
        "复制必须派 `DuplicateInstance`：复制什么 / 新 id / 回滚都由 presenter 决定"
    );
}

#[test]
fn deleting_needs_a_confirm_and_lists_the_version_path() {
    let (mut app, commands) = app_with_instance();
    act(&mut app, Action::Delete);
    assert!(
        commands.borrow().is_empty(),
        "确认之前一个删除命令都不许发：{:?}",
        commands.borrow()
    );
    {
        let current = app.state.dialogs.current().expect("必须弹二次确认");
        assert!(
            current.body.contains("versions/1.20.1"),
            "确认框要列出将要删除的版本目录：{}",
            current.body
        );
        assert!(
            current.title.contains("One"),
            "标题要指认实例：{}",
            current.title
        );
    }

    let _ = on_dialog(&mut app, DialogMessage::Primary);
    let deleted: Vec<AppCommand> = commands
        .borrow()
        .iter()
        .filter(|command| matches!(command, AppCommand::DeleteInstance(_)))
        .cloned()
        .collect();
    assert_eq!(
        deleted,
        vec![AppCommand::DeleteInstance("abc".to_string())],
        "确认之后只发一条删除"
    );
    assert!(app.state.dialogs.current().is_none(), "确认后框要关掉");
}

#[test]
fn cancelling_the_delete_confirm_dispatches_nothing() {
    let (mut app, commands) = app_with_instance();
    act(&mut app, Action::Delete);
    let _ = on_dialog(&mut app, DialogMessage::Secondary);
    assert!(
        !commands
            .borrow()
            .iter()
            .any(|command| matches!(command, AppCommand::DeleteInstance(_))),
        "取消删除必须零副作用：{:?}",
        commands.borrow()
    );
    assert!(app.state.dialogs.current().is_none());
}

#[test]
fn a_foreign_confirm_cannot_trigger_the_instance_delete() {
    let (mut app, commands) = app_with_instance();
    let _ = app.state.dialogs.push(
        DialogSource::UserAction,
        "unrelated",
        "another dialog",
        DialogKind::Confirm {
            primary: "OK".to_string(),
            secondary: "Cancel".to_string(),
        },
    );
    let _ = on_dialog(&mut app, DialogMessage::Primary);
    assert!(
        !commands
            .borrow()
            .iter()
            .any(|command| matches!(command, AppCommand::DeleteInstance(_))),
        "别的框的主按钮不许兑掉删除目标：{:?}",
        commands.borrow()
    );
}

/// 删除实例的正文必须是它**自己的** key，不能是 `InstancesSavesDeleteBody`。
///
/// **抓得住**：① 有人把正文改回世界删除那句话（它无条件承诺「全部内容都会被删除」，
/// 而 M629 在共用版本目录时只移除本条、文件保留——确认框又会承诺一件代码不做的事）；
/// ② 正文换成硬编码字符串或拼错 key（与目录渲染结果逐字不等）。
/// **抓不住**：文案语义是否足够清楚（「独占会删、共用只保留文件」只能人读）；渲染层怎么换行。
#[test]
fn the_delete_prompt_has_its_own_body_and_does_not_borrow_the_saves_one() {
    let catalog = unlucky_i18n::Lang::En.catalog();
    let (_, body, ..) = super::instance_delete_prompt(catalog, &instance());
    let dir = "versions/1.20.1";
    assert_eq!(
        body,
        catalog.render(unlucky_i18n::Key::InstancesDeleteBody, &[("dir", dir)]),
        "正文必须来自实例删除自己的 key"
    );
    assert_ne!(
        body,
        catalog.render(unlucky_i18n::Key::InstancesSavesDeleteBody, &[("dir", dir)]),
        "不许复用世界删除的正文：它承诺删除全部内容，共用版本目录时文件会保留"
    );
}

#[test]
fn the_discovered_note_reaches_the_prompt() {
    let mut discovered = instance();
    discovered.id = unlucky_presenter::dto::DISCOVERED_ID_PREFIX.to_string() + "1234";
    let (_, body, ..) =
        super::instance_delete_prompt(unlucky_i18n::Lang::En.catalog(), &discovered);
    assert!(
        body.contains("Discovered"),
        "自动发现型要说清这是盘上发现的版本目录：{body}"
    );
}
