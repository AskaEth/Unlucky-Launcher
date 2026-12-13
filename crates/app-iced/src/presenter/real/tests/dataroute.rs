//! SHELL-01（M616）：`--data-dir X` 必须一路贯到 AI 的三根——AI 读的配置、工具写入根、审计根。
//!
//! ## 为什么在子进程里跑
//!
//! 钉根是**进程级**登记（`presenter::host::env` 的 `static PINNED`），而本 crate 别的用例
//! （`pages/settings/general/data_store/tests.rs`）会断言 `process_pin() == None`。同一个 test
//! binary 里并行跑，谁先登记谁赢 ⇒ 随机红。照 `fonts/tests.rs` 的先例：`current_exe()` +
//! `--exact` 起一个只有本用例的进程，判据在那边跑（`ULL_M616_DATAROUTE_*` 防递归）。
//!
//! ## 判据走真装配路径
//!
//! 产品同一条链：`record_pin`（= `App::new` 里那一行）→ `Plan::resolve_from(exe)` /
//! `real_ports_at(exe)`（= 产品的 `Plan::resolve` / `real_ports`，只有 **exe 目录**这一个
//! 环境事实被注入）→ `RealTransport::spawn` → 一次真工具调用（`set_config`）。
//! 判据不看「函数返回了 X」，看**三处落盘**：AI 读的那份 `launcher.json`、工具写进去的那份、
//! 审计 jsonl 的目录——三者都在 X，且 exe 旁边那份**诱饵**配置一次都没被读/写。

use std::path::Path;
use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use unlucky_agent::brain::chat::ChatReply;
use unlucky_agent::port::Ports;
use unlucky_presenter::agent::{AgentRail, AgentTransport};

use unlucky_cli::commands::agent::probe::Missing;

use super::super::{real_ports_at, Plan, RealTransport};
use super::fixtures::*;

/// 子进程标记（各自一条，防两条用例互相触发）。
const ASSEMBLY_CHILD: &str = "ULL_M616_DATAROUTE_ASSEMBLY_CHILD";
const MISSING_CHILD: &str = "ULL_M616_DATAROUTE_MISSING_CHILD";

/// 一份「配好了」的 `ai.*`（`$model` 用来分辨读的是哪一份文件）。
fn ai(model: &str) -> Value {
    json!({
        "enabled": true,
        "provider": "openai_compatible",
        "base_url": "http://127.0.0.1:8080/v1",
        "model": model,
    })
}

fn exe_config(exe: &Path) -> std::path::PathBuf {
    exe.join(".ULL").join("config").join("launcher.json")
}

/// **SHELL-01 判据①**：`--data-dir X` 下三个根都在 X。
/// 变异证明（只改一处）：把 `plan::process_globals` 里的 `data_dir` 改回
/// `unlucky_cli::cli::Globals::default()`（= 修之前那两处 `Ctx::resolve_in`），子进程里
/// `plan.config.model` 变成 `from-exe` ⇒ 第一条断言红；即使跳过它，`set_config` 会写进 exe
/// 那份诱饵、审计目录长在 `<exe>/.ULL/agent/audit` ⇒ 后面两条断言接着红。
#[test]
fn the_pinned_root_reaches_the_whole_ai_assembly() {
    if std::env::var_os(ASSEMBLY_CHILD).is_some() {
        assembly_body();
        return;
    }
    rerun_in_own_process(
        "the_pinned_root_reaches_the_whole_ai_assembly",
        ASSEMBLY_CHILD,
    );
}

