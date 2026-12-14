//! 设置页「通用 → 启动页」行（M740）：`ui.startup.remember_last` 开关 + 5 枚固定页 chip。
//!
//! ## 两键怎么分工
//!
//! - `ui.startup.remember_last`（Bool，出厂 `false`）：打开时回到上次离开的页面；
//! - `ui.startup.page`（Enum，5 个 `Screen` slug，出厂 `instances`）：固定启动页；记住打开时它
//!   存「上次离开的页面」（由导航写入，见 `app/update/startup.rs::remember_startup_page`）。
//!   关掉「记住」**不丢**这个值，它原样变成固定页。
//!
//! `Detail(InstanceId)` 从不落盘：写点用 `Screen::of` 归到 `instances`；手改出来的非法 slug
//! 读回时回落出厂页，不 panic。
//!
//! ## 禁用而不是隐藏
//!
//! 记住打开时 5 枚 chip 仍画出来（显示当前记录值），但不挂 `on_press`（[`theme::choice_chip_opt`]
//! 的禁用面）——与同页其它控件的口径一致。

use std::path::Path;

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Padding};

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::keys::ui::{KEY_STARTUP_PAGE, KEY_STARTUP_REMEMBER};
use unlucky_core::setting::store::{SaveOutcome, SettingStore};
use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::interaction::Interaction;
use crate::app::components::selection::{switch, Switch};
use crate::app::diag::diag;
use crate::pages::settings::language_appearance::{self, StartupPrefs};
use crate::pages::{frame, Message as PageMessage, Screen};
use crate::theme::Ui;

use super::theme;

/// 五枚 chip 的顺序（= `core::setting::keys::ui::STARTUP_PAGES` 的词表顺序）。
pub(crate) const PAGES: [Screen; 5] = [
    Screen::Instances,
    Screen::Download,
    Screen::Content,
    Screen::Logs,
    Screen::Settings,
];

/// 从设置文件读启动页两键；缺键 / 坏值 / 拿不到路径 ⇒ 出厂值（`false` + 实例页）。
pub(crate) fn read(path: Option<&Path>) -> StartupPrefs {
    let Some(path) = path else {
        return StartupPrefs::default();
    };
    let store = SettingStore::load(path, launcher_schema());
    let doc = store.doc();
    let remember_last = doc.effective_bool(KEY_STARTUP_REMEMBER).unwrap_or(false);
    let page = doc
        .effective_str(KEY_STARTUP_PAGE)
        .and_then(Screen::from_slug)
        .unwrap_or(Screen::Instances);
    StartupPrefs {
        remember_last,
        page,
    }
}

/// 写回「记住上次」开关。返回 `true` = 真的写了盘（值没变 / 没路径 / 写不进都 `false`）。
pub(crate) fn write_remember(path: Option<&Path>, remember: bool) -> bool {
    let Some(path) = path else {
        diag!("[settings] startup.remember_last={remember} 未落盘（数据根解析不出来）");
        return false;
    };
    let mut store = SettingStore::load(path, launcher_schema());
    if store.doc().effective_bool(KEY_STARTUP_REMEMBER) == Some(remember) {
        return false;
    }
    let result = store
        .set(KEY_STARTUP_REMEMBER, remember.into())
        .and_then(|()| store.save());
    report(KEY_STARTUP_REMEMBER, remember.to_string().as_str(), result)
}

/// 写回启动页 slug。返回 `true` = 真的写了盘。
pub(crate) fn write_page(path: Option<&Path>, page: Screen) -> bool {
    let Some(path) = path else {
        diag!(
            "[settings] startup.page={} 未落盘（数据根解析不出来）",
            page.slug()
        );
        return false;
    };
    let mut store = SettingStore::load(path, launcher_schema());
    if store.doc().effective_str(KEY_STARTUP_PAGE) == Some(page.slug()) {
        return false;
    }
    let result = store
        .set(KEY_STARTUP_PAGE, page.slug().to_owned().into())
        .and_then(|()| store.save());
    report(KEY_STARTUP_PAGE, page.slug(), result)
}

fn report<T: std::fmt::Display>(key: &str, value: &str, result: Result<SaveOutcome, T>) -> bool {
    match result {
        Ok(SaveOutcome::Saved(_)) => true,
        Ok(SaveOutcome::Skipped(reason)) => {
            diag!("[settings] {key}={value} 未落盘：{reason:?}");
            false
        }
        Err(error) => {
            diag!("[settings] {key}={value} 写入失败：{error}");
            false
        }
    }
}

