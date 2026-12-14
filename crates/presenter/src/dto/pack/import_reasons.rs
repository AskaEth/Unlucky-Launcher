//! M692：整合包**导入告警 / 致命失败**的稳定码（`host/addon/pack/convert` 与 `pack/import.rs`）。
//!
//! ## 为什么单立一张表
//!
//! M689 的判定表点名了两条 `Result<_, String>`：基线读写（`addon/import/baseline.rs`）与
//! 「已登记但绑不上导入目录」（`game/install/pack_dir.rs`）。它们的失败经 core 的
//! `ImportIssue::warning` / `ImportError` 走到 presenter，再被界面**原文直画**。这里把码收在一处：
//! core 的 `ImportErrorKind` 码原样转出，core 新加的 `pack.import.baseline.*` / `pack.import.bind.*`
//! 码原样转出，宿主侧那一族（`import_host_*`）也在这里登记——UI 接线表（`app-iced` 的
//! `view/toast/keys/pack_import.rs`）与夹具只认这一份。
//!
//! ## 码 → 目录 key
//!
//! | 码 | 参数 | 什么时候 |
//! |---|---|---|
//! | [`IMPORT_BASELINE_UNREADABLE_CODE`] | `{path}` | 基线读不出来（按「没有基线」处理） |
//! | [`IMPORT_PATH_MISSING_CODE`] | — | 基线路径清洗后为空（换成缺参句） |
//! | [`IMPORT_BASELINE_PACK_MISMATCH_CODE`] | — | 基线属于另一个整合包 |
//! | [`IMPORT_INSTANCE_BOUND_CODE`] | `{target}` | 新实例已绑到导入目录 |
//! | [`IMPORT_INSTANCE_BINDING_FAILED_CODE`] | `{target}` | 档案在、运行目录没指过来 |
//! | `IMPORT_FATAL_PACK_*` | — | core 的包错误（格式 / 清单 / 穿越 / 符号链接 / 限额 / IO） |
//! | `import_integrity` / `import_fetch` / `import_loader` / `import_instance` | — | 导入独有的四类致命失败 |
//! | `IMPORT_HOST_*` | `{detail}` | 宿主侧「目标实例不可用」那一族（M336） |
//!
//! `prose` 是**认不出码时的兜底**（core 原话 / 细节）；`detail` 本身仍在 DTO 的 `message` 格里，
//! 只进日志与老事件回退，界面只画 `reason`。参数里没有 core 的中文散文：要说的细节由模板写全，
//! 用户数据（`{path}` / `{target}`）按白名单口径进参数。

use unlucky_core::addon::import::keys as core_keys;
use unlucky_core::game::install::pack_dir;

use crate::dto::Reason;

/// 基线读不出来（参数 `{path}`；码与 core 的注记 key 同源）。
pub const IMPORT_BASELINE_UNREADABLE_CODE: &str = core_keys::NOTE_BASELINE_UNREADABLE;
/// 基线路径清洗后为空（无参数；模板不含占位符）。
pub const IMPORT_PATH_MISSING_CODE: &str = core_keys::PATH_MISSING;
/// 基线属于另一个整合包（无参数；码与 core 的注记 key 同源）。
pub const IMPORT_BASELINE_PACK_MISMATCH_CODE: &str = core_keys::NOTE_BASELINE_PACK_MISMATCH;
/// 新实例已绑到导入目录（参数 `{target}`）。
pub const IMPORT_INSTANCE_BOUND_CODE: &str = pack_dir::BIND_BOUND_CODE;
/// 新实例已登记但绑不上导入目录（参数 `{target}`；码与 core 的 [`pack_dir::BIND_FAILED_CODE`] 同源）。
pub const IMPORT_INSTANCE_BINDING_FAILED_CODE: &str = pack_dir::BIND_FAILED_CODE;

