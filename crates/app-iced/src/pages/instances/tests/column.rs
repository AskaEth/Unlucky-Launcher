//! **行距唯一真源**：`list_column()` 对行容器的间距只能来自 `ROW_SPACING`（底部内缩同理）。
//!
//! M527 从 `tests.rs` 搬出（纯搬移）。判据读 `instances/column.rs` 的**源码形状**，理由在下面
//! 那条用例的文档里（变异实测：几何断言看不见页面又叠了一层间距）。
//!
//! 想改 `list_column()` 里的间距写法，先看这里：`rows.spacing(…)` 的实参必须能顺绑定追回
//! `ROW_SPACING`。

use crate::pages::layout::source;

/// **源码结构**：`list_column()` 里对行容器的间距**只能**来自 [`ROW_SPACING`]。
///
/// 为什么读源码：变异实测（M102 r1）把 `.spacing(ui.space(Space::X1))` 加回行容器后，
/// 几何断言照样绿——它算的是常量，看不见页面又叠了一层。iced 的 Element 又没有内省接口，
/// 所以只能断言这段代码的形状。
///
/// ## 两层判据（r4 复审的 M4 订正）
///
/// | 层 | 判据 | 抓的是 |
/// |---|---|---|
/// | ① 构建链 | `let mut rows = column(…);` 这条语句链上不许有 `.spacing(` | 直接写在链上的间距（变异 D） |
/// | ② 语句序列 | `list_column()` 里**每一处** `rows.spacing(…)` 的实参都要**顺绑定追回 `ROW_SPACING`** | **另起一条语句**再叠间距（变异 M4，含「先把令牌挪进一条 `let`」的写法） |
///
/// 为什么②要追绑定而不是比字面：合法写法有几种形状——`rows = rows.spacing(ui.space(spacing))`
/// 直接取自 `if let Some(spacing) = ROW_SPACING`，或先 `let spacing = ROW_SPACING;` 再中转
/// （变异 H3）。`layout/source.rs::derived_from` 顺 `let` / `Some(…) =` 两种绑定往回追最多三跳，
/// 于是「真源」放行、「中转了一层 `Space::X1`」判否。
///
/// **抓得住**：构建链上的字面量间距（D）、另起语句的行距（M4）、`ROW_SPACING` / `LIST_BOTTOM_INSET`
/// 两个真源被摘掉；`column![head, scroller]` 上的合法间距不受影响（变异 J，绿）；
/// **抓不住**：把间距算进别处再以非令牌形式传进 `list_row()`（那要改组件几何，代码评审能看出来）、
/// 以及绕过 `rows.spacing(…)` 这个调用形状的写法。
#[test]
fn list_column_spaces_rows_only_from_the_shared_constant() {
    // M457：`list_column` 搬进了 `instances/column.rs`（`instances.rs` 加完搜索行后到 450 行）。
    // 断言内容一字未变，只换被扫的文件——它盯的是「那一段代码的形状」，与文件落在哪无关。
    let file = include_str!("../column.rs");
    let body = source::function_region(file, "fn list_column");
    let rows_chain = source::statement(file, "let mut rows = column(");

    assert!(
        source::code_text(&body).contains("ROW_SPACING"),
        "列表行距必须从 ROW_SPACING 取（注释里写不算），不许另写：\n{body}"
    );
    assert!(
        source::code_text(&body).contains("LIST_BOTTOM_INSET"),
        "底部内缩必须从 LIST_BOTTOM_INSET 取（注释里写不算）：\n{body}"
    );

    // ① 行容器的构建链上不许叠间距（`column![head, scroller]` 上的合法间距不在这条链里）。
    // 判据走「代码行」（`source::code_text` 剥注释）：注释掉的 `.spacing(..)` 等于没有间距。
    assert!(
        !source::code_text(rows_chain).contains(".spacing("),
        "行容器的构建链上又出现了间距（M102 ② 的页级附加量）：\n{rows_chain}"
    );

    // ② 语句序列：每一处 `rows.spacing(…)` 的实参都必须**顺绑定追回 `ROW_SPACING`**
    //    （直接用它、或 `let spacing = ROW_SPACING` 再中转都算；先 `let extra = Space::X1;`
    //     再 `rows.spacing(ui.space(extra))` 则红——r4 复审的变异 M4）
    //
    // 判据走**代码文本**（`source::code_text` 剥注释）：注释掉的 `rows.spacing(..)` 不算「应用了间距」，
    // 否则把那一行注释掉整条用例会绿着通过（T29 的同族退化）。
    let body = source::code_text(&body);
    let applied = source::call_arguments(&body, "rows.spacing(");
    assert!(
        !applied.is_empty(),
        "`list_column()` 里没有把 ROW_SPACING 应用到行容器的调用（注释掉也算没有）：\n{body}"
    );
    for argument in &applied {
        let ident = argument
            .split_once("ui.space(")
            .map(|(_, rest)| rest)
            .unwrap_or(argument);
        let ident: String = ident
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .collect();

        assert!(
            argument.contains("ui.space("),
            "行容器的间距实参必须走令牌栅格（`ui.space(…)`），收到 {argument:?}"
        );
        assert!(
            !argument.contains("Space::"),
            "行容器的间距实参里直接写了令牌档位：{argument:?}\n{body}"
        );
        assert!(
            source::derived_from(&body, &ident, "ROW_SPACING"),
            "行容器的间距不是从 ROW_SPACING 来的（`{ident}` 追不到 ROW_SPACING）——\
             M102 ② 的页级附加量不许另起一条语句塞回来：{argument:?}\n{body}"
        );
    }
}

