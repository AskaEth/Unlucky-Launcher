//! 保存按钮下面那几句回执 / 被拒原因（M488；M501 拆出这一格是为了行数）。
//!
//! ## 为什么在这里而不在 `data.rs`
//!
//! `data.rs` 加完 M501 的钉根只读（一行说明 + 三个控件的禁用分支 + 回执条件）就贴到 400 行硬线。
//! 搬出来的这两支是**纯文本函数**：它们只读 [`View`] 与目录，不碰磁盘、不碰控件几何，搬走零行为
//! 变化（[`reason_text`] 原样，[`receipt`] 只多了 M501 那一条钉根判定）。
//!
//! ## 钉根（`--data-dir`）下**不说**「下次启动生效」（M501）
//!
//! 那句 [`Key::SettingsDataSavedRestart`] 只在「文件里的选择会决定下次启动落哪个根」时才是真话。
//! 钉根时启动解析走 `portable_data(X)`：模式硬写 `Portable`、根只认 `X` ⇒ 文件里那两个键
//! **永远不生效**，这句话恒假。所以钉根下这一支一个字都不说（`View::pinned`），而不是换一句更软的
//! 说明——没发生的事没有「回执」可给。

use unlucky_core::setting::store::SkipReason;
use unlucky_i18n::catalog::{Catalog, Key};

use super::super::data_state::View;
use super::super::data_store::Refusal;

/// 保存按钮下面那几句回执（空 = 什么都不说）。
///
/// 优先级：**被拒** > 已保存（重启才生效）> 有未保存的改动。三种互斥。
///
/// 已保存那一档最多**两句**（M488 复审 P2-1）：第一句说「下次启动生效」，换了数据根时第二句说
/// 「旧目录里的实例与配置**不会自动搬过去**，仍在 `{old}`」——否则用户下次启动看到一个空数据根，
/// 会以为自己的实例和账号丢了（它们确实还在旧根里）。
///
/// M490：这第二句下面紧接着就是**下一步动作**（`migrate::view::block`：「看一下要复制什么」→
/// 「复制这些文件」）。警告与动作挨在一起，用户不用自己去找「那怎么办」。
/// `{old}` 取的是本进程**解析出来的**启动器数据目录（`View::old_home`），不是手拼的字符串。
///
/// M501：钉根（[`View::pinned`]）下**没有**「已保存」这一档——那句「下次启动生效」在钉根下恒假，
/// 而且钉根时保存按钮恒禁用（`data_state::State::set_mode` / `set_root` 也收不下改动）
/// ⇒ 这里落到最后一支（`dirty` 恒 `false`），回执为空。
///
/// 可见性是 `pub(crate)` 而不是 `pub(super)`：`data.rs` 用 `pub(super) use` 把它端到 `data::receipt`
/// （`data_state/tests.rs` 从**兄弟**模块取这条路），而 Rust 不允许把 `pub(super)` 的东西再往外
/// 端一级。
#[must_use]
pub(crate) fn receipt(catalog: &Catalog, state: &View) -> Vec<String> {
    if let Some(refusal) = &state.refusal {
        return match refusal {
            // 没有设置文件这件事本身就是整句话，套「未保存：…」会变成两个冒号。
            Refusal::NoStorage => vec![catalog.text(Key::SettingsDataNoStorage).to_string()],
            other => vec![catalog.render(
                Key::SettingsJavaRefused,
                &[("reason", &reason_text(catalog, other))],
            )],
        };
    }
    if state.saved && !state.pinned {
        let mut lines = vec![catalog.text(Key::SettingsDataSavedRestart).to_string()];
        if state.moved {
            if let Some(old) = &state.old_home {
                lines.push(catalog.render(
                    Key::SettingsDataSavedOldRoot,
                    &[("old", &old.display().to_string())],
                ));
            }
        }
        return lines;
    }
    state
        .dirty
        .then(|| catalog.text(Key::SettingsDataUnsaved).to_string())
        .into_iter()
        .collect()
}

/// 拒绝原因 → 一句人话（**每条都说清下一步**，不说「非法路径」这种等于没说的话）。
///
/// 返回 owned：`SettingFailure` 那一支要按语言**现求**（`ai/keys.rs` 的码表），求出来是 `String`。
///
/// `pub(super)`（= `data` 可见）：`data/tests.rs` 直接喂 [`Refusal`] 查这几句，不再经 `receipt`。
pub(super) fn reason_text(catalog: &Catalog, refusal: &Refusal) -> String {
    match refusal {
        Refusal::RootEmpty => catalog.text(Key::SettingsDataReasonRootEmpty).to_string(),
        Refusal::RootRelative => catalog
            .text(Key::SettingsDataReasonRootRelative)
            .to_string(),
        Refusal::RootMissing => catalog.text(Key::SettingsDataReasonRootMissing).to_string(),
        Refusal::RootNotDir => catalog.text(Key::SettingsDataReasonRootNotDir).to_string(),
        Refusal::Skip(reason) => catalog
            .text(match reason {
                SkipReason::NotDirty => Key::SettingsJavaSkipNotDirty,
                SkipReason::ReadOnly => Key::SettingsJavaSkipReadOnly,
                SkipReason::Unreadable => Key::SettingsJavaSkipUnreadable,
            })
            .to_string(),
        // 设置层的失败（码 + args）：走 M484 建的那张共用码表，英文界面不会冒出 core 的中文原文。
        Refusal::Setting(failure) => crate::pages::settings::ai::keys::reason(*catalog, failure),
        Refusal::NoStorage => catalog.text(Key::SettingsDataNoStorage).to_string(),
    }
}
