//! 导入向导浮层的**独立轨道**（M549）：四条判据 + 一条中途反向。
//!
//! 与 `modal.rs` / `nav.rs` 同一口径（M257 §7-7）：**不靠像素比对**——像素只能证明「某一张图里
//! 卡片是多大」，证明不了「中间有十几帧」与「关完只交回一次」。
//!
//! 与另外两组不同的是：这里走**门面**（`motion::observe_adopt` / `motion::adopt`）而不是本地
//! `Pump`。因为第 ④ 条要问的正是「门面这一层两条轨道会不会串」（adopt 开着时 `motion::modal()`
//! 仍是 `ModalFrame::HIDDEN`），而门面背后是进程内唯一那条时间轴（thread-local，`#[test]`
//! 各跑一个线程 ⇒ 天然隔离）。

use unlucky_design::motion::MotionScale;

use crate::app::components::motion::{
    adopt, advance_by, begin_adopt_close, configure_for_test, modal, needs_frames, observe_adopt,
    observe_modal, take_adopt_closed, take_modal_closed, ModalFrame, Pump, FRAME_MS,
};

/// 把时间轴按 16 ms 一帧推到没有轨道为止（上限 100 帧，防死循环）。
fn settle() -> u32 {
    let mut frames = 0;
    while needs_frames() {
        advance_by(FRAME_MS);
        frames += 1;
        assert!(frames < 100, "轨道没在跑完，疑似 `expire` 漏了这条新轨道");
    }
    frames
}

/// ① **`MotionScale::NONE` 下严格等于终值，且一帧都不要。**
///
/// 抓得住：把 `Pump::adopt_track` 的 `is_off()` 分支删掉（插一条 0 时长轨道 ⇒ 进度仍是终值，但
/// `needs_frames()` 会有一拍为真 ⇒「一帧都不要」红）；把 `begin_adopt_close` 的 `is_off()`
/// 早退删掉（关着动效还起一条退场 ⇒ `take_adopt_closed` 会多出一次待关）。
/// 抓不住：中间帧该不该存在（NONE 下不许有，这是定义）。
#[test]
fn motion_scale_none_keeps_the_wizard_strictly_open_and_asks_for_no_frames() {
    configure_for_test(MotionScale::NONE, None);

    assert!(!observe_adopt(true), "NONE 下不许起跑轨道");
    assert!(
        adopt().visible,
        "开着就得画（缩放与遮罩都退化成静息值，不是「不画」）"
    );
    assert_eq!(adopt().progress, 1.0, "NONE 的终值必须**逐位**是 1.0");
    assert!(!needs_frames(), "NONE 下一帧都不许要");

    assert!(begin_adopt_close(), "关着动效 ⇒ 当场关，不留 0 时长退场");
    assert_eq!(adopt(), ModalFrame::HIDDEN, "当场关就是 HIDDEN");
    assert!(!take_adopt_closed(), "没有退场就没有「待关」");
    assert!(!needs_frames());
}

