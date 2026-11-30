//! 设置页「助手（AI）」分组文案（M174）：状态矩阵四档 + 五个输入项 + 测试连接六档。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节。本域在装配链里排在
//! `settings_download_entries` 之后、`core_text_entries` 之前（设置页五域的位置），
//! 所以金表那几行也要插在 `SettingsAppearanceCornerSuspended` 之后——**顺序即 `Key::ALL`**。
//!
//! 三条口径：
//!
//! 1. **失败四种各写各的句子**（鉴权 / 模型不存在 / 不可达 / 超时）：合成一句「测试失败」等于
//!    让用户自己猜是 key 错了还是地址错了；
//! 2. 密钥的**值**永远不进文案：只有 `{chars}`（已存字符数）与「未配置」两种说法；
//! 3. 技术名词不翻：`base_url` / `OpenAI` / `Anthropic` / `Ollama` 原样。

macro_rules! settings_ai_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 左列分组名（与 NavSettings 同源：左列是导航，标题在正文里）
            SettingsGroupAssistant => ("Assistant", "助手"),
            // ── 状态矩阵（未配置 / 已配置 / 已通过 / 测试失败）
            SettingsAiStatusLabel => ("Status: {status}", "状态：{status}"),
            SettingsAiStatusUnconfigured => ("not configured", "未配置"),
            SettingsAiStatusConfigured => ("configured", "已配置"),
            SettingsAiStatusVerified => ("verified", "连接已通过"),
            SettingsAiStatusTestFailed => ("test failed", "测试失败"),
            // ── 开关
            SettingsAiEnable => ("Enable the assistant", "启用助手"),
            SettingsAiEnableHint => (
                "With this off, the assistant stays quiet; crash diagnosis from the rule engine keeps working.",
                "关掉之后助手不再工作；规则引擎的崩溃诊断照常可用。"
            ),
            // ── YOLO（M390）：开关旁边必须有一句人话说清它是什么、有多危险。
            SettingsAiYolo => ("Skip confirmations (YOLO)", "跳过确认（YOLO）"),
            SettingsAiYoloHint => (
                "With this on the assistant stops asking before it acts: high-sensitivity writes (config changes, shell commands) run straight away. Flip it and it is already in effect — no restart, no Save.",
                "打开后 AI 动手前不再问你：高敏感写（改配置、跑命令）直接执行。一拨就生效——不用重启，也不用点「保存」。"
            ),
            // 这句是**开着才画**的（红字）：只说「不会因此多改一个键」的三条证据。
            SettingsAiYoloDanger => (
                "It only skips the question, not the answer: credential keys (ai.api_key and the rest) still cannot be written, and the audit still records yolo=true, so every auto-approved write stays traceable.",
                "它只跳过「问」这一步，不会让 AI 多改一个键：凭据类键（ai.api_key 等）永远写不到，审计照记 yolo=true，事后能查出哪一笔是自动放行的。"
            ),
            // ── 崩溃自动分析（M605）。一拨就生效，与 YOLO 同一条落盘纪律；文案克制：
            // 说清触发条件（崩溃 + 已配置 + 规则没把握）与「手动入口永远在」。
            SettingsAiCrashAuto => ("Analyze crashes automatically", "崩溃时自动分析"),
            SettingsAiCrashAutoHint => (
                "When a run crashes, the assistant is configured, and the rule engine has no confident answer, the side panel opens and the assistant reads the crash report. The crash page always keeps a manual button.",
                "一局崩溃、助手已配置、而规则引擎没有确定结论时，自动展开助手并分析本次崩溃日志。崩溃页始终保留手动分析按钮。"
            ),
            // ── 提供商
            SettingsAiProviderLabel => ("Provider", "提供商"),
            SettingsAiProviderOpenAi => ("OpenAI compatible", "OpenAI 兼容"),
            SettingsAiProviderAnthropic => ("Anthropic", "Anthropic 原生"),
            SettingsAiProviderOllama => ("Ollama", "Ollama 原生"),
            SettingsAiProviderDisabled => ("Disabled", "已禁用"),
            // ── 端点 / 模型
            SettingsAiBaseUrl => ("Endpoint (base_url)", "端点（base_url）"),
            SettingsAiBaseUrlPlaceholder => ("http://127.0.0.1:8080/v1", "例：http://127.0.0.1:8080/v1"),
            SettingsAiBaseUrlHint => (
                "The /v1 root of an OpenAI-compatible service. Leave empty to use the provider default.",
                "OpenAI 兼容服务的 /v1 根地址；留空则用该提供商的默认端点。"
            ),
            SettingsAiEffective => ("Effective: {value}", "生效：{value}"),
            SettingsAiModel => ("Model name", "模型名称"),
            SettingsAiModelPlaceholder => ("deepseek-chat", "例：deepseek-chat"),
            // ── 密钥（只有字符数与掩码，没有值）
            SettingsAiApiKey => ("API key", "API 密钥"),
            SettingsAiApiKeyPlaceholder => ("Paste the key", "粘贴密钥"),
            SettingsAiApiKeyConfigured => (
                "A key is stored ({chars} characters). Leave this empty to keep it.",
                "已保存密钥（{chars} 个字符）。留空则保持不变。"
            ),
            SettingsAiApiKeyMissing => ("No key stored yet", "还没有保存密钥"),
            SettingsAiShow => ("Show", "显示"),
            SettingsAiHide => ("Hide", "隐藏"),
            // ── 动作与回执
            SettingsAiSave => ("Save", "保存"),
            SettingsAiTest => ("Test connection", "测试连接"),
            SettingsAiTesting => ("Testing…", "正在测试…"),
            // M389：这句必须说真话，而且**不许枚举**——枚举式清单一定会再烂。
            // 查过的装配期快照键（`AiSettings::load`，`crates/cli/src/commands/agent/probe.rs:209-225`）：
            // `ai.enabled` / `ai.provider` / `ai.base_url` / `ai.model` / `ai.api_key`——**五键全是**；
            // 立刻生效的只有 `ai.yolo`（判定点现读文件）。所以只说「除 YOLO 外」，
            // 不点名字，将来加键也不会再说半真话。
            SettingsAiSaved => (
                "Saved. The YOLO switch applies immediately; the other assistant settings apply once the assistant session is rebuilt (restart the launcher, or the next message while the assistant is simulated).",
                "已保存。YOLO 开关立刻生效；其余助手设置要等助手会话重建后才生效（重启启动器，或仍是模拟助手时的下一次发送）。"
            ),
            SettingsAiRefused => ("Not saved: {reason}", "未保存：{reason}"),
            SettingsAiUnsaved => ("There are unsaved changes.", "有未保存的改动。"),
            SettingsAiNoStorage => (
                "No settings file is available in this run, so nothing can be saved or tested.",
                "这一次运行没有可用的设置文件，保存与测试都做不了。"
            ),
            SettingsAiTestDisabled => (
                "Fill in the missing field before testing: {missing}.",
                "先补上这一项再测试：{missing}。"
            ),
            // ── 缺项（四种各说各的）
            SettingsAiMissingDisabled => ("the assistant is disabled", "助手处于关闭状态"),
            SettingsAiMissingBaseUrl => ("the endpoint address", "端点地址"),
            SettingsAiMissingModel => ("the model name", "模型名称"),
            SettingsAiMissingApiKey => ("the API key", "API 密钥"),
            // ── 拒绝保存的原因（本地校验）
            SettingsAiReasonProvider => ("the provider value is not recognised", "提供商取值不认识"),
            SettingsAiReasonBaseUrl => ("the endpoint must start with http:// or https://", "端点必须以 http:// 或 https:// 开头"),
            SettingsAiReasonModel => ("the model name is required", "必须填模型名称"),
            // ── 测试结论（六档）
            SettingsAiTestPassed => ("Connected — the endpoint answered.", "连接通过 —— 端点有正常回应。"),
            SettingsAiTestAuth => ("Authentication failed: the endpoint rejected the key.", "鉴权失败：端点拒绝了这个密钥。"),
            SettingsAiTestModel => ("The endpoint answered, but this model does not exist.", "端点通了，但没有这个模型。"),
            SettingsAiTestUnreachable => ("The endpoint is unreachable.", "端点不可达。"),
            SettingsAiTestTimeout => ("Timed out while waiting for the endpoint.", "等端点回应超时了。"),
            SettingsAiTestOther => ("The request failed for another reason (see the detail below).", "请求因为别的原因失败了（详情见下）。"),
            SettingsAiTestNotConfigured => ("Nothing was sent: the configuration is incomplete.", "什么都没有发出去：配置还不完整。"),
            SettingsAiTestTarget => ("Target: {base_url} · model {model} · {ms} ms", "目标：{base_url} · 模型 {model} · {ms} 毫秒"),
            SettingsAiTestDetail => ("Detail: {detail}", "详情：{detail}"),
            // ── M479：presenter 快照里 `mcp` 组的行文案（`host/settings/mcp.rs`）。
            //
            // `SettingsMcpRow*` 从 M482 起有真渲染器（`pages/settings/mcp/**`，`registry::GROUPS` 的
            // 第 7 组，按 `GROUP_ID` 从 `States::settings` 取自己那组），M483 又加了两行。
            //
            // **M520**：同一段原来的 `SettingsAiRow*` 12 条（presenter 快照里 `ai` 组那五行）随
            // `host/settings/ai.rs` 一起删了——那一组没有渲染器（助手页是自绘表单
            // `pages/settings/ai/**`，直接读写 `launcher.json`），只有退役的 Slint 树画过它。
            //
            // 为什么 MCP 落在本文件（AI 域）而不是新建 `mcp.rs`：新建域要往 `catalog.rs`（398 行）
            // 的装配链里加一行（任务书禁令），而 MCP server 本来就是**助手的对外面**
            // （`crates/agent` 的工具内核双投影），放这里域界也说得通。
            SettingsMcpRowTitle => ("MCP server", "MCP 服务器"),
            SettingsMcpRowEnabledLabel => ("Expose an MCP server", "对外提供 MCP server"),
            SettingsMcpRowEnabledHint => (
                "Streamable HTTP on 127.0.0.1 (stdio has to be started explicitly)",
                "127.0.0.1 上的 Streamable HTTP（stdio 需显式启动）"
            ),
            SettingsMcpRowPortLabel => ("Port", "端口"),
            SettingsMcpRowPortHint => (
                "1024~65535, bound to 127.0.0.1 only",
                "1024~65535，只绑 127.0.0.1"
            ),
            SettingsMcpRowAllowWriteLabel => (
                "Let external clients write settings",
                "允许外部客户端写配置"
            ),
            SettingsMcpRowAllowWriteHint => (
                "Read-only by default; writes still go through the schema whitelist and per-level confirmation",
                "默认只读；写仍受 schema 白名单与分级确认约束"
            ),
            SettingsMcpRowAddressLabel => ("Client address", "客户端地址"),
            // 值（`value_text`）里已经是完整 URL ⇒ 说明这一句**只讲剩下的事**（回环 + 令牌怎么带）。
            // 复写一遍 URL 的话，将来接上渲染器就是同一串字画两遍（M479 r1 复审 P2-3 第 1 条）。
            //
            // M483 改写：原文是「令牌见 agent.mcp.token，AI 不可写」——那是**拿不到令牌**的年代
            // （用户只能自己去改文件）。令牌行与「生成新令牌」接上之后，这句话该说的是**怎么带**。
            SettingsMcpRowAddressHint => (
                "Loopback only · clients must send Authorization: Bearer <token>",
                "只绑回环 · 客户端须带 Authorization: Bearer <令牌>"
            ),
            // ── M483：令牌行 + 「生成新令牌」动作行。
            //
            // 令牌的**值**永远不进文案（与 `ai.api_key` 同一条红线）：这里只有 `{chars}` 与
            // 「未配置」两种说法，明文只活在设置页的内存里、且只显示一次。
            SettingsMcpRowTokenLabel => ("Access token", "访问令牌"),
            SettingsMcpRowTokenConfigured => (
                "Stored ({chars} characters) · paste a new one to replace it",
                "已配置（{chars} 个字符）· 粘贴新的可替换"
            ),
            SettingsMcpRowTokenMissing => (
                "Not configured · paste a token here, or generate one below",
                "未配置 · 可粘贴一个，或用下面的「生成新令牌」"
            ),
            SettingsMcpRowTokenGenerateLabel => ("Generate a new token", "生成新令牌"),
            // 「只显示一次」这件事必须写在**动作行自己的说明**里：用户点之前就该知道要当场抄走。
            SettingsMcpRowTokenGenerateHint => (
                "The new token is shown once, right here; clients send it as Authorization: Bearer <token>",
                "新令牌只在这里显示一次；客户端以 Authorization: Bearer <令牌> 发送"
            ),
            // ── M483：生成之后那一块「只这一次」面板（只在设置页内存里活到离开本组为止）。
            SettingsMcpTokenOnceTitle => ("New token — shown once", "新令牌——只显示这一次"),
            SettingsMcpTokenOnceBody => (
                "Copy it into your MCP client now. Leaving this page discards it: nothing can show it again.",
                "现在就复制到 MCP 客户端。离开这一页它就没了——之后没有办法再看。"
            ),
            // 写盘失败只有一句话（原因在 core 的 `Display` 里是中文整句，与助手页 M479 同一处置）。
            SettingsMcpTokenFailed => (
                "The token was not written to launcher.json: {reason}",
                "令牌没能写进 launcher.json：{reason}"
            ),
            // ── M484/M486：`core::setting::error::SettingError` 的十六条码（设置页**写盘失败**那一格）。
            //
            // 为什么落在本文件（AI 域）：这一族是 `core::setting` 的**跨分组**事实（任何写盘失败都可能
            // 出现），今天只有助手页的密钥行与 MCP 的令牌行把它们上屏。新建域要往 `catalog.rs`（398 行）
            // 的装配链里加一行（任务书禁令），与 M479 把 `SettingsMcpRow*` 收在这里是同一条理由。
            //
            // 中文这一侧与 core 的 `Display` **逐字相同**（`platform` 那条除外：它的 `Display` 只有
            // `{err}`，这里加了一句「平台层失败：」当引子）——同一条事实两种说法会让人以为出了两件事。
            // 英文这一侧不许有一个汉字；`{reason}` 的两种来源见 core `setting/error.rs` 的文件头。
            //
            // M486：`SettingsErrorIo*` 那六条是 `Io` **按 `io::ErrorKind` 分化**出来的——它们没有对应的
            // `Display` 句子（那是这一轮**新写的人话**），`{reason}` 只留在兜底码 `SettingsErrorIo` 里。
            // 哪些 kind 值得单独一句、`ERROR_SHARING_VIOLATION` 为什么只能进兜底，见 core 的文件头。
            SettingsErrorIo => ("I/O error at {path}: {reason}", "IO 失败 @ {path}: {reason}"),
            SettingsErrorIoPermissionDenied => (
                "No permission to write {path}",
                "{path} 没有写入权限"
            ),
            SettingsErrorIoNotFound => (
                "The folder holding {path} is not there",
                "找不到 {path} 所在的文件夹"
            ),
            SettingsErrorIoDiskFull => (
                "The disk is full, so {path} was not written",
                "磁盘满了，{path} 没能写进去"
            ),
            SettingsErrorIoReadOnlyVolume => (
                "{path} is on a read-only drive",
                "{path} 所在的磁盘是只读的"
            ),
            SettingsErrorIoIsADirectory => (
                "A folder already sits at {path}",
                "{path} 那个位置已经有个文件夹"
            ),
            SettingsErrorIoInvalidFilename => (
                "The system rejects this name or path length: {path}",
                "{path} 这个名字系统不认（太长或有不允许的字符）"
            ),
            SettingsErrorJson => ("Malformed JSON at {path}: {reason}", "JSON 失败 @ {path}: {reason}"),
            SettingsErrorReadOnly => (
                "The settings file is read-only, so nothing was saved: {path}",
                "文件只读，拒绝保存: {path}"
            ),
            SettingsErrorUnreadable => (
                "This settings file cannot be trusted ({compat}), so nothing was written: {path}",
                "文件不可读（{compat}），全程不写: {path}"
            ),
            SettingsErrorUnknownKey => (
                "The schema does not define this key: {key}",
                "schema 未定义该键: {key}"
            ),
            SettingsErrorInvalidValue => (
                "The value for {key} is not acceptable: {reason}",
                "值不合法 [{key}]: {reason}"
            ),
            SettingsErrorDeprecatedKey => (
                "The key {key} is deprecated — use {replaced_by} instead",
                "键 {key} 已废弃，请改用 {replaced_by}"
            ),
            SettingsErrorChainBroken => (
                "The migration chain is incomplete: {reason}",
                "迁移链不完整: {reason}"
            ),
            SettingsErrorMigration => (
                "Migrating {from} → {to} failed: {reason}",
                "迁移 {from} → {to} 失败: {reason}"
            ),
            SettingsErrorPlatform => (
                "Platform layer failure: {reason}",
                "平台层失败：{reason}"
            ),
        } }
    };
}

