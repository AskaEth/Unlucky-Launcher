//! 生产诊断挂钩（M622）：把五类信号采集器接到会话收尾路径上。
//!
//! `Launcher::new` 的默认挂钩就是本模块的 `RuleDiagnosis`（CLI `ull launch` 与 GUI 走同一个
//! 构造点）。它把收尾那一刻手上已有的事实（退出判定、原始 stdout/stderr、运行目录、类型选择、
//! 内存）与磁盘上的三类现场文件合成一个 `SignalBundle`，再交给
//! `crate::diagnose::session::conclude_with` 跑一次规则引擎。
//!
//! # 数据从哪来（M622 任务 1 的表，落在代码里）
//!
//! | 信号 | 收尾那一刻的来处 | 要不要读盘 |
//! |---|---|---|
//! | 退出码 / 类型 / 错误行数 / 存活 | `DiagnosisRequest.exit` | 否 |
//! | 错误行全量计数 | `DiagnosisRequest.error_line_count`（尾窗外的也计数） | 否 |
//! | **会话时长** | `DiagnosisRequest.session_ms`：会话墙钟，与 `session_end.duration_ms`、兜底算 exit-only 同值 | 否 |
//! | stdout / stderr 原始尾窗 | `DiagnosisRequest.log_lines`：最后 2000 行，**与收尾兜底同一份 `RawWindow`** | 否 |
//! | 根目录 / 实例 / 游戏版本 | `DiagnosisRequest.game_dir` 等既有字段 | 否 |
//! | 时间窗（只认本次文件） | `DiagnosisRequest.started_at`（会话启动时刻） | 否 |
//! | `crash-reports/*.txt` / `hs_err_pid*.log` / `logs/latest.log` | 本模块调采集器 | **是** |
//! | 环境快照 / mod 清单 | 上面的事实 + `<run_dir>/mods` 的文件名 | mod 目录一次列目录 |
//!
//! # 读盘位置与耗时预算
//!
//! 读盘只发生在 `DiagnosisHook::analyze` 里，而它由
//! `crate::launch::launch_session::LaunchSession::finish` 调用：GUI 那条路在 presenter 的
//! **后台启动 job 线程**上（`host::launch::start` 的 `spawn("launch", …)`），CLI 在前台进程里
//! ——两者都不在渲染/UI 线程（M587/M608 的老规矩）。
//!
//! 本模块自己做的 I/O（单次收尾）：
//! - `read_dir` **3 次**：`<run_dir>/crash-reports`、`<run_dir>`（hs_err）、`<run_dir>/mods`；
//! - `logs/latest.log` 一次 `is_file`（metadata，不列目录）+ 读尾部 `LATEST_LOG_MAX_BYTES`（8 MiB）；
//! - crash-report 与 hs_err 各读头部 `CRASH_REPORT_MAX_BYTES` / `HS_ERR_MAX_BYTES`（各 2 MiB）。
//!
//! 引擎侧输入（全部有上界）：尾窗 ≤ 2000 行 + `latest.log` ≤ 2000 行 + crash-report / hs_err
//! 各 ≤ 2 MiB；`scope: file` 的超大文本由 `engine.rs` 的 1 MiB 上限再截一次。
//!
//! 本机实测（2026-11-30，release 构建，`CARGO_TARGET_DIR` 在 `C:/Temp` 盘，单次
//! `RuleDiagnosis::analyze`；夹具 = 2000 行尾窗 + 2000 行 `latest.log` + 300 个 mod 文件名）：
//! - 典型崩溃现场（crash-report / hs_err 各 ~120 KiB）：**~80 ms**；
//! - 顶到上限（各 2 MiB，常规形状）：**~380 ms**；2 MiB crash-report **全无空行**（`scope:
//!   block` 退化成整份扫描）的对抗形状：**~400 ms**。
//!
//! debug 构建同口径约 10×（0.5 s / 3.6 s），线上发的是 release。这段跑在进程结束之后的
//! 后台收尾线程上，不挡 UI；最坏 ~0.4 s 也在这个位置的预算内。
//!
//! # 降级（M622 任务 3）
//!
//! 每一类信号各自降级，任何一类失败都**不让诊断整体失败**：
//! - 文件 / 目录不存在 ⇒ 该类记进 `missing`（不是错误）；
//! - 读目录或读文件失败（权限 / 同名文件不是目录）⇒ 记进 `errors`，其它类照常；
//! - 文件过大 ⇒ 按上面的上限截断（crash-report / hs_err 取头部，latest.log 取尾部），不失败。
//!
//! `signals` 段随 `diagnosis` 事件落盘（已过 `Redactor::scrub_json`），人读 JSONL 时能看清
//! 这一份结论是在**缺了哪些信号**的情况下给出的；界面只读 `candidates`/`secondary`，不受影响。
//!
//! # 「信号全缺 ⇒ 与 M622 之前的兜底逐字节相同」靠什么成立
//!
//! `RawFacts` 的五个输入逐个与会话 JSONL 同源：退出码（同一个 `ExitAnalysis`）、会话时长
//! （`session_ms` ↔ `session_end.duration_ms` ↔ 兜底）、错误行计数（同一个 `RawWindow` 计数）、
//! stdout / stderr（同一个 `RawWindow` 尾窗）。三类磁盘信号全缺时 `push_haystacks` 不添任何
//! 文本，于是 `conclude_with(facts, 空包)` 与兜底的 `conclude(facts)` 是同一段代码、同一份
//! facts——两边都写进 JSONL 的 `candidates`/`secondary`/`exit` 逐字节相同。
//! 唯一的时序差：尾窗/计数/时钟在挂钩之前一拍取定；只有「泵超时后仍有迟到行」且挂钩返回
//! `None`（兜底接手）时，兜底读到的是更晚的 `RawWindow`——M622 之前它也是在收尾那一刻现读，
//! 语义一致（时长两边都是挂钩那一拍的 `session_ms`，与 `session_end.duration_ms` 同值）。

