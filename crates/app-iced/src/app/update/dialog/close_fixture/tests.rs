//! M559：对话框退场夹具的四条判据（闸门 / 钉住相位 / 退场轨迹 / 只交回一次 / NONE 即时）。
//!
//! ## 为什么不 `set_var("ULL_MOTION_FIXTURE_CLOSE_AT", …)`
//!
//! 那是**进程级写**，并行用例里别的线程正在读环境（先例：`app/update/motion_sync/tests.rs`
//! 明确拒绝 `set_var("ULL_MOTION","off")`）。所以夹具切成两半（与
//! `app/update/nav/fixture.rs` 的 `nav_fold_fixture` / `run_nav_fold` 同一个分法）：
//! [`App::dialog_close_fixture`] 只做「闸门 + 读环境」，[`App::close_dialog_at`] 是本体、收一个
//! **已解析**的帧号。下面每条用例都只碰本体——它正是产品路径真正执行的那一段
//! （`Message::Dialog(Dismiss)` → `on_dialog` → `close` → `begin_modal_close`）。
//!
//! ## 「钉住相位」与「单调下降」为什么分两段量
//!
//! `ULL_MOTION_AT` 的语义是**冻结时钟**（`Pump::elapsed_ms()` 恒为钉住值，已有守卫
//! `components/motion/tests/modal.rs::pinned_phase_freezes_the_clock`）⇒ 钉住期间进度按定义
//! 不变，量不出「逐帧下降」。所以第 ② 条拆成两段：①钉住相位那一帧必须**严格落在退场腿内部**
//! （这是出图能拍到中间帧的原因）②同一条退场腿在**走动的时钟**上必须严格单调↓到 0。
//!
//! ## 相位怎么「钉」
//!
//! 出图脚本用 `ULL_MOTION_AT=<ms>`；用例用 `motion::configure_for_test(STANDARD, Some(ms))`——
//! 两者落到泵里是同一个口（`start_now` / `elapsed_ms` 的钉住分支）。模态两腿是
//! `short4` 200ms（进）/ `short3` 150ms（出）：钉 120ms ⇒ 进 `t = 0.6`、出 `t = 0.8`，
//! 且**起点不是 1.0** 而是进场腿在 120ms 处的值（两条腿吃同一个钉住时钟）。

use std::path::PathBuf;

use unlucky_design::color::SchemeFlavor;
use unlucky_design::motion::MotionScale;
use unlucky_presenter::dialogs::{DialogKind, DialogSource};
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::components::motion::{self, modal_spec, ModalFrame, FRAME_MS};
use crate::app::message::Message;
use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 出图脚本用的钉住相位（`ULL_MOTION_AT=120`）。
const PIN_MS: f64 = 120.0;

/// 夹具在第 2 帧关门（与 `ULL_MOTION_FIXTURE_CLOSE_AT=2` 同一个数；第 3 帧才出图）。
const CLOSE_AT: u32 = 2;

/// 无窗口的 App（`screenshot` 决定 `App::has_screenshot()`——夹具闸门就是它）。
fn app_with(scale: MotionScale, screenshot: bool, pin: Option<f64>) -> App {
    motion::reset();
    motion::configure_for_test(scale, pin);
    let options = Options {
        screenshot: screenshot.then(|| PathBuf::from("wt-559-dialog-exit.png")),
        ..Options::default()
    };
    let mut app = App::with_presenter(
        options,
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    );
    app.watch_until = None;
    app.refresh_view();
    app
}

/// 队列里压一个确认框并重建视图（与用户点出删除确认同一形状）。
fn open_confirm(app: &mut App) {
    let _ = app.state.dialogs.push(
        DialogSource::UserAction,
        "删除世界",
        "不可撤销",
        DialogKind::Confirm {
            primary: "删除".to_string(),
            secondary: "取消".to_string(),
        },
    );
    app.view_dirty = true;
    app.refresh_view();
}

