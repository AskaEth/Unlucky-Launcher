//! 配置端口：`core::setting` 的直译（**唯一真相源**在 core，这里不复制校验规则）。
//!
//! 三条纪律：
//! 1. 每次调用都重新 `SettingStore::load`——外部 MCP 客户端可能刚改了配置，
//!    缓存一份快照会让审计里的 `old` 骗人；
//! 2. **敏感值一律掩码**（M12 `Sensitivity::High` + agent 的凭据词表两道）：
//!    工具结果会回灌模型、也可能发往远端 LLM，AI 只需要知道「这个键是什么、怎么改」；
//! 3. **落点只问 `Ctx::setting_path_for`**：端口不持有任何判据（钉根 / 模式分流全在
//!    `crate::context` 一处），所以 AI 改的键与 `ull config set` 改的键必然是同一份文件
//!    （M510；此前这里自己分流，`--data-dir` 钉根时 AI 写进了没人读的 `<exe>/.ULL/…`，
//!    而 CLI 写的是 `<X>/.ULL/…`）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{json, Map, Value};
use unlucky_agent::confirm::Sensitivity;
use unlucky_agent::port::{PortResult, SettingChange, SettingKey, SettingPort};
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::spec::{Sensitivity as CoreSensitivity, ValueKind};
use unlucky_core::setting::store::{SaveOutcome, SettingStore, SkipReason};

use crate::context::Ctx;

/// 掩码占位（与 CLI `config get` 同一串，读输出的人不用学两套）。
pub const MASK: &str = "<redacted>";

/// 把 `core::setting` 包成 agent 的 [`SettingPort`]。
#[derive(Debug, Clone)]
pub struct CoreSetting {
    /// 落点判据的唯一来源：`Ctx::setting_path_for`。
    ctx: Ctx,
}

impl CoreSetting {
    /// 按一次 CLI 运行上下文装配（与 `config get/set/dump` 共用同一个 `Ctx`）。
    #[must_use]
    pub fn from_ctx(ctx: &Ctx) -> Self {
        Self { ctx: ctx.clone() }
    }

    /// 某个键的落点文件——**直接问 `Ctx`**，这里不再有第二份判据。
    fn path_for(&self, key: &str) -> PathBuf {
        self.ctx.setting_path_for(key)
    }

    /// 按落点加载 store（读写都用它，`get`/`set` 不会各看一份文件）。
    fn store_for(&self, key: &str) -> SettingStore {
        SettingStore::load(self.path_for(key), launcher_schema())
    }

    /// 数据根那份（schema / 白名单等与落点无关的元数据都从它出）。
    fn store(&self) -> SettingStore {
        SettingStore::load(self.ctx.launcher_config(), launcher_schema())
    }
}

fn sensitivity_of(value: CoreSensitivity) -> Sensitivity {
    match value {
        CoreSensitivity::Low => Sensitivity::Low,
        CoreSensitivity::Medium => Sensitivity::Medium,
        CoreSensitivity::High => Sensitivity::High,
    }
}

fn kind_label(kind: &ValueKind) -> &'static str {
    match kind {
        ValueKind::Bool => "boolean",
        ValueKind::Int { .. } => "integer",
        ValueKind::Float { .. } => "number",
        ValueKind::Text { .. } => "string",
        ValueKind::Path => "path",
        ValueKind::Enum(_) => "enum",
        ValueKind::TextList => "string[]",
        ValueKind::EnumList(_) => "enum[]",
        ValueKind::Any => "json",
    }
}

/// 该键的值要不要在 AI 侧掩码：凭据词表命中，或 schema 标 `High`。
fn mask(value: Value, sensitive: bool) -> Value {
    if sensitive {
        json!(MASK)
    } else {
        value
    }
}

impl SettingPort for CoreSetting {
    /// 全量概要：每个键的生效值都取自**它自己的落点文件**（`Ctx::setting_path_for` 给的；
    /// standard 模式下数据根键是便携目录那份，`--data-dir` 钉根时全在一份里）。
    fn summary(&self) -> Value {
        let data = self.store();
        let schema = data.doc().schema().clone();
        let mut files: BTreeMap<PathBuf, SettingStore> = BTreeMap::new();
        files.insert(self.ctx.launcher_config(), data);
        let mut map = Map::new();
        for spec in schema.specs() {
            if spec.is_deprecated() {
                continue;
            }
            let sensitive = spec.ai.sensitivity == CoreSensitivity::High
                || unlucky_agent::redact::is_sensitive_key(spec.key);
            let landing = self.path_for(spec.key);
            if !files.contains_key(&landing) {
                files.insert(
                    landing.clone(),
                    SettingStore::load(&landing, launcher_schema()),
                );
            }
            let value = files
                .get(&landing)
                .and_then(|store| store.effective(spec.key).cloned())
                .unwrap_or(Value::Null);
            map.insert(spec.key.to_string(), mask(value, sensitive));
        }
        Value::Object(map)
    }

    fn get(&self, path: &str) -> PortResult<Value> {
        if unlucky_agent::redact::is_sensitive_key(path) {
            return Err(format!(
                "`{path}` 是凭据类配置，AI 不可读取也不可写入；请让用户自己在设置页查看"
            ));
        }
        let store = self.store_for(path);
        let schema = store.doc().schema().clone();
        let Some(value) = store.effective(path).cloned() else {
            return Err(format!("配置键 `{path}` 不在 schema 里"));
        };
        let sensitive = schema.sensitivity(path) == Some(CoreSensitivity::High);
        Ok(mask(value, sensitive))
    }

    fn set(&self, path: &str, value: &Value) -> PortResult<SettingChange> {
        let file = self.path_for(path);
        let mut store = self.store_for(path);
        let schema = store.doc().schema().clone();
        let sensitive = schema.sensitivity(path) == Some(CoreSensitivity::High);
        let old = store
            .effective(path)
            .cloned()
            .map(|old| mask(old, sensitive));
        store
            .set(path, value.clone())
            .map_err(|error| error.to_string())?;
        match store.save() {
            Ok(SaveOutcome::Saved(_)) | Ok(SaveOutcome::Skipped(SkipReason::NotDirty)) => {}
            // 只读/不可信：**不能**报成功——外部客户端会以为改完了。
            Ok(SaveOutcome::Skipped(reason)) => {
                return Err(format!(
                    "{} 当前不可写（{}）；请让用户检查文件权限或内容",
                    file.display(),
                    reason.as_str()
                ))
            }
            Err(error) => return Err(format!("写 {} 失败：{error}", file.display())),
        }
        Ok(SettingChange {
            path: path.to_string(),
            old,
            new: mask(value.clone(), sensitive),
        })
    }

    fn writable_keys(&self) -> Vec<SettingKey> {
        let store = self.store();
        let schema = store.doc().schema().clone();
        schema
            .specs()
            .iter()
            .filter(|spec| spec.ai.writable && !spec.is_deprecated())
            .map(|spec| SettingKey {
                path: spec.key.to_string(),
                sensitivity: sensitivity_of(spec.ai.sensitivity),
                value_type: kind_label(&spec.kind).to_string(),
                description: spec.doc.to_string(),
            })
            .collect()
    }

    fn schema(&self) -> Value {
        // core 的 `to_json_schema()` 只遍历 `ai.writable && !deprecated`，
        // 凭据键（`locked`）天然不在其中——这正是 `get_config_schema` 要的东西。
        self.store().doc().schema().to_json_schema()
    }
}

#[cfg(test)]
mod tests;
