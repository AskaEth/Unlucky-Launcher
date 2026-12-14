//! M684：版本安装（`host/install.rs` / `install/routes.rs` / `install_processors.rs`）的**稳定码**。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::content_reasons`] / [`crate::dto::host_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界（i18n 零依赖、`Key` 不 `Serialize`），presenter 只能给**字符串码**；UI 侧接线表
//! （`app/view/toast/keys.rs`）把码映到目录 `Key`。`dto` 是两个 crate 唯一都看得见的边界。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾。这里只定码与参数名：安装管线
//! （`run` / `install_vanilla` / `install_loader` / `stage`）与它的文案助手产 [`Reason`] 码段；
//! `progress.message` / `ContentFailure.detail` 是同一批码的 `code arg=value` 机器串（日志 / 老事件
//! 回退），不再是第二份中文。界面只画 `message_reasons` / `reason`。
//!
//! ## 句子 → 码 → 参数（对照表；中文模板逐字等于改前原句）
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`INSTALL_CANCELLED_CODE`] | — | `已取消：剩下的文件没有开始下载，已下好的文件保留（重装续用），实例未登记` |
//! | [`INSTALL_NO_VERSION_CODE`] | — | `没有选择版本` |
//! | [`INSTALL_UNSUPPORTED_LOADER_CODE`] | `{loader}` | `{loader} 还没有接入安装管线（目前支持原版 + Fabric/Quilt/Forge/NeoForge/LiteLoader）；如果别的启动器已经装好了这个版本，可以在实例页用「导入已有版本」把它只读接进来（不复制文件），否则请换成受支持的加载器。` |
//! | [`INSTALL_METER_LOCK_CODE`] | — | `进度锁失效` |
//! | [`INSTALL_STAGE_PLANNING_CODE`] | — | `正在解析版本清单…` |
//! | [`INSTALL_STAGE_REGISTERING_CODE`] | — | `正在登记实例…` |
//! | [`INSTALL_FINISHED_CODE`] | `{name}` `{loader}` | `已安装 {name}（{loader}）` |
//! | [`INSTALL_REGISTER_FAILED_CODE`] | `{error}` | `登记实例失败：{error}` |
//! | [`INSTALL_ERROR_CODE`] | `{error}` | `{error}` |
//! | [`INSTALL_ERROR_HINT_CODE`] | `{error}` `{hint}` | `{error}（{hint}）` |
//! | [`INSTALL_INCOMPLETE_CODE`] | `{failed}` `{total}` `{details}` | `{failed} 个文件没下成（共 {total} 个）：{details}` |
//! | [`INSTALL_LOG_HINT_CODE`] | `{path}` | `日志：{path}`（旧句是 `{reason}（日志：{path}）` 的括号段，现单列一行） |
//! | [`INSTALL_PLAN_INCOMPLETE_CODE`] | `{version}` `{warnings}` | `版本 {version} 装不全：{warnings}` |
//! | [`INSTALL_STAGE_DOWNLOADING_CODE`] | `{count}` | `开始下载 {count} 个文件…` |
//! | [`INSTALL_UNKNOWN_LOADER_CODE`] | `{loader}` | `未知加载器 {loader}`（旧句的反引号已去掉，见偏离 3） |
//! | [`INSTALL_STAGE_LOADER_DOWNLOADING_CODE`] | `{count}` | `开始下载加载器库（{count} 个文件）…` |
//! | [`INSTALL_PROCESSORS_PLANNING_CODE`] | — | `正在组 installer 处理器计划…` |
//! | [`INSTALL_PROCESSORS_LIBRARIES_CODE`] | `{count}` | `下载 installer 依赖库（{count} 个文件）…` |
//! | [`INSTALL_PROCESSORS_RUNNING_CODE`] | `{total}` `{java}` | `运行 installer 处理器 0/{total}（{java}）…` |
//! | [`INSTALL_PROCESSORS_DONE_CODE`] | `{executed}` `{skipped}` | `installer 处理器完成（执行 {executed} 步、跳过 {skipped} 步），正在写入版本清单…` |
//! | [`INSTALL_PROCESSORS_STEP_CODE`] | `{index}` `{total}` `{label}` `{ms}` | `installer 处理器 {index}/{total}：{label}（{ms} ms）` |
//! | [`INSTALL_PROCESSORS_STEP_SKIPPED_CODE`] | `{index}` `{total}` `{label}` | `installer 处理器 {index}/{total}：{label}（产物已就绪，跳过）` |
//! | [`INSTALL_PROCESSORS_ERROR_CODE`] | `{message}` `{kind}` | `{message}（{kind}）` |
//! | [`INSTALL_PROCESSORS_ERROR_HINT_CODE`] | `{message}` `{kind}` `{hint}` | `{message}（{kind}）；建议：{hint}` |
//! | [`INSTALL_JAVA_MISSING_CODE`] | `{required}` `{managed}` | `跑 installer 需要 {required}，但一个可用的 Java 运行时都没找到；请到「Java」页安装托管 JDK，或把 JAVA_HOME 指向可用的 JDK（托管目录 {managed}）` |
//! | [`INSTALL_LIBRARIES_FAILED_CODE`] | `{failed}` `{total}` `{details}` | `installer 依赖库没下全（{failed} 个失败，共 {total} 个）：{details}` |
//! | [`INSTALL_METADATA_MISSING_CODE`] | `{loader}` `{version}` | `{loader} {version} 需要跑 installer processors，但没拿到 install profile / installer 路径；重跑一次即可（元数据缓存可能不完整）` |
//!
//! ## 与旧「一行拼好」的差异
//!
//! 1. **失败 = 两行**：旧 Toast 是 `{reason}（日志：{path}）` 一行；现在 `message_reasons` 是
//!    `[主句, 日志：path]` 两行（面板逐行画，Toast 只画主句——与 M683 的「Toast 画主句、面板画全量」
//!    同一口径）。日志路径没丢，失败面板里逐字可见，且「打开日志」按钮仍在。
//! 2. **列表分隔符**：`{details}` / `{warnings}` 由 presenter 用 ASCII `", "` / `": "` 连接（旧句是
//!    `；` / `：`）。presenter 不知道当前语言，写死中文标点会让英文界面露中文；**单条时只差一个
//!    ASCII 冒号**（`lib.jar: 连接超时` vs 旧 `lib.jar：连接超时`），已在报告里记为偏离。
//! 3. `java_label` 的「主版本未知」改成语言中立的 `Java ? · {origin}`（该片段只嵌在进度句里）。
//! 4. `install.unknown_loader` 去掉旧句的反引号：i18n 的
//!    `no_user_visible_string_carries_markdown_backticks` 判据禁止用户可见文案带 markdown 反引号
//!    （渲染层没有内联代码通道，反引号会原样上屏）；与 M681 的 `account_not_found` 同一处置。
//! 5. `install.error` 的英文模板带 `Install failed: ` 前缀（中文仍是 core 原话 `{error}`）：
//!    目录判据 `chinese_catalog_is_actually_chinese` 要求中英两侧不完全相同，而中文句必须逐字保持
//!    「core 原话」。
//! 6. **K8 起四条 legacy**：`install.error` / `install.error_hint`（core `InstallError`）与
//!    `install.processors.error` / `install.processors.error_hint`（`ProcessorError`）不再由
//!    presenter 产出——它改发 core 的 `install_*` / `processor_*` 码（句子在
//!    `catalog/install_failure.rs`）。四条 Key 留着给老事件回退。
//!
//! ## 诊断参数为什么有中文的可能
//!
//! `{error}` / `{message}` / `{hint}` 是 core / io 的原话（与 M683 的 `{message}` 同一类），生产运行时
//! 可能是中文；守卫 A 只校验夹具与模板（夹具写语言中立的机器文本），抓不住运行时字符串。用户数据
//! 参数（`{name}` / `{version}` / `{path}` / `{label}` / `{loader}`）同样不翻译。

