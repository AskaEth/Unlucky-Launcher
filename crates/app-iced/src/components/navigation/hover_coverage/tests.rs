//! 三条跨站点机械核对的实现（M537）：扫描原语 / 站点登记表 / 时间轴入口的归口核对。
//!
//! 住在 `hover_coverage/tests/` 而不是 `hover_coverage/` 是**有意的**：这几份文件里写满了
//! `button(` / `layer_color(` 的样本字符串（扫描器自己的体检），而**扫描会跳过 `tests.rs` 与
//! `/tests/` 下的文件**（见 `scan::is_test_module`）。放在外面会让核对把自己数成站点。

mod readers;
mod scan;
mod sites;
