//! `UpdateError` / `VersionError` 的码、参数与原文守卫（M699）。
//!
//! 三条判据各自能单独变红：
//!
//! * 17 个 kind 的 `code()` 逐个字面量断言（穷尽 match：加变体会先编译失败）；
//! * `args()` 的键必须落在白名单内；诊断值不得含 CJK。`path` 是用户数据（允许 CJK，
//!   但仍拒空值与控制字符），诊断参数（`channel` / `status` / `key` …）继续拒 CJK；
//! * `message` 与 `Display` 与改前逐字相同（清单 / 签名 / 网络 / IO / 版本五条高频路）。

use std::io;
use std::path::Path;

use crate::update::error::{UpdateError, UpdateErrorKind};
use crate::update::manifest::ReleaseManifest;
use crate::update::neutral::{is_cjk, is_neutral_arg_value, is_user_data_arg_value};
use crate::update::signature;
use crate::update::Version;

/// 穷尽 match：`UpdateErrorKind` 加新变体时这里先编译失败，逼着新码进判据。
fn expected_code(kind: UpdateErrorKind) -> &'static str {
    match kind {
        UpdateErrorKind::InvalidVersion => "invalid_version",
        UpdateErrorKind::InvalidManifest => "invalid_manifest",
        UpdateErrorKind::ChannelMismatch => "channel_mismatch",
        UpdateErrorKind::SourceMissing => "source_missing",
        UpdateErrorKind::UnsupportedSource => "unsupported_source",
        UpdateErrorKind::Network => "network",
        UpdateErrorKind::Io => "io",
        UpdateErrorKind::DigestMismatch => "digest_mismatch",
        UpdateErrorKind::SizeMismatch => "size_mismatch",
        UpdateErrorKind::SignatureMissing => "signature_missing",
        UpdateErrorKind::SignatureMalformed => "signature_malformed",
        UpdateErrorKind::KeyringEmpty => "keyring_empty",
        UpdateErrorKind::SignatureUnknownKey => "signature_unknown_key",
        UpdateErrorKind::SignatureInvalid => "signature_invalid",
        UpdateErrorKind::LauncherMissing => "launcher_missing",
        UpdateErrorKind::LauncherNotExecutable => "launcher_not_executable",
        UpdateErrorKind::LauncherSizeMismatch => "launcher_size_mismatch",
    }
}

fn assert_args_neutral(error: &UpdateError) {
    for (key, value) in error.args() {
        assert!(
            matches!(
                key,
                "path" | "url" | "version" | "status" | "key" | "signature" | "channel"
            ),
            "参数键不在白名单：{key}"
        );
        if key == "path" {
            assert!(
                is_user_data_arg_value(&value),
                "用户数据参数 `path` 为空或含控制字符：{value:?}"
            );
        } else {
            assert!(
                is_neutral_arg_value(&value),
                "诊断参数 `{key}` 不是语言中立值：{value:?}"
            );
        }
    }
}

#[test]
fn every_kind_has_the_stable_code() {
    for kind in UpdateErrorKind::ALL {
        let error = UpdateError::new(kind, "probe");
        assert_eq!(error.code(), expected_code(kind), "{kind:?}");
        assert_eq!(error.code(), kind.as_str(), "{kind:?}");
    }
}

#[test]
fn all_kinds_are_complete_and_unique() {
    assert_eq!(UpdateErrorKind::ALL.len(), 17, "新增 kind 时同步更新 ALL");
    // 「重复一项 + 漏一项」时长度仍是 17；按 `as_str()` 去重才抓得住。
    let mut codes: Vec<&str> = UpdateErrorKind::ALL
        .iter()
        .map(|kind| kind.as_str())
        .collect();
    let total = codes.len();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(
        codes.len(),
        total,
        "ALL 里有重复项：{:?}",
        UpdateErrorKind::ALL
    );
}

#[test]
fn args_are_whitelisted_and_only_user_paths_carry_cjk() {
    let error = UpdateError::new(UpdateErrorKind::Network, "取失败")
        .with_path("D:/ULL/stage.bin")
        .with_arg("url", "https://example.com/a.json")
        .with_arg("version", "1.2.3")
        .with_arg("status", "timeout")
        .with_arg("key", "ull-release-2026a")
        .with_arg("signature", "deadbeef")
        .with_arg("channel", "beta")
        .with_arg("bogus", "nope")
        .with_arg("path", "D:/ignored");
    assert_args_neutral(&error);
    assert_eq!(
        error.args(),
        vec![
            ("path", "D:/ULL/stage.bin".to_string()),
            ("url", "https://example.com/a.json".to_string()),
            ("version", "1.2.3".to_string()),
            ("status", "timeout".to_string()),
            ("key", "ull-release-2026a".to_string()),
            ("signature", "deadbeef".to_string()),
            ("channel", "beta".to_string()),
        ]
    );

    // path 是用户数据：中文路径进 args（模板需要它），空值 / 控制字符仍被拒。
    let noisy = UpdateError::new(UpdateErrorKind::Io, "写暂存失败：磁盘已满")
        .with_path("D:/游戏/暂存")
        .with_arg("status", "失败")
        .with_arg("key", "未知钥");
    assert_eq!(
        noisy.args(),
        vec![("path", "D:/游戏/暂存".to_string())],
        "中文 path 必须留下；中文 status / key 仍被丢弃"
    );
    assert_args_neutral(&noisy);
}

