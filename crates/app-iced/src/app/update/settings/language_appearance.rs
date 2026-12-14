//! 语言 + 外观两组消息的落点（M101 `SETTINGSMSG`）：**只归 language+appearance 线**。
//!
//! 消息口在 `pages/settings/language_appearance.rs`（`pages::settings::language_appearance::Message`）。
//! 为什么两组共用一个消息口：它俩本就是同一条线的两个分组（General 的语言 / 主题 / 启动页，
//! Appearance 的密度 / 圆角 / 动效 / 文字缩放），`GroupMessage` 只给这条线留一个变体。
//!
//! M740：关闭按钮两档（`ui.window.close`）的消息落在这里：先改内存档位（关闭判定读的就是它，
//! `app/update/window.rs::close_action`），再把值写回设置文件（页面侧 `general::close::write`，
//! 与本进程设置桥同一份文件）。值没变时不写盘。

use super::super::*;

impl App {
    /// 语言 / 外观线的一条消息。
    pub(super) fn on_settings_language_appearance(
        &mut self,
        message: pages::settings::language_appearance::Message,
    ) -> Task<Message> {
        match message {
            pages::settings::language_appearance::Message::Close(action) => {
                self.settings.language_appearance.close = action;
                let saved = pages::settings::general::close::write(self.bridge.path(), action);
                diag!("[settings] close={} saved={saved}", action.as_str());
                self.view_dirty = true;
                Task::none()
            }
            pages::settings::language_appearance::Message::RememberLast(remember) => {
                self.settings.language_appearance.startup.remember_last = remember;
                let saved =
                    pages::settings::general::startup::write_remember(self.bridge.path(), remember);
                diag!("[settings] startup.remember_last={remember} saved={saved}");
                // 打开「记住」时立刻把当前页记为起点（关掉时不改固定页）。
                if remember {
                    self.remember_startup_page();
                }
                self.view_dirty = true;
                Task::none()
            }
            pages::settings::language_appearance::Message::StartupPage(page) => {
                self.settings.language_appearance.startup.page = page;
                let saved = pages::settings::general::startup::write_page(self.bridge.path(), page);
                diag!("[settings] startup.page={} saved={saved}", page.slug());
                self.view_dirty = true;
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::settings::language_appearance::CloseAction;
    use crate::pages::settings::GroupMessage;

    /// M740：设置页选 `minimize` ⇒ 内存档位改了 + 真的写回设置文件（可读回）。
    #[test]
    fn choosing_minimize_updates_state_and_persists() {
        let dir = std::env::temp_dir().join(format!("ull-m740-line-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("launcher.json");
        let families = crate::theme::Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        };
        let mut app = App::with_presenter(
            crate::cli::Options::default(),
            families,
            SchemeFlavor::Light,
            Box::new(unlucky_presenter::mock::MockBackend::new()),
            unlucky_presenter::settings_bridge::SettingsBridge::with_path(&path),
        );

        let _ = app.on_page(pages::Message::Settings(GroupMessage::LanguageAppearance(
            pages::settings::language_appearance::Message::Close(CloseAction::Minimize),
        )));

        assert_eq!(
            app.settings.language_appearance.close,
            CloseAction::Minimize,
            "界面状态"
        );
        assert_eq!(
            pages::settings::general::close::read(Some(&path)),
            CloseAction::Minimize,
            "设置文件里必须写进了 minimize"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