use crate::dto::Reason;

/// 用户取消（无参数）。
pub const INSTALL_CANCELLED_CODE: &str = "install.cancelled";
/// 没有选择版本（无参数）。
pub const INSTALL_NO_VERSION_CODE: &str = "install.no_version";
/// 加载器没有安装管线（参数 `{loader}`）。
pub const INSTALL_UNSUPPORTED_LOADER_CODE: &str = "install.unsupported_loader";
/// 进度锁失效（无参数）。
pub const INSTALL_METER_LOCK_CODE: &str = "install.meter_lock";
/// 解析版本清单（无参数）。
pub const INSTALL_STAGE_PLANNING_CODE: &str = "install.stage.planning";
/// 登记实例（无参数）。
pub const INSTALL_STAGE_REGISTERING_CODE: &str = "install.stage.registering";
/// 安装完成（参数 `{name}` `{loader}`）。
pub const INSTALL_FINISHED_CODE: &str = "install.finished";
/// 登记实例失败（参数 `{error}`）。
pub const INSTALL_REGISTER_FAILED_CODE: &str = "install.register_failed";
/// core 安装错误（参数 `{error}`）。
pub const INSTALL_ERROR_CODE: &str = "install.error";
/// core 安装错误 + 提示（参数 `{error}` `{hint}`）。
pub const INSTALL_ERROR_HINT_CODE: &str = "install.error_hint";
/// 有文件没下成（参数 `{failed}` `{total}` `{details}`）。
pub const INSTALL_INCOMPLETE_CODE: &str = "install.incomplete";
/// 日志路径（参数 `{path}`）。
pub const INSTALL_LOG_HINT_CODE: &str = "install.log_hint";
/// 版本装不全（参数 `{version}` `{warnings}`）。
pub const INSTALL_PLAN_INCOMPLETE_CODE: &str = "install.plan_incomplete";
/// 开始下载原版文件（参数 `{count}`）。
pub const INSTALL_STAGE_DOWNLOADING_CODE: &str = "install.stage.downloading";
/// 未知加载器（参数 `{loader}`）。
pub const INSTALL_UNKNOWN_LOADER_CODE: &str = "install.unknown_loader";
/// 开始下载加载器库（参数 `{count}`）。
pub const INSTALL_STAGE_LOADER_DOWNLOADING_CODE: &str = "install.stage.loader_downloading";
/// 组 installer 处理器计划（无参数）。
pub const INSTALL_PROCESSORS_PLANNING_CODE: &str = "install.processors.planning";
/// 下载 installer 依赖库（参数 `{count}`）。
pub const INSTALL_PROCESSORS_LIBRARIES_CODE: &str = "install.processors.libraries";
/// 运行 installer 处理器（参数 `{total}` `{java}`）。
pub const INSTALL_PROCESSORS_RUNNING_CODE: &str = "install.processors.running";
/// 处理器完成（参数 `{executed}` `{skipped}`）。
pub const INSTALL_PROCESSORS_DONE_CODE: &str = "install.processors.done";
/// 单步完成（参数 `{index}` `{total}` `{label}` `{ms}`）。
pub const INSTALL_PROCESSORS_STEP_CODE: &str = "install.processors.step";
/// 单步跳过（参数 `{index}` `{total}` `{label}`）。
pub const INSTALL_PROCESSORS_STEP_SKIPPED_CODE: &str = "install.processors.step_skipped";
/// 处理器错误（参数 `{message}` `{kind}`）。
pub const INSTALL_PROCESSORS_ERROR_CODE: &str = "install.processors.error";
/// 处理器错误 + 建议（参数 `{message}` `{kind}` `{hint}`）。
pub const INSTALL_PROCESSORS_ERROR_HINT_CODE: &str = "install.processors.error_hint";
/// 找不到可用的 Java（参数 `{required}` `{managed}`）。
pub const INSTALL_JAVA_MISSING_CODE: &str = "install.java_missing";
/// 依赖库没下全（参数 `{failed}` `{total}` `{details}`）。
pub const INSTALL_LIBRARIES_FAILED_CODE: &str = "install.libraries_failed";
/// installer 元数据不全（参数 `{loader}` `{version}`）。
pub const INSTALL_METADATA_MISSING_CODE: &str = "install.metadata_missing";

