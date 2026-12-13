//! 实例页的**展示转换**（M120 从 `app/view.rs` 原样搬出：那边给 i18n 让出行数）。
//!
//! | 函数 | 产物 | 谁读 |
//! |---|---|---|
//! | [`supporting_line`] | 列表行 / 详情副标题 `1.20.4 · Fabric 0.16.5` | [`crate::pages::Row`] / [`crate::pages::Detail`] |
//! | [`overline_line`] | 行上方的来源角标 + 运行状态（M656：`官方` / `其他 · 运行中`） | [`crate::pages::Row`] |
//! | [`runtime_status`] | 运行状态行（列表 overline + 详情状态行共用一份） | 同上 |
//! | [`detail_of`] | 详情列的全部字段 | [`crate::pages::Detail`] |
//! | [`last_played`] | 本机 `2026-10-30 03:22` / `Never` | 元信息卡 `LAST PLAYED` |
//!
//! 这里只做「快照字段 → 要画什么」，不碰控件树。**文案的语言由调用方的 [`Catalog`] 决定**
//! （`view::model` 把 `App::lang` 的目录传进来），不再是 M90 时期的英文基线字面量。
//!
//! ## 两条接法上的取舍
//!
//! 1. **原版徽标走词表**：`LoaderInfo::badge()` 对原版返回**中文**「原版」（那是 presenter 的
//!    面向中文日志的 `label()`），英文界面里直接画它就是「中文漏进英文界面」。所以原版这一支
//!    改走 [`Key::LoaderVanilla`]，装加载器时仍是 `Fabric 0.16.5`（品牌 + 版本号，不翻译）；
//! 2. **运行状态只翻标签本体**：`Running · pid 1234` → `运行中 · pid 1234`，`pid` 与数字、
//!    `·` 分隔符一个字都不动（[`Key::InstancesRunning`] 的占位符只有 `{pid}`）。

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{
    InstanceRuntime, InstanceSource, InstanceSummary, LaunchStage, LoaderKind,
};
use unlucky_presenter::state::AppState;

use crate::app::state::App;
use crate::pages::{Detail, LaunchFacts, Meta, Mods, Saves};

use super::localtime;

mod failure;

use failure::failure_line;
pub(crate) use failure::launch_toast;

/// 列表行的副文案：`1.20.4 · Fabric 0.16.5`（原版只写「原版 / Vanilla」，见 [`loader_badge`]）。
///
/// **M656：这里不再拼来源**。来源在 min 窗口（磁贴 Medium 文本区 93px）永远被裁掉——它改由
/// [`overline_line`] 放在**独立一行**的短角标里（`官方` / `其他`），完整说法仍在详情页 SOURCE 卡。
pub(super) fn supporting_line(instance: &InstanceSummary, catalog: Catalog) -> String {
    format!(
        "{} · {}",
        instance.mc_version,
        loader_badge(instance, catalog)
    )
}

/// 行上方的 overline（M656）：`来源角标 [· 运行状态]`，来源在前。
///
/// - 本启动器且空闲 ⇒ `None`（绝大多数行不占这一行，保持 M646 之前的密度）；
/// - 非本启动器 ⇒ 至少是短角标（`官方` / `其他`），**任何宽度都在**；
/// - 状态接在角标后面：窄窗先保证来源可读，长状态（失败原文）本来就会被裁，全文在详情页。
pub(super) fn overline_line(instance: &InstanceSummary, catalog: Catalog) -> Option<String> {
    let source = (instance.source != InstanceSource::Configured)
        .then(|| source_tag(catalog, instance.source));
    let status = runtime_status_row(&instance.runtime, catalog);
    match (source, status) {
        (Some(tag), Some(status)) => Some(format!("{tag} · {status}")),
        (Some(tag), None) => Some(tag.to_string()),
        (None, status) => status,
    }
}

/// 来源的**短说法**（M656 角标用）：与筛选 chip 同一批短词（`官方` / `其他` / `本启动器`）。
///
/// 为什么不用 [`source_label`] 的完整说法：`Another launcher's folder` 在 11px 下约 114px，
/// 超过 880×560 磁贴 Medium 的 93px 文本区，角标会被切掉一截。完整说法留在 SOURCE 卡。
pub(super) fn source_tag(catalog: Catalog, source: InstanceSource) -> &'static str {
    catalog.text(match source {
        InstanceSource::Configured => Key::InstancesFilterConfigured,
        InstanceSource::Official => Key::InstancesFilterOfficial,
        InstanceSource::Extra => Key::InstancesFilterExtra,
    })
}

