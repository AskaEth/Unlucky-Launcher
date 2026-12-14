//! `small_files_report_the_per_file_floor` 的测量正文（M727）。
//!
//! 用例入口仍在 `engine_mock/concurrency.rs`（保持测试名与计数不变）；这里只放测量与打印。
//! **刻意不写任何时间断言**：地板会随机器与同进程其它用例变化，拿它当门禁就是假红。

use unlucky_core::download::types::ResourceKind;

use super::batch::{disk_floor, levels, print_header, print_sample, run, Batch};

pub(super) async fn small_files_report_the_per_file_floor() {
    let per_file = disk_floor();
    eprintln!("本机每文件本地成本（仅参考，不进断言）：{:?}", per_file);
    let batch = Batch {
        files: 128,
        size: 8 * 1024,
        // 不限速：小文件批次的瓶颈是每文件固定开销，不是带宽。
        pace: None,
        kind: ResourceKind::Library,
    };
    print_header();
    for level in levels() {
        let sample = run(level, &batch, None, &format!("netconc-small-{level}")).await;
        print_sample(&sample);
    }
}