/// 包格式不认识（`pack_unsupported`）。
pub const IMPORT_FATAL_PACK_UNSUPPORTED_CODE: &str = "pack_unsupported";
/// 清单损坏 / 缺失（`pack_metadata`）。
pub const IMPORT_FATAL_PACK_METADATA_CODE: &str = "pack_metadata";
/// 路径穿越（`pack_traversal`）。
pub const IMPORT_FATAL_PACK_TRAVERSAL_CODE: &str = "pack_traversal";
/// 符号链接条目（`pack_symlink`）。
pub const IMPORT_FATAL_PACK_SYMLINK_CODE: &str = "pack_symlink";
/// 超出安全限额（`pack_limits`）。
pub const IMPORT_FATAL_PACK_LIMITS_CODE: &str = "pack_limits";
/// 本地 IO 失败（`pack_io`）。
pub const IMPORT_FATAL_PACK_IO_CODE: &str = "pack_io";
/// 内容与清单声明不符（`import_integrity`）。
pub const IMPORT_FATAL_INTEGRITY_CODE: &str = "import_integrity";
/// 远端补全在致命情形下失败（`import_fetch`）。
pub const IMPORT_FATAL_FETCH_CODE: &str = "import_fetch";
/// 加载器信息不足（`import_loader`）。
pub const IMPORT_FATAL_LOADER_CODE: &str = "import_loader";
/// 实例登记失败（`import_instance`）。
pub const IMPORT_FATAL_INSTANCE_CODE: &str = "import_instance";

/// 宿主侧：目标目录已存在且非空（与 `TargetProblem::code` 同源）。
pub const IMPORT_HOST_OCCUPIED_CODE: &str = "import_host_occupied";
/// 宿主侧：读不出目标目录。
pub const IMPORT_HOST_UNREADABLE_CODE: &str = "import_host_unreadable";
/// 宿主侧：建不出目标目录。
pub const IMPORT_HOST_CREATE_FAILED_CODE: &str = "import_host_create_failed";
/// 宿主侧：选好的实例算不出游戏目录。
pub const IMPORT_HOST_INSTANCE_GONE_CODE: &str = "import_host_instance_gone";

/// 全部导入**告警 / 注记**码（app-iced 的守卫按它做夹具集合对照；M712 起含缺参码）。
pub const IMPORT_ISSUE_REASON_CODES: &[&str] = &[
    IMPORT_BASELINE_UNREADABLE_CODE,
    IMPORT_PATH_MISSING_CODE,
    IMPORT_BASELINE_PACK_MISMATCH_CODE,
    IMPORT_INSTANCE_BOUND_CODE,
    IMPORT_INSTANCE_BINDING_FAILED_CODE,
];

/// 全部导入**致命**码（core 的十类 + 宿主侧四类）。
pub const IMPORT_FATAL_REASON_CODES: &[&str] = &[
    IMPORT_FATAL_PACK_UNSUPPORTED_CODE,
    IMPORT_FATAL_PACK_METADATA_CODE,
    IMPORT_FATAL_PACK_TRAVERSAL_CODE,
    IMPORT_FATAL_PACK_SYMLINK_CODE,
    IMPORT_FATAL_PACK_LIMITS_CODE,
    IMPORT_FATAL_PACK_IO_CODE,
    IMPORT_FATAL_INTEGRITY_CODE,
    IMPORT_FATAL_FETCH_CODE,
    IMPORT_FATAL_LOADER_CODE,
    IMPORT_FATAL_INSTANCE_CODE,
    IMPORT_HOST_OCCUPIED_CODE,
    IMPORT_HOST_UNREADABLE_CODE,
    IMPORT_HOST_CREATE_FAILED_CODE,
    IMPORT_HOST_INSTANCE_GONE_CODE,
];

