//! M580：**不在屏上的页模型不重建**（下载页的 1132 行 / 日志页整份 JSONL 的行克隆）。
//!
//! ## 抓得住什么
//!
//! 用户报「每点一个按钮 / 每切一页卡半秒」。M580 的量法（`ULL_PERF_LOG=1`）把 `refresh_view`
//! 拆成段之后，最贵的一段是 **不是为了这一屏** 而建的数据：
//!
//! | 段 | 谁读它 | 不在那一页时 |
//! |---|---|---|
//! | `model.download`（`Download::from_snapshot`） | 只有下载页 | 白建 1132 行 `VersionRow` |
//! | `model.logs`（`logs_model`） | 只有日志页 | 白克隆整份 JSONL |
//!
//! 修法在 `view/model_build.rs` 的 `Reuse`：离开那一页时把模型**搬**进 `Reuse`，下次刷新原样
//! 搬回来（不克隆、不重建），只有**重新进入那一页**才重建。
//!
//! ## 抓不住什么
//!
//! 具体省了多少毫秒（那要看 `ULL_PERF_LOG` 的真机日志，报告里有同一套步骤的修前 / 修后数字）；
//! 也抓不住「屏幕上看不出差别」（那要像素，见报告「没验的部分」）。

use unlucky_design::color::SchemeFlavor;
use unlucky_design::motion::MotionScale;
use unlucky_presenter::dto::{LogLevel, LogLine, VersionKind, VersionSummary};
use unlucky_presenter::router::Route;

use crate::app::message::Message;
use crate::pages;

use super::{headless, screenshot_options};

fn app() -> super::App {
    // 动效开着：换页过渡的「旧页」才会留在 `previous_view` 里（关掉时 `sync_motion` 当场丢掉）。
    crate::app::components::motion::reset();
    crate::app::components::motion::configure_for_test(MotionScale::STANDARD, None);
    let mut app = headless(screenshot_options(), SchemeFlavor::Light);
    app.set_main_window(iced::window::Id::unique());
    app
}

fn version(id: &str, kind: VersionKind) -> VersionSummary {
    VersionSummary {
        id: id.to_string(),
        kind,
        released: "2026-01-01".to_string(),
        installed: false,
    }
}

/// **日志页的整份 JSONL 只在日志页上建**：别的页刷新时它必须原样搬过来，回到日志页才重建。
///
/// 抓得住：①`model_build` 又变成「无条件 `logs_model`」（sentinel 在实例页上会被冲掉 ⇒ 第二条红）；
/// ②修成「永远不建」（回到日志页仍为空 ⇒ 第三条红，正是「修完变空白」那种回归）。
/// 抓不住：省下的毫秒数（见模块文档）。
#[test]
fn the_jsonl_model_is_only_built_on_the_logs_screen() {
    let mut app = app();
    // 3 万行：判据不是耗时，而是「有没有克隆这一整个向量」。
    app.state.log_lines = (0..30_000)
        .map(|index| LogLine {
            text: format!("[12:00:00] [main/INFO]: line {index}"),
            level: LogLevel::Info,
        })
        .collect();
    app.view_dirty = true;
    app.refresh_view();

    assert_eq!(app.state.route(), &Route::Instances, "前提：出厂停在实例页");
    assert!(
        app.view.logs.lines.is_empty(),
        "不在日志页 ⇒ 不许克隆整份 JSONL"
    );
    assert_eq!(app.state.log_lines.len(), 30_000, "源数据一个字节都不许动");

    // 在实例页上把日志模型打一个 sentinel：下一拍如果又「无条件重建」，它会被冲掉。
    app.view.logs.status = Some("sentinel".to_string());
    app.view_dirty = true;
    app.refresh_view();
    assert_eq!(
        app.view.logs.status.as_deref(),
        Some("sentinel"),
        "隐藏页的模型必须**搬**过来复用，不许重建"
    );

    // 真正进入日志页：必须重建（修成「永远不建」的话这里是空的）。
    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Logs)));
    assert_eq!(
        app.view.logs.lines.len(),
        30_000,
        "回到日志页必须把行建出来（页面不能永远空白）"
    );
    assert_ne!(
        app.view.logs.status.as_deref(),
        Some("sentinel"),
        "进入日志页是一次真重建（不是搬上一帧那份）"
    );

    // 离开（换页）：当前模型不持有隐藏页数据，但**旧页那一份留给退场腿**（不搬走、不克隆）。
    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Settings)));
    assert!(
        app.view.logs.lines.is_empty(),
        "换页之后当前模型不持有日志页数据"
    );
    assert_eq!(
        app.previous_view
            .as_ref()
            .expect("换页过渡期必须留住旧页")
            .logs
            .lines
            .len(),
        30_000,
        "退场腿画的仍是旧页那一份（搬走它会让旧页在滑出时变空白）"
    );

    // 回到日志页：仍然重建（页面不能永远空白）。
    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Logs)));
    assert_eq!(app.view.logs.lines.len(), 30_000);
}

/// **下载页的分类与行跨页保留**：离开下载页不重建（行还在），回到下载页重建且分类不丢。
///
/// 抓得住：①分类被隐藏页的默认值冲回 `All`（第三条红）；②回到下载页行是空的（第四条红）。
#[test]
fn the_download_model_survives_a_trip_to_another_screen() {
    let mut app = app();
    app.state.versions = vec![
        version("1.20.4", VersionKind::Release),
        version("1.21-snapshot", VersionKind::Snapshot),
    ];

    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Download)));
    assert_eq!(app.view.download.rows.len(), 2, "下载页上必须建出行");

    // 选「正式版」：product 通路（页面消息 → AppCommand::ListVersions + 重建）
    let _ = app.update(Message::Page(pages::Message::SetCategory(
        pages::Category::Release,
    )));
    assert_eq!(app.view.download.category, pages::Category::Release);

    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Settings)));
    assert_eq!(
        app.view.download.category,
        pages::Category::Release,
        "离开下载页时模型是搬走的，分类不许被默认值冲掉"
    );

    let _ = app.update(Message::Page(pages::Message::Navigate(Route::Download)));
    assert!(
        !app.view.download.rows.is_empty(),
        "回来时行要建出来（修复不许把页面修成空白）"
    );
    assert_eq!(
        app.view.download.category,
        pages::Category::Release,
        "回来时分类仍必须是用户选的那一档"
    );
}