#[test]
fn diagnostic_args_still_reject_cjk_but_user_paths_do_not() {
    // 反例：非用户数据位（channel / status / key）的中文一律丢弃。
    let error = UpdateError::new(UpdateErrorKind::ChannelMismatch, "渠道不符")
        .with_arg("channel", "测试渠道")
        .with_arg("status", "失败")
        .with_arg("key", "未知钥");
    assert!(error.args().is_empty(), "{:?}", error.args());

    // 正例：同一个值放进 path 是用户数据，允许。
    let path = UpdateError::new(UpdateErrorKind::SizeMismatch, "大小不符")
        .with_path("D:/游戏/暂存/unlucky-launcher.zip");
    assert_eq!(
        path.args(),
        vec![("path", "D:/游戏/暂存/unlucky-launcher.zip".to_string())]
    );
}

#[test]
fn user_paths_reject_empty_control_and_invisible_format_chars() {
    // 清洗后为空（空值 / 只有控制字符 / 只有不可见格式字符）⇒ 不进 args。
    for bad in ["", "\n", "\u{202E}"] {
        let error = UpdateError::new(UpdateErrorKind::Io, "probe").with_path(bad);
        assert!(error.args().is_empty(), "path={bad:?} 不该进 args");
    }
    // 不可见格式字符：RLO（U+202E）/ Zl（U+2028）被剥掉，剩下的路径仍可用。
    let bidi = UpdateError::new(UpdateErrorKind::Io, "probe").with_path("D:/游戏/暂存\u{202E}txt");
    assert_eq!(
        bidi.args(),
        vec![("path", "D:/游戏/暂存txt".to_string())],
        "U+202E 应被剥掉而不是整条丢弃"
    );
    let separator = UpdateError::new(UpdateErrorKind::Io, "probe").with_path("D:/a\u{2028}b");
    assert_eq!(
        separator.args(),
        vec![("path", "D:/ab".to_string())],
        "U+2028 应被剥掉"
    );

    // 同一判据不误伤正常中文路径。
    let good = UpdateError::new(UpdateErrorKind::Io, "probe").with_path("D:/游戏/暂存");
    assert_eq!(good.args(), vec![("path", "D:/游戏/暂存".to_string())]);
}

/// M712：四条带 `{path}` 的模板在路径清洗后为空时换成缺参码；语义码不动。
#[test]
fn path_templates_switch_to_the_missing_path_code() {
    let kinds_with_path = [
        UpdateErrorKind::SizeMismatch,
        UpdateErrorKind::LauncherMissing,
        UpdateErrorKind::LauncherNotExecutable,
        UpdateErrorKind::LauncherSizeMismatch,
    ];
    for kind in kinds_with_path {
        let error = UpdateError::new(kind, "probe").with_path("\u{200b}");
        assert_eq!(error.code(), kind.as_str(), "语义码不动");
        assert_eq!(
            error.effective_code(),
            UpdateError::CODE_PATH_MISSING,
            "{kind:?} 的 {{path}} 为空"
        );
        assert!(error.args().is_empty(), "{kind:?}：{:?}", error.args());

        let named = UpdateError::new(kind, "probe").with_path("D:/a\u{200b}b.zip");
        assert_eq!(named.effective_code(), kind.as_str());
        assert_eq!(named.args(), vec![("path", "D:/ab.zip".to_string())]);
    }

    // 不带 `{path}` 的模板不受影响：路径丢了句子照样完整。
    let io = UpdateError::new(UpdateErrorKind::Io, "probe").with_path("");
    assert_eq!(io.effective_code(), "io");
}

#[test]
fn astral_cjk_never_enters_args() {
    // U+30000 = CJK Ext-G 首字：旧区间最高到 U+2FA1F 时这里会漏。
    let astral = '\u{30000}';
    assert!(is_cjk(astral), "Ext-G 首字必须被识别为 CJK");
    assert!(!is_neutral_arg_value("\u{30000}"));
    let error = UpdateError::new(UpdateErrorKind::SignatureUnknownKey, "probe")
        .with_arg("key", "\u{30000}");
    assert!(error.args().is_empty(), "{:?}", error.args());
}

