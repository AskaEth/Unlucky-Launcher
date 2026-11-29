//! A8 取样覆盖的**测试基建**（M537 建，M538 扩成按文件问）：一枚 crate 内共享的取样架 +
//! 四条机械核对。
//!
//! ## 为什么住在 `navigation/`
//!
//! 只因为 M537 的 scope 落在 `components/navigation/**`：这个模块服务的是**全仓**（外观页 /
//! 菜单 / 列表行 / 弹窗路径行 / 反馈动作件 / 页头动作），跟导航家族没有语义关系。塔台要是觉得
//! 位置扎眼，搬家只需改 `navigation/mod.rs` 的一行 `mod` 与各测试文件里的 `use`。
//!
//! ## 取样架是第三份（前两份的地址在此）
//!
//! | 第几份 | 在哪 | 谁用 |
//! |---|---|---|
//! | 一 | `pages/settings/interaction.rs::probe` | M536 的设置页四处 + 弹窗卡片的判据 |
//! | 二 | `app/dialog/view/motion_tests.rs` | 同上，弹窗那边**抄一份**（跨不进 `settings` 的私有 `interaction`） |
//! | 三（本模块） | `components/navigation/hover_coverage/` | M537 的八处 + 之后的站点 |
//!
//! 前两份都是**模块私有边界**逼出来的（`mod interaction;` 在 `settings` 里是私有的，`probe` 跟着
//! 私有）。第三份没再抄第四遍：M537 一次要接 8 个站点，坐下再复制 8 份就是一百多行同样的样板。
//! 本模块声明成 `#[cfg(test)] pub(crate) mod`（见 `navigation/mod.rs`），所以任何模块的单测都能用
//! 同一套；`during` 与 `wrapped` 的实现**与第一份同形**，理由见那边的文档。
//!
//! ## `during`：半条运行期链
//!
//! 运行期那条链有两半：`components/interaction/hover.rs` 的包装控件在 `update` 里
//! `Layer::retarget(state, motion::scale())`、在 `draw` 里 `layer::with_current(..)` 把这一帧的层
//! 压栈；站点的样式闭包再经 `layer_color` / `selected_fill` 读栈。单测造不出 `iced::Renderer`
//! （`Widget::draw` 要它），所以本模块搭的是**后一半**：同一个 `Layer`、同一个 `retarget`、同一个
//! `with_current` —— 站点求值出来的就是它真画时那一份，不是另写一份颜色算术。
//!
//! ## 四条机械核对（这条 mission 的真验收）
//!
//! | 核对 | 问的是什么 | 红了说明 |
//! |---|---|---|
//! | `tests::readers::every_construct_point_carries_its_own_sampler` | **每一处**裸 `button(` 构造点都配了自己的 `interaction::tracked(`（文件内计数，**不查登记表**） | 在已接线文件里新加一处没包的站点（r1 P2-1 的洞）；或一枚包装套住了两个控件 |
//! | `tests::readers::every_timeline_reader_has_a_sampler_in_its_file` | 读了时间轴入口（`layer_color` / `selected_fill`）的产品源文件，同文件有包装、或在 `SPLIT` 里点名了谁包它、或它本身就是入口 | 新开的样式助手读入口却不接线（站点还没落地时就该红） |
//! | `tests::sites::every_bare_button_site_carries_its_sampler` | 全仓每个裸 `button(` 构造点都**登记**在四栏表里，且那一栏的取样控件**个数对得上**（这栏是**账本**，不是判据） | 登记表与源码脱节：站点搬家 / 删掉 / 计数没跟着改 |
//! | `tests::scan::the_scanner_counts_only_bare_button_constructions` | 扫描器自己（前缀判定 / 注释行 / 测试模块跳过 / 真源码树读得到） | 核对本身假红或假绿 |
//!
//! ### 为什么判据是「按构造点计数」而不是「按函数体」
//!
//! r1 复审建议过「每一处读入口所在的**函数体**里也得有 `tracked(`」。本仓行不通：样式闭包与包装
//! 控件**不在同一个函数**里，靠数据流相连（`app/adopt/pick.rs` 的 `row_fill` 与 `with_sampler`、
//! `components/buttons/assemble.rs` 的 `transparent_state_color` 与 `assemble`），按函数体判会
//! **假红两处合法站点**，「向上 N 层」也救不了（那三级里一个包装都没有）。所以判据落在**发生点**上：
//! 一枚包装只能采一个命中区 ⇒ 构造点数必须 ≤ 包装数。两个数都是源码里数的，`SITES` 改得再准也躲不过。
//!
//! 两条主核对都是**源码扫描**（`CARGO_MANIFEST_DIR` + `read_dir` 走 `src/`，与 `components/gate.rs`
//! / `pages/tests/scan.rs` 同一套手法）：`hover::State` 是私有类型、单测 `downcast` 不到，而「包装
//! 还在不在」恰恰是最容易被下一次重构悄悄摘掉的一环。
//!
//! ### 为什么「登记表」比白名单强
//!
//! M536 那条 `every_bare_button_site_carries_exactly_one_sampler` 只认**白名单里的 5 个文件**，
//! 白名单之外新写的裸 `button` 它看不见（复审 r1 正是据此推翻「全仓只剩 5 处」）。这里反过来：
//! **每个**带 `button(` 构造点的源文件都必须出现在 `sites::SITES` 里，清单与实际集合**相等**
//! ——新文件不登记就红，登记了却少一处包装也红。M538 又把读者的那一半从「按组」收到「按文件」：
//! 任何读了 `layer_color` / `selected_fill` 的文件都要么自己包、要么在 `SPLIT` 里点名谁包它。
//!
//! ## 抓不住什么（写清楚，免得下一个人以为它保证得比实际多）
//!
//! - **读了时间轴入口、却不是 `button(` 构造点的自绘控件**（slider / switch 那类）：构造点计数
//!   看不见它；读者核对按**文件**问，在已接线文件里新加这样一个站点仍会绿。这是「按发生点问」
//!   的边界——发生点只认 `button(`。
//! - **在同一文件里顺手多包一处无关控件**（构造点 2、包装 2）能骗过计数：那已经是在往源码里写
//!   没有意义的一行，比改登记表显眼得多。
//! - **`tracked` 的第二个实参（`enabled`）传得对不对**：那是包装控件自己的事。
//! - **真 `draw` 里压没压栈**、以及像素与观感：前者由 `components/interaction/hover.rs` 的实现 +
//!   各站点的接线断言守，后者要出图。

