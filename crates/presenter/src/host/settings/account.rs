//! 账户行为的设置行（M697）：第三方皮肤站的皮肤抓取开关。
//!
//! 为什么不并进 `download` 组：这不是下载调优，读数点也不同（`accounts/refresh.rs`）。设置页
//! 没有「账户」分组（七组是 general / appearance / java / download / update / assistant / mcp），
//! 所以这一组只作为**快照**存在——通用页按 id `account` 取它、把这一行画在「网络/启动行为」
//! 那一节里（理由见 `pages/settings/general.rs` 的 `skin_fetch_row`）。
//!
//! 行的标题 / 说明由通用页直接用目录 key 画（这一组不是快照行渲染器驱动的），所以这里的
//! prose 与 key 都留空；快照只负责**当前值**（`flag`）。

use unlucky_core::setting::keys::account::KEY_SKIN_FETCH;

use crate::dto::{SettingGroupView, SettingRowView};

use super::super::env::HostEnv;
use super::flag;

/// 组 id（通用页按它找这一行）。
pub(super) const GROUP_ID: &str = "account";

/// 账户设置组（今天只有一行开关）。
pub(super) fn group(env: &HostEnv) -> SettingGroupView {
    SettingGroupView::new(GROUP_ID, "").with(SettingRowView::toggle(
        KEY_SKIN_FETCH,
        "",
        "",
        flag(env, KEY_SKIN_FETCH, true),
    ))
}
