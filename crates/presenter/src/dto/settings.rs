//! 设置页 DTO：设置分组的通用行模型。
//!
//! 「行」是 UI 与 `core::setting` schema 之间的唯一形状：一行 = 一个键 + 一种控件 +
//! 当前值。写回走 [`crate::dto::AppCommand::SetSetting`]，由 host 用 `SettingStore::set`
//! 落盘（不自己拼 JSON、不另立配置文件，`AGENTS §6`）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 「我刚自己写完了设置，请重发一份快照」的动作键（M204 起，M520 改名）。
///
/// 页面**自己**用页面侧 `SettingStore` 原子写盘时（`set` 几个键 + 一次 `save()`）不经过
/// [`crate::dto::AppCommand::SetSetting`] 的写盘分支，而 `CoreEvent::SettingsChanged` 全仓只有两处
/// 发出（`dispatch.rs` 的 `SetSetting` 分支、`host/mod.rs` 的 `refresh_all`）⇒ 写成功之后
/// `AppState::settings_groups` 里那几行会陈旧到下一次任何别的写入。发这条动作键走 `SetSetting` 分支，
/// 就能在**不写盘、不发网络**的前提下让 host 重发一次快照。
///
/// **今天唯一的调用方**：MCP 令牌行（`app-iced` 的 `app/update/settings/mcp.rs::refresh_mcp_snapshot`）
/// ——生成或粘贴令牌之后刷新 `agent.mcp.token` 那一行。M520 之前还有 Java 组的三处调用点，那个分组的
/// 生产者已随 M520 删掉。
///
/// **M520 为什么改名**：原名 `java.action.refresh` 是「某个组私有」的形状，而它服务的是**任意**页面侧
/// 自写盘之后的刷新；删掉 Java 组之后那个前缀指着一个不存在的组（M483 已把这条登记成债）。改名不破坏
/// 兼容：它不是 schema 键（`core::setting::keys` 里没有它，手写进 `launcher.json` 只会被当成未知键
/// 忽略），而它唯一的载体 [`crate::dto::AppCommand`] 只在进程内走（生产侧唯一实现 `host::CoreHost`，
/// 仓库里没有把 `AppCommand` 写进日志 / JSONL / 磁盘的地方，CLI 也不认它）。
///
/// 与 `host::engine::DETECT_REGION_ACTION`（`download.action.detect_region`，M165）同一族：键名带
/// `action` 段，是为了让人一眼看出它**不是** schema 键。
pub const SETTINGS_REFRESH_ACTION: &str = "settings.action.refresh";

/// 控件类型（决定设置页画什么）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingControl {
    /// 开关
    Toggle,
    /// 分段单选（`options` + `selected`）
    Choice,
    /// 单行文本（`value_text`）
    Text,
    /// 只读展示（当前路径/当前版本这类）
    ReadOnly,
    /// 动作按钮（`action` 给回调 id）
    Action,
}

