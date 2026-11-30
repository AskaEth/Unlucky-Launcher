//! 安装落点白名单：清单里那条**字符串**在拼进磁盘路径之前，统一过这一道。
//!
//! 四个落点都来自远端 JSON（`downloads.artifact.path`、natives 的
//! `downloads.classifiers[*].path`、顶层 `jar`、`assetIndex.id`，日志配置的
//! `logging.client.file.id` 同一形状）：一个 `..` 就能把文件写到游戏根外面，一个盘符就能写到
//! 别人的盘上，一个 NUL 就能让名字在 Win32 里被截断成另一个文件。判据**只有一份**
//! （[`judge`]），安装侧走 [`check`]（转成 [`GameError::InvalidInstallPath`]），
//! adopt 的版本 id 白名单也复用同一份判据（见 `adopt/paths.rs`）。
//!
//! **为什么不按平台分支**：清单是同一份、跨平台共用的；「Windows 上这是穿越、Linux 上这只是
//! 一个普通文件名」不是我们可以悄悄利用的差异——一处判据、四个平台、两种结论，等于把文件名
//! 语义交给了运行的操作系统。这里一律按交叉平台上**最严的那一套**收（绝对路径 / 盘符 / `..`
//! / NUL / 控制字符 / 反斜杠 / 空段 / `.` 段 / 段尾点号空格都拒），代价是极少数在 Linux 上
//! 「合法但奇怪」的清单会被拒——这比让同一份 JSON 在两个平台落到不同位置要好。
//!
//! 单段字段（`jar` / `assetIndex.id` / 日志配置 id）**不允许** `/`：它们只当目录里的一个名字用，
//! 放过多段就等于放过「先建子目录再写出去」的形状。

use std::path::Path;

use super::error::GameError;

/// 落点属于清单里的哪个字段（错误文案、日志与用例都按它点名）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallPathField {
    /// `downloads.artifact.path`（相对 `libraries/`，允许 `/` 分段）。
    ArtifactPath,
    /// natives 构件的 `downloads.classifiers[*].path`（相对 `libraries/`，允许 `/` 分段）。
    NativePath,
    /// 顶层 `jar`（单个名字，落到 `versions/<jar>/`）。
    ClientJar,
    /// `assetIndex.id`（单个名字，落到 `assets/indexes/<id>.json`）。
    AssetIndex,
    /// `logging.client.file.id`（单个名字，落到 `assets/log_configs/<id>`）。
    LogConfig,
}

impl InstallPathField {
    /// 稳定字符串 id（错误文案与日志用，**不要改名**）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ArtifactPath => "downloads.artifact.path",
            Self::NativePath => "downloads.classifiers[*].path",
            Self::ClientJar => "jar",
            Self::AssetIndex => "assetIndex.id",
            Self::LogConfig => "logging.client.file.id",
        }
    }

    /// 该字段是不是多段相对路径（`a/b/c.jar`）；其余字段只接受**单个名字**。
    #[must_use]
    pub const fn allows_segments(self) -> bool {
        matches!(self, Self::ArtifactPath | Self::NativePath)
    }
}

/// 判据本体：`Ok(())` = 可以拼进路径，`Err(原因)` = 拒收（原因直接进错误文案，便于逐条变异）。
///
/// 顺序是刻意的：先拦「不是路径问题」的字节级危险（NUL / 控制字符），再拦跨平台语义差异
/// （冒号 = 盘符与 NTFS 流、反斜杠 = Win32 分隔符），最后才做段级判断——这样
/// `C:\x` 报的是「含冒号」而不是「含 `..`」之外的偶然命中，用例各钉一条。
pub fn judge(field: InstallPathField, raw: &str) -> Result<(), &'static str> {
    if raw.trim().is_empty() {
        return Err("为空");
    }
    if raw.contains('\0') {
        return Err("含 NUL 字节");
    }
    if raw.chars().any(char::is_control) {
        return Err("含控制字符");
    }
    if raw.contains(':') {
        return Err("含冒号（盘符 / NTFS 数据流）");
    }
    if raw.contains('\\') {
        return Err("含反斜杠（Win32 会当分隔符）");
    }
    // `is_absolute()` 在 Windows 上对 `/etc/x` 是 false（有根无前缀），所以两条都要。
    let path = Path::new(raw);
    if path.is_absolute() || path.has_root() {
        return Err("是绝对路径");
    }
    let segments: Vec<&str> = raw.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Err("含空路径段（`//` 或结尾 `/`）");
    }
    if !field.allows_segments() && segments.len() > 1 {
        return Err("含路径分隔符（该字段只接受单个名字）");
    }
    for segment in segments {
        if segment == "." {
            return Err("含 `.` 路径段");
        }
        if segment == ".." {
            return Err("含 `..` 上跳");
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            return Err("路径段以点号或空格结尾（Win32 会剥掉，落到别的名字上）");
        }
    }
    Ok(())
}

