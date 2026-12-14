//! M735：CurseForge Key 行的**控件树断言**（截图通道在本机挂起时，这是「页面真的画了这一行」的证据）。
//!
//! `Element` 没有内省接口，但 `marker::tagged` 把标题 / 说明那串字挂进了 `Tree::state`（M477 的
//! 取证装置）。于是「渲染器真的用了这一行的码」「已配置 / 未配置换了句子」都能从真控件树读回来。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：`rows.rs` 没接 `SettingControl::Secret`（编译期就红，穷尽 match）；标题 / 说明码
//!   认不出（迁移行 prose 为空 ⇒ 画空）；两档状态说明被写成同一条；切换语言后仍画中文。
//! - **抓不住**：输入框是不是密码式（`Field::secure` 是组件层的事）、保存 / 清除两颗按钮的排版
//!   （按钮文案不进 marker；截图通道在本机挂起，见报告）。

use unlucky_i18n::{Key, Lang};
use unlucky_presenter::dto::{SettingGroupView, SettingRowView};

use super::painted;
use crate::pages::layout::source;

/// 一份只有 Key 行的下载组快照（形状照 presenter 的 `host::settings::download::group`）。
fn key_only(configured: bool) -> Vec<SettingGroupView> {
    let hint = if configured {
        SettingRowView::CODE_CF_KEY_SAVED
    } else {
        SettingRowView::CODE_CF_KEY_MISSING
    };
    vec![SettingGroupView::new("download", "")
        .keyed(SettingRowView::CODE_GROUP_TITLE)
        .with(
            SettingRowView::secret(
                unlucky_core::setting::keys::online::CURSEFORGE_API_KEY,
                "",
                "",
                configured,
            )
            .keyed(SettingRowView::CODE_CF_KEY_LABEL, hint),
        )]
}

/// 两档状态 + 两套语言：标题与说明都必须来自目录，且**换档换句**。
///
/// 抓得住：① 两档说明被写成同一条码（`configured` 不参与选码）；② 说明码漏接线（画空——迁移行的
/// prose 是空串）；③ 英文界面漏中文（这里断的是「求出来的就是英文目录那一句」）。
/// 抓不住：`value_text` 是否为空（那由 presenter / app 两侧的用例守，本层看不到输入框的值）。
#[test]
fn a_secret_row_paints_its_label_and_state_hint_in_both_languages() {
    for lang in Lang::ALL {
        let catalog = lang.catalog();
        let label = catalog.text(Key::SettingsOnlineCfKeyLabel);
        let missing = catalog.text(Key::SettingsOnlineCfKeyMissing);
        let saved = catalog.text(Key::SettingsOnlineCfKeySaved);

        let absent = painted(&key_only(false), *lang);
        assert!(
            absent.iter().any(|text| text == label),
            "{}：标题没进控件树：{absent:?}",
            lang.tag()
        );
        assert!(
            absent.iter().any(|text| text == missing),
            "{}：未配置的说明没进控件树：{absent:?}",
            lang.tag()
        );
        assert!(
            !absent.iter().any(|text| text == saved),
            "{}：未配置时不许画「已保存」：{absent:?}",
            lang.tag()
        );

        let present = painted(&key_only(true), *lang);
        assert!(
            present.iter().any(|text| text == saved),
            "{}：已配置的说明没进控件树：{present:?}",
            lang.tag()
        );
        assert!(
            !present.iter().any(|text| text == missing),
            "{}：已配置时不许画「未配置」：{present:?}",
            lang.tag()
        );
    }
}

/// **掩码是契约**：密码框那一条链必须带 `.secure(true)`，而且值只来自草稿。
///
/// `Element` 读不回 `secure` 这一位（`text_input` 的私有状态），所以这条走源码结构断言
/// （范式同 `pages/settings/tests/card_geometry.rs`）。`code_text` 会剥掉注释——把
/// `.secure(true)` 注释掉留个字符串骗不过去。
///
/// 抓得住：把 `.secure(true)` 换成 `.secure(false)` / 删掉（截图通道在本机挂起时，这是
/// 「界面不回显明文」唯一可执行的判据）；把输入框的值接回 `item.value_text`（那就成了
/// 「快照带着 Key 回显」）。
/// 抓不住：像素上圆点画得对不对（截图的事，见报告「未出图」）。
#[test]
fn the_secret_field_is_secure_and_reads_only_the_draft() {
    const ROWS: &str = include_str!("../rows.rs");
    // 起点必须带上 `secret_text()`：`rows.rs` 里还有普通 text 行的 `let field = Field::new(`，
    // 从那里切会拿到那一条（不是本行）。
    let field = source::code_text(source::statement(
        ROWS,
        "let field = Field::new(drafts.secret_text())",
    ));

    assert!(
        field.contains(".secure(true)"),
        "Key 行的输入框必须是密码式（明文上屏 = UI 侧凭据泄漏）：\n{field}"
    );
    assert!(
        field.contains("drafts.secret_text()"),
        "输入框的值只许来自页面内存的草稿（文件里的 Key 不回显）：\n{field}"
    );
    assert!(
        !field.contains("value_text"),
        "输入框不许读快照里的 `value_text`（那是值进 DTO 的那条路）：\n{field}"
    );
}
