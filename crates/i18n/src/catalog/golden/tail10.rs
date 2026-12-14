//! 金表第十段：K7 Java / Termux 回退链与安装失败的 **10 条**文案（六类 + 四结局）。
//!
//! 顺序 = `catalog/java_failure.rs` 的声明顺序 = [`super::rows`] 链尾（`tail9` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "JavaFailureNetwork",
        "The Java download failed: no mirror answered",
        "Java 下载失败：没有镜像应答",
    ),
    (
        "JavaFailureMetadata",
        "The Java metadata is unusable: no matching release",
        "Java 元数据不可用：没有匹配的发行版",
    ),
    (
        "JavaFailureIntegrity",
        "The downloaded JDK failed its checksum check",
        "下载的 JDK 校验不通过",
    ),
    (
        "JavaFailureIo",
        "A file operation failed while handling Java",
        "处理 Java 时文件操作失败",
    ),
    (
        "JavaFailureUnsupported",
        "This platform or Java version has no JDK build",
        "这个平台或 Java 版本没有可用的 JDK 构建",
    ),
    (
        "JavaFailureProbe",
        "The installed Java could not start or does not match the requested version",
        "装好的 Java 跑不起来或版本不符",
    ),
    (
        "JavaAttemptHit",
        "This vendor returned a usable archive",
        "这家发行版给出了可用的归档",
    ),
    (
        "JavaAttemptUnsupported",
        "This vendor does not ship Java {major} (it offers {majors})",
        "这家发行版没有 Java {major}（它提供 {majors}）",
    ),
    (
        "JavaAttemptSkipped",
        "Skipped on purpose (not a capability limit)",
        "主动跳过（不是能力问题）",
    ),
    (
        "JavaAttemptFailed",
        "This vendor was tried and failed",
        "这家发行版试过但失败了",
    ),
];
