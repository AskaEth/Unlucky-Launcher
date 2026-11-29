//! **每个构造点都要有自己的取样控件**（M538 r1：从「按文件问存在性」收到「按发生点问」）。
//!
//! ## 为什么要再收一次
//!
//! M537 按**组**问、M538 第一版按**文件**问，两版同一个洞：在**已接线文件里再加一处不套包装的
//! 站点**，文件里明明还有别的包装 ⇒ 判绿（顺手把 `sites::SITES` 的 `buttons` 加一、`samplers`
//! 保持实际值，四条核对全绿）。r1 复审 P2-1 点的就是它，而那正是 A8 两轮反复踩的「接了一半」。
//!
//! 现在问**每一处构造点**：文件里有几个裸 `button(`，就得有几个 `interaction::tracked(`。
//! 两个数都是**源码里数出来的**，不查任何登记表——登记表改得再准也躲不过这一条。
//!
//! ## 为什么是「按构造点计数」而不是「按函数体」
//!
//! 看起来更严的写法是「每一处 `layer_color(` / `selected_fill(` 所在的**函数体**里也得有
//! `interaction::tracked(`」。在本仓**行不通**：样式闭包与包装控件**不在同一个函数**里，两者靠
//! 数据流相连而不是靠调用相连——
//!
//! | 站点 | 读入口的函数 | 包装在 | 两者怎么连上的 |
//! |---|---|---|---|
//! | `app/adopt/pick.rs` | `row_fill`（:190） | `with_sampler`（:178） | `candidate_row` 把 `with_sampler(..)` 套在同一个元素上 |
//! | `components/buttons/assemble.rs` | `transparent_state_color`（:262） | `assemble`（:139） | 样式闭包交给 `assemble` 建的按钮 |
//!
//! 「沿调用链向上 N 层」也救不了：`row_fill` ← `candidate_row` ← `candidate_list` 三级里一个包装都
//! 没有（包装在 `with_sampler` 的**返回值**上）。真正的判据是「这个元素有没有被包」——那是数据流；
//! 能机械判的最近似口径就是计数：**一枚包装只能采一个命中区**，所以「构造点个数 = 包装个数」。
//!
//! ## 两张豁免表（都能被审计）
//!
//! - [`WITHOUT_STATE_LAYER`]：**真的没有状态层**的构造点。每栏钉住**确切的构造点数**——免的是
//!   那几处，不是那整个文件：往这些文件里新加一处构造点照样红。
//! - [`SPLIT`]：读了时间轴入口、但包装在**另一个文件**里的样式助手（六处：M537 拆文件拆出来的
//!   两处 + M539 的三件选择控件与滑块）。每栏都断言目标文件里真有包装，且都带一句理由。
//!   **同一个读者可以有多行**（`selection/paint/mod.rs` 被三件控件共用），核对**逐行**做
//!   ——旧写法 `find` 只看第一行，见 [`every_timeline_reader_has_a_sampler_in_its_file`]。
//!
//! ## 抓不住什么（据实写）
//!
//! - **不是 `button(` 构造点的自绘控件**（slider / switch 那类自绘件）：计数看不见它，只能靠
//!   [`every_timeline_reader_has_a_sampler_in_its_file`]——而它在已接线文件里同样会绿。这正是本
//!   判据的边界：它按**构造点**问，不按「元素树」问；
//! - **在同一文件里顺手多包一处无关控件**（构造点 2、包装 2）能骗过计数：那已经是在往源码里写
//!   没有意义的一行，比改登记表显眼得多；
//! - **一枚包装套住两个控件**：会红，而这是**故意的**——一枚包装只采一个命中区，两个构造点共用
//!   一个包装时，第二个的 hover 永远点不亮；
//! - **经过 trait 对象 / 函数指针 / 泛型回调的间接包装**：`tracked(` 不出现在源码里就看不见；
//! - `tracked` 的第二个实参（`enabled`）传得对不对、真 `draw` 里压没压栈、像素与观感
//!   （前两条由各站点的三判据用例守，后者要出图）。