fn assembly_body() {
    let root = temp_dir("dataroute-assembly");
    let exe = root.join("exe");
    let pinned = root.join("pinned");
    // exe 旁边一份**完整**的 AI 配置（诱饵）：读它/写它就是 `--data-dir` 沙箱穿透。
    write_launcher(&exe.join(".ULL"), json!({ "ai": ai("from-exe") }));
    let pinned_config = write_launcher(&pinned.join(".ULL"), json!({ "ai": ai("from-pin") }));

    // 产品那一段：`App::new` 拿到 `--data-dir X` 时登记（同一个进程只登记一次）。
    assert!(
        unlucky_presenter::host::env::record_pin(&pinned),
        "第一次登记必须成功（子进程里没有别人钉过）"
    );

    let plan = Plan::resolve_from(Some(exe.clone())).expect("X 里那份配置是完整的");
    assert_eq!(
        plan.config.model, "from-pin",
        "AI 必须读 X 的 launcher.json（exe 那份只是诱饵）"
    );
    assert_eq!(plan.config_path, pinned_config, "读的就是 X 那一份文件");
    assert_eq!(
        plan.data_root,
        pinned.join(".ULL"),
        "审计根从这份配置派生（`<home>/agent/audit`）"
    );

    let (factory, calls) = scripted(vec![
        tool_call(
            "set_config",
            json!({ "path": "download.concurrency", "value": 7 }),
        ),
        ChatReply::text("已把下载并发改成 7。"),
    ]);
    let mut transport = RealTransport::spawn(plan, real_ports_at(Some(exe.clone())), factory);
    transport
        .submit("把下载并发改成 7", &AgentRail::new())
        .expect("提交应成功");
    let events = pump(&transport, |events| {
        has_tool_finished(events, "set_config", true) && !last_assistant_text(events).is_empty()
    });
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "一轮工具 + 一轮回答：{events:#?}"
    );

    // ① 工具写入根：写进 X 那一份（与 AI 读的是同一个文件），exe 诱饵逐字未动。
    let written: Value = serde_json::from_str(
        &std::fs::read_to_string(&pinned_config).expect("X 的 launcher.json 应还在"),
    )
    .expect("X 的 launcher.json 应是 JSON");
    assert_eq!(
        written["download"]["concurrency"],
        json!(7),
        "工具写入必须落进 X：{written}"
    );
    let decoy = std::fs::read_to_string(exe_config(&exe)).expect("诱饵配置应还在");
    assert!(
        !decoy.contains("concurrency"),
        "exe 旁边那份一次都不许被写：{decoy}"
    );

    // ② 审计根：`<X>/.ULL/agent/audit`，不是 `<exe>/.ULL/agent/audit`（SHELL-01 的穿透原形）。
    let records = audit_lines(&pinned.join(".ULL"));
    assert!(
        records.iter().any(|record| record["tool"] == json!("set_config")
            && record["outcome"] == json!("ok")),
        "审计必须落在 X：{records:?}"
    );
    assert!(
        !unlucky_agent::audit::audit_dir(&exe.join(".ULL")).exists(),
        "审计根不许落到 exe 旁边（`<exe>/.ULL/agent/audit`）"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// **SHELL-01 判据②**：X 不存在时的行为 = **显式降级，不回落**。
///
/// 定的是哪一档、为什么：`--data-dir X` 是用户的**沙箱承诺**（「这一次运行的数据只碰 X」）。
/// X 不存在只说明「X 里没有配置」，不说明「可以退回 exe 旁边那把旧的」——后者正是本缺陷
/// 本身（AI 配置读错、审计写到 exe 旁）。所以：
///
/// - **AI 配置**：按「这一份没配」收场（`Missing::BaseUrl`）⇒ `AgentHost` 退回脚本化 rig
///   并挂 `NotConfigured` 横幅（既有行为，见 `real.rs` 模块文档），**不读 exe 那份**；
/// - **端口/工具**：仍钉在 X（`<X>/.ULL/config` 按需创建），不回落 exe、也不回落临时目录。
///
/// 为什么不直接报错退出：GUI 不能因为 `--data-dir` 指了个还没建的目录就起不来；「没有配置
/// ⇒ 模拟助手 + 具名横幅」是产品里已有的、用户能看懂的一档。
///
/// 变异证明：同判据①（`Globals::default()`）⇒ 第一条断言红（`Plan` 会读到 exe 那份完整配置，
/// 返回 `Ok`），第二条写盘断言接着红（写进 exe 诱饵）。
#[test]
fn a_missing_pinned_root_degrades_instead_of_reading_the_exe() {
    if std::env::var_os(MISSING_CHILD).is_some() {
        missing_root_body();
        return;
    }
    rerun_in_own_process(
        "a_missing_pinned_root_degrades_instead_of_reading_the_exe",
        MISSING_CHILD,
    );
}

fn missing_root_body() {
    let root = temp_dir("dataroute-missing");
    let exe = root.join("exe");
    let decoy = write_launcher(&exe.join(".ULL"), json!({ "ai": ai("from-exe") }));
    let pinned = root.join("does-not-exist");
    assert!(!pinned.exists(), "夹具前提：X 不存在");

    assert!(
        unlucky_presenter::host::env::record_pin(&pinned),
        "第一次登记必须成功"
    );

    // ① X 里没有配置 ⇒ 显式降级；读到 `from-exe` 就是沙箱穿透。
    assert_eq!(
        Plan::resolve_from(Some(exe.clone())).err(),
        Some(Missing::BaseUrl),
        "X 不存在 ⇒ 这一份没配，不许回落到 exe 那份完整配置"
    );

    // ② 端口仍钉在 X：一次真写入按需建 `<X>/.ULL/config/`，诱饵不动。
    let ports: Ports = real_ports_at(Some(exe.clone()));
    ports
        .setting
        .set("download.concurrency", &json!(9))
        .expect("写入应成功（X 的 config 目录按需创建）");
    let landed = std::fs::read_to_string(pinned.join(".ULL").join("config").join("launcher.json"))
        .expect("应写进 X 的 launcher.json");
    assert!(landed.contains("\"concurrency\": 9"), "{landed}");
    let untouched = std::fs::read_to_string(&decoy).expect("诱饵配置应还在");
    assert!(
        untouched.contains("from-exe") && !untouched.contains("concurrency"),
        "exe 旁边那份一次都不许被写：{untouched}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 用 `current_exe()` 把本 test binary 再起一次、只跑 `name` 这一条（`fonts/tests.rs` 同一个做法）。
///
/// 子进程经 `unlucky_core::platform::child::quiet` 起（仓规：测试代码也不新建控制台窗口）。
/// 用例的全名由 `module_path!()` 现算：本模块的物理目录是 `src/presenter/real/tests/`，但逻辑
/// 名字挂在 `crate::app::state::presenter` 下（`app/state.rs` 的 `#[path]` 挂载），写死会随挂载漂。
fn rerun_in_own_process(name: &str, child_env: &str) {
    let exe = std::env::current_exe().expect("取本 test binary 的路径");
    let module = module_path!();
    let module = module
        .strip_prefix(concat!(env!("CARGO_CRATE_NAME"), "::"))
        .unwrap_or(module);
    let exact = format!("{module}::{name}");
    let output = unlucky_core::platform::child::quiet(&exe)
        .args(["--exact", "--nocapture", "--test-threads=1", &exact])
        .env(child_env, "1")
        .output()
        .unwrap_or_else(|error| panic!("起不了隔离子进程 {}：{error}", exe.display()));

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "隔离子进程里的判据红了（退出码 {:?}）\n--- stdout ---\n{stdout}\n--- stderr ---\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "子进程里必须**真**跑了一条用例（`--exact` 名字对不上会 0 passed 退出 0，那是假绿）：\n{stdout}"
    );
}
