//! 设置页「MCP server」分组（M397 从 `host/settings.rs` 整段搬来，函数体逐字不动）。
//!
//! ## M479：这一段的文案是**码 + 参数**（形状照 M477 的下载段）
//!
//! 句子在 `catalog/settings/ai.rs` 的 `SettingsMcpRow*` 那一块（MCP server 是**助手的对外面**，
//! 所以与助手同域；`catalog/settings/` 里没有单独的 mcp 文件，新建域要动 `catalog.rs` 的装配链，
//! 那条禁令在任务书上）。**本段没有 args**：端口只进 `agent.mcp.port` 那一行的 `value_text` 与地址行的
//! `value_text`（都是数据），句子不带会说话的数——说明里再抄一遍 URL 就是同一串字画两遍
//! （M479 r1 复审 P2-3 第 1 条）。
//!
//! ## ⚠️ 这一组今天**没有渲染器**
//!
//! iced 设置页的六组（`registry::GROUPS`：General / Appearance / Java / Downloads / Updates /
//! Assistant）里**没有 MCP**，它只有一个 presenter 快照 + 退役 Slint 树的画法。所以本段是**还债**，
//! 不是用户可见改善；「MCP 无入口」这件事在 M479 报告的截图一节里单独交代。
//!
//! ## M483：令牌行 + 「生成新令牌」动作行
//!
//! 用户要真用得起来，还差「拿得到令牌」这一步。M482 把入口接上之后这里补两行：
//!
//! | 行 | `SettingControl` | 值 | 说明（码 + args） |
//! |---|---|---|---|
//! | `agent.mcp.token` | `Text`（可写：粘贴自己的令牌） | **空串** | `…token.configured`（`{chars}`）/ `…token.missing` |
//! | `mcp.action.generate_token` | `Action` | — | 「只显示一次」那句 |
//!
//! **令牌的明文永远不进这一层**（本 mission 最重的一条边界）：这里只读它的**字符数**（`key_chars`，
//! 先例原在 `ai.rs`，M520 删掉那一组之后只剩本文件）。生成 / 落盘 / 「显示一次」全在 iced 的设置页
//! （`pages/settings/mcp/token.rs`）——那是明文唯一允许存在的地方（页面内存），且 `Debug` 掩码。
//!
//! **为什么掩码句子在 `description_key` 而不是 `value_text`**：`Text` 行的 `value_text` 是**输入框
//! 里的文本**，放「已配置（N 个字符）」这种句子会同时坏三件事——①它是中文散文，英文界面会漏中文
//! （本段的契约 (a) 要求行文本零 CJK）；②它会被用户当成可编辑内容；③助手页的 `ai.api_key` 行
//! （M479 r1 复审 P2-3 第 2 条）已经把「字符数进说明、值留空」定成了同类行的口径。
//!
//! **不提供「随时揭示」**：那要求 presenter 把令牌**值**回传给 UI，等于把秘密送进
//! `SettingRowView` → `CoreEvent::SettingsChanged` → JSONL / 日志这一整条可序列化面。
//! 所以形状只能是「生成 → 当场显示一次」（页面内存），离开本组即丢（`mcp::State::clear_one_time`）。

use crate::dto::{SettingGroupView, SettingRowView};

use super::super::env::HostEnv;
use super::{flag, int, text};

/// 本段的稳定码（理由见 `java.rs` 的同名模块：这几段没有 UI 消费者，码串就是契约）。
mod codes {
    pub(super) const TITLE: &str = "settings.mcp.title";
    pub(super) const ENABLED_LABEL: &str = "settings.mcp.row.enabled.label";
    pub(super) const ENABLED_HINT: &str = "settings.mcp.row.enabled.hint";
    pub(super) const PORT_LABEL: &str = "settings.mcp.row.port.label";
    pub(super) const PORT_HINT: &str = "settings.mcp.row.port.hint";
    pub(super) const ALLOW_WRITE_LABEL: &str = "settings.mcp.row.allow_write.label";
    pub(super) const ALLOW_WRITE_HINT: &str = "settings.mcp.row.allow_write.hint";
    pub(super) const ADDRESS_LABEL: &str = "settings.mcp.row.address.label";
    pub(super) const ADDRESS_HINT: &str = "settings.mcp.row.address.hint";
    pub(super) const TOKEN_LABEL: &str = "settings.mcp.row.token.label";
    pub(super) const TOKEN_CONFIGURED: &str = "settings.mcp.row.token.configured";
    pub(super) const TOKEN_MISSING: &str = "settings.mcp.row.token.missing";
    pub(super) const TOKEN_GENERATE_LABEL: &str = "settings.mcp.row.token.generate.label";
    pub(super) const TOKEN_GENERATE_HINT: &str = "settings.mcp.row.token.generate.hint";
}

