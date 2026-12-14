//! M673 / M731：实例删除 / 复制回执与失败恢复的句子（`catalog/toast/mod.rs` 的第二段）。
//!
//! 本段原先在 `catalog/toast.rs` 的中段；M731 拆卷时**按连续区间原样搬出**（条目逐字节未改），
//! 装配链里紧随 `toast_entries`。码住在 presenter 的 `dto::instance_reasons`（M676 / M678）。
//! 这一段同时夹着 `install.rs` / `handle.rs` / `instance_actions.rs` 的几条回执——它们在原文件里
//! 就落在这组删除 / 复制句之间，按连续区间切才不需要重排（重排会平移金表）。

macro_rules! toast_instance_ops_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 实例删除 / 复制（instance_actions*.rs）
            ToastDeleteWhileRunning => ("The game is running; close it before deleting", "游戏正在运行，先退出再删除"),
            ToastDeleteCleanedStale => (
                "Removed the stale entry (the version folder was already gone)",
                "已清理残留清单项（版本目录已不存在）"
            ),
            ToastDeleteNothingToClean => (
                "The version folder is missing, and there is no such instance in the list",
                "版本目录不存在，清单里也没有这条实例"
            ),
            ToastDuplicateWhileRunning => ("The game is running; close it before duplicating", "游戏正在运行，先退出再复制"),
            ToastLaunchAlreadyRunning => ("This instance is already starting or running", "这个实例已经在启动/运行中"),
            // ── 安装（install.rs）
            ToastInstallDone => ("Install finished; the instance is registered", "安装完成，实例已登记"),
            // ── 版本清单 / 加载器版本（handle.rs）
            ToastVersionListFailed => ("Could not fetch the version list: {reason}", "拉取版本清单失败：{reason}"),
            ToastLoaderVersionsFailed => ("Could not fetch {kind} loader versions: {reason}", "取不到 {kind} 的加载器版本：{reason}"),
            // ── 打开文件夹（instance_actions.rs）
            ToastOpenFolderFailed => ("Could not open the instance folder: {reason}", "打开实例目录失败：{reason}"),
            // ── 删除的失败恢复（instance_actions.rs）
            ToastDeletingInProgress => ("Instance {id} is being deleted", "实例 {id} 正在删除中"),
            ToastSharedRemoved => (
                "Only this entry was removed ({name}): another instance ({sharers}) shares the version folder {dir}, so the files were kept. To delete them for good, deal with the other instance first or clean that folder manually.",
                "已只移除本条档案（「{name}」）：另一个实例（{sharers}）共用版本目录 {dir}，文件已保留。要彻底删除请先处理另一个实例，或手动清理该目录"
            ),
            ToastDeleteDirFailed => ("Could not delete the version folder ({path}): {reason}", "删除版本目录失败（{path}）：{reason}"),
            ToastDeleteProfileFailed => ("The version folder was deleted, but {reason}", "版本目录已删除，但{reason}"),
            ToastDeleted => ("Deleted instance {name}", "已删除实例「{name}」"),
            ToastDuplicated => ("Duplicated the instance; created {name}", "已复制实例，创建了「{name}」"),
        } }
    };
}

pub(crate) use toast_instance_ops_entries;
