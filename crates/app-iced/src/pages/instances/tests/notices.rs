//! M722（NOTICEUI ③）：通知条真的进了实例页控件树。
//!
//! iced 0.14 的 `Element` 没有内省接口，所以判据是组件自己的**取样口**
//! （`components::notice::take_rendered`）：`notice::banner` 每画一条就把 `NoticeView.id` 记下来。
//! 它证明「这条 id 被画了、并且这一帧只画了一次」，不证明像素坐标（那由出图负责）。

use unlucky_design::color::SchemeFlavor;
use unlucky_design::typography::Platform;
use unlucky_presenter::dto::{LaunchArgsView, NoticeLevel, NoticeView, ISOLATION_SWITCHED_CODE};
use unlucky_presenter::prefs::{InstanceView, TileSize};
use unlucky_presenter::router::NavSection;

use crate::app::components::notice;
use crate::pages::layout::{self, PaneKit};
use crate::pages::model::{Instances, ScanPhase};
use crate::pages::{LaunchForm, Model, Screen};
use crate::theme::{Families, Ui};

use super::super::grid::View;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn ui() -> Ui {
    Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
}

fn model() -> Model {
    let mut model = Model::new(
        Screen::Instances,
        1180.0,
        760.0,
        Some(NavSection::Instances),
    );
    model.instances = Instances {
        rows: Vec::new(),
        detail: None,
        scan: ScanPhase::Ready,
        rescan_pending: false,
        leaving: Vec::new(),
    };
    model
}

fn render(notices: &[NoticeView]) {
    let ui = ui();
    let form = LaunchForm::from_view(None, &LaunchArgsView::default());
    let model = model();
    let metrics = layout::frame_metrics(PaneKit::ListDetail, model.window_width);
    let view = View {
        mode: InstanceView::Tiles,
        tile_size: TileSize::Medium,
        query: "",
        source: None,
        isolation: None,
        busy: false,
        notices,
    };
    let element = super::view(&ui, metrics, &model, &form, view);
    drop(element);
}

fn notice(id: &str) -> NoticeView {
    NoticeView::keyed(
        id,
        NoticeLevel::Warn,
        ISOLATION_SWITCHED_CODE,
        Vec::new(),
        "body passthrough",
    )
}

/// 判据 A：注入一条 `NoticeView` ⇒ 控件树里出现、id 可读；每条**一帧只画一次**。
///
/// 反例（判据 D）：把 `pages/instances.rs` 末尾的通知条分支删掉（改回只返回 `frame::page`）
/// ⇒ 这里 `take_rendered()` 为空，第一句红。
#[test]
fn an_injected_notice_reaches_the_widget_tree_exactly_once() {
    notice::take_rendered();
    let notices = vec![notice("isolation:demo")];
    render(&notices);
    assert_eq!(
        notice::take_rendered(),
        vec!["isolation:demo".to_string()],
        "通知条没有进控件树（或同一帧画了两遍）"
    );
}

/// 判据 C（UI 侧）：快照里有几条就画几条，**不去重、不重复**；presenter 的去重是唯一那份。
#[test]
fn the_banner_count_follows_the_snapshot_without_duplicating() {
    notice::take_rendered();
    let notices = vec![notice("a"), notice("b")];
    render(&notices);
    assert_eq!(
        notice::take_rendered(),
        vec!["a".to_string(), "b".to_string()],
        "两条通知必须各画一条（顺序 = 快照顺序）"
    );
}

/// 没有通知时树形与改前一致：一条都不画。
#[test]
fn no_notice_draws_no_banner() {
    notice::take_rendered();
    render(&[]);
    assert!(
        notice::take_rendered().is_empty(),
        "空快照不该画出任何通知条"
    );
}
