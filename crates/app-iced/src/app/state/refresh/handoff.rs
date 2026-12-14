//! 收尾交接的派发（M672 r1/r2）：`refresh_view` 的 `launch_ends` 漏斗只有一行调用。
//!
//! presenter 只登记「页面发起交接」的目标（当时正看这场 + 实时视图），真正的命令由这里取走并
//! 走既有 `OpenLogSession`。放在状态层而不是 view 层：view 反向派发命令会长出第二处
//! 「收尾派生动作」入口（塔 r2 裁决）。

use unlucky_presenter::dto::AppCommand;

use crate::app::state::App;

impl App {
    /// 取走 pending 交接并派发 `OpenLogSession`（取过即清；无目标时是空操作）。
    pub(in crate::app) fn dispatch_log_handoff(&mut self) {
        if let Some(next) = self.state.take_log_handoff() {
            self.dispatch(AppCommand::OpenLogSession(next));
        }
    }
}
