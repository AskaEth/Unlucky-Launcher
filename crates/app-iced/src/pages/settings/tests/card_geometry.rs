//! **M594**：设置页分组侧卡的内距真源（源码结构断言）。
//!
//! ## 为什么读源码而不是量 `Element`
//!
//! iced 的 `container::Style` 是一段闭包、`padding` 也不进 `Element` 的内省面（`size()` 只回
//! `Size<Length>`），所以「这张卡带 16 的内距与 16 的圆角」在单测里**量不到**。M593 报告 §4 的
//! 结论正是：现有两道守门（`no_hardcoded_tokens` 扫色值 / `layout_sources_take_every_size_from_tokens`
//! 扫 `.padding(<数字>)`）都看不见「该写的没写」，圆角更完全不在射程内。
//!
//! 先例：`pages/frame/tests.rs:203-210` 用 `layout::source::function_body` 钉 `frame::card` 画的是
//! 哪一层。这里同一套工具，钉的是「内距从卡片令牌来、且只有一层」。
//!
//! ## 抓得住 / 抓不住
//!
//! 抓得住（三种退回法都会红）：①容器的 `.padding(..)` 被删 / 换成字面量（不是
//! `ui.metrics().card_padding`）⇒ 第一条红；②内层列又把 8 塞回来（胶囊距卡边变 24）⇒ 第二条红；
//! ③圆角改回直角 / 换个档 ⇒ 第三条红。
//! 抓不住：**画出来的像素**（`DevDocs/artifacts/uispecfix1/` 的图与量测负责）；也抓不住「先赋给
//! 局部变量再 `.padding(card)`」这类等价重构（`source` 工具只认文本形状，见它的模块文档）。

use crate::pages::layout::source;

/// 侧卡：容器带 `card_padding` + `Large` 圆角，内层列**不再**自带内距。
#[test]
fn the_group_nav_card_takes_its_inset_from_the_card_token() {
    const FRAME: &str = include_str!("../frame.rs");

    // 容器那条链：`container(items) … .padding(..) … .style(..)`（`statement` 切到第一个 `;`）。
    let chain = source::statement(FRAME, "container(items)");
    let code = source::code_text(chain);
    assert!(
        code.contains(".padding(ui.metrics().card_padding)"),
        "分组侧卡的内距必须取卡片档令牌 `card_padding`（16）：\n{code}"
    );
    assert!(
        code.contains("ui.radius_dp(ShapeScale::Large)"),
        "分组侧卡的圆角必须是 `Large`(16)：它本来就是一张卡片：\n{code}"
    );
    assert!(
        code.contains("ui.layer(MaterialLayer::Card)"),
        "分组侧卡的底仍是 `MaterialLayer::Card`（`frame::BASE` 从同一层推）：\n{code}"
    );

    // 内层列：改前它自带 `[X2, X2]`(8)，与容器的 16 叠起来胶囊距卡边 24 —— 只有一处真源。
    let items = source::statement(FRAME, "let items = column(");
    assert!(
        !source::code_text(items).contains(".padding("),
        "内层列不许再叠内距（内距只有容器一处真源）：\n{items}"
    );
}
