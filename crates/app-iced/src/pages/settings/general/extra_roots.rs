//! 设置页「通用 → 游戏目录」一节里的**额外游戏根**（M737）：列出 / 添加 / 删除。
//!
//! ## 为什么是自绘的一节
//!
//! 与「数据目录」一节同因：要画「路径 + 来源 + 删除」，还要一个带错误态的输入框；行模型快照装不下
//! 这些交互。读写与校验在 [`super::extra_roots_store`]，这里只有状态 + 画法。
//!
//! ## 值从哪来
//!
//! [`State::default`] 读一次设置文件（不写、不 panic），之后只有本节的添加 / 删除会改它。
//! 外部（AI / CLI）改了这份配置要重启才看见——与「数据目录」一节同一条时间语义。
//!
//! ## 添加的两道门
//!
//! ①本地校验（[`extra_roots_store::check`]）：空 / 相对 / 不存在 / 不是目录 / 重复；
//! ②写盘（`SettingStore::set + save`）。①不过时**一个字节都不写**，错误句留在输入框下面。

use std::path::PathBuf;

use iced::widget::{column, row};
use iced::{Alignment, Element, Length, Padding};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::buttons::{self, Button};
use crate::app::components::inputs::{text_field, Field, FieldVariant};
use crate::pages::frame::BASE;
use crate::theme::Ui;

use super::extra_roots_store::{self, Problem};

/// 这一节的消息（落在 `app/update/settings/general.rs`）。
///
/// `pub` 而不是 `pub(crate)`：外层 `general::Message` 是 `pub`，而 `private_interfaces` 按类型自身的
/// 声明可见性判（与 `data::Message` 同一条惯例）。模块本身是 `pub(crate)`，crate 外仍旧看不到它。
#[derive(Debug, Clone)]
pub enum Message {
    /// 输入框在改（只改草稿，并清掉上一次的错误）。
    SetDraft(String),
    /// 添加草稿里那一条。
    Add,
    /// 删除一条已配置的根（原文，取自列表）。
    Remove(String),
}

/// 包装成页面消息。
pub(crate) fn msg(message: Message) -> crate::pages::Message {
    crate::pages::Message::Settings(crate::pages::settings::GroupMessage::General(
        super::Message::ExtraRoots(message),
    ))
}

/// 这一节的状态：文件里的列表 + 输入框草稿 + 最近一次被拒的原因。
#[derive(Debug)]
pub struct State {
    config: Option<PathBuf>,
    paths: Vec<String>,
    draft: String,
    problem: Option<Problem>,
}

impl Default for State {
    /// 读一次设置文件（**不写、不 panic**；拿不到就按空列表画）。
    fn default() -> Self {
        Self::fresh()
    }
}

impl State {
    /// 产品路径：本进程真正在读的那份 `launcher.json`。
    fn fresh() -> Self {
        Self::fresh_at(extra_roots_store::process_config())
    }

    /// 可注入版本（用例给临时文件；`None` = 没有设置文件）。
    pub(crate) fn fresh_at(config: Option<PathBuf>) -> Self {
        let paths = extra_roots_store::read(config.as_deref());
        Self {
            config,
            paths,
            draft: String::new(),
            problem: None,
        }
    }

    /// 已配置的额外根（用户写下的原文）。
    pub(crate) fn paths(&self) -> &[String] {
        &self.paths
    }

    /// 输入框的值。
    pub(crate) fn draft(&self) -> &str {
        &self.draft
    }

    /// 最近一次被拒 / 失败的原因。
    pub(crate) fn problem(&self) -> Option<Problem> {
        self.problem
    }

    /// 改输入框（纪律：下一次编辑清掉旧错误）。
    pub(crate) fn set_draft(&mut self, text: String) {
        self.draft = text;
        self.problem = None;
    }

