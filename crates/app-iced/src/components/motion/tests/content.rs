//! **正文整块淡入的守卫**（M468）：切视图（Tiles ⇄ List）时正文从底色浮现，页头不进幕布。
//!
//! 判据按任务书原文写：①帧数 ≥ N（N 由令牌与采样步长算出，不是拍的数）②端点**逐位** `0 → 1`
//! 且单调不回弹 ③`MotionScale::NONE` 零帧直接到终态 ④**幕布只有一层**（整块盖着时逐格给静息，
//! 判据只有一处）。页头那一半（它**在整段过渡里一个像素都不变**）不是泵能说的：结构断言在
//! `pages/instances/tests/veil.rs`，像素证据在 `DevDocs/artifacts/m468/`。
//!
//! ## 帧数怎么算（N 的来源）
//!
//! 进场腿 = `row_spec().enter` = `Short4` **200 ms**；错位 = `Short1` **50 ms**、
//! `max_stagger = 3`（`transition.rs::row_spec`）。本轨道的跨度 = 行轨道整段 =
//! `200 + 3 × 50 = 350 ms`（`pump/layout.rs::replay_rows` 现算），推进步长 `FRAME_MS = 16 ms`
//! ⇒ `ceil(350 / 16) = 22` 帧。断言取 `N ± 2`：下界是「不是硬跳 / 没有被提前掐掉」，上界是
//! 「没有多占一段什么也不改的帧」。
//!
//! ## 变异账（只改一处 ⇒ 期望红在哪条用例哪句断言；**下表每一行都实跑过**）
//!
//! | 变异（只改这一处） | 实测红在哪 |
//! |---|---|
//! | `pump/content.rs::BlockTrack::sample` 的缓动换成 `0.0` | `the_curtain_walks_from_zero_to_one_monotonically`（轨迹 `[0.0 ×22, 1.0]`：没有严格中间态） |
//! | `pump/content.rs::BlockTrack::covers` 恒 `false`（幕布永不盖） | `the_curtain_walks_from_zero_to_one_monotonically`（`covering` 为假）**与** `one_curtain_only_the_block_silences_the_cell_track` |
//! | `pump/layout.rs` 的 `span` 改成只有 `leg_ms`（丢掉错位那一段） | `the_curtain_spans_the_whole_cell_track`（13 帧 vs 22） |
//! | `pump/mod.rs::leg_ms` 恒用 `MotionScale::STANDARD`（HALF 被当成 STANDARD） | `no_scale_goes_straight_to_the_end_in_zero_frames` 的 HALF 那一半（22 帧 vs 预期 11） |
//! | `motion/content.rs::row_frame` 直接 `super::rows::frame(..)`（两层幕布同时画） | `one_curtain_only_the_block_silences_the_cell_track` |
//! | `motion/content.rs::alpha` 改成 `progress`（反向：新内容从"已到位"退回底色） | `the_curtain_alpha_is_the_complement_of_progress` |
//! | `motion/content.rs::sample` 不写 `COVERING`（格子读不到「幕布在盖着」） | `one_curtain_only_the_block_silences_the_cell_track` |
//!
//! ## 一条**不红**的变异（实测，登记备查）
//!
//! `Content::play` 删掉 `off ||`（NONE 档也插轨道）**不红**：NONE 档下 `replay_rows` 的
//! `if seeded` 恒假（`observe_rows` 在 `is_off()` 时不落 `seeded`），而 `Rows::replay` 的
//! `off` 分支也先挡住了 ⇒ 那一支**走不到**。NONE 的零帧判据靠的是这两道门 + `Pump::configure`
//! 的清理，不是 `play` 里的 `off`。别把 `off ||` 当成「NONE 的守卫」删掉——它现在是**第二道**
//! 兜底，去掉不会立刻红，但会让「哪天 `seeded` 的语义变了」变成一个静默的洞。
//!
//! ## 抓不住
//!
//! **画出来**那一半（幕布真的只盖正文、页头真的没进这棵树）不在本文件：那是
//! `pages/instances/tests/veil.rs` 的源码结构断言与 `DevDocs/artifacts/m468/` 的逐帧像素比对。

use crate::app::components::motion;
use unlucky_design::motion::MotionScale;

use super::super::content::{self, Layout};
use super::super::pump::{ContentFrame, List, Pump};
use super::super::transition::row_spec;
use super::super::*;

/// 一个**已经对过表**的泵：六行静息就位（`seeded` 之后 `replay_rows` 才会起轨道）。
fn seeded(scale: MotionScale) -> Pump {
    let mut pump = Pump::new();
    pump.configure(scale, None);
    pump.observe_rows(List::Instances, &["a", "b", "c", "d", "e", "f"]);
    pump
}

/// 钉住「上一帧画的是哪一档」——`replay_rows` 起跑时读的就是它（`motion::content::painted`）。
///
/// 走的是**产品那条采样口**（`pages/instances.rs::view` 每帧也调它），不是新开的测试后门：
/// 没有它，`from == None` ⇒ `covers` 恒假 ⇒ 本轨道永远不盖（宁可不动，也不许在没画过的屏上
/// 凭空淡入一次——那条退化口径在 `pump/content.rs` 里）。
fn painted_was(key: Layout) {
    content::sample(key);
}

