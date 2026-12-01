//! `view.rs::model` 的**纯辅助**（M580 搬出，守 400 行硬线）。
//!
//! ## 搬了什么、没搬什么
//!
//! `view.rs` 原本 398 行，贴着 400 行硬线。M580 要在「快照 → 视图模型」上加分段计时、并让
//! 不在屏上的页模型只搬不建，这些都要几十行。于是把**四个纯函数**搬到这里：
//!
//! | 符号 | 是什么 |
//! |---|---|
//! | [`scan_phase`] | 首屏三态（含 `ULL_INSTANCE_PHASE` 出图夹具） |
//! | [`fixture_rows`] | 行数夹具（`ULL_INSTANCES_FIXTURE`） |
//! | [`row_of`] | 一条实例 → 一行列表（唯一的展示转换点） |
//! | [`instance_rows`] | 「行 + 详情」那一段（计时的包装对象） |
//!
//! **`model()` 本身仍留在 `view.rs`**（M580 只搬辅助）：观察点（`motion::rows::observe(...)` /
//! `drawn(...)`）必须和 `pages::Instances` 的构造在同一处。这条接线由**行为用例**接住：
//! `app/state/refresh/tests.rs::deleting_an_instance_keeps_its_row_alive_through_refresh_view`
//! 跑真 `refresh_view → view::model`，删一条实例后泵里必须还有它。M649 起 `motion.rs` 不再按
//! `app/view.rs` 文件字面量扫源码，所以 `model()` 搬进子模块不会误红。
//!
//! 抓不住：`model()` 里 `rows::drawn` 的**搜索过滤退场池**那一支没有独立行为用例（删实例路径
//! 由 `carry_leaving_rows` 兜住；搜索把某行藏起来的那条没有）。
//!
//! ## 计时口径
//!
//! 分段区间（`model.instances` / `model.download` / `model.logs` / …）由 `view.rs::model` 开，
//! 关着 `ULL_PERF_LOG` 时零开销。`Reuse` 是「隐藏页模型只搬不建」的载体，见 [`Reuse`]。

use unlucky_i18n::Catalog;
use unlucky_presenter::router::Route;
use unlucky_presenter::state::AppState;

use crate::pages::{self, Row};

use super::instances::{detail_of, runtime_status_row, supporting_line};

/// 上一帧那些**不在屏上**的页模型（M580：移动进来复用，避免每次刷新重建隐藏页）。
///
/// 为什么用「移动」而不是「克隆」：日志页的 `lines` 是一份逐行克隆的 JSONL，克隆一次就等于
/// 把用户报的那半秒再交一遍；`Option::take` 只搬所有权。`None` = 这一帧要重建（或首次构造）。
#[derive(Default)]
pub(in crate::app) struct Reuse {
    /// 上一帧的下载页模型（`None` = 这一帧在下载页上，必须重建）。
    pub download: Option<pages::Download>,
    /// 上一帧的日志页模型（`None` = 这一帧在日志页上，必须重建）。
    pub logs: Option<pages::Logs>,
}

/// 首屏三态的出图夹具（`ULL_INSTANCE_PHASE=scanning|stalled`）。
///
/// **只给出图**：截图通道在第 3 帧落盘（`CAPTURE_AT_FRAME`），而真快照要走一条后台线程 +
/// 至少一个 `tick`，来不及；所以「正在扫描 / 超时」这两屏必须能**注入**状态。注入点选在
/// 「快照 → 页面模型」这一处转换（与 `ULL_SAVES_FIXTURE` / `ULL_MODS_FIXTURE` 同一条纪律：
/// 只在环境变量存在时生效，产品路径读不到它 ⇒ 一帧都不影响；三态判据本身仍由
/// `pages/instances/tests/cold_boot.rs` 与 `app/update/instances.rs` 守着）。
pub(super) fn scan_phase(state: &AppState) -> pages::model::ScanPhase {
    match std::env::var("ULL_INSTANCE_PHASE")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("scanning") => pages::model::ScanPhase::Scanning,
        Some("stalled") => pages::model::ScanPhase::Stalled,
        _ => pages::model::ScanPhase::of(state.instances_phase),
    }
}

/// 出图取证的**行数夹具**（`ULL_INSTANCES_FIXTURE=<n>`，M455）：把视图行补到 n 条。
///
/// 为什么需要它：磁贴网格的判据是「一行放得下几个」，而 mock 后端只给 5 条实例
/// （`presenter::mock_data::mock_instances`）——5 条在 6 列与 4 列下都是「一排填不满」，
/// 出图分不出列数。补到 9 条后三档的排法各不相同（6+3 / 4+4+1 / 3+3+3），一眼可数。
///
/// 与 `scan_phase` 同一条纪律：**只在环境变量存在时生效**，产品路径读不到它 ⇒ 一帧都不影响；
/// 补出来的行是**视图行**（id 加后缀保证键控列表不与原行撞键，名字加序号让图上分得清），
/// 不伪造 presenter 快照。
pub(super) fn fixture_rows(rows: Vec<Row>) -> Vec<Row> {
    let Some(wanted) = std::env::var("ULL_INSTANCES_FIXTURE")
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|wanted| *wanted > rows.len())
    else {
        return rows;
    };
    if rows.is_empty() {
        return rows;
    }
    let mut out = rows;
    let seeds = out.clone();
    let mut round = 2;
    while out.len() < wanted {
        for seed in &seeds {
            if out.len() >= wanted {
                break;
            }
            out.push(Row {
                id: format!("{}-g{round}", seed.id),
                name: format!("{} {round}", seed.name),
                ..seed.clone()
            });
        }
        round += 1;
    }
    out
}

/// 快照里的一行实例 → 列表行（**唯一的展示转换点**，在册行与退场行共用）。
///
/// 共用是有意的：退场行画的是同一行同一个盒子的旧数据，字段口径若分成两份，退场那 150ms 里
/// 标题/版本/状态会与在册时长得不一样（那不是淡出，是换了一行）。
pub(super) fn row_of(instance: &unlucky_presenter::dto::InstanceSummary, catalog: Catalog) -> Row {
    Row {
        id: instance.id.clone(),
        name: instance.name.clone(),
        supporting: supporting_line(instance, catalog),
        status: runtime_status_row(&instance.runtime, catalog),
        // M646：来源筛选读这一格（标签由 `supporting_line` 负责显示，这里只留机器值）。
        source: instance.source,
    }
}

/// 实例列表的行 + 详情（`model.instances` 那一段；拆出来只为让计时区间包住整段）。
pub(super) fn instance_rows(
    state: &AppState,
    route: &Route,
    catalog: Catalog,
) -> (Vec<Row>, Option<pages::Detail>) {
    let rows: Vec<Row> = state
        .tiles()
        .into_iter()
        .map(|cell| row_of(cell.instance, catalog))
        .collect();
    let rows = fixture_rows(rows);
    let detail = match route {
        Route::Detail(id) => state
            .instances
            .iter()
            .find(|instance| &instance.id == id)
            .map(|instance| detail_of(instance, catalog)),
        _ => None,
    };
    (rows, detail)
}
