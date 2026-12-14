//! **M534 标签淡出**的判据：消费点面（中间帧的标签真的在树里）+ 判据③的源码面。
//!
//! 为什么另开一个文件：`nav/tests.rs` 是 M300 的用例池（290 行），再塞两组用例会撞 400 行硬线
//! （`components/gate.rs` 的门禁扫整个 `src/`）。控件树那几个小工具在 `nav/tests.rs` 里，用
//! `pub(super)` 借过来，不复制。

use super::account::account_item;
use super::tests::{
    text_nodes_outside_tooltips, text_tag, tooltip_count, tooltip_tag, tree_of, ui,
};
use super::*;

/// **中间帧的标签真的在控件树里**（判据①的消费点面）：布尔门会在这一帧就把标签整个拿掉。
///
/// 为什么不能只断言 `label::frame(..).shown`：那是判据本身（「断言我自己写的那个 bool 是真的」）。
/// 真树还能抓住「淡出只做在颜色上、显隐仍按布尔门翻」这种半吊子写法——那时中间帧会顺手挂上
/// tooltip（目标档已经折叠），`tooltip_count` 从 0 变 1 立刻红。
///
/// 抓得住：①中间帧把标签拿掉（`text_nodes_outside_tooltips` 从 1 变 0）；②中间帧顺手挂 tooltip；
/// ③轨底头像位的名字不跟进度走（后半段三条）。
/// 抓不住：字色的深浅（控件树没有样式内省——那是 `shell/nav/label.rs` 的用例 + 出图的事）。
#[test]
fn a_mid_fold_frame_still_draws_the_labels() {
    let ui = ui();
    let progress = 0.4;
    let item = rail_item(
        &ui,
        NavItem::Instances,
        ItemView {
            selected: true,
            compact: false,
            progress,
            width: nav_width(ui.metrics(), progress),
        },
        None,
        Lang::En,
    );
    let account = account_item(
        &ui,
        NavItem::Instances,
        &RailAccount::signed_in("S", "Steve").nav(true, progress),
        indicator_size(ui.metrics()),
        None,
    );

    let (text, tip) = (text_tag(), tooltip_tag());
    let item_tree = tree_of(&item);
    let account_tree = tree_of(&account);

    assert_eq!(
        text_nodes_outside_tooltips(&item_tree, text, tip),
        1,
        "折叠半程（progress = {progress}）主序列项的标签必须还在树里，否则就是布尔门"
    );
    assert_eq!(
        tooltip_count(&item_tree, tip),
        0,
        "标签还看得见的时候不该挂 tooltip"
    );
    assert_eq!(
        text_nodes_outside_tooltips(&account_tree, text, tip),
        2,
        "轨底头像位半程必须同时有首字母块与账户名（名字跟进度走，同一个 `label::frame`）"
    );
    assert_eq!(tooltip_count(&account_tree, tip), 0);

    // 端点对照：折叠到位那一帧不画标签、挂 tooltip（M300 的判据一字未动）。
    let folded = rail_item(
        &ui,
        NavItem::Instances,
        ItemView {
            selected: true,
            compact: false,
            progress: 0.0,
            width: ui.metrics().nav_collapsed_width,
        },
        None,
        Lang::En,
    );
    let folded_tree = tree_of(&folded);
    assert_eq!(text_nodes_outside_tooltips(&folded_tree, text, tip), 0);
    assert_eq!(tooltip_count(&folded_tree, tip), 1);

    // 头像位的折叠端点：只剩首字母块（`S`），账户名交给 tooltip。
    let folded_account = account_item(
        &ui,
        NavItem::Instances,
        &RailAccount::signed_in("S", "Steve").nav(true, 0.0),
        indicator_size(ui.metrics()),
        None,
    );
    let folded_account_tree = tree_of(&folded_account);
    assert_eq!(
        text_nodes_outside_tooltips(&folded_account_tree, text, tip),
        0,
        "折叠端点上头像位整块都挂在 tooltip 子树里（名字与首字母都在里面）"
    );
    assert_eq!(tooltip_count(&folded_account_tree, tip), 1);
}