/// 一行设置。
///
/// ## 两个字段族：prose（原文）与 key（模板）+ args（值）——M477
///
/// `label` / `description` / `options` 是**原文**通道（老事件 / 老 JSONL / 未迁移的段）；
/// `label_key` / `description_key` / `note_key` / `options_keys` / `args` 是**模板 + 值**通道，
/// UI 按当前语言从目录现求。与 `Toast` 的 `key` + `args` 同一条形状（M475）：`unlucky_i18n::Key`
/// 过不了进程边界（i18n 零依赖、不 derive `Serialize`），所以边界上只走**字符串稳定码**，
/// UI 侧用一张显式接线表把码翻成 `Key`（`app-iced/src/pages/settings/download/keys.rs`）。
///
/// 为什么 prose 不删：它承载「今天所有已经推出去的事件」；新字段全都 `#[serde(default)]`，老数据
/// 读进来只是没有 key，那时 prose 就是全部真相。
///
/// **M477 的落法（塔台裁决取 (a)）：迁移后的行 prose 是空串，文案全在 key + args 里。**
/// 另一条路 (b) 是双写（prose 留中文当兜底）；选 (a) 是因为验收里有一条「转出来的行 `label` /
/// `description` / `options` 零 CJK」，而 (b) 的兜底会在英文界面漏中文。**不可接受的是第三种**：
/// 把码塞进 prose、让 UI 靠「看起来像码」区分——隐式约定，下一个人一定读错。
/// 代价：迁移后的行一旦码认不出，界面**画空**（不降级画码）。这只会发生在「presenter 加了码、
/// UI 忘了接线」那一刻，而此刻 `keys_tests.rs` 的表覆盖用例会先红。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingRowView {
    /// schema 键（`download.concurrency`）
    pub key: String,
    /// 行标题（有 `label_key` 时是**兜底**文本，见结构体文档）
    pub label: String,
    /// 说明/当前值附注（同上）
    pub description: String,
    /// 控件
    pub control: SettingControl,
    /// 开关值
    pub flag: bool,
    /// 单选序号
    pub selected: i32,
    /// 单选项文案（写回时用的**值原文**，不是显示名）
    pub options: Vec<String>,
    /// 文本值
    pub value_text: String,
    /// 动作 id（`detect_region` 这类）
    pub action: String,
    /// 标题的稳定码。`None` = 这一行还没有 key（老快照 / 别的分组），照旧画 `label`。
    #[serde(default)]
    pub label_key: Option<String>,
    /// 说明的稳定码。**模板里只有 `{名字}`，没有数字**——值走 [`Self::args`]（M477 正解）。
    #[serde(default)]
    pub description_key: Option<String>,
    /// 说明的**条件第二段**（「原值 … 生效」这种只在特定情况下出现的整句）。与
    /// [`Self::description_key`] 用**同一份** `args`，UI 拿换行把它们分成两段。
    ///
    /// 为什么单独一个字段：那两段是两条独立目录条目。拼进 `description_key` 就得给每行抄两份长
    /// 说明，而两份长说明迟早会说两种话。这是本 mission 对契约的唯一加项（任务书列了四个字段，
    /// note 是第五个），四个任务字段一个不少，理由写在报告里。
    #[serde(default)]
    pub note_key: Option<String>,
    /// 单选项的稳定码（`options` 同序）。空表 = 选项就是**值原文**，不翻译（本组即如此：
    /// `auto` / `cn` / `8` 这些是要写回 schema 的档位值，翻成「自动」就得再拆一个显示名，
    /// 那会动写回路径——不在本条范围）。
    #[serde(default)]
    pub options_keys: Vec<String>,
    /// 模板参数（`{raw}` / `{factory}` 这类）。键是占位符名，值是**现读现算**的上屏文本。
    #[serde(default)]
    pub args: BTreeMap<String, String>,
}

impl SettingRowView {
    /// 空壳：六个构造器都从这里长出来，于是「加一个字段」只改这一处。
    fn bare(key: &str, label: &str, description: &str, control: SettingControl) -> Self {
        Self {
            key: key.to_string(),
            label: label.to_string(),
            description: description.to_string(),
            control,
            flag: false,
            selected: 0,
            options: Vec::new(),
            value_text: String::new(),
            action: String::new(),
            label_key: None,
            description_key: None,
            note_key: None,
            options_keys: Vec::new(),
            args: BTreeMap::new(),
        }
    }

    /// 开关行。
    pub fn toggle(key: &str, label: &str, description: &str, value: bool) -> Self {
        Self {
            flag: value,
            ..Self::bare(key, label, description, SettingControl::Toggle)
        }
    }

    /// 单选行。
    pub fn choice(
        key: &str,
        label: &str,
        description: &str,
        options: &[&str],
        selected: i32,
    ) -> Self {
        Self {
            selected,
            options: options.iter().map(|item| (*item).to_string()).collect(),
            ..Self::bare(key, label, description, SettingControl::Choice)
        }
    }

    /// 文本行。
    pub fn text(key: &str, label: &str, description: &str, value: &str) -> Self {
        Self {
            value_text: value.to_string(),
            ..Self::bare(key, label, description, SettingControl::Text)
        }
    }

    /// 只读行（没有 schema 键，也没有 key：它画的是值本身）。
    pub fn read_only(label: &str, value: &str) -> Self {
        Self {
            value_text: value.to_string(),
            ..Self::bare("", label, value, SettingControl::ReadOnly)
        }
    }

    /// 动作行。
    pub fn action(key: &str, label: &str, description: &str, action: &str) -> Self {
        Self {
            action: action.to_string(),
            ..Self::bare(key, label, description, SettingControl::Action)
        }
    }

    /// **给了 key**：标题与说明改由目录现求，prose **清空**（契约 (a)，理由见结构体文档）。
    ///
    /// 参数是两条稳定码（见下面 `impl` 里那一族 `CODE_*` 常量）。清空而不是留着中文，是为了让
    /// 「英文界面里漏出中文」这条兜底通道在迁移后的行上**不存在**；UI 侧规则始终是「key 有则
    /// 目录现求，否则照旧用 prose」——两条路都在，只是这一族行的 prose 是空的。
    #[must_use]
    pub fn keyed(mut self, label: &str, description: &str) -> Self {
        self.label_key = Some(label.to_string());
        self.description_key = Some(description.to_string());
        self.label = String::new();
        self.description = String::new();
        self
    }

    /// 加一条**条件第二段**（与 `description_key` 共用 `args`；UI 用换行分段）。
    ///
    /// prose 不参与（它已经是空串）：第二段只在 UI 渲染完两条模板之后按换行拼上去。
    #[must_use]
    pub fn note(mut self, code: &str) -> Self {
        self.note_key = Some(code.to_string());
        self
    }

