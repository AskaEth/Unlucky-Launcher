//! M655：页头常驻「重新扫描」入口的判据（**按 text/key 定位，不靠坐标**）。
//!
//! ## 为什么是「源码结构 + 纯判据」两条腿
//!
//! iced 0.14 的 `Element` 没有内省接口（`instances/tests.rs` 的模块文档写过同一件事）：树里
//! 能数节点、读不到文案与消息。所以：
//!
//! | 要断的事 | 用什么 |
//! |---|---|
//! | 页头真的建了这颗入口、且交给它的是**当前模型** | 源码行（[`source::code_line`]，先剥注释） |
//! | 入口派的是**同一条** `RetryScan`（不新开命令） | 源码行 |
//! | 什么态可点 / 什么态忙碌 | [`look`] 纯判据（页面与用例共用这一个函数） |
//! | 点下去真的只发一趟 | `app/update/instances/rescan_tests.rs`（消息 → 命令计数） |
//!
//! 抓不住：真鼠标点击（那是 iced 的 `Widget::update`）；出图见 `DevDocs/artifacts/m655/`。

use unlucky_i18n::Lang;

use crate::pages::layout::source;
use crate::pages::model::ScanPhase;
use crate::pages::tests::scan;

use super::super::rescan::{look, Look};
use super::super::Texts;

/// 页头调用入口时递的是**当前模型**（三态 + 在飞位都从它读，页面不另抄一份状态）。
#[test]
fn the_header_calls_the_rescan_entry_with_the_page_state() {
    // 文件从**目录派生**取（M338 的做法）而不是 `include_str!` 写死：`pages/instances.rs` 贴着
    // 400 行，下一次拆页把 `view()` 搬走时，这里不该以「签名找不到」的形式误红。
    // `region_across` 还会跟一层转调，`view()` 拆成两层也是等价重构。
    let family = scan::family("instances");
    let texts: Vec<&str> = family.iter().map(|file| file.text.as_str()).collect();
    let body = source::region_across(&texts, "pub fn view<'a>(");
    let line = source::code_line(&body, ".action(rescan::entry(")
        .unwrap_or_else(|| panic!("页头没有一行**代码**建「重新扫描」入口：\n{body}"));
    assert!(
        line.contains("&model.instances"),
        "入口必须读当前模型（否则按钮永远画成同一个样子）：{line}"
    );
}

/// 入口接的是**同一条** `RetryScan`（⇒ 同一条 `RefreshInstances`），忙碌态用禁用 + 专用标签。
#[test]
fn the_entry_dispatches_the_same_retry_intent() {
    let entry = include_str!("../rescan.rs");
    let body = source::function_body(entry, "pub(super) fn entry<'a>(");
    let line = source::code_line(body, "Look::Ready => Button::new(")
        .unwrap_or_else(|| panic!("入口里没有一行**代码**建可点按钮：\n{body}"));
    assert!(
        line.contains("InstanceMessage::RetryScan"),
        "重扫入口必须派 `RetryScan`（与 Stalled 那颗同一条 `RefreshInstances`）：{line}"
    );
    assert!(
        source::has_code_line(
            body,
            "Look::Busy | Look::Idle => return buttons::text(ui, Button::disabled(label))"
        ),
        "忙碌 / 未就绪必须是**禁用**按钮（连点的第一道防线）：\n{body}"
    );
    assert!(
        body.contains("Look::Ready | Look::Idle => texts.scan_retry()"),
        "静息态的标签必须走 `Texts::scan_retry`（页面不写死文案）：\n{body}"
    );
    assert!(
        body.contains("texts.scan_busy()"),
        "忙碌态要有自己的标签（不能把标签留空）：\n{body}"
    );
}

/// **只有「已就绪 + 没有在飞」才可点**；在飞优先于三态（Stalled 里点过重试也画忙碌）。
#[test]
fn the_button_is_clickable_only_when_ready_and_idle() {
    assert_eq!(look(ScanPhase::Ready, false), Look::Ready);
    assert_eq!(look(ScanPhase::Ready, true), Look::Busy);
    assert_eq!(look(ScanPhase::Scanning, false), Look::Idle);
    assert_eq!(look(ScanPhase::Stalled, false), Look::Idle);
    assert_eq!(look(ScanPhase::Stalled, true), Look::Busy);
    assert_eq!(look(ScanPhase::Scanning, true), Look::Busy);
}

/// 中英两个标签都从目录取，且「忙碌」与「重新扫描」是两句话（切语言真的变）。
#[test]
fn the_busy_label_is_its_own_translated_string() {
    for lang in [Lang::En, Lang::ZhCn] {
        let texts = Texts::of(lang.catalog());
        assert!(!texts.scan_busy().is_empty(), "{lang:?} 的忙碌标签是空的");
        assert_ne!(
            texts.scan_busy(),
            texts.scan_retry(),
            "{lang:?}：忙碌态与静息态必须是两个标签，否则点下去看不出变化"
        );
    }
    assert_ne!(
        Texts::of(Lang::En.catalog()).scan_busy(),
        Texts::of(Lang::ZhCn.catalog()).scan_busy(),
        "忙碌标签必须真的跟语言走"
    );
}

/// **Stalled 那一屏的旧按钮保留**（本 mission 不改现有语义）。
#[test]
fn the_stalled_screen_keeps_its_own_retry_button() {
    let scan = include_str!("../detail/scan.rs");
    // `function_region`（不是 `function_body`）：把 `detail_side` 拆成两层再转调是等价重构，
    // 判据不该因此假红（M252 r1 的 T29 口径）。
    let body = source::function_region(scan, "fn detail_side");
    assert!(
        source::has_code_line(&body, "Message::Instances(InstanceMessage::RetryScan),"),
        "Stalled 分支的「重新扫描」按钮被删了 / 换了消息：\n{body}"
    );
    assert!(
        body.contains("texts.scan_retry()"),
        "Stalled 按钮的文案必须仍走 `Texts::scan_retry`：\n{body}"
    );
}
