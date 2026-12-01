//! **M466 的接线级判据**：弹簧腿转正之后，产品路径那三条性质还在。
//!
//! 与 `spring_leg.rs` 的分工：那边守**算术**（端点 / 帧数 / 单调 / 回弹 / `HALF` 的语义），本文件守
//! **接线**（开关开着时逐帧只动 `enter` 一路；动效关掉时仍然零帧）。拆成两个文件是 400 行硬线的
//! 要求：`spring_leg.rs` 当时 359 行，装不下这两条。
//!
//! M542 加进来的 `the_leg_duration_is_the_design_entry_point` 也在这条分工的「接线」一侧：它守的是
//! 「泵的腿长只从 design 的 `spring_ms_for_amplitude` 来」（此前泵里有一份同式重写）。

use super::super::pump::{Pump, SpringLeg, FRAME_MS};
use super::super::transition::{page_spec, Kind, PageFrame};
use super::{settle, standard};
use unlucky_design::motion::{MotionScale, SPRING_EXPRESSIVE_SPATIAL_DEFAULT};

/// 一路采样到轨道结束（含起点与终点）。与 `spring_leg.rs` 的同名函数逐字相同。
fn frames(pump: &mut Pump) -> Vec<PageFrame> {
    let mut out = vec![pump.page_frame()];
    let mut guard = 0;
    while pump.is_animating() {
        pump.advance(FRAME_MS);
        out.push(pump.page_frame());
        guard += 1;
        assert!(guard < 200, "轨道没跑完（终止条件疑似失效）");
    }
    out
}

/// 把泵推到「同级向右换页」的起点（与 `spring_leg.rs` 的同名函数逐字相同）。
fn arm_peer(pump: &mut Pump) {
    pump.observe(Some(1), Some(0), None);
    settle(pump);
    assert_eq!(pump.page_frame(), PageFrame::STILL);
}

/// 把泵摆到某一档换页的「起跑前」状态，并**真的起跑**。返回 `observe` 的返回值。
///
/// 摆位与 `spring_leg.rs::every_kind_lands_on_its_endpoint_with_a_spring_leg` 逐条相同（Pop 要多走
/// 一步「先进详情」），抽出来只为让下面逐帧对照的两边走同一条路。
fn arm_kind(pump: &mut Pump, kind: Kind) -> bool {
    match kind {
        Kind::Boot => {}
        Kind::Peer { .. } | Kind::Push => arm_peer(pump),
        Kind::Pop => {
            arm_peer(pump);
            pump.observe(Some(1), Some(0), Some("instance-7"));
            settle(pump);
        }
    }
    match kind {
        Kind::Boot => pump.observe(Some(2), Some(1), None),
        Kind::Peer { forward: true } => pump.observe(Some(3), Some(1), None),
        Kind::Peer { forward: false } => pump.observe(Some(0), Some(0), None),
        Kind::Push => pump.observe(Some(1), Some(0), Some("instance-7")),
        Kind::Pop => pump.observe(Some(1), Some(0), None),
    }
}

