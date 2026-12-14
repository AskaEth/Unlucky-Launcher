//! 设置页「通用 → 关闭按钮」行（M740）：退出 / 最小化到任务栏两档。
//!
//! ## 读写落在哪
//!
//! 键 `ui.window.close`（schema 词表 `exit | minimize`，出厂 `exit`）。读走
//! `SettingStore::load` + `effective_str`，写走 `set + save`（与其他页面侧写者同一条纪律：
//! 不自己拼 JSON、不绕 schema）。路径由调用方给**本进程设置桥**的那一份
//! （`App::bridge.path()`），所以用例 `SettingsBridge::with_path(临时文件)` 与产品走同一个函数。
//!
//! ## 坏值 / 缺键
//!
//! 缺键、词表外的串（手改配置）都回落到 [`CloseAction::Exit`]——与老文件没有这个键时的行为
//! 完全相同，不 panic、不把关闭键锁死。

use std::path::Path;

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Padding};

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::{SaveOutcome, SettingStore};
use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::interaction::Interaction;
use crate::app::diag::diag;
use crate::pages::settings::language_appearance::{self, CloseAction};
use crate::pages::{frame, Message as PageMessage};
use crate::theme::Ui;

use super::theme;

/// 两档的全序（画出来的顺序 = 词表顺序）。
const CHOICES: [CloseAction; 2] = [CloseAction::Exit, CloseAction::Minimize];

/// 从设置文件读关闭动作；缺键 / 坏值 / 拿不到路径 ⇒ 出厂 `Exit`。
pub(crate) fn read(path: Option<&Path>) -> CloseAction {
    let Some(path) = path else {
        return CloseAction::default();
    };
    SettingStore::load(path, launcher_schema())
        .doc()
        .effective_str(CloseAction::KEY)
        .and_then(CloseAction::from_key)
        .unwrap_or_default()
}

/// 把关闭动作写回设置文件。返回 `true` = 真的写了盘（值没变 / 写不进 / 没路径都返回 `false`）。
pub(crate) fn write(path: Option<&Path>, action: CloseAction) -> bool {
    let Some(path) = path else {
        diag!(
            "[settings] close={} 未落盘（数据根解析不出来，内存态运行）",
            action.as_str()
        );
        return false;
    };
    let mut store = SettingStore::load(path, launcher_schema());
    if store.doc().effective_str(CloseAction::KEY) == Some(action.as_str()) {
        return false;
    }
    let result = store
        .set(CloseAction::KEY, action.as_str().to_owned().into())
        .and_then(|()| store.save());
    match result {
        Ok(SaveOutcome::Saved(_)) => true,
        Ok(SaveOutcome::Skipped(reason)) => {
            diag!("[settings] close={} 未落盘：{reason:?}", action.as_str());
            false
        }
        Err(error) => {
            diag!("[settings] close={} 写入失败：{error}", action.as_str());
            false
        }
    }
}

/// 一枚档位的中文/英文名。
fn label(action: CloseAction) -> Key {
    match action {
        CloseAction::Exit => Key::SettingsCloseExit,
        CloseAction::Minimize => Key::SettingsCloseMinimize,
    }
}

/// 关到本线消息口的包装（`GroupMessage::LanguageAppearance`）。
fn msg(message: language_appearance::Message) -> PageMessage {
    PageMessage::Settings(crate::pages::settings::GroupMessage::LanguageAppearance(
        message,
    ))
}

/// 关闭按钮一行：标题 + 当前档回显 + 两枚 chip + 一句说明（形状与主题行同族）。
pub(super) fn view<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    action: CloseAction,
    forced: Option<Interaction>,
) -> Element<'a, PageMessage> {
    let head = row![
        container(frame::text_role(
            ui,
            TypeRole::BodyMedium,
            false,
            catalog.text(Key::SettingsCloseButton),
            ui.color(Role::OnSurface),
        ))
        .width(Length::Fill)
        .align_y(Alignment::Center),
        frame::text_role(
            ui,
            TypeRole::LabelLarge,
            true,
            catalog.text(label(action)),
            ui.color(super::VALUE_ECHO),
        ),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let chips = row(CHOICES
        .iter()
        .map(|choice| {
            theme::choice_chip(
                ui,
                catalog.text(label(*choice)),
                *choice == action,
                msg(language_appearance::Message::Close(*choice)),
                forced,
            )
        })
        .collect::<Vec<_>>())
    .spacing(ui.space(Space::X1))
    .align_y(Alignment::Center);

    column![
        head,
        chips,
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsCloseHint),
            ui.color(Role::OnSurfaceVariant),
        ),
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .padding(Padding::from([ui.space(Space::X2), 0.0]))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ull-m740-close-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir.join("launcher.json")
    }

    /// 出厂 / 缺键 / 无路径都读成 `Exit`（默认档 = 改前行为）。
    #[test]
    fn a_missing_key_reads_as_exit() {
        let path = temp_path("missing");
        assert_eq!(read(Some(&path)), CloseAction::Exit);
        assert_eq!(read(None), CloseAction::Exit);
    }

    /// 写 `minimize` 再读回来是 `minimize`；重复写同一档不产生第二次写盘。
    #[test]
    fn minimize_round_trips_and_same_value_is_not_rewritten() {
        let path = temp_path("roundtrip");
        assert!(write(Some(&path), CloseAction::Minimize), "首次写入要落盘");
        assert_eq!(read(Some(&path)), CloseAction::Minimize);
        assert!(
            !write(Some(&path), CloseAction::Minimize),
            "值没变不许再写一次（避免 mtime 抖动）"
        );
        assert!(write(Some(&path), CloseAction::Exit), "改回 exit 要落盘");
        assert_eq!(read(Some(&path)), CloseAction::Exit);
    }

    /// 手改配置塞一个词表外的值 ⇒ 回落 `Exit`，不 panic、不锁死关闭键。
    #[test]
    fn an_unknown_value_falls_back_to_exit() {
        let path = temp_path("unknown");
        std::fs::write(&path, br#"{"ui":{"window":{"close":"tray"}}}"#).expect("写坏值");
        assert_eq!(read(Some(&path)), CloseAction::Exit);
    }

    /// 没有设置路径时写返回 `false` 且不 panic。
    #[test]
    fn writing_without_a_path_is_a_no_op() {
        assert!(!write(None, CloseAction::Minimize));
    }
}
