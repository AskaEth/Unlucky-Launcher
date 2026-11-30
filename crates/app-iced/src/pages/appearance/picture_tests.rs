//! `super`（背景层像素）的单测：纯函数 / 命中判据 / 整条模糊链路的单测。
//!
//! M466 从 `picture.rs` 搬到本文件（那边加完「设置位 + 取证开关」两个入口后贴到 400 行硬线）：
//! **纯搬移**，原有三条用例一字未动，只多两条 M466 的判据。

use super::*;

fn key() -> BlurKey {
    key_with(10, 12_000, Some((1, 2)))
}

/// 造一个只改某一维的键（避开 macro 里的结构体字面量被 rustfmt 撑成 6 行）。
fn key_with(len: u64, sigma_milli: u32, modified: Option<(u64, u32)>) -> BlurKey {
    BlurKey {
        path: "a.png".to_owned(),
        len,
        modified,
        sigma_milli,
    }
}

/// 造一张能被 `::image` 读回来的临时 png，返回路径与像素尺寸。
fn temp_png(label: &str, width: u32, height: u32) -> (std::path::PathBuf, Vec<u8>) {
    let path = std::env::temp_dir().join(format!("ull-m466-{label}-{}.png", std::process::id()));
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|index| [(index % width) as u8, (index / width) as u8, 128, 255])
        .collect();
    ::image::save_buffer(&path, &pixels, width, height, ::image::ColorType::Rgba8)
        .expect("写临时 png");
    (path, pixels)
}

#[test]
fn sigma_is_off_until_explicitly_switched_on_with_a_legal_value() {
    for off in ["", "  ", "0", "-4", "nan", "inf", "blur"] {
        assert_eq!(blur_sigma(Some(off)), None, "{off:?} 必须等于关");
    }
    assert_eq!(blur_sigma(None), None);
    assert_eq!(blur_sigma(Some("on")), Some(BLUR_SIGMA_DEFAULT));
    assert_eq!(blur_sigma(Some("YES")), Some(BLUR_SIGMA_DEFAULT));
    assert_eq!(blur_sigma(Some(" 18 ")), Some(18.0));
    // 超界钳位：右界挡住「糊成一块色」，左界挡住 σ=0 的无意义重算。
    assert_eq!(blur_sigma(Some("999")), Some(BLUR_SIGMA_RANGE.1));
    assert_eq!(blur_sigma(Some("0.01")), Some(BLUR_SIGMA_RANGE.0));
    // 工作副本：长边钉在 BLUR_EDGE（两个方向），小图不放大。
    assert_eq!(work_size((1920, 1080)), (768, 432));
    assert_eq!(work_size((1080, 1920)), (432, 768));
    assert_eq!(work_size((400, 300)), (400, 300));
    assert_eq!(work_size((0, 0)), (1, 1));
}

/// **M466 判据 ②（设置那一半）**：设置关 ⇒ σ 是 `None`，取证开关可以单独把这一条路打开。
///
/// 三条语义在这里定死：①设置关 + 没有取证开关 = **真的不走**这条路径（不是「σ 很小」）；
/// ②设置开 = 默认档；③取证开关（`ULL_APPEARANCE_BG_BLUR`）**覆盖设置**——它只影响这次进程，
/// 出图取证要靠它把同一个二进制跑成两种样子（D30）。
///
/// 抓得住：把 `resolve_sigma` 写成「设置关也返回默认 σ」（一次 `unwrap_or(BLUR_SIGMA_DEFAULT)`
/// 就够了）——第一条断言立刻红；也抓得住「取证开关被设置覆盖」（第三条红）。
/// 抓不住：`state.bg_blur` 有没有真的被落盘的键灌上（那由 `app` 侧的往返用例守）。
#[test]
fn the_setting_and_the_evidence_switch_decide_the_sigma() {
    // ① 关 = 不糊（这条就是「设置改成关 ⇒ 那条路径不参与」的第一半）
    assert_eq!(resolve_sigma(false, None), None);
    // ② 开 = 默认档
    assert_eq!(resolve_sigma(true, None), Some(BLUR_SIGMA_DEFAULT));
    // ③ 取证开关覆盖设置，**两个方向**都覆盖：给 σ、以及强制关
    assert_eq!(resolve_sigma(false, Some(Some(18.0))), Some(18.0));
    assert_eq!(resolve_sigma(true, Some(Some(18.0))), Some(18.0));
    assert_eq!(
        resolve_sigma(true, Some(None)),
        None,
        "取证开关必须能把「默认开」的构建强制关掉（出对照图 / 量代价都靠它）"
    );
    // ④ 开关原文 → 覆盖值。词表是 M435 的老口径：给了值就一定有结论（不是 σ 就是关），
    //    只有「没设 / 空串」不覆盖（那时听设置）。
    for word in ["off", "OFF", " no ", "False", "0", "-4", "blur"] {
        assert_eq!(blur_override(Some(word)), Some(None), "{word:?} 必须强制关");
    }
    assert_eq!(blur_override(None), None, "没设 = 听设置");
    assert_eq!(blur_override(Some("")), None, "空串 = 听设置");
    assert_eq!(blur_override(Some("  ")), None, "空白 = 听设置");
    assert_eq!(blur_override(Some("on")), Some(Some(BLUR_SIGMA_DEFAULT)));
}

