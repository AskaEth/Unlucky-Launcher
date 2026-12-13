//! M690：打开目录 / 启动参数校验 / 存档读写的失败句（`catalog/toast.rs` 之后的链尾续段）。
//!
//! 为什么单开一个文件：`catalog/toast.rs` 已贴 400 行硬线（398），再往里追加任何 key 都会越线；
//! 而「挂在链尾」是既有纪律（中间插入会平移其后所有 key，金表整片红）。装配顺序见
//! [`crate::catalog`] 的 `toast_m690_entries` 一项。
//!
//! ## 码与句子的对应
//!
//! 码住在 presenter 的 `dto::host_reasons` / `dto::launch_args_reasons` / `dto::saves_reasons`；
//! 这里只放句子。中文逐字等于改前 core 的 `Display`（`platform/opener.rs` 三句、
//! `game/launch_overrides.rs` 三句）与 presenter 自己拼的两句（`host/saves.rs`）。
//!
//! 打开目录的三句**不带**「打开实例目录失败：」外层：同一个 `Reason` 同时供实例页 Toast 与
//! 存档页红字（后者的外层已经是「打开文件夹失败：…」），带前缀会在存档页出现两层前缀。
//!
//! ## 参数
//!
//! `{path}` / `{program}` / `{text}` / `{value}` / `{address}` / `{options}` / `{id}` 是数据位；
//! `{error}` 是其它域 core / OS 的原文；存档那一格已改 `{reason}`（M709：`io_reason` 的中立串 /
//! 写路径的 slug），英文界面里不再出现 OS 的本地化文本。

macro_rules! toast_m690_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── M690：打开目录（`dto::host_reasons`；`platform/opener.rs` 的 OpenError）
            ToastOpenDirMissing => ("Directory not found ({path}): {error}", "找不到目录（{path}）：{error}"),
            ToastOpenDirNotADirectory => ("Not a directory ({path})", "不是目录（{path}）"),
            ToastOpenDirLaunchFailed => ("Could not start the file manager ({program}): {error}", "拉起失败（{program}）：{error}"),
            // ── M690：启动参数校验（`dto::launch_args_reasons`；`game/launch_overrides.rs`）
            ToastLaunchArgsMemoryNotInteger => ("Memory must be an integer (MiB); got {text}", "内存需要是整数（MiB），收到 {text}"),
            ToastLaunchArgsMemoryOutOfRange => ("Memory is out of range ({min}~{max} MiB); got {value}", "内存超出范围（{min}~{max} MiB），收到 {value}"),
            ToastLaunchArgsBackendUnknown => ("Unknown graphics backend {text} (accepted: {options})", "无法识别的图形后端 {text}（只接受 {options}）"),
            ToastLaunchArgsConfigWriteFailed => ("Could not write the instance settings: {error}", "写实例设置失败：{error}"),
            ToastLaunchArgsInstanceFailed => ("Could not prepare the instance: {error}", "准备实例失败：{error}"),
            // ── M690：存档视图的键化 reason（`dto::saves_reasons`；`host/saves.rs`）
            ToastSavesInstanceUnavailable => ("Instance {id} is not in the snapshot (it may have just been deleted)", "实例 {id} 不在快照里（可能刚被删除）"),
            // M709：`{error}` → `{reason}`（`io_reason` 的中立串 / 写路径 slug）
            ToastSavesFsFailure => ("{path}: {reason}", "{path}：{reason}"),
        } }
    };
}

pub(crate) use toast_m690_entries;
