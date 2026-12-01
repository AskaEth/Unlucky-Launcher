//! M533：内容库 / 整合包的**安装进度接上了泵**（M532 A5「接一半」的收口）。
//!
//! ## 缺口长什么样（先坐实，再修）
//!
//! `pages/download.rs::install_panel_model` 只做「快照 → 面板形状」，从前**不 observe**。
//! 于是泵里没有这根条的记录，`pump/progress.rs::progress_value` 的「目标不符就给目标」兜底接管：
//! 进度条硬跳（后端 0.2 → 0.6 时画出来直接是 0.6），到 100% 也没有收束脉冲。用户看到的是
//! 「装整合包像卡住」。
//!
//! ## 四条判据（M532 §4，逐条对应一条断言）
//!
//! | # | 判据 | 断言在哪 |
//! |---|---|---|
//! | ① | 内容库入口喂 0.2→0.6，`motion::samples()` 增长 ≥3 | `the_content_library_...` 的 `frames >= 3` |
//! | ② | `progress::frame` 的中间帧严格落在 (0.2, 0.6) | 同一条的 `v > 0.2 && v < 0.6` |
//! | ③ | 末帧 `abs(value−0.6) < 1e-6` 且 `needs_frames() == false` | 同一条末尾两行 |
//! | ④ | `NONE` 档 `samples()` 不涨、值严格等于 0.6 | `with_motion_off_...` |
//!
//! 为什么从 `Content::from_snapshot` 进（而不是直接调 `install_panel_model`）：那是产品里
//! 「快照 → 视图模型」的**唯一**转换点（`app/view.rs::model` 调它，在 update 侧），内容库面板与
//! 整合包面板两条入口都长在它里面。绕过它测，等于假设「调用点接上了」——而这正是要证的东西。

use unlucky_design::motion::MotionScale;
use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ImportProgressView, ImportStageView, ImportState, InstallProgressView, InstallStage, PackState,
};
use unlucky_presenter::state::AppState;

use crate::app::components::motion;

use super::super::{Content, PageState};

/// 一帧的步长（16 ms）：泵的采样闸门就是它（`components/motion/pump/mod.rs` 的 `FRAME_MS`）。
///
/// 为什么在这里写一个数而不是引用那个常量：页面层**不许**碰时长（`app/subscription.rs` 的
/// `pages_cannot_reach_for_a_duration` 连用例一起扫）。这里要的不是「选一档时长」，而是
/// 「把时间轴往前拨一帧」——步长与泵对齐由泵自己的用例钉着。
const STEP_MS: f64 = 16.0;

/// 一条假安装：`files_done / files_total` 就是 `ratio()`（0.2 / 0.6 / 1.0 全靠它摆）。
fn install(version: &str, done: u64, total: u64) -> InstallProgressView {
    InstallProgressView {
        version: version.to_owned(),
        instance: "survival".to_owned(),
        loader: "Fabric".to_owned(),
        stage: InstallStage::Downloading,
        files_done: done,
        files_total: total,
        ..InstallProgressView::new()
    }
}

/// 一条假导入（整合包）：`done / total` 经 `panel_progress` 落成面板的计数。
fn pack_progress(pack: &str, done: u32, total: u32) -> ImportProgressView {
    ImportProgressView {
        stage: ImportStageView::Extract,
        done,
        total,
        current: Some("config/x.json".to_owned()),
        pack: pack.to_owned(),
    }
}

/// 快照里只有「正在装的那一条」（其余字段与产品首帧同值）。
fn with_install(version: &str, done: u64, total: u64) -> AppState {
    AppState {
        install: Some(install(version, done, total)),
        ..AppState::default()
    }
}

/// 快照里只有「正在导入的那个包」。
fn with_import(pack: &str, done: u32, total: u32) -> AppState {
    AppState {
        pack: PackState {
            import: ImportState {
                progress: Some(pack_progress(pack, done, total)),
                ..ImportState::default()
            },
            ..PackState::default()
        },
        ..AppState::default()
    }
}

/// 产品那一条入口：`app/view.rs::model` 调的就是它（update 侧的「快照 → 视图模型」）。
fn build(state: &AppState) -> Content {
    Content::from_snapshot(state, &PageState::default(), Lang::En.catalog())
}

/// 从「刚 observe 完」跑到静息：(这一腿吃掉的帧数, 逐帧画出来的值)。
///
/// 只在 `needs_frames()` 为真时推进——那正是 `App::subscription` 的判据：泵说没在跑，产品里
/// 一帧都不会来。所以帧数 0 等于「这条进度条在真实界面上一动不动」。
fn run_leg(key: &str, target: f32) -> (u64, Vec<f32>) {
    let before = motion::samples();
    let mut seen = vec![motion::progress::frame(key, target).value];
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
        seen.push(motion::progress::frame(key, target).value);
    }
    (motion::samples() - before, seen)
}