use std::path::Path;

use serde_json::{json, Value};

use crate::diagnose::collectors::{
    collect_all, CollectError, CollectionContext, CrashReportCollector, EnvironmentCollector,
    EnvironmentSnapshot, ExitCollector, HsErrCollector, LatestLogCollector, ModRecord,
    SignalBundle, SignalCollector, SignalKind,
};
use crate::diagnose::session::{conclude_with, RawFacts};
use crate::launch::diagnosis_hook::{DiagnosisHook, DiagnosisRequest};
use crate::launch::pump::Stream;

/// `mods/` 里最多记多少个文件名（再多也不影响结论，只是把诊断包撑大）。
const MODS_LIMIT: usize = 2000;

/// 收尾时 `latest.log` 只保留的行数（与展示侧 `DEFAULT_TAIL` 同量级）。
const LATEST_LOG_LINES: usize = 2000;

/// 时间窗容差：与 `crash_scan::scan` 同一条理由——文件系统时间精度可能让「本局写的文件」
/// 看起来比进程启动早一点点，给它 1 秒余地。
const SINCE_TOLERANCE: std::time::Duration = std::time::Duration::from_secs(1);

/// 生产默认挂钩：五类信号 → 规则引擎结论。
#[derive(Debug, Default, Clone, Copy)]
pub struct RuleDiagnosis;

impl DiagnosisHook for RuleDiagnosis {
    fn analyze(&self, request: &DiagnosisRequest) -> Option<Value> {
        let since = request
            .started_at
            .checked_sub(SINCE_TOLERANCE)
            .unwrap_or(request.started_at);
        let context = CollectionContext::new(request.game_dir.as_path()).since(since);
        let (stdout, stderr) = split_streams(request);
        let facts = RawFacts {
            exit_code: Some(request.exit.code),
            // 会话墙钟（不是进程存活）：旧兜底算 exit-only 用的就是它，`session_end.duration_ms`
            // 也写它（M622 r3）。
            duration_ms: request.session_ms,
            // 尾窗外的错误行不在这份文本里，但计数仍是全量（与收尾兜底同一个 `RawWindow`）。
            error_lines: request.error_line_count,
            stdout: &stdout,
            stderr: &stderr,
        };
        let (bundle, errors) = collect_signals(request, &facts, &context);
        let mut record = conclude_with(&facts, &bundle)?;
        if let Some(object) = record.as_object_mut() {
            object.insert("signals".to_owned(), signals_record(&bundle, &errors));
        }
        Some(record)
    }
}