/// 稳定码 + 原文 + 参数 → [`Reason`]；`prose` 是**认不出码时的兜底**，不是第二份译文。
#[must_use]
pub fn keyed(code: &str, prose: impl Into<String>, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        prose,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 一条导入告警 / 注记的原因：**只有登记过的码**才给 `Some`，其余留 `None` 让界面回退原文并留
/// 一行 diag（M691 的同一条判据）。这样不会把未接线的 core 注记假装成「已键化」。
#[must_use]
pub fn issue_reason(code: &str, detail: &str, args: Vec<(&'static str, String)>) -> Option<Reason> {
    IMPORT_ISSUE_REASON_CODES
        .contains(&code)
        .then(|| keyed(code, detail, args))
}

/// 一条导入致命失败的原因（core 的码 + 宿主侧的码都在 [`IMPORT_FATAL_REASON_CODES`] 里）。
#[must_use]
pub fn fatal_reason(
    code: &str,
    prose: impl Into<String>,
    args: Vec<(&'static str, String)>,
) -> Reason {
    keyed(code, prose, args)
}

#[cfg(test)]
mod tests {
    use unlucky_core::addon::import::error::ImportErrorKind;
    use unlucky_core::addon::pack::error::PackErrorKind;

    use super::*;

    /// core 的十个致命码：字符串与 `ImportErrorKind::as_str` 同源（core 改名 ⇒ 本表跟着红）。
    #[test]
    fn fatal_codes_mirror_cores_import_error_kinds() {
        let expected = [
            (
                ImportErrorKind::Pack(PackErrorKind::Unsupported),
                IMPORT_FATAL_PACK_UNSUPPORTED_CODE,
            ),
            (
                ImportErrorKind::Pack(PackErrorKind::Metadata),
                IMPORT_FATAL_PACK_METADATA_CODE,
            ),
            (
                ImportErrorKind::Pack(PackErrorKind::Traversal),
                IMPORT_FATAL_PACK_TRAVERSAL_CODE,
            ),
            (
                ImportErrorKind::Pack(PackErrorKind::Symlink),
                IMPORT_FATAL_PACK_SYMLINK_CODE,
            ),
            (
                ImportErrorKind::Pack(PackErrorKind::Limits),
                IMPORT_FATAL_PACK_LIMITS_CODE,
            ),
            (
                ImportErrorKind::Pack(PackErrorKind::Io),
                IMPORT_FATAL_PACK_IO_CODE,
            ),
            (ImportErrorKind::Integrity, IMPORT_FATAL_INTEGRITY_CODE),
            (ImportErrorKind::Fetch, IMPORT_FATAL_FETCH_CODE),
            (ImportErrorKind::Loader, IMPORT_FATAL_LOADER_CODE),
            (ImportErrorKind::Instance, IMPORT_FATAL_INSTANCE_CODE),
        ];
        for (kind, code) in expected {
            assert_eq!(kind.as_str(), code, "core 的码漂了：{kind:?}");
        }
    }

    #[test]
    fn every_code_is_ascii_and_unique() {
        let all: Vec<&str> = IMPORT_ISSUE_REASON_CODES
            .iter()
            .chain(IMPORT_FATAL_REASON_CODES)
            .copied()
            .collect();
        for code in &all {
            assert!(code.is_ascii(), "{code}");
        }
        let mut sorted = all.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "码表里有重复项");
        assert_eq!(IMPORT_ISSUE_REASON_CODES.len(), 5);
        assert_eq!(IMPORT_FATAL_REASON_CODES.len(), 14);
    }

    #[test]
    fn only_declared_issue_codes_get_a_reason() {
        let reason = issue_reason(
            IMPORT_INSTANCE_BINDING_FAILED_CODE,
            "实例已登记但没能绑到导入目录（x）：…",
            vec![("target", "D:/ULL/instances/pack".to_string())],
        )
        .expect("登记过的码必须给 reason");
        assert_eq!(
            reason.code.as_deref(),
            Some(IMPORT_INSTANCE_BINDING_FAILED_CODE)
        );
        assert_eq!(reason.args[0].0, "target");
        assert!(issue_reason("pack.import.note.disabled_suffix", "x", Vec::new()).is_none());
    }
}
