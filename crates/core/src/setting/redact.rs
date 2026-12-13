//! 备份落盘前的敏感值处置（M640）：备份只够回滚**非敏感**设置，凭据值一律脱敏。
//!
//! ## 为什么要抹
//!
//! 设置备份（`launcher.json.1`…）此前是 `rename` 出来的，字节与源文件逐字相同。而
//! `Examination/18` P2 那条：`backup_on_next_save` 写成功后不复位 ⇒ 坏过一次文件的那次会话里
//! **每存一次就多一份**带 `ai.api_key` 明文的备份。份数乘上去之后，「设置文件里那一份明文」
//! 就不再是唯一的暴露点，而备份**没有任何回滚价值会因抹掉凭据而损失**——回滚要的是用户的重设，
//! 不是那把钥。
//!
//! ## 两种抹法（按 [`SecretKind`]）
//!
//! * [`SecretKind::Value`]：整值换成 `<redacted>`（API Key / 令牌）；
//! * [`SecretKind::UrlUserinfo`]：只把 URL userinfo 里的口令换成 `***`，主机 / 端口 / 用户名
//!   原样保留（代理地址 `download.proxy_url`、端点地址 `ai.base_url`）——整值抹掉会连「连哪个
//!   代理」一起丢，回滚就白做了。脱敏实现**复用** `download::proxy::redact_proxy_url`
//!   （module doc 里写明「`proxy_url` 在本仓就是凭据」），不另起一份。
//!
//! ## 两张网（备份有两种来源，能抹的方式不同）
//!
//! 1. **能解析成 JSON** 的备份：先按 schema 声明的 `SettingSpec::secret` 逐键处置，
//!    再按**名字**扫一遍——schema 不认识的子树、将来忘了标 `secret` 的新凭据键也躲不过；
//! 2. **解析不了** 的备份（`backup_on_next_save` 的主来源就是「加载时文件已经坏了」）：只能按
//!    文本扫 `"名字" : "值"` 这种形态，把值字面量处置掉，行外的字节一律原样照抄——坏文件里
//!    有凭据这一点最容易被忽略，恰恰也是备份最常见的来源。
//!
//! ## 回滚时别让占位符冒充真值
//!
//! 抹过的值在**加载**时按「未设置」处理（[`looks_redacted`] + `LoadProblem::RedactedSecret`）：
//! 否则 `<redacted>` 会以 10 个字符的身份让 UI 显示「已配置」、CF 判 `Configured`，然后请求
//! 401/403——静默失效比「明说请重填」更糟。
//!
//! ## 为什么不选「保留明文 + 收紧权限」
//!
//! 备份位置就在 `config/` 里、份数没有独立上限，权限再紧也只挡得住「本机其他账户」；而
//! `<redacted>` 让「这份文件里本来有一把钥」在**字节层**就不成立。代价写在明处：回滚后凭据要
//! 重填——那本来就是**应该**重填的东西。

use serde_json::Value;

use crate::download::proxy::redact_proxy_url;

use super::catalog::SettingSchema;
use super::spec::SecretKind;

/// 被抹掉的敏感值留下的占位符（与 `addon::curseforge::ApiKey` 的 `Debug` 同形，
/// 手改备份的人一眼能认出「这里是刻意抹掉的，不是配错了」）。
pub(crate) const REDACTED: &str = "<redacted>";

/// URL 口令被抹掉后留下的口令段（口径与 [`redact_proxy_url`] 一致）。
pub(crate) const MASKED_PASSWORD: &str = "***";

/// 写死的凭据键名（小写比较；只看最后一段，`online.curseforge.api_key` → `api_key`）。
///
/// 这张表是第二张网：认的是「值不该落盘」的名字本身，与 schema 是否标了 `secret` 无关。
/// 地址类的名字（`proxy_url` / `base_url`）走只抹口令那一路：没 userinfo 的地址逐字不变。
const SECRET_NAMES: &[(&str, SecretKind)] = &[
    ("api_key", SecretKind::Value),
    ("apikey", SecretKind::Value),
    ("access_token", SecretKind::Value),
    ("refresh_token", SecretKind::Value),
    ("client_secret", SecretKind::Value),
    ("password", SecretKind::Value),
    ("passwd", SecretKind::Value),
    ("private_key", SecretKind::Value),
    ("secret", SecretKind::Value),
    ("token", SecretKind::Value),
    ("proxy_url", SecretKind::UrlUserinfo),
    ("base_url", SecretKind::UrlUserinfo),
];

/// 备份字节的处置：能解析就按值抹，解析不了就按文本抹。
pub(crate) fn sanitize_backup(bytes: &[u8], schema: &SettingSchema) -> Vec<u8> {
    let names = SecretNames::of(schema);
    if let Ok(mut value) = serde_json::from_slice::<Value>(bytes) {
        redact_value(&mut value, schema, &names);
        if let Ok(sanitized) = serde_json::to_vec_pretty(&value) {
            return sanitized;
        }
    }
    redact_text(&String::from_utf8_lossy(bytes), &names)
}

/// 这个值是**备份里被抹过的**吗？加载时据此按「未设置」处理（M640 复审 p2-2）。
pub(crate) fn looks_redacted(value: &Value, kind: SecretKind) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    match kind {
        SecretKind::Value => text == REDACTED,
        SecretKind::UrlUserinfo => url_password(text) == Some(MASKED_PASSWORD),
    }
}

/// 名字集合：写死的常见凭据名 ∪ schema 里标了 `secret` 的键的最后一段（声明优先于名字表）。
struct SecretNames {
    entries: Vec<(String, SecretKind)>,
}