/// 把时间轴按 16 ms 一帧推到没有轨道为止（上限 200 帧，防死循环）。
fn settle() {
    let mut frames = 0;
    while motion::needs_frames() {
        motion::advance_by(FRAME_MS);
        frames += 1;
        assert!(
            frames < 200,
            "轨道没在跑完（钉住相位下时间轴不动，别在本函数里用）"
        );
    }
}

/// ① **产品路径读不到它**：没有 `--screenshot` 时入口恒 false，且不起退场轨。
///
/// 这里把帧号也调到命中（`frames = 2`）、框也开着 ⇒ 唯一能挡住它的只剩入口第一句闸门。
/// 抓得住：删掉 `dialog_close_fixture` 的 `if !self.has_screenshot()`（且本进程里恰好设着
/// `ULL_MOTION_FIXTURE_CLOSE_AT`）⇒ 退场起跑、`dialogs.current()` 被清，后两句都红；
/// 把闸门挪到读环境变量之后（同一结果）。
/// 抓不住：这个进程里**没设**变量时（`cargo test` 的常态）闸门删了也照样返回 false——那一半
/// 由「变量真的能关掉框」的用例与出图共同举证（`DevDocs/artifacts/dialogexit/`）。
#[test]
fn the_product_path_cannot_reach_the_close_fixture() {
    let mut app = app_with(MotionScale::STANDARD, false, Some(PIN_MS));
    open_confirm(&mut app);
    app.frames = CLOSE_AT;

    assert!(!app.has_screenshot(), "前提：这次进程没走截图通道");
    assert!(!app.dialog_close_fixture(), "产品路径读不到这个变量");
    assert!(
        app.state.dialogs.current().is_some(),
        "闸门挡住的必须是一整条路（框不许被关掉）"
    );
    assert!(!motion::modal_closing(), "不许起退场轨");
    assert!(!motion::needs_frames(), "一帧都不许多要");
}

/// ②a **钉住相位那一帧落在退场腿内部**（出图能拍到中间帧的引擎侧判据）。
///
/// 起手：先让 `sync_motion` 看见「队列里有框」⇒ 进场轨道起跑（钉住时起点恒 0）；第 2 帧夹具
/// 关门 ⇒ `from` = 进场腿在 120ms 处的进度（不是 1.0），退场 `t = 120 / 150 = 0.8`。
///
/// 抓得住：帧号判据换成毫秒（`frames` 对不上 ⇒ 没关）；`begin_modal_close` 的起点写死 1.0 / 0.0，
/// 或 `from` 没读「当前进度」（与引擎期望值对不上）；钉子漏调（消息没发 ⇒ 第一句红）。
/// **抓不住**只是「绕过 `on_dialog`」的变异：`begin_modal_close()` 自己也会起退场轨道、`from` 也
/// 一样（实测过）——那种变异由 ②b 的两枚 `on_dialog` 副作用与 ④ 钉。
/// 抓不住：这一帧**真的被画到屏幕上**（像素归出图那张图）。
#[test]
fn the_pinned_phase_lands_inside_the_exit_leg() {
    let mut app = app_with(MotionScale::STANDARD, true, Some(PIN_MS));
    open_confirm(&mut app);
    // 一条消息让 `sync_motion` 看见「队列里有框」⇒ 进场起跑（与真机顺序一致）。
    let _ = app.update(Message::Frame);
    assert!(motion::modal().visible, "前提：框已经在场（进场起跑）");
    app.frames = CLOSE_AT;

    assert!(app.close_dialog_at(CLOSE_AT), "夹具必须真的发出关闭消息");
    assert!(motion::modal_closing(), "退场轨道必须起跑");

    let spec = modal_spec();
    let enter_t = (PIN_MS / f64::from(spec.enter.duration.ms())) as f32;
    let exit_t = (PIN_MS / f64::from(spec.exit.duration.ms())) as f32;
    let from = spec.enter.easing.sample(enter_t);
    let expected = from * (1.0 - spec.exit.easing.sample(exit_t));
    let progress = motion::modal().progress;
    println!(
        "[m559] pinned {PIN_MS}ms: from={from:.4} expected={expected:.4} actual={progress:.4}"
    );

    assert!(
        progress > 0.1 && progress < 0.9,
        "钉住的相位必须严格落在退场腿**内部**，实测 {progress}"
    );
    assert!(
        (progress - expected).abs() < 1.0e-5,
        "退场相位必须等于引擎公式（from={from} × (1−eased)）：期望 {expected}，实测 {progress}"
    );
    assert!(motion::modal().visible, "退场途中这一层还要画");
}