use super::scan::{bare_button_calls, code_lines, count_calls, product_sources};

/// 一处**真的没有状态层**的构造点：文件 + 那一栏**确切的**构造点数 + 理由。
struct Silent {
    file: &'static str,
    buttons: usize,
    why: &'static str,
}

/// 没有状态层可动的构造点（M537 的栏 4）。计数**逐个钉住**：免的是这几处，不是这些文件。
const WITHOUT_STATE_LAYER: &[Silent] = &[
    Silent {
        file: "components/gallery/probe/bases.rs",
        buttons: 3,
        why: "探针里的**本地闭包** `button(base)`（取禁用容器色），不是 `iced` 的构造点",
    },
    Silent {
        file: "components/selection/shell.rs",
        buttons: 1,
        why: "透明交互外壳：状态经 `StateSource` 交给内部自绘容器，外壳自己不画底",
    },
    Silent {
        file: "pages/appearance/section/accent.rs",
        buttons: 1,
        why:
            "预设色块的描边换色**现在也有时间轴**（M540：描边读 `layer::current()`，包装是同文件的 \
              `interaction::tracked`；改前那一跳是实色瞬变）。它留在本栏是因为本栏问的是\
              「有没有**状态层底色**」——色块确实没有那一层（换的只是描边颜色）；它的 1 处构造点 / \
              1 枚包装由 `sites::SITES` 那一栏逐个钉着，不是「例外没接」",
    },
];

/// 读时间轴入口、但包装在**另一个文件**里的样式助手：`(读者, 包它的文件, 为什么分居两文件)`。
///
/// **同一个读者可以有多行**（M539 起：`selection/paint/mod.rs` 被三件选择控件共用）。
/// 核对是**逐行**做的——见 [`every_timeline_reader_has_a_sampler_in_its_file`] 的「为什么是
/// `filter` 不是 `find`」。
const SPLIT: &[(&str, &str, &str)] = &[
    (
        "components/navigation/tabs/style.rs",
        "components/navigation/tabs.rs",
        "M537 把 tab 的样式抽到 `tabs/style.rs`，控件留在 `tabs.rs`",
    ),
    (
        "components/selection/paint/chip.rs",
        "components/selection/chip.rs",
        "chip 的角色映射在 `paint/chip.rs`（M206 的同族拆分），控件在 `chip.rs`",
    ),
    // ---- M539：同一个读者、三处包装（下面那条核对**逐行**验，不是只看第一行）----
    (
        "components/selection/paint/mod.rs",
        "components/selection/checkbox.rs",
        "M539：`paint::state_layer` 是三件选择控件**共用**的状态层入口（`layer_color` 这边读画栈），\
         包装在各自的控件文件里——这是第一处",
    ),
    (
        "components/selection/paint/mod.rs",
        "components/selection/radio.rs",
        "M539：同上，第二处（`paint::state_layer` 的 radio 调用方）",
    ),
    (
        "components/selection/paint/mod.rs",
        "components/selection/switch.rs",
        "M539：同上，第三处（switch 走 `paint::switch_layer` → `paint::layer_over`，同一个读者）",
    ),
    (
        "components/inputs/slider/paint.rs",
        "components/inputs/slider.rs",
        "M539：滑块的 handle 颜色在 `paint::colors`（读 `layer_color`），包装在 `slider()` 里",
    ),
];

/// 时间轴入口自己的实现（函数体里**必须**调那个符号，没有可包的控件）。
const ENTRY: &[&str] = &[
    "components/interaction/mod.rs",
    "components/interaction/selected.rs",
];

