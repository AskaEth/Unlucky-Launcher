//! M679：mods 失败行的「码 → 中文句」端到端判据。
//!
//! 页内红字（`pages/instances/mods.rs::failure_line`）与 `refresh.rs` 弹的 Toast 是**同一个
//! 函数**，所以这里断言的句子就是用户在两处看到的那一句：`render_reason` 与 Toast 渲染逐字相同。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ModFailureKind, ModFailureView, Reason, MODS_COLLISION_CODE, RUN_DIR_DERIVE_FAILED_CODE,
};

use super::super::mods::failure_line;
use super::super::Texts;

#[test]
fn a_run_dir_failure_is_drawn_as_chinese_not_the_stable_code() {
    let failure = ModFailureView {
        instance: "a".to_string(),
        file: String::new(),
        kind: ModFailureKind::InstanceUnavailable,
        detail: String::new(),
        reason: Some(Box::new(Reason::keyed(
            RUN_DIR_DERIVE_FAILED_CODE,
            RUN_DIR_DERIVE_FAILED_CODE,
            vec![(
                "error".to_string(),
                "isolation mode is not usable".to_string(),
            )],
        ))),
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert_eq!(
        zh, "读取 mods/ 失败：实例已不存在（派生运行目录失败：isolation mode is not usable）",
        "失败行必须画目录里的中文句"
    );
    assert!(
        !zh.contains(RUN_DIR_DERIVE_FAILED_CODE),
        "稳定码不许上屏：{zh}"
    );
    let en = failure_line(&failure, Texts::of(Lang::En.catalog()));
    assert_eq!(
        en,
        // 括号沿用现有失败行的全角 `（）`（`failure_line` 的既有形状，本单没改它）。
        "Could not read mods/: the instance is gone（Could not derive the game folder: isolation mode is not usable）",
        "英文档也不许出现中文"
    );
}

/// M707：ModError 的码画成目录句，**不画 `detail`**（变异：改回画 detail ⇒ 红）。
#[test]
fn a_mod_failure_draws_the_keyed_reason_not_the_detail() {
    let failure = ModFailureView {
        instance: "a".to_string(),
        file: "sodium.jar".to_string(),
        kind: ModFailureKind::Collision,
        detail: "SYNTHETIC-DETAIL-不画".to_string(),
        reason: Some(Box::new(Reason::keyed(
            MODS_COLLISION_CODE,
            "core prose",
            vec![
                ("file".to_string(), "sodium.jar".to_string()),
                (
                    "path".to_string(),
                    "D:/ULL/run/mods/sodium.jar.disabled".to_string(),
                ),
            ],
        ))),
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert!(zh.contains("同名文件已存在"), "{zh}");
    assert!(!zh.contains("SYNTHETIC-DETAIL"), "失败行画了 detail：{zh}");
    assert!(!zh.contains(MODS_COLLISION_CODE), "稳定码不许上屏：{zh}");

    let en = failure_line(&failure, Texts::of(Lang::En.catalog()));
    assert!(en.contains("already exists"), "{en}");
    assert!(!en.contains("SYNTHETIC-DETAIL"), "失败行画了 detail：{en}");
    assert!(!en.contains("中文"), "英文档不许出现中文：{en}");
}
