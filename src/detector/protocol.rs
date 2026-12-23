use crate::storage::Binding;
use serde_json::{Value as V, json};
use std::collections::HashSet;
pub fn array<'a>(v: &'a V, key: &str) -> Result<&'a Vec<V>, String> {
    v[key].as_array().ok_or_else(|| format!("缺少数组 {key}"))
}
fn quality(m: &V) -> bool {
    matches!(
        m["severity"].as_str(),
        Some("normal" | "warning" | "critical" | "info" | "unknown")
    ) && matches!(m["confidence"].as_f64(),Some(x) if (0.0..=1.).contains(&x))
}
fn unique_items(v: &V, check: impl Fn(&V) -> bool) -> bool {
    let mut ids = HashSet::new();
    v.as_array().is_some_and(|a| {
        !a.is_empty()
            && a.iter().all(|x| {
                x["id"]
                    .as_str()
                    .is_some_and(|id| !id.trim().is_empty() && ids.insert(id))
                    && x["label"].is_string()
                    && check(x)
            })
    })
}
fn v2_field(t: &V, kind: &str) -> bool {
    match kind {
        "counter" => ["min", "max"]
            .iter()
            .all(|k| t[*k].is_null() || safe_integer(&t[*k])),
        "eta" | "progress" | "text" | "boolean" | "number" => true,
        "status" => unique_items(&t["states"], |x| {
            x["icon"].is_null() || x["icon"].is_string()
        }),
        "segments" => {
            matches!(t["mode"].as_str(), Some("individual" | "count"))
                && matches!(t["max_segments"].as_u64(), Some(1..=32))
        }
        _ => false,
    }
}
fn safe_integer(v: &V) -> bool {
    v.as_u64().is_some_and(|x| x <= 9_007_199_254_740_991)
}
fn valid_v2(t: &V, v: &V) -> bool {
    match t["type"].as_str().unwrap_or_default() {
        "status" => t["states"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x["id"] == *v)),
        "counter" => {
            safe_integer(v)
                && v.as_u64() >= Some(t["min"].as_u64().unwrap_or(0))
                && v.as_u64() <= Some(t["max"].as_u64().unwrap_or(u64::MAX))
        }
        "eta" => safe_integer(v),
        "segments" => {
            let max = t["max_segments"].as_u64().unwrap_or(0);
            if t["mode"] == "count" {
                matches!((v["current"].as_u64(),v["total"].as_u64()),(Some(c),Some(n)) if n>0 && n<=max && c<=n)
            } else {
                v.as_array().is_some_and(|a| a.len() <= max as usize)
                    && unique_items(v, |x| {
                        quality(x)
                            && matches!(
                                x["state"].as_str(),
                                Some("active" | "inactive" | "unknown")
                            )
                    })
            }
        }
        _ => valid(t, v),
    }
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
        || !matches!(v["protocol_version"].as_u64(), Some(1 | 2))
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
                if v["protocol_version"] == 2 {
                    v2_field(t, kind)
                } else {
                    ["number", "progress", "status", "text", "boolean"].contains(&kind)
                }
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
        let ok = if desc["protocol_version"] == 2 {
            (m["severity"] == "unknown" && m["value"].is_null()) || valid_v2(t, &m["value"])
        } else {
            valid(t, &m["value"])
        };
        if !ok
            || !quality(m)
            || (desc["protocol_version"] == 2 && !m["detail"].is_null() && !m["detail"].is_string())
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
    parts: std::collections::HashMap<String, Metric>,
    pub hits: u32,
}
impl Metric {
    pub fn update(&mut self, m: &V, n: u32) {
        if m["severity"] == "unknown" || m["confidence"].as_f64().unwrap_or_default() < 0.5 {
            *self = Self::default();
            return;
        }
        if let Some(items) = m["value"].as_array() {
            let mut parts = std::collections::HashMap::new();
            let mut output = Vec::new();
            self.hits = 0;
            for item in items {
                let id = item["id"].as_str().unwrap_or_default();
                let mut part = self.parts.remove(id).unwrap_or_default();
                let mut sample = item.clone();
                sample["value"] = item["state"].clone();
                if sample["state"] == "unknown" {
                    sample["severity"] = json!("unknown");
                }
                part.update(&sample, n);
                self.hits = self.hits.max(part.hits);
                let mut confirmed = part.current.clone();
                if confirmed.is_null() {
                    confirmed = item.clone();
                    confirmed["state"] = json!("unknown");
                    confirmed["severity"] = json!("unknown");
                    confirmed["confidence"] = json!(0);
                }
                confirmed.as_object_mut().unwrap().remove("value");
                output.push(confirmed);
                parts.insert(id.to_owned(), part);
            }
            self.parts = parts;
            self.current = m.clone();
            self.current["value"] = V::Array(output);
            return;
        }
        let numeric = m["value"].is_number() || m["value"].is_object();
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
    fn v2_bounds_and_independent_slots() {
        for kind in ["counter", "eta"] {
            let t = json!({"type":kind});
            assert!(valid_v2(&t, &json!(0)));
            for invalid in [json!(-1), json!(0.5), json!(9_007_199_254_740_992_u64)] {
                assert!(!valid_v2(&t, &invalid));
            }
        }
        let mut t = json!({"type":"segments","mode":"count","max_segments":32});
        assert!(valid_v2(&t, &json!({"current":0,"total":32})));
        assert!(!valid_v2(&t, &json!({"current":3,"total":2})));
        assert!(!valid_v2(&t, &json!({"current":0,"total":33})));
        t["mode"] = json!("individual");
        let mut m = json!({"severity":"normal","confidence":1,"value":[
            {"id":"left","label":"左","state":"active","severity":"normal","confidence":1},
            {"id":"right","label":"右","state":"inactive","severity":"critical","confidence":1}
        ]});
        assert!(valid_v2(&t, &m["value"]));
        let mut state = Metric::default();
        state.update(&m, 2);
        m["value"][1]["confidence"] = json!(0.1);
        state.update(&m, 2);
        assert_eq!(state.current["value"][0]["state"], "active");
        assert_eq!(state.current["value"][1]["state"], "unknown");
        m["value"][0]["state"] = json!("inactive");
        state.update(&m, 2);
        assert_eq!(state.current["value"][0]["state"], "active");
        state.update(&m, 2);
        assert_eq!(state.current["value"][0]["state"], "inactive");
        m["value"][1]["id"] = json!("left");
        assert!(!valid_v2(&t, &m["value"]));
    }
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