/// 读时间轴入口的产品源文件：**三种**读法都算。
///
/// 前两个是 A8 家族的入口（状态层的 `layer_color` / 选中项的 `selected_fill`）；第三个是 M540 加的
/// **角色换色 / 几何插值**入口——`selection/paint` 的 `role_ink`、`inputs/slider/paint` 的
/// `sampled_width` / `state_of`、`appearance/section/accent` 的 `ring_color` 都直接读
/// `layer::current()`。它必须一起数：否则新开的样式助手绕过这两个名字去读时间轴，这条核对看不见
/// ——那正是本文件开头「抓不住什么」里点名的那类洞。
fn timeline_reads(product: &str) -> usize {
    count_calls(product, "layer_color(")
        + count_calls(product, "selected_fill(")
        + count_calls(product, "layer::current(")
}

/// 读者文件的下限（扫描坏了要能看出来，别在空集合上假绿）。
const MIN_READERS: usize = 20;

/// **每个构造点都配自己的取样控件**——按发生点问，`SITES` 改了也躲不过。
///
/// 变异证明（M538 r1 报告里贴了红句）：在**已接线文件**里加第二处不套包装的站点，同时把
/// `sites::SITES` 那一栏改成 `buttons: 2, samplers: 1` ⇒ `sites` / 读者核对全绿，**这一条红**
/// （源码里 2 个构造点、1 个包装）。
///
/// 抓不住：见模块文档「抓不住什么」。
#[test]
fn every_construct_point_carries_its_own_sampler() {
    let files = product_sources();
    let mut offenders = Vec::new();
    let mut seen_silent: Vec<&str> = Vec::new();

    for (file, product) in &files {
        let buttons: usize = code_lines(product)
            .map(|(_, line)| bare_button_calls(line))
            .sum();
        if buttons == 0 {
            continue;
        }
        if let Some(silent) = WITHOUT_STATE_LAYER
            .iter()
            .find(|silent| silent.file == file)
        {
            seen_silent.push(file.as_str());
            if silent.buttons != buttons {
                offenders.push(format!(
                    "{file}：这一栏钉着 {} 处构造点、0 个包装（{}），源码里现在是 {buttons} 处 —— \
                     新加的那一处要自己说清为什么没有状态层，别搭别人的豁免",
                    silent.buttons, silent.why
                ));
            }
            continue;
        }
        let samplers = count_calls(product, "interaction::tracked(");
        if samplers < buttons {
            offenders.push(format!(
                "{file}：{buttons} 个裸 `button(` 构造点，只有 {samplers} 个 `interaction::tracked(` —— \
                 新加的那一处没接线（入口读的是画栈，没人压栈 ⇒ 它的 hover 恒为硬切）。\
                 这条判据不看 `sites::SITES`：登记表改得再准也躲不过源码里的真实计数。\
                 若这一处本来就没有状态层，把它写进 `WITHOUT_STATE_LAYER` 并钉住个数 + 理由"
            ));
        }
    }

    for silent in WITHOUT_STATE_LAYER {
        if !seen_silent.contains(&silent.file) {
            offenders.push(format!(
                "`WITHOUT_STATE_LAYER` 里的 `{}` 已经找不到裸 `button(` 构造点了 —— 这一栏该删（{}）",
                silent.file, silent.why
            ));
        }
    }

    assert!(
        offenders.is_empty(),
        "每个构造点都要有自己的取样控件（源码计数，不查登记表）：\n{}",
        offenders.join("\n")
    );
}

