//! 离线启动的 argv 不允许残留未替换的 `${...}`（M643）。
//!
//! 官方 1.20.1 清单的 `arguments.game` 里有 `--clientId ${clientid}` / `--xuid ${auth_xuid}`；
//! 键表漏登这两个键时，它们会**原样**进 argv（`placeholders.rs` 的「未登记键原样保留」），
//! 游戏便拿字面量当凭据。这里用 1.20.1 的真实参数序列钉住整条链路，不是只查这两个键。
//!
//! 取值口径（Mojang 1.20.1 客户端 `net.minecraft.client.main.Main`）：`--clientId`/`--xuid`
//! 是**可选**参数、默认 `""`，构造 `User` 前空串被折成 `Optional.empty()`——所以「登记空串」
//! 与「省略参数」在游戏侧等价。我们的替换器只能替换 token、不能删 token，因此选空串。
//! 依据见 `placeholders.rs` 的 `PlaceholderMap::from_request` 文档。

use crate::prelude::*;
use unlucky_core::auth::microsoft::MicrosoftSession;
use unlucky_core::auth::offline::{offline_login, offline_meta, offline_uuid};
use unlucky_core::auth::Secret;
use unlucky_core::launch::placeholders::PlaceholderMap;

/// 离线启动必须被定义的全部占位符：pinned 的 1.20.1 现代参数 + 旧版 `minecraftArguments`。
///
/// 参数形状是**离线夹具**（硬编码，不读版本 JSON、不联网）；真清单更新时要人工同步这里。
/// 用例①同时断言 argv 里没有 `${...}`，所以「本夹具引用到的键漏登」会红——它守的是夹具
/// 覆盖的这 18 个键，不是所有未来清单键。
const OFFLINE_REQUIRED: &[&str] = &[
    "auth_player_name",
    "auth_session",
    "auth_access_token",
    "auth_uuid",
    "clientid",
    "auth_xuid",
    "user_type",
    "user_properties",
    "version_name",
    "game_directory",
    "assets_root",
    "assets_index_name",
    "natives_directory",
    "classpath",
    "launcher_name",
    "launcher_version",
    "resolution_width",
    "resolution_height",
];

/// 1.20.1 官方 `arguments.game` 的参数序列（无条件项 + 分辨率规则项）。
fn modern_game_args() -> Vec<ArgumentEntry> {
    vec![
        ArgumentEntry::plain(["--username", "${auth_player_name}"]),
        ArgumentEntry::plain(["--version", "${version_name}"]),
        ArgumentEntry::plain(["--gameDir", "${game_directory}"]),
        ArgumentEntry::plain(["--assetsDir", "${assets_root}"]),
        ArgumentEntry::plain(["--assetIndex", "${assets_index_name}"]),
        ArgumentEntry::plain(["--uuid", "${auth_uuid}"]),
        ArgumentEntry::plain(["--accessToken", "${auth_access_token}"]),
        ArgumentEntry::plain(["--clientId", "${clientid}"]),
        ArgumentEntry::plain(["--xuid", "${auth_xuid}"]),
        ArgumentEntry::plain(["--userType", "${user_type}"]),
        ArgumentEntry::plain(["--versionType", "${version_type}"]),
        ArgumentEntry::ruled(
            vec![Rule::allow().with_feature("has_custom_resolution", true)],
            [
                "--width",
                "${resolution_width}",
                "--height",
                "${resolution_height}",
            ],
        ),
    ]
}

/// 1.20.1 官方 `arguments.jvm` 的占位符项（无条件部分）。
fn modern_jvm_args() -> Vec<ArgumentEntry> {
    vec![
        ArgumentEntry::plain(["-Djava.library.path=${natives_directory}"]),
        ArgumentEntry::plain(["-Dminecraft.launcher.brand=${launcher_name}"]),
        ArgumentEntry::plain(["-Dminecraft.launcher.version=${launcher_version}"]),
        ArgumentEntry::plain(["-cp", "${classpath}"]),
    ]
}

fn modern_request() -> (LaunchRequest, PlatformCtx) {
    let (mut request, ctx) = legacy_forge_request();
    request.instance.name = "1.20.1".to_string();
    request.instance.version = GameVersion::parse("1.20.1");
    request.manifest.main_class = Some("net.minecraft.client.main.Main".to_string());
    request.manifest.legacy_arguments = None;
    request.manifest.jvm = modern_jvm_args();
    request.manifest.game = modern_game_args();
    (request, ctx)
}

fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

fn assert_no_raw_placeholder(command: &AssembledCommand) {
    let raw: Vec<String> = command
        .argv()
        .into_iter()
        .filter(|arg| arg.contains("${"))
        .collect();
    assert!(
        raw.is_empty(),
        "argv 里还有未替换的占位符：{raw:?}\n完整 argv：{}",
        command.display()
    );
}

/// ① 离线启动：全部必需占位符都被定义，argv 里一个 `${...}` 都不剩。
///
/// 改前红：`${clientid}` / `${auth_xuid}` 未登记 ⇒ 原样进 argv。
#[test]
fn offline_argv_has_no_unresolved_placeholders() {
    let (mut request, ctx) = modern_request();
    let meta = offline_meta("Steve", 1).expect("建离线元数据");
    request.auth = offline_login(&meta).expect("离线占位");

    let command = assemble(&request, &ctx).expect("组装应成功");
    assert_no_raw_placeholder(&command);

    // 穷举：清单引用到的每个离线必需键都必须有定义（不只是 clientid / auth_xuid）。
    let map = PlaceholderMap::from_request(&request, &ctx);
    for key in OFFLINE_REQUIRED {
        assert!(map.get(key).is_some(), "占位符 ${{{key}}} 未登记");
    }

    // 官方启动器才有的两个键：登记为空串（见文件头）。
    assert_eq!(
        value_after(&command.args, "--clientId"),
        Some(""),
        "离线没有官方 clientId，必须登记为空串"
    );
    assert_eq!(
        value_after(&command.args, "--xuid"),
        Some(""),
        "离线没有真实 xuid，必须登记为空串"
    );
    // 离线账户不是 MSA：legacy 才不会被 1.20.1 客户端拉去取 profile key pair。
    assert_eq!(value_after(&command.args, "--userType"), Some("legacy"));
    assert_eq!(value_after(&command.args, "--username"), Some("Steve"));
    let expected_uuid = offline_uuid("Steve");
    assert_eq!(
        value_after(&command.args, "--uuid"),
        Some(expected_uuid.as_str())
    );
    assert_eq!(
        value_after(&command.args, "--accessToken"),
        Some(request.auth.access_token.as_str())
    );
}

/// 旧版 `minecraftArguments` 整串：同样不允许残留占位符（覆盖 `${auth_session}` 等别名）。
#[test]
fn legacy_offline_arguments_have_no_unresolved_placeholders() {
    let (mut request, ctx) = legacy_forge_request();
    let meta = offline_meta("Steve", 1).expect("建离线元数据");
    request.auth = offline_login(&meta).expect("离线占位");
    request.manifest.legacy_arguments = Some(
        "--username ${auth_player_name} --session ${auth_session} \
         --version ${version_name} --gameDir ${game_directory} --assetsDir ${assets_root} \
         --assetIndex ${assets_index_name} --uuid ${auth_uuid} \
         --accessToken ${auth_access_token} --userType ${user_type} \
         --userProperties ${user_properties}"
            .to_string(),
    );

    let command = assemble(&request, &ctx).expect("组装应成功");
    assert_no_raw_placeholder(&command);
    assert_eq!(value_after(&command.args, "--userType"), Some("legacy"));
    assert_eq!(value_after(&command.args, "--userProperties"), Some("{}"));
}

/// ② 微软账户：真实账户值照旧进 argv（防「一律抹空」误伤）。
#[test]
fn microsoft_argv_keeps_real_values() {
    let (mut request, ctx) = modern_request();
    let session = MicrosoftSession::new(
        "0f8fad5bd9cb469fa16570867728950e",
        "RealSteve",
        Secret::new("real-mc-access-token"),
        Secret::new("real-refresh-token"),
        86_400,
        1_000,
        None,
    );
    request.auth = session.to_placeholders().expect("微软占位");

    let command = assemble(&request, &ctx).expect("组装应成功");
    assert_no_raw_placeholder(&command);
    assert_eq!(value_after(&command.args, "--username"), Some("RealSteve"));
    assert_eq!(
        value_after(&command.args, "--uuid"),
        Some("0f8fad5bd9cb469fa16570867728950e")
    );
    assert_eq!(
        value_after(&command.args, "--accessToken"),
        Some("real-mc-access-token")
    );
    assert_eq!(value_after(&command.args, "--userType"), Some("msa"));
}