/// 全部 M684 稳定码（app-iced 的 args 守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const INSTALL_REASON_CODES: &[&str] = &[
    INSTALL_CANCELLED_CODE,
    INSTALL_NO_VERSION_CODE,
    INSTALL_UNSUPPORTED_LOADER_CODE,
    INSTALL_METER_LOCK_CODE,
    INSTALL_STAGE_PLANNING_CODE,
    INSTALL_STAGE_REGISTERING_CODE,
    INSTALL_FINISHED_CODE,
    INSTALL_REGISTER_FAILED_CODE,
    INSTALL_ERROR_CODE,
    INSTALL_ERROR_HINT_CODE,
    INSTALL_INCOMPLETE_CODE,
    INSTALL_LOG_HINT_CODE,
    INSTALL_PLAN_INCOMPLETE_CODE,
    INSTALL_STAGE_DOWNLOADING_CODE,
    INSTALL_UNKNOWN_LOADER_CODE,
    INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
    INSTALL_PROCESSORS_PLANNING_CODE,
    INSTALL_PROCESSORS_LIBRARIES_CODE,
    INSTALL_PROCESSORS_RUNNING_CODE,
    INSTALL_PROCESSORS_DONE_CODE,
    INSTALL_PROCESSORS_STEP_CODE,
    INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
    INSTALL_PROCESSORS_ERROR_CODE,
    INSTALL_PROCESSORS_ERROR_HINT_CODE,
    INSTALL_JAVA_MISSING_CODE,
    INSTALL_LIBRARIES_FAILED_CODE,
    INSTALL_METADATA_MISSING_CODE,
];

