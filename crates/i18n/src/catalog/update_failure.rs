//! K6b：自更新失败的 **17 个 kind → 句子**（core 的 `UpdateErrorKind::as_str` 是稳定码）。
//!
//! 模板粒度是「每个 kind 一条通用句」，参数只用 `{path}` / `{url}` / `{version}` / `{status}` /
//! `{channel}` / `{key}`。**细节不上屏**：未知 key 列表、尝试过的签名、HTTP 响应体原文都只在
//! `UpdateError::detail()`（也就是 `UpdateFailureView.message`）与日志里。
//!
//! 逻辑上属更新域（`catalog/update.rs`），但那个域在装配链中间；按「金表只可按序追加」的约束
//! 挂链尾（`catalog/update.rs` 与 `golden.rs` 本身都还有余量，这里的落点选择只为不动既有顺序）。
//!
//! 中文写法**刻意与 core 的 `Display` 不完全相同**：两者同形会让「原文有没有漏上屏」不可测
//! （与 K6a / K6c 同一条取舍）。

macro_rules! update_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 清单 / 来源（6）
            UpdateFailureInvalidVersion => (
                "The update manifest contains an invalid version number ({version})",
                "更新清单里的版本号无效（{version}）"
            ),
            UpdateFailureInvalidManifest => (
                "The update manifest is invalid, so this release cannot be installed",
                "更新清单不合法，无法安装这次发布"
            ),
            UpdateFailureChannelMismatch => (
                "The update manifest is for a different channel than the one requested ({channel})",
                "更新清单的渠道与请求的渠道不一致（{channel}）"
            ),
            UpdateFailureSourceMissing => (
                "The update source does not contain the requested file ({url})",
                "更新源里没有请求的文件（{url}）"
            ),
            UpdateFailureUnsupportedSource => (
                "The update source uses an address this build cannot handle ({url})",
                "更新源不支持这个地址（{url}）"
            ),
            UpdateFailureNetwork => (
                "Could not reach the update source ({url})",
                "连不上更新源（{url}）"
            ),
            // ── 字节层（3）
            UpdateFailureIo => (
                "A local file operation failed while updating",
                "更新时本地文件操作失败"
            ),
            UpdateFailureDigestMismatch => (
                "The downloaded package does not match the checksum in the manifest",
                "下载的包与清单里的摘要不符"
            ),
            UpdateFailureSizeMismatch => (
                "The downloaded package size does not match the manifest ({path})",
                "下载的包大小与清单不符（{path}）"
            ),
            // ── 清单签名（5）。细节（未知 key 列表 / 尝试过的签名）不上屏。
            UpdateFailureSignatureMissing => (
                "The update manifest has no signature, so the update was refused",
                "更新清单没有配套签名，已拒绝安装"
            ),
            UpdateFailureSignatureMalformed => (
                "The update manifest signature file is malformed",
                "更新清单的签名文件格式不对"
            ),
            UpdateFailureKeyringEmpty => (
                "This build has no pinned signing key, so updates cannot be verified",
                "本构建没有内置清单签名公钥，无法校验更新"
            ),
            UpdateFailureSignatureUnknownKey => (
                "The update manifest was signed by a key this build does not trust ({key})",
                "更新清单的签名钥不在本构建的信任表里（{key}）"
            ),
            UpdateFailureSignatureInvalid => (
                "The update manifest signature does not verify ({key})",
                "更新清单签名验不过（{key}）"
            ),
            // ── 归档 / 启动器本体（3）
            UpdateFailureLauncherMissing => (
                "The update archive does not contain a single launcher executable ({path})",
                "更新包里没有唯一的启动器本体（{path}）"
            ),
            UpdateFailureLauncherNotExecutable => (
                "The launcher in the update archive is not an executable for this platform ({path})",
                "更新包里的启动器不是本平台的可执行文件（{path}）"
            ),
            UpdateFailureLauncherSizeMismatch => (
                "The launcher in the update archive has an invalid size ({path})",
                "更新包里的启动器大小不合规（{path}）"
            ),
        } }
    };
}

pub(crate) use update_failure_entries;

/// M712：`{path}` 清洗后为空时的缺参码（四条带 `{path}` 的更新失败模板共用）。挂装配链链尾。
macro_rules! update_pm_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            UpdatePathMissing => (
                "The update path is empty or unusable; retry the update",
                "更新路径为空或不可用；请重试更新"
            ),
        } }
    };
}

pub(crate) use update_pm_entries;