/// 来源的人话（M646）：与 `pages/instances/text.rs::Texts` 同一批 key，这里直接读目录
/// （本文件在 `pages/` 树外，拿不到 `Texts` 那个页面私有包装）。
pub(super) fn source_label(catalog: Catalog, source: InstanceSource) -> &'static str {
    catalog.text(match source {
        InstanceSource::Configured => Key::InstancesSourceConfigured,
        InstanceSource::Official => Key::InstancesSourceOfficial,
        InstanceSource::Extra => Key::InstancesSourceExtra,
    })
}

/// 加载器徽标：原版走词表，其余交给 `LoaderInfo::badge()`（品牌 + 版本号，原样）。
///
/// **判据只能是「加载器类型本身是原版」**。曾经写成「原版 **或** 版本号为空」⇒
/// `1.20.1-forge` / `1.20.1-neoforge` / `1.20.1-OptiFine` 这类**取不到版本段**的 id（`badge()`
/// 对它们给的就是品牌名 `Forge` / `NeoForge` / `OptiFine`）会被显示成「原版 / Vanilla」——
/// 那是 M120 r1 的 p2-1 回归，`the_loader_badge_keeps_the_brand_when_the_version_is_missing` 守着。
fn loader_badge(instance: &InstanceSummary, catalog: Catalog) -> String {
    match instance.loader.kind {
        // 唯一需要过词表的一支：`LoaderKind::label()` 对原版返回的是**中文**「原版」
        LoaderKind::Vanilla => catalog.text(Key::LoaderVanilla).to_string(),
        // 其余品牌名不翻译；版本号为空时 `badge()` 自己就只给品牌名
        _ => instance.loader.badge(),
    }
}

/// 隔离档位：`isolated` / `shared` 是两个稳定 id（`core::game::IsolationMode::as_str`），
/// 直接上屏就是英文界面漏中文、中文界面漏英文。只认这两档，**其余原样**（`inherit` / `custom` /
/// 未来新增的值不许在这里被猜成一个意思）。
///
/// M722：详情页的隔离 chip 与元信息卡**读同一份快照**（`InstanceSummary.isolation`），
/// 回程快照一换，两处一起变——这就是判据「选档后 meta 显示新档」的落点。
fn isolation(raw: &str, catalog: Catalog) -> String {
    match raw {
        "isolated" => catalog.text(Key::InstancesIsolationIsolated).to_string(),
        "shared" => catalog.text(Key::InstancesIsolationShared).to_string(),
        other => other.to_string(),
    }
}

/// 运行状态（列表行的 overline 与详情页的状态行共用一份文案）。
pub(crate) fn runtime_status(runtime: &InstanceRuntime, catalog: Catalog) -> Option<String> {
    match runtime {
        InstanceRuntime::Idle => None,
        // 「阶段 · 百分比」：百分比是数字，不过词表；只有阶段名换语言
        InstanceRuntime::Busy { stage, progress } => Some(format!(
            "{} · {:.0}%",
            stage_label(*stage, catalog),
            progress.ratio() * 100.0
        )),
        InstanceRuntime::Running { pid } => {
            Some(catalog.render(Key::InstancesRunning, &[("pid", &pid.to_string())]))
        }
        // 失败有**两种形状**，各说各的话（复审 P1-1）：
        // - `Stage`：进程**没起来** → 「哪一步 + 那一步的 reason」（M681：目录句子，定位参数原样代入）；
        // - `Crashed` / `SilentFailure`：**起来过** → 说结局（崩溃 / 疑似静默失败 + 退出码），
        //   绝不说成「启动游戏进程失败」。
        //
        // 这一份是**详情页**用的全文（详情列会自动换行）；列表行那份是 [`runtime_status_row`]
        // （单行、不许折行，见 D-M79-5）。
        InstanceRuntime::Failed { cause } => Some(failure_line(cause, catalog, true)),
    }
}

/// 列表行用的运行状态：**单行**（`ListItem` 的 overline 不折行，D-M79-5）。
///
/// 与 [`runtime_status`] 只差一处：失败时不带 `detail`——那一段是原始错误文本（可能是一长串
/// 路径），放进 60/76 高的单行 overline 会被裁成半截字。全文在**详情页**（[`runtime_status`]）。
pub(crate) fn runtime_status_row(runtime: &InstanceRuntime, catalog: Catalog) -> Option<String> {
    match runtime {
        InstanceRuntime::Failed { cause } => Some(failure_line(cause, catalog, false)),
        other => runtime_status(other, catalog),
    }
}

