//! 金表第九段：K6b 自更新失败的 **17 条**文案（17 个 kind 各一条）。
//!
//! 顺序 = `catalog/update_failure.rs` 的声明顺序 = [`super::rows`] 链尾（`tail8` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "UpdateFailureInvalidVersion",
        "The update manifest contains an invalid version number ({version})",
        "更新清单里的版本号无效（{version}）",
    ),
    (
        "UpdateFailureInvalidManifest",
        "The update manifest is invalid, so this release cannot be installed",
        "更新清单不合法，无法安装这次发布",
    ),
    (
        "UpdateFailureChannelMismatch",
        "The update manifest is for a different channel than the one requested ({channel})",
        "更新清单的渠道与请求的渠道不一致（{channel}）",
    ),
    (
        "UpdateFailureSourceMissing",
        "The update source does not contain the requested file ({url})",
        "更新源里没有请求的文件（{url}）",
    ),
    (
        "UpdateFailureUnsupportedSource",
        "The update source uses an address this build cannot handle ({url})",
        "更新源不支持这个地址（{url}）",
    ),
    (
        "UpdateFailureNetwork",
        "Could not reach the update source ({url})",
        "连不上更新源（{url}）",
    ),
    (
        "UpdateFailureIo",
        "A local file operation failed while updating",
        "更新时本地文件操作失败",
    ),
    (
        "UpdateFailureDigestMismatch",
        "The downloaded package does not match the checksum in the manifest",
        "下载的包与清单里的摘要不符",
    ),
    (
        "UpdateFailureSizeMismatch",
        "The downloaded package size does not match the manifest ({path})",
        "下载的包大小与清单不符（{path}）",
    ),
    (
        "UpdateFailureSignatureMissing",
        "The update manifest has no signature, so the update was refused",
        "更新清单没有配套签名，已拒绝安装",
    ),
    (
        "UpdateFailureSignatureMalformed",
        "The update manifest signature file is malformed",
        "更新清单的签名文件格式不对",
    ),
    (
        "UpdateFailureKeyringEmpty",
        "This build has no pinned signing key, so updates cannot be verified",
        "本构建没有内置清单签名公钥，无法校验更新",
    ),
    (
        "UpdateFailureSignatureUnknownKey",
        "The update manifest was signed by a key this build does not trust ({key})",
        "更新清单的签名钥不在本构建的信任表里（{key}）",
    ),
    (
        "UpdateFailureSignatureInvalid",
        "The update manifest signature does not verify ({key})",
        "更新清单签名验不过（{key}）",
    ),
    (
        "UpdateFailureLauncherMissing",
        "The update archive does not contain a single launcher executable ({path})",
        "更新包里没有唯一的启动器本体（{path}）",
    ),
    (
        "UpdateFailureLauncherNotExecutable",
        "The launcher in the update archive is not an executable for this platform ({path})",
        "更新包里的启动器不是本平台的可执行文件（{path}）",
    ),
    (
        "UpdateFailureLauncherSizeMismatch",
        "The launcher in the update archive has an invalid size ({path})",
        "更新包里的启动器大小不合规（{path}）",
    ),
];