/// **M466 判据 ①**：弹簧开着与关着，五档换页的**逐帧差异只在 `enter` 一路**。
///
/// 三条判据：①退场位移 `exit` 在**两条轨道都还活着**的那些帧里逐帧相同；②同一范围内 `exiting` 相同；
/// ③至少有一帧的 `enter` 不同（否则就是「开关接了、弹簧没接上」）。逐帧表打出来供报告直接引用。
///
/// ⚠ 为什么只比到「两条都还活着」：轨道寿命由 `page_lifetime_ms = max(进场腿, 退场腿)` 决定，而
/// 弹簧腿 12px 是 236.5 ms、令牌腿 `Medium1` 是 250 ms ⇒ **弹簧路径整条轨道短 ~48 ms**。于是令牌腿
/// 最后几帧（退场腿单独还在走，`exit` 从 −8 回到 0）在弹簧路径上**不存在**。这不是退场腿被改了，
/// 而是 M432 的到期判据「问腿自己」的必然结果——用例把两个数都打出来（帧数 + 差值），别让读者以为
/// 退场腿也跟着动了。
///
/// 抓得住：把弹簧腿也接到退场上（`page_frame` 的 `exit` 改读 `leg.progress`）——第一条在某一帧红；
/// 把 `page_lifetime_ms` 改回只问令牌——两边帧数分叉，`exiting` 那一列先红。
/// 抓不住：观感（那一帧看不看得出回弹）；`enter` 具体差多少是帧数的函数，不是像素判据。
#[test]
fn only_the_enter_leg_moves_when_the_spring_is_on() {
    for kind in [
        Kind::Boot,
        Kind::Peer { forward: true },
        Kind::Peer { forward: false },
        Kind::Push,
        Kind::Pop,
    ] {
        let mut off = standard();
        assert!(arm_kind(&mut off, kind), "{}: 令牌腿必须起跑", kind.name());
        let mut on = standard();
        // 必须在起跑**之前**选弹簧：腿在 `play_page` 那一刻就定好了。
        on.use_page_spring(Some(SPRING_EXPRESSIVE_SPATIAL_DEFAULT));
        assert!(arm_kind(&mut on, kind), "{}: 弹簧腿必须起跑", kind.name());

        let token = frames(&mut off);
        let spring = frames(&mut on);
        println!(
            "M466 逐帧差异 [{}]：令牌腿 {} 帧 / 弹簧腿 {} 帧",
            kind.name(),
            token.len(),
            spring.len()
        );
        // 每条轨迹的**最后一帧**都是「轨道已删掉之后的静息帧」（`frames()` 的采法），所以两条都
        // 还活着的公共前缀是 `min(…) - 1`。
        let common = token.len().min(spring.len()).saturating_sub(1);
        println!(
            "  ↳ 轨道寿命差：令牌腿 {} 帧 / 弹簧腿 {} 帧（弹簧短 {} 帧 ≈ {} ms）",
            token.len(),
            spring.len(),
            token.len().saturating_sub(spring.len()),
            token.len().saturating_sub(spring.len()) as f64 * FRAME_MS
        );
        let mut differing_enter = 0;
        for index in 0..common {
            let (a, b) = (token[index], spring[index]);
            println!(
                "  #{index:02} enter {:?} → {:?} | exit {:?} / {:?} | exiting {} / {}",
                a.enter, b.enter, a.exit, b.exit, a.exiting, b.exiting
            );
            assert_eq!(a.exit, b.exit, "{}: 第 {index} 帧退场腿变了", kind.name());
            assert_eq!(
                a.exiting,
                b.exiting,
                "{}: 第 {index} 帧的 exiting 变了",
                kind.name()
            );
            if a.enter != b.enter {
                differing_enter += 1;
            }
        }
        assert!(
            differing_enter > 0,
            "{}: 两条腿的 enter 一帧都没变——弹簧开关没接上",
            kind.name()
        );
        assert_eq!(
            *spring.last().expect("至少一帧"),
            PageFrame::STILL,
            "{}: 弹簧腿末帧必须归位",
            kind.name()
        );
    }
}

