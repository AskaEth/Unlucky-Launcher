//! M545：折叠夹具的判据（反例 / 正例 / 幂等）+ 词表 + 闸门。
//!
//! ## 为什么不 `set_var("ULL_NAV_FOLD_FIXTURE", …)`
//!
//! 那是**进程级写**，并行用例里别的线程正在读环境（先例：`app/update/motion_sync/tests.rs:252`
//! 明确拒绝 `set_var("ULL_MOTION","off")`）。所以夹具切成两半：①`App::nav_fold_fixture` 只做
//! 「闸门 + 读环境」②`App::run_nav_fold` 是本体、收一个**已解析**的夹具。下面每条用例都只碰 ②
//! ——它正是产品路径真正执行的那一段（`Message::ToggleNav` → `on_toggle_nav` → `observe_nav`）。
//!
//! ## 相位怎么「钉」
//!
//! 出图脚本用 `ULL_MOTION_AT=<ms>`；用例用 `motion::configure_for_test(STANDARD, Some(ms))`——两者
//! 落到泵里是同一个口（`components/motion/pump/mod.rs` 的 `start_now` / `elapsed_ms`：钉住时轨道
//! 起点恒为 0、采样恒用钉住值），只是叠了一层「不读系统减少动效」的测试专用定档。
//!
//! 折叠腿是 `short4` 200ms（`components/motion/transition.rs` 的 `rail_spec`）：钉 170ms ⇒ 时间比
//! `170 / 200 = 0.85`，`EmphasizedAccelerate` 在同一相位给 `eased ≈ 0.574`。**折叠的方向是 1 → 0**，
//! 所以采到的进度是 `1 − eased`，轨宽 = `64 + 24 × (1 − 0.574)` ≈ **74.23**（与实跑值、出图那张一致）。
//! 下面**不写死这个数**：断言的是「严格介于两端之间」（语义判据），数值只进 `--nocapture` 的输出。

use super::*;
use crate::app::components::motion::{self, FRAME_MS};
use crate::app::update::boot_env::{self, NavFoldFixture};
use crate::cli::Options;
use crate::theme::Families;
use std::path::PathBuf;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::motion::MotionScale;
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 两个端点（`design::spacing` 的令牌：展开 88 / 折叠 64）。
const EXPANDED: f32 = 88.0;
const COLLAPSED: f32 = 64.0;

/// 出图脚本用的钉住相位（`ULL_MOTION_AT=170`）。
const PIN_MS: f64 = 170.0;

/// 有窗口、首屏重建过一次、三样「独立点灯」的状态清掉的 App（与 `update/nav.rs` 的 `app_with` 同构）。
///
/// `screenshot` 决定 `App::has_screenshot()`——夹具闸门①就是它。
fn app_with(screenshot: bool, pin: Option<f64>) -> App {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, pin);
    let options = Options {
        screenshot: screenshot.then(|| PathBuf::from("wt-545-nav-fold.png")),
        ..Options::default()
    };
    let mut app = App::with_presenter(
        options,
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    );
    app.set_main_window(iced::window::Id::unique());
    app.refresh_view();
    app.watch_until = None;
    app.settings.java.scanning = None;
    app
}