/// 阶段文案：**不**复用 `LaunchStage::label()`（那是核心层的中文诊断串，英文界面会漏中文）。
fn stage_label(stage: LaunchStage, catalog: Catalog) -> &'static str {
    catalog.text(match stage {
        LaunchStage::Download => Key::InstancesStageDownload,
        LaunchStage::Verify => Key::InstancesStageVerify,
        LaunchStage::Launch => Key::InstancesStageLaunch,
        LaunchStage::Window => Key::InstancesStageWindow,
    })
}

/// 详情列的内容（字段全部来自 [`InstanceSummary`]）。
pub(super) fn detail_of(instance: &InstanceSummary, catalog: Catalog) -> Detail {
    Detail {
        id: instance.id.clone(),
        name: instance.name.clone(),
        subtitle: supporting_line(instance, catalog),
        meta: vec![
            meta(
                catalog.text(Key::InstancesMetaVersion),
                &instance.mc_version,
            ),
            meta(
                catalog.text(Key::InstancesMetaLoader),
                &loader_badge(instance, catalog),
            ),
            meta(
                catalog.text(Key::InstancesMetaIsolation),
                &isolation(&instance.isolation, catalog),
            ),
            meta(
                catalog.text(Key::InstancesMetaVersionId),
                &instance.version_id,
            ),
            meta(
                catalog.text(Key::InstancesMetaFiles),
                catalog.text(if instance.version_present {
                    Key::InstancesPresentOnDisk
                } else {
                    Key::InstancesMissing
                }),
            ),
            meta(
                catalog.text(Key::InstancesMetaLastPlayed),
                &last_played(instance.last_played.as_deref(), catalog),
            ),
            // M646：来源是身份的一部分（同一个版本可能在两个根里各有一份）。
            meta(
                catalog.text(Key::InstancesMetaSource),
                source_label(catalog, instance.source),
            ),
        ],
        // 真快照没有「正文描述」这种字段（偏离 #9）：演示数据才有正文段
        note: None,
        status: runtime_status(&instance.runtime, catalog),
        can_launch: matches!(
            instance.runtime,
            InstanceRuntime::Idle | InstanceRuntime::Failed { .. }
        ),
        can_stop: matches!(
            instance.runtime,
            InstanceRuntime::Busy { .. } | InstanceRuntime::Running { .. }
        ),
        // M157：启动参数区的**只读事实**（门槛 / 生效值 / 三态词表全部来自 presenter 快照，
        // 页面不复制任何一条判据；表单值在 `App::launch_form`）。
        launch: LaunchFacts {
            allowed: instance.launch.graphics_backend_allowed,
            mc_version: instance.launch.mc_version.clone(),
            min_version: instance.launch.graphics_backend_min_version.clone(),
            memory_effective_mb: instance.launch.memory_effective_mb,
            java_effective: instance.launch.java_effective.clone(),
            backend_effective: instance.launch.graphics_backend_effective.clone(),
            options: instance.launch.graphics_backend_options.clone(),
        },
        // M646：**只展示**。这一格从不回传给 presenter；启动 / 删除仍按 id 反查根。
        root_path: Some(instance.root_path.display().to_string()),
    }
}

fn meta(label: &str, value: &str) -> Meta {
    Meta {
        label: label.to_string(),
        value: value.to_string(),
    }
}

/// ISO-8601（`2026-10-29T19:22:00Z`）→ 本机 `2026-10-30 03:22`；探不到偏移时
/// `2026-10-29 19:22 UTC`；`None` = 从未启动。
///
/// 换算只走 `localtime::format_local`（M724 的唯一格式化入口）；非 ASCII、长度不足或
/// 日期越界时原样返回（不 panic、不猜）。
pub(super) fn last_played(raw: Option<&str>, catalog: Catalog) -> String {
    last_played_at(raw, catalog, localtime::probe())
}

/// [`last_played`] 的纯形态：偏移由调用方注入，用例可以钉死偏移。
pub(super) fn last_played_at(
    raw: Option<&str>,
    catalog: Catalog,
    offset_secs: Option<i32>,
) -> String {
    let Some(text) = raw else {
        return catalog.text(Key::InstancesNeverPlayed).to_string();
    };
    localtime::parse_iso_utc(text)
        .map(|at| localtime::format_local(at, offset_secs))
        .unwrap_or_else(|| text.to_string())
}

/// 本地 Mod 的展示模型（M224）：presenter 的视图态 → 页面要画的东西。
///
/// 转换本体在 [`crate::pages::mods_from_state`]（`pages/instances/mods.rs` 的 `from_state`；文案要用 `Texts`，那是页面层的
/// 取词入口）——这里只把"当前语言"给过去，与 [`detail_of`] 同一条接法。
pub(super) fn mods_of(state: &AppState, catalog: Catalog) -> Mods {
    crate::pages::mods_from_state(&state.mods, catalog)
}