/// 「生成新令牌」的动作键（M483）。UI 侧照抄一份（`pages/settings/mcp/mod.rs`），与下载段的
/// `download.action.detect_region` 同一条形状：`action` 段说明它**不是** schema 键
/// （`core::setting::keys` 里没有它，手写进 `launcher.json` 只会被当未知键忽略）。
///
/// 动作本身**不写盘、也不经过 `AppCommand`**：令牌的明文只允许活在设置页内存里，
/// 页面生成后走自己的 `SettingStore`（照 `pages/settings/ai/store.rs` 的先例）。这里只有键串。
const GENERATE_TOKEN_ACTION: &str = "mcp.action.generate_token";

/// 令牌键（写回与读取都认这一个名字；core 的 schema 把它标成 `AiPolicy::locked`——AI 不可写，
/// 设置页可以）。
const TOKEN_KEY: &str = "agent.mcp.token";

/// 本段 `args` 允许出现的名字：只有令牌的**字符数**（令牌的值永远不进 DTO）。
#[cfg(test)]
const ARGS: &[&str] = &["chars"];

/// M39 的对外 MCP server（默认关、默认只读）。
pub(super) fn mcp_group(env: &HostEnv) -> SettingGroupView {
    let port = int(env, "agent.mcp.port", 47_823);
    let address = format!("http://127.0.0.1:{port}/mcp");
    // 令牌只读**长度**（`text(..).trim().chars().count()`，与助手页 `key_chars` 同一口径）：
    // 值出了这个函数就等于进了事件流（理由见文件头）。
    let token_chars = text(env, TOKEN_KEY).trim().chars().count();
    let token_row = if token_chars == 0 {
        SettingRowView::text(TOKEN_KEY, "", "", "").keyed(codes::TOKEN_LABEL, codes::TOKEN_MISSING)
    } else {
        SettingRowView::text(TOKEN_KEY, "", "", "")
            .keyed(codes::TOKEN_LABEL, codes::TOKEN_CONFIGURED)
            .arg("chars", token_chars.to_string())
    };
    SettingGroupView::new("mcp", "")
        .keyed(codes::TITLE)
        .with(
            SettingRowView::toggle(
                "agent.mcp.enabled",
                "",
                "",
                flag(env, "agent.mcp.enabled", false),
            )
            .keyed(codes::ENABLED_LABEL, codes::ENABLED_HINT),
        )
        .with(
            SettingRowView::text("agent.mcp.port", "", "", &port.to_string())
                .keyed(codes::PORT_LABEL, codes::PORT_HINT),
        )
        .with(
            SettingRowView::toggle(
                "agent.mcp.allow_write",
                "",
                "",
                flag(env, "agent.mcp.allow_write", false),
            )
            .keyed(codes::ALLOW_WRITE_LABEL, codes::ALLOW_WRITE_HINT),
        )
        // 值 = 完整 URL（数据，端口已在里面）；说明只说「只绑回环、令牌怎么带」，不再复写 URL。
        .with(
            SettingRowView::read_only("", &address)
                .keyed(codes::ADDRESS_LABEL, codes::ADDRESS_HINT),
        )
        // M483：令牌行（**可写**：用户可粘贴自己的令牌）+ 「生成新令牌」动作行。
        // 令牌行的 `value_text` 恒为空串（掩码句子在说明里，理由见文件头）。
        .with(token_row)
        .with(
            SettingRowView::action(GENERATE_TOKEN_ACTION, "", "", "generate_token")
                .keyed(codes::TOKEN_GENERATE_LABEL, codes::TOKEN_GENERATE_HINT),
        )
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