/// 本轨道的跨度（毫秒）：**与 `replay_rows` 现算的同一段**（进场腿 + 末档错位）。
fn span_ms(scale: MotionScale) -> f64 {
    let spec = row_spec();
    f64::from(scale.ms(spec.enter.duration))
        + f64::from(spec.max_stagger) * f64::from(scale.ms(spec.stagger))
}

/// 16 ms 一步推到轨道结束，返回推进的帧数。
fn settle(pump: &mut Pump) -> u64 {
    let mut frames = 0;
    for _ in 0..1250 {
        if !pump.is_animating() {
            break;
        }
        if pump.advance(FRAME_MS) {
            frames += 1;
        }
    }
    frames
}

/// 判据 ①：**切一次视图，正文轨道要跑 N ± 2 帧**（N 的算法见模块文档）。
///
/// 数的是**正文轨道自己活着的帧数**（`content_animating`），不是 `is_animating()`——后者把行轨道
/// 也算进来，于是「跨度写短了」在那条口径上量不出来（实测：把跨度改成只有进场腿，行轨道照样
/// 跑到 350ms，帧数一帧不少，判据假绿）。这条用例因此只问本轨道。
///
/// 抓得住：①轨道根本没起（接线断了）；②跨度写成只有进场腿（13 帧 vs 22）；③时长被改成短档。
/// 抓不住：观感，也抓不住「画出来了没有」。
#[test]
fn the_curtain_spans_the_whole_cell_track() {
    motion::reset();
    painted_was(Layout::List);
    let mut pump = seeded(MotionScale::STANDARD);
    assert!(!pump.is_animating(), "前提：静息");

    assert!(
        pump.replay_rows(List::Instances),
        "切视图 / 换尺寸必须起跑（接线断了这里就是 false）"
    );
    assert!(pump.content_animating(), "正文轨道必须起跑");

    let mut frames = 0;
    for _ in 0..1250 {
        if !pump.content_animating() {
            break;
        }
        if pump.advance(FRAME_MS) {
            frames += 1;
        }
    }
    let n = (span_ms(MotionScale::STANDARD) / FRAME_MS).ceil() as u64;
    assert!(
        frames + 2 >= n && frames <= n + 2,
        "正文轨道必须跑 {n} 帧左右（{} ms / {FRAME_MS} ms），实测 {frames} 帧",
        span_ms(MotionScale::STANDARD)
    );
    // 两条轨道**同一帧**到期：正文收掉的那一拍，行轨道也不该还在动（那不是「同起同落」）。
    assert!(
        !pump.rows_animating(List::Instances),
        "正文轨道与行轨道必须同一帧到期（否则多占一段什么也不改的帧）"
    );
    assert!(!pump.is_animating(), "收尾必须当场删轨道");
    motion::reset();
}

/// 判据 ②：**端点精确 `0 → 1`，且单调不回弹**。
///
/// 抓得住：①缓动换成恒 `0`（中间帧全是 0）；②采样器用 `to` 硬跳；③会过冲的曲线（越界那一句）。
#[test]
fn the_curtain_walks_from_zero_to_one_monotonically() {
    motion::reset();
    painted_was(Layout::List);
    let mut pump = seeded(MotionScale::STANDARD);
    pump.replay_rows(List::Instances);

    // 首帧：**逐位** 0，而且这一帧确实在盖着（不然"浮现"的起点不是一个整块幕布）。
    let first = pump.content_frame(Layout::Tiles);
    assert!(
        first.covering && first.progress == 0.0,
        "起手那一帧必须完全盖住，实得 {first:?}"
    );

    let mut seen = vec![first];
    for _ in 0..1250 {
        if !pump.is_animating() {
            break;
        }
        pump.advance(FRAME_MS);
        seen.push(pump.content_frame(Layout::Tiles));
    }

    let last = seen.last().expect("至少采到一帧");
    assert!(
        last.progress == 1.0,
        "收尾必须**逐位**到 1（不是「差不多」），实得 {last:?}"
    );
    assert!(!last.covering, "到位之后不许再盖（一个 quad 都不画）");

    let trace: Vec<f32> = seen.iter().map(|frame| frame.progress).collect();
    assert!(
        trace.windows(2).all(|pair| pair[1] >= pair[0]),
        "进度必须单调往上（回弹就是闪一下）：{trace:?}"
    );
    assert!(
        trace.iter().all(|value| (0.0..=1.0).contains(value)),
        "进度越界（必须留在 0..=1）：{trace:?}"
    );
    assert!(
        trace.iter().any(|value| *value > 0.0 && *value < 1.0),
        "没有严格中间态（一帧走完 = 硬跳）：{trace:?}"
    );
    assert!(
        seen.iter().filter(|frame| frame.covering).count() >= 20,
        "盖着的那一段至少要跨 20 帧（覆盖半屏的整块淡入不许一帧跳完）"
    );
    motion::reset();
}