/// **M466 判据 ②（路径那一半）**：`None` 的 σ 在**读盘之前**就返回——一张完全合法的 png 也不会
/// 被解一次。
///
/// 抓得住：把 `blurred` 开头那句 `let sigma = sigma?;` 删掉（改成 `unwrap_or(BLUR_SIGMA_DEFAULT)`）
/// ——`blurred(path, None)` 会开始返回 `Some`，第一条断言红。
/// 抓不住：`layer()` 会不会漏传开关（那由 `layer` 的调用方与出图取证管）。
#[test]
fn a_switch_that_is_off_returns_before_reading_the_file() {
    let (path, _) = temp_png("off-switch", 64, 32);
    let path = path.to_string_lossy().to_string();

    assert!(
        blurred(&path, None).is_none(),
        "开关关着的时候不许烘图（连读盘都不该发生）"
    );
    match blurred(&path, Some(BLUR_SIGMA_DEFAULT)).expect("开着必须烘出来") {
        image::Handle::Rgba { width, height, .. } => assert_eq!((width, height), (64, 32)),
        other => panic!("应该是 RGBA 句柄，实际 {other:?}"),
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn cache_hit_only_fires_on_the_same_key() {
    let entry = Some((key(), image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255])));
    assert!(cache_hit(&entry, &key()).is_some());
    assert!(cache_hit(&None, &key()).is_none());

    // 键的四维各破一次：路径 / 文件版本 / mtime / σ（后三个只靠 key_with 改一维）。
    let other_path = BlurKey {
        path: "b.png".to_owned(),
        ..key()
    };
    assert!(cache_hit(&entry, &other_path).is_none());
    assert_ne!(key(), key_with(11, 12_000, Some((1, 2))));
    assert_ne!(key(), key_with(10, 12_000, None));
    assert_ne!(key(), key_with(10, 18_000, Some((1, 2))));
    // 文件不存在 ⇒ 连键都造不出来（调用方据此回落真图）。
    assert!(blur_key("/definitely/not/here/m435.png", 12.0).is_none());
}

#[test]
fn render_blur_lands_at_the_working_size_and_follows_the_file_version() {
    // 一张 1030×515 的 png 走完整条链路（读盘 → 解码 → 缩放 → 卷积 → `from_rgba`），顺便把
    // 「一次烘图」的耗时与「同名文件被换掉 ⇒ 键必须变」这两条证据打出来。
    let (path, _) = temp_png("blur", 1030, 515);

    let before = blur_key(&path.to_string_lossy(), BLUR_SIGMA_DEFAULT).expect("键");
    assert!(before.modified.is_some(), "键里必须真填了 mtime");
    let started = std::time::Instant::now();
    let blurred_handle = render_blur(&path.to_string_lossy(), BLUR_SIGMA_DEFAULT);
    let elapsed = started.elapsed();
    println!(
        "一次烘图 1030x515→768x384：{:.1} ms（debug 与 release 差两个数量级，报告里两个都要给）",
        elapsed.as_secs_f64() * 1e3
    );

    // 换掉文件：先改长度，再**等长**原地改内容（后者 `len` 抓不到，只有 mtime 抓得住）。
    std::fs::write(&path, vec![0_u8; 8]).expect("原地换掉这张图");
    let after = blur_key(&path.to_string_lossy(), BLUR_SIGMA_DEFAULT).expect("键");
    std::thread::sleep(std::time::Duration::from_millis(10));
    std::fs::write(&path, vec![1_u8; 8]).expect("等长原地换掉这张图");
    let same = blur_key(&path.to_string_lossy(), BLUR_SIGMA_DEFAULT).expect("键");
    let _ = std::fs::remove_file(&path);
    assert_ne!(before, after);
    assert_ne!(after, same, "等长替换只能靠 mtime 抓");

    match blurred_handle.expect("这张 png 必须能糊出来") {
        // 长边压到 BLUR_EDGE，另一边等比。
        image::Handle::Rgba { width, height, .. } => assert_eq!((width, height), (768, 384)),
        other => panic!("应该是 RGBA 句柄，实际 {other:?}"),
    }
}