/// ②b **实钟上退场严格单调↓到 0**（同一条腿，量的是轨迹而不是相位）。
///
/// 抓得住：①退场插值写成阶跃（`>` 变 `==` 的第一对就红）；②退场不落到 0（最后一句）；
/// ③**夹具没走用户那条路**——这条用两枚只在 `on_dialog` 里发生的副作用钉住：`close()` 的
/// `refresh_view`（「退场第一帧必须在这一拍画出来」）让 `refreshes` 涨，`DialogMessage::Dismiss`
/// 那一臂核销当前框登记的删除目标（M247）。把「发真实消息」换成「直接翻泵状态」（变异跑过，
/// 见 mission 报告）时这两枚都不发生——`begin_modal_close()` 自己也会起退场轨道，所以光看
/// `modal_closing()` / 进度轨迹**抓不住**它。
/// 抓不住：帧数的手感（出图 + `motion_spec_is_short_and_asymmetric`）。
#[test]
fn the_exit_leg_runs_strictly_down_to_zero() {
    let mut app = app_with(MotionScale::STANDARD, true, None);
    open_confirm(&mut app);
    let _ = app.update(Message::Frame);
    settle();
    assert_eq!(
        motion::modal(),
        ModalFrame {
            visible: true,
            progress: 1.0
        },
        "前提：进场走完、完全展开"
    );
    // M247：给当前框登记一个删除目标——`DialogMessage::Dismiss` 那一臂会核销它（用户点遮罩
    // 的同一条路）。直接翻泵状态不会走到那一臂。
    let dialog = app
        .state
        .dialogs
        .current()
        .map(|request| request.id)
        .expect("前提：框在队列里");
    app.state.saves.ask_delete(dialog, "Better World");
    let drains = app.refreshes;
    app.frames = CLOSE_AT;

    assert!(app.close_dialog_at(CLOSE_AT), "夹具必须真的发出关闭消息");
    assert!(
        app.state.dialogs.current().is_none(),
        "逻辑状态必须在用户动作那一拍就关（消息真的走了 on_dialog）"
    );
    assert!(
        app.refreshes > drains,
        "退场第一帧必须在关的那一拍重画（`close()` 里的 `refresh_view`，M256 r1 P3-1）"
    );
    assert!(
        app.state.saves.confirm.is_none(),
        "点遮罩那条路必须核销当前框登记的删除目标（M247）"
    );
    assert!(
        app.dialog_model.is_some(),
        "画面留到退场走完（不是硬跳）：refresh_view 在 modal_closing 期间保留旧框"
    );

    let mut trace = vec![motion::modal().progress];
    let mut frames = 0;
    while motion::needs_frames() {
        motion::advance_by(FRAME_MS);
        trace.push(motion::modal().progress);
        frames += 1;
        assert!(frames < 200, "退场轨道没在跑完");
    }
    println!("[m559] dialog exit frames = {frames}, trace = {trace:?}");

    assert!(frames > 0, "退场不许一帧走完");
    assert_eq!(trace.last().copied(), Some(0.0), "退场必须落到**严格** 0");
    for pair in trace.windows(2) {
        assert!(pair[1] < pair[0], "退场必须严格单调↓：{pair:?}");
    }
    assert_eq!(motion::modal(), ModalFrame::HIDDEN, "走完即收起");
}

