//! M730：实例闸门 / 删除清单 / 复制失败的**缺参兜底**句。
//!
//! 码住在 presenter 的 `dto::instance_reasons`：`instance.path_missing` / `instance.reason_missing`。
//! 两个模板都**不含占位符**——生产端在用户数据路径清洗后为空、或语言中立原因取不到时换用它们。
//!
//! ## 为什么保留两条 `{error}`
//!
//! `instance.duplicate.manifest_invalid_json` / `manifest_serialize_failed` 的值来自
//! `serde_json::Error::to_string()`（`expected value at line 1 column 1` 这类固定英文机器串），
//! 不随系统界面语言变化，所以留在 `catalog/toast.rs` 的 `{error}` 口径，不迁 `{reason}`。
//! 其余闸门 / 清单 / 复制句的来源是 `io::Error` / `GameError` / `PlatformError`，会随系统语言变，
//! M730 已全部改 `{reason}`。
//!
//! 本域**追加在链尾**（`saves_write_prose_entries` 之后），金表只追加不重排。

macro_rules! instance_missing_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 缺参兜底（模板不含占位符）
            InstancePathMissing => (
                "The instance path is empty or unusable; refresh the instance list and try again",
                "实例路径为空或不可用；请刷新实例列表后再试"
            ),
            InstanceReasonMissing => (
                "The file system did not report a reason; try again, and check the log if it keeps failing",
                "文件系统没有给出原因；请重试，反复失败请查看日志"
            ),
        } }
    };
}

pub(crate) use instance_missing_entries;
