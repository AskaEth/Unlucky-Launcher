//! K8：安装错误（`InstallError` 六类）与 installer 处理器错误（`ProcessorError` 六类）的**码 → 句子**。
//!
//! 码的产地是 core：`InstallErrorKind::as_str()`（`install_*`）与 `ProcessorErrorKind::as_str()`
//! （`processor_*`）。本域只放句子；模板参数只用语言中立的机器事实：
//!
//! - `{version}`（用户给的版本 id）与 `{status}`（下载大类 / 退出码）**生产上一定有值**，所以
//!   可以进模板；
//! - `{path}` / `{file}` / `{library}` / `{source}` 是 core 的 `args()` 随错误带上的事实，按变体
//!   不一定存在，只随 `Reason` 过边界（日志 / 后续句子），不进模板——否则缺参数时占位符会
//!   原样上屏。
//!
//! 中文 `Display` / hint / stderr 尾部只留在 `prose` / 日志里；本域的写法刻意与 core 的
//! `Display` 不同形，于是「原文有没有漏上屏」在渲染用例里可测。
//!
//! 本域挂在装配链**最后**（`mods_saves_failure_entries` 之后），金表只追加不重排。

macro_rules! install_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── InstallError 六类（`InstallErrorKind::as_str`）
            InstallFailureVersionNotFound => (
                "Version {version} is not in the version list or the local versions folder",
                "版本 {version} 不在版本清单里，也不在本地 versions/ 下"
            ),
            InstallFailureNetwork => (
                "The network request failed ({status}); check your connection or mirror settings",
                "网络请求失败（{status}）；检查网络或镜像设置"
            ),
            InstallFailureIntegrity => (
                "Downloaded content did not match its checksum; the mirror may be serving a different file",
                "下载内容与校验值不符；镜像可能给了不同的文件"
            ),
            InstallFailureIo => (
                "Reading or writing installation files failed; check disk permissions and free space",
                "安装文件读写失败；检查磁盘权限与剩余空间"
            ),
            InstallFailureMetadata => (
                "The version metadata could not be read or parsed; run the install again",
                "版本元数据读不出来或解析失败；重跑一次安装"
            ),
            InstallFailureCancelled => (
                "Cancelled: the remaining files were not started; finished files are kept (a reinstall resumes)",
                "已取消：剩下的文件没有开始下载，已下好的文件保留（重装续用）"
            ),
            // ── ProcessorError 六类（`ProcessorErrorKind::as_str`）
            ProcessorFailurePlan => (
                "The installer profile has a problem; switch to another loader version or run the install again",
                "installer 的 install profile 形状不对；换一个加载器版本或重跑一次安装"
            ),
            ProcessorFailureJava => (
                "No usable Java runtime was found for the installer; install a managed JDK on the Java page",
                "跑 installer 找不到可用的 Java；到「Java」页安装托管 JDK"
            ),
            ProcessorFailureLibrary => (
                "An installer dependency is missing from disk; run the install again to fill it in",
                "installer 依赖库不在盘上；重跑一次安装会补齐"
            ),
            ProcessorFailureFailed => (
                "An installer processor failed (exit code {status}); check the Java version and disk permissions",
                "installer 处理器执行失败（退出码 {status}）；确认 Java 版本与磁盘权限"
            ),
            ProcessorFailureOutput => (
                "An installer processor finished but its output is missing; check disk permissions or antivirus blocking",
                "installer 处理器跑完了但产物没落盘；检查磁盘权限或杀软拦截"
            ),
            ProcessorFailureIo => (
                "Reading or writing installer files failed; check disk permissions or antivirus blocking",
                "读写 installer 文件失败；检查磁盘权限与杀软拦截"
            ),
        } }
    };
}

pub(crate) use install_failure_entries;
