//! M683：内容安装摘要 / 依赖计划失败的**稳定码**（`ContentFailure.reason` 与
//! `InstallProgressView.message_reasons` 用它们）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::host_reasons`] / [`crate::dto::launch_failure_reasons`] 同一条理由：
//! `unlucky_i18n::Key` 过不了进程边界（i18n 零依赖、`Key` 不 `Serialize`），presenter 只能给
//! **字符串码**；UI 侧接线表（`app/view/toast/keys.rs`）把码映到目录 `Key`。`dto` 是两个 crate
//! 唯一都看得见的边界。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾。这里只定码与参数名：
//! `plan/reasons.rs`（依赖计划的两档失败 / 收口）与 `addon/install.rs`（单文件装入的三条本地失败）
//! 产 [`Reason`] 码段；`detail` 是同一批码的 `code arg=value` 机器串（日志 / 老事件回退），
//! 不再是第二份中文。界面只画 `reason` / `message_reasons`。
//!
//! ## 句子 → 码 → 参数（对照表；中文模板逐字等于改前原句）
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`CONTENT_INSTALL_INCOMPATIBLE_CODE`] | `{count}` | `不兼容所选版本/加载器 {count} 个` |
//! | [`CONTENT_INSTALL_UNREACHABLE_CODE`] | `{count}` | `取不到（网络 / 项目不存在）{count} 个` |
//! | [`CONTENT_INSTALL_ALREADY_INSTALLED_CODE`] | `{count}` | `已装入 {count} 个文件（已下好的不回滚）` |
//! | [`CONTENT_INSTALL_SKIPPED_PRESENT_CODE`] | `{count}` | `跳过 {count} 个已存在的文件` |
//! | [`CONTENT_INSTALL_TRUNCATED_CODE`] | `{items}` | `依赖层数超过上限，未展开：{items}` |
//! | [`CONTENT_INSTALL_RETRY_ONLY_CODE`] | `{count}` `{items}` | `可只重试这 {count} 个：{items}` |
//! | [`CONTENT_INSTALL_DESCRIBE_CODE`] | `{project}` `{message}` | `{project}（{message}）` |
//! | [`CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE`] | `{project}` `{message}` `{required_by}` | `{project}（{message}；被 {required_by} 要求）` |
//! | [`CONTENT_INSTALL_VERSION_MISSING_CODE`] | `{parent}` | `未给版本（被 {parent} 要求）` |
//! | [`CONTENT_INSTALL_UNRESOLVED_ITEM_CODE`] | `{what}` `{parent}` | `{what}（被 {parent} 要求）` |
//! | [`CONTENT_INSTALL_UNRESOLVED_NOTE_CODE`] | `{count}` | `有 {count} 条必备前置只给了版本/文件名、没有项目 id，无法自动解析` |
//! | [`CONTENT_INSTALL_NOTHING_CODE`] | — | `没有要装的文件` |
//! | [`CONTENT_INSTALL_DEPENDENCY_LINE_CODE`] | `{file}` `{required_by}` | `{file}（前置，被 {required_by} 要求）` |
//! | [`CONTENT_INSTALL_FILE_CODE`] | `{file}` | `装了 {file}` |
//! | [`CONTENT_INSTALL_INSTALLED_CODE`] | `{count}` | `装了 {count} 个文件` |
//! | [`CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE`] | `{count}` `{dependencies}` | `装了 {count} 个文件（含 {dependencies} 个前置）` |
//! | [`CONTENT_INSTALL_SKIPPED_CODE`] | `{count}` `{names}` | `跳过 {count} 个（目录里已存在，没有重复下载）：{names}` |
//! | [`CONTENT_INSTALL_KIND_UNSUPPORTED_CODE`] | — | `该内容类型不支持单文件装入` |
//! | [`CONTENT_INSTALL_MKDIR_FAILED_CODE`] | `{path}` `{error}` | `建目录 {path} 失败：{error}` |
//! | [`CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE`] | — | `CurseForge 的文件解析未接通（要带 key 的文件端点；见报告「没验的部分」）` |
//! | [`CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE`] | — | `没有要下载的文件` |
//! | [`CONTENT_INSTALL_DOWNLOAD_PLAN_CODE`] | `{count}` `{dependencies}` | `{count} 个文件（含 {dependencies} 个前置）` |
//!
//! ## 与旧「一行拼好」的差异
//!
//! 旧 `detail` 是多句用 `：` / `；` 拼成的**一行**（M475 的 Toast 胶囊按行数取高）。现在每一句
//! 都是独立的 [`Reason`]：界面把 `message_reasons` 逐句 `render_reason` 后用换行连起来，于是
//! 「两种语言 / 每句逐字」都能各自成立。`detail` 改为 `code arg=value …` 的机器串（日志 / 老事件
//! 回退），不再是第二份中文。
//!
//! 列表参数（`{items}` / `{names}` / `{required_by}`）由 presenter 用 ASCII `", "` 连接，不是旧句的
//! `、`：presenter 不知道当前语言，写死中文标点会让英文界面露中文。**单条列表时与旧句逐字相同**
//! （9 条逐字用例都走单条）；多条时只差分隔符，已在 M683 报告里记为偏离。
//!
//! ## 诊断参数为什么有中文的可能
//!
//! `{message}` / `{error}` 是 core / io 的原话（与 M681 的 `{error}` 同一类），生产运行时可能是
//! 中文；守卫 A 只校验夹具与模板（夹具写语言中立的机器文本），并在文档里写明抓不住运行时。
//! 用户数据参数（`{path}` / `{file}` / `{names}` / `{project}` / `{required_by}`）同样不翻译。

