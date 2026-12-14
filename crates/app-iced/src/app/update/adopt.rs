//! 「导入已有版本」向导的落点（M223 GUIADOPT）。
//!
//! ## 四段各自发什么、等什么
//!
//! | 用户动作 | 发什么 | 等什么回程 |
//! |---|---|---|
//! | 页头「导入」/ [`AdoptMessage::Open`] | `AdoptCommand::Scan`（配置根） | `AdoptEvent::Scan` |
//! | 换游戏根 / [`AdoptMessage::Root`] | `AdoptCommand::Scan`（那个根） | `AdoptEvent::Scan` |
//! | 选目标 + 点「预检」/ [`AdoptMessage::Check`] | `AdoptCommand::Preview` | `Planned` / `Failed` |
//! | 点「确认导入」/ [`AdoptMessage::Confirm`] | `AdoptCommand::Confirm` | `Done` / `Failed` |
//! | 「返回」/ [`AdoptMessage::Back`] | `AdoptCommand::Scan`（重扫**当前根**，顺手清掉预检/失败） | `Scan` |
//! | 「关闭」/ [`AdoptMessage::Close`] | `AdoptCommand::Dismiss` | `Cleared` |
//!
//! ## 三段纪律
//!
//! 1. **不在本地判「能不能导入」**：候选可不可用、落点在哪、有哪些问题全部来自 presenter 的回程
//!    （`AdoptState`）。这里只把「用户点了什么」翻成命令；
//! 2. **确认只发用户填过的那份请求**（版本 + 名字 + 目标档 + 游戏根），预检与确认**同一份**——
//!    于是「预检 A、写 B」这种错位不可能发生；
//! 3. **在等回程时把主按钮并掉**（`Form::busy`）：连点两次「确认」不会写两条实例记录。
//!
//! 换游戏根 = 重扫一次（零写盘）：旧候选的选中项、旧预检与「用户点过预检」都作废，
//! 但展示名保留（用户可能只是换了个根找同一个版本）。

use iced::Task;
use unlucky_presenter::dto::{AdoptCommand, AdoptRequestView, AppCommand};

use crate::app::adopt::{AdoptMessage, Busy};

use super::super::message::Message;
use super::super::state::App;

