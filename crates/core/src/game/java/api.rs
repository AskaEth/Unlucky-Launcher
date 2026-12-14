//! Adoptium（Eclipse Temurin）版本查询：`api.adoptium.net` → 一个可下载的 JDK 归档。
//!
//! **最新 GA**（`assets/latest/{major}/hotspot`，D13 的自动下载口径）走本模块；
//! 「指定版本」走 [`fetch_version`]（`assets/feature_releases` 翻页枚举 → `assets/release_name`
//! 取那一份），两者共用同一套响应结构。本模块只描述 latest 这条：
//!
//! ```text
//! GET https://api.adoptium.net/v3/assets/latest/21/hotspot?os=windows&arch=x64&image_type=jdk&vendor=eclipse
//!     → [ { release_name, version{major,semver}, binary{os,architecture,image_type,package{name,link,checksum,size}} } ]
//! ```
//!
//! 两个实测坑（都在 Windows x64 / Linux x64 上确认过）：
//!
//! 1. **`arch` 参数不参与过滤**：`os=windows&arch=x64` 也会把 `aarch64` 的条目一起返回，
//!    必须自己按 `binary.architecture` 再筛一遍，否则 ARM 包会被当成 x64 装下来；
//! 2. **`package.link` 是 GitHub release 直链**（`github.com/adoptium/temurin21-binaries/releases/download/…`），
//!    这正是 [`crate::download::adoptium`] 的镜像展开所认识的形态——所以院校镜像加速
//!    不需要本模块拼任何 URL。

use crate::download::{http, stall::Deadlines};

use super::error::{JavaError, JavaErrorKind};
use super::target::AdoptiumTarget;

/// Adoptium API 根。
pub const ADOPTIUM_API_BASE: &str = "https://api.adoptium.net/v3";

mod asset;
mod version;

use asset::{ApiAsset, ApiBinary, ApiVersion};

pub use version::{fetch_version, parse_release, parse_release_list, release_url, releases_url};

/// 托管 JDK 的默认供应商标识（D13 v1 的目录名 `jdk-<major>-vendor` 沿用它）。
pub const JDK_VENDOR: &str = "temurin";

/// 归档与查询结果的结构定义在 [`super::release`]（四家发行版共用）；这里重导出以保持
/// `api::JdkRelease` / `api::JdkArchive` 这两个老路径可用。
pub use super::release::{JdkArchive, JdkRelease};

/// 拼 `latest/{major}` 的查询地址。
#[must_use]
pub fn latest_url(major: u32, target: AdoptiumTarget) -> String {
    format!(
        "{ADOPTIUM_API_BASE}/assets/latest/{major}/hotspot?os={}&arch={}&image_type=jdk&vendor=eclipse",
        target.os, target.arch
    )
}

/// 解析 `assets/latest` 的响应体，挑出与目标平台匹配的那一条。
///
/// # Errors
///
/// 响应体不是 JSON、列表为空、没有匹配 `os` + `arch` 的 jdk 条目、sha256 不合法时返回错误。
pub fn parse_latest(json: &str, target: AdoptiumTarget) -> Result<JdkRelease, JavaError> {
    let assets: Vec<ApiAsset> = serde_json::from_str(json).map_err(|error| {
        JavaError::new(
            JavaErrorKind::Metadata,
            format!("Adoptium 响应不是预期 JSON：{error}"),
        )
    })?;
    let matched = assets
        .into_iter()
        .find(|asset| asset.matches(target))
        .ok_or_else(|| {
            JavaError::new(
                JavaErrorKind::Metadata,
                format!(
                    "Adoptium 没有 {}/{} 的 jdk 产物（响应里 {} 条都不匹配）",
                    target.os, target.arch, "全部"
                ),
            )
            .with_hint("可能该大版本只有别的架构；用 `ull java list` 挑已有 JDK")
        })?;
    matched.into_release()
}

