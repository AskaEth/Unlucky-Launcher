//! Downloads 分组消息的落点（M201）：**设置写回**的那一段（M101 `SETTINGSMSG` 的漏斗不变）。
//!
//! 消息口在 `pages/settings/download.rs`（`pages::settings::download::Message`）。本文件只有一件事：
//! 把「用户改了哪个键」翻成 `AppCommand::SetSetting` —— 那是 presenter 已有的写回闭环
//! （`host/dispatch.rs` 的 `SetSetting` 分支：`settings::set` 落盘 → `apply_tuning` → 重新发
//! `CoreEvent::SettingsChanged`）。
//!
//! ## 不做乐观回显
//!
//! 这里**不**改任何「当前值」：界面上的值是 presenter 快照（`pages::Model.settings`）的投影，
//! 只有 host 把 `SettingsChanged` 发回来才会变。理由与下载页的安装/启动同一条纪律——本地改一份、
//! host 回来再改一次，两边打架时界面就会各说一套（尤其是写盘失败：乐观回显会让用户以为改成了）。
//!
//! ## 文本行为什么要「应用」才提交
//!
//! 见 `pages/settings/download.rs` 的文件头：每敲一个键写一次盘会把半截值落进去。所以
//! `Edit` 只改本地草稿（`view_dirty` 都不用翻：草稿由 `States` 直接读），`Commit` 才派发。
//! 提交之后草稿当场丢掉——快照随即成为唯一真值，写失败时行上会回到文件里的值 + presenter 的
//! 错误 Toast 说清原因（比留着一个没生效的草稿更诚实）。

use super::super::*;

use unlucky_presenter::dto::{find_row, AppCommand};

use crate::pages::settings::ai::keys::SettingFailure;
use crate::pages::settings::download::secret;

impl App {
    /// Downloads 分组的一条消息。
    pub(super) fn on_settings_download(
        &mut self,
        message: pages::settings::download::Message,
    ) -> Task<Message> {
        use pages::settings::download::Message;

        match message {
            Message::Set { key, value } => {
                self.dispatch(AppCommand::SetSetting { key, value });
                Task::none()
            }
            Message::Edit { key, value } => {
                // 只改草稿：`body` 每一帧都从 `Groups.download` 读它，所以这里不必重建视图模型。
                self.settings.download.edit(&key, value);
                Task::none()
            }
            Message::Commit { key } => {
                // M735：凭据行**不**走 `AppCommand`（那是可序列化的命令通道，明文进去等于进事件日志）。
                // 页头「保存」也按同一条 `Commit` 路径提交草稿，所以拦截放在这里。
                if key == secret::KEY {
                    self.save_curseforge_key(&key);
                } else {
                    let value = self.pending_text(&key);
                    self.settings.download.clear(&key);
                    self.dispatch(AppCommand::SetSetting { key, value });
                }
                Task::none()
            }
            // M735：Key 行只改页面内存的草稿（`Secret` 掩码），不发指令。
            Message::SecretEdit { key, value } => {
                self.settings.download.edit(&key, value);
                Task::none()
            }
            Message::SecretSave { key } => {
                self.save_curseforge_key(&key);
                Task::none()
            }
            Message::SecretClear { key } => {
                self.clear_curseforge_key(&key);
                Task::none()
            }
            // 动作行（「重新检测地区」）：键名与动作 id 都由 presenter 的快照给，取值被
            // `settings::set` 忽略（那条分支先认键、再解析值）。
            Message::Action { key } => {
                self.dispatch(AppCommand::SetSetting {
                    key,
                    value: String::new(),
                });
                Task::none()
            }
        }
    }

    /// M735：把 Key 行的草稿写进设置文件（页面侧 `SettingStore`，**不进 `AppCommand`**）。
    ///
    /// 草稿取走即丢（与 MCP 令牌行同一语义：用户刚自己敲的，不再显示一遍）；成功之后请 host
    /// 重发快照，掩码状态取自文件。写盘失败时把 [`SettingFailure`] 交给页面，整行下方按语言现求。
    fn save_curseforge_key(&mut self, key: &str) {
        if key != secret::KEY {
            return;
        }
        let Some(draft) = self.settings.download.take_secret() else {
            return;
        };
        self.write_curseforge_key(draft.expose());
    }

    /// M735：「清除」= 写空串（schema 的 `Text` 不收 `null`；空白 = 没配是 `resolve_key` 的既有判据）。
    fn clear_curseforge_key(&mut self, key: &str) {
        if key != secret::KEY {
            return;
        }
        self.settings.download.clear(secret::KEY);
        self.write_curseforge_key("");
    }

    /// Key 写盘那一段收尾：失败回执存进页面状态，成功则清旧回执并请 host 重发快照。
    fn write_curseforge_key(&mut self, value: &str) {
        let result = self.bridge.path().map_or_else(
            || Err(SettingFailure::prose("内存态设置桥没有文件路径")),
            |path| secret::write(path, value),
        );
        match result {
            Ok(()) => {
                self.settings.download.clear_secret_failure();
                self.refresh_settings_snapshot();
            }
            Err(failure) => self.settings.download.fail_secret(failure),
        }
        self.view_dirty = true;
    }

    /// 这一行要提交的文本：本地草稿优先，否则用快照里的当前值（= 文件里的值）。
    ///
    /// 空串是合法提交（「留空 = 跟随默认」是这一组真有的语义），所以只有**两者都缺**才返回空串。
    fn pending_text(&self, key: &str) -> String {
        self.settings
            .download
            .pending(key)
            .or_else(|| find_row(&self.view.settings, key).map(|row| row.value_text.clone()))
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
