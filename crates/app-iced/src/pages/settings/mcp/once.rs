//! 「只这一次」的**回执块**（M483，从 `mcp/rows.rs` 拆出：那个文件到 400 行硬线了）。
//!
//! 三态：有一次性明文（画明文 + 「离开就没了」）、上一次写盘失败（画一句失败文案）、都没有（不画）。
//! 明文从 `mcp::State::once`（`token::Secret`，`Debug` 掩码）来，**这里是唯一的明文上屏点**；
//! 用 `PrimaryContainer` 底 + 描边把它从六行设置里拎出来——它是一张**回执**，不是第七行配置。
//!
//! 另外挂一个**取证种子**（`ULL_MCP_TOKEN_ONCE`）：截图通道只画一帧、点不了按钮，而这一块的全部意义
//! 恰好是「点完那一刻长什么样」。种子的 gating 与 `ULL_AI_STATE` / `ULL_JAVA_STATE` 同一档
//! （只在截图通道生效），理由见 [`evidence_seed`]。

use iced::widget::text::{LineHeight, Text, Wrapping};
use iced::widget::{column, container, row};
use iced::{Alignment, Background, Element, Length, Pixels};

use unlucky_design::color::Role;
use unlucky_design::icons::IconKind;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};

use crate::pages::frame::{glyph_box, text_role_owned, ICON_SMALL_PX};
use crate::pages::settings::ai::keys::SettingFailure;
use crate::pages::Message as PageMessage;
use crate::theme::Ui;

use super::State;

/// 「只这一次」面板（M483）：生成成功后把明文**当场**画出来，外加一句「离开就没了」。
///
/// - `Some(Some(secret))`（状态里有明文）⇒ 画明文 + `SettingsMcpTokenOnceTitle` / `…OnceBody`；
/// - 上一次写盘失败 ⇒ 画那一句失败文案（`SettingsMcpTokenFailed`，错误色）。
///
/// **面板是唯一的明文上屏点**：明文从 `State::once`（`token::Secret`）来，`Debug` 掩码，
/// 离开本组即被 `State::clear_one_time` 清掉。用 `PrimaryContainer` 底 + 描边把它从六行设置里拎出来
/// ——它是一张**回执**，不是一行配置。
pub(super) fn once_panel<'a>(
    ui: &'a Ui,
    state: &'a State,
    catalog: Catalog,
) -> Option<Element<'a, PageMessage>> {
    if let Some(secret) = state.one_time() {
        return Some(plaintext_panel(ui, secret.expose(), catalog));
    }
    // 取证种子（D30）：`ULL_MCP_TOKEN_FAILED=1` 时真发起一次写，把失败面板画出来（见
    // `token::evidence_failure`）。只在截图通道生效，产品路径逐像素不变。
    // 类型标注是必须的：`evidence_failure` 给的是 `&'static SettingFailure`（M485：不再是
    // `&'static str`），直接 `or_else` 会把 `Option` 的类型推成 `'static`，于是 `ui` 的借用被判
    // 「逃出函数」（E0521）。标到 `&SettingFailure` 之后，两边都按方差收到本函数的生命周期上。
    let failure: Option<&SettingFailure> = match state.token_failure() {
        Some(reason) => Some(reason),
        None => super::token::evidence_failure(),
    };
    if let Some(failure) = failure {
        return Some(failure_panel(ui, catalog, failure));
    }
    // 取证种子（D30）：只在这一个环境变量存在时生效，产品路径逐像素不变（理由见 [`evidence_seed`]）。
    evidence_seed().map(|seed| plaintext_panel(ui, seed, catalog))
}

