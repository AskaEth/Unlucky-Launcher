//! M641：「构造之后由应用显式发起」的接线与失败可见性（单测不跑 iced 执行器）。

use unlucky_design::color::SchemeFlavor;
use unlucky_i18n::LangChoice;
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::message::Message;
use crate::app::state::App;
use crate::cli::Options;
use crate::fonts::install::{CjkInstall, FetchClass};
use crate::pages;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 不碰磁盘的 App（mock 后端 + 内存设置桥），与其他 `app` 用例同型。
fn headless() -> App {
    App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    )
}

/// 判据②的**接线**那一半：`Message::Boot` 必须请求「字体就绪」这一步。
///
/// 抓得住：`on_boot` 漏了 `tasks.push(self.font_step())`（世界仍然是「中文用户开界面永远没字形，
/// 除非去切一次语言」）；也抓得住有人在构造期顺手调了它（切语言/构造各算一次，计数对不上）。
/// 抓不住：这一步真的执行（单测不跑执行器；执行体由 `fonts/install/tests/run.rs` 守）。
#[test]
fn boot_requests_the_font_step_once_after_construction() {
    let mut app = headless();
    assert_eq!(app.font_steps.get(), 0, "构造期一次都不许请求");

    let _ = app.update(Message::Boot);
    assert_eq!(app.font_steps.get(), 1, "Boot 之后恰好请求一次");
}

/// 切语言返回同一条 `Task`，但**这一拍**不发起下载（债务台账 P18 的判据原文）。
///
/// 判据故意**不比状态整值**（M641 r1 P2-1）：`headless()` 的档位是「跟随系统」，构造里
/// `cjk_for(None)` 按系统 locale 探测——英文 Windows + 装了中文字体（Microsoft YaHei）时判
/// `NotNeeded`；随后切 `zh_cn` 判 `System{family}`，`apply_probe` **按设计**把这条零网络状态
/// 写进槽（出图第 3 帧的可复现性要它）。所以「状态变了」不等于「联网了」；这一拍能红的判据是
/// 「没起下载线程」且「状态不是 `Downloading`/`Failed`」。
///
/// 抓得住：把 `set_language` 改回「同步 spawn / 同步 fetch」——`Downloading`/`Failed` 或起线程
/// 计数当场变；也抓得住切语言忘了请求这一步（`font_steps` 为 0）。
/// 抓不住：`Task` 在执行器上跑起来之后的行为（单测不跑执行器；执行体由
/// `fonts/install/tests/run.rs` 守）。
#[test]
fn switching_language_requests_the_step_without_touching_the_network_now() {
    let mut app = headless();
    let attempts_before = crate::fonts::install::spawn_attempts();

    let _ = app.update(Message::Page(pages::Message::Language(LangChoice::Fixed(
        unlucky_i18n::Lang::ZhCn,
    ))));

    assert_eq!(app.lang(), unlucky_i18n::Lang::ZhCn, "生效语言要换");
    assert_eq!(app.font_steps.get(), 1, "切语言要请求显式步骤");

    let after = crate::fonts::install::status();
    assert!(
        !matches!(
            after,
            CjkInstall::Downloading { .. } | CjkInstall::Failed { .. }
        ),
        "切语言这一拍只许探测 / 落零网络状态；Downloading/Failed 意味着同步发起了下载（{after:?}）"
    );
    assert_eq!(
        crate::fonts::install::spawn_attempts(),
        attempts_before,
        "切语言这一拍不许起下载线程"
    );
}

/// 失败**不静默**：状态进 `font_seen`（设置页那一行 + 重建视图），并且弹**一条**错误 Toast。
///
/// 抓得住：`on_font_prepared` 只改状态不弹提示（设置页不在屏上时，用户只看到中文是方块，日志里
/// 那句没人看）；也抓得住每次心跳都重复弹（`previous` 也是 Failed 时不许再弹）。
/// 抓不住：Toast 真的画出来（那要截图）；也抓不住设置页那一行的排版。
#[test]
fn a_failed_step_updates_the_status_and_pushes_exactly_one_toast() {
    let mut app = headless();
    let failed = CjkInstall::Failed {
        class: FetchClass::Network,
        message: "超时".to_owned(),
    };
    let toasts_before = app.state.toasts.items().len();

    app.on_font_prepared(failed.clone());
    assert_eq!(app.font_seen, failed, "失败态要进快照（设置页那一行读它）");
    assert_eq!(
        app.state.toasts.items().len(),
        toasts_before + 1,
        "失败要有一条可见提示"
    );

    app.on_font_prepared(failed);
    assert_eq!(
        app.state.toasts.items().len(),
        toasts_before + 1,
        "同一条失败重复到达不许再弹"
    );
}

/// 「重试」按钮走真实投递口（`pages::Message::Settings(GroupMessage::General(...))`）也会请求
/// 同一条显式步骤。
///
/// 抓得住：`on_settings_general` 漏接 `RetryFont`（点了没反应；编译器会报 E0004，但如果有人
/// 用 `_ =>` 补上就静默了）；也抓得住按钮发错了消息（落不到 `font_step`）。
/// 抓不住：按钮真的画出来 / 点得到（那要截图与交互）。
#[test]
fn the_retry_message_requests_the_font_step() {
    use crate::pages::settings::general::Message as GeneralMessage;
    use crate::pages::settings::GroupMessage;

    let mut app = headless();
    let _ = app.update(Message::Page(pages::Message::Settings(
        GroupMessage::General(GeneralMessage::RetryFont),
    )));
    assert_eq!(app.font_steps.get(), 1, "重试要请求同一条显式步骤");
}
