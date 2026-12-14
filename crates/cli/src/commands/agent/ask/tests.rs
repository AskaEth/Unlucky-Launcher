//! `agent ask` 的端到端用例（M658）。
//!
//! ① 一次问答返回文本、② `--json` 可解析 —— 用一个 **本地 OpenAI 兼容 SSE 端点**跑真 provider
//! （rig 的真实 wire），不 mock 对话循环；③ 未配置 provider 的退出码与解释走真入口。
//!
//! 端点还会把请求体留下来，于是「默认只读 / `--allow-write` 才挂写工具」不是断言内部注册表，
//! 而是断言**模型实际看到的工具表**（`tools[].function.name`）。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// 一次性临时目录（`Drop` 时清理）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ull-agent-ask-{tag}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn arg(&self) -> String {
        self.0.display().to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_cli(args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = crate::run(&owned, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

fn parse_json(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|error| panic!("输出不是 JSON：{error}\n{stdout}"))
}

/// 在数据根写一份可用的 AI 配置（OpenAI 兼容，指向本地假端点）。
fn write_ai_config(root: &Path, port: u16) {
    let dir = root.join(".ULL").join("config");
    std::fs::create_dir_all(&dir).expect("建配置目录");
    let body = json!({
        "ai": {
            "enabled": true,
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.1:{port}/v1"),
            "model": "test-model",
            "api_key": "sk-test",
        }
    });
    std::fs::write(
        dir.join("launcher.json"),
        serde_json::to_vec_pretty(&body).expect("序列化"),
    )
    .expect("写 launcher.json");
}

/// 本地 OpenAI 兼容端点：收 N 个请求，每个回一段 SSE 文本。
struct FakeOpenAi {
    port: u16,
    bodies: Arc<Mutex<Vec<Value>>>,
}

impl FakeOpenAi {
    fn start(replies: usize, text: &'static str) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("绑定本地端口");
        let port = listener.local_addr().expect("本地地址").port();
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&bodies);
        std::thread::spawn(move || {
            for stream in listener.incoming().take(replies) {
                let mut stream = stream.expect("accept");
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                let request = read_request(&mut stream);
                let body: Value = serde_json::from_slice(&request).expect("请求体应是 JSON 对象");
                seen.lock().expect("锁").push(body);
                let sse = sse_body(text);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                    sse.len(),
                    sse
                );
                stream.write_all(response.as_bytes()).expect("写响应");
                let _ = stream.flush();
            }
        });
        Self { port, bodies }
    }

    fn request(&self, index: usize) -> Value {
        self.bodies.lock().expect("锁")[index].clone()
    }
}

/// 读到请求头 + `Content-Length` 指定长度的体；返回体。
fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = stream.read(&mut chunk).expect("读请求头");
        assert!(read > 0, "连接在请求头完成前关闭");
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| {
            line.strip_prefix("content-length:")
                .and_then(|value| value.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while buffer.len() < header_end + length {
        let read = stream.read(&mut chunk).expect("读请求体");
        assert!(read > 0, "连接在请求体完成前关闭");
        buffer.extend_from_slice(&chunk[..read]);
    }
    buffer[header_end..header_end + length].to_vec()
}

/// 一段标准的 OpenAI chat.completion.chunk SSE。
fn sse_body(text: &str) -> String {
    let chunk = |delta: Value, finish: Option<&str>| {
        json!({
            "id": "chatcmpl-cli-test",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "test-model",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        })
        .to_string()
    };
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        chunk(json!({ "role": "assistant", "content": text }), None),
        chunk(json!({}), Some("stop")),
    )
}

/// 模型实际看到的工具名（OpenAI 方言的 `tools[].function.name`）。
fn tool_names(body: &Value) -> Vec<String> {
    body.get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// ③ 未配置 provider：可解释、退出码非 0；`--json` 的 `detail.missing` 指出缺哪一项。
#[test]
fn no_provider_is_explained_and_exits_nonzero() {
    let temp = TempDir::new("noconfig");
    let (code, stdout, stderr) =
        run_cli(&["agent", "ask", "你好", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["ok"], false, "{value}");
    assert_eq!(value["error"]["code"], "ai_not_configured", "{value}");
    assert_eq!(value["error"]["detail"]["missing"], "base_url", "{value}");
    let message = value["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("ai.base_url"), "要说清缺哪一项：{message}");

    // 人读通道：错误与 hint 进 stderr，stdout 保持干净。
    let (code, stdout, stderr) = run_cli(&["agent", "ask", "你好", "--data-dir", &temp.arg()]);
    assert_eq!(code, 1, "stdout={stdout}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("ai.base_url"), "{stderr}");
    assert!(stderr.contains("设置 → AI"), "hint 要给出下一步：{stderr}");
}

/// ①②（+ 只读默认）：一次问答返回文本、`--json` 可解析；模型看不到 `set_config`。
#[test]
fn one_question_returns_text_and_json_and_the_model_only_sees_read_only_tools() {
    let server = FakeOpenAi::start(2, "pong");
    let temp = TempDir::new("ok");
    write_ai_config(temp.path(), server.port);

    let (code, stdout, stderr) =
        run_cli(&["agent", "ask", "ping", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(value["data"]["answer"], "pong", "{value}");
    assert_eq!(value["data"]["read_only"], true, "{value}");
    assert_eq!(value["data"]["stopped_reason"], "completed", "{value}");
    assert_eq!(value["data"]["provider"], "openai_compatible", "{value}");

    let names = tool_names(&server.request(0));
    assert!(
        names.iter().any(|name| name == "get_config"),
        "只读工具要在：{names:?}"
    );
    assert!(
        !names.iter().any(|name| name == "set_config"),
        "默认只读：模型不该看到写工具 {names:?}"
    );

    // 人读：回答进 stdout。
    let (code, stdout, stderr) = run_cli(&["agent", "ask", "ping", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.contains("pong"), "{stdout}");
    let second = tool_names(&server.request(1));
    assert!(
        !second.iter().any(|name| name == "set_config"),
        "{second:?}"
    );
}

/// `--allow-write` 是显式开关：写工具回到模型可见的工具表里。
#[test]
fn allow_write_exposes_set_config_to_the_model() {
    let server = FakeOpenAi::start(1, "ok");
    let temp = TempDir::new("allow-write");
    write_ai_config(temp.path(), server.port);

    let (code, stdout, stderr) = run_cli(&[
        "agent",
        "ask",
        "ping",
        "--allow-write",
        "--json",
        "--data-dir",
        &temp.arg(),
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["data"]["read_only"], false, "{value}");
    let names = tool_names(&server.request(0));
    assert!(
        names.iter().any(|name| name == "set_config"),
        "--allow-write 后写工具要挂上：{names:?}"
    );
}
