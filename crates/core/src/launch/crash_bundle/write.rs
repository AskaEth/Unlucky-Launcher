//! 诊断包的写入流程（`write_bundle` / `write_entry`）。
//!
//! 从 `crash_bundle.rs` 拆出（M701 复审：那边贴 400 行）。对调用方路径不变：
//! [`crate::launch::crash_bundle::write_bundle`] 仍是同一签名。
//!
//! ## 不做的事
//!
//! 不判断崩溃原因（那是诊断引擎 `diagnose` 的活），不改任何图片之外的二进制，不联网。打包只读盘。
//!
//! ## 为什么不是只收头部
//!
//! 崩溃证据在**尾部**——会话 JSONL 的最后几行是 `exit` 事件与 stderr，`latest.log` 的栈也在尾。
//! 只留头部的包等于「证据是残的，而用户不知道」，所以超限时按头 + 尾截断。

use std::fs::File;
use std::io::Write;
use std::path::Path;

use super::clip::clip_text;
use super::error::zip_reason;
use super::{
    entry_over_total, entry_truncated, entry_unreadable, unique_name, Bundle, BundleError,
    BundleSpec, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES,
};

/// 把 `spec` 打成一个 zip 写到 `target`（父目录不存在会建）。
///
/// # Errors
/// 目录 / zip / 清单任一步断掉时返回 [`BundleError`]；上屏用 `code()` + `args()`。
pub fn write_bundle(spec: &BundleSpec, target: &Path) -> Result<Bundle, BundleError> {
    let redactor = spec.redactor();

    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|source| BundleError::Dir {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }
    let file = File::create(target).map_err(|source| BundleError::Pack {
        path: target.to_path_buf(),
        source,
    })?;
    let mut zip = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    // 名字与清单**先在同一个循环里长出来**：`files` 段只列真进了包的条目，
    // 谁被跳过、谁被截断都在 `collected` 段写明（r1 复审 P2-2 的修法）。
    let names = spec.entry_names();
    let mut listed: Vec<String> = Vec::new();
    let mut collected: Vec<String> = Vec::new();
    let mut total: u64 = 0;
    let mut files = 0usize;
    let mut truncated = 0usize;
    let mut used: Vec<String> = Vec::new();

    for (index, entry) in spec.entries.iter().enumerate() {
        let name = unique_name(&mut used, &names[index]);
        let Ok(bytes) = std::fs::read(&entry.path) else {
            collected.push(entry_unreadable(&name));
            continue;
        };
        let original_len = bytes.len();
        // **唯一的通路**：解码 → 脱敏 → 按字符边界截断（见 `clip.rs` 的模块文档）。
        // 没有「二进制原样」分支，所以也不存在「截坏一个字就整份跳过脱敏」的旁路
        // （r2 复审 P2-1）。`lossy` 保证任何字节序列都能进脱敏器。
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let scrubbed = redactor.scrub(&text).into_owned();
        let budget = MAX_TOTAL_BYTES.saturating_sub(total).min(MAX_ENTRY_BYTES);
        let mut kept = scrubbed;
        if kept.len() as u64 > budget {
            let Some(clipped) = clip_text(&kept, budget) else {
                collected.push(entry_over_total(&name));
                truncated += 1;
                continue;
            };
            kept = clipped;
            collected.push(entry_truncated(&name, kept.len(), original_len));
            truncated += 1;
        }
        let body = kept.into_bytes();
        total += body.len() as u64;
        files += 1;
        listed.push(format!("- {name}  <- {}", entry.path.display()));
        write_entry(&mut zip, &name, &body, options)?;
    }

    let mut manifest = spec.header(&listed);
    if !collected.is_empty() {
        manifest.push_str("\ncollected\n---------\n");
        for line in collected {
            manifest.push_str(&line);
            manifest.push('\n');
        }
    }
    write_entry(
        &mut zip,
        "manifest.txt",
        redactor.scrub(&manifest).as_bytes(),
        options,
    )?;
    zip.finish().map_err(|error| BundleError::Finalize {
        reason: zip_reason(&error),
    })?;

    let bytes = std::fs::metadata(target)
        .map(|meta| meta.len())
        .unwrap_or(0);
    Ok(Bundle {
        path: target.to_path_buf(),
        bytes,
        files,
        truncated,
    })
}

fn write_entry(
    zip: &mut zip::ZipWriter<File>,
    name: &str,
    body: &[u8],
    options: zip::write::SimpleFileOptions,
) -> Result<(), BundleError> {
    zip.start_file(name, options)
        .map_err(|error| BundleError::EntryStart {
            entry: name.to_string(),
            reason: zip_reason(&error),
        })?;
    zip.write_all(body)
        .map_err(|source| BundleError::EntryWrite {
            entry: name.to_string(),
            source,
        })
}

#[cfg(test)]
mod tests;
