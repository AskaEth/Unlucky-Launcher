//! 通用页消息的落点（M488）：数据目录一节 + 字体行的重试（M641）。
//!
//! 消息口在 `pages/settings/general.rs`（`pages::settings::general::Message`，外层
//! `GroupMessage::General` 接住它）；这一节的草稿与回执在
//! `pages/settings/general/data_state.rs`，读写与解析在 `pages/settings/general/data_store.rs`。
//!
//! | 消息 | 做什么 | 碰磁盘？ |
//! |---|---|---|
//! | `SetMode` / `SetRoot` | 只改草稿（并清掉上一次的拒绝原因） | 不碰 |
//! | `Save` | 校验 → 写便携那份 `launcher.json` → 落成回执 | 写 |
//! | `RetryFont` | 返回 `App::font_step()` 的 `Task`（字体就绪那一步，M641） | 由那一步决定 |
//!
//! ## 为什么这里没有「保存后刷新生效值」
//!
//! 因为**改数据根要重启**才生效。`State::commit` 成功之后只换「文件里的选择」，
//! 三行只读（生效模式 / 启动器数据目录 / 游戏目录）**保持本进程第一次取数时的值**——这一章
//! 的落点如果顺手重算一次，界面就会在同一个窗口里假装已经切了目录，而真实的后端、字体缓存、
//! 日志文件全都还在旧的根上。塔台口径：「不要在本进程里假装切了目录」。
//!
//! ## 日志两行不用 `cfg!(test)` 分叉
//!
//! 写盘成功 / 被拒各一行 `diag!`（`[settings] …`），与 `java` 的落点同一种写法：单测走的就是这条
//! 生产路径，删掉日志不会让它变绿，删掉落盘才会。

use super::super::*;
use crate::app::diag::diag;

impl App {
    /// 通用页的一条消息。
    pub(super) fn on_settings_general(
        &mut self,
        message: pages::settings::general::Message,
    ) -> Task<Message> {
        match message {
            pages::settings::general::Message::Data(message) => {
                self.on_settings_general_data(message)
            }
            // M641：字体失败之后用户点「重试」——与 `Message::Boot` 同一条显式步骤（构造期不碰）。
            pages::settings::general::Message::RetryFont => self.font_step(),
            // M697：走既有写回闭环（`SetSetting` → presenter 落盘 → 刷账户 → 重发快照）。
            pages::settings::general::Message::SetSkinFetch(on) => {
                self.dispatch(AppCommand::SetSetting {
                    key: unlucky_core::setting::keys::account::KEY_SKIN_FETCH.to_string(),
                    value: on.to_string(),
                });
                Task::none()
            }
        }
    }

    /// 数据目录一节的三条意图（换档 / 改根 / 保存）+ 迁移的三条（出计划 / 复制 / 扔掉）。
    fn on_settings_general_data(
        &mut self,
        message: pages::settings::general::data::Message,
    ) -> Task<Message> {
        use pages::settings::general::data::Message as DataMessage;

        match message {
            DataMessage::SetMode(mode) => {
                self.settings.general.set_mode(mode);
            }
            DataMessage::SetRoot(text) => {
                self.settings.general.set_root(text);
            }
            DataMessage::Save => match self.settings.general.commit() {
                Ok(stored) => diag!(
                    "[settings] 数据目录已写入（模式 {}），下次启动生效",
                    stored.mode.as_str()
                ),
                Err(refusal) => diag!("[settings] 数据目录未写入：{refusal:?}"),
            },
            // M490：出计划**只读**（core 的 `copy::summary` 只扫盘），真写只在 `MigrateRun`。
            DataMessage::MigrateCheck => self.settings.general.plan_migration(),
            // M490 r1：复制**必须离开 UI 线程**。窗口卡住几分钟 ⇒ 用户结束进程 ⇒ 没有回滚、
            // 新根留半份副本、而配置早已指向新根——那正是这条 mission 要防的画面。
            // 写法照 `settings/ai_about.rs` 的 `Task::perform`（仓库里已有的同一条口径）。
            DataMessage::MigrateRun => {
                let Some(planned) = self.settings.general.begin_migration() else {
                    self.view_dirty = true;
                    return Task::none();
                };
                self.view_dirty = true;
                return Task::perform(
                    async move {
                        pages::settings::general::data::migrate::state::execute_offthread(planned)
                    },
                    |outcome| {
                        Message::Page(pages::Message::Settings(
                            pages::settings::GroupMessage::General(
                                pages::settings::general::Message::Data(
                                    pages::settings::general::data::Message::MigrateFinished(
                                        Box::new(outcome),
                                    ),
                                ),
                            ),
                        ))
                    },
                );
            }
            DataMessage::MigrateFinished(outcome) => {
                self.settings.general.finish_migration(*outcome)
            }
            DataMessage::MigrateDismiss => self.settings.general.dismiss_migration(),
        }
        // 每条都改了「下一帧要画什么」：档位选中态 / 输入框文本 / 回执或三行只读 / 计划与收据。
        self.view_dirty = true;
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use unlucky_presenter::dto::{AppCommand, AppEvent, Backend};
    use unlucky_presenter::settings_bridge::SettingsBridge;

    use super::*;

    struct Recorder(Rc<RefCell<Vec<AppCommand>>>);

    impl Backend for Recorder {
        fn drain_events(&mut self) -> Vec<AppEvent> {
            Vec::new()
        }
        fn dispatch(&mut self, command: AppCommand) {
            self.0.borrow_mut().push(command);
        }
    }

    /// 通用页的皮肤开关走**既有**写回闭环（`AppCommand::SetSetting`），键与值是 schema 认的两个。
    ///
    /// 变异证明：把消息落成「只改本地状态」或换成一个新命令 ⇒ 下面的等式红；键名写错 ⇒ 等式红。
    #[test]
    fn the_skin_switch_writes_through_set_setting() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let families = crate::theme::Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        };
        let mut app = App::with_presenter(
            crate::cli::Options::default(),
            families,
            SchemeFlavor::Light,
            Box::new(Recorder(Rc::clone(&log))),
            SettingsBridge::memory_only(),
        );

        let _ = app.on_page(pages::Message::Settings(
            pages::settings::GroupMessage::General(
                pages::settings::general::Message::SetSkinFetch(false),
            ),
        ));

        assert_eq!(
            *log.borrow(),
            vec![AppCommand::SetSetting {
                key: unlucky_core::setting::keys::account::KEY_SKIN_FETCH.to_string(),
                value: "false".to_string(),
            }],
            "开关必须走 SetSetting（落盘 + presenter 刷账户都在那条闭环里）"
        );
    }
}
