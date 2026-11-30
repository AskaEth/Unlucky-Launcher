//! M535：内容库**搜索结果**接上行增删轨道（M532 A4「接一半」的最后一块）。
//!
//! ## 缺口长什么样（先坐实，再修）
//!
//! `pump/lists.rs` 的行轨道只有两本账（`List::{Versions, Instances}`），而那张枚举的文档
//! 明文写着「加第三张列表 = 在这里加一档 + `Lists` 加一份字段，不要另起一套轨道」。于是内容库的
//! 结果列表一直是**硬跳**的：翻页追加、重新拉取少了一条，都是当帧换一整列。
//!
//! ## 五条判据（M532 给的，一条一段，数都贴在断言里）
//!
//! | # | 判据 | 用例 |
//! |---|---|---|
//! | ① | 新增行可见度 0→1 单调、跨 ≥8 帧 | [`a_new_result_row_climbs_over_at_least_eight_frames`] |
//! | ② | 退场行在腿走完前序不变 | [`an_exit_row_stays_pinned_until_its_leg_finishes`] |
//! | ③ | 错位封顶 3 档（第 4 行起同帧） | [`the_stagger_stops_at_the_fourth_row`] |
//! | ④ | 整批换掉当场落位（不该有行动效） | [`a_new_batch_lands_at_once_and_leaves_no_leg`] |
//! | ⑤ | `NONE` 档 `samples()==0` 且全行 visibility==1 | [`with_motion_off_every_row_is_final_and_no_frame_is_asked_for`] |
//!
//! 为什么从 [`Content::from_snapshot`] 进（而不是直接调 `motion::rows::observe`）：那是产品里
//! 「快照 → 视图模型」的**唯一**转换点（`app/view.rs::model` 调它，在 update 侧）。绕过它测，
//! 等于假设「调用点接上了」—— 而这正是要证的东西（与 `tests/m533.rs` 同一条口径）。
//!
//! ## 变异账（只改一处 ⇒ 期望红在哪）
//!
//! | 变异 | 期望红在哪 |
//! |---|---|
//! | `pump/lists.rs` 的 `Lists::of_mut` 把 `List::Results` 那一支改成 `&mut self.versions`（新档与旧列表共用一份清单） | [`the_three_lists_keep_their_own_ledgers`] 的「版本列表不许被内容库的清单覆盖」 |
//! | `parts/rows.rs` 里不再按 `motion::rows::drawn(List::Results)` 取行（改回按 `model.hits` 直接遍历） | [`a_removed_row_is_still_in_the_column_while_it_fades`]（退场行缺位）+ [`the_results_list_is_fed_by_the_pump_order`] |

use unlucky_design::motion::MotionScale;
use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ContentHit, ContentKind, ContentQuery, ContentResults, ContentSource, ContentState,
};
use unlucky_presenter::state::AppState;

use crate::app::components::motion;

use super::super::model::reset_rows;

/// 接线那一段（三本账 / 键控列 / 源码结构断言）拆在子模块里守 400 行硬线。
mod wiring;
use super::super::{Content, PageState};

/// 一帧的步长（16 ms）：泵的采样闸门就是它（`components/motion/pump/mod.rs` 的 `FRAME_MS`）。
/// 页面层不许碰时长（`app/subscription.rs::pages_cannot_reach_for_a_duration` 扫 `pages/**`），
/// 所以这里写的不是「选一档时长」，而是「把时间轴往前拨一帧」。
const STEP_MS: f64 = 16.0;

/// 三条本页用例共用的开工动作：清时间轴 + 清页面侧那两条记录（批次身份 / 退场池）。
fn start(scale: MotionScale) {
    motion::reset();
    reset_rows();
    motion::configure_for_test(scale, None);
}

/// 一条命中项（只填行上画得出来的字段：文案走目录，这里不关心）。
fn hit(id: &str) -> ContentHit {
    ContentHit {
        id: id.to_owned(),
        slug: id.to_owned(),
        title: format!("Project {id}"),
        summary: String::new(),
        author: String::new(),
        downloads: 0,
        updated: String::new(),
        source: ContentSource::Modrinth,
        game_versions: Vec::new(),
        loaders: Vec::new(),
        icon: None,
    }
}

/// 一批结果：`text` 是关键词（**批次身份**），`offset` 是那一页的游标（身份里被抹掉），
/// `ids` 是这一批累计画出来的行。
fn batch(text: &str, offset: u32, ids: &[&str]) -> AppState {
    let mut query = ContentQuery::first(ContentKind::Mod);
    query.text = text.to_owned();
    query.offset = offset;
    AppState {
        content: ContentState {
            query: query.clone(),
            results: Some(ContentResults {
                query,
                hits: ids.iter().map(|id| hit(id)).collect(),
                total: u32::try_from(ids.len()).unwrap_or(u32::MAX),
                curseforge: false,
            }),
            ..ContentState::default()
        },
        ..AppState::default()
    }
}