pub(crate) use settings_ai_entries;

/// M479：`ai` / `mcp` 两组**快照行**那批 key 的两条目录侧守卫。
///
/// 理由与 `general.rs` / `java.rs` 的同名用例一致：本组有渲染器，但目录侧仍只能守译文形状。
/// presenter 那半边在 `crates/presenter/src/host/settings/mcp_tests.rs`。
#[cfg(test)]
mod row_tests {
    use crate::catalog::{placeholders, Catalog, Key};
    use crate::lang::Lang;

    /// 本段两组的前缀（`SettingsMcpRow*` / `SettingsMcpToken*`；与 `settings.mcp.…` 码串一一对应）。
    /// M520 删掉了 `SettingsAiRow*`（12 条）：那一族只服务 presenter 的 `ai` 组生产者，而生产者已随
    /// 该组一起删。M483 加的令牌那一批（`SettingsMcpToken*` 是页面侧的「只这一次」面板，不带 `Row`
    /// 段，所以另立一组数）。
    const PREFIXES: [(&str, usize); 2] = [("SettingsMcpRow", 14), ("SettingsMcpToken", 3)];

    fn keys(prefix: &str) -> Vec<Key> {
        Key::ALL
            .iter()
            .copied()
            .filter(|key| key.name().starts_with(prefix))
            .collect()
    }

