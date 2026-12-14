//! 金表第十七段：M714 的字段级缺参码（update 的 `{version}` / `{url}` / `{key}` 与
//! install 的 `{version}` 清洗后为空）。
//!
//! 顺序 = `catalog.rs` 链尾 `field_missing_entries` 的声明顺序 = [`super::rows`] 链尾
//! （`tail16` 之后）：`UpdateVersionMissing` → `UpdateUrlMissing` → `UpdateKeyMissing` →
//! `InstallVersionMissing`。与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "UpdateVersionMissing",
        "The update manifest has an unusable version number, so this release cannot be installed",
        "更新清单里的版本号为空或不可用，无法安装这次发布",
    ),
    (
        "UpdateUrlMissing",
        "The update source address is empty or unusable; check the update source settings",
        "更新源地址为空或不可用；检查更新源设置",
    ),
    (
        "UpdateKeyMissing",
        "The update manifest signature does not name a usable key, so this build cannot verify it",
        "更新清单的签名没有可用的钥标识，本构建无法校验",
    ),
    (
        "InstallVersionMissing",
        "The version id is empty or unusable; enter a version id such as 1.21.4",
        "版本 id 为空或不可用；请输入 1.21.4 这样的版本 id",
    ),
];