    /// 填一个模板参数（`值` 是上屏文本，不是数字——越界/坏值也能进这句话）。
    #[must_use]
    pub fn arg(mut self, name: &str, value: impl Into<String>) -> Self {
        self.args.insert(name.to_string(), value.into());
        self
    }
}

/// 一个设置分组（设置页右栏的一段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingGroupView {
    /// 分组 id（与设置页子导航的 `SettingSection` 同名：download / java / data / ai / mcp）
    pub id: String,
    /// 分组标题
    pub title: String,
    /// 标题的稳定码（M477）。设置页左侧那一列画的是 `Group.name`（页面常量），快照里这个标题
    /// 今天**不上屏**——它进契约是为了整段可翻时不留一个中文字段（`keys_tests.rs` 把标题一起扫）。
    /// 哪天真把它画出来，UI 侧照 `SettingRowView` 那一套走（码 → `Key` → `catalog.render`）。
    #[serde(default)]
    pub title_key: Option<String>,
    /// 行
    pub rows: Vec<SettingRowView>,
}

impl SettingGroupView {
    /// 建组。
    pub fn new(id: &str, title: &str) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            title_key: None,
            rows: Vec::new(),
        }
    }

    /// 给标题挂稳定码（prose 清空，理由同 [`SettingRowView::keyed`]）。
    ///
    /// 注意：设置页今天画的是 `Group.name`（页面常量），快照里这个标题**不上屏**——清的只是契约。
    #[must_use]
    pub fn keyed(mut self, code: &str) -> Self {
        self.title_key = Some(code.to_string());
        self.title = String::new();
        self
    }

    /// 追加一行（链式）。
    pub fn with(mut self, row: SettingRowView) -> Self {
        self.rows.push(row);
        self
    }
}

// ---------------------------------------------------------------- 稳定码（下载与镜像这一段）

/// **设置页「下载与镜像」这一段的稳定码**（M477）。改一个字符串 = 改一条契约：UI 侧的接线表
/// （`app-iced/src/pages/settings/download/keys.rs`）会认不出它，那一格只能画空。
///
/// 为什么挂在 `SettingRowView` 上而不是模块级 `pub const`：`dto::settings` 是**私有模块**
/// （`dto/mod.rs` 的 `mod settings;`），公开面是那条不在本 scope 里的 `pub use` 清单，于是模块级
/// 常量出不了 `dto`——而 UI 侧必须拿到码才能建接线表。挂在公开类型上的关联常量是唯一不改
/// `dto/mod.rs` 也能跨 crate 取到的位置。
///
/// 是字符串而不是 `unlucky_i18n::Key`：`i18n` 零依赖、`Key` 不 derive `Serialize`，过不了边界。
impl SettingRowView {
    /// 下载段：组标题（配对字段是 [`SettingGroupView::title_key`]）
    pub const CODE_GROUP_TITLE: &'static str = "settings.download.title";
    /// 下载段：并发数标题
    pub const CODE_CONCURRENCY_LABEL: &'static str = "settings.download.concurrency.label";
    /// 下载段：并发数说明（占位符 `{factory}` / `{max}`）
    pub const CODE_CONCURRENCY_HINT: &'static str = "settings.download.concurrency.hint";
    /// 下载段：单源尝试次数标题
    pub const CODE_RETRY_LABEL: &'static str = "settings.download.retry.label";
    /// 下载段：单源尝试次数说明（占位符 `{factory}`）
    pub const CODE_RETRY_HINT: &'static str = "settings.download.retry.hint";
    /// 下载段：地区判定标题
    pub const CODE_REGION_LABEL: &'static str = "settings.download.region.label";
    /// 下载段：地区判定说明
    pub const CODE_REGION_HINT: &'static str = "settings.download.region.hint";
    /// 下载段：镜像偏好标题
    pub const CODE_MIRROR_LABEL: &'static str = "settings.download.mirror.label";
    /// 下载段：镜像偏好说明
    pub const CODE_MIRROR_HINT: &'static str = "settings.download.mirror.hint";
    /// 下载段：代理模式标题
    pub const CODE_PROXY_MODE_LABEL: &'static str = "settings.download.proxy_mode.label";
    /// 下载段：代理模式说明
    pub const CODE_PROXY_MODE_HINT: &'static str = "settings.download.proxy_mode.hint";
    /// 下载段：HTTP 代理标题
    pub const CODE_PROXY_URL_LABEL: &'static str = "settings.download.proxy_url.label";
    /// 下载段：HTTP 代理说明
    pub const CODE_PROXY_URL_HINT: &'static str = "settings.download.proxy_url.hint";
    /// 下载段：HTTP 代理的**条件第二段**（地址用不了 ⇒ 已回落直连；占位符 `{problem}`）
    pub const CODE_PROXY_FALLBACK: &'static str = "settings.download.proxy_url.fallback";
    /// 下载段：GitHub 加速前缀标题
    pub const CODE_GH_PROXY_LABEL: &'static str = "settings.download.gh_proxy.label";
    /// 下载段：GitHub 加速前缀说明（占位符 `{current}`，由 UI 用下面三条档位码现求）
    pub const CODE_GH_PROXY_HINT: &'static str = "settings.download.gh_proxy.hint";
    /// gh-proxy 档位一：跟随内置默认
    pub const CODE_GH_STATE_BUILTIN: &'static str = "settings.download.gh_proxy.state.builtin";
    /// gh-proxy 档位二：已关闭
    pub const CODE_GH_STATE_OFF: &'static str = "settings.download.gh_proxy.state.off";
    /// gh-proxy 档位三：覆盖为某个前缀（占位符 `{prefix}`，前缀本身走 `args`）
    pub const CODE_GH_STATE_PREFIX: &'static str = "settings.download.gh_proxy.state.prefix";
    /// 下载段：重新检测地区标题
    pub const CODE_DETECT_REGION_LABEL: &'static str = "settings.download.detect_region.label";
    /// 下载段：重新检测地区说明
    pub const CODE_DETECT_REGION_HINT: &'static str = "settings.download.detect_region.hint";
    /// 结论句：原值按**出厂值**生效（占位符 `{raw}` / `{factory}`）
    pub const CODE_APPLIED_FACTORY: &'static str = "settings.download.applied.factory";
    /// 结论句：原值按**生效值**生效（占位符 `{raw}` / `{effective}`）
    pub const CODE_APPLIED_EFFECTIVE: &'static str = "settings.download.applied.effective";
    /// M697：启动预取版本清单（开关行）标题
    pub const CODE_PREFETCH_LABEL: &'static str = "settings.download.prefetch.label";
    /// M697：启动预取版本清单说明
    pub const CODE_PREFETCH_HINT: &'static str = "settings.download.prefetch.hint";

