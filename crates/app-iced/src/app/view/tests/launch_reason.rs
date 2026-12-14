//! M681：启动失败详情的两条**端到端**用例（从 `launch.rs` 拆出：那边加完越 400 行硬线）。
//!
//! 断言的是用户看到的那一屏：失败页画中文句而不是稳定码，且同一个 `Reason` 经
//! `view::toast::render_reason` 与失败页渲染**逐字相同**。

use super::*;

/// **M681 端到端①：启动失败页画中文句子，而不是稳定码。**
///
/// 夹具走真实身份失败那条链的形状（`LaunchFailureCause::Stage` 由 `LaunchFailureCause::of`
/// 从 `LaunchFailureView` 搬运）；断言的是**用户看到的那一屏**：中文句逐字出现、稳定码一个都
/// 不上屏。抓得住：失败页退回读 `detail`（旧行为）或直接画 `reason.code`。
#[test]
fn the_launch_failure_page_speaks_chinese_not_the_code() {
    use unlucky_presenter::dto::{
        launch_failure_reason, LaunchFailureCause, LaunchFailureStage,
        LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
    };

    let cause = LaunchFailureCause::Stage {
        stage: LaunchFailureStage::Identity,
        detail: "找不到账户 `steve`".to_string(),
        reason: Some(launch_failure_reason(
            LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
            vec![("key", "steve".to_string())],
        )),
    };
    let runtime = InstanceRuntime::Failed { cause };

    let zh = super::instances::runtime_status(&runtime, Lang::ZhCn.catalog()).expect("详情文案");
    assert_eq!(zh, "启动失败 · 准备账户：找不到账户 steve");
    assert!(
        !zh.contains(LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE),
        "稳定码不许上屏：{zh}"
    );
    let row = super::instances::runtime_status_row(&runtime, Lang::ZhCn.catalog()).expect("行文案");
    assert_eq!(row, "启动失败 · 准备账户", "列表行只说哪一步");

    let en = super::instances::runtime_status(&runtime, Lang::En.catalog()).expect("详情文案");
    assert_eq!(
        en, "Launch failed · Preparing the account: No such account: steve",
        "英文界面画英文句，不露中文"
    );
    assert!(!en.chars().any(is_cjk), "{en}");
}

/// **M681 端到端②：同一个 `Reason` 经 `render_reason` 与失败页渲染逐字相同。**
///
/// 页内红字 / Toast / 失败页共用 `view::toast::render_reason` 这条唯一渲染路；这里拿一份带
/// 路径与错误原文的 Reason，分别走两条入口，断言失败页里那一段就是 `render_reason` 的产物。
#[test]
fn the_same_reason_renders_identically_in_the_failure_page_and_render_reason() {
    use unlucky_presenter::dto::{
        launch_failure_reason, LaunchFailureCause, LaunchFailureStage,
        LAUNCH_FAILURE_MANIFEST_READ_CODE,
    };

    let reason = launch_failure_reason(
        LAUNCH_FAILURE_MANIFEST_READ_CODE,
        vec![
            ("path", "D:/游戏/versions/1.20.1/1.20.1.json".to_string()),
            ("error", "系统找不到指定的文件。".to_string()),
        ],
    );
    let rendered = crate::app::view::toast::render_reason(Lang::ZhCn.catalog(), &reason);
    assert_eq!(
        rendered,
        "D:/游戏/versions/1.20.1/1.20.1.json：系统找不到指定的文件。"
    );

    let runtime = InstanceRuntime::Failed {
        cause: LaunchFailureCause::Stage {
            stage: LaunchFailureStage::VersionManifest,
            detail: "改前的原文（不该参与这一屏）".to_string(),
            reason: Some(reason),
        },
    };
    let page = super::instances::runtime_status(&runtime, Lang::ZhCn.catalog()).expect("详情文案");
    let expected = Lang::ZhCn.catalog().render(
        Key::LaunchStageFailed,
        &[
            (
                "stage",
                Lang::ZhCn.catalog().text(Key::LaunchStageVersionManifest),
            ),
            ("detail", rendered.as_str()),
        ],
    );
    assert_eq!(page, expected, "失败页必须逐字使用 render_reason 的产物");
    assert!(page.contains(&rendered), "{page}");
    assert!(!page.contains("改前的原文"), "detail 不再上屏：{page}");
}
