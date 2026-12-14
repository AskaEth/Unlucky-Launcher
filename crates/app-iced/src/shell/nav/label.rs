//! 左轨标签的**淡出**（M534）：显隐不再是布尔门，按折叠进度逐帧预合成字色。
//!
//! ## 缺口（M532 MOTIONAUDIT §4 的 A2 后半句）
//!
//! M300 起轨宽按 `medium1` / `short4` 在 88 ⇄ 64 之间插值（帧泵那条轨道见
//! `motion/pump/rail.rs` 的 `observe_nav`），但标签的显隐一直是一个布尔门：`!compact && !collapsed`
//! （旧 `shell/nav.rs` 的 `ItemView::labels_visible`，两个消费点 = 标签与 tooltip 两支）。于是那
//! 200ms 里**宽度在动、文字却在第一帧整块消失**（展开则相反：宽度还在涨，文字第一帧整块弹出）。
//!
//! 本模块把「标签这一帧画成什么样」收成**一个**入口（[`frame`]）：主序列项（`shell/nav.rs` 的
//! `rail_item`）与轨底头像位（`shell/nav/account.rs` 的 `account_item`）都读它，于是判据不会各写
//! 一次而漂——M300 那条「折叠态没有标签、折叠态的图标有可读名」的同一条纪律。
//!
//! | 量 | 取值 | 端点 |
//! |---|---|---|
//! | 可见度 | [`visibility`]：折叠进度的线性映射（曲线已在帧泵那一侧采过样） | 展开 **逐位** 1.0 / 折叠 **逐位** 0.0 |
//! | 字色 | [`frame`]：静息角色色与轨底色按可见度**预合成** | 展开逐位等于 `Ui::color(role)`（静息帧与 M300 出图一字不差）；折叠逐位等于轨底色 |
//! | 画不画 | `shown = 可见度 > 0` | 折叠端点**不进控件树**（与 M300 的折叠态逐字节相同，可读名由 tooltip 给） |
//!
//! ## 为什么是淡出，而不是把右栗的裁切件搬过来
//!
//! 右栗（`pages/agent/panel.rs` 的 `panel`）用的是横向裁切容器：内容按**目标宽**排版、按**动画宽**
//! 裁切。那个件的锚点是**右端对齐**（它是照「右栗贴窗口右缘、折叠时右边不动」写的），套在**居中**
//! 的左轨标签上两头都不对。算术：设 item 列宽 `W`（= 这一帧轨宽）、裁切框宽 `v`、内容排版宽
//! `C = 88`（展开档列宽），内容被放在 `v − C`、列又把裁切框居中在 `(W − v)/2`，于是标签中心 =
//! `(W + v − 88)/2 + 44`：
//!
//! - 要「静息逐字节相同」⇒ `v = C = 88` 且 `W = 88`（此时恒等，没有裁切）；
//! - 要「`v` 随进度缩小、标签仍居中」⇒ 需要 `v = 88` 恒成立，自相矛盾。
//!
//! 实际效果是半程那帧文字左偏 28px、左侧被切——那不是 A2 要的「内容淡出」，也不是 M534 要的
//! 「标签随进度**淡**出」。
//!
//! ## 为什么预合成，而不是给渲染器半透明
//!
//! D27（CPU 档零半透明）的正统出口就是预合成：两个实色按进度混出来的产物**恒不透明**（口径与
//! `motion/fade.rs` 的模块文档同一份）。于是标签这一层既不新增绘制层、也不改几何——**不重排、
//! 不改命中区**，静息帧与 M300 逐像素相同，比裁切还少一条「命中测试用排版矩形」的已知局限。
//!
//! ## 目标色 = 标签底下**真正画的东西**（三种载体逐个核过）
//!
//! 淡出的目标色必须就是标签背后那一帧的像素，否则收拢时字不消失、会留一层浅影。三档下都对得上
//! 同一块实色：
//!
//! | 载体 | 标签背后画的是什么 | 为什么等于 `Ui::layer(Canvas)` |
//! |---|---|---|
//! | 纯色底（出厂） | 轨容器自己铺的那块 `Canvas`（`shell/nav.rs` 的 `filled(ui.layer(..))`） | 同一个表达式，逐位同色 |
//! | 玻璃（`GlassSpec` 生效） | 仍是那块 `Canvas`：玻璃的 rim / tint 只给 **Card / Overlay** 两层的面板边（`components/rim.rs` 的 `panel_border` 只有对话框边框与下拉菜单两处调用点） | 导航轨不走玻璃那一路，`layer(Canvas)` 一位没变 |
//! | 自定义背景图 | 仍是那块 `Canvas`：背景层是 `stack!` 的**最底层**（`shell/mod.rs` 的 `window_frame`），而面板 α 只乘给允许半透明的层 | `MaterialLayer::allows_translucency` 写死 `Canvas => false`（`design/elevation.rs`），`Ui::layer` 因此**不乘** `panel_alpha`；「α=0.55 时 Canvas 仍是 1.0」另有用例钉着（`app/tests/appearance.rs` 的 `the_canvas_layer_stays_opaque_while_panels_take_the_alpha`） |
//!
//! 结论：三档下标签的底都是同一块**不透明**的 `Canvas`，预合成的两个端点因此精确——展开端是原
//! 取色，折叠端是轨底色（字真的消失，不是「差不多看不见」）。
//!
//! ## `compact` 与折叠的优先级
//!
//! `compact`（窗口太矮，M114）是**布局约束**：它一成立，标签就必须当帧收掉，不许走动画——否则
//! 窗口一缩高，轨里会留一段「正在淡出的文字」。所以 [`frame`] 里 `compact` 的判据在进度**之前**：
//! 两者同时为真时它赢，且它把可见度直接钉成 `0.0`（不是「动画的一帧」）。折叠动效此时只改**宽**
//! （宽度轨不读 `compact`，与 M300 一致）。