/// 产品那一条入口：`app/view.rs::model` 调的就是它（update 侧的「快照 → 视图模型」）。
fn build(state: &AppState) -> Content {
    Content::from_snapshot(state, &PageState::default(), Lang::En.catalog())
}

/// 这一帧某一行画成什么样（走公开采样口，与页面同一个函数）。
fn visibility(id: &str) -> f32 {
    motion::rows::frame(motion::rows::List::Results, id).visibility
}

/// 从当前这一拍到静息：返回逐帧采到的可见度（含起点那一帧）。
fn run_leg(id: &str) -> Vec<f32> {
    let mut seen = vec![visibility(id)];
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
        seen.push(visibility(id));
    }
    seen
}

/// 判据①：翻页追加的新行**从 0 爬到 1**，单调、跨 ≥8 帧。
///
/// 抓得住：删掉 `pages/content/model.rs` 里那行 `rows::leaving` 调用（帧数 0、可见度恒 1）；
/// 或把 `reseed` 用到「同一批的追加」上（整批对表 ⇒ 新行也是硬跳）。
/// 抓不住：观感（出图不在本条范围）。
#[test]
fn a_new_result_row_climbs_over_at_least_eight_frames() {
    start(MotionScale::STANDARD);
    // 第一页：首次观察只对表，不动画
    let first = build(&batch("", 0, &["a", "b"]));
    assert_eq!(first.hits.len(), 2);
    assert!(!motion::needs_frames(), "首次对表不许起轨道");

    // 同一批 + 翻页追加（`offset` 变了但批次身份不变）：新行 A→B 走进场腿
    let second = build(&batch("", 20, &["a", "b", "c", "d"]));
    assert_eq!(second.hits.len(), 4, "前提：翻页是**累加**到同一批里的");
    assert_eq!(visibility("d"), 0.0, "新行起点必须是 0");

    let seen = run_leg("d");
    assert!(
        seen.windows(2).all(|pair| pair[1] >= pair[0]),
        "进场必须单调往上：{seen:?}"
    );
    assert!(
        seen.iter().any(|value| *value > 0.0 && *value < 1.0),
        "中间必须有严格介于两端之间的相位（硬跳只会出现 0 与 1）：{seen:?}"
    );
    assert_eq!(*seen.last().unwrap(), 1.0, "收尾必须严格到 1");
    assert!(
        seen.len() > 8,
        "进场只跨了 {} 帧（判据要 ≥8）：{seen:?}",
        seen.len() - 1
    );
}

/// 判据②：退场行**走完才移除**，这一段里序一位都不许动（不许先塌位）。
///
/// 抓得住：`observe_rows` 里把离开的行当拍就从 `order` 摘掉（整表瞬间重排闪跳）。
/// 抓不住：收尾那一帧的像素（高度收到 0 之后才删，出图证明）。
#[test]
fn an_exit_row_stays_pinned_until_its_leg_finishes() {
    start(MotionScale::STANDARD);
    let _ = build(&batch("", 0, &["a", "b", "c"]));
    // 同一批（关键词没变）少了一条 = **真删除**，不是换了一批
    let model = build(&batch("", 0, &["a", "c"]));
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "b", "c"],
        "退场腿还在跑时 b 必须钉在第 2 位（否则 a / c 会当场跳上来）"
    );
    assert!(
        model.leaving.iter().any(|entry| entry.id == "b"),
        "退场行的数据必须留在池子里，否则那一行画不出来（只能画个空壳）"
    );

    // b 在旧序里是下标 1 ⇒ 错位档 1（50 ms）⇒ 拨 5 帧才真的在走
    for _ in 0..5 {
        motion::advance_by(STEP_MS);
    }
    let mid = visibility("b");
    assert!(mid > 0.0 && mid < 1.0, "前提：退场真的在走（{mid}）");
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "b", "c"],
        "半程时顺序不许变"
    );

    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
    }
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "c"],
        "退场走完才移除"
    );
    assert!(
        !motion::needs_frames(),
        "轨道到期必须当场删（否则空闲还在要帧）"
    );
}