/// 跑五个采集器；mod 目录的读失败也并进同一份错误清单。
///
/// 退出 / 环境是**推送类**（收尾事实已在手上），三个磁盘类在本线程读盘（预算见模块文档）。
fn collect_signals(
    request: &DiagnosisRequest,
    facts: &RawFacts<'_>,
    context: &CollectionContext,
) -> (SignalBundle, Vec<CollectError>) {
    let (mods, mods_error) = read_mods(&request.game_dir);
    let exit = ExitCollector::new(facts.exit_signal());
    let environment = EnvironmentCollector::new(environment_snapshot(request, mods));
    let crash = CrashReportCollector::new();
    let hs_err = HsErrCollector::new();
    let latest = LatestLogCollector::new().with_max_lines(LATEST_LOG_LINES);
    let collectors: [&dyn SignalCollector; 5] = [&exit, &environment, &crash, &hs_err, &latest];
    let (bundle, mut errors) = collect_all(&collectors, context);
    errors.extend(mods_error);
    (bundle, errors)
}

/// 进程环缓冲里的原始行按流拆开（`conclude_with` 要的是两边各自按时间顺序的文本）。
fn split_streams(request: &DiagnosisRequest) -> (Vec<String>, Vec<String>) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    for line in &request.log_lines {
        let bucket = if line.stream == Stream::Stderr {
            &mut stderr
        } else {
            &mut stdout
        };
        bucket.push(line.text.clone());
    }
    (stdout, stderr)
}

/// 从文件名读 mod 清单（不解 jar：冲突类结论要的是「装了哪些文件」）。
///
/// 目录不存在 = 这个实例没装 mod（`missing` 会标出来）；读目录失败（权限）如实进 `errors`。
fn read_mods(run_dir: &Path) -> (Vec<ModRecord>, Option<CollectError>) {
    let dir = run_dir.join("mods");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), None),
        Err(error) => {
            return (
                Vec::new(),
                Some(CollectError {
                    kind: SignalKind::Mods,
                    path: Some(dir),
                    message: error.to_string(),
                }),
            );
        }
    };
    let mut mods: Vec<ModRecord> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let lowered = name.to_ascii_lowercase();
            let is_mod = lowered.ends_with(".jar") || lowered.ends_with(".jar.disabled");
            is_mod.then(|| ModRecord::from_file_name(&name))
        })
        .collect();
    mods.sort_by(|left, right| left.file.cmp(&right.file));
    mods.truncate(MODS_LIMIT);
    (mods, None)
}

/// 环境快照（信号 E）：只填收尾那一刻拿得到的事实。
///
/// 组件版本（Forge/Fabric…）不在 `DiagnosisRequest` 里 ⇒ `components` 留空；物理内存同理
/// （`optimization.physical_memory_mb` 没进请求）。这两项今天没有规则消费，缺失不影响结论。
fn environment_snapshot(request: &DiagnosisRequest, mods: Vec<ModRecord>) -> EnvironmentSnapshot {
    let os = crate::platform::os_info::current();
    EnvironmentSnapshot {
        launcher: None,
        instance_id: Some(request.instance_id.clone()),
        game_version: Some(request.game_version.clone()),
        os_name: Some(os.product.clone()),
        os_arch: Some(os.arch.clone()),
        physical_memory_mb: None,
        java_path: Some(request.java_binary.clone()),
        java_major: Some(request.java_major),
        java_bits: Some(request.java_bits),
        xmx_mb: request.memory_mb,
        xms_mb: None,
        run_dir: Some(request.game_dir.clone()),
        components: Vec::new(),
        mods,
    }
}

/// `signals` 段：这一份结论用到了哪些信号、缺了哪些、读了哪些文件、哪一类失败了。
fn signals_record(bundle: &SignalBundle, errors: &[CollectError]) -> Value {
    let kinds = [
        (SignalKind::Exit, bundle.exit.is_some()),
        (SignalKind::Log, !bundle.log.is_empty()),
        (SignalKind::CrashReport, bundle.crash_report.is_some()),
        (SignalKind::HsErr, bundle.hs_err.is_some()),
        (SignalKind::Environment, bundle.environment.is_some()),
        (SignalKind::Mods, !bundle.mods.is_empty()),
    ];
    let mut collected = Vec::new();
    let mut missing = Vec::new();
    for (kind, present) in kinds {
        if present {
            collected.push(kind.as_str());
        } else {
            missing.push(kind.as_str());
        }
    }
    json!({
        "collected": collected,
        "missing": missing,
        "sources": bundle
            .sources
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>(),
        "errors": errors.iter().map(ToString::to_string).collect::<Vec<_>>(),
    })
}
