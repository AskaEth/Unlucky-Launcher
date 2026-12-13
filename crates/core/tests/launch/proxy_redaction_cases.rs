//! M615：代理密码进 Redactor（`--proxyPass <值>` / `-Dhttp.proxyPassword=<值>`）。
//!
//! ## 为什么现在就要建这道防线
//!
//! `SocksProxy` 目前在**生产路径上没有赋值**：`launch::adapter` 只把它从 `AdapterOptions` 透传进
//! `LaunchRequest`，没有任何宿主设置一处能填 `host/port/username/password`。所以端到端观察不到
//! 泄漏——这是「潜伏」，不是「现在安全」：一旦接线，密码原样进会话文件、`--dry-run` 的 argv、
//! 诊断包与崩溃现场（这些出口全部经 [`Redactor`]），而那时现场是「用户密码明文躺在日志里」。
//!
//! ## 覆盖的是**值**，不是「参数名对」
//!
//! `Redactor` 的替换是整串：登记密码值之后，`--proxyPass <值>` 的第二个 token 被整体换成占位符，
//! `-Dhttp.proxyPassword=<值>` 里的那一段被换成占位符，而**同一个密码还出现在别处**（例如用户手写
//! 进了别的参数、或主机名里恰好含同一串）也一并抹掉。按「前一 token 是 `--proxyPass` 才抹下一个」
//! 那种按键比对会漏掉后者——这正是本用例守着的东西。
//!
//! 变异证明（②）：注释掉 `Launcher::redactor` 里那次 `with_secret(password)` ⇒ 下面「输出不含明文
//! 密码」的断言红（`argv` 里仍是明文）。

use crate::prelude::*;

/// 一个**不是** token 形状的密码：全小写 + 数字、无点号、长度 ≥6（避开 Redactor 的形状规则与
/// `with_secret` 的最短长度门槛），这样「明文消失」只可能来自**登记**，不是被别的启发式误抹。
const PROXY_PASSWORD: &str = "proxy-hunter2-pw";

fn request_with_proxy(dir: &std::path::Path) -> LaunchRequest {
    let mut request = legacy_forge_request().0;
    request.dirs.natives_dir = dir.join("natives");
    request.proxy = Some(SocksProxy {
        host: "127.0.0.1".to_string(),
        port: 1080,
        username: Some("alice".to_string()),
        password: Some(PROXY_PASSWORD.to_string()),
    });
    request
}

#[test]
fn dry_run_never_prints_the_proxy_password() {
    let dir = temp_dir("proxy-redact");
    let request = request_with_proxy(&dir);
    let launcher = Launcher::new(LauncherConfig::new(dir.join("sessions")));
    let dry = launcher.dry_run(&request).expect("dry-run 应成功");

    // 两条出口必须**真的**在 argv 里，否则下面「不含明文」的断言是空跑。
    assert!(
        dry.argv.iter().any(|arg| arg == "--proxyPass"),
        "游戏侧 `--proxyPass` 必须真的下发（分两个 token 的形态）：{:?}",
        dry.argv
    );
    assert!(
        dry.argv
            .iter()
            .any(|arg| arg.starts_with("-Dhttp.proxyPassword=")),
        "JVM 侧 `-Dhttp.proxyPassword=` 必须真的下发（同一个 token 的形态）：{:?}",
        dry.argv
    );

    // 判据是「输出里不含明文」，不是「含占位符」：占位符断言挡不住「明文同时还在」。
    for (index, arg) in dry.argv.iter().enumerate() {
        assert!(
            !arg.contains(PROXY_PASSWORD),
            "第 {index} 个参数仍有明文代理密码：{arg}"
        );
    }
    assert!(
        !dry.display.contains(PROXY_PASSWORD),
        "人读命令行里仍有明文代理密码：{}",
        dry.display
    );
    assert!(
        dry.display.contains(TOKEN_PLACEHOLDER),
        "两种形态都该被换成占位符：{}",
        dry.display
    );
}
