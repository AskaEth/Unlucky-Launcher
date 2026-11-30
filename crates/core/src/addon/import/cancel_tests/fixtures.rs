//! `cancel_tests` 的夹具与观测辅助：mrpack 构造、取消回调、目录快照。
//!
//! 从 `cancel_tests.rs` 拆出只为行数；五个端到端用例仍在父模块。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::super::cancel::ImportCancel;
use super::super::report::{ImportProgress, ImportProgressSink, ImportStage};
use crate::addon::temp::TempRoot;

/// 一份只含覆盖内容的 mrpack 清单（`files` 为空 ⇒ 全部内容来自 `overrides/`，无远端条目）。
const INDEX: &str = r#"{
  "game": "minecraft",
  "formatVersion": 1,
  "versionId": "1.0.0",
  "name": "Cancelable",
  "files": [],
  "dependencies": {"minecraft": "1.20.1", "fabric-loader": "0.15.11"}
}
"#;

/// 手造 mrpack（`entries` 是 `overrides/` 下的实例内路径与字节）。
fn mrpack(tag: &str, entries: &[(&str, &[u8])]) -> (TempRoot, PathBuf) {
    let root = TempRoot::new(tag);
    let source = root.join("src");
    write_file(&source.join("modrinth.index.json"), INDEX.as_bytes());
    for (path, bytes) in entries {
        write_file(&source.join("overrides").join(path), bytes);
    }
    let pack = root.join("pack.mrpack");
    zip_dir(&source, &pack);
    (root, pack)
}

/// 三个文件的包。
pub(super) fn three_files(tag: &str) -> (TempRoot, PathBuf) {
    mrpack(
        tag,
        &[
            ("mods/a.jar", b"pack a"),
            ("mods/b.jar", b"pack b"),
            ("mods/c.jar", b"pack c"),
        ],
    )
}

pub(super) fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("建目录");
    }
    std::fs::write(path, bytes).expect("写文件");
}

fn zip_dir(source: &Path, target: &Path) {
    let file = std::fs::File::create(target).expect("建 zip");
    let mut writer = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let dir = source.join(&relative);
        let mut children: Vec<_> = std::fs::read_dir(&dir)
            .expect("读目录")
            .collect::<Result<Vec<_>, _>>()
            .expect("目录项");
        children.sort_by_key(std::fs::DirEntry::file_name);
        for child in children {
            let relative = relative.join(child.file_name());
            if child.file_type().expect("类型").is_dir() {
                pending.push(relative);
                continue;
            }
            let bytes = std::fs::read(child.path()).expect("读夹具文件");
            let entry = relative.to_string_lossy().replace('\\', "/");
            writer.start_file(entry, options).expect("写 zip 条目");
            writer.write_all(&bytes).expect("写 zip 内容");
        }
    }
    writer.finish().expect("收尾 zip");
}

/// 在**指定阶段的第一条进度事件**上置位取消（= 用户此刻点了取消）。
pub(super) fn cancel_on(token: &ImportCancel, stage: ImportStage) -> ImportProgressSink {
    let token = token.clone();
    Arc::new(move |progress: &ImportProgress| {
        if progress.stage == stage {
            token.cancel();
        }
    })
}

/// 数**解压阶段**的进度条数，并在第一条上置位取消（这是解压循环检查点唯一的可观测判据：
/// 有它 ⇒ 第一条之后立刻停 = 1；删掉 ⇒ 一路解完 = 文件条数）。
pub(super) fn cancel_on_first_extract_counting(
    token: &ImportCancel,
) -> (ImportProgressSink, Arc<AtomicUsize>) {
    let token = token.clone();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let sink: ImportProgressSink = Arc::new(move |progress: &ImportProgress| {
        if progress.stage != ImportStage::Extract {
            return;
        }
        if seen.fetch_add(1, Ordering::SeqCst) == 0 {
            token.cancel();
        }
    });
    (sink, count)
}

/// 在**合并态第二条逐文件进度**上置位取消。合并是排序后逐文件搬：第 0 条是基线
/// （`.ull/pack-baseline.json`，`.` 排最前），第 1 条才是 `mods/a.jar`——`done == 1` 正好是
/// "用户那个被覆盖的文件已经搬进去、后面还有"的窗口，journal 回滚要接住的正是这一刻。
pub(super) fn cancel_on_second_merged_file(token: &ImportCancel) -> ImportProgressSink {
    let token = token.clone();
    Arc::new(move |progress: &ImportProgress| {
        if progress.stage == ImportStage::Commit && progress.done == 1 {
            token.cancel();
        }
    })
}

/// 目标目录里全部文件的实例内相对路径（排序后）：钉"取消后与导入前逐文件相同"。
pub(super) fn files_under(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map(|tail| tail.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            out.push(relative);
        }
    }
    out.sort();
    out
}

/// 父目录里有没有遗留的暂存目录（`.<name>.ull-import-<pid>-<seq>`）。
pub(super) fn stray_staging(parent: &Path) -> Vec<String> {
    std::fs::read_dir(parent)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .filter(|name| name.contains(".ull-import-"))
                .collect()
        })
        .unwrap_or_default()
}
