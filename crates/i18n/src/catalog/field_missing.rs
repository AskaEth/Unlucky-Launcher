//! M713 / M714：字段级缺参码——模板里的用户数据占位符清洗后为空。
//!
//! M713 的三条（`{program}` / `{log_path}` / `{entry}`）逻辑上分属启动失败（`launch_failure.rs`）
//! 与诊断包（`crash_bundle.rs`）；M714 的四条分属自更新（`update_failure.rs`）与安装
//! （`install_failure.rs`）。这些域都在装配链中间；按「金表只追加」的纪律挂链尾。
//!
//! M714 四条单开一个宏：M717 的 `adopt_import_entries` 也挂链尾，金表号段要求
//! `tail16`（M713）→ `tail17`（M717）→ `tail18`（M714），所以本文件的 M714 段必须能排在
//! `adopt_import_entries` 之后。七条模板都不含对应占位符。

macro_rules! field_missing_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── `LaunchError::Spawn` 的 `{program}` 清洗后为空
            LaunchProgramMissing => (
                "The launcher executable path is empty or unusable; reopen the instance and retry",
                "启动程序路径为空或不可用；重新打开实例后再试"
            ),
            // ── `LaunchError::Watchdog` 的 `{log_path}` 清洗后为空
            LaunchLogMissing => (
                "The session log path is empty or unusable; reopen the instance and retry",
                "会话日志路径为空或不可用；重新打开实例后再试"
            ),
            // ── `BundleError::EntryStart` / `EntryWrite` 的 `{entry}` 清洗后为空
            CrashBundleEntryMissing => (
                "The bundle entry name is empty or unusable; retry the export",
                "诊断包条目名为空或不可用；重新导出再试"
            ),
        } }
    };
}

macro_rules! field_missing_m714_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── M714：`UpdateError::InvalidVersion` 的 `{version}` 清洗后为空
            UpdateVersionMissing => (
                "The update manifest has an unusable version number, so this release cannot be installed",
                "更新清单里的版本号为空或不可用，无法安装这次发布"
            ),
            // ── M714：`UpdateError` 的 `SourceMissing` / `UnsupportedSource` / `Network`
            //    模板里的 `{url}` 清洗后为空
            UpdateUrlMissing => (
                "The update source address is empty or unusable; check the update source settings",
                "更新源地址为空或不可用；检查更新源设置"
            ),
            // ── M714：`UpdateError::SignatureUnknownKey` 的 `{key}` 清洗后为空。
            //    `SignatureInvalid` 的 `{key}` 不可达：它只取钉住钥的编译期 ASCII `key_id`，
            //    不会被 `with_arg` 拒掉，故不设缺参码。
            UpdateKeyMissing => (
                "The update manifest signature does not name a usable key, so this build cannot verify it",
                "更新清单的签名没有可用的钥标识，本构建无法校验"
            ),
            // ── M714：`InstallError::VersionNotFound` 的 `{version}` 清洗后为空
            InstallVersionMissing => (
                "The version id is empty or unusable; enter a version id such as 1.21.4",
                "版本 id 为空或不可用；请输入 1.21.4 这样的版本 id"
            ),
        } }
    };
}

pub(crate) use field_missing_entries;
pub(crate) use field_missing_m714_entries;
