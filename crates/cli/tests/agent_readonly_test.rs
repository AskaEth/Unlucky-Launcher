//! CLI-01（M616）：显式 `--readonly` 压过设置里的 `agent.mcp.allow_write`。
//!
//! 现实场景：用户在设置里开过写权限，某一次只想让外部客户端「看看」，于是写 `--readonly`。
//! 修复前的判定是 `read_only: !(设置写 || --allow-write)`——设置那一项是「或」的一边，
//! 用户明确写下的只读被它压掉，工具表里仍有 `set_config`（破坏性写）。
//!
//! 三条用例走真进程（`ull agent serve --stdio`，裸 JSON-RPC 握手 + `tools/list`）：
//!
//! | 用例 | 设置 `allow_write` | 命令行 | 期望 |
//! |---|---|---|---|
//! | ① 显式只读优先 | `true` | `--readonly` | 9 个工具（无 `set_config`）+ 横幅「写权限：关（只读）」 |
//! | ② 防回归 | 未开 | 无 | 仍只读（9 个工具） |
//! | ③ 对照组 | `true` | 无 | 10 个工具（有 `set_config`）+ 横幅「写权限：开」 |
//!
//! ③ 不是凑数：没有它，①「没有 set_config」可能是因为设置文件根本没读到（那样 ① 就成了假绿）；
//! ③ 证明那一份设置确实生效、唯一让写工具消失的原因是 `--readonly`。

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

/// 一次性临时数据根（`--data-dir X`）。
fn data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-agent-readonly-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时数据根");
    dir
}

/// 在数据根的设置文件里写 `agent.mcp.allow_write`（= 用户在设置页开过写权限）。
fn set_allow_write(dir: &Path, allow_write: bool) {
    let config = dir.join(".ULL").join("config").join("launcher.json");
    std::fs::create_dir_all(config.parent().expect("config 目录")).expect("建 config 目录");
    let body = json!({ "agent": { "mcp": { "allow_write": allow_write } } });
    std::fs::write(&config, serde_json::to_vec(&body).expect("序列化")).expect("写 launcher.json");
}

struct Session {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::Lines<BufReader<std::process::ChildStdout>>,
    stderr_log: PathBuf,
}

impl Session {
    /// 起一次 `ull agent serve --stdio --data-dir <dir> <extra…>`，stderr 落一份文件（读横幅用）。
    fn start(dir: &Path, extra: &[&str], tag: &str) -> Self {
        let stderr_log = dir.join(format!("{tag}.stderr.log"));
        let stderr = std::fs::File::create(&stderr_log).expect("建 stderr 日志文件");
        let mut child = Command::new(env!("CARGO_BIN_EXE_ull"))
            .args(["agent", "serve", "--stdio", "--data-dir"])
            .arg(dir)
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .expect("应能起 ull agent serve --stdio");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout")).lines();
        Self {
            child,
            stdin,
            stdout,
            stderr_log,
        }
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").expect("写请求");
        self.stdin.flush().expect("刷新 stdin");
    }

    fn next_response(&mut self) -> Value {
        let line = self
            .stdout
            .next()
            .expect("stdio 应有一行响应（不应挂断）")
            .expect("读响应行失败");
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("stdout 不是 JSON-RPC：{line}"))
    }

    fn rpc(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        self.next_response()
    }

    /// 握手 → `tools/list`，返回工具名（顺序按服务端）。
    fn tools(&mut self) -> Vec<String> {
        self.rpc(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "ull-test", "version": "0.1" }
            }),
        );
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        let listed = self.rpc(2, "tools/list", json!({}));
        listed["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("tools 数组：{listed}"))
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect()
    }

    /// 横幅（stderr 第一段）。横幅在进协议循环**之前**打，读到工具表时它已经在文件里。
    fn banner(&self) -> String {
        std::fs::read_to_string(&self.stderr_log).unwrap_or_default()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// ① 设置开过写权限 + `--readonly` ⇒ 工具表 9 个（无 `set_config`）、横幅写「关（只读）」。
///
/// 变异证明：把 `Settings::mcp_config` 的 `read_only` 改回
/// `!(self.allow_write || args.allow_write)`（忽略 `args.readonly`）⇒ 本用例第一条断言红
/// （10 个工具、`set_config` 在），横幅断言接着红（「写权限：开」）。
#[test]
fn explicit_readonly_hides_set_config_even_when_settings_allow_write() {
    let dir = data_dir("pinned-readonly");
    set_allow_write(&dir, true);

    let mut session = Session::start(&dir, &["--readonly"], "explicit");
    let names = session.tools();
    assert_eq!(names.len(), 9, "显式 --readonly 应收成只读子集：{names:?}");
    assert!(
        !names.iter().any(|name| name == "set_config"),
        "破坏性写工具不许暴露：{names:?}"
    );
    assert!(
        names.iter().any(|name| name == "get_config"),
        "只读工具仍在（不是列表空了）：{names:?}"
    );

    let banner = session.banner();
    assert!(
        banner.contains("写权限：关（只读）"),
        "横幅必须如实说只读：\n{banner}"
    );
    assert!(
        banner.contains("9 个工具"),
        "横幅的工具数要与工具表一致：\n{banner}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// ② 防回归：设置没开写、命令行也没给 ⇒ 仍只读。
#[test]
fn without_the_flag_and_without_the_setting_it_is_still_read_only() {
    let dir = data_dir("default-readonly");

    let mut session = Session::start(&dir, &[], "default");
    let names = session.tools();
    assert_eq!(names.len(), 9, "{names:?}");
    assert!(!names.iter().any(|name| name == "set_config"), "{names:?}");
    assert!(
        session.banner().contains("写权限：关（只读）"),
        "{}",
        session.banner()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// ③ 对照组：设置开了写权限、命令行没给只读 ⇒ 10 个工具（`set_config` 在）。
///
/// 它证明 `--data-dir` 下那份设置**确实被读到了**（否则 ① 的「没有 set_config」不代表
/// `--readonly` 起了作用）。
#[test]
fn settings_write_permission_alone_still_exposes_set_config() {
    let dir = data_dir("settings-write");
    set_allow_write(&dir, true);

    let mut session = Session::start(&dir, &[], "control");
    let names = session.tools();
    assert_eq!(names.len(), 10, "{names:?}");
    assert!(names.iter().any(|name| name == "set_config"), "{names:?}");
    assert!(
        session.banner().contains("写权限：开"),
        "{}",
        session.banner()
    );

    let _ = std::fs::remove_dir_all(&dir);
}