/// 一页的 chip 文案（复用导航轨 / 内容页既有 key，不新增译名）。
fn page_label(page: Screen) -> Key {
    match page {
        Screen::Instances => Key::NavInstances,
        Screen::Download => Key::NavDownload,
        Screen::Content => Key::ContentTitle,
        Screen::Logs => Key::NavLogs,
        Screen::Settings => Key::NavSettings,
    }
}

/// 本线消息口包装（`GroupMessage::LanguageAppearance`）。
fn msg(message: language_appearance::Message) -> PageMessage {
    PageMessage::Settings(crate::pages::settings::GroupMessage::LanguageAppearance(
        message,
    ))
}

/// 启动页一行：标题 + 当前页回显 + 「记住上次」开关 + 5 枚互斥 chip + 一句说明。
pub(super) fn view<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    prefs: StartupPrefs,
    forced: Option<Interaction>,
) -> Element<'a, PageMessage> {
    let head = row![
        container(frame::text_role(
            ui,
            TypeRole::BodyMedium,
            false,
            catalog.text(Key::SettingsStartupPage),
            ui.color(Role::OnSurface),
        ))
        .width(Length::Fill)
        .align_y(Alignment::Center),
        frame::text_role(
            ui,
            TypeRole::LabelLarge,
            true,
            catalog.text(page_label(prefs.page)),
            ui.color(super::VALUE_ECHO),
        ),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let remember = switch(
        ui,
        Switch::new(
            catalog.text(Key::SettingsStartupRemember),
            prefs.remember_last,
            msg(language_appearance::Message::RememberLast(
                !prefs.remember_last,
            )),
        ),
    );

    let chips = row(PAGES
        .iter()
        .map(|page| {
            let press = (!prefs.remember_last)
                .then(|| msg(language_appearance::Message::StartupPage(*page)));
            theme::choice_chip_opt(
                ui,
                catalog.text(page_label(*page)),
                *page == prefs.page,
                press,
                forced,
            )
        })
        .collect::<Vec<_>>())
    .spacing(ui.space(Space::X1))
    .align_y(Alignment::Center);

    column![
        head,
        remember,
        chips,
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsStartupHint),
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
        let dir =
            std::env::temp_dir().join(format!("ull-m740-startup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir.join("launcher.json")
    }

    /// 词表顺序与 core 的 `STARTUP_PAGES` 逐项相同（slug 是磁盘契约）。
    #[test]
    fn chip_order_matches_the_schema_word_list() {
        let slugs: Vec<&str> = PAGES.iter().map(|page| page.slug()).collect();
        assert_eq!(slugs, unlucky_core::setting::keys::ui::STARTUP_PAGES);
    }

    /// 出厂 / 缺键 / 无路径都读成 `false` + 实例页。
    #[test]
    fn a_missing_key_reads_as_the_factory_startup() {
        let path = temp_path("missing");
        let factory = StartupPrefs::default();
        assert_eq!(read(Some(&path)), factory);
        assert_eq!(read(None), factory);
        assert_eq!(
            (factory.remember_last, factory.page),
            (false, Screen::Instances)
        );
    }

    /// 两键分别落盘并读回；重复写同值不产生第二次写盘。
    #[test]
    fn remember_and_page_round_trip() {
        let path = temp_path("roundtrip");
        assert!(write_remember(Some(&path), true));
        assert!(write_page(Some(&path), Screen::Logs));
        let prefs = read(Some(&path));
        assert!(prefs.remember_last);
        assert_eq!(prefs.page, Screen::Logs);
        assert!(!write_remember(Some(&path), true), "同值不重写");
        assert!(!write_page(Some(&path), Screen::Logs), "同值不重写");
        assert!(!write_remember(None, true), "无路径不 panic");
        assert!(!write_page(None, Screen::Logs), "无路径不 panic");
    }

    /// 非法 / 过期 slug（如 `accounts`、`detail:abc`）回落实例页；坏类型回落出厂值。
    #[test]
    fn an_illegal_slug_falls_back_to_instances() {
        let path = temp_path("illegal");
        std::fs::write(&path, br#"{"ui":{"startup":{"page":"detail:gone"}}}"#).expect("写坏值");
        let prefs = read(Some(&path));
        assert_eq!(prefs.page, Screen::Instances, "非法 slug 必须回落实例页");
        assert!(!prefs.remember_last);

        std::fs::write(
            &path,
            br#"{"ui":{"startup":{"page":"accounts","remember_last":"yes"}}}"#,
        )
        .expect("写坏值");
        let prefs = read(Some(&path));
        assert_eq!(
            prefs.page,
            Screen::Instances,
            "非 Screen 页（accounts）也不许当选"
        );
        assert!(!prefs.remember_last, "坏 bool 回落 false");
    }
}
