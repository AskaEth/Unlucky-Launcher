//! **详情栏**：正文段走 `frame::prose`、最窄元信息卡装得下最长值、演示数据齐全、正文档够长。
//!
//! M527 从 `tests.rs` 搬出（纯搬移：函数体与断言一字未改，只把 `include_str!` 与
//! `super::super::layout` 的路径按新位置改写）。
//!
//! | 用例 | 抓什么 |
//! |---|---|
//! | [`the_detail_note_goes_through_the_prose_box`] | 正文段进了 `frame::prose`（不是整页块 `frame::body`） |
//! | [`meta_card_value_fits_on_one_line_at_the_narrowest_card`] | 最窄 160 外框装得下 12px 的时戳（字级与内距是一对） |
//! | [`every_demo_entry_has_name_version_and_loader`] | 演示数据每条都有名 / 版本 / 加载器，默认选中不越界 |
//! | [`detail_paragraph_is_long_enough_to_wrap`] | 正文档够长，看得出行宽上限 |
//!
//! `frame::prose` 的块宽与散文列宽是两个量，接错一行不会红别的用例——所以这条接线单独钉。

use crate::app::view::localtime::{format_local, parse_iso_utc};
use crate::pages::layout::source;

use super::super::{DEMO, NOTE, SELECTED};

/// **散文接线**：详情页的正文段必须进 `frame::prose`（424），不许直接塞进 `frame::body`（1044）。
///
/// M102 把「块宽」与「散文列宽」拆成两个量之后，接错一行代码就会让 361 字符的正文在 1180 窗宽下
/// 排成 170 字符一行，而不红任何测试。这条断言把接线本身钉住。
#[test]
fn the_detail_note_goes_through_the_prose_box() {
    let body = source::function_body(include_str!("../detail.rs"), "fn push_text");

    assert!(
        source::code_text(body).contains("frame::prose("),
        "正文段没有走 frame::prose（注释里写不算）：\n{body}"
    );
    assert!(
        !source::code_text(body).contains("frame::body("),
        "正文段被塞进了整页块（会失去 72 字符行宽承诺）：\n{body}"
    );
}

