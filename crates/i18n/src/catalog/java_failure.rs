//! K7：Java / Termux 回退链与安装失败的**稳定码 → 句子**（M700 已给 `code()` / `args()`）。
//!
//! 两份来源各六 / 四句：
//!
//! - core 的 `JavaError` 六类（`java_network` … `java_probe`）；
//! - 回退链一跳的四种结局（`java_attempt_hit` … `java_attempt_failed`）。
//!
//! Termux 细分码（`termux.*`）**故意没有模板**：按裁决先只留在 `detail()` / 日志里，上屏仍走
//! `java.*` 的通用句（Termux 用户少、句子长；要细分另开一单）。
//!
//! 模板参数只允许 `{major}` / `{vendor}` / `{majors}` / `{path}` / `{status}` / `{dir}`，且只在
//! 该码**必然带这个参数**时才用——否则渲染层会把 `{major}` 原样留在屏幕上。`java.*` 六句因此
//! 不带占位符（同一种 kind 的构造点参数并不一致）；只有 `java_attempt_unsupported` 的
//! `{major}` / `{majors}` 是构造点保证的（`AttemptOutcome::Unsupported { major }` + `args()`）。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节；本域**追加在链尾**
//! （`launch_failure_entries` 之后），于是 `Key::ALL` 顺序 = 金表顺序 = 先 main 的全部域，最后本域
//! （金表只追加不重排）。

macro_rules! java_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── JavaError 六类（`error.code()`）
            JavaFailureNetwork => (
                "The Java download failed: no mirror answered",
                "Java 下载失败：没有镜像应答"
            ),
            JavaFailureMetadata => (
                "The Java metadata is unusable: no matching release",
                "Java 元数据不可用：没有匹配的发行版"
            ),
            JavaFailureIntegrity => (
                "The downloaded JDK failed its checksum check",
                "下载的 JDK 校验不通过"
            ),
            JavaFailureIo => (
                "A file operation failed while handling Java",
                "处理 Java 时文件操作失败"
            ),
            JavaFailureUnsupported => (
                "This platform or Java version has no JDK build",
                "这个平台或 Java 版本没有可用的 JDK 构建"
            ),
            JavaFailureProbe => (
                "The installed Java could not start or does not match the requested version",
                "装好的 Java 跑不起来或版本不符"
            ),
            // ── 回退链一跳的四种结局（`VendorAttempt::code()`）
            JavaAttemptHit => (
                "This vendor returned a usable archive",
                "这家发行版给出了可用的归档"
            ),
            JavaAttemptUnsupported => (
                "This vendor does not ship Java {major} (it offers {majors})",
                "这家发行版没有 Java {major}（它提供 {majors}）"
            ),
            JavaAttemptSkipped => (
                "Skipped on purpose (not a capability limit)",
                "主动跳过（不是能力问题）"
            ),
            JavaAttemptFailed => (
                "This vendor was tried and failed",
                "这家发行版试过但失败了"
            ),
        } }
    };
}

pub(crate) use java_failure_entries;