/// **反例**：没设 `ULL_NAV_FOLD_FIXTURE` 时，开机那一拍不许有左轨轨道。
///
/// 抓得住：把 `App::motion_fixture` 里那句 `self.nav_fold_fixture()` 换成「无条件发 ToggleNav」、
/// 或者把闸门改成「没有变量也翻一次」——轨道集合里立刻多出 `nav` 这条 key，第一句就红。
/// 抓不住：`nav_fold_fixture` 压根没被 `motion_fixture` 调用（那等于没接线，但本用例断言的是
/// 「不该有」，少了调用照样绿）——那条接线由正例 + 出图路径共同举证。
#[test]
fn without_the_fixture_the_boot_epoch_inserts_no_nav_track() {
    let mut app = app_with(true, None);
    assert!(
        boot_env::env_nav_fold_fixture().is_none(),
        "前提：这个进程里没设 ULL_NAV_FOLD_FIXTURE（只有出图脚本会设）"
    );

    // 「开机」这一拍：`on_frame` 的取证分支（`app/update.rs` 的 `frames <= 2`）调的就是它。
    app.motion_fixture();
    app.motion_fixture();
    assert!(
        !motion::nav_running(),
        "轨道集合里不该有 nav 这条 key：没有人发过 ToggleNav"
    );
    assert_eq!(
        app.nav_rail_width(),
        EXPANDED,
        "没有轨道 ⇒ 采样必须是**严格**端值，不是「差不多到位」"
    );

    // 连推三十拍也不许自己冒出来（防止「某一拍凭空起跑」这类回归）。
    for _ in 0..30 {
        motion::advance_by(FRAME_MS);
        assert!(!motion::nav_running(), "没有夹具就必须一直没有左轨轨道");
    }
    assert_eq!(app.nav_rail_width(), EXPANDED);
}

/// **正例**：夹具 + 钉住相位 ⇒ 这一帧的轨宽严格落在两端之间，且这一帧的订阅表看得见左轨轨道。
///
/// 任务书②的「帧数 > 0」**不在本用例里**：泵只记一个全局 `samples`，没有按轨道计帧的口，而
/// `motion::nav_running()` 是 **bool**（「这条 key 在不在」）。真帧数与整条轨迹由
/// `the_fixture_run_has_middle_frames_and_lands_on_the_collapsed_end`（13 帧）覆盖。
///
/// 抓得住：①夹具根本没发消息（没有轨道 ⇒ 宽度停在 88）；②方向的映射被改反（`Collapse` 走到展开端
/// ⇒ 当前档已在终点 ⇒ 不发消息 ⇒ 宽度 88）；③`observe_nav` 的起跑被删（只翻 prefs ⇒ 宽度一步到底）。
/// 三条**都红在第一句**「严格介于两端之间」——这正是本用例要咬住的那件事。
/// 抓不住：像素（真机那张图归 `DevDocs/artifacts/motionfix2/`）；曲线的形状（`components/motion` 的表）。
#[test]
fn a_pinned_phase_lands_strictly_between_the_two_ends() {
    let mut app = app_with(true, Some(PIN_MS));
    let fired = app.run_nav_fold(NavFoldFixture::Collapse);

    // **关键断言**（变异验证就红在这一句）：钉住的相位必须落在折叠途中。
    let width = app.nav_rail_width();
    assert!(
        width > COLLAPSED && width < EXPANDED,
        "钉住的相位必须严格介于两端之间，实测 {width}（fired={fired}）"
    );
    println!("[nav] pinned {PIN_MS}ms: width = {width:.2}");

    assert!(fired, "夹具必须真的发出一条 Message::ToggleNav");
    // 这一帧订阅表必须看得见左轨轨道：`Pump::nav` 是 `Option`，「key 存在」= 它与 `nav_progress`
    // 的分支成立。**这一句验的不是「推了几帧」**（那是上面那条 13 帧的用例）。
    assert!(
        motion::nav_running(),
        "这一帧的订阅表必须看得见左轨轨道（nav 这条 key 存在）"
    );
    assert!(
        app.state.prefs.nav_collapsed,
        "终点档必须是折叠（Collapse）——方向映射的另一半"
    );
}

/// **幂等**：同一帧内采样两次，结果**逐位**一致（采样是只读的，不许自己起跑或掐掉轨道）。
#[test]
fn two_samples_in_the_same_frame_are_bit_identical() {
    let mut app = app_with(true, Some(PIN_MS));
    assert!(app.run_nav_fold(NavFoldFixture::Collapse));

    let first = app.nav_rail_width();
    let second = app.nav_rail_width();
    assert_eq!(
        first.to_bits(),
        second.to_bits(),
        "同一帧两次采样必须逐位一致：{first} vs {second}"
    );
    assert!(
        first > COLLAPSED && first < EXPANDED,
        "前提：这一帧本来就在途中，实测 {first}"
    );
    assert!(motion::nav_running(), "采样不许把在跑的轨道掐掉");
}