impl App {
    /// 向导的一条消息。
    pub(super) fn on_adopt(&mut self, message: AdoptMessage) -> Task<Message> {
        match message {
            AdoptMessage::Open => {
                self.adopt_form.open();
                self.dispatch_adopt(AdoptCommand::Scan {
                    source_root: self.adopt_form.source_root(),
                });
            }
            AdoptMessage::Close => {
                // 登记在飞时不吃「关闭」：core 那条线程已经开跑了，写了盘却不回报 Done
                // 就会出现「实例已存在但界面什么都没说」——等它交卷（几十毫秒级）。
                if self.adopt_form.busy == Busy::Importing {
                    return Task::none();
                }
                self.adopt_form.close();
                self.dispatch_adopt(AdoptCommand::Dismiss);
            }
            AdoptMessage::Select(version_id) => {
                self.adopt_form.selected = Some(version_id);
            }
            AdoptMessage::Name(name) => self.adopt_form.name = name,
            AdoptMessage::Root(root) => {
                // 同 Target / Back：在飞时的 Scan 会把 `adopt_epoch` +1，Confirm 的 Done 就丢了。
                if self.adopt_form.busy == Busy::Importing {
                    return Task::none();
                }
                self.adopt_form.root = Some(root);
                // 换了根 ⇒ 旧候选的选中项与旧预检都不作数（候选集合换了）
                self.adopt_form.selected = None;
                self.adopt_form.checked = false;
                self.adopt_form.busy = Busy::Scanning;
                self.dispatch_adopt(AdoptCommand::Scan {
                    source_root: self.adopt_form.source_root(),
                });
            }
            AdoptMessage::Target(target) => {
                // 登记在飞时不吃「换档」：它会派一条零写盘的预览把 `adopt_epoch` +1，
                // 于是在飞的 Confirm 交卷时 Done 被代次丢掉——实例写进去了，界面什么都没说。
                // 连本地档位也不改：界面上显示 A 档、盘上写的是 B 档，是最糟的一种不一致。
                if self.adopt_form.busy == Busy::Importing {
                    return Task::none();
                }
                self.adopt_form.target = target;
                // 换了目标档 ⇒ 上一档的预检作废（确认按钮不该继续亮着）
                self.adopt_form.checked = false;
                // 共享档 / 版本目录档会写进**别人的目录**：一被点选就把后果原文拿出来
                // （零写盘的预检，见 `Form::stage` 的收窄：这一次结果落在 Pick 段当提示读）。
                if target.touches_foreign_dir() {
                    if let Some(request) = self.adopt_request() {
                        self.adopt_form.busy = Busy::Checking;
                        self.dispatch_adopt(AdoptCommand::Preview(Box::new(request)));
                    }
                }
            }
            AdoptMessage::Check => {
                if let Some(request) = self.adopt_request() {
                    self.adopt_form.checked = true;
                    self.adopt_form.busy = Busy::Checking;
                    self.dispatch_adopt(AdoptCommand::Preview(Box::new(request)));
                }
            }
            AdoptMessage::Confirm => {
                if let Some(request) = self.adopt_request() {
                    self.adopt_form.busy = Busy::Importing;
                    self.dispatch_adopt(AdoptCommand::Confirm(Box::new(request)));
                }
            }
            AdoptMessage::Back => {
                // 同 Close / Target：登记在飞时「返回」会把 `adopt_epoch` +1（它派 Scan），
                // 在飞 Confirm 的 Done 就再也到不了界面。
                if self.adopt_form.busy == Busy::Importing {
                    return Task::none();
                }
                // 退回候选列表 = 重新扫一次：`scan` 会把上一轮的预检/失败一起作废，
                // 于是界面回到 Pick 段，不需要再给 core 加一个「清失败」的命令。
                self.adopt_form.checked = false;
                self.adopt_form.busy = Busy::Scanning;
                self.dispatch_adopt(AdoptCommand::Scan {
                    source_root: self.adopt_form.source_root(),
                });
            }
        }
        Task::none()
    }

    /// 回程到了：这一条命令已经交卷（`pump` 收到 `CoreEvent::Adopt` 时调，见 `update/clock.rs`）。
    /// 出图通道的种子（`ULL_ADOPT_STATE`，与 `ULL_JAVA_STATE` / `ULL_AI_STATE` 同一族）。
    ///
    /// **只在 `--screenshot` 下生效**：交互模式读这个环境变量没有意义（也没有人会设它）。
    /// 不认识的名字一律忽略，退回正常启动路径（向导保持关闭）。
    pub(in crate::app) fn hydrate_adopt_state(&mut self) {
        if self.options.screenshot.is_none() {
            return;
        }
        let Ok(raw) = std::env::var(crate::app::adopt::shot::ENV) else {
            return;
        };
        if let Some((form, state)) = crate::app::adopt::shot::seed(&raw) {
            self.adopt_form = form;
            self.state.adopt = state;
        }
    }

    pub(super) fn settle_adopt(&mut self) {
        self.adopt_form.settled();
    }

    /// 当前表单能拼出的请求（没选版本就没有请求——按钮在那边也是禁用的）。
    fn adopt_request(&self) -> Option<AdoptRequestView> {
        let version_id = self.adopt_form.selected.clone()?;
        let name = self.adopt_form.name.trim();
        Some(AdoptRequestView {
            version_id,
            name: (!name.is_empty()).then(|| name.to_string()),
            target: self.adopt_form.target,
            source_root: self.adopt_form.source_root(),
        })
    }

    fn dispatch_adopt(&mut self, command: AdoptCommand) {
        self.dispatch(AppCommand::Adopt(Box::new(command)));
    }
}

#[cfg(test)]
mod tests;