#[test]
fn version_args_agree_with_update_error_args() {
    // 同一 `VersionError` 的两条出口（直接 args / From 成 UpdateError）必须一致：
    // 非 CJK 的非法输入两边都在，控制字符与空输入两边都不在。
    for input in ["1.2.x", "1.2.ⅹ", "1.2.é", "1.2.٣"] {
        let error = Version::parse(input).expect_err("不是合法版本号");
        let direct = error.args();
        let via = UpdateError::from(error).args();
        assert_eq!(direct, via, "{input:?}");
        assert_eq!(direct.len(), 1, "{input:?}");
        assert_eq!(direct[0].0, "version");
    }

    for input in ["1.2.\u{1}", ""] {
        let error = Version::parse(input).expect_err("不是合法版本号");
        assert!(error.args().is_empty(), "{input:?}");
        assert!(UpdateError::from(error).args().is_empty(), "{input:?}");
    }
}

#[test]
fn messages_and_display_keep_the_base_wording() {
    // 清单：走真实的解析路径，message 与 Display 都是改前原句。
    let json = r#"{"channel":"stable","releases":[{"version":"1.2.3","artifacts":[{"target":"win-x64","format":"zip","url":"a.zip","size":0}]}]}"#;
    let manifest = ReleaseManifest::from_json(json).expect_err("size 为 0 必须报错");
    assert_eq!(manifest.message, "版本 1.2.3（win-x64）的产物 size 为 0");
    assert_eq!(manifest.args(), vec![("version", "1.2.3".to_string())]);
    assert_eq!(
        manifest.to_string(),
        "[invalid_manifest] 版本 1.2.3（win-x64）的产物 size 为 0"
    );

    // 签名：没有 .sig 的那句长文案。
    let missing = signature::verify_manifest(b"{}", None).expect_err("缺签名必须拒");
    let missing_text = "清单没有配套签名（清单旁边缺 `<清单名>.sig`）：本启动器只安装「清单签名对得上」的更新，没有签名一律拒装——这不是你的问题，是发布侧漏了签名";
    assert_eq!(missing.message, missing_text);
    assert_eq!(
        missing.to_string(),
        format!("[signature_missing] {missing_text}")
    );

    // 网络（Download 侧的取字节失败）。
    let network = UpdateError::new(
        UpdateErrorKind::Network,
        "取 https://example.com/stable.json 失败",
    );
    assert_eq!(network.message, "取 https://example.com/stable.json 失败");
    assert_eq!(
        network.to_string(),
        "[network] 取 https://example.com/stable.json 失败"
    );

    // IO：message 仍是底层错误原文，Display 仍带路径后缀。
    let source = io::Error::from(io::ErrorKind::NotFound);
    let io_error = UpdateError::io_at(Path::new("D:/ULL/stage.bin"), &source);
    assert_eq!(io_error.message, source.to_string());
    assert_eq!(
        io_error.to_string(),
        format!("[io] {}（D:/ULL/stage.bin）", source)
    );

    // 版本：From<VersionError> 的中文原句一个字不动。
    let version_error = Version::parse("1.2.x").expect_err("x 不是数字");
    let version = UpdateError::from(version_error);
    assert_eq!(version.message, "版本号 `1.2.x` 不合法：修订号含非数字字符");
    assert_eq!(
        version.to_string(),
        "[invalid_version] 版本号 `1.2.x` 不合法：修订号含非数字字符"
    );
    assert_eq!(version.args(), vec![("version", "1.2.x".to_string())]);
}

#[test]
fn detail_keeps_the_unknown_key_list() {
    let envelope =
        r#"{"format":1,"signatures":[{"alg":"ed25519","key_id":"unknown-key","sig":"00"}]}"#;
    let error = signature::verify_manifest(b"{}", Some(envelope)).expect_err("未知钥必须拒签");
    assert_eq!(error.kind, UpdateErrorKind::SignatureUnknownKey);
    let detail = error.detail().expect("细节必须可读");
    assert!(detail.contains("unknown-key"), "{detail}");
    assert!(detail.contains("（未钉住）"), "{detail}");
    assert_eq!(detail, error.message);
    assert_eq!(error.args(), vec![("key", "unknown-key".to_string())]);
    assert_args_neutral(&error);
}

#[test]
fn version_error_codes_and_args() {
    let invalid = Version::parse("1.2.x").expect_err("x 不是数字");
    assert_eq!(invalid.code(), "update.version.invalid");
    assert_eq!(invalid.args(), vec![("version", "1.2.x".to_string())]);
    assert_eq!(
        invalid.to_string(),
        "版本号 `1.2.x` 不合法：修订号含非数字字符"
    );

    let empty = Version::parse("   ").expect_err("空输入不是版本号");
    assert_eq!(empty.code(), "update.version.empty");
    assert!(empty.args().is_empty());

    let out_of_range = Version::parse("18446744073709551616.0.0").expect_err("超出 u64");
    assert_eq!(out_of_range.code(), "update.version.out_of_range");
    assert_eq!(
        out_of_range.args(),
        vec![("version", "18446744073709551616.0.0".to_string())]
    );

    let non_ascii = Version::parse("版本一").expect_err("非 ASCII 不是版本号");
    assert_eq!(non_ascii.code(), "update.version.invalid");
    assert!(non_ascii.args().is_empty());
}