/// **轨迹**（不钉相位）：夹具起跑的这条轨道真的走完，中间帧数 > 0、单调不增、终点严格 64。
///
/// 抓得住：夹具只翻 prefs 不起跑（`frames == 0` 且端点瞬间到底）；起跑方向反了（首帧不是 88、
/// 末帧不是 64）。像素与手感归出图。
#[test]
fn the_fixture_run_has_middle_frames_and_lands_on_the_collapsed_end() {
    let mut app = app_with(true, None);
    assert!(
        app.run_nav_fold(NavFoldFixture::Collapse),
        "夹具必须先真的起跑"
    );

    let mut widths = vec![app.nav_rail_width()];
    let mut frames = 0usize;
    while motion::nav_running() {
        motion::advance_by(FRAME_MS);
        widths.push(app.nav_rail_width());
        frames += 1;
        assert!(frames < 200, "左轨轨道没跑完");
    }
    println!("[nav] fixture frames = {frames}: {widths:?}");

    assert!(frames > 0, "该轨道的帧数必须 > 0");
    assert!(
        widths
            .iter()
            .any(|width| *width > COLLAPSED && *width < EXPANDED),
        "必须有中间帧（折叠不是一帧到底）：{widths:?}"
    );
    assert_eq!(
        widths.first().copied(),
        Some(EXPANDED),
        "起跑那一帧还在展开档"
    );
    assert_eq!(
        widths.last().copied(),
        Some(COLLAPSED),
        "终值必须**严格**是 64"
    );
    for pair in widths.windows(2) {
        assert!(pair[1] <= pair[0], "折叠必须单调不增：{pair:?}");
    }
}

/// **词表与方向**：两个词逐字、方向一一对应、其余一律认不出。
#[test]
fn the_vocabulary_is_exactly_collapse_and_expand() {
    assert_eq!(
        NavFoldFixture::parse("collapse"),
        Some(NavFoldFixture::Collapse)
    );
    assert_eq!(
        NavFoldFixture::parse(" expand "),
        Some(NavFoldFixture::Expand),
        "首尾空白要吃掉（环境变量里常见）"
    );
    for junk in ["Collapse", "fold", "", "collapse!", "1"] {
        assert_eq!(NavFoldFixture::parse(junk), None, "{junk:?} 不该被认出来");
    }
    assert!(NavFoldFixture::Collapse.target_collapsed());
    assert!(!NavFoldFixture::Expand.target_collapsed());
    assert_eq!(NavFoldFixture::Collapse.key(), "collapse");
    assert_eq!(NavFoldFixture::Expand.key(), "expand");
}

/// **闸门**：没有 `--screenshot` 时入口一律返回 false（产品路径读不到那个变量）。
///
/// 抓得住：把闸门那一句删掉——但那要求进程里真设着 `ULL_NAV_FOLD_FIXTURE`，所以本用例在没设时
/// 只保证「这不回归」；真正的承重证据是出图（`DevDocs/artifacts/motionfix2/`）与
/// `app/state/construct.rs` 那处同族闸门的先例。
#[test]
fn the_product_path_cannot_reach_the_fixture() {
    let mut app = app_with(false, Some(PIN_MS));
    assert!(!app.has_screenshot(), "前提：这次进程没走截图通道");
    assert!(!app.nav_fold_fixture(), "产品路径读不到这个变量");
    assert!(
        !motion::nav_running(),
        "闸门挡住的必须是一整条路，不只是返回值"
    );
    assert_eq!(app.nav_rail_width(), EXPANDED);
}