/// 存档 / 截图的展示模型（M235）：presenter 的视图态 → 页面要画的东西。
///
/// 与 [`mods_of`] 同一条接法：转换本体在 `pages::instances::saves::from_state`（文案要用
/// `Texts`），这里只把"当前语言"给过去。
pub(super) fn saves_of(state: &AppState, catalog: Catalog) -> Saves {
    crate::pages::saves_from_state(&state.saves, catalog)
}

/// 实例页的**视图档位**（M455）：`state.prefs` 的两个字段 → 页面要的 [`crate::pages::ViewMode`]。
///
/// 为什么从 `prefs` 读而不是另存一份：这两个键的唯一内存真源就是 `UiPrefs`（M452 的启动读回
/// 灌进去、M455 的页头 chip 改它并落盘）。`App` 再存一份「当前视图」就会出现两处能说不一致。
impl App {
    ///
    /// M457：第三个字段是搜索关键词，借 `App::instance_query`（**不落盘**、不进 `Model`）。
    /// 它是这一屏的会话状态，与两个档位同一趟递进页面：页面的入参只能是「这一帧画什么」。
    pub(super) fn view_mode(&self) -> crate::pages::ViewMode<'_> {
        // M722：详情页的隔离 chip 要「当前档 + 能不能点」。两者都从 presenter 的实例快照来：
        // 不在详情页 / 实例刚被删时给 `None` + 不忙（chip 不选中、可点，但那一屏根本没有详情卡）。
        let selected = match self.state.route() {
            unlucky_presenter::router::Route::Detail(id) => {
                self.state.instances.iter().find(|entry| &entry.id == id)
            }
            _ => None,
        };
        let isolation = selected.map(|entry| entry.isolation.as_str());
        let busy = selected.is_some_and(|entry| {
            matches!(
                entry.runtime,
                unlucky_presenter::dto::InstanceRuntime::Busy { .. }
                    | unlucky_presenter::dto::InstanceRuntime::Running { .. }
            )
        });
        crate::pages::ViewMode {
            mode: self.state.prefs.instance_view,
            tile_size: self.state.prefs.tile_size,
            query: self.instance_query.as_str(),
            source: self.instance_source,
            isolation,
            busy,
            // M722：通知条的**唯一取数口**。presenter 的 `state.notices` 已经是按 id 去重后的
            // 快照（`push_notice` 同 id 先删后加），页面只画，不再自己去重一份。
            notices: &self.state.notices,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(isolation: &str) -> InstanceSummary {
        InstanceSummary {
            id: "abc".to_string(),
            name: "One".to_string(),
            mc_version: "1.20.1".to_string(),
            loader: unlucky_presenter::dto::LoaderInfo::default(),
            last_played: None,
            runtime: InstanceRuntime::Idle,
            icon: None,
            isolation: isolation.to_string(),
            version_id: "1.20.1".to_string(),
            version_present: true,
            launch: unlucky_presenter::dto::LaunchArgsView::default(),
            source: InstanceSource::Configured,
            root_path: std::path::PathBuf::from("/tmp/ull/.minecraft"),
        }
    }

    /// M722（ISOUI ②-A 的后半）：回程快照里的隔离档原样进元信息卡。
    ///
    /// 抓得住：`detail_of` 绕过 `isolation()` 直接画稳定 id（英文界面漏一个 `shared`）；
    /// 或把两档翻反。
    #[test]
    fn the_isolation_meta_shows_the_snapshot_value() {
        let zh = Catalog::of(unlucky_i18n::Lang::ZhCn);
        let shared = detail_of(&instance("shared"), zh);
        let cell = shared
            .meta
            .iter()
            .find(|meta| meta.label == zh.text(Key::InstancesMetaIsolation))
            .expect("隔离档位那一格");
        assert_eq!(cell.value, zh.text(Key::InstancesIsolationShared));

        let isolated = detail_of(&instance("isolated"), zh);
        let cell = isolated
            .meta
            .iter()
            .find(|meta| meta.label == zh.text(Key::InstancesMetaIsolation))
            .expect("隔离档位那一格");
        assert_eq!(cell.value, zh.text(Key::InstancesIsolationIsolated));

        // 未知档位原样显示（不猜成两档之一）。
        let custom = detail_of(&instance("custom"), zh);
        let cell = custom
            .meta
            .iter()
            .find(|meta| meta.label == zh.text(Key::InstancesMetaIsolation))
            .expect("隔离档位那一格");
        assert_eq!(cell.value, "custom");
    }
}
