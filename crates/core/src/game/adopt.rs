//! 登记「已经铺在盘上的版本」（从其他启动器的 `.minecraft` 只读接入，M221）。
//!
//! 依据：`DevDocs/artifacts/m218/SURVEY-p4.md`（④ 从其他启动器导入数据）与
//! `DevDocs/00-债务台账.md` §21 的第 ④ 条；模型口径仍按 D20（实例隔离只改**运行目录**，
//! `versions/` `assets/` `libraries/` 恒共享，见 [`crate::game::isolation::SHARED_LAYERS`]）。
//!
//! # 一句话纪律
//!
//! **登记只读外部、只写自己**：本模块从不往游戏根写一个字节（不搬文件、不补清单、不改 mtime），
//! 唯一的写盘是 `profiles.json` + `config/instances/<id>.json`（+ 缺省运行目录的准备，若选了它）。
//! 因此「导入前后对 `versions/` `libraries/` 做全量哈希必须完全不变」是可以用测试钉死的事实。
//!
//! # 为什么要有它（现状的洞）
//!
//! [`crate::game::GameLayout::installed_versions`] 早就会扫 `versions/`，但**没有任何代码把扫到的东西变成实例**。
//! 于是「别人的 `.minecraft` 已经装好了 1.20.1」这件事在 ULL 里看不见，用户只能重装一遍
//! （下载全部资源）。这个模块把那批版本变成实例档案，内容一个字节不搬。
//!
//! # 缺省隔离档**不能**沿用全局 `isolated`（本模块最要紧的一条）
//!
//! 全局 `instances.mode` 缺省是 `isolated`，而 `isolated` 的运行目录正是 `versions/<versionId>/`
//! （[`crate::game::isolation::derive_game_dir`]）。若登记沿用这条缺省，第一次启动就会在
//! **别人的版本目录**里长出 `mods/` `saves/` `config/` `logs/` —— 不覆盖任何文件，但与
//! 「多启动器共存」的意图相反。所以 [`AdoptTarget`] 的缺省值是
//! [`AdoptTarget::InstanceDir`]（落 ULL 数据区 `<data>/instances/<实例目录名>`），
//! 想共用/写进对方目录必须**显式**选，并且 [`target_notes`] 会把后果说清楚。
//!
//! # 分层
//!
//! - `candidate`：候选与逐项**结构化失败**（坏 JSON / 缺父 / 环 / 不可读 / 越界 / 符号链接）；
//! - `error`：整次调用失败（[`AdoptError`]，带稳定错误码）；
//! - `inspect`：只读扫描与逐项检查（[`scan`] / [`fn@inspect`]）；
//! - `paths`：路径判据（版本 id 能不能当路径、符号链接有没有跑出游戏根）；
//! - `fspaths`：路径语义（真实化 / Win32 尾点尾空格归一）与写盘面判据（配置在 `.ULL` 内、
//!   默认写盘面不得与受保护游戏树重叠）；
//! - `run_dir`：运行目录派生（含**碰撞消歧**）与「缺省目录必须落在数据区」；
//! - `plan`：把候选 + 用户选择算成一次登记的落点（[`fn@plan`]），真正落盘是 [`adopt`]。
//!
//! # 不做什么
//!
//! - **不读账户凭据**：`launcher_profiles.json` / `launcher_accounts.json` / HMCL 的
//!   `accounts.json` 一个都不碰（`AGENTS.md` §6 同族纪律）；
//! - **不做多根**：`adopt` / `plan` 只认调用方给的**一个**游戏根（`core.game_home`）；
//!   「同时管多个 `.minecraft`」由 [`fn@import`] 接管——它接收根表并按 `(根键, 版本)` 生成 id，
//!   扫描与落点仍复用本模块的 `inspect` / `plan` / `commit`；
//! - **不下载、不校验完整性**：版本 JSON 里 `libraries[].downloads.artifact.url` 指向 maven
//!   中心是正常形态，登记不因此拒绝，但也不假装校验过（人读输出里如实写成「未校验」）。

use crate::update::neutral::{clean_user_data_arg_value, is_neutral_arg_value};

