//! M684：版本安装的**端到端中文**用例（与 `content_render.rs` 同一条手法）。
//!
//! 两条判据：
//! 1. 27 条安装码在 ZhCn 目录里**逐字**等于改前 `install.rs` / `routes.rs` /
//!    `install_processors.rs` 的原文（对照表见 `dto::install_reasons`）；
//! 2. 下载页失败面板（`pages/download/model/install.rs::InstallView`）与 Toast（`wording_of`）
//!    对**同一份** `Reason` 渲染逐字相同——不允许一处键化、一处拼 prose。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    install_reason, Reason, INSTALL_CANCELLED_CODE, INSTALL_ERROR_CODE, INSTALL_ERROR_HINT_CODE,
    INSTALL_FINISHED_CODE, INSTALL_INCOMPLETE_CODE, INSTALL_JAVA_MISSING_CODE,
    INSTALL_LIBRARIES_FAILED_CODE, INSTALL_LOG_HINT_CODE, INSTALL_METADATA_MISSING_CODE,
    INSTALL_METER_LOCK_CODE, INSTALL_NO_VERSION_CODE, INSTALL_PLAN_INCOMPLETE_CODE,
    INSTALL_PROCESSORS_DONE_CODE, INSTALL_PROCESSORS_ERROR_CODE,
    INSTALL_PROCESSORS_ERROR_HINT_CODE, INSTALL_PROCESSORS_LIBRARIES_CODE,
    INSTALL_PROCESSORS_PLANNING_CODE, INSTALL_PROCESSORS_RUNNING_CODE,
    INSTALL_PROCESSORS_STEP_CODE, INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
    INSTALL_REGISTER_FAILED_CODE, INSTALL_STAGE_DOWNLOADING_CODE,
    INSTALL_STAGE_LOADER_DOWNLOADING_CODE, INSTALL_STAGE_PLANNING_CODE,
    INSTALL_STAGE_REGISTERING_CODE, INSTALL_UNKNOWN_LOADER_CODE, INSTALL_UNSUPPORTED_LOADER_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::super::{render_reason, wording_of};

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// `Reason` → 与生产同形的 Toast（`text = prose`、`key = code`、`args` 原样）。
fn toast_of(reason: &Reason) -> Toast {
    Toast {
        id: 0,
        kind: ToastKind::Error,
        text: reason.prose.clone(),
        key: reason.code.clone(),
        args: reason.args.clone(),
        remaining_ms: 0,
    }
}

/// 一条逐字用例：码 / 参数 / 期望的 ZhCn 渲染。
type Case = (&'static str, Vec<(&'static str, String)>, &'static str);