    /// 英文侧零 CJK、中文侧有汉字（三组各数一遍条数，漏一条也会红）。
    #[test]
    fn the_ai_and_mcp_rows_are_english_on_one_side_only() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        for (prefix, expected) in PREFIXES {
            let keys = keys(prefix);
            assert_eq!(keys.len(), expected, "{prefix} 的条数变了");
            for key in keys {
                let english = en.text(key);
                assert!(
                    !english.chars().any(is_cjk),
                    "{} 的英文里还有 CJK：{english}",
                    key.name()
                );
                assert!(
                    zh.text(key).chars().any(is_cjk),
                    "{} 的中文里一个汉字都没有（大概率是抄串了）：{}",
                    key.name(),
                    zh.text(key)
                );
            }
        }
    }

    /// 两侧占位符一致（`{chars}` / `{port}` 只写一边的话，那一侧会留一个没人替换的花括号）。
    #[test]
    fn the_ai_and_mcp_row_placeholders_match_across_languages() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        for (prefix, _) in PREFIXES {
            for key in keys(prefix) {
                let mut left = placeholders(en.text(key));
                let mut right = placeholders(zh.text(key));
                left.sort_unstable();
                right.sort_unstable();
                assert_eq!(left, right, "{}", key.name());
            }
        }
    }

    /// 会说话的值只能是占位符：令牌的**字符数**。
    ///
    /// 抓得住：有人把 `12 个字符` / `47823` 抄进模板（换台机器就说假话）；
    /// 抓不住：presenter 真的填了（那边有自己的用例）。
    #[test]
    fn the_value_carrying_ai_templates_keep_their_numbers_as_args() {
        let expected: &[(Key, &str)] = &[(Key::SettingsMcpRowTokenConfigured, "chars")];
        for lang in Lang::ALL {
            let catalog = Catalog::of(*lang);
            for (key, name) in expected {
                let text = catalog.text(*key);
                assert!(
                    placeholders(text).contains(name),
                    "{} 的 {} 缺占位符 {{{name}}}：{text}",
                    lang.tag(),
                    key.name()
                );
                let rendered = catalog.render(*key, &[(name, "4242")]);
                assert!(rendered.contains("4242"), "{rendered}");
            }
        }
    }

    /// MCP 地址那一行的**说明不许重复值里已有的 URL**（M479 r1 复审 P2-3 第 1 条）。
    ///
    /// 为什么要在目录这一层守：`value_text` 是完整 URL，`description_key` 只讲令牌与写保护。
    /// 有人「为了看得清楚」把 URL 抄回模板 ⇒ 一接渲染器就是同一串字画两遍，而两侧 CJK/占位符
    /// 三条用例全都绿（它们不看语义重复）。抓不住：别的行有没有同类的「值＋说明重复」。
    #[test]
    fn the_mcp_address_hint_does_not_repeat_the_value() {
        for lang in Lang::ALL {
            let text = Catalog::of(*lang).text(Key::SettingsMcpRowAddressHint);
            assert!(
                !text.contains("http://") && !text.contains("127.0.0.1"),
                "{} 的地址说明又抄了一遍 URL（值里已经有了）：{text}",
                lang.tag()
            );
        }
    }

    fn is_cjk(ch: char) -> bool {
        matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }
}