use iced::Element;
use unlucky_design::motion::MotionScale;

use crate::app::components::interaction;
use crate::app::components::interaction::layer;
use crate::app::components::motion;

/// 三条核对住在 `tests/` 子目录（理由见那个文件的文档：扫描要跳过测试模块）。
mod tests;

/// 一步 = 16ms（约一帧）。**故意不叫 `FRAME_MS`**：`pages/**` 有一条源码守卫
/// （`app/subscription.rs` 的 `pages_cannot_reach_for_a_duration`）不许页面层出现那个符号。
pub(crate) const STEP_MS: f64 = 16.0;

/// 把站点自己的颜色入口放进一条**与运行期同形**的过渡里求值，返回 `(这一拍要不要帧, 结果)`。
///
/// `frames` 就是 `motion::needs_frames()`（判据③问的那个函数）。`advance_ms` 是「起跑后过多久」：
/// 50ms 的腿（`layer::ENTER`）推进一帧（16ms）落在中途，推到 `>= 50` 就到位。起手 / 收尾各一次
/// `motion::reset()`：时间轴是**线程局部**的，同线程并行的用例不许互相借时间。
pub(crate) fn during<R>(
    to: interaction::Interaction,
    scale: MotionScale,
    advance_ms: f64,
    sample: impl FnOnce() -> R,
) -> (bool, R) {
    motion::reset();
    let mut state = layer::Layer::new();
    state.retarget(to, scale);
    layer::advance_by(advance_ms);
    let frames = motion::needs_frames();
    let value = layer::with_current(state, sample);
    motion::reset();
    (frames, value)
}

/// 一段元素是不是**正好被取样控件包着**：`Tree::tag` 与一枚已知的 `interaction::tracked(..)`
/// 相同（`Tag` 就是一个 `TypeId`，比较即「根控件的状态类型一样」）。
///
/// ⚠️ **别用子节点数当判据**：`iced` 的 `button` 自己也带 1 个子节点（它的内容），摘掉包装数量
/// 不变——M536 的第一版判据就是这么假绿的。
pub(crate) fn wrapped<M: 'static>(element: &Element<'_, M>) -> bool {
    use iced::advanced::widget::Tree;

    let sampler: Element<'_, M> =
        interaction::tracked(iced::widget::container(iced::widget::text("")), true);
    Tree::new(element.as_widget()).tag == Tree::new(sampler.as_widget()).tag
}

/// 一段元素的**子树里**有几处取样控件（根 + 全部后代）。
///
/// [`wrapped`] 只看根：有的站点把包装套在按钮上、外面再包一层 `container`（菜单行就是这么写的
/// ——外层那 4dp 内缩不该算进 hover 命中区，所以包装必须在内层）。这类站点断言本函数返回 1：
/// 既证明包装在，也证明**没有多包一层**。
pub(crate) fn sampler_count<M: 'static>(element: &Element<'_, M>) -> usize {
    use iced::advanced::widget::Tree;

    let sampler: Element<'_, M> =
        interaction::tracked(iced::widget::container(iced::widget::text("")), true);
    let tag = Tree::new(sampler.as_widget()).tag;
    count_tags(&Tree::new(element.as_widget()), tag)
}

fn count_tags(
    tree: &iced::advanced::widget::Tree,
    tag: iced::advanced::widget::tree::Tag,
) -> usize {
    usize::from(tree.tag == tag)
        + tree
            .children
            .iter()
            .map(|child| count_tags(child, tag))
            .sum::<usize>()
}
