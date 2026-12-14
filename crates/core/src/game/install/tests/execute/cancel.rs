//! 取消语义：开工前取消（一个文件都不起）/ 运行中取消（剩余 item 连 `install_one` 都不进）。
//!
//! 两条都要求在 CI 里零网络：开工前取消时 jar 不在盘上但执行压根不跑；运行中取消时
//! 文件全在盘上，`install_one` 直接判 Skipped。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::download::ResourceKind;
use crate::game::install::execute::{execute_with_cancel, FileOutcome};
use crate::game::install::plan::{FileRole, PlanFile};
use crate::game::layout::GameLayout;

use super::{client_manifest, engine, plan_for, sha1_of, temp_root, write_file};

/// **取消：一个文件都不下、版本清单不落盘**（M105 的「半成品不许变成品」）。
///
/// 标志**开工前**就置位 ⇒ 走「一个文件都不起」那条路，全程零网络（所以这条能进 CI，
/// 真网络的那条在 `crates/presenter/src/host/cancel_tests.rs`，`#[ignore]` 守着）。
///
/// 抓得住：取消返回 `Cancelled` 大类、`version_json` 没写、盘上没多出 jar。
/// 抓不住：在飞的文件被掐断的那一刻（那要真网络 + 真字节流，见 presenter 的实测装置）。
#[tokio::test]
async fn cancelling_before_the_first_file_downloads_nothing_and_writes_no_manifest() {
    let root = temp_root("cancel");
    let layout = GameLayout::new(&root);
    // jar **不在**盘上：真跑就会去下（本用例不许它跑起来）
    let sha1 = "3f".repeat(20);
    let resolved = client_manifest(&sha1, 32);
    let plan = plan_for(&layout, &resolved, None);

    let cancel = std::sync::atomic::AtomicBool::new(true);
    let error = execute_with_cancel(&engine(&root), &plan, 4, None, Some(&cancel))
        .await
        .expect_err("取消了就不要返回 report");
    assert_eq!(
        error.kind(),
        crate::game::install::InstallErrorKind::Cancelled,
        "取消是独立大类，不是网络/IO 失败"
    );
    assert!(
        !plan.version_json_path.is_file(),
        "取消后不许落版本清单（否则半成品会被当成已安装）"
    );
    assert!(!layout.version_jar("1.20.1").is_file(), "一个文件都不该下");
    std::fs::remove_dir_all(&root).ok();
}

/// **取消之后，剩下的文件连 `install_one` 都不许进**（复审 P2-1 的守门，p1）。
///
/// 现场（修前）：标志检查只写在 `select` 的右支，而 `select` 先轮询左支 —— 左支第一次 poll
/// 就把 `engine.download(…)` 派出去了。于是取消后 `buffer_unordered` 立刻让出槽位、流继续被拉，
/// **每一个剩余 item 都会各发一次整文件 sha1 + 一次请求**，1.20.1 那种四位数文件的 plan 会一直
/// 走到列表末尾；盘上已就绪的文件第一 poll 就 `Ready` ⇒ 还会各回调一次 `sink`。
///
/// 这条用例把它钉成可数的东西：三个文件全在盘上（`install_one` 直接判 Skipped、零网络），
/// 并发 1，`sink` 第一次回调时置取消标志 —— 于是「取消后还剩几个文件被处理」= `sink` 的调用次数。
/// 修好后必须是 **1**（只有第一个），修前是 **3**。
///
/// 抓得住：`async move` 开头那句 `if is_cancelled(cancel) { return None; }` 被删掉/挪到 `select` 右支。
/// 抓不住：在飞的那一个文件被掐断的时机（那要真字节流，见 presenter 的真网络装置）。
#[tokio::test]
async fn cancelling_mid_run_stops_creating_remaining_files() {
    let root = temp_root("cancel-mid");
    let layout = GameLayout::new(&root);
    let jar = b"client jar payload".to_vec();
    let sha1 = sha1_of(&jar);
    write_file(&layout.version_jar("1.20.1"), &jar);
    let resolved = client_manifest(&sha1, jar.len() as u64);
    let mut plan = plan_for(&layout, &resolved, None);

    // 再挂两个"已在盘上"的库文件：内容与声明的 sha1 一致 ⇒ 跳过判定成立、零网络。
    for name in ["org.example:a:1.0", "org.example:b:1.0"] {
        let bytes = format!("payload for {name}").into_bytes();
        let dest = root
            .join("libraries")
            .join(format!("{}.jar", name.replace(':', "-")));
        write_file(&dest, &bytes);
        plan.files.push(PlanFile {
            role: FileRole::Library,
            name: name.to_string(),
            url: format!("https://example.invalid/{name}.jar"),
            sha1: Some(sha1_of(&bytes)),
            size: Some(bytes.len() as u64),
            dest,
            resource: ResourceKind::Library,
        });
    }
    assert_eq!(plan.files.len(), 3, "三个文件全在盘上 ⇒ 全程零网络");

    let seen = Arc::new(AtomicUsize::new(0));
    // `sink` 是 `Fn + 'static`，所以标志也必须 `Arc` 进来；第一次回调就置取消。
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sink_seen = Arc::clone(&seen);
    let sink_flag = Arc::clone(&flag);
    let sink: crate::game::install::ProgressSink = Arc::new(move |_outcome: &FileOutcome| {
        sink_seen.fetch_add(1, Ordering::SeqCst);
        sink_flag.store(true, Ordering::SeqCst);
    });

    let error = execute_with_cancel(&engine(&root), &plan, 1, Some(sink), Some(flag.as_ref()))
        .await
        .expect_err("取消之后不许返回成功 report");
    assert_eq!(
        error.kind(),
        crate::game::install::InstallErrorKind::Cancelled
    );
    assert_eq!(
        seen.load(Ordering::SeqCst),
        1,
        "取消只该让**第一个**文件走完回调；剩下的 item 必须连 install_one 都不进\
         （修前这里会是 3：每个剩余文件各多算一次 sha1、各多发一次请求）"
    );
    assert!(!plan.version_json_path.is_file(), "取消后不许落版本清单");
    std::fs::remove_dir_all(&root).ok();
}
