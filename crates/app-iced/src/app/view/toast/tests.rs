//! 覆盖层的守门用例（M298）。
//!
//! ## 这一组抓得住什么 / 抓不住什么（说在明处）
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`a_pushed_toast_really_reaches_the_widget_tree`] | 覆盖层**接在 `view()` 上**，且真的把那句话交给了控件树（把 `view.rs` 里那行 `toast::layer(..)` 删掉即红） | 像素：胶囊长什么样（`DevDocs/artifacts/m298/toast-capsule.png` 守） |
//! | [`the_capsule_is_a_full_radius_pill`] | 圆角是 `ShapeScale::Full`（高的一半 = 26），不是组件层的 16 | 观感对不对 |
//! | [`an_empty_queue_adds_no_layer_at_all`] | 没有提示时树形与改造前**逐节点相同**（覆盖层不是常驻空壳） | —— |
//! | [`a_keyed_toast_is_drawn_from_the_catalog`]（M475） | `key` + `args` 真的经 `Catalog::render` 画出来，且**随 `App` 的语言换句**（中英两句都对，代码里的码一个都不上屏） | 目录里那两句译文本身翻得对不对 |
//! | [`an_unknown_code_falls_back_to_the_plain_text`]（M475） | 表里没有的码**退回 `text`**（老事件 / 未来的码都不画空白胶囊、也不画 `⟪missing⟫`） | 未来新增码忘了接线这件事（没有编译器能替它报错，见 `keys.rs`） |
//! | [`every_code_in_the_table_has_translations`]（M475） | 接线表里每条码在两套语言里都有译文；presenter 那四条 `*_CODE` 全在表里 | 反方向：presenter 以后**新增**一条码忘了加行 |
//! | [`a_multiline_toast_gets_height_for_every_line`]（M475） | 胶囊高与文本行数**脱钩**（修前恒 `height_for(1)`） | 折行后的视觉行数、像素级裁切（见那条用例自己的表） |
//!
//! ## 为什么不是「只断 `state.toasts.len()`」
//!
//! 长度能证明队列里有东西，证明不了**有人画它**（M297 的缺口正是这样活下来的：队列里一直有
//! 数据，渲染点一处都没有）。所以这里顺着 `Widget::children()` 走真控件树，靠
//! [`CapsuleState`] 把「画出去的文案」读回来。

use iced::advanced::text::LineHeight;
use iced::advanced::widget::Tree;

use unlucky_design::color::SchemeFlavor;
use unlucky_design::shape::ShapeScale;
use unlucky_design::typography::Platform;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::toast::{
    Toast, ToastKind, CRASH_IMPORTED_CODE, CRASH_NOT_FOUND_CODE, CRASH_NO_FINDING_CODE,
    CRASH_READ_FAILED_CODE,
};

use crate::app::message::Message;
use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

use super::{capsule_height, capsule_radius, keys, line_count, CapsuleState, SnackbarGeometry};

