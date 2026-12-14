//! 金表第二十一段：M730 实例闸门 / 清单 / 复制的两个缺参兜底句。
//!
//! 顺序 = `catalog/instance_missing.rs` 的声明顺序 = [`super::rows`] 链尾（`tail20` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "InstancePathMissing",
        "The instance path is empty or unusable; refresh the instance list and try again",
        "实例路径为空或不可用；请刷新实例列表后再试",
    ),
    (
        "InstanceReasonMissing",
        "The file system did not report a reason; try again, and check the log if it keeps failing",
        "文件系统没有给出原因；请重试，反复失败请查看日志",
    ),
];