/// 元信息卡必须装得下**卡内最长的那条值**（视觉 r2：136 漏算 padding；M229 复审 P1-2 换成
/// ELEVATED CARD 之后内距 24 + 值 16px 又让它折行，同排卡底不齐）。
///
/// ## 判据是「墨水宽 ≤ 内宽」，数值是**量出来的**（不是算出来的）
///
/// 最长的那条值是 LAST PLAYED 的时戳。M724 之后它有**两种上屏形态**（同一个时刻）：
///
/// | 偏移 | 值 | 字符数 |
/// |---|---|---|
/// | 本机 `+08:00` | `2026-10-30 03:22` | 16 |
/// | 探不到（回退） | `2026-10-29 19:22 UTC` | **20** |
///
/// 卡片必须装得下**最长的那个**（UTC 回退串，20 字符，仍比加载器版本串长）。两个形态都由
/// `app/view/localtime.rs::format_local`（M724 的唯一格式化入口）产出，本用例直接调它取最大值；
/// 边界样例在 `app/view/tests/localtime.rs` 与 `localtime.rs` 的内联用例里。
///
/// 量法：`page-instances-detail-dark.png`（1180×760，2 列布局）右卡的值行 y 440–448，
/// 墨水横向 706…823 = **118px**，而卡内宽 = 外框 − 2×内距。两个档位都量过：
///
/// | 值字级 | 时戳墨水宽 | 160 外框（内宽 120）下 |
/// |---|---|---|
/// | `BodyMedium` 14 | **138px** | 放不下（折行 ⇒ 卡底不齐） |
/// | `BodySmall` **12** | **118px** | 放得下（余 2px；实际 2 列宽 206 余 62px） |
///
/// 所以 `elevated::TITLE_ROLE` 是 `BodySmall`、`elevated::PAD` 是 20 —— 这两件事**必须一起改**，
/// 本测试把它们与卡片外框绑在同一条不等式上；任何一项回退（值改回 14、内距改回 24）都会红。
#[test]
fn meta_card_value_fits_on_one_line_at_the_narrowest_card() {
    use crate::app::components::surfaces::elevated;
    use crate::pages::layout::{measure_cap_px, META_CARD_MIN_WIDTH, META_GAP};

    /// UTC 回退串在 `BodySmall`(12px) 下的墨水宽（量法见函数文档）。
    const TIMESTAMP_PX_AT_12: f32 = 118.0;
    /// 同一个串在 `BodyMedium`(14px) 下的墨水宽——留在这里是为了让「改回 14」的人一眼看到代价。
    const TIMESTAMP_PX_AT_14: f32 = 138.0;

    // 量测对象是**产品格式化函数的输出**（`app/view/localtime.rs::format_local`），不是手写常量：
    // 同一时刻按「有偏移 / 探不到」两档各取一次，卡片按最长的那个取值。
    const FIXTURE_ISO: &str = "2026-10-29T19:22:00Z";
    let at = parse_iso_utc(FIXTURE_ISO).expect("RFC3339 夹具");
    let local = format_local(at, Some(8 * 3_600));
    let utc = format_local(at, None);
    assert_eq!(local, "2026-10-30 03:22", "有偏移时是本机时间");
    assert_eq!(utc, "2026-10-29 19:22 UTC", "探不到时保留 UTC 标记");
    assert_ne!(
        local, utc,
        "偏移分支丢了（两档都成了 UTC 串）：本机时区那一行白改了"
    );

    let longest = [&local, &utc]
        .into_iter()
        .max_by_key(|text| text.chars().count())
        .expect("两种形态都在这儿");
    assert_eq!(longest, &utc, "最长形态是无偏移的 UTC 回退串");
    assert_eq!(
        longest.chars().count(),
        20,
        "最长元信息值的字符数变了就要重新量墨水宽"
    );

    // ① 字级与内距是**一对**：先钉住两个常量，再钉不等式（否则改字级不会红）。
    let role = elevated::TITLE_ROLE;
    assert_eq!(role, unlucky_design::typography::TypeRole::BodySmall);
    assert_eq!(
        role.style().size_px,
        12.0,
        "值字级必须是 12px（14px 下时戳 138px 放不下）"
    );
    assert_eq!(
        elevated::PAD,
        20.0,
        "卡内距是 20（规格卡的 24 会挤到 166 > 160）"
    );
    // M430：这里原本还有一条 `elevated::PAD == LayoutMetrics::card_padding`。那句把两个不同来源的
    // 量说成「同源」——描边卡内距按规格取 **16**（`12` §4.1 / `12b` §3.4），密集卡内距按
    // 「160 外框放得下 118px 值串」取 **20**。真正承重的是下面那两条不等式（内宽装得下时戳），
    // 换掉那条同源断言不改判据强度。
    // 绑定成局部变量再过断言：全是常量的话 clippy 会判「常量断言」（评审集里的既有写法）。
    let measured_14 = TIMESTAMP_PX_AT_14;
    let inner_min_width = META_CARD_MIN_WIDTH - 2.0 * elevated::PAD;
    assert!(
        measured_14 > inner_min_width,
        "如果 14px 也能放下（{measured_14} ≤ {inner_min_width}），这条登记就该删掉"
    );

    // ② 最窄的外框（160）减掉两侧内距，必须放得下 12px 的时戳。
    let inner_min = META_CARD_MIN_WIDTH - 2.0 * elevated::PAD;
    assert!(
        inner_min >= TIMESTAMP_PX_AT_12,
        "最窄卡内宽 {inner_min}px 装不下 {TIMESTAMP_PX_AT_12}px 的时戳（外框 {META_CARD_MIN_WIDTH} − 2×{}）",
        elevated::PAD
    );

    // ③ 实际版面（2 列，行宽上限 424）也要放得下——这是出图那一档。
    let two_columns = (measure_cap_px() - META_GAP) / 2.0;
    assert!(
        two_columns - 2.0 * elevated::PAD >= TIMESTAMP_PX_AT_12,
        "两列布局下卡内可用 {}px 装不下 {TIMESTAMP_PX_AT_12}px",
        two_columns - 2.0 * elevated::PAD
    );
    // 卡片宽度契约没动（复审要求「不破卡片宽度契约」）。
    assert_eq!(META_CARD_MIN_WIDTH, 160.0);
}

#[test]
fn every_demo_entry_has_name_version_and_loader() {
    for entry in &DEMO {
        assert!(!entry.name.is_empty());
        assert!(!entry.version.is_empty());
        assert!(!entry.loader.is_empty());
    }
    assert!(SELECTED < DEMO.len());
}

#[test]
fn detail_paragraph_is_long_enough_to_wrap() {
    // 行宽上限 ≈ 72 字符/行；写够几行才看得出断行位置
    assert!(NOTE.len() > 200, "正文档太短，看不出行宽上限");
}
