use crate::storage::Binding;
use serde_json::{Value as V, json};
use std::collections::HashSet;
pub fn array<'a>(v: &'a V, key: &str) -> Result<&'a Vec<V>, String> {
    v[key].as_array().ok_or_else(|| format!("缺少数组 {key}"))
}
fn valid(t: &V, v: &V) -> bool {
    match t["type"].as_str().unwrap_or_default() {
        "enum" => {
            v.is_string()
                && t["options"]
                    .as_array()
                    .is_some_and(|a| a.iter().all(V::is_string) && a.contains(v))
        }
        "text" | "status" | "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "number" | "integer" | "progress" => v.as_f64().is_some_and(|n| {
            (t["type"] != "integer" || v.is_i64())
                && n >= t["min"].as_f64().unwrap_or(f64::MIN)
                && n <= t["max"].as_f64().unwrap_or(f64::MAX)
        }),
        _ => false,
    }
}
pub fn describe(v: &V) -> Result<(), String> {
    if v["type"] != "description"
        || v["protocol_version"] != 1
        || !v["name"].is_string()
        || !v["version"].is_string()
        || (!v["description"].is_null() && !v["description"].is_string())
        || array(v, "metrics")?.is_empty()
    {
        return Err("握手或协议版本错误".into());
    }
    for key in ["metrics", "parameters"] {
        let mut ids = HashSet::new();
        for t in array(v, key)? {
            let id = t["id"].as_str().unwrap_or_default();
            let kind = t["type"].as_str().unwrap_or_default();
            let allowed = if key == "parameters" {
                if t.get("scope").is_some()
                    && !matches!(
                        t["scope"].as_str(),
                        Some("shared" | "local" | "overridable")
                    )
                {
                    return Err(format!("无效的参数作用域 {id}"));
                }
                ["number", "integer", "string", "boolean", "enum"].contains(&kind)
                    && valid(t, &t["default"])
            } else {
                ["number", "progress", "status", "text", "boolean"].contains(&kind)
            };
            if !allowed
                || id.is_empty()
                || matches!(id, "__proto__" | "constructor" | "prototype")
                || matches!((t["min"].as_f64(),t["max"].as_f64()),(Some(a),Some(b)) if a>b)
                || !ids.insert(id)
                || !t["label"].is_string()
                || (!t["unit"].is_null() && !t["unit"].is_string())
                || ["min", "max"]
                    .iter()
                    .any(|k| !t[*k].is_null() && !t[*k].is_number())
                || kind == "progress"
                    && !matches!((t["min"].as_f64(),t["max"].as_f64()),(Some(a),Some(b)) if a<b)
            {
                return Err(format!("无效的 {key} 声明 {id}"));
            }
        }
    }
    Ok(())
}
// Normalize a plan against the current handshake before materializing bindings.
pub(super) fn apply_scopes(links: &mut crate::storage::Links, detector: &str, desc: &V) {
    let Some(fields) = desc["parameters"].as_array() else {
        return;
    };
    for p in links.plans.iter_mut().filter(|p| p.detector_id == detector) {
        p.params.retain(|k, _| fields.iter().any(|f| f["id"] == *k));
        for f in fields {
            let Some(id) = f["id"].as_str() else { continue };
            let local =
                f["scope"] == "local" || f["editor"] == "circles" || desc["calibration"] == id;
            if local {
                p.params.remove(id);
            } else if !p.params.contains_key(id) {
                p.params.insert(id.to_owned(), f["default"].clone());
            }
            if local || f["scope"] == "shared" {
                for b in links.bindings.iter_mut().filter(|b| b.plan_id == p.id) {
                    b.overrides.retain(|k| k.strip_prefix("p:") != Some(id));
                }
            }
        }
    }
}
pub fn params(desc: &V, b: &Binding) -> Result<V, String> {
    let mut out = json!({});
    for t in array(desc, "parameters")? {
        let id = t["id"].as_str().unwrap();
        let value = b.params.get(id).unwrap_or(&t["default"]);
        if !valid(t, value) {
            return Err(format!("参数无效 {id}"));
        }
        out[id] = value.clone();
    }
    if b.params.keys().any(|k| out.get(k).is_none()) {
        return Err("参数声明已变化，请重新配置".into());
    }
    Ok(out)
}
pub fn validate(desc: &V, v: &V) -> Result<(), String> {
    if v["type"] != "result" || v["status"] != "ok" {
        return Err(v["error"].as_str().unwrap_or("检测失败").into());
    }
    let metrics = array(v, "metrics")?;
    let defs = array(desc, "metrics")?;
    if metrics.len() != defs.len() {
        return Err("指标数量错误".into());
    }
    for t in defs {
        let m = metrics
            .iter()
            .find(|m| m["id"] == t["id"])
            .ok_or("指标缺失")?;
        if !valid(t, &m["value"])
            || !matches!(
                m["severity"].as_str(),
                Some("normal" | "warning" | "critical" | "info" | "unknown")
            )
            || !matches!(m["confidence"].as_f64(),Some(x) if (0.0..=1.).contains(&x))
        {
            return Err("指标值或置信度无效".into());
        }
    }
    Ok(())
}
#[derive(Default)]
pub struct Metric {
    pub current: V,
    candidate: V,
    pub hits: u32,
}
impl Metric {
    pub fn update(&mut self, m: &V, n: u32) {
        if m["severity"] == "unknown" || m["confidence"].as_f64().unwrap_or_default() < 0.5 {
            *self = Self::default();
            return;
        }
        let numeric = m["value"].is_number();
        let key = |x: &V| {
            if numeric {
                x["severity"].clone()
            } else {
                json!([x["severity"], x["value"]])
            }
        };
        let k = key(m);
        if self.candidate == k {
            self.hits += 1
        } else {
            self.candidate = k.clone();
            self.hits = 1
        }
        if self.hits >= n || key(&self.current) == k {
            self.current = m.clone();
            self.hits = 0
        } else if numeric {
            self.current = json!({"value":m["value"],"severity":self.current["severity"],"confidence":m["confidence"]})
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn debounce() {
        let mut state = Metric::default();
        for v in 1..=3 {
            state.update(&json!({"value":v,"confidence":1,"severity":"warning"}), 3);
            assert_eq!(state.current["value"], v);
        }
        assert_eq!(state.current["severity"], "warning");
        state.update(&json!({"value":4,"confidence":0.1,"severity":"normal"}), 3);
        assert!(state.current.is_null());
    }
}