/// ② **进场：帧数落在预期区间、严格单调↑、终值严格 1.0、进稳态后不再要帧。**
///
/// 抓得住：①时长从 200ms 改成 600ms（帧数窜到 38）或改成 0（一帧跳完）；②`Adopt::expire`
/// 的进场分支也置 `close_pending`（多交回一次「已关」⇒ `Form::clear` 会在正常打开后把内容清掉）；
/// ③插值写成阶跃（单调性断言里的 `>` 变成 `==`）；④进稳态还占着轨道（`needs_frames()` 为真 ⇒
/// 向导开着几分钟就烧几分钟的帧）。
/// 抓不住：观感（缩放好不好看）——那要出图（`DevDocs/artifacts/adoptmotion/`）。
#[test]
fn opening_the_wizard_runs_the_expected_frames_monotonically_to_one() {
    configure_for_test(MotionScale::STANDARD, None);

    assert!(observe_adopt(true), "打开必须起跑进场");
    assert!(adopt().visible);
    assert!(
        adopt().progress < 0.1,
        "起手时必须是收起状态，实测 {}",
        adopt().progress
    );

    let mut trace = vec![adopt().progress];
    let mut frames = 0;
    while needs_frames() {
        advance_by(FRAME_MS);
        trace.push(adopt().progress);
        frames += 1;
        assert!(frames < 100, "进场轨道没在跑完");
    }
    assert!(
        (11..=14).contains(&frames),
        "200ms / 16ms 应落在 11~14 帧，实测 {frames} 帧"
    );
    assert_eq!(trace.last().copied(), Some(1.0), "终值必须**严格** 1.0");
    for pair in trace.windows(2) {
        assert!(pair[1] > pair[0], "进场必须严格单调↑：{pair:?}");
    }
    assert_eq!(
        adopt(),
        ModalFrame {
            visible: true,
            progress: 1.0
        }
    );
    assert!(!needs_frames(), "进稳态之后一帧都不许要（向导可能开很久）");
    assert!(
        !observe_adopt(true),
        "已经开着 ⇒ 不重新起跑（每拍调一次的前提）"
    );
    assert!(!take_adopt_closed(), "进场到期**不是**「已关」");
}

/// ③ **退场：严格单调↓到严格 0，走完即 HIDDEN，`take_adopt_closed()` 恰好交回一次。**
///
/// 抓得住：①进 / 出两腿对调（退场变成 200ms 且向上走 ⇒ 帧数与单调方向同时红）；②单调判据写成
/// `>=`（第一对相等的采样就红）；③`take_adopt_closed` 不交回（向导永远关不掉）或交回两次
/// （下一轮打开会被提前清内容）。
/// 抓不住：退场那一帧**真的被画出来**（单测证明不了像素）——那条由落场钩子
/// `ULL_MOTION_FIXTURE_CLOSE_AT` + `DevDocs/artifacts/adoptmotion/` 的图钉。
#[test]
fn closing_the_wizard_runs_the_exit_leg_down_to_zero_and_hands_the_close_back_once() {
    configure_for_test(MotionScale::STANDARD, None);
    observe_adopt(true);
    let enter_frames = settle();
    assert_eq!(
        adopt(),
        ModalFrame {
            visible: true,
            progress: 1.0
        },
        "前提：完全展开"
    );

    assert!(!begin_adopt_close(), "有动效时不许当场关");
    assert!(adopt().visible, "退场途中这一层还要画");

    let mut trace = vec![adopt().progress];
    let mut frames = 0;
    while needs_frames() {
        advance_by(FRAME_MS);
        trace.push(adopt().progress);
        frames += 1;
        assert!(frames < 100, "退场轨道没在跑完");
    }
    assert_eq!(trace.last().copied(), Some(0.0), "退场必须落到**严格** 0");
    for pair in trace.windows(2) {
        assert!(pair[1] < pair[0], "退场必须严格单调↓：{pair:?}");
    }
    assert!(
        frames < enter_frames,
        "退场（{frames} 帧）必须短于进场（{enter_frames} 帧）"
    );
    assert_eq!(adopt(), ModalFrame::HIDDEN, "走完即收起");
    assert!(take_adopt_closed(), "必须交回一次「已关」");
    assert!(
        !take_adopt_closed(),
        "只交回一次（重复交回会把下一轮的内容提前清掉）"
    );
}