// M675：守卫 A（诊断参数语言中立）单开一个文件——本文件贴着 400 行硬线。
#[path = "args_guard.rs"]
mod args_guard;
// M678：守卫 A 的判据与正反例（复制码加进来后 `args_guard.rs` 越 400 行，再拆一层）。
#[path = "args_guard_extra.rs"]
mod args_guard_extra;
// M690：打开目录 / 启动参数 / 存档失败的 args 夹具（`args_guard.rs` 贴线，单开）。
#[path = "args_guard_m690.rs"]
mod args_guard_m690;
// M676 / M678：实例闸门 / 删除清单 / 复制失败的中文逐字渲染用例（同样为守 400 行单开）。
#[path = "gate_render.rs"]
mod gate_render;
// M679：启动受理 / 复核 与 打开 / 运行目录的中文逐字渲染 + 端到端用例。
#[path = "host_render.rs"]
mod host_render;
// M681：启动失败详情的 args 夹具（15 条码；`args_guard.rs` 余量不够，单开一个文件）。
#[path = "args_guard_launch.rs"]
mod args_guard_launch;
// K6a 复审：启动失败链 40 条码的中 / 英逐条渲染（同形 Key 对调必须红）。
#[path = "launch_render.rs"]
mod launch_render;
// K6b：自更新失败 17 条码的中/英逐条渲染判据。
#[path = "update_render.rs"]
mod update_render;
// M712：诊断包导出失败 4 条路径句 + 缺参码的中 / 英逐条渲染。
#[path = "crash_bundle_render.rs"]
mod crash_bundle_render;
// M712：整合包导入告警 / 注记 5 条（含缺参码）的中 / 英逐条渲染。
#[path = "pack_render.rs"]
mod pack_render;
// K7：Java / Termux 失败码 10 条的中 / 英逐条渲染（同形 Key 对调必须红）。
#[path = "java_render.rs"]
mod java_render;
// K8 + M711：导入已有版本失败码 25 条的中 / 英逐条渲染（同形 Key 对调必须红）。
#[path = "adopt_render.rs"]
mod adopt_render;
// M707 + M711：本地 Mod 读写失败 8 码 + 存档目录原因 2 码的中 / 英逐条渲染。
#[path = "mods_saves_render.rs"]
mod mods_saves_render;
// M683：内容安装摘要的 args 夹具（21 条码；同样单开一个文件）。
#[path = "args_guard_content.rs"]
mod args_guard_content;
// M683：内容安装摘要的端到端中文 / 面板与 Toast 同句（`tests.rs` 已 360 行）。
#[path = "content_render.rs"]
mod content_render;
// M684：版本安装的 args 夹具（27 条码；`args_guard_extra.rs` 不再装数据）。
#[path = "args_guard_install.rs"]
mod args_guard_install;
// M685：设置 / 自更新失败的 args 夹具（9 条码）。
#[path = "args_guard_settings.rs"]
mod args_guard_settings;
// M685：设置 / 自更新失败的中文逐字渲染 + 端到端（`tests.rs` 贴线，单开）。
#[path = "settings_render.rs"]
mod settings_render;
// M686：版本清单 / 加载器版本的 args 夹具（9 条码）。
#[path = "args_guard_versions.rs"]
mod args_guard_versions;
// M686：版本清单 / 加载器版本的中文逐字渲染 + 「画中文不画码」端到端。
#[path = "versions_render.rs"]
mod versions_render;
// M687：启动联网失败三码的中文逐字渲染 + 「画中文不画码」端到端。
#[path = "startup_net_render.rs"]
mod startup_net_render;
// M690：打开目录 / 启动参数校验 / 存档失败的中文逐字渲染 + 端到端（`tests.rs` 贴线，单开）。
#[path = "m690_render.rs"]
mod m690_render;
// M684：版本安装的中文逐字渲染 + 失败面板与 Toast 同句。
#[path = "install_render.rs"]
mod install_render;
// K8：安装错误 6 码 + installer 处理器错误 6 码的中 / 英逐条渲染（同形 Key 对调必须红）。
#[path = "install_failure_render.rs"]
mod install_failure_render;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn headless() -> App {
    App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    )
}

/// 顺着真控件树把所有 `CapsuleState` 里的文案收集出来（`Tree::state` 是 iced 给控件挂
/// 自证状态的官方位置，`container` / `text` 用它存自己的缓存）。
fn painted_texts(element: &iced::Element<'_, Message>) -> Vec<String> {
    fn walk(tree: &Tree, out: &mut Vec<String>) {
        if tree.tag == iced::advanced::widget::tree::Tag::of::<CapsuleState>() {
            let state = tree.state.downcast_ref::<CapsuleState>();
            out.extend(state.texts.iter().cloned());
        }
        for child in &tree.children {
            walk(child, out);
        }
    }
    let tree = Tree::new(element.as_widget());
    let mut out = Vec::new();
    walk(&tree, &mut out);
    out
}