/// ③ **`take_modal_closed()` 恰好交回一次**，且 `sync_motion` 取走之后才丢旧画面。
///
/// 抓得住：`Pump::expire` 在退场到期那拍不置 `close_pending`（框的旧画面永远不丢）；
/// 置两次（下一次开框会被上一次的「已关」提前清掉）；`sync_motion` 那一支不消费（模型留着残影）。
/// 抓不住：残影在屏幕上到底有多明显（像素归出图）。
#[test]
fn the_close_is_handed_back_exactly_once() {
    let mut app = app_with(MotionScale::STANDARD, true, None);
    open_confirm(&mut app);
    let _ = app.update(Message::Frame);
    settle();
    app.frames = CLOSE_AT;
    assert!(app.close_dialog_at(CLOSE_AT));

    assert!(motion::modal_closing(), "前提：退场在跑");
    assert!(
        !motion::take_modal_closed(),
        "退场途中不许交回「已关」（那会让框在缩小的半路消失）"
    );
    settle();
    assert_eq!(motion::modal(), ModalFrame::HIDDEN, "前提：退场走完");
    assert!(
        app.dialog_model.is_some(),
        "取走之前旧画面必须还在（退场走完 ≠ 已经收下）"
    );

    // `sync_motion` 是 `update` 的收尾那一段：它取走「已关」并丢掉旧画面。
    app.sync_motion();
    assert!(app.dialog_model.is_none(), "取走之后当拍丢掉旧画面");
    assert!(
        !motion::take_modal_closed(),
        "只交回一次：第二次必须是 false（否则下一次开框会被提前清掉）"
    );

    // 再同步一次也不许把画面「复活」或再交回一次。
    app.sync_motion();
    assert!(app.dialog_model.is_none());
    assert!(!motion::take_modal_closed());
}

/// ④ **`MotionScale::NONE` 下关框仍是即时的**（新钩子不许把它变成两拍）。
///
/// `close()` 的契约（`app/update/dialog.rs`）：`begin_modal_close()` 返回 true ⇒ 逻辑与画面
/// **同一拍**清掉，`modal_closing()` 恒假。夹具只是发了一条与用户点击相同的消息，不许改变这条。
///
/// 抓得住：夹具漏掉 `close()` 的 `refresh_view`（NONE 下没有退场可等，画面当拍不清 ⇒
/// `dialog_model.is_none()` 那句红——「直接翻泵状态」的变异实测就红在这里）；
/// `begin_modal_close` 的 `is_off()` 早退被删（会起一条 0 时长退场 ⇒ `needs_frames()` 为真、
/// 迟一拍才清）；`take_modal_closed` 的分支写反（NONE 下不许有「待关」）。
/// 抓不住：关掉动效时用户看不看得见「框没了」（这是定义）。
#[test]
fn motion_off_closes_the_dialog_in_the_same_frame() {
    let mut app = app_with(MotionScale::NONE, true, None);
    open_confirm(&mut app);
    let _ = app.update(Message::Frame);
    assert!(
        !motion::needs_frames(),
        "关着动效：框开着也不占帧（`Open` 是稳态）"
    );
    assert!(app.dialog_model.is_some(), "前提：框画出来了");
    app.frames = CLOSE_AT;

    assert!(app.close_dialog_at(CLOSE_AT));
    assert!(app.state.dialogs.current().is_none(), "逻辑当拍关");
    assert!(!motion::modal_closing(), "NONE 下不许留退场");
    assert!(
        app.dialog_model.is_none(),
        "画面当拍清（不因新钩子变成两拍）"
    );
    assert!(!motion::needs_frames(), "一帧都不许多要");
    assert!(!motion::take_modal_closed(), "没有退场就没有「待关」");
}