use iced::Color;

use unlucky_design::color::Role;
use unlucky_design::elevation::MaterialLayer;

use crate::app::components::motion;
use crate::theme::Ui;

/// 标签这一帧画成什么样（[`frame`] 的产物）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    /// 要不要把标签放进控件树。**端点严格**：折叠到位后是 `false`（可读名改由 tooltip 给）。
    pub(super) shown: bool,
    /// 可见度（1 = 满，0 = 收）。M534 的判据①②量的就是这一列数。
    pub(super) visibility: f32,
    /// 字色：已按可见度预合成到轨底色上（`shown == true` 时才有意义）。
    pub(super) color: Color,
}

/// 标签这一帧的样子。`compact` 优先级最高（见模块文档最后一节）。
pub(super) fn frame(ui: &Ui, compact: bool, progress: f32, role: Role) -> Frame {
    // `compact` 是布局约束：它赢，且把可见度**钉**成 0（不是「动画的一帧」）。
    let visible = if compact { 0.0 } else { visibility(progress) };
    Frame {
        shown: visible > 0.0,
        visibility: visible,
        color: color(ui, role, visible),
    }
}

/// 可见度：折叠进度的**线性**映射。
///
/// 为什么不再套一条曲线：曲线已经在帧泵那一侧按 `Emphasized*` 采过样（宽度与标签读的是**同一个**
/// 进度），这里再套一条就是两次缓动——与 `nav_width` 的同一条理由。两端逐位落在 0.0 / 1.0 上
/// （`clamp` 在端点不引入误差，越界的进度也不会把标签画到「负可见度」）。
pub(super) fn visibility(progress: f32) -> f32 {
    progress.clamp(0.0, 1.0)
}

/// 字色 = 静息角色色与轨底色的预合成。
///
/// `visibility = 1` 时**逐位**等于 `Ui::color(role)`（`mix` 的 `t = 0` 分支直接返回入参色，不经过
/// 任何算术）；`visibility = 0` 时逐位等于 `Ui::layer(Canvas)`。于是静息帧与 M300 的出图一字不差。
fn color(ui: &Ui, role: Role, visibility: f32) -> Color {
    let scheme = ui.scheme();
    motion::mix(
        scheme.get(role),
        scheme.get(MaterialLayer::Canvas.surface_role()),
        1.0 - visibility,
    )
}

#[cfg(test)]
mod tests {
    use unlucky_design::color::SchemeFlavor;
    use unlucky_design::motion::MotionScale;
    use unlucky_design::typography::Platform;

    use crate::app::components::motion::{self, FRAME_MS};
    use crate::theme::Families;

    use super::super::RailAccount;
    use super::*;

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    fn ui() -> Ui {
        Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
    }

    /// 产品路径的那两跳（`App::rail_account` → `nav::rail` 造 `ItemView`）：标签这一帧的样子只由
    /// 「同一个 `RailAccount`」决定，于是用例量到的数就是产品画的数。
    fn frame_at(ui: &Ui, collapsed: bool, progress: f32) -> Frame {
        let account = RailAccount::signed_in("S", "Steve").nav(collapsed, motion::nav(!collapsed));
        assert_eq!(
            account.nav_progress(),
            progress,
            "前提：泵给出的进度就是这一帧的进度（否则量的不是产品那条链）"
        );
        frame(
            ui,
            account.compact,
            account.nav_progress(),
            Role::OnSurfaceVariant,
        )
    }