/// 「只这一次」面板：标题 + **明文** + 「离开就没了」。
fn plaintext_panel<'a>(ui: &'a Ui, secret: &str, catalog: Catalog) -> Element<'a, PageMessage> {
    let title = text_role_owned(
        ui,
        TypeRole::BodyMedium,
        true,
        catalog.text(Key::SettingsMcpTokenOnceTitle).to_string(),
        ui.color(Role::OnPrimaryContainer),
    );
    // 令牌是 64 位十六进制、中间没有空白 ⇒ 默认的按词折行根本不换行，直接横向裁掉（实测第一版截图
    // 就只看见前 40 来个字符）。这里按**字形**折行（`Wrapping::Glyph`），整串都在，抄得下来。
    let style = ui.emphasized(TypeRole::BodyMedium);
    let token: Element<'a, PageMessage> = Text::new(secret.to_string())
        .size(style.size_px)
        .line_height(LineHeight::Absolute(Pixels(style.line_height_px)))
        .font(ui.font_of(style))
        .color(ui.color(Role::OnPrimaryContainer))
        .wrapping(Wrapping::Glyph)
        .width(Length::Fill)
        .into();
    let body = text_role_owned(
        ui,
        TypeRole::BodySmall,
        false,
        catalog.text(Key::SettingsMcpTokenOnceBody).to_string(),
        ui.color(Role::OnPrimaryContainer),
    );
    panel(
        ui,
        column![
            row![
                glyph_box(
                    IconKind::Warn,
                    ui.color(Role::OnPrimaryContainer),
                    ICON_SMALL_PX
                ),
                title
            ]
            .spacing(ui.space(Space::X1))
            .align_y(Alignment::Center),
            token,
            body,
        ]
        .spacing(ui.space(Space::X1))
        .into(),
    )
}

/// 写盘失败的回执（一句错误色文案 + 错误图标）。
///
/// M485：`failure` 是 `token::write` / `token::generate` 交的 [`SettingFailure`]（码 / 原文 / args
/// 三段），句子由目录按语言现求——与助手页的保存回执同一条通道（`ai::keys::reason`）。认不出的码画
/// `core` 的原文：错误场景画白比画中文更糟，这条与设置行「认不出画空」不同（差别写在 `ai/keys.rs`
/// 的模块头）。
fn failure_panel<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    failure: &SettingFailure,
) -> Element<'a, PageMessage> {
    let sentence = crate::pages::settings::ai::keys::reason(catalog, failure);
    let text = text_role_owned(
        ui,
        TypeRole::BodySmall,
        false,
        catalog.render(
            Key::SettingsMcpTokenFailed,
            &[("reason", sentence.as_str())],
        ),
        ui.color(Role::Error),
    );
    panel(
        ui,
        row![
            glyph_box(IconKind::Error, ui.color(Role::Error), ICON_SMALL_PX),
            text
        ]
        .spacing(ui.space(Space::X1))
        .align_y(Alignment::Center)
        .into(),
    )
}

/// **取证种子（D30）**：`ULL_MCP_TOKEN_ONCE=<令牌>` 让「只这一次」面板在首帧就画出那份明文。
///
/// 为什么需要它：截图通道**只画一帧**（`--screenshot` 出图即退），点不了「生成新令牌」按钮，而这一块
/// 的全部意义恰好是「点完那一刻长什么样」。
///
/// ## 与 `ULL_AI_STATE` / `ULL_JAVA_STATE` 同一档
///
/// 那两个种子的读取点在 app 层，外面套着 `options.screenshot.is_some()`——也就是**只在截图通道生效**
/// （发布构建里也一样：不带 `--screenshot` 时绝不生效）。本文件在视图层，拿不到 `Options`，所以照同一条
/// 判据自己判一次：进程命令行里必须有 `--screenshot`（`cli.rs` 认 `--screenshot <path>` 与
/// `--screenshot=<path>` 两种写法）。**只读显示**：种子不改 store、不影响令牌行的掩码（掩码永远按
/// store 里的真值算），没设这两个条件时返回 `None` ⇒ 产品路径逐像素不变。
pub(super) fn evidence_seed() -> Option<&'static str> {
    static SEED: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| {
        if !screenshot_channel() {
            return None;
        }
        std::env::var("ULL_MCP_TOKEN_ONCE")
            .ok()
            .filter(|value| !value.trim().is_empty())
    });
    SEED.as_deref()
}

/// 这一次进程是不是**截图通道**（命令行里有 `--screenshot`）。
pub(super) fn screenshot_channel() -> bool {
    std::env::args().any(|arg| arg == "--screenshot" || arg.starts_with("--screenshot="))
}

/// 面板外壳：`PrimaryContainer` 底 + 卡片圆角 + 描边（不是 `frame::card` 的卡片层，理由见
/// [`once_panel`] 的文档）。
fn panel<'a>(ui: &'a Ui, content: Element<'a, PageMessage>) -> Element<'a, PageMessage> {
    let shape = ui.card_shape();
    container(content)
        .width(Length::Fill)
        .padding(ui.metrics().card_padding)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(ui.color(Role::PrimaryContainer))),
            border: ui.outlined(shape),
            ..container::Style::default()
        })
        .into()
}
