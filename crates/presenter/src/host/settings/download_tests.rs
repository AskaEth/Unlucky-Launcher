//! 下载设置组的「**生效值**」守门（P3-5 / P3-3）。
//!
//! 这一组画的是引擎真的会用的那个数，不是文件里那串字节。两者的判定在 core
//! （`DownloadTuning::from_raw`：越界/坏值回落出厂，`0` 落成「只试一次」），这里守的是
//! 「宿主把哪个数交给页面」以及「文件原值与生效值不一致时那句话有没有出现」。
//!
//! 构造真文件：手改坏值绕不过 `store.set` 的 schema 校验，所以测试**直接写 `launcher.json`**
//! ——这正是用户手改文件的现场（`document::load` 对坏值只记 `LoadProblem`、原样保留）。
//!
//! M531：本文件现在只剩夹具与 `mod` 声明——原先内联的 6 条用例按主题搬进同目录，
//! **改什么去哪找看这张表**：
//!
//! | 文件 | 收什么 |
//! |---|---|
//! | `download_tests/effective_values.rs` | 行上画的是生效值：越界 `9999` → 出厂 8 并写明原值；文件值合规 ⇒ 不许冒出「原值 …」 |
//! | `download_tests/bad_value_shapes.rs` | 「手改坏值」的每一种形态（负数 / 非整数 / 浮点 / 布尔 / `null`）与 `retry_limit = 0` 落成「只试一次」 |
//! | `download_tests/keys_to_engine.rs` | 键从文件走到引擎：`gh_proxy` 三态（空 / `off` / 前缀）与三个超时键（吞吐下限 / 无进展窗口 / 请求上界） |
//! | `download_tests/selection_and_proxy.rs` | M294 源选择两键与 M295 代理两键（含「用不了的代理」那一行的回落提示） |
//!
//! 五个夹具（`env_with` / `row` / `chosen` / `note_code` / `arg`）留在本文件——三个子模块都靠
//! `use super::*;` 把它们取走，要动夹具只改这一处。

use super::*;
use crate::dto::find_row;
use std::path::PathBuf;

/// 一个装好「手写 `launcher.json`」的数据根。`json` 是整个文件的顶层对象。
pub(super) fn env_with(tag: &str, json: serde_json::Value) -> (PathBuf, HostEnv) {
    let dir = std::env::temp_dir().join(format!("ull-download-group-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config 目录");
    std::fs::write(
        dir.join(".ULL/config/launcher.json"),
        serde_json::to_string_pretty(&json).expect("序列化"),
    )
    .expect("写 launcher.json");
    let env = HostEnv::at_root(&dir);
    (dir, env)
}

/// 某一行（走页面同一条 `find_row`）。
pub(super) fn row<'a>(group: &'a SettingGroupView, key: &str) -> &'a SettingRowView {
    find_row(std::slice::from_ref(group), key).unwrap_or_else(|| panic!("{key} 这一行不在组里"))
}

/// 选项表里被选中的那一项（页面正是按 `selected` 下标画选中的 chip）。
pub(super) fn chosen(row: &SettingRowView) -> &str {
    row.options
        .get(usize::try_from(row.selected).expect("下标非负"))
        .map_or("<越界下标>", String::as_str)
}

/// 行上的**条件第二段**的码；`None` = 这一行没有第二段（M477 之前它是拼进 `description` 的一句中文）。
pub(super) fn note_code(row: &SettingRowView) -> Option<&str> {
    row.note_key.as_deref()
}

/// 一行的模板参数（`<缺参>` 会让断言直接红，比 `unwrap` 好读）。
pub(super) fn arg<'a>(row: &'a SettingRowView, name: &str) -> &'a str {
    row.args.get(name).map_or("<缺参>", String::as_str)
}

/// M531：行上画的是生效值（越界 `9999` → 出厂 8 + 原值；合规值不许有第二段）。
#[path = "download_tests/effective_values.rs"]
mod effective_values;

/// M531：「手改坏值」的每一种形态（负数 / 非整数 / 浮点 / 布尔 / `null`）与 `retry_limit = 0`。
#[path = "download_tests/bad_value_shapes.rs"]
mod bad_value_shapes;

/// M531：键从文件走到引擎（`gh_proxy` 三态 + 三个超时键）。
#[path = "download_tests/keys_to_engine.rs"]
mod keys_to_engine;

/// M294 / M295：源选择两键 + 代理两键（原先就在这个文件里）。
#[path = "download_tests/selection_and_proxy.rs"]
mod selection_and_proxy;