    /// 添加草稿里那一条；成功返回 `true`（调用方据此重扫实例）。
    pub(crate) fn add(&mut self) -> bool {
        let Some(config) = self.config.clone() else {
            self.problem = Some(Problem::Storage);
            return false;
        };
        let path = match extra_roots_store::check(&self.draft, &self.paths) {
            Ok(path) => path,
            Err(problem) => {
                self.problem = Some(problem);
                return false;
            }
        };
        let mut next = self.paths.clone();
        next.push(path.display().to_string());
        match extra_roots_store::save(&config, &next) {
            Ok(paths) => {
                self.paths = paths;
                self.draft.clear();
                self.problem = None;
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }

    /// 删除一条已配置的根（按规范化比较键找，写法不同也能删）；成功返回 `true`。
    pub(crate) fn remove(&mut self, path: &str) -> bool {
        let Some(config) = self.config.clone() else {
            self.problem = Some(Problem::Storage);
            return false;
        };
        let next: Vec<String> = self
            .paths
            .iter()
            .filter(|item| !extra_roots_store::same_root(item, path))
            .cloned()
            .collect();
        if next.len() == self.paths.len() {
            return false;
        }
        match extra_roots_store::save(&config, &next) {
            Ok(paths) => {
                self.paths = paths;
                self.problem = None;
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }
}

/// 被拒原因 → 一句人话（每条都说清下一步）。
pub(crate) fn problem_text(catalog: &Catalog, problem: Problem) -> &'static str {
    catalog.text(match problem {
        Problem::Empty => Key::SettingsExtraRootsErrorEmpty,
        Problem::Relative => Key::SettingsExtraRootsErrorRelative,
        Problem::Missing => Key::SettingsExtraRootsErrorMissing,
        Problem::NotDir => Key::SettingsExtraRootsErrorNotDir,
        Problem::Duplicate => Key::SettingsExtraRootsErrorDuplicate,
        Problem::Storage => Key::SettingsExtraRootsErrorStorage,
    })
}

/// 这一节的正文（外层的 `divider` 由 `general::body` 加）。
pub(super) fn view<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    state: &'a State,
) -> Element<'a, crate::pages::Message> {
    let mut block = column![frame_text(
        ui,
        TypeRole::TitleSmall,
        true,
        catalog.text(Key::SettingsExtraRootsTitle),
        ui.color(Role::OnSurface),
    )]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .padding(Padding::from([ui.space(Space::X2), 0.0]));

    block = block.push(frame_text(
        ui,
        TypeRole::BodySmall,
        false,
        catalog.text(Key::SettingsExtraRootsHint),
        ui.color(Role::OnSurfaceVariant),
    ));

    if state.paths().is_empty() {
        block = block.push(frame_text(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsExtraRootsEmpty),
            ui.color(Role::OnSurfaceVariant),
        ));
    } else {
        for path in state.paths() {
            block = block.push(
                row![
                    frame_text_owned(
                        ui,
                        TypeRole::BodySmall,
                        false,
                        path.clone(),
                        ui.color(Role::OnSurface),
                    ),
                    frame_text(
                        ui,
                        TypeRole::BodySmall,
                        false,
                        catalog.text(Key::InstancesSourceExtra),
                        ui.color(Role::OnSurfaceVariant),
                    ),
                    buttons::text(
                        ui,
                        Button::new(
                            catalog.text(Key::SettingsExtraRootsRemove),
                            msg(Message::Remove(path.clone())),
                        )
                        .base(BASE),
                    ),
                ]
                .spacing(ui.space(Space::X1))
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }
    }

    let mut field = Field::new(state.draft())
        .variant(FieldVariant::Outlined)
        .label(catalog.text(Key::SettingsExtraRootsInputLabel))
        .placeholder(catalog.text(Key::SettingsExtraRootsPlaceholder))
        .supporting(match state.problem() {
            Some(problem) => problem_text(catalog, problem),
            None => catalog.text(Key::SettingsExtraRootsHint),
        })
        .base(BASE);
    if state.problem().is_some() {
        field = field.error();
    }
    block = block.push(text_field(ui, field, |value| msg(Message::SetDraft(value))));
    block = block.push(buttons::filled(
        ui,
        Button::new(catalog.text(Key::SettingsExtraRootsAdd), msg(Message::Add)).base(BASE),
    ));

    block.into()
}

fn frame_text<'a>(
    ui: &'a Ui,
    role: TypeRole,
    bold: bool,
    text: &'a str,
    color: iced::Color,
) -> Element<'a, crate::pages::Message> {
    crate::pages::frame::text_role(ui, role, bold, text, color)
}

fn frame_text_owned<'a>(
    ui: &'a Ui,
    role: TypeRole,
    bold: bool,
    text: String,
    color: iced::Color,
) -> Element<'a, crate::pages::Message> {
    crate::pages::frame::text_role_owned(ui, role, bold, text, color)
}

#[cfg(test)]
#[path = "extra_roots/tests.rs"]
mod tests;