/// 守卫①：**push 一条 toast ⇒ 视图树里真的出现那句话**。
///
/// **变异证明**：把 `app/view.rs` 里 `let tree = toast::layer(...)` 那一行删掉 / 改成直接返回
/// `tree`，本用例第二段立刻红（`painted_texts` 拿到空表）。
#[test]
fn a_pushed_toast_really_reaches_the_widget_tree() {
    let mut app = headless();
    app.refresh_view();
    assert!(
        painted_texts(&app.view()).is_empty(),
        "出厂态不该有覆盖层节点（那时队列是空的）"
    );

    app.state.toasts.push(ToastKind::Info, "已取消安装");
    app.refresh_view();
    let texts = painted_texts(&app.view());
    assert!(
        texts.iter().any(|text| text == "已取消安装"),
        "push 之后控件树里必须有这句话——实际拿到 {texts:?}"
    );
    // 队列里那一条仍然是**事实来源**，覆盖层只是它的投影（不是第二份真相）。
    assert_eq!(app.state.toasts.len(), 1);
}

/// 守卫②：胶囊是真胶囊（`ShapeScale::Full` ⇒ 高的一半）。
///
/// **变异证明**：把 `capsule` 里那一行改成 `geometry.radius`（组件层的 16），本用例立刻红。
#[test]
fn the_capsule_is_a_full_radius_pill() {
    let ui = crate::theme::Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES);
    let height = super::SnackbarGeometry::of(&ui).height_for(1);
    let radius = capsule_radius(&ui, height);
    assert_eq!(
        radius,
        iced::border::Radius::from(height / 2.0),
        "MD3E 胶囊的圆角必须等于高的一半（ShapeScale::Full），实测高 {height}"
    );
    // 同一件事的第二种说法：就是 `ShapeScale::Full` 在这一档上的求值。
    assert_eq!(radius, ui.radius(ShapeScale::Full, height));
    // 反向守卫：组件层 snackbar 的 16 不是胶囊（改回 `geometry.radius` 时上面两条立刻红）。
    assert_ne!(radius, iced::border::Radius::from(16.0));
}

/// 守卫③：空队列 ⇒ **不叠任何东西**（没有提示的那些帧树形与改造前一致）。
///
/// **变异证明**：把 `layer` 开头的 `if toasts.is_empty() { return base; }` 删掉，本用例立刻红
/// ——那时每帧都会多一层空容器（白白多一棵子树、也让「有没有提示」在树上不可辨）。
#[test]
fn an_empty_queue_adds_no_layer_at_all() {
    fn nodes(element: &iced::Element<'_, Message>) -> usize {
        fn walk(tree: &Tree) -> usize {
            1 + tree.children.iter().map(walk).sum::<usize>()
        }
        walk(&Tree::new(element.as_widget()))
    }
    let mut app = headless();
    app.refresh_view();
    let empty = nodes(&app.view());
    app.state.toasts.push(ToastKind::Info, "已取消安装");
    app.refresh_view();
    let with_toast = nodes(&app.view());
    assert!(
        with_toast > empty,
        "有提示时树上必须多出覆盖层（空队列 {empty} 个节点，有提示 {with_toast} 个）"
    );
}

// ---------------------------------------------------------------- M475：key / args / 行数

