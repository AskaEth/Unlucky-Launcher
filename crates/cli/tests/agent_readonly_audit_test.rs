//! M662 r1 P1-2：两个 `agent serve --readonly` 同时挂同一数据根 ⇒ 各自一个审计文件。
//!
//! 只读服务端不取数据根锁（M616 的并发只读 AI 用途），但审计不能丢、也不能共写同一个 inode。
//! 判据：两个真进程都 exit 0，`audit/` 下恰好两份 `audit-readonly-<pid>-<date>.jsonl`
//! （pid 分别等于两个子进程），每份至少一行。
//!
//! 抓得住的变异：`JsonlAudit::readonly` 改回固定 `audit-` 前缀 ⇒ 只剩一份共享文件，本用例红。

#[path = "support/mod.rs"]
mod support;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{json, Value};
use support::TempDir;

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Session {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ull"))
            .args([
                "agent",
                "serve",
                "--readonly",
                "--stdio",
                "--data-dir",
                dir.to_string_lossy().as_ref(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("起只读 MCP server");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            stdin: Some(stdin),
            stdout,
        }
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin 仍在");
        writeln!(stdin, "{message}").expect("写请求");
        stdin.flush().expect("刷新 stdin");
    }

    fn next_response(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("读响应行");
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("stdout 不是 JSON-RPC：{line}"))
    }

    fn call_list_instances(&mut self) {
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "m662-audit", "version": "0" }
            }
        }));
        let _ = self.next_response();
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "list_instances", "arguments": {} }
        }));
        let response = self.next_response();
        assert_ne!(
            response["result"]["isError"],
            json!(true),
            "只读工具调用应成功：{response}"
        );
    }

    /// 关掉 stdin（stdio 传输读到 EOF）并等它正常退出。
    fn finish(mut self) -> (u32, i32) {
        drop(self.stdin.take());
        let status = self.child.wait().expect("等待只读 server");
        (
            self.child.id(),
            status
                .code()
                .unwrap_or_else(|| panic!("应正常退出：{status}")),
        )
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn two_readonly_servers_get_separate_pid_audit_files() {
    let dir = TempDir::new("readonly-audit");
    let root = dir.path();

    let mut first = Session::start(root);
    let mut second = Session::start(root);
    first.call_list_instances();
    second.call_list_instances();

    let (first_pid, first_code) = first.finish();
    let (second_pid, second_code) = second.finish();
    assert_eq!(first_code, 0, "第一个只读 server 应 exit 0");
    assert_eq!(second_code, 0, "第二个只读 server 应 exit 0");
    assert_ne!(first_pid, second_pid, "必须是两个进程");

    let audit = root.join(".ULL").join("data").join("agent").join("audit");
    let mut names: Vec<String> = std::fs::read_dir(&audit)
        .expect("审计目录应存在")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names.len(),
        2,
        "两个只读实例必须各一个审计文件（固定文件名会只剩一份共享 inode）：{names:?}"
    );
    for pid in [first_pid, second_pid] {
        let prefix = format!("audit-readonly-{pid}-");
        let name = names
            .iter()
            .find(|name| name.starts_with(&prefix) && name.ends_with(".jsonl"))
            .unwrap_or_else(|| panic!("缺 {prefix}*.jsonl：{names:?}"));
        let lines = std::fs::read_to_string(audit.join(name))
            .expect("读审计文件")
            .lines()
            .count();
        assert!(lines >= 1, "{name} 至少要有一行审计：{lines}");
    }
}