/// 校验一条落点字符串，**原样**返回（归一化留给调用方，这里只判不合法）。
///
/// # Errors
///
/// 不合法时返回 [`GameError::InvalidInstallPath`]（带字段名、原始串与原因）。
pub fn check(field: InstallPathField, raw: &str) -> Result<&str, GameError> {
    judge(field, raw).map_err(|reason| GameError::InvalidInstallPath {
        field: field.as_str(),
        raw: raw.to_owned(),
        reason,
    })?;
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 四条**具名**判据各钉一条（绝对路径 / 盘符 / `..` / NUL）：只写一条 `..` 不足以证明其余三条。
    ///
    /// 变异（每条都实跑过）：把 [`judge`] 里对应的那一行 `return Err(...)` 删掉 ⇒ 本条红在
    /// 对应的 `assert_eq!(reason, ...)` 上（`Ok(())` 让 `unwrap_err` 先炸，同样是红）。
    #[test]
    fn each_shape_has_its_own_named_reason() {
        let cases = [
            ("/etc/evil.jar", "是绝对路径"),
            ("C:/evil.jar", "含冒号（盘符 / NTFS 数据流）"),
            ("org/../../evil.jar", "含 `..` 上跳"),
            ("org/\0evil.jar", "含 NUL 字节"),
        ];
        for (raw, expected) in cases {
            let reason = judge(InstallPathField::ArtifactPath, raw).expect_err(raw);
            assert_eq!(reason, expected, "{raw:?} 的拒收原因");
        }
    }

    /// 单段字段不接受 `/`：`versions/<jar>/` 只能是一层，否则等于允许清单自己造子目录。
    #[test]
    fn single_segment_fields_reject_separators() {
        assert_eq!(
            judge(InstallPathField::ClientJar, "a/b").unwrap_err(),
            "含路径分隔符（该字段只接受单个名字）"
        );
        assert_eq!(
            judge(InstallPathField::AssetIndex, "../../17").unwrap_err(),
            "含路径分隔符（该字段只接受单个名字）",
            "单段字段先判「有没有分段」，段里是什么不影响这条结论"
        );
        assert!(judge(
            InstallPathField::ArtifactPath,
            "org/ow2/asm/9.6/asm-9.6.jar"
        )
        .is_ok());
    }

    /// 剩下几条形状也各有一条：空串 / 反斜杠 / 空段 / `.` 段 / 段尾点号。
    #[test]
    fn the_remaining_shapes_are_all_named() {
        for (raw, expected) in [
            ("", "为空"),
            ("   ", "为空"),
            ("mods\\..\\evil.jar", "含反斜杠（Win32 会当分隔符）"),
            ("org//asm.jar", "含空路径段（`//` 或结尾 `/`）"),
            ("org/asm.jar/", "含空路径段（`//` 或结尾 `/`）"),
            ("./org/asm.jar", "含 `.` 路径段"),
            (
                "org/asm.jar.",
                "路径段以点号或空格结尾（Win32 会剥掉，落到别的名字上）",
            ),
        ] {
            assert_eq!(
                judge(InstallPathField::NativePath, raw).unwrap_err(),
                expected,
                "{raw:?}"
            );
        }
    }

    /// 合法形状原样返回（不归一化、不改大小写）：调用方拼的仍是清单里那一条。
    #[test]
    fn valid_paths_pass_through_unchanged() {
        let raw = "org/ow2/asm/asm/9.6/asm-9.6.jar";
        assert_eq!(check(InstallPathField::ArtifactPath, raw).unwrap(), raw);
        assert_eq!(
            check(InstallPathField::ClientJar, "1.20.1").unwrap(),
            "1.20.1"
        );
        let error = check(InstallPathField::AssetIndex, "../17").unwrap_err();
        assert!(
            matches!(
                error,
                GameError::InvalidInstallPath {
                    field: "assetIndex.id",
                    ..
                }
            ),
            "{error}"
        );
    }
}