/// 往模板参数表里放一条：`user_data` 为真时按用户数据放行 CJK（路径 / 版本 id / 实例名），
/// 否则按诊断参数拒 CJK（见 [`crate::update::neutral`]）。用户数据先剥 Cc/Cf/Zl/Zp 再判空，
/// 诊断参数仍按原值判空与 CJK。
pub(super) fn push_arg(
    out: &mut Vec<(&'static str, String)>,
    key: &'static str,
    value: impl Into<String>,
    user_data: bool,
) {
    let value = value.into();
    if user_data {
        let cleaned = clean_user_data_arg_value(&value);
        if !cleaned.is_empty() {
            out.push((key, cleaned));
        }
        return;
    }
    if is_neutral_arg_value(&value) {
        out.push((key, value));
    }
}

/// 用户数据参数清洗后是否为空（模板里的占位符会因此漏出来）。
pub(super) fn user_data_arg_missing(value: &str) -> bool {
    clean_user_data_arg_value(value).is_empty()
}

/// 路径形式的用户数据参数清洗后是否为空。
pub(super) fn user_data_path_missing(path: &std::path::Path) -> bool {
    user_data_arg_missing(&path.display().to_string())
}

pub mod candidate;
mod error;
mod fspaths;
mod import;
mod inspect;
mod paths;
mod plan;
mod run_dir;

pub use candidate::{AdoptCandidate, AdoptProblem, AdoptTarget, RegisteredInstance};
pub use error::AdoptError;
pub use import::{import, ImportOutcome, ImportRequest};
pub use inspect::{inspect, scan, AdoptScan};
pub use plan::{adopt, plan, target_notes, AdoptOutcome, AdoptPlan, AdoptRequest};

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::candidate::AdoptProblem;
    use super::error::AdoptError;
    use super::push_arg;

    /// 码表由宏与 `code()` 从同一份清单生成（加变体不接线是编译错）；这里只钉**顺序唯一**与
    /// 条数，防止同一份清单里重复/漏写一行（漏变体已在编译期拦住）。
    #[test]
    fn all_codes_are_unique_and_have_the_declared_length() {
        for (codes, expected) in [(AdoptProblem::ALL_CODES, 13), (AdoptError::ALL_CODES, 14)] {
            assert_eq!(codes.len(), expected, "码表条数变了：{codes:?}");
            let mut sorted = codes.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), codes.len(), "码表里有重复项：{codes:?}");
        }
    }

    #[test]
    fn args_keep_user_data_paths_and_drop_chinese_diagnostics() {
        let problem = AdoptProblem::ManifestMissing {
            version_id: "樱落怡然客户端".to_owned(),
            path: PathBuf::from("D:/游戏/versions/樱落怡然客户端/樱落怡然客户端.json"),
        };
        let args = problem.args();
        assert!(
            args.iter()
                .any(|(name, value)| *name == "version" && value == "樱落怡然客户端"),
            "用户版本 id 是用户数据，必须放行：{args:?}"
        );
        assert!(
            args.iter()
                .any(|(name, value)| *name == "path" && value.contains("游戏")),
            "用户路径是用户数据，必须放行：{args:?}"
        );

        let mut diagnostic = Vec::new();
        push_arg(&mut diagnostic, "count", "三个", false);
        assert!(
            diagnostic.is_empty(),
            "诊断参数含 CJK 必须被丢弃：{diagnostic:?}"
        );

        let mut user_data = Vec::new();
        push_arg(&mut user_data, "path", "D:/游戏/存档", true);
        assert_eq!(user_data, vec![("path", "D:/游戏/存档".to_owned())]);

        let mut cleaned = Vec::new();
        push_arg(&mut cleaned, "path", "D:/a\u{200b}b", true);
        assert_eq!(
            cleaned,
            vec![("path", "D:/ab".to_owned())],
            "用户数据先剥不可见格式字符，而不是整条丢弃"
        );
    }

    /// M711：清洗后为空 ⇒ `effective_code()` 换成缺参码；模板不再漏占位符。
    #[test]
    fn an_empty_cleaned_adopt_arg_switches_to_the_missing_code() {
        let problem = AdoptProblem::ManifestUnreadable {
            path: PathBuf::from("\u{200b}"),
            message: "io".to_owned(),
        };
        assert!(problem.args().is_empty());
        assert_eq!(
            problem.effective_code(),
            AdoptProblem::CODE_PATH_MISSING,
            "问题码必须换成缺参码"
        );
        assert_eq!(
            AdoptProblem::ManifestUnreadable {
                path: PathBuf::from("\u{200b}D:/game"),
                message: "io".to_owned(),
            }
            .effective_code(),
            "manifest_unreadable",
            "清洗后非空仍走原码"
        );

        let error = AdoptError::UnknownVersion {
            version_id: "\u{200b}".to_owned(),
            version_dir: PathBuf::from("\u{200b}"),
        };
        assert!(error.args().is_empty());
        assert_eq!(error.effective_code(), AdoptError::CODE_PATH_MISSING);
        assert_eq!(
            AdoptError::UnknownVersion {
                version_id: "1.20.1".to_owned(),
                version_dir: PathBuf::from("\u{200b}D:/game/versions"),
            }
            .effective_code(),
            "adopt_version_not_found",
            "清洗后非空仍走原码"
        );
    }

    /// M711：含 U+200B 的用户路径清洗后照常进参数。
    #[test]
    fn a_zero_width_user_path_is_cleaned_not_dropped() {
        let problem = AdoptProblem::ManifestUnreadable {
            path: PathBuf::from("D:/a\u{200b}b/1.20.1.json"),
            message: "io".to_owned(),
        };
        assert_eq!(
            problem.args(),
            vec![("path", "D:/ab/1.20.1.json".to_owned())]
        );
        assert_eq!(problem.effective_code(), "manifest_unreadable");

        let error = AdoptError::TargetNotEmpty {
            path: PathBuf::from("D:/a\u{200b}b"),
        };
        assert_eq!(error.args(), vec![("path", "D:/ab".to_owned())]);
    }
}