/// **27 句逐字**：码 + 参数 → ZhCn 渲染 == 改前中文原文。
///
/// 抓得住：码接错目录条目 / 占位符名字漂了 / 中文模板被改写。抓不住：英文翻译好坏。
#[test]
fn install_sentences_render_the_old_chinese_verbatim() {
    let cases: &[Case] = &[
        (
            INSTALL_CANCELLED_CODE,
            vec![],
            "已取消：剩下的文件没有开始下载，已下好的文件保留（重装续用），实例未登记",
        ),
        (INSTALL_NO_VERSION_CODE, vec![], "没有选择版本"),
        (
            INSTALL_UNSUPPORTED_LOADER_CODE,
            vec![("loader", "OptiFine".to_string())],
            "OptiFine 还没有接入安装管线（目前支持原版 + Fabric/Quilt/Forge/NeoForge/LiteLoader）；如果别的启动器已经装好了这个版本，可以在实例页用「导入已有版本」把它只读接进来（不复制文件），否则请换成受支持的加载器。",
        ),
        (INSTALL_METER_LOCK_CODE, vec![], "进度锁失效"),
        (
            INSTALL_STAGE_PLANNING_CODE,
            vec![],
            "正在解析版本清单…",
        ),
        (
            INSTALL_STAGE_REGISTERING_CODE,
            vec![],
            "正在登记实例…",
        ),
        (
            INSTALL_FINISHED_CODE,
            vec![
                ("name", "生存".to_string()),
                ("loader", "Fabric 0.16.5".to_string()),
            ],
            "已安装 生存（Fabric 0.16.5）",
        ),
        (
            INSTALL_REGISTER_FAILED_CODE,
            vec![("error", "profiles.json 只读".to_string())],
            "登记实例失败：profiles.json 只读",
        ),
        (
            INSTALL_ERROR_CODE,
            vec![("error", "network unreachable".to_string())],
            "network unreachable",
        ),
        (
            INSTALL_ERROR_HINT_CODE,
            vec![
                ("error", "network unreachable".to_string()),
                ("hint", "检查镜像设置".to_string()),
            ],
            "network unreachable（检查镜像设置）",
        ),
        (
            INSTALL_INCOMPLETE_CODE,
            vec![
                ("failed", "2".to_string()),
                ("total", "10".to_string()),
                ("details", "a.jar: timeout, b.jar: 404".to_string()),
            ],
            "2 个文件没下成（共 10 个）：a.jar: timeout, b.jar: 404",
        ),
        (
            INSTALL_LOG_HINT_CODE,
            vec![("path", "C:/ULL/logs/install.log".to_string())],
            "日志：C:/ULL/logs/install.log",
        ),
        (
            INSTALL_PLAN_INCOMPLETE_CODE,
            vec![
                ("version", "1.20.1".to_string()),
                ("warnings", "asset index is missing".to_string()),
            ],
            "版本 1.20.1 装不全：asset index is missing",
        ),
        (
            INSTALL_STAGE_DOWNLOADING_CODE,
            vec![("count", "30".to_string())],
            "开始下载 30 个文件…",
        ),
        (
            INSTALL_UNKNOWN_LOADER_CODE,
            vec![("loader", "OptiFine".to_string())],
            "未知加载器 OptiFine",
        ),
        (
            INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
            vec![("count", "29".to_string())],
            "开始下载加载器库（29 个文件）…",
        ),
        (
            INSTALL_PROCESSORS_PLANNING_CODE,
            vec![],
            "正在组 installer 处理器计划…",
        ),
        (
            INSTALL_PROCESSORS_LIBRARIES_CODE,
            vec![("count", "36".to_string())],
            "下载 installer 依赖库（36 个文件）…",
        ),
        (
            INSTALL_PROCESSORS_RUNNING_CODE,
            vec![
                ("total", "12".to_string()),
                ("java", "Java 21 · managed".to_string()),
            ],
            "运行 installer 处理器 0/12（Java 21 · managed）…",
        ),
        (
            INSTALL_PROCESSORS_DONE_CODE,
            vec![
                ("executed", "10".to_string()),
                ("skipped", "2".to_string()),
            ],
            "installer 处理器完成（执行 10 步、跳过 2 步），正在写入版本清单…",
        ),
        (
            INSTALL_PROCESSORS_STEP_CODE,
            vec![
                ("index", "3".to_string()),
                ("total", "9".to_string()),
                ("label", "net.minecraftforge:installertools:1.3.0".to_string()),
                ("ms", "1234".to_string()),
            ],
            "installer 处理器 3/9：net.minecraftforge:installertools:1.3.0（1234 ms）",
        ),
        (
            INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
            vec![
                ("index", "3".to_string()),
                ("total", "9".to_string()),
                ("label", "net.minecraftforge:installertools:1.3.0".to_string()),
            ],
            "installer 处理器 3/9：net.minecraftforge:installertools:1.3.0（产物已就绪，跳过）",
        ),
        (
            INSTALL_PROCESSORS_ERROR_CODE,
            vec![
                ("message", "boom".to_string()),
                ("kind", "processor_failed".to_string()),
            ],
            "boom（processor_failed）",
        ),
        (
            INSTALL_PROCESSORS_ERROR_HINT_CODE,
            vec![
                ("message", "boom".to_string()),
                ("kind", "processor_failed".to_string()),
                ("hint", "确认 Java 版本与磁盘权限".to_string()),
            ],
            "boom（processor_failed）；建议：确认 Java 版本与磁盘权限",
        ),
        (
            INSTALL_JAVA_MISSING_CODE,
            vec![
                ("required", "Java 21+".to_string()),
                ("managed", "/tmp/.ULL/java".to_string()),
            ],
            "跑 installer 需要 Java 21+，但一个可用的 Java 运行时都没找到；请到「Java」页安装托管 JDK，或把 JAVA_HOME 指向可用的 JDK（托管目录 /tmp/.ULL/java）",
        ),
        (
            INSTALL_LIBRARIES_FAILED_CODE,
            vec![
                ("failed", "4".to_string()),
                ("total", "4".to_string()),
                ("details", "lib0.jar: 连接超时".to_string()),
            ],
            "installer 依赖库没下全（4 个失败，共 4 个）：lib0.jar: 连接超时",
        ),
        (
            INSTALL_METADATA_MISSING_CODE,
            vec![
                ("loader", "Forge".to_string()),
                ("version", "1.20.1-forge-47.2.0".to_string()),
            ],
            "Forge 1.20.1-forge-47.2.0 需要跑 installer processors，但没拿到 install profile / installer 路径；重跑一次即可（元数据缓存可能不完整）",
        ),
    ];
    for (code, args, expected) in cases {
        let reason = install_reason(code, args.clone());
        assert_eq!(
            render_reason(Lang::ZhCn.catalog(), &reason),
            *expected,
            "{code} 的 ZhCn 渲染必须逐字等于改前原句"
        );
    }
}

/// **Toast 画中文不画码**：失败 Toast 的主句由目录现求（同一份 `Reason` 也是面板的来源）。
///
/// 面板侧的端到端用例在 `pages/download/tests/install_reason.rs`（那里能碰私有模块）；
/// 两处用的是同一条 `render_reason`。
#[test]
fn an_install_failure_toast_speaks_chinese_not_the_code() {
    let reason = install_reason(
        INSTALL_INCOMPLETE_CODE,
        vec![
            ("failed", "2".to_string()),
            ("total", "10".to_string()),
            ("details", "a.jar: timeout, b.jar: 404".to_string()),
        ],
    );
    let judged = wording_of(Lang::ZhCn.catalog(), &toast_of(&reason));
    assert_eq!(
        judged, "2 个文件没下成（共 10 个）：a.jar: timeout, b.jar: 404",
        "Toast 必须画目录里的中文句"
    );
    assert!(
        !judged.contains(INSTALL_INCOMPLETE_CODE),
        "稳定码不许上屏：{judged}"
    );

    let en = wording_of(Lang::En.catalog(), &toast_of(&reason));
    assert!(!en.chars().any(is_cjk), "英文界面不露中文：{en}");
}