/// **读了时间轴入口的文件，必须有人包**（同文件 / `SPLIT` 点名的文件 / 入口本身）。
///
/// 这一条管「新文件」：新开一份样式助手读入口却不接线，在还没长出构造点的阶段就该红
/// （构造点计数那条要等站点落地才看得见）。两条一起才叫「按发生点 + 按文件」双保险。
///
/// 变异证明：摘掉 `selection/chip.rs` 的 `tracked` ⇒ 这一条红（`SPLIT` 点名的文件里没有包装了）；
/// 新建一个只读 `layer_color`（或 M540 起的 `layer::current(`）的文件 ⇒ 这一条红
/// （没登记 = 没接线，不靠人记得更新任何表）。
///
/// ## 为什么是 `filter` 不是 `find`（M539）
///
/// 同一个读者可以有多行 `SPLIT`：M539 的 `components/selection/paint/mod.rs`（`state_layer` 这个
/// 共用入口）就同时被 checkbox / radio / switch 三件控件包。旧写法 `find` 只取第一行，于是
/// 「摘掉第二、三行的包装」这条判据看不见——
///
/// ```text
/// find  ：摘掉 radio.rs 的 tracked（checkbox.rs 的还在） ⇒ 绿（假绿：radio 的 hover 成了硬切）
/// filter：同一手变异                                     ⇒ 红（"`SPLIT` 说 `components/selection/radio.rs`
///                                                           包着它…可那个文件里一个取样控件都没有"）
/// ```
///
/// 这不是「更严的写法」而是把表**读全**：`SPLIT` 一栏说的就是「这个文件包着它」，少读一行等于
/// 少验一条登记。M539 的报告里贴了上面那次变异的两句输出。
#[test]
fn every_timeline_reader_has_a_sampler_in_its_file() {
    let files = product_sources();
    let mut offenders = Vec::new();
    let mut readers: Vec<String> = Vec::new();

    for (file, product) in &files {
        let reads = timeline_reads(product);
        if reads == 0 {
            continue;
        }
        readers.push(file.clone());

        if ENTRY.contains(&file.as_str()) {
            continue;
        }
        // 同文件接线是最常见的形态：控件与样式闭包在同一文件。
        if count_calls(product, "interaction::tracked(") > 0 {
            continue;
        }
        // 同一个读者可以有多处包装：M539 的 `selection/paint/mod.rs` 被 checkbox / radio / switch
        // 三件控件共用，`slider/paint.rs` 由 `slider()` 包。所以这里必须**逐行**验——
        // 用 `find` 时只看第一行，第二、三行摘掉包装照样绿（M538 那张表的既有弱点）。
        let rows: Vec<&(&str, &str, &str)> = SPLIT
            .iter()
            .filter(|(reader, _, _)| reader == file)
            .collect();
        if rows.is_empty() {
            offenders.push(format!(
                "{file}：读时间轴入口（{reads} 处），但文件里没有 `interaction::tracked(`，\
                 也不在 `SPLIT` 里 —— 新站点忘了接线：入口读的是画栈，没人压栈 ⇒ `p` 恒为 0\
                 （用户看到的就是硬切）"
            ));
            continue;
        }
        for (_, sampler, why) in rows {
            let Some((_, sampled)) = files.iter().find(|(path, _)| path == sampler) else {
                offenders.push(format!(
                    "{file}：`SPLIT` 指向的 `{sampler}` 不存在（{why}）—— 站点搬家了就把这一栏一起改"
                ));
                continue;
            };
            if count_calls(sampled, "interaction::tracked(") == 0 {
                offenders.push(format!(
                    "{file}：`SPLIT` 说 `{sampler}` 包着它（{why}），可那个文件里一个取样控件都没有 —— \
                     包装被摘掉了"
                ));
            }
        }
    }

    assert!(
        readers.len() >= MIN_READERS,
        "只扫到 {} 个读入口的文件（预期 ≥ {MIN_READERS}）：扫描逻辑坏了，这条核对等于没跑",
        readers.len()
    );

    // 反方向：登记了却不再读入口 = 过期条目。
    for (reader, sampler, _) in SPLIT {
        if !readers.iter().any(|found| found == reader) {
            offenders.push(format!(
                "`SPLIT` 里的 `{reader}` 已经不再读时间轴入口 —— 这一栏该删（包它的是 `{sampler}`）"
            ));
        }
    }
    for path in ENTRY {
        if !readers.iter().any(|found| found == path) {
            offenders.push(format!(
                "`ENTRY` 里的 `{path}` 已经不再读时间轴入口 —— 这一栏该删"
            ));
        }
    }

    assert!(
        offenders.is_empty(),
        "A8 时间轴入口的取样覆盖（{} 个读者文件）：\n{}",
        readers.len(),
        offenders.join("\n")
    );
}
