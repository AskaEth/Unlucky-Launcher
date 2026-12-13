//! 换页日志的判据（M542）：[`Kind::name`](super::super::transition::Kind::name) 在**产品路径**上有了消费点。
//!
//! 两条：①行文形状（纯函数，直接断言字符串——不必去截 stderr）；②**真走** `motion::observe`
//! （`app/update/motion_sync.rs` 每拍调的那个产品入口）之后，`launcher.log` 里真的有那一行。
//! 只测①等于只测了一个 `format!`，测不到「谁写了它、什么时候写」。

use unlucky_design::motion::MotionScale;

use super::super::transition::{page_log_line, Kind};
use super::super::{configure_for_test, observe, reset};

/// 一行里必须有结论（`page=`）和判它的三个输入（`screen=` / `rank=` / `detail=`）。
#[test]
fn the_line_names_the_kind_and_the_three_inputs_it_was_judged_from() {
    assert_eq!(
        page_log_line(Kind::Peer { forward: true }, Some(3), Some(1), None),
        "page=peer-forward screen=Some(3) rank=Some(1) detail=None"
    );
    // 五档各有稳定名字（`Kind::name` 的映射就是这条日志的结论列）。
    for (kind, name) in [
        (Kind::Boot, "boot"),
        (Kind::Peer { forward: false }, "peer-back"),
        (Kind::Push, "push"),
        (Kind::Pop, "pop"),
    ] {
        assert!(
            page_log_line(kind, None, None, Some("instance-7"))
                .starts_with(&format!("page={name} ")),
            "{name}: 名字不在行首"
        );
    }
}

/// **接线**：走产品入口 `observe` 之后，日志里有那一行（三档判据各一条：首屏 / 同级 / 进深层）。
#[test]
fn a_real_page_switch_writes_one_motion_line_into_the_launcher_log() {
    // 与 `app/diag.rs` 的滚动闸、`app/dialog/tests.rs` 的启动事实闸串行：三处都动同一个进程级单例目录。
    let _guard = crate::app::diag::LOG_STATE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = std::env::temp_dir().join(format!("ull-m542-pagelog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建夹具目录");
    unlucky_core::launch::launcher_log::set_dir(&dir);

    reset();
    configure_for_test(MotionScale::STANDARD, None);
    // 首屏（进程内第一次看到归 pages 画的屏）；同级向右（屏标识与导航次序都往后）；进深层（屏没变、
    // 详情有值）。三条都是 `Pump::observe` 的真实判据分支。屏键 / 次序 / 详情**故意用别的用例不用的值**
    // ——日志目录是进程级单例，并行跑用例时别人写的行会落进同一个文件（断言只认这三行）。
    observe(Some(42), Some(7), None);
    observe(Some(43), Some(8), None);
    observe(Some(43), Some(8), Some("m542-page-log"));

    let path = dir.join(unlucky_core::launch::launcher_log::FILE_NAME);
    let text = std::fs::read_to_string(&path).expect("launcher.log");
    for want in [
        "[motion] page=boot screen=Some(42) rank=Some(7) detail=None",
        "[motion] page=peer-forward screen=Some(43) rank=Some(8) detail=None",
        "[motion] page=push screen=Some(43) rank=Some(8) detail=Some(\"m542-page-log\")",
    ] {
        assert!(text.contains(want), "日志里缺这一行：{want}\n---\n{text}");
    }
    // 抓得住：删掉 `observe` 里那次 `log_page_start`（三行全缺，本条红）；改 `Kind::name` 的映射
    // （`peer-forward` → `forward`，本条红）；把三个入参传反（`screen` / `rank` 互换，本条红）。
    // 抓不住：日志行的**时机**（是不是赶在 `view` 之前）——那要真窗口跑一次看 stderr。

    reset();
    let _ = std::fs::remove_dir_all(&dir);
}