/// **M466 判据 ③（接线级）**：弹簧开着、动效被关掉（`MotionScale::NONE`）⇒ **一帧都不订阅**、
/// 位移严格 `(0,0)`、也不留页面轨道。
///
/// 与 `spring_leg.rs::a_spring_never_breaks_the_none_scale_contract` 的区别：那条守泵自己的契约
/// （`Pump::new()` 出厂就是 `NONE`），这条守**产品路径**——设置位开着时 `motion_sync` 真的会把弹簧
/// 交给泵，那时系统「减少动效」/ `ULL_MOTION=off` / 截图通道仍然必须归零。
///
/// 抓得住：把 `Pump::play_page` 里 `is_off()` 的提前返回删掉（或让弹簧腿在 `factor = 0` 时仍插一条
/// 「0 时长」的轨道）——`observe` 会返回 `true`、`needs_frames()` 变真，本条红。
/// 抓不住：真机上系统偏好读没读到（那是 `platform::motion` 的事，`reduce.rs` 与 `modal.rs` 各有一条）。
#[test]
fn the_spring_still_asks_for_no_frames_when_motion_is_off() {
    use super::super::{
        configure_for_test, frame, kind, needs_frames, observe, reset, use_page_spring,
    };

    reset();
    configure_for_test(MotionScale::NONE, None);
    use_page_spring(Some(SPRING_EXPRESSIVE_SPATIAL_DEFAULT));

    // `motion::observe` 不返回 bool（那是 `Pump::observe` 的签名）：判据全在泵的**可观测状态**上。
    observe(Some(3), Some(1), None);
    assert_eq!(frame(), PageFrame::STILL, "位移必须严格归零");
    assert_eq!(kind(), None, "不许留下任何页面轨道");
    assert!(
        !needs_frames(),
        "NONE 档不许起跑（弹簧开着也一样）：一帧都不许订阅"
    );
    reset();
}

/// **接线**（M542）：泵的腿长就是 design 入口 `MotionScale::spring_ms_for_amplitude` 的值。
///
/// 这条是「同一件事只写一处」的判据，不是算术判据：两侧的式子**本来就该相等**（M542 之前泵里有一份
/// `settle_threshold` + `settle_ms(阈值) * factor` 的同式重写）。所以它抓得住的是**漂**——谁把阈值
/// 写单边（`0.5` 改成 `0.25` / 只改 design 的夹取范围）、谁把 `factor` 只乘了一边、谁把 `amplitude`
/// 取成斜边而不是最大轴（`(12, 0)` 与 `(8, 6)` 的斜边不同），本条立刻红。
///
/// 抓不住：这条腿的观感（那是 `page_leg.rs` 与截图的事）。
#[test]
fn the_leg_duration_is_the_design_entry_point() {
    for scale in [MotionScale::STANDARD, MotionScale::HALF, MotionScale::NONE] {
        for kind in [
            Kind::Boot,
            Kind::Peer { forward: true },
            Kind::Peer { forward: false },
            Kind::Push,
            Kind::Pop,
        ] {
            let (dx, dy) = page_spec(kind).enter_from;
            let amplitude = dx.abs().max(dy.abs());
            let leg = SpringLeg::new(SPRING_EXPRESSIVE_SPATIAL_DEFAULT, amplitude, scale);
            assert_eq!(
                leg.total_ms(),
                f64::from(
                    scale.spring_ms_for_amplitude(SPRING_EXPRESSIVE_SPATIAL_DEFAULT, amplitude)
                ),
                "{}: 腿长必须等于 design 入口的值（幅度 {amplitude}px）",
                kind.name()
            );
        }
    }
    // 幅度未知 / 非有限 ⇒ 腿长 0（「没有位移就没有时长」），不再退回某个本地兜底阈值；
    // 负幅度不是退化输入（方向无关：design 入口内部取绝对值）。
    for degenerate in [0.0, f32::NAN, f32::INFINITY] {
        let leg = SpringLeg::new(
            SPRING_EXPRESSIVE_SPATIAL_DEFAULT,
            degenerate,
            MotionScale::STANDARD,
        );
        assert_eq!(leg.total_ms(), 0.0, "幅度 {degenerate} 应给 0 时长");
        assert_eq!(leg.progress(1.0), 1.0);
    }
    let back = SpringLeg::new(
        SPRING_EXPRESSIVE_SPATIAL_DEFAULT,
        -4.0,
        MotionScale::STANDARD,
    );
    let forth = SpringLeg::new(
        SPRING_EXPRESSIVE_SPATIAL_DEFAULT,
        4.0,
        MotionScale::STANDARD,
    );
    assert_eq!(back.total_ms(), forth.total_ms(), "腿长与位移方向无关");
}
