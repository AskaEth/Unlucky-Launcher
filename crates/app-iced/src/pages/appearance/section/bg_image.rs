//! 外观分组第 ④ ⑤ ⑥ ⑦ ⑧ ⑨ 段：**背景图**——开关、路径、诊断、填充档、暗化强度、预模糊；
//! 外加第 ⑩ 段「背景修饰色块」（M603：没设背景图时的替代背景，紧跟开关）。
//!
//! 这几段挤在一起是因为它们读同一份 `bg_*` 状态，而且**诊断必须紧贴控件**（复审 r1 P2-3：
//! 读盘失败 / CPU 降级 / 配色回落这些提示落在折叠线以下等于没提示）。
//!
//! ⑨ 预模糊（M466）排在 ⑧ 暗化之后，因为它改的是**图源**：填充、暗化、面板 α 都是在糊完之后
//! 叠上去的层（`picture::layer` 的顺序就是这条），所以它读起来该在最后。

use iced::widget::column;
use iced::{Element, Length};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_i18n::catalog::Key;
use unlucky_i18n::Lang;
use unlucky_presenter::prefs::BgFill;

use crate::app::components::inputs::{slider, text_field, Field, Slider};
use crate::app::components::interaction::Interaction;
use crate::pages::Message;
use crate::theme::Ui;

use super::super::background::{self, BG_DIM_MAX};
use super::super::palette;
use super::super::state::State;
use super::super::Change;
use super::{choice, choice_row, fixed2, label, note_line, slider_row, t, tr, tr_note};

/// 把 ④ 开关、⑤ 路径、⑥ 诊断、⑦ 填充、⑧ 暗化、⑨ 预模糊按视觉顺序推进 `rows`。
pub(super) fn push<'a>(
    ui: &'a Ui,
    state: &'a State,
    lang: Lang,
    forced: Option<Interaction>,
    rows: &mut Vec<Element<'a, Message>>,
) {
    // ④ 背景图开关
    rows.push(choice_row(
        ui,
        t(Key::SettingsAppearanceBackgroundImage, lang),
        vec![
            choice(
                ui,
                t(Key::SettingsAppearanceOff, lang),
                !state.bg_enabled,
                Change::BgEnabled(false),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceOn, lang),
                state.bg_enabled,
                Change::BgEnabled(true),
                forced,
            ),
        ],
    ));

    // ⑩ 背景修饰色块（M603）：背景图的**替代品**——没设背景图时按主题配色铺两层软光斑。
    // 放在 ④ 正下方而不是排在 ⑨ 后面：它和「用不用背景图」是同一件事的两条路，隔开五段控件
    // 就会被读成另一个功能。开关关掉 / 设了背景图 / 整窗半透明时它自动不生效（判据在
    // `background::blobs::should_paint`），说明句只写这三个前提，不解释实现。
    rows.push(choice_row(
        ui,
        t(Key::SettingsAppearanceDecorBlobs, lang),
        vec![
            choice(
                ui,
                t(Key::SettingsAppearanceOff, lang),
                !state.decor_blobs,
                Change::DecorBlobs(false),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceOn, lang),
                state.decor_blobs,
                Change::DecorBlobs(true),
                forced,
            ),
        ],
    ));
    rows.push(note_line(
        ui,
        t(Key::SettingsAppearanceDecorBlobsHint, lang),
        ui.color(Role::OnSurfaceVariant),
    ));

    // ⑤ 路径（文本框：受控，输入即生效）
    let path_field: Element<'a, Message> = text_field(
        ui,
        Field::new(&state.bg_path)
            .label(t(Key::SettingsAppearanceImagePath, lang))
            .placeholder("D:/Pictures/background.png"),
        |value| Message::Appearance(Change::BgImage(value)),
    );
    rows.push(
        column![
            label(ui, t(Key::SettingsAppearanceImagePath, lang)),
            path_field
        ]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into(),
    );

    // ⑥ 诊断（读盘失败 / 配色回落）——**不许静默**，且必须在**首屏可见处**
    // （复审 r1 P2-3：文案落在折叠线以下等于没提示）。位置就在背景图那两行的紧下方。
    //
    // CPU 档的「面板/玻璃被强制」那句**不在这里**：它是张卡级状态，挂在被禁用的面板滑块旁边
    // （`panel.rs` 的 `PanelOpacityForcedHint`），一屏只出现一次（M180 复审 P2-1）。
    for note in state.diagnostics() {
        let text = tr_note(lang, note);
        rows.push(note_line(ui, &text, ui.color(Role::Error)));
    }
    if let Some(note) = state
        .image()
        .and_then(|image| background::small_tile_note(image, state.bg_fill))
    {
        let text = tr_note(lang, &note);
        rows.push(note_line(ui, &text, ui.color(Role::OnSurfaceVariant)));
    }
    if let Some(key) = state.palette_note() {
        rows.push(note_line(
            ui,
            t(key, lang),
            ui.color(Role::OnSurfaceVariant),
        ));
    }
    // 生效的配色层级：显示的是**回落之后真正生效**的那一级（与底部「配色来源」里用户选的那一档
    // 不一定相同）。码值 → 已有的三条档位 key（不新增平行词表），所以中文界面也读得懂。
    let level = tr(
        lang,
        Key::SettingsAppearancePaletteLevel,
        &[("level", t(palette::level_key(state.palette_level()), lang))],
    );
    rows.push(note_line(ui, &level, ui.color(Role::OnSurfaceVariant)));

    // ⑦ 填充
    rows.push(choice_row(
        ui,
        t(Key::SettingsAppearanceBgFill, lang),
        vec![
            choice(
                ui,
                t(Key::SettingsAppearanceBgFillCover, lang),
                state.bg_fill == BgFill::Cover,
                Change::BgFill(BgFill::Cover),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceBgFillContain, lang),
                state.bg_fill == BgFill::Contain,
                Change::BgFill(BgFill::Contain),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceBgFillTile, lang),
                state.bg_fill == BgFill::Tile,
                Change::BgFill(BgFill::Tile),
                forced,
            ),
        ],
    ));

    // ⑧ 暗化
    rows.push(slider_row(
        ui,
        t(Key::SettingsAppearanceBgDim, lang),
        format!("{:.0}%", state.bg_dim * 100.0),
        tr(
            lang,
            Key::SettingsAppearanceBgDimHint,
            &[("max", &fixed2(BG_DIM_MAX))],
        ),
        state.bg_dim > 0.0,
        slider(
            Slider::new(ui, state.bg_dim / BG_DIM_MAX)
                .on_change(|fraction| Message::Appearance(Change::BgDim(fraction * BG_DIM_MAX))),
        ),
    ));

    // ⑨ 预模糊（M466）：壁纸先用一张糊过的副本画。**它不改变「糊的是什么」**——糊的是那张图本身，
    // 不是面板背后的像素（形态 A 的边界，见 `picture.rs` 模块文档），所以这一行的说明必须把
    // 「面板 / 空隙一起糊」写清楚，而不是让人以为开了就有真 backdrop blur。
    rows.push(choice_row(
        ui,
        t(Key::SettingsAppearanceBgBlur, lang),
        vec![
            choice(
                ui,
                t(Key::SettingsAppearanceOff, lang),
                !state.bg_blur,
                Change::BgBlur(false),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceOn, lang),
                state.bg_blur,
                Change::BgBlur(true),
                forced,
            ),
        ],
    ));
    rows.push(note_line(
        ui,
        t(Key::SettingsAppearanceBgBlurHint, lang),
        ui.color(Role::OnSurfaceVariant),
    ));
}