use crate::dto::Reason;

/// 不兼容所选版本/加载器的失败条数（参数 `{count}`）。
pub const CONTENT_INSTALL_INCOMPATIBLE_CODE: &str = "content.install.incompatible";
/// 取不到的失败条数（参数 `{count}`）。
pub const CONTENT_INSTALL_UNREACHABLE_CODE: &str = "content.install.unreachable";
/// 已真落盘的条数（参数 `{count}`）。
pub const CONTENT_INSTALL_ALREADY_INSTALLED_CODE: &str = "content.install.already_installed";
/// 目录里已存在而跳过的条数（参数 `{count}`）。
pub const CONTENT_INSTALL_SKIPPED_PRESENT_CODE: &str = "content.install.skipped_present";
/// 依赖层数截断（参数 `{items}`：项目键列表）。
pub const CONTENT_INSTALL_TRUNCATED_CODE: &str = "content.install.truncated";
/// 可只重试的项目（参数 `{count}` `{items}`）。
pub const CONTENT_INSTALL_RETRY_ONLY_CODE: &str = "content.install.retry_only";
/// 单条失败（参数 `{project}` `{message}`：core 原话）。
pub const CONTENT_INSTALL_DESCRIBE_CODE: &str = "content.install.describe";
/// 单条失败 + 被谁要求（参数 `{project}` `{message}` `{required_by}`）。
pub const CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE: &str = "content.install.describe_required";
/// 只给了版本 / 文件名、没有项目 id 的必备前置（参数 `{parent}`；「未给版本」也在这一条里）。
pub const CONTENT_INSTALL_VERSION_MISSING_CODE: &str = "content.install.version_missing";
/// 有项目键的不可解析必备前置（参数 `{what}` `{parent}`）。
pub const CONTENT_INSTALL_UNRESOLVED_ITEM_CODE: &str = "content.install.unresolved_item";
/// 不可解析必备前置的条数（参数 `{count}`）。
pub const CONTENT_INSTALL_UNRESOLVED_NOTE_CODE: &str = "content.install.unresolved_note";
/// 没有要装的文件。
pub const CONTENT_INSTALL_NOTHING_CODE: &str = "content.install.nothing_to_install";
/// 落盘文件里的前置（参数 `{file}` `{required_by}`）。
pub const CONTENT_INSTALL_DEPENDENCY_LINE_CODE: &str = "content.install.dependency_line";
/// 落盘的根文件（参数 `{file}`；M683 r1：成功摘要不许静默丢掉根文件名）。
pub const CONTENT_INSTALL_FILE_CODE: &str = "content.install.file";
/// 装了 N 个文件（参数 `{count}`）。
pub const CONTENT_INSTALL_INSTALLED_CODE: &str = "content.install.installed";
/// 装了 N 个文件、其中 M 个前置（参数 `{count}` `{dependencies}`）。
pub const CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE: &str = "content.install.installed_with_deps";
/// 跳过 M 个已存在（参数 `{count}` `{names}`）。
pub const CONTENT_INSTALL_SKIPPED_CODE: &str = "content.install.skipped";
/// 该内容类型没有单文件落点（整合包以外的未知类型）。
pub const CONTENT_INSTALL_KIND_UNSUPPORTED_CODE: &str = "content.install.kind_unsupported";
/// 建目录失败（参数 `{path}` `{error}`）。
pub const CONTENT_INSTALL_MKDIR_FAILED_CODE: &str = "content.install.mkdir_failed";
/// CurseForge 的文件解析未接通。
pub const CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE: &str =
    "content.install.curseforge_unsupported";