/// 喂到 100% 之后这一根条的最大收束强度（`> 0` = 出过收束脉冲）。
///
/// `feed` 每次给一份崭新的快照（同一根 `key`，不同计数）——与产品一样：每条进度事件触发一次
/// 快照重建 ⇒ 一次 `observe`。
fn settle_peak(key: &str, mut feed: impl FnMut(u32) -> AppState) -> f32 {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    // 1/5 = 0.2 认条，4/5 = 0.8 起跑；先把这一腿走完，免得它和收束混在一起。
    let _ = build(&feed(1));
    let _ = build(&feed(4));
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
    }
    // 5/5 = 1.0：到顶那一下必须有一次收束
    let _ = build(&feed(5));
    let mut peak = 0.0_f32;
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
        peak = peak.max(motion::progress::frame(key, 1.0).settle);
    }
    peak
}

/// 判据 ①②③：内容库入口的安装进度**喂得到泵**——追值、中间帧在开区间、末帧到目标。
///
/// 抓得住：删掉 `install_panel_model` 里那行 `observe`（帧数 0、值恒等于目标）；
/// 或把它挪到 view 侧（`install_panel`）——本用例只建模型（update 侧），那时同样一根轨道都没有。
#[test]
fn the_content_library_install_progress_chases_the_backend_reading() {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    let key = "sodium-fabric-0.6.0";

    // 后端先报 1/5 = 0.2：第一次报 = 认条，不追值
    let model = build(&with_install(key, 1, 5));
    assert!(
        model.panel.is_some(),
        "前提：内容库这块面板在画（面板都没有，就没有那根进度条）"
    );
    assert_eq!(
        motion::progress::frame(key, 0.2).value,
        0.2,
        "第一次报就是目标本身（没有上一根的尾巴可追）"
    );

    // 后端跳到 3/5 = 0.6（同一根条）：画出来要一路追上去
    let _ = build(&with_install(key, 3, 5));
    let (frames, seen) = run_leg(key, 0.6);

    // ① 泵真的被喂到了：这一腿跨了 ≥3 帧
    assert!(
        frames >= 3,
        "喂 0.2→0.6 之后泵一帧都没跑（帧数 {frames}）⇒ 进度条硬跳、看着像卡住：{seen:?}"
    );
    // ② 中间帧必须真的落在两端之间（硬跳时只会出现 0.2 与 0.6 两个值）
    assert!(
        seen.iter().any(|value| *value > 0.2 && *value < 0.6),
        "没有一帧落在 (0.2, 0.6) 开区间内 ⇒ 这条进度退回了硬跳：{seen:?}"
    );
    // ③ 末帧严格到目标，而且静息后不再要帧
    let end = *seen.last().unwrap();
    assert!(
        (end - 0.6).abs() < 1.0e-6,
        "末帧必须严格到后端读数 0.6（实际 {end}）"
    );
    assert!(
        !motion::needs_frames(),
        "追到位之后不许继续订阅帧（空闲烧帧）"
    );
}

/// 判据 ④：`MotionScale::NONE` 档 ⇒ 一帧都不要，值**严格**等于目标。
#[test]
fn with_motion_off_the_content_progress_is_the_target_itself() {
    motion::reset();
    motion::configure_for_test(MotionScale::NONE, None);
    let key = "sodium-fabric-0.6.0";

    let _ = build(&with_install(key, 1, 5));
    let _ = build(&with_install(key, 3, 5));

    let (frames, seen) = run_leg(key, 0.6);
    assert_eq!(frames, 0, "关掉动效 ⇒ 一帧都不订阅：{seen:?}");
    assert!(
        seen.iter().all(|value| *value == 0.6),
        "NONE 档值严格等于目标 0.6（不许停在中间值）：{seen:?}"
    );
}

/// 两条入口到 100% 都出**收束脉冲**（报告里那句「两个入口是不是都会出」的实测依据）。
///
/// 两个 key 不同（内容库是版本 id，整合包是包名），但泵只有**一个**进度槽——所以两条入口各自
/// 单独测，不叠加在同一拍里。
#[test]
fn both_entries_pulse_once_the_bar_reaches_one() {
    let content = settle_peak("sodium-fabric-0.6.0", |done| {
        with_install("sodium-fabric-0.6.0", u64::from(done), 5)
    });
    assert!(
        content > 0.0,
        "内容库入口到 100% 没有收束脉冲（峰值 {content}）"
    );

    let pack = settle_peak("Pack.zip", |done| with_import("Pack.zip", done, 5));
    assert!(pack > 0.0, "整合包入口到 100% 没有收束脉冲（峰值 {pack}）");
    motion::reset();
}
