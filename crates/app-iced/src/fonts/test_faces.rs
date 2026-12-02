//! 单测用的「本机字面表」钉子（M641）：**只租给「需要在没有中文字体的机器上判出
//! `NeedsDownload`」的测试**。
//!
//! 为什么要它：`system_faces()` 读 iced 的全局字体库，不可注入；而构造期禁网那条用例必须在一台
//! 「中文环境 + 没有中文字体」的机器上才走得到 `Step::Start`（开发机装了中文字体，走不到）。这里
//! 给一张**假字面表**，`system_faces()` 在测试构建里先看它。
//!
//! 纪律：它是**进程级**状态。调用方要么把用例放进独立进程（既有先例：
//! `fonts::tests::resolving_fonts_never_starts_a_download`），要么自己保证没有并行用例同时在读它。
//! 生产构建里本模块不参与编译（`#[cfg(test)] mod test_faces;`）。

use std::sync::Mutex;

use super::Face;

/// 覆盖本机的字面表（`None` = 关闭覆盖，回到真字体库）。
pub(crate) fn set_test_faces(families: Option<&[&str]>) {
    let faces = families.map(|families| {
        families
            .iter()
            .map(|family| Face {
                family: (*family).to_owned(),
                weight: 400,
            })
            .collect::<Vec<_>>()
    });
    *slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = faces;
}

/// 当前的覆盖值（`None` = 没钉、走真字体库）。
pub(super) fn override_faces() -> Option<Vec<Face>> {
    slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn slot() -> &'static Mutex<Option<Vec<Face>>> {
    static FACES: Mutex<Option<Vec<Face>>> = Mutex::new(None);
    &FACES
}