/// 稳定码 + 参数 → [`Reason`]（`prose` 落码本身，与 [`crate::dto::content_reasons::keyed`] 同一口径）。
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

/// 无参数的那种（同一构造点的快捷方式）。
pub fn plain(code: &'static str) -> Reason {
    keyed(code, Vec::new())
}

/// 一条码段的日志形状（`install.incomplete failed=2 total=10 details=…`）。
///
/// 与 `host/addon/plan/reasons.rs::debug_line` 同一口径：`progress.message` /
/// `ContentFailure.detail` 只装这个机器串，不装第二份中文。
#[must_use]
pub fn machine_line(reason: &Reason) -> String {
    let code = reason.code.as_deref().unwrap_or("<no-code>");
    if reason.args.is_empty() {
        code.to_string()
    } else {
        let args = reason
            .args
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{code} {args}")
    }
}

/// 装日志一行：机器串 + **prose 原文**（core 的中文说明 / stderr 尾部）。
///
/// `prose` 与码相同的那些码段（`install_reason` / `install_plain_reason` 的产物）只落机器串，
/// 不重复一遍码；只有 `Reason::keyed` 带出的 core 原话才追加在 `|` 后面。界面读 `reason`，
/// 日志读这一行——旧中文不丢，也不上屏。
#[must_use]
pub fn log_line(reason: &Reason) -> String {
    let machine = machine_line(reason);
    let code = reason.code.as_deref().unwrap_or("");
    if reason.prose.is_empty() || reason.prose == code {
        machine
    } else {
        format!("{machine} | {}", reason.prose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_reason_carries_code_args_and_the_code_as_prose() {
        let reason = keyed(
            INSTALL_INCOMPLETE_CODE,
            vec![
                ("failed", "2".to_string()),
                ("total", "10".to_string()),
                ("details", "a.jar: timeout".to_string()),
            ],
        );
        assert_eq!(reason.code.as_deref(), Some(INSTALL_INCOMPLETE_CODE));
        assert_eq!(
            reason.prose, INSTALL_INCOMPLETE_CODE,
            "prose 落码本身：目录认不出时能 grep，不画空白"
        );
        assert_eq!(
            machine_line(&reason),
            "install.incomplete failed=2 total=10 details=a.jar: timeout"
        );
        assert_eq!(
            log_line(&reason),
            "install.incomplete failed=2 total=10 details=a.jar: timeout",
            "prose 与码相同的码段不重复码"
        );
        let with_prose = crate::dto::Reason::keyed("install_network", "连接超时", Vec::new());
        assert_eq!(
            log_line(&with_prose),
            "install_network | 连接超时",
            "core 原话只进日志，不丢"
        );
        assert_eq!(
            machine_line(&plain(INSTALL_NO_VERSION_CODE)),
            INSTALL_NO_VERSION_CODE
        );
    }

    #[test]
    fn every_code_is_registered_once() {
        let mut sorted = INSTALL_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(
            count, 27,
            "27 条码；新增 / 删除码时必须同步更新这张表、目录、接线表与夹具"
        );
    }
}
