//! M676 / M678：实例闸门与复制失败的句子（`catalog/toast/mod.rs` 的第四段）。
//!
//! M731 从 `catalog/toast.rs` **按连续区间原样搬出**（条目逐字节未改）。码住在 presenter 的
//! `dto::instance_reasons`；中文句逐字等于改前 `gates.rs` 里那几句，`{name}` 的值自带 Rust
//! Debug 引号。段序 = 原单文件顺序：本段挂在两条 `Notice*` 之后、M679 那批之前。

macro_rules! toast_gates_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── M676：实例闸门 / 删除清单（presenter `dto::instance_reasons` 的码）
            //    中文句逐字等于改前 `gates.rs` 里那几句；`{name}` 的值自带 Rust Debug 引号。
            ToastGateBadSegment => ("Refused: {name} is not a single directory name", "拒绝：{name} 不是单个目录名"),
            ToastGateParentUnavailable => ("Directory unavailable ({path}): {reason}", "目录不可用（{path}）：{reason}"),
            ToastGateDirMissing => ("Directory does not exist ({path}): {reason}", "目录不存在（{path}）：{reason}"),
            ToastGateSymlink => ("Refused: {path} is a symbolic link", "拒绝：{path} 是符号链接"),
            ToastGateNotDirectory => ("Refused: {path} is not a directory", "拒绝：{path} 不是目录"),
            ToastGateOutsideParent => ("Refused: {dir} is not under {path}", "拒绝：{dir} 不在 {path} 之下"),
            ToastGateAlreadyExists => ("Refused: {path} already exists", "拒绝：{path} 已存在"),
            ToastGateMetadataFailed => ("Could not read metadata ({path}): {reason}", "读元数据失败（{path}）：{reason}"),
            ToastGateNotInSnapshot => ("Instance {id} is not in the snapshot (it may have just been deleted)", "实例 {id} 不在快照里（可能刚被删除）"),
            ToastGateStale => ("Instance {id} is not in the list (it may have been deleted elsewhere); the list is out of date", "实例 {id} 不在列表里（可能刚在别处被删除），列表已过期"),
            ToastGateLocateFailed => ("Could not re-check the instance: {reason}", "{reason}"),
            ToastGateProfilesUnreadableDelete => ("Could not read the instance list, so ULL cannot confirm whether the version folder is shared; delete cancelled: {reason}", "读实例清单失败，无法确认版本目录是否还被别的实例共用，已取消删除：{reason}"),
            ToastGateProfilesUnreadableCopy => ("Could not read the instance list, so ULL cannot tell whether the new instance id or name is taken; copy cancelled: {reason}", "读实例清单失败，无法判断新实例的 id / 名字是否已被占用，已取消复制：{reason}"),
            ToastDeleteProfilesReadFailed => ("Could not read the instance list: {reason}", "读实例清单失败：{reason}"),
            ToastDeleteProfilesWriteFailed => ("Could not write the instance list back: {reason}", "实例清单写不回去：{reason}"),
            ToastDeleteProfilesReadFailedAfterDir => ("The version folder was deleted, but the instance list could not be read: {reason}", "版本目录已删除，但读实例清单失败：{reason}"),
            ToastDeleteProfilesWriteFailedAfterDir => ("The version folder was deleted, but the instance list could not be written back: {reason}", "版本目录已删除，但实例清单写不回去：{reason}"),
            // ── M678：复制失败（`host/instance_actions/duplicate/`；码在 `dto::instance_reasons`）
            ToastDuplicateDiscovered => ("This is a discovered instance (it has no profile of its own); duplicating it would lose the game root it belongs to, so it is not supported", "这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持"),
            ToastDuplicateNotInProfiles => ("Instance {id} is not in the profile list; duplicating it is not supported", "实例 {id} 不在档案清单里，暂不支持复制"),
            ToastDuplicateManifestMissing => ("The version manifest does not exist ({path}); copy cancelled", "版本清单不存在（{path}），已取消复制"),
            ToastDuplicateConfigReadFailed => ("Could not read the instance settings; copy cancelled: {reason}", "读实例设置失败，已取消复制：{reason}"),
            ToastDuplicateExhausted => ("All {count} candidate names for instance {id} are taken; copy cancelled", "实例 {id} 的 {count} 个候选名都撞车，已取消复制"),
            ToastDuplicateMkdirFailed => ("Could not create the directory ({path}): {reason}", "建目录失败（{path}）：{reason}"),
            ToastDuplicateReadDirFailed => ("Could not read the directory ({path}): {reason}", "读目录失败（{path}）：{reason}"),
            ToastDuplicateMetadataFailed => ("Could not read metadata ({path}): {reason}", "读元数据失败（{path}）：{reason}"),
            ToastDuplicateCopyFileFailed => ("Could not copy the file ({path}): {reason}", "复制失败（{path}）：{reason}"),
            ToastDuplicateReadManifestFailed => ("Could not read the version manifest ({path}): {reason}", "读版本清单失败（{path}）：{reason}"),
            ToastDuplicateManifestInvalidJson => ("The version manifest is not valid JSON ({path}): {error}", "版本清单不是合法 JSON（{path}）：{error}"), // M730：serde_json 英文机器串，保留 {error}
            ToastDuplicateManifestNotObject => ("The version manifest is not a JSON object ({path})", "版本清单不是 JSON 对象（{path}）"),
            ToastDuplicateManifestSerializeFailed => ("Could not serialize the version manifest ({path}): {error}", "版本清单序列化失败（{path}）：{error}"), // M730：同上，保留 {error}
            ToastDuplicateWriteManifestFailed => ("Could not write the version manifest ({path}): {reason}", "写版本清单失败（{path}）：{reason}"),
            ToastDuplicateRemoveOldManifestFailed => ("Could not remove the old version manifest ({path}): {reason}", "删旧版本清单失败（{path}）：{reason}"),
            ToastDuplicateRenameJarFailed => ("Could not rename the jar file ({path}): {reason}", "改 jar 文件名失败（{path}）：{reason}"),
            ToastDuplicateWriteConfigFailed => ("Could not write the instance settings: {reason}", "写实例设置失败（{reason}）"),
            ToastDuplicateWriteProfilesFailed => ("Could not write the instance list back: {reason}", "实例清单写不回去（{reason}）"),
            ToastDuplicateRolledBack => ("The half-copied folder was rolled back", "副本已回滚"),
            ToastDuplicateRollbackFailed => ("Could not roll back the half-copied folder ({reason}); delete {path} manually", "副本回滚失败（{reason}），请手动删除 {path}"),
        } }
    };
}

pub(crate) use toast_gates_entries;