    /// 连拍一次**真折叠**（`motion` 的左轨宽度轨），每帧按产品路径取一次 [`Frame`]。
    fn collapse_frames() -> (Ui, Vec<Frame>) {
        motion::reset();
        motion::configure_for_test(MotionScale::STANDARD, None);
        motion::snap_nav(true);
        assert!(motion::observe_nav(false), "折叠必须起跑一条宽度轨");

        let ui = ui();
        let mut out = vec![frame_at(&ui, true, motion::nav(false))];
        let mut guard = 0;
        while motion::needs_frames() {
            motion::advance_by(FRAME_MS);
            out.push(frame_at(&ui, true, motion::nav(false)));
            guard += 1;
            assert!(guard < 200, "左轨宽度轨没跑完");
        }
        (ui, out)
    }

    /// **判据①（M534）**：折叠一拍内标签**逐帧淡出**——可见度单调不增、**首个中间帧 ≠ 0**、字色
    /// 也在走（既不是静息色也不是轨底色）。
    ///
    /// 量纲说明（塔台 2026-11-24 批准替换）：任务书原文是「label **裁切宽**」，落地载体是预合成字色
    /// （理由见模块文档：裁切件是右端对齐的，套在居中标签上会左拖 + 改静息像素），所以这里量的
    /// 是**可见度** = `1 − 混色比例`，与「裁切宽」同一条口径（0 = 一点不剩，1 = 满）。
    ///
    /// 抓得住：①消费点退回布尔门（`progress > 0.0` 才画 / `collapsed` 才收）⇒ 首个中间帧的可见度
    /// 不是 0 就是 1，中间帧集合空掉；②把淡出改成「两帧跳完」⇒ 中间帧数量断言红；③字色不跟进度
    /// 走（只改显隐）⇒ 中间帧字色等于静息色，字色扫描断言红；④把曲线再套一条 ⇒ 单调性/端点断言红。
    /// 抓不住：真画出来的像素（本 mission 没出图，见报告的「没验的部分」）。
    #[test]
    fn the_label_fades_out_frame_by_frame_instead_of_flipping_a_bool() {
        let (ui, frames) = collapse_frames();
        let vis: Vec<f32> = frames.iter().map(|frame| frame.visibility).collect();

        // 起跑那一帧标签仍是满的：点下去的第一帧不该有任何变化（那不是布尔门翻面的地方）。
        assert_eq!(
            frames.first().map(|frame| frame.visibility),
            Some(1.0),
            "起跑那一帧必须是满可见：{vis:?}"
        );
        assert_eq!(frames.last().map(|frame| frame.visibility), Some(0.0));
        assert!(!frames.last().expect("有帧").shown, "折叠端点不许画标签");

        for pair in vis.windows(2) {
            assert!(pair[1] <= pair[0], "折叠必须单调不增：{pair:?}");
        }

        // 中间帧（严格在 0 与 1 之间）必须成段存在：这是「不是布尔门」的正题。
        let middle: Vec<f32> = vis
            .iter()
            .copied()
            .filter(|value| *value > 0.0 && *value < 1.0)
            .collect();
        assert!(
            middle.len() >= 5,
            "淡出必须有成段的中间帧（实测 {} 帧：{vis:?}）",
            middle.len()
        );
        assert!(
            middle[0] > 0.0,
            "首个中间帧的可见度必须 ≠ 0（布尔门会在这里就是 0）：{middle:?}"
        );
        // 首个中间帧还得是「刚开始淡」而不是「已经淡没了」：< 半程说明帧序从满往空走。
        assert!(
            middle[0] > 0.5,
            "首个中间帧必须还看得出字（> 0.5）：{middle:?}"
        );

        // 字色也必须逐帧在走：静息色 / 轨底色 / 两者之间三种状态都出现过。
        let rest = ui.color(Role::OnSurfaceVariant);
        let canvas = ui.layer(MaterialLayer::Canvas);
        let first_middle = frames
            .iter()
            .find(|frame| frame.visibility > 0.0 && frame.visibility < 1.0)
            .expect("有中间帧");
        assert_ne!(
            first_middle.color, rest,
            "首个中间帧的字色必须已经离开静息色"
        );
        assert_ne!(
            first_middle.color, canvas,
            "首个中间帧的字色不许已经等于轨底色"
        );
    }