/// 请求一次「某大版本的最新 GA」。
///
/// `deadlines` 由调用方给：生产是 `source.rs` 手里的 `engine.config().deadlines()`，即跟随
/// `EngineConfig` 的两段界；响应头那段由 `download.response_timeout_secs` 经 tuning 装配，
/// 读空闲那段目前**没有**独立设置键（M576）。
///
/// # Errors
///
/// 网络不可达、HTTP 非 2xx、响应体不认识、没有对应平台产物时返回错误。
pub async fn fetch_latest(
    client: &reqwest::Client,
    major: u32,
    target: AdoptiumTarget,
    deadlines: Deadlines,
) -> Result<JdkRelease, JavaError> {
    let url = latest_url(major, target);
    let body = fetch_body(client, major, &url, deadlines).await?;
    parse_latest(&body, target)
}

/// `fetch_latest` 的 HTTP 那一跳：GET → 状态分类 → 整段文本。**两处 `await` 都有界**（M290）：
/// 等响应头走 [`http::send_bounded`]、正文走 [`http::text_bounded`]，与 `net::get_text` 同一套
/// 构造点（两段界是参数：生产用引擎的 `EngineConfig::deadlines()`，用例把它压到毫秒级）。
///
/// 失败时 `message` 里带**阶段**（等响应头 / 等字节）+ 三个数，不是一句「请求失败」。
/// 离线用例住在 `game::java::net` 的 tests 里（与本模块共用同一个探针夹具）。
pub(super) async fn fetch_body(
    client: &reqwest::Client,
    major: u32,
    url: &str,
    deadlines: Deadlines,
) -> Result<String, JavaError> {
    let response = http::send_bounded(client.get(url), url, deadlines, None)
        .await
        .map_err(|error| {
            JavaError::new(
                JavaErrorKind::Network,
                format!("连不上 Adoptium API：{error}"),
            )
            .with_hint("检查网络/代理；已装的 JDK 仍可用 `ull java list` 看到")
        })?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(JavaError::new(
            JavaErrorKind::Metadata,
            format!("Adoptium 没有 {major} 的 GA 产物（HTTP 404）"),
        )
        .with_hint("可自动下载的一般是 8 / 11 / 17 / 21 / 25 这类 GA 大版本")
        .with_arg("major", major.to_string())
        .with_arg("status", "404"));
    }
    if !status.is_success() {
        return Err(JavaError::new(
            JavaErrorKind::Network,
            format!("Adoptium API 返回 HTTP {status}（{url}）"),
        )
        .with_arg("status", status.as_u16().to_string()));
    }
    http::text_bounded(response, url, deadlines)
        .await
        .map_err(|error| {
            JavaError::new(
                JavaErrorKind::Network,
                format!("读 Adoptium 响应失败：{error}"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{latest_url, parse_latest, ApiAsset};
    use crate::game::java::error::JavaErrorKind;
    use crate::game::java::target::AdoptiumTarget;

    const WINDOWS: AdoptiumTarget = AdoptiumTarget::new("windows", "x64");

    fn sample() -> String {
        // 实测：`arch` 参数不过滤，响应里会混进别的架构。
        r#"[
          {
            "release_name": "jdk-21.0.13+9",
            "version": {"major": 21, "semver": "21.0.13+9.0.LTS"},
            "binary": {
              "os": "windows", "architecture": "aarch64", "image_type": "jdk",
              "package": {
                "name": "OpenJDK21U-jdk_aarch64_windows_hotspot_21.0.12.1_1.zip",
                "link": "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.12.1%2B1/OpenJDK21U-jdk_aarch64_windows_hotspot_21.0.12.1_1.zip",
                "checksum": "9dcbb8ebe24aa9ee5a47a7fab2106a7c8988d7acee461260fef107411df91dc5",
                "size": 179666944
              }
            }
          },
          {
            "release_name": "jdk-21.0.13+9",
            "version": {"major": 21, "semver": "21.0.13+9.0.LTS"},
            "binary": {
              "os": "windows", "architecture": "x64", "image_type": "jdk",
              "package": {
                "name": "OpenJDK21U-jdk_x64_windows_hotspot_21.0.13_9.zip",
                "link": "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13%2B9/OpenJDK21U-jdk_x64_windows_hotspot_21.0.13_9.zip",
                "checksum": "a4dbaa05fca4bd89d84584e58c459bd732efebb1722af80ab13c6516832004f9",
                "size": 190000000
              }
            }
          }
        ]"#
        .to_string()
    }

    #[test]
    fn picks_the_matching_arch_and_keeps_the_github_link() {
        let release = parse_latest(&sample(), WINDOWS).expect("应解析出 x64 条目");
        assert_eq!(release.major, 21);
        assert_eq!(
            release.vendor,
            crate::game::java::vendor::JdkVendor::Temurin
        );
        assert_eq!(release.version, "21.0.13+9", "版本串取自 release_name");
        assert_eq!(release.release_name, "jdk-21.0.13+9");
        assert_eq!(release.semver.as_deref(), Some("21.0.13+9.0.LTS"));
        assert_eq!(
            release.archive.name,
            "OpenJDK21U-jdk_x64_windows_hotspot_21.0.13_9.zip"
        );
        assert_eq!(release.archive.size, 190_000_000);
        assert!(release.archive.url.contains("temurin21-binaries"));
        assert_eq!(
            crate::download::adoptium::parse_adoptium_artifact(&release.archive.url)
                .map(|artifact| (artifact.major, artifact.arch, artifact.os)),
            Some(("21".to_string(), "x64".to_string(), "windows".to_string()))
        );
    }

    #[test]
    fn missing_arch_is_an_error_not_a_guess() {
        let error = parse_latest(&sample(), AdoptiumTarget::new("windows", "x86-32"))
            .expect_err("x86-32 应没有条目");
        assert_eq!(error.kind(), JavaErrorKind::Metadata);
    }

    #[test]
    fn bad_checksum_is_rejected() {
        let body = sample().replace(
            "a4dbaa05fca4bd89d84584e58c459bd732efebb1722af80ab13c6516832004f9",
            "deadbeef",
        );
        let error = parse_latest(&body, WINDOWS).expect_err("短 sha256 应被拒");
        assert_eq!(error.kind(), JavaErrorKind::Integrity);
    }

    #[test]
    fn latest_url_carries_os_arch_and_flavor() {
        let url = latest_url(17, AdoptiumTarget::new("linux", "aarch64"));
        assert!(url.starts_with("https://api.adoptium.net/v3/assets/latest/17/hotspot?"));
        assert!(url.contains("os=linux"));
        assert!(url.contains("arch=aarch64"));
        assert!(url.contains("image_type=jdk"));
    }

    #[test]
    fn non_json_body_is_metadata_error() {
        let error = parse_latest("<html>502</html>", WINDOWS).expect_err("HTML 应被拒");
        assert_eq!(error.kind(), JavaErrorKind::Metadata);
    }

    #[test]
    fn major_falls_back_to_the_artifact_name() {
        let body = r#"[{"release_name":"jdk-17.0.13+11",
            "binary":{"os":"windows","architecture":"x64","image_type":"jdk",
            "package":{"name":"OpenJDK17U-jdk_x64_windows_hotspot_17.0.13_11.zip",
            "link":"https://example.invalid/x.zip",
            "checksum":"a4dbaa05fca4bd89d84584e58c459bd732efebb1722af80ab13c6516832004f9",
            "size":1}}}]"#;
        let release = parse_latest(body, WINDOWS).expect("应解析");
        assert_eq!(release.major, 17);
        assert_eq!(release.semver, None);
    }

    #[test]
    fn asset_without_binary_never_matches() {
        let asset: ApiAsset = serde_json::from_str(r#"{"release_name":"x"}"#).expect("最小条目");
        assert!(!asset.matches(WINDOWS));
    }
}