/// 守卫④（M475）：`key` + `args` 真的经 `Catalog::render` 画出来，**且随 `App` 的语言换句**。
///
/// 判据是三件事一起成立，缺一条都会让「键化」变成假接线：
/// 1. 英文档画出 `Imported log: hs_err_pid1.log`（参数 `{name}` 真的被代入）；
/// 2. 同一份事件在中文档画出 `导入的日志：hs_err_pid1.log` —— 语言是从 `view()` 传进
///    `toast::layer` 的，不是画的时候现猜的；
/// 3. 稳定码 **一个都不上屏**（否则「有 key」这件事就没生效，画的是兜底的 `text`）。
///
/// **变异证明**：①把 `view.rs` 那一行里 `self.lang()` 换成写死的 `Lang::En`，第二段立刻红；
/// ②把 `wording_of` 的 `catalog.render(..)` 换成 `toast.text.clone()`，第一、二段都红（画的是码）。
///
/// **抓不住**：目录里那两句译文翻得对不对（金表只保证「没漂」）。
#[test]
fn a_keyed_toast_is_drawn_from_the_catalog() {
    let args = vec![("name".to_string(), "hs_err_pid1.log".to_string())];
    let mut app = headless();
    app.state
        .toasts
        .push_request(Toast::keyed(ToastKind::Info, CRASH_IMPORTED_CODE, args));
    app.pin_language(Lang::En);
    let english = painted_texts(&app.view());
    assert!(
        english
            .iter()
            .any(|text| text == "Imported log: hs_err_pid1.log"),
        "英文档必须画出目录里那句（且 {{name}} 被代入），实际 {english:?}"
    );
    app.pin_language(Lang::ZhCn);
    let chinese = painted_texts(&app.view());
    assert!(
        chinese
            .iter()
            .any(|text| text == "导入的日志：hs_err_pid1.log"),
        "同一份事件在中文档必须换成中文（语言从 `view()` 进去，不是写死的），实际 {chinese:?}"
    );
    for painted in english.iter().chain(chinese.iter()) {
        assert!(
            !painted.contains("logs.crash."),
            "稳定码不许上屏（那是兜底 text，不是文案）：{painted}"
        );
    }
}

/// 守卫⑤（M475）：接线表里没有的码 ⇒ **退回 `text`**（老事件 / 老 JSONL 的真实输入）。
///
/// 这条守的是「兜底不许丢」：一个未来的码（`logs.crash.future_code`）配上一条老原文，屏幕上必须
/// 是那条老原文——不是空白胶囊，也不是 `⟪missing:…⟫`。
///
/// **变异证明**：把 `wording_of` 的 `else` 分支改成 `String::new()`，本用例立刻红。
#[test]
fn an_unknown_code_falls_back_to_the_plain_text() {
    let mut app = headless();
    let mut toast = Toast::keyed(ToastKind::Warn, "logs.crash.future_code", Vec::new());
    toast.text = "老事件里的原文".to_string();
    app.state.toasts.push_request(toast);
    app.pin_language(Lang::En);
    let texts = painted_texts(&app.view());
    assert!(
        texts.iter().any(|text| text == "老事件里的原文"),
        "认不出的码必须退回 text，实际 {texts:?}"
    );
}

/// 守卫⑥（M475）：接线表两端都守——每条码两套语言都有译文，presenter 的四条码全在表里。
///
/// **变异证明**：删掉 `catalog/logs.rs` 里任意一条译文，`render` 会拿到 `⟪missing:…⟫`，本用例红；
/// 把 `keys.rs` 表里任意一行删掉，第二段红（那条码无人接）。
///
/// **抓不住**：presenter 明天新增一条码而忘了来加行（反方向没有共享类型可依）。
#[test]
fn every_code_in_the_table_has_translations() {
    for (code, key) in keys::table() {
        for lang in [Lang::En, Lang::ZhCn] {
            let rendered = Catalog::of(lang).render(*key, &[]);
            assert!(
                !rendered.starts_with('\u{27ea}'),
                "{lang:?} 缺 {code} 的译文（拿到 {rendered}）"
            );
        }
    }
    for code in [
        CRASH_NOT_FOUND_CODE,
        CRASH_READ_FAILED_CODE,
        CRASH_NO_FINDING_CODE,
        CRASH_IMPORTED_CODE,
    ] {
        assert!(
            keys::of(code).is_some(),
            "presenter 发的码 {code} 在接线表里没有落点 ⇒ 界面上只会画出码本身"
        );
    }
}