    /// 这一段**允许出现在 `args` 里的名字**（与目录模板里的 `{名字}` 是同一份契约）。
    ///
    /// 两侧各自的用例都拿它当白名单：presenter 侧断言「转出来的 args 键全在这张表里」，UI 侧断言
    /// 「模板里的占位符全在这张表里（外加 UI 自己求的 `current`）」。于是「presenter 发 `raww`、
    /// 模板写 `{raw}`」这种静默错位会被两边同时钉住——没有这一**份共享清单**，两边各写一份白名单
    /// 就只是两次自说自话。
    pub const ARG_NAMES: &'static [&'static str] = &[
        "raw",
        "factory",
        "effective",
        "max",
        "problem",
        "prefix",
        "state",
    ];
}

/// 在分组快照里找一个键的当前值（设置页回填用）。
pub fn find_row<'a>(groups: &'a [SettingGroupView], key: &str) -> Option<&'a SettingRowView> {
    groups
        .iter()
        .flat_map(|group| group.rows.iter())
        .find(|row| row.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_carry_exactly_one_control_kind() {
        let toggle = SettingRowView::toggle("agent.mcp.enabled", "MCP", "", true);
        assert_eq!(toggle.control, SettingControl::Toggle);
        assert!(toggle.flag);

        let choice = SettingRowView::choice("download.region", "地区", "", &["auto", "cn"], 1);
        assert_eq!(choice.options, vec!["auto", "cn"]);
        assert_eq!(choice.selected, 1);

        let action = SettingRowView::action("java.action", "检测", "", "detect_region");
        assert_eq!(action.action, "detect_region");
    }

    #[test]
    fn find_row_scans_all_groups() {
        let groups = vec![
            SettingGroupView::new("download", "下载").with(SettingRowView::text(
                "download.proxy_url",
                "代理",
                "",
                "",
            )),
            SettingGroupView::new("mcp", "MCP").with(SettingRowView::toggle(
                "agent.mcp.enabled",
                "开关",
                "",
                false,
            )),
        ];
        assert_eq!(
            find_row(&groups, "agent.mcp.enabled").map(|row| row.label.as_str()),
            Some("开关")
        );
        assert!(find_row(&groups, "nope").is_none());
    }

    #[test]
    fn rows_are_serde_round_trip_safe() {
        let group = SettingGroupView::new("download", "下载").with(SettingRowView::choice(
            "download.concurrency",
            "并发",
            "",
            &["4", "8", "16"],
            1,
        ));
        let text = serde_json::to_string(&group).expect("序列化");
        let back: SettingGroupView = serde_json::from_str(&text).expect("反序列化");
        assert_eq!(back, group);
    }
}