/// `rail_item` 的函数体（判据③的源码面只用它）：从签名到紧随其后的 `#[cfg(test)]`。
fn rail_item_body() -> String {
    const NAV_SOURCE: &str = include_str!("../nav.rs");
    let start = NAV_SOURCE
        .find("pub(super) fn rail_item")
        .expect("`rail_item` 还在 nav.rs 里");
    let tail = &NAV_SOURCE[start..];
    let end = tail
        .find("\n#[cfg(test)]")
        .expect("`rail_item` 之后是测试模块");
    tail[..end]
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// **判据③（M534，塔台 2026-11-24 改口径）**：进度在 `rail_item` 里**只有一个消费者**（标签），
/// 图标的位置读不到它——这就是「图标 x 只由这一帧轨宽决定」的源码面。
///
/// 原措辞「图标 x 在整段过渡中**恒定**」算术上做不到：药丸 56 宽、轨 88 ⇄ 64、居中布局 ⇒ 图标中心
/// x = `轨宽 / 2` = 44 ⇄ 32，整段必然横移 12px（这是 M300 的宽度轨本身，不是标签那一层）。要让 x
/// 字面恒定只有「药丸钉在 x = 4（静息展开态从 16 挪到 4，M283/M299 的取证图全废）」或「折叠档 ≥ 72
/// （改令牌）」两条路，都不批。所以判据落成：**标签这一层对图标位置的贡献严格为 0**。
///
/// 为什么走源码而不是真布局：`Element` 没有几何内省接口，而本仓造不出 `iced::Renderer` 的测试替身
/// （同一条限制记在 `components/inputs/field/tests.rs` 里）。数值基线在
/// `pages/tests/rail_width.rs` 的 `the_rail_icon_x_follows_only_the_width_rail`，两条互补。
///
/// 抓得住：①有人把 `view.progress` 也塞进图标/列宽（计数从 1 变 2——变异②就是这个形状）；
/// ②给药丸再套一层按进度算左内距的包装（`column![pill]` 断言红，这是「图标位置也插值」最现实的
/// 写法：`iced` 的 `align_x` 只有 Start/Center/End，连续插值只能靠内距）；③把 `align_x(Center)` 换成
/// 别的东西（后两条形态断言缺一）。
/// 抓不住：真画出来的像素位置（那要出图，见报告的「没验的部分」）。
#[test]
fn the_progress_has_exactly_one_consumer_inside_the_item() {
    let body = rail_item_body();
    assert_eq!(
        body.matches("view.progress").count(),
        1,
        "进度只许有一个消费者（标签的 `label::frame`）；列宽/图标也读它就是把图标位置也插值了：\n{body}"
    );
    assert!(
        body.contains("label::frame(ui, view.compact, view.progress,"),
        "那一个消费者必须是标签判据（`shell/nav/label.rs` 的 `frame`）：\n{body}"
    );
    // 图标的位置：列宽 = 这一帧轨宽，居中交给列，药丸是列的**第一个孩子**。
    // 这三条一起封死「给图标再插一层按进度算的左内距」那条路（`align_x` 只有 Start/Center/End，
    // 连续插值只能靠内距，而内距必然要么多一层包装、要么改列的 padding 链）。
    assert!(
        body.contains(".width(view.width)"),
        "item 列的宽必须就是这一帧的轨宽：\n{body}"
    );
    assert!(
        body.contains("column![pill]\n        .width(view.width)\n        .align_x(Alignment::Center)\n        .height(height);"),
        "药丸的横向位置必须只由「列宽 + 居中对齐」给出（列上不许再挂 padding/位移）：\n{body}"
    );
    assert_eq!(
        word_count(&body, "pill"),
        2,
        "药丸只许出现两次（定义一次、作为列的第一个孩子一次）；多出来的那次就是给图标包了一层：\n{body}"
    );
}

/// 按**词边界**数一个标识符出现的次数（`pill_width` 不算 `pill`）。
fn word_count(text: &str, word: &str) -> usize {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|token| *token == word)
        .count()
}

/// **判据①的消费点面**：连拍一次**真折叠**，**首个中间帧**标签仍在控件树里（布尔门会在那一帧就把它
/// 拿掉），折叠到位那一帧才不在。
///
/// 与 `shell/nav/label.rs` 的数值面互补：那边量的是可见度与字色的逐帧轨迹（判据本身），这里量的是
/// 「这一帧到底画没画」——真树抓得住「轨迹是对的、消费点又退回布尔门」这种两头不一致。
///
/// 抓得住：①消费点退回布尔门（首个中间帧 `false`）；②把 `compact` 也接上进度（`compact` 用例管）；
/// ③端点没落干净（末帧 `true`）。
/// 抓不住：中间帧的字色深浅（控件树没有样式内省）。
#[test]
fn the_first_intermediate_frame_still_draws_the_label() {
    use unlucky_design::motion::MotionScale;

    use crate::app::components::motion::{self, FRAME_MS};

    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    motion::snap_nav(true);
    assert!(motion::observe_nav(false), "折叠必须起跑一条宽度轨");

    let ui = ui();
    let metrics = ui.metrics();
    let (text, tip) = (text_tag(), tooltip_tag());
    let mut frames: Vec<(f32, bool)> = Vec::new();
    let mut guard = 0;
    loop {
        let progress = motion::nav(false);
        let account = RailAccount::signed_in("S", "Steve").nav(true, progress);
        let item = rail_item(
            &ui,
            NavItem::Instances,
            ItemView {
                selected: false,
                compact: false,
                progress: account.nav_progress(),
                width: account.nav_width(metrics),
            },
            None,
            Lang::En,
        );
        let tree = tree_of(&item);
        frames.push((progress, text_nodes_outside_tooltips(&tree, text, tip) == 1));
        if !motion::needs_frames() {
            break;
        }
        motion::advance_by(FRAME_MS);
        guard += 1;
        assert!(guard < 200, "左轨宽度轨没跑完");
    }

    assert_eq!(
        frames.first().map(|frame| frame.1),
        Some(true),
        "起跑那一帧标签还画着（点下去的第一帧不该有任何变化）"
    );
    let first_middle = frames
        .iter()
        .find(|(progress, _)| *progress > 0.0 && *progress < 1.0)
        .expect("折叠必须有中间帧");
    assert!(
        first_middle.1,
        "首个中间帧（progress = {}）标签必须还在树里——布尔门会在这里就把它拿掉",
        first_middle.0
    );
    assert_eq!(
        frames.last().map(|frame| frame.1),
        Some(false),
        "折叠到位那一帧不许再画标签（可读名由 tooltip 给）"
    );
}