/// 判据 ③：**`MotionScale::NONE` ⇒ 零帧直接到终态**。
///
/// 抓得住：`Content::play` 删掉 `off` 那一支（NONE 也插轨道 ⇒ `samples()` 会涨、
/// `is_animating()` 为真、`content_frame` 会在中途给出 `< 1` 的进度）。
/// `HALF` 不是零帧：那条腿跑得更短，**转场照旧跑完**（M396 的口径是「减轻」不是「全无」）。
#[test]
fn no_scale_goes_straight_to_the_end_in_zero_frames() {
    let mut pump = seeded(MotionScale::NONE);
    assert!(!pump.replay_rows(List::Instances), "关掉动效不许起轨道");
    assert!(!pump.is_animating());
    for _ in 0..120 {
        assert!(!pump.advance(FRAME_MS), "NONE 档没有任何可推进的");
    }
    assert_eq!(pump.samples(), 0, "NONE 档的帧采样次数必须是 0");
    assert_eq!(
        pump.content_frame(Layout::Tiles),
        ContentFrame::STILL,
        "NONE 档必须当场是终态（进度 1、不盖）"
    );

    // HALF：帧数减半左右，但**不是零**。
    let mut half = seeded(MotionScale::HALF);
    assert!(half.replay_rows(List::Instances), "HALF 档照旧起跑");
    let frames = settle(&mut half);
    let expected = (span_ms(MotionScale::HALF) / FRAME_MS).ceil();
    assert!(
        (expected - 2.0..=expected + 2.0).contains(&(frames as f64)),
        "HALF 档应当跑 {expected} 帧左右，实测 {frames}"
    );
    assert!(frames > 0, "HALF 是「减轻」不是「全无」");
}

/// 判据 ④（泵这一半）：**同一帧里只会存在一层幕布** —— 整块盖着时逐格采样给静息。
///
/// 这条用的是**真线程局部**（`motion::content::sample` / `row_frame`），因为「二选一」的判据
/// 就在那个采样口上（`covering()`）。前半句先证明逐格轨道**此刻真的在跑**（不是"本来就没动"
/// 的假绿），后半句才是本轨道接管。
///
/// 抓得住：`row_frame` 直接转发 `rows::frame`（两层幕布同时画 ⇒ 内容透明度变成两个进度的乘积）；
/// `sample` 不写 `COVERING`；`covers` 恒 `false`。
#[test]
fn one_curtain_only_the_block_silences_the_cell_track() {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    motion::rows::observe(List::Instances, &["a", "b", "c", "d", "e", "f"]);
    // 上一帧画的是 List（`painted` 是"切了视图"的判据的另一半）。
    let idle = content::sample(Layout::List);
    assert_eq!(idle, ContentFrame::STILL, "还没切视图时不该盖");
    assert!(!content::covering());

    assert!(
        motion::rows::relayout(List::Instances),
        "切视图必须起跑（`set_instance_view` 走的就是这一句）"
    );
    motion::advance_by(FRAME_MS);
    let covered = content::sample(Layout::Tiles);
    assert!(
        covered.covering && covered.progress < 1.0,
        "这一帧整块幕布必须在盖着：{covered:?}"
    );

    // 前提：逐格轨道此刻**确实**在跑（首格已经有可见度 > 0 且 < 1）。
    let cell = motion::rows::frame(List::Instances, "a");
    assert!(
        cell.visibility > 0.0 && cell.visibility < 1.0,
        "前提：逐格轨道在跑（实得 {cell:?}）"
    );

    // 结论：整块盖着时，逐格采样给**静息**（高度 / 偏移一起归位 ⇒ 行不会自己收高上滑）。
    assert_eq!(
        content::row_frame(List::Instances, "a"),
        super::super::pump::RowFrame::REST,
        "整块幕布在盖着时逐格幕布必须不画（两层同向淡入会把透明度乘成 25%）"
    );

    // 整块退场之后，逐格采样重新回到行轨道手里（不是永久关掉）。
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(FRAME_MS);
        content::sample(Layout::Tiles);
    }
    assert!(!content::covering(), "收尾之后幕布必须收掉");
    motion::reset();
}

/// 幕布的不透明度 = `1 − progress`（单侧淡入的**唯一定义**）。
///
/// 抓得住：`alpha` 写成 `progress`（反向）、写成常数、或忘了夹到 `0..=1`。
#[test]
fn the_curtain_alpha_is_the_complement_of_progress() {
    assert_eq!(content::alpha(0.0), 1.0, "进度 0 = 全盖");
    assert_eq!(content::alpha(1.0), 0.0, "进度 1 = 不画");
    assert_eq!(content::alpha(0.25), 0.75);
    assert_eq!(content::alpha(-1.0), 1.0, "越界要夹住（不许 α > 1）");
    assert_eq!(content::alpha(2.0), 0.0, "越界要夹住（不许 α < 0）");
    let curve = [0.0, 0.1, 0.5, 0.9, 1.0].map(content::alpha);
    assert!(
        curve.windows(2).all(|pair| pair[1] <= pair[0]),
        "幕布只能越来越淡（单向）: {curve:?}"
    );
}
