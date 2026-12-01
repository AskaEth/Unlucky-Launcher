//! M349 用例的夹具：一条建议事实 + 只记账的后端 + 「喂进产品路径 / 取当前这一屏」两个动作。
//!
//! 夹具与会话分开住（用例仍在 `m349.rs`）：五个判据共用同一套事实构造，任何一条用例都不该为了
//! 行数被切走——这里搬的只是「怎么造事实、怎么把事实送进 `App`」。

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_core::game::java::{MEASURED_LEGACY_JAVA, MEASURED_LEGACY_VERSION};
use unlucky_i18n::catalog::{Catalog, Key};
use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    AdvisoryEvidence, AdvisoryTier, AppCommand, AppEvent, Backend, CoreEvent, JavaGuardDirection,
    LaunchBlockedView,
};
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 一条建议事实（`tier` 决定正文那一句）；`evidence` 用 core 常量填，与真实事件同源。
/// `install_major = Some(8)`：**没钉过实例 Java** 的正常那档（可一键装）。
pub(super) fn advisory(
    version_id: &str,
    name: &str,
    actual: u32,
    tier: AdvisoryTier,
) -> LaunchBlockedView {
    LaunchBlockedView {
        id: version_id.to_string(),
        name: name.to_string(),
        version_id: version_id.to_string(),
        direction: JavaGuardDirection::Advisory(tier),
        required_min: 8,
        required_max: None,
        actual,
        install_major: Some(8),
        evidence: Some(AdvisoryEvidence {
            version_id: MEASURED_LEGACY_VERSION.to_string(),
            java: MEASURED_LEGACY_JAVA,
        }),
    }
}

/// **钉过实例 `launch.javaPath`** 的那一档（复审 r2 P2-1）：装机出口落地不了 ⇒ `None`。
pub(super) fn pinned_advisory(actual: u32) -> LaunchBlockedView {
    LaunchBlockedView {
        install_major: None,
        ..advisory("1.7.10", "怀旧服 1.7.10", actual, AdvisoryTier::Unmeasured)
    }
}

/// 目录里那句建议（用 core 给的数字渲染）——**界面与命令行都该说出这一句**。
pub(super) fn expected_sentence(lang: Lang, key: Key, view: &LaunchBlockedView) -> String {
    let evidence = view.evidence.as_ref().expect("建议必须带证据");
    let min = view.required_min.to_string();
    let actual = view.actual.to_string();
    let measured_java = evidence.java.to_string();
    Catalog::of(lang).render(
        key,
        &[
            ("version", &view.version_id),
            ("min", &min),
            ("actual", &actual),
            ("measured_version", &evidence.version_id),
            ("measured_java", &measured_java),
        ],
    )
}

/// 记下 `dispatch` 的后端（只观察，不回事件）。
#[derive(Default)]
struct RecorderBackend {
    dispatched: Rc<RefCell<Vec<AppCommand>>>,
}

impl Backend for RecorderBackend {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatched.borrow_mut().push(command);
    }
}

pub(super) fn recording() -> (App, Rc<RefCell<Vec<AppCommand>>>) {
    let dispatched = Rc::new(RefCell::new(Vec::new()));
    let backend = RecorderBackend {
        dispatched: Rc::clone(&dispatched),
    };
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        unlucky_design::color::SchemeFlavor::Light,
        Box::new(backend),
        SettingsBridge::memory_only(),
    );
    app.pin_language(Lang::ZhCn);
    (app, dispatched)
}

/// 把一条建议喂进产品路径（`AppState::apply` + `refresh_view`，与真 host 同一条）。
pub(super) fn deliver(app: &mut App, view: &LaunchBlockedView) {
    app.state
        .apply(AppEvent::Core(CoreEvent::LaunchBlocked(Box::new(
            view.clone(),
        ))));
    app.refresh_view();
}

/// 当前这一屏（走产品函数 `dialog_modal`）。
pub(super) fn shown(app: &mut App) -> crate::app::dialog::Modal {
    app.dialog_modal().expect("建议事件到达后必须有一屏")
}