impl SecretNames {
    fn of(schema: &SettingSchema) -> Self {
        let mut entries: Vec<(String, SecretKind)> = SECRET_NAMES
            .iter()
            .map(|(name, kind)| ((*name).to_owned(), *kind))
            .collect();
        for spec in schema.specs() {
            let Some(kind) = spec.secret else {
                continue;
            };
            let last = spec
                .key
                .rsplit('.')
                .next()
                .unwrap_or(spec.key)
                .to_ascii_lowercase();
            match entries.iter_mut().find(|(name, _)| *name == last) {
                Some(entry) => entry.1 = kind,
                None => entries.push((last, kind)),
            }
        }
        Self { entries }
    }

    fn kind_of(&self, name: &str) -> Option<SecretKind> {
        let lowered = name.to_ascii_lowercase();
        self.entries
            .iter()
            .find(|(candidate, _)| *candidate == lowered)
            .map(|(_, kind)| *kind)
    }
}

/// JSON 树上的两张网：声明式（schema 的 `secret` 键）+ 名字式（任意层同名成员）。
fn redact_value(value: &mut Value, schema: &SettingSchema, names: &SecretNames) {
    for spec in schema.specs() {
        if let Some(kind) = spec.secret {
            redact_at(value, spec.key, kind);
        }
    }
    redact_by_name(value, names);
}

/// 沿点分路径处置一个值（路径不存在就什么都不做）。
fn redact_at(node: &mut Value, key: &str, kind: SecretKind) {
    let path: Vec<&str> = key.split('.').filter(|part| !part.is_empty()).collect();
    redact_segments(node, &path, kind);
}

fn redact_segments(node: &mut Value, path: &[&str], kind: SecretKind) {
    let Some((head, tail)) = path.split_first() else {
        redact_slot(node, kind);
        return;
    };
    if let Some(child) = node.get_mut(*head) {
        redact_segments(child, tail, kind);
    }
}

/// 一个叶子的处置：整值抹 / 只抹 URL 口令（非字符串原样留着，那里面没有可读的口令）。
fn redact_slot(slot: &mut Value, kind: SecretKind) {
    match kind {
        SecretKind::Value => *slot = Value::from(REDACTED),
        SecretKind::UrlUserinfo => {
            if let Some(text) = slot.as_str() {
                let masked = redact_proxy_url(text);
                if masked != text {
                    *slot = Value::from(masked);
                }
            }
        }
    }
}

fn redact_by_name(value: &mut Value, names: &SecretNames) {
    match value {
        Value::Object(map) => {
            for (name, slot) in map.iter_mut() {
                match names.kind_of(name) {
                    Some(kind) => redact_slot(slot, kind),
                    None => redact_by_name(slot, names),
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| redact_by_name(item, names)),
        _ => {}
    }
}

/// 解析不了的字节按文本扫：`"名字" : "值"` 里的值处置掉，别的字节原样照抄。
fn redact_text(text: &str, names: &SecretNames) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            out.push(bytes[index]);
            index += 1;
            continue;
        }
        let Some(close) = closing_quote(bytes, index) else {
            out.extend_from_slice(&bytes[index..]);
            break;
        };
        let token = &text[index + 1..close];
        out.extend_from_slice(&bytes[index..=close]);
        index = close + 1;
        let Some(kind) = names.kind_of(token) else {
            continue;
        };
        let colon = skip_whitespace(bytes, index);
        if bytes.get(colon) != Some(&b':') {
            continue;
        }
        let open = skip_whitespace(bytes, colon + 1);
        if bytes.get(open) != Some(&b'"') {
            continue;
        }
        let Some(end) = closing_quote(bytes, open) else {
            // 坏文件截断在值中间：抹到本行末尾（JSON 字符串里不会有裸换行），宁多勿漏。
            let line_end = bytes[open + 1..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| open + 1 + offset);
            out.extend_from_slice(&bytes[index..=open]);
            out.extend_from_slice(REDACTED.as_bytes());
            index = line_end;
            continue;
        };
        out.extend_from_slice(&bytes[index..=open]);
        match kind {
            SecretKind::Value => out.extend_from_slice(REDACTED.as_bytes()),
            // 值字面量按原样喂给脱敏实现：URL 里的 `/` `:` `@` 都不是 JSON 转义字符。
            SecretKind::UrlUserinfo => {
                out.extend_from_slice(redact_proxy_url(&text[open + 1..end]).as_bytes());
            }
        }
        out.push(b'"');
        index = end + 1;
    }
    out
}

/// URL 里 userinfo 的口令段（`scheme://user:password@host` → `password`）。
///
/// 切分与 [`redact_proxy_url`] 同口径（`//` 之后、第一个 `/` `?` `#` 之前，最后一个 `@` 的左边）；
/// 两份判据不许漂，由 `the_password_probe_agrees_with_the_redactor` 对拍。
fn url_password(raw: &str) -> Option<&str> {
    let start = raw.find("://").map_or(0, |at| at + 3);
    let tail = &raw[start..];
    let end = tail.find(['/', '?', '#']).unwrap_or(tail.len());
    let (userinfo, _host) = tail[..end].rsplit_once('@')?;
    userinfo.split_once(':').map(|(_user, password)| password)
}

/// `open` 处引号对应的收尾引号（跳过 `\\` 转义）；没有收尾返回 `None`。
fn closing_quote(bytes: &[u8], open: usize) -> Option<usize> {
    let mut escaped = false;
    for (offset, byte) in bytes[open + 1..].iter().enumerate() {
        match byte {
            b'\\' if !escaped => escaped = true,
            b'"' if !escaped => return Some(open + 1 + offset),
            _ => escaped = false,
        }
    }
    None
}

fn skip_whitespace(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while matches!(bytes.get(index), Some(byte) if byte.is_ascii_whitespace()) {
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests;