/// ④ **与模态互不干扰**（M547 否掉「给模态轨加 owner 参数」的那个方案，这条就是它的判据）。
///
/// 场景：向导先开着、并且在跑自己的进场；同一段时间里对话框也开起来。两台状态机各自走自己的
/// 时间轴，两份「待关」也各记各的账。
///
/// 抓得住：①把向导接回模态那条轨道（`observe_adopt` 内部改调 `observe_modal`）⇒ 第一条
/// `modal()` 断言立刻红；②`is_animating` / `expire` 漏掉其中一条（帧订阅提前关或轨道不删）；
/// ③两条「待关」共用一份账（`take_adopt_closed` 交出对话框的待关，或反过来）。
/// 抓不住：两个浮层叠着开时**谁盖谁**（那是 `app/view.rs` 的叠放次序，D30 出图才看得到）。
#[test]
fn the_wizards_track_never_drives_the_modal_machine() {
    configure_for_test(MotionScale::STANDARD, None);

    assert!(observe_adopt(true), "向导先开");
    assert_eq!(
        modal(),
        ModalFrame::HIDDEN,
        "adopt 开着时模态必须仍是 HIDDEN"
    );
    advance_by(FRAME_MS);
    assert_eq!(
        modal(),
        ModalFrame::HIDDEN,
        "adopt 在跑也不许把模态那台状态机点着"
    );

    // 反方向：对话框开起来之后，向导那条轨道照自己的时间轴继续走。
    let before = adopt().progress;
    assert!(observe_modal(true), "对话框自己起跑");
    advance_by(FRAME_MS);
    assert!(
        adopt().progress > before,
        "向导的进场必须继续上涨（{} → {}）",
        before,
        adopt().progress
    );
    assert!(modal().visible, "对话框也画着");

    // 向导关掉：只交回向导那份待关，对话框那份不许被借走。
    assert!(!begin_adopt_close());
    while needs_frames() {
        advance_by(FRAME_MS);
    }
    assert!(take_adopt_closed(), "向导交回自己的待关");
    assert_eq!(
        modal(),
        ModalFrame {
            visible: true,
            progress: 1.0
        },
        "对话框仍完全展开（向导关它不动）"
    );
    assert!(!take_modal_closed(), "对话框没有退场 ⇒ 没有待关");
}

/// ⑤ **退场途中重新打开：从当前进度接着涨，不跳变、也不残留「待关」。**
///
/// 走**本地** `Pump`（与 `nav.rs` 的反向用例同一手法）：这一条要断言的 `adopt_closing()` 是泵
/// 内部状态（产品路径不消费它——向导没有「退场途中吞掉消息」那条闸门），不该为它开一个门面口子。
///
/// 抓得住：`observe_adopt` 的 `from` 写成 `1.0` 或 `0.0`（反向那一帧当场跳变）；反向时不把
/// `open` 翻回来（轨道方向与目标档不一致 ⇒ `adopt_closing` 仍为真、`take_adopt_closed` 迟早
/// 多交回一次）。
/// 抓不住：真实用户会不会在半秒内改主意（那是产品判断，不是判据）。
#[test]
fn reopening_mid_exit_continues_from_the_current_progress() {
    let mut pump = Pump::new();
    pump.configure(MotionScale::STANDARD, None);
    pump.observe_adopt(true);
    while pump.is_animating() {
        pump.advance(FRAME_MS);
    }
    assert!(!pump.begin_adopt_close(), "有动效时不许当场关");

    // **走到真正的中间**再反向：退场走的是 `EmphasizedAccelerate`（起步很慢），固定推两帧只到
    // 1~2%，那不是「半路改主意」而是「刚起跑」。
    let mut guard = 0;
    while !(0.2..=0.8).contains(&pump.adopt_progress()) {
        pump.advance(FRAME_MS);
        guard += 1;
        assert!(guard < 40, "没走到中间：{}", pump.adopt_progress());
    }
    assert!(pump.adopt_closing(), "前提：退场在跑");
    let before = pump.adopt_progress();

    assert!(pump.observe_adopt(true), "退场途中重新打开必须起跑进场");
    assert!(!pump.adopt_closing(), "目标翻回「开」之后不再是退场");
    let after = pump.adopt_progress();
    assert!(
        (after - before).abs() < 1e-6,
        "反向那一帧不许跳变：{before} → {after}"
    );
    assert!(!pump.take_adopt_closed(), "反向之后不许残留「待关」");
}
