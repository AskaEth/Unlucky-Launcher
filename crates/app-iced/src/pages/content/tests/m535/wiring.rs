//! M535 的**接线**判据：三本账互不污染 / 键控列由泵的序喂 / 源码结构断言。
//!
//! 从 `tests/m535.rs` 拆出来只为 400 行硬线（判据①~⑤ 在父模块，本模块只管「页面怎么把采样结果
//! 接到树上」——那正是「动效把重排成本乘上帧数」这个风险所在）。

use iced::advanced::widget::Tree;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::motion::MotionScale;
use unlucky_design::typography::Platform;

use crate::app::components::motion;
use crate::theme::{Families, Ui};

use super::super::super::{parts, Content};
use super::{batch, build, start, STEP_MS};

/// 与页面其余用例同一个配色口径（浅色 + Windows 字体栈）。
fn ui() -> Ui {
    Ui::with_platform(
        SchemeFlavor::Light,
        Platform::Windows,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

/// **三张列表各记各的账**：内容库这一档起来了，另外两本账一位都不许动。
///
/// 抓得住：`Lists::of_mut` 把 `List::Results` 那一支接回 `&mut self.versions`（新档与旧列表共用
/// 一份清单）—— 本用例第一段断言立刻红。这也是「加档不是复制一套轨道」这句话的判据面：
/// 三张列表共用**同一套算术**，但清单必须各一份。
#[test]
fn the_three_lists_keep_their_own_ledgers() {
    start(MotionScale::STANDARD);
    motion::rows::observe(motion::rows::List::Versions, &["v1", "v2"]);
    motion::rows::observe(motion::rows::List::Instances, &["i1", "i2"]);
    let _ = build(&batch("", 0, &["a", "b", "c"]));
    // 只动内容库：少两条（同一批里的真删除，退场腿真的在跑）
    let _ = build(&batch("", 0, &["a"]));

    assert_eq!(
        motion::rows::drawn(motion::rows::List::Versions),
        vec!["v1", "v2"],
        "版本列表不许被内容库的清单覆盖"
    );
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Instances),
        vec!["i1", "i2"],
        "实例列表不许被内容库的清单覆盖"
    );
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Results),
        vec!["a", "b", "c"],
        "内容库自己的退场行照旧钉在原位"
    );
    assert!(
        !motion::rows::running(motion::rows::List::Versions),
        "版本列表没有轨道在跑"
    );
    assert!(
        !motion::rows::running(motion::rows::List::Instances),
        "实例列表没有轨道在跑"
    );
    assert_eq!(
        motion::rows::frame(motion::rows::List::Versions, "v2").visibility,
        1.0
    );
    assert_eq!(
        motion::rows::frame(motion::rows::List::Instances, "i2").visibility,
        1.0
    );
}

/// 删一行时，**退场那一行还在列里**（淡出没走完），而且是由泵的序喂进来的。
///
/// 抓得住：`parts/rows.rs` 里改回按 `model.hits` 直接遍历（b 不在 `hits` 里 ⇒ 列里只剩两行，
/// 下面那些行当场跳上来）。这是判据④「整批换掉」之外的另一半：同一批里的真删除**必须**留下。
/// 抓不住：像素（那是出图的事）。
#[test]
fn a_removed_row_is_still_in_the_column_while_it_fades() {
    start(MotionScale::STANDARD);
    let _ = build(&batch("", 0, &["a", "b", "c"]));
    let model: Content = build(&batch("", 0, &["a", "c"]));
    assert_eq!(model.hits.len(), 2, "前提：这一批只剩两行");
    let ui = ui();
    let element = parts::rows_column(&ui, &model);
    let tree = Tree::new(element.as_widget());
    assert_eq!(
        tree.children.len(),
        3,
        "列里必须还是三行（b 正在淡出）：泵的序 + 退场池这条接线少一根就只剩两行"
    );
}

/// 列表的行序**由泵给**（不是直接遍历模型）：源码结构断言，盯着接线别被悄悄改回去。
///
/// 抓得住：把 `motion::rows::drawn(motion::rows::List::Results)` 换回 `model.hits` 的直接遍历
/// （退场行会缺位、淡出就没了）。抓不住：`drawn` 的内容对不对（那是泵的用例的事）。
#[test]
fn the_results_list_is_fed_by_the_pump_order() {
    let source = include_str!("../../parts/rows.rs");
    for needle in [
        "motion::rows::drawn(motion::rows::List::Results)",
        "motion::rows::frame(",
        "keyed::Column::new()",
        "motion::revealed(",
        "MaterialLayer::Canvas",
        "leaving",
    ] {
        assert!(
            source.contains(needle),
            "`parts/rows.rs` 里少了 `{needle}`：行的行序/动效接线被摘掉了"
        );
    }
}

/// 退场池**只留泵还要画的行**：腿走完之后池子必须当场空掉（否则「上一批」的数据一直挂着）。
#[test]
fn the_leaving_pool_is_dropped_once_the_leg_finishes() {
    start(MotionScale::STANDARD);
    let _ = build(&batch("", 0, &["a", "b"]));
    let fading = build(&batch("", 0, &["a"]));
    assert!(
        fading.leaving.iter().any(|entry| entry.id == "b"),
        "前提：退场行在池子里"
    );
    for _ in 0..1250 {
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(STEP_MS);
    }
    let after = build(&batch("", 0, &["a"]));
    assert!(
        after.leaving.is_empty(),
        "退场走完之后池子里不许还留着任何行：{:?}",
        after
            .leaving
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>()
    );
}
