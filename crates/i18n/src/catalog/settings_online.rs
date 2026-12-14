//! 设置页「在线服务」凭据文案（M735）：CurseForge 用户自带 API Key 那一行。
//!
//! ## 为什么单开一个文件
//!
//! `settings/download.rs` 的条数与「本组 N 条」断言绑在一起，而这一行讲的是**在线内容源**的凭据，
//! 不是下载调优（并发 / 镜像 / 代理）。逻辑上它属于另一件事，落在下载域里会让那条断言与文件头
//! 的「这一段归下载线」说两种话。新建域只需把宏挂到 [`crate::catalog`] 的装配链尾（金表只追加）。
//!
//! ## 这里**没有**会说话的 Key
//!
//! 六个条目全是模板：标题、两档状态说明、两颗按钮、一条保存失败回执。Key 本身一个字符都不进目录
//! ——它连 `SettingRowView` 都不进（值只活在页面内存与 `config/launcher.json` 里）。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：漏翻（英文侧 CJK / 两侧抄串，`catalog::tests` 全表扫）、占位符两侧不一致、
//!   用户可见文案里混进内部编号或 markdown 反引号。
//! - **抓不住**：英文在窄屏上折成几行（截图守）、按钮与输入框的实际对齐（那是
//!   `pages/settings/download/rows.rs` 的排版，见 M735 报告的出图一节）。

macro_rules! settings_online_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── CurseForge API Key 行（M735）：
            // 标题 / 未配置说明 / 已配置说明 / 保存 / 清除 / 保存失败回执
            SettingsOnlineCfKeyLabel => ("CurseForge API key", "CurseForge API Key"),
            SettingsOnlineCfKeyMissing => (
                "Generate a key in your curseforge.com account page and paste it here. It is stored only on this machine and never written to the logs. Empty = not configured (the ULL_CF_API_KEY environment variable still works as a fallback).",
                "在 curseforge.com 账号后台生成一个 Key，粘贴到这里。只保存在本机，不会写进日志。留空 = 未配置（环境变量 ULL_CF_API_KEY 仍可兜底）。"
            ),
            SettingsOnlineCfKeySaved => (
                "Saved. The field only shows a mask, never the key. Clear it to make the CurseForge source report the missing key again.",
                "已保存。输入框只显示掩码，不回显 Key。点「清除」后 CurseForge 源会重新如实报「缺 Key」。"
            ),
            SettingsOnlineCfKeySave => ("Save", "保存"),
            SettingsOnlineCfKeyClear => ("Clear", "清除"),
            SettingsOnlineCfKeySaveFailed => (
                "Could not save the key: {reason}",
                "保存 Key 失败：{reason}"
            ),
        } }
    };
}

pub(crate) use settings_online_entries;
