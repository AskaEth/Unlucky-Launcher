//! 设置页页头两个动作的落点（M625）：**保存**（提交文本草稿）与**重置本组**。
//!
//! ## 保存 = 提交那些「停在页面上」的草稿
//!
//! 这一页绝大多数控件**即时写盘**（`AppCommand::SetSetting` → `host/settings::set` → 快照回流）：
//! choice / 开关 / 拨动点完就生效。真正会等一次提交的只有快照背书组的文本草稿——Downloads 的
//! 代理地址 / gh-proxy 等，以及 MCP server 的端口。所以「保存」按**各组自己的 `Commit` 路径**
//! 逐条交出去，不另造一条写盘通道（尤其令牌：明文只走 `mcp::Message::Commit` 的进程内分支，
//! 不进可序列化的 `AppCommand`）。
//!
//! 不在本动作里的三类（各有自己的「保存」，带本组校验 / 需要重启）：
//! Java 的内存与 JVM 参数（`java::Message::Save`）、助手页的端点与模型（`ai_about::Message::Save`）、
//! 通用页的数据目录（`general::data::Message::Save`）。一个按钮只做一件事。
//!
//! ## 重置本组 = 快照里那一组的值键写回 schema 出厂值
//!
//! 键从 presenter 快照取（[`pages::settings::reset_keys`]，跳过动作行），presenter 的
//! `ResetSettings` 分支把每个键按 schema 默认值复用 `SetSetting` 的写回闭环。没有快照组的分组
//! （general / appearance / java / update / assistant）页头是**禁用态**——同一个判据
//! （`reset_keys`）两处读同一份快照，不会出现「按钮能点但 `resettable_keys` 给空」。
//!
//! ## 已知交互：重置**不清**文本草稿（复审 P3-3）
//!
//! 「重置本组」只把**文件里的值**写回出厂值，`settings.download` / `settings.mcp` 里用户还没
//! 提交的草稿原样留着：①重置后那一行仍显示草稿（不是文件里的值）；②如果用户先输入、不点应用，
//! 再点重置、再点保存，草稿会被写回去。这是有意的取舍——丢掉用户正在敲的输入是破坏性的，而
//! 「保存」的语义就是提交草稿；但两者组合起来会让人以为重置无效。要改的话是产品决定（例如
//! 重置时清掉该组草稿并在页面上提示），本单不做。

use super::super::*;

use unlucky_presenter::dto::AppCommand;

impl App {
    /// 页头「保存」（M625）。
    pub(in crate::app) fn save_settings_drafts(&mut self) {
        for key in self.settings.download.pending_keys() {
            let _ = self.on_settings_download(pages::settings::download::Message::Commit { key });
        }
        for key in self.settings.mcp.pending_keys() {
            let _ = self.on_settings_mcp(pages::settings::mcp::Message::Commit { key });
        }
    }

    /// 页头「重置本组」（M625）。
    pub(in crate::app) fn reset_settings_section(&mut self) {
        if let Some(keys) = self.resettable_keys() {
            self.dispatch(AppCommand::ResetSettings(keys));
        }
    }

    /// 当前分组可重置的键（`None` = 页头上那颗按钮本来就该是禁用态）。
    fn resettable_keys(&self) -> Option<Vec<String>> {
        pages::settings::reset_keys(&self.state.settings_groups, self.appearance.selected_group)
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
