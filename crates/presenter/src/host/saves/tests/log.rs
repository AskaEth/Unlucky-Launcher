//! M736：saves 的 GUI 失败落 `.ULL/logs/saves.log`（从 `tests/write.rs` 拆出：那边贴 400 行）。
//!
//! 抓得住：`dispatch` / `finish` 把失败丢了（只上屏不落盘）、行格式丢了码或原文。
//! 抓不住：日志文件打不开时静默降级（那是刻意行为，见 `install_journal` 的三条纪律）。

use super::super::*;
use super::{fixture, world, ID};

#[test]
fn gui_failures_land_in_the_saves_log() {
    let (_root, env, run) = fixture("saves-log");
    world(&run, "Taken");
    let (tx, rx) = super::super::super::job::channel();

    dispatch(
        env.clone(),
        tx,
        SavesCommand::RenameWorld {
            id: ID.to_string(),
            dir: "Nope".to_string(),
            to: "Fresh".to_string(),
        },
        false,
    );
    let task = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("host 没有回结果");
    assert!(matches!(task, crate::host::HostTask::Saves(_)));

    let log = std::fs::read_to_string(env.layout.logs().join("saves.log")).expect("saves.log 存在");
    assert!(log.contains("Nope: saves.write.not_found"), "{log}");
    assert!(log.contains("| "), "core 原文也要留下：{log}");
    assert!(log.contains("[WriteMissing]"), "{log}");
}