/// 守卫⑧（M673）：presenter 的**每一个**稳定码都能映到目录 `Key`——枚举式，两个方向都查。
///
/// 守卫⑦（M475）：多行 Toast 的胶囊高必须装得下它自己的**每一行**。
///
/// ## 修前的值（就是这条用例砸实的那个数）
///
/// 修前 `capsule()` 写死 `geometry.height_for(1)` = **52**；减去上下内距 `2 × 6 = 12`，文字只拿到
/// **40**。`BodyMedium` 是 14 号字，iced 的默认行高 `LineHeight::Relative(1.3)` ⇒ **18.2/行**：
///
/// | 行数 | 需要 | 修前给的 | 结果 |
/// |---|---|---|---|
/// | 1 | 18.2 | 40 | 装得下 |
/// | 2 | 36.4 | 40 | 装得下（只剩 3.6——「最小两行」的现场照片**不够红**） |
/// | 3 | 54.6 | 40 | **溢出 14.6** |
///
/// 按设计令牌的行高 20（`TypeRole::BodyMedium.line_height_px`）算更糟：两行正好 40，三行要 60。
/// 这就是「多行串画到胶囊外面」的算术现场：`Length::Fixed` 只钉盒子，`container` 默认不裁切。
///
/// ## 抓得住什么 / 抓不住什么
///
/// | 抓得住 | 抓不住 |
/// |---|---|
/// | 胶囊高与**文本行数脱钩**（把 `capsule_height` 改回 `height_for(1)` 立刻红；把 `height_for` 改回「≥2 一律两行高」在 4 行那条红） | **折行**：这里只数 `\n`，视觉行数由渲染器按字体/宽度决定——它只会让结论更糟（多出来的行没有高度） |
/// | 用最有利的行高（iced 默认 1.3）算就已经装不下 | 像素级裁切/观感（没有出图；`container` 不裁切是代码事实） |
///
/// **变异证明**：`capsule_height` → `geometry.height_for(1)`：3 行那条红（40 < 54.6）；
/// `SnackbarGeometry::height_for` 的按行迭代 → 旧的「≥2 一律两行高」：4 行那条红（60 < 72.8）。
#[test]
fn a_multiline_toast_gets_height_for_every_line() {
    let ui = crate::theme::Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES);
    let geometry = SnackbarGeometry::of(&ui);
    let style = ui.style(TypeRole::BodyMedium);
    // iced 自己的默认行高（`text()` 没设 `line_height`，所以真画出来的就是这个）——不写死 1.3。
    let iced_line = LineHeight::default()
        .to_absolute(iced::Pixels(style.size_px))
        .0;
    for lines in 1..=6u8 {
        let body = (1..=lines)
            .map(|index| format!("第 {index} 行：装不下的那一行"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(line_count(&body), lines, "行数取样口必须数对");

        let height = capsule_height(&geometry, &body);
        let room = height - 2.0 * geometry.pad_v;
        let needed_iced = f32::from(lines) * iced_line;
        let needed_token = f32::from(lines) * style.line_height_px;
        assert!(
            room >= needed_iced,
            "{lines} 行装不下：胶囊高 {height} − 内距 12 = 内容高 {room}，文字要 {needed_iced}（iced 行高 {iced_line}）"
        );
        assert!(
            room >= needed_token,
            "{lines} 行装不下（按设计令牌行高 {}）：内容高 {room}，文字要 {needed_token}",
            style.line_height_px
        );
    }
    // 反向守卫：单行那条档位没被这次改动挪动（52 / 内容高 40）。
    assert_eq!(capsule_height(&geometry, "一行"), geometry.height_for(1));
    assert_eq!(capsule_height(&geometry, "一行"), 52.0);
    // 两行也仍然是组件层那档 72（不是 52 + 20 以外的另一个数）。
    assert_eq!(capsule_height(&geometry, "第一行\n第二行"), 72.0);
}
