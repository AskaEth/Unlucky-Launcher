//! **M645**：崩溃窗的正文/结论按**会话 id** 从**后台**读它自己的盘。
//!
//! 三组用例（拆文件守 400 行硬线）：
//!
//! | 文件 | 用例 |
//! |---|---|
//! | `regression.rs` | ① A 在跑/页面看 A、B 崩；② 反向；③ M644 回归（B 收尾不动 A 的页头/选中项） |
//! | `async_cases.rs` | A 慢读先出壳 + 加载态；B 作业回流后正文正确；C 读失败退化成空态 |
//! | `fixture.rs` | 真盘夹具（索引 + JSONL）、事件夹具、推作业的 seam |
//!
//! 读盘走生产的后台作业（`CoreHost::spawn_session_snapshot`）；`fixture::wait_for_crash_body`
//! 只是用例侧的「把作业推完」，与 `host::logs_open_fixture::drain_into` 是同一种 seam。
//!
//! 变异证明（本单报告里贴了实跑）：把 `app/view/logs/crash_read.rs::start_crash_snapshot`
//! 的后台作业改回**同步读**（`CoreHost::session_snapshot` + 当场填正文、不置 `loading`），
//! `async_cases` 的用例 A 立刻红。

mod async_cases;
mod fixture;
mod regression;