    /// **判据②（M534）**：端点精确——展开逐位是原取色、折叠逐位是轨底色且**不进控件树**；
    /// 越界的进度不许把可见度画到两端之外。
    ///
    /// 抓得住：①端点用 `≈`（`mix` 写成浮点混合）⇒ 逐位断言红；②折叠端点仍然画标签（只是全透明）
    /// ⇒ `shown` 断言红，且 M300 的「折叠态文字不进控件树」用例也会红。
    #[test]
    fn both_endpoints_are_bit_exact() {
        let ui = ui();
        let role = Role::Secondary;
        let canvas = ui.layer(MaterialLayer::Canvas);

        let open = frame(&ui, false, 1.0, role);
        assert!(open.shown);
        assert_eq!(open.visibility, 1.0);
        assert_eq!(
            open.color,
            ui.color(role),
            "展开端点的字色必须逐位等于原取色（静息帧与 M300 出图一字不差）"
        );

        let folded = frame(&ui, false, 0.0, role);
        assert!(!folded.shown, "折叠端点不许把标签放进控件树");
        assert_eq!(folded.visibility, 0.0);
        assert_eq!(folded.color, canvas, "折叠端点的字色逐位等于轨底色");

        // 钳位：越界的进度不许把标签画到两端之外
        assert_eq!(frame(&ui, false, 1.7, role).visibility, 1.0);
        assert_eq!(frame(&ui, false, -0.3, role).visibility, 0.0);
    }

    /// **`compact` 与折叠的交叉态**：窗口太矮时标签**即时收**，不参与淡出；两者同时为真时
    /// `compact` 赢。（这是本 mission 最容易出错的那一格：把 `compact` 也接上进度，窗口一缩高就会
    /// 留一段「正在淡出的文字」。）
    #[test]
    fn compact_wins_over_the_fade_and_stays_instant() {
        let ui = ui();
        let role = Role::OnSurfaceVariant;
        for progress in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let frame = frame(&ui, true, progress, role);
            assert!(!frame.shown, "compact 下进度 {progress} 也不许画标签");
            assert_eq!(
                frame.visibility, 0.0,
                "compact 是布局约束 ⇒ 即时收，不许出现中间值"
            );
        }
        // 对照组：同一批进度在非 compact 下是要淡出的（证明上面不是因为进度恰好为 0）。
        assert!(frame(&ui, false, 1.0, role).shown);
        assert!(frame(&ui, false, 0.5, role).shown);
        assert_eq!(frame(&ui, false, 0.5, role).visibility, 0.5);
    }

    /// **判据④（M534）**：`MotionScale::NONE`（关掉动效）下折叠**一帧都不订阅**，标签当帧就落在
    /// 端点上——「关掉动效」不等于「跑一遍 0 时长动画」。
    ///
    /// 抓得住：给 NONE 档插一条 0 时长轨道 ⇒ `observe_nav` 返回 `true`（多要一帧），前两条断言红；
    /// 把进度做成「按时间算」而不是按轨道算 ⇒ 第三、四条红。
    /// 抓不住：真机上「系统减少动效」的合成（那是 `motion/reduce.rs` 的用例）。
    #[test]
    fn the_motion_off_tier_lands_on_the_endpoint_without_subscribing_any_frame() {
        motion::reset();
        motion::configure_for_test(MotionScale::NONE, None);
        motion::snap_nav(true);
        let ui = ui();
        let before = motion::samples();

        assert!(
            !motion::observe_nav(false),
            "NONE 档不许插轨道：插了 `needs_frames()` 就会有一拍为真"
        );
        assert!(!motion::needs_frames(), "NONE 档一帧都不订阅");
        assert_eq!(
            motion::samples(),
            before,
            "NONE 档不许推进任何一帧（谁在订阅谁就在这里露）"
        );

        let account = RailAccount::signed_in("S", "Steve").nav(true, motion::nav(false));
        assert_eq!(account.nav_progress(), 0.0, "NONE 档进度严格是终值");
        let frame = frame(
            &ui,
            account.compact,
            account.nav_progress(),
            Role::OnSurfaceVariant,
        );
        assert!(!frame.shown);
        assert_eq!(frame.visibility, 0.0);

        // 反方向同理（展开也不许有一拍中间帧）
        assert!(!motion::observe_nav(true));
        assert!(!motion::needs_frames());
    }
}
