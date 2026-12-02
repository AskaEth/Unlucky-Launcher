//! M655：实例页页头**常驻**的「重新扫描」入口。
//!
//! ## 为什么要有它
//!
//! M654 把显式重扫的行为修对了（重跑实例根发现、`HMCL/.minecraft` 能扫到），但那一单的入口
//! 只有**扫描超时那一屏**（`detail/scan.rs` 的 `Stalled` 分支）：已就绪之后想重扫一次，界面上
//! 没有任何可点的东西。一个只在故障态出现的按钮，等于正常态下没有这个功能。
//!
//! ## 为什么不复用现成控件 / 不新开命令
//!
//! 页头现有的动作（视图 chip / 尺寸 chip / 新建 / 导入）没有一个是刷新语义，复用会变成
//! 「点导入却在扫盘」。命令也不新增：这条入口与 Stalled 那颗按钮派**同一个**
//! `InstanceMessage::RetryScan` ⇒ `AppCommand::RefreshInstances`（M654 修过的唯一重发现入口）。
//!
//! ## 三种画法（[`Look`]）
//!
//! | 输入 | 画法 | 为什么 |
//! |---|---|---|
//! | 已就绪、没有在飞的重扫 | [`Look::Ready`]：「重新扫描」，可点 | 本 mission 补的那一格 |
//! | 在飞（点了、快照还没回） | [`Look::Busy`]：「扫描中…」+ 禁用 | 连点不许发第二趟；这是**禁用反馈** |
//! | 首屏还在扫 / 超时 | [`Look::Idle`]：保留标签，不可点 | 首屏占位时没有「再扫一次」的意义；超时那屏的主动作在详情列 |
//!
//! 「在飞」不是 [`ScanPhase`] 的第四态：已就绪之后的重扫**故意**不发 `Scanning`
//! （M302 r2：有数据的一屏不许退回占位），所以它单独活在 `Instances::rescan_pending`，
//! 清它的两个来源（快照落地 / 观察窗到期）在 `app/update/instances/rescan.rs`。
//!
//! 抓不住：真鼠标点击（那是 iced 的 `Widget::update`）；本模块的判据在
//! `instances/tests/rescan_entry.rs`（纯判据 + 源码结构）与 `app/update/instances/tests.rs`
//! （真消息 → 命令计数）。

use iced::Element;

use crate::app::components::buttons::{self, Button};
use crate::app::components::interaction::Interaction;
use crate::pages::model::{Instances, ScanPhase};
use crate::pages::Message;
use crate::theme::Ui;

use super::{forced_state, InstanceMessage, Texts};

/// 页头那颗按钮的三种画法（**纯判据**：页面与用例读同一份）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    /// 已就绪且没有在飞的重扫：可点。
    Ready,
    /// 上一趟还没回来：禁用 + 忙碌标签。
    Busy,
    /// 首屏未就绪 / 超时：按钮在，但不可点。
    ///
    /// 为什么不直接隐藏：动作行右对齐，隐藏会让标题在 `Scanning → Ready` 那一拍整体平移；
    /// 而首屏 `Stalled`（第一个快照落地之前）只是过渡态，那一屏的主按钮在正文里——同一意图、
    /// 共用连点守卫，同屏两个入口是有意的（r1 复审判可接受）。
    Idle,
}

/// 三态 × 在飞标记 → 画法。
pub(super) fn look(scan: ScanPhase, pending: bool) -> Look {
    match (pending, scan) {
        (true, _) => Look::Busy,
        (false, ScanPhase::Ready) => Look::Ready,
        (false, ScanPhase::Scanning | ScanPhase::Stalled) => Look::Idle,
    }
}

/// 页头那颗「重新扫描」。**唯一**的落点是 [`InstanceMessage::RetryScan`]（与 Stalled 那颗同一条）。
pub(super) fn entry<'a>(
    ui: &'a Ui,
    texts: Texts,
    block: &Instances,
    forced: Option<Interaction>,
) -> Element<'a, Message> {
    let look = look(block.scan, block.rescan_pending);
    let label = match look {
        Look::Busy => texts.scan_busy(),
        Look::Ready | Look::Idle => texts.scan_retry(),
    };
    let spec = match look {
        Look::Ready => Button::new(label, Message::Instances(InstanceMessage::RetryScan)),
        // `--force-state` 只改**可点**控件的画法：禁用控件的状态层由 `on_press: None` 决定，
        // 再叠一个 hover 只会画出「看起来能点、其实点了没反应」的假象。
        Look::Busy | Look::Idle => return buttons::text(ui, Button::disabled(label)),
    };
    buttons::text(ui, forced_state(spec, forced))
}