/// **M594**：列表卡的卡片内距取 `card_padding`(16)，底部仍是滚动内缩（源代码层，钉住形状）。
///
/// 为什么读源码：iced 的 `container::Style` / `padding` 没有运行期内省接口（M593 报告 §4 的结论：
/// 现有守门扫的是「写错了要红」，看不见「该写的没写」）。这里钉的是 M594 改的那**一个**容器：
///
/// | 项 | 值 | 依据 |
/// |---|---|---|
/// | 上 / 左 / 右 | `ui.metrics().card_padding` = 16 | 卡片档（`frame::card` 同一个令牌） |
/// | 底 | `LIST_BOTTOM_INSET` = 8 | 滚动裁切的那条带，**不是**卡片内距（M102 / 视觉复审 ②） |
/// | 圆角 | `ShapeScale::Large` = 16 | 它本来就是一张卡 |
///
/// **抓得住**：有人把上/左/右退回 0（就是 M594 修的那个缺陷）、或把底部也换成 16（可视区再少 8、
/// 并且让「内缩」与「卡片内距」混成一个数）、或把圆角改回直角。
/// **抓不住**：像素（`DevDocs/artifacts/uispecfix1/` 的图与量测负责）；也抓不住等价重构
/// （先赋局部变量再 `.padding(..)`），那是 `layout::source` 的已知边界。
#[test]
fn the_list_card_takes_card_padding_on_its_top_and_sides() {
    let file = include_str!("../column.rs");
    let chain = source::statement(file, "container(column![search_row, head, body]");
    let code = source::code_text(chain);

    for needle in [
        "top: ui.metrics().card_padding",
        "right: ui.metrics().card_padding",
        "left: ui.metrics().card_padding",
        "bottom: ui.space(LIST_BOTTOM_INSET)",
    ] {
        assert!(
            code.contains(needle),
            "列表卡的卡片内距少了 `{needle}`（M594：上/左/右 = 卡片档 16，底部 = 滚动内缩）：\n{code}"
        );
    }
    assert!(
        code.contains("ui.radius_dp(ShapeScale::Large)"),
        "列表卡的圆角必须是 `Large`(16)：\n{code}"
    );
}
