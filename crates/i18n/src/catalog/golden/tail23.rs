//! 金表第二十三段：M735 设置页 CurseForge API Key 行的六句 + M736 的空实例隔离句。
//!
//! 顺序 = `catalog/settings_online.rs` 的声明顺序 + M736 链尾追加 = [`super::rows`] 链尾
//! （`tail22` 之后）。与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "SettingsOnlineCfKeyLabel",
        "CurseForge API key",
        "CurseForge API Key",
    ),
    (
        "SettingsOnlineCfKeyMissing",
        "Generate a key in your curseforge.com account page and paste it here. It is stored only on this machine and never written to the logs. Empty = not configured (the ULL_CF_API_KEY environment variable still works as a fallback).",
        "在 curseforge.com 账号后台生成一个 Key，粘贴到这里。只保存在本机，不会写进日志。留空 = 未配置（环境变量 ULL_CF_API_KEY 仍可兜底）。",
    ),
    (
        "SettingsOnlineCfKeySaved",
        "Saved. The field only shows a mask, never the key. Clear it to make the CurseForge source report the missing key again.",
        "已保存。输入框只显示掩码，不回显 Key。点「清除」后 CurseForge 源会重新如实报「缺 Key」。",
    ),
    ("SettingsOnlineCfKeySave", "Save", "保存"),
    ("SettingsOnlineCfKeyClear", "Clear", "清除"),
    (
        "SettingsOnlineCfKeySaveFailed",
        "Could not save the key: {reason}",
        "保存 Key 失败：{reason}",
    ),
    (
        "LaunchCustomIsolationWithoutInstance",
        "Isolation mode is custom, but this instance has no game directory",
        "隔离档位是 custom，但该实例没有设置游戏目录",
    ),
];