/// 判据③：错位档 `min(下标, 3)` —— **第 4 行起同帧**（下标 3 与 4 的每一个采样逐位相同）。
///
/// 抓得住：`row_spec().max_stagger` 被改大（第 4 行起不再同帧），或 `Stagger::at` 直接用下标。
/// 抓不住：错位间隔本身是多少（那是令牌的事，`tests/rows.rs` 的算术用例盯着）。
#[test]
fn the_stagger_stops_at_the_fourth_row() {
    start(MotionScale::STANDARD);
    // 空的一批先对表，再一次性来 6 行：全都走进场腿，错位档 = min(下标, 3)
    let _ = build(&batch("", 0, &[]));
    let _ = build(&batch("", 0, &["a", "b", "c", "d", "e", "f"]));

    let mut capped = true;
    let mut distinct = false;
    loop {
        // 下标 2 / 3 / 4 → 错位档 2 / 3 / 3
        let (third, fourth, fifth) = (visibility("c"), visibility("d"), visibility("e"));
        if (fourth - fifth).abs() > 1.0e-6 {
            capped = false;
        }
        if (third - fourth).abs() > 1.0e-3 {
            distinct = true;
        }
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
    }
    assert!(capped, "第 4 行与第 5 行必须同帧起跑（错位封顶 3 档）");
    assert!(distinct, "第 3 行与第 4 行必须不同帧（封顶不能是 1）");
}

/// 判据④：**整批换掉**（关键词变了）当场落到真值序，而且**一条腿都不留**。
///
/// 这里是 `[a,b,c] → [c,a]` 那个最小反例：两批有共有行、且共有行的**相对序变了**。若走的是
/// 「逐行增删」那条路（`observe`），a 与 c 会各自钉在旧位置、b 还夹在中间退场 ⇒ 画出来是
/// `a, c` 而不是真值 `c, a`，等退场腿走空之后 `expire` 再跳回真序 —— 正是判据①禁的整表闪跳。
///
/// 抓得住：`pages/content/model/rows.rs` 里把 `reseed` 换回 `observe`（顺序红、`needs_frames` 红）；
/// 或批次身份里把 `offset` 也算进去（翻页会被判成整批换掉 ⇒ 判据①那条用例红）。
#[test]
fn a_new_batch_lands_at_once_and_leaves_no_leg() {
    start(MotionScale::STANDARD);
    let _ = build(&batch("", 0, &["a", "b"]));
    // 同一批追加一行：让轨道真的在跑，再换批（「整批换掉」发生在腿中间也要收干净）
    let _ = build(&batch("", 0, &["a", "b", "c"]));
    for _ in 0..3 {
        motion::advance_by(STEP_MS);
    }
    assert!(motion::needs_frames(), "前提：上一批的进场腿还在跑");

    let model = build(&batch("sodium", 0, &["c", "a"]));
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["c", "a"],
        "整批换掉必须当帧落到真值序（钉旧序会画成 a, c）"
    );
    assert!(
        model.leaving.is_empty(),
        "整批换掉不许留退场幽灵（老行当帧就该消失）"
    );
    assert!(
        !motion::needs_frames(),
        "整批换掉之后一条腿都不许有（否则那 200 ms 是纯烧帧）"
    );
    let before = motion::samples();
    for _ in 0..10 {
        motion::advance_by(STEP_MS);
    }
    assert_eq!(motion::samples(), before, "整批换掉之后一帧都不许再采样");
}

/// **为什么 `observe` 顶替不了 `reseed`**（上面那条最小反例的直接证据）。
///
/// 同一批 id、相对序变了、还有共有行：`observe` 一条轨道都不建（没有进、没有出），所以
/// `drawn` 会**原地不动**停在旧序 —— 这正是判据④要消掉的那一段。本条不求修好（`observe` 的
/// 语义就是这样，另两张列表也依赖它），只把「必须有一个整批换掉的动词」这件事钉住。
#[test]
fn observe_alone_would_keep_the_old_pins_and_draw_the_wrong_order() {
    start(MotionScale::STANDARD);
    motion::rows::observe(motion::rows::List::Results, &["a", "b", "c"]);
    motion::rows::observe(motion::rows::List::Results, &["c", "a"]);
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "b", "c"],
        "旧钉位 + 中间那个退场行 ⇒ 画出来是 a, c（真值是 c, a）"
    );
}

/// 判据⑤：`MotionScale::NONE` ⇒ 一帧都不要，每一行都是最终态（可见度**严格** 1、偏移 0）。
#[test]
fn with_motion_off_every_row_is_final_and_no_frame_is_asked_for() {
    start(MotionScale::NONE);
    let _ = build(&batch("", 0, &["a"]));
    let _ = build(&batch("", 0, &["a", "b"]));
    assert!(!motion::needs_frames(), "关掉动效 ⇒ 一帧都不订阅");
    assert_eq!(motion::samples(), 0, "NONE 档的帧采样次数必须是 0");

    for id in ["a", "b"] {
        let frame = motion::rows::frame(motion::rows::List::Results, id);
        assert_eq!(frame.visibility, 1.0, "{id} 必须是静息（不许停在中间值）");
        assert_eq!(frame.offset, 0.0, "{id} 不许留偏移");
    }
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "b"],
        "NONE 不留退场幽灵"
    );

    // 删一行同样瞬时
    let _ = build(&batch("", 0, &["b"]));
    assert_eq!(motion::rows::drawn(motion::rows::List::Results), vec!["b"]);
    assert_eq!(motion::samples(), 0);
}
