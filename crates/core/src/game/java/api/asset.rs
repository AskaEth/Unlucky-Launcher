//! Adoptium 响应结构与「条目 → 归档」的转换（M710 从 `api.rs` 拆出守 400 行）。
//!
//! `assets/latest` 与 `assets/release_name` 共用这一套结构；平台筛选与 sha256 / 大版本校验都在
//! 两个 `impl` 里，`api.rs` 只留取数、URL 拼接与对外导出的老路径。

use serde::Deserialize;

use super::super::error::{JavaError, JavaErrorKind};
use super::super::release::{version_from_release_name, JdkArchive, JdkRelease};
use super::super::target::AdoptiumTarget;
use super::super::vendor::JdkVendor;

/// 响应里的 `package` 子对象。
#[derive(Debug, Deserialize)]
pub(super) struct ApiPackage {
    name: String,
    link: String,
    #[serde(default)]
    checksum: Option<String>,
    #[serde(default)]
    size: u64,
}

/// 响应里的 `binary` / `binaries[]` 子对象（`assets/latest` 用前者，`assets/release_name` 用后者）。
#[derive(Debug, Deserialize)]
pub(super) struct ApiBinary {
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    architecture: Option<String>,
    #[serde(default)]
    image_type: Option<String>,
    #[serde(default)]
    package: Option<ApiPackage>,
}

/// 响应里的 `version` / `version_data` 子对象（两者字段同形）。
#[derive(Debug, Deserialize)]
pub(super) struct ApiVersion {
    #[serde(default)]
    major: Option<u32>,
    #[serde(default)]
    semver: Option<String>,
}

/// 响应列表里的一条。
#[derive(Debug, Deserialize)]
pub(super) struct ApiAsset {
    #[serde(default)]
    release_name: String,
    #[serde(default)]
    version: Option<ApiVersion>,
    #[serde(default)]
    binary: Option<ApiBinary>,
}

impl ApiBinary {
    /// 是否就是目标平台的 jdk 归档（`arch` 参数不过滤，必须自己判）。
    pub(super) fn matches(&self, target: AdoptiumTarget) -> bool {
        let same_os = self.os.as_deref().is_some_and(|os| os == target.os);
        let same_arch = self
            .architecture
            .as_deref()
            .is_some_and(|arch| arch == target.arch);
        let is_jdk = self.image_type.as_deref() != Some("jre");
        same_os && same_arch && is_jdk && self.package.is_some()
    }

    /// 转成对外结果（校验 sha256 形态）。
    ///
    /// `assets/latest` 与 `assets/release_name` 的响应把版本包在不同的外层字段里
    /// （`version` / `version_data` + `release_name`），所以这两个由调用方传进来。
    pub(super) fn into_release(
        self,
        release_name: String,
        version: Option<ApiVersion>,
    ) -> Result<JdkRelease, JavaError> {
        let package = self.package.ok_or_else(|| {
            JavaError::new(JavaErrorKind::Metadata, "Adoptium 条目缺少 package 子对象")
        })?;
        let sha256 = package
            .checksum
            .as_deref()
            .map(|hex| hex.trim().to_ascii_lowercase())
            .filter(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| {
                JavaError::new(
                    JavaErrorKind::Integrity,
                    format!("Adoptium 没给可用的 sha256（{}）", package.name),
                )
                .with_hint("换一个大版本，或手动装 JDK 后设 JAVA_HOME")
            })?;
        let major = version
            .as_ref()
            .and_then(|version| version.major)
            .or_else(|| major_from_name(&package.name))
            .ok_or_else(|| {
                JavaError::new(
                    JavaErrorKind::Metadata,
                    format!("Adoptium 条目里读不出大版本号（{}）", package.name),
                )
            })?;
        let native_version = version_from_release_name(&release_name)
            .or_else(|| version.as_ref().and_then(|version| version.semver.clone()))
            .unwrap_or_else(|| major.to_string());
        Ok(JdkRelease {
            vendor: JdkVendor::Temurin,
            major,
            version: native_version,
            semver: version.and_then(|version| version.semver),
            release_name,
            archive: JdkArchive {
                name: package.name,
                url: package.link,
                sha256,
                size: package.size,
            },
        })
    }
}

impl ApiAsset {
    /// 是否就是目标平台的 jdk 归档（`arch` 参数不过滤，必须自己判）。
    pub(super) fn matches(&self, target: AdoptiumTarget) -> bool {
        self.binary
            .as_ref()
            .is_some_and(|binary| binary.matches(target))
    }

    /// 转成对外结果。
    pub(super) fn into_release(self) -> Result<JdkRelease, JavaError> {
        let binary = self.binary.ok_or_else(|| {
            JavaError::new(JavaErrorKind::Metadata, "Adoptium 条目缺少 binary 子对象")
        })?;
        binary.into_release(self.release_name, self.version)
    }
}

/// 从产物名兜底读大版本（`OpenJDK21U-jdk_x64_windows_hotspot_…` → `21`）。
fn major_from_name(name: &str) -> Option<u32> {
    let rest = name.split_once("OpenJDK")?.1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