/// 计划里没有要下载的文件。
pub const CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE: &str = "content.install.nothing_to_download";
/// 计划要下载 N 个文件（参数 `{count}` `{dependencies}`）。
pub const CONTENT_INSTALL_DOWNLOAD_PLAN_CODE: &str = "content.install.download_plan";

/// 全部 M683 稳定码（app-iced 的 args 守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const CONTENT_INSTALL_REASON_CODES: &[&str] = &[
    CONTENT_INSTALL_INCOMPATIBLE_CODE,
    CONTENT_INSTALL_UNREACHABLE_CODE,
    CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
    CONTENT_INSTALL_SKIPPED_PRESENT_CODE,
    CONTENT_INSTALL_TRUNCATED_CODE,
    CONTENT_INSTALL_RETRY_ONLY_CODE,
    CONTENT_INSTALL_DESCRIBE_CODE,
    CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
    CONTENT_INSTALL_VERSION_MISSING_CODE,
    CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
    CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
    CONTENT_INSTALL_NOTHING_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
    CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
    CONTENT_INSTALL_SKIPPED_CODE,
    CONTENT_INSTALL_KIND_UNSUPPORTED_CODE,
    CONTENT_INSTALL_MKDIR_FAILED_CODE,
    CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE,
    CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE,
    CONTENT_INSTALL_DOWNLOAD_PLAN_CODE,
    CONTENT_INSTALL_FILE_CODE,
];

/// 稳定码 + 参数 → [`Reason`]（`prose` 落码本身，与 [`crate::dto::host_reasons::keyed`] 同一口径）。
///
/// 参数名的类型是 `&'static str`，与目录占位符逐字相同。
pub fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        code,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_reason_carries_code_args_and_the_code_as_prose() {
        let reason = keyed(
            CONTENT_INSTALL_INCOMPATIBLE_CODE,
            vec![("count", "1".to_string())],
        );
        assert_eq!(
            reason.code.as_deref(),
            Some(CONTENT_INSTALL_INCOMPATIBLE_CODE)
        );
        assert_eq!(
            reason.prose, CONTENT_INSTALL_INCOMPATIBLE_CODE,
            "prose 落码本身：目录认不出时能 grep，不画空白"
        );
        assert_eq!(reason.args, vec![("count".to_string(), "1".to_string())]);
    }

    #[test]
    fn every_code_is_registered_once() {
        let mut sorted = CONTENT_INSTALL_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(
            count, 22,
            "22 句 + r1 的根文件名一句（`truncated` 在 report / summary 共用一条码）；新增 / 删除码时必须同步更新这张表与目录"
        );
    }
}
