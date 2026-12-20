use crate::storage::Config;
use std::collections::HashMap;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
pub type Bindings = HashMap<Shortcut, String>;
fn parse(keys: &Config) -> Result<Bindings, String> {
    let mut map = Bindings::new();
    let mut sources = HashMap::new();
    let mut add = |id: String, v: &str, name: String| -> Result<(), String> {
        if v.trim().is_empty() {
            return Ok(());
        }
        let key = v
            .trim()
            .parse::<Shortcut>()
            .map_err(|_| format!("{name} · 快捷键格式无效 · {v}"))?;
        if let Some(old) = sources.insert(key, name.clone()) {
            return Err(format!("快捷键 {v} 重复 · {old} 与 {name}"));
        }
        map.insert(key, id);
        Ok(())
    };
    for (id, v) in &keys.hotkeys.global {
        let name = match id.as_str() {
            "toggle" => "显隐",
            "lock" => "锁定",
            "pause" => "暂停",
            _ => return Err(format!("未知操作 {id}")),
        };
        add(id.clone(), v, format!("全局 · {name}"))?;
    }
    for (id, v) in &keys.hotkeys.characters {
        let c = keys
            .roster
            .characters
            .iter()
            .find(|c| &c.id == id)
            .ok_or("角色不存在")?;
        add(id.clone(), v, format!("角色 · {}", c.name))?;
    }
    for a in &keys.hotkeys.accounts {
        add(
            format!("account:{}", a.id),
            &a.shortcut,
            format!("账号 · {}", a.name),
        )?;
    }
    for g in &keys.rotation.groups {
        add(
            format!("next:{}", g.id),
            &g.next,
            format!("{} · 下一位", g.name),
        )?;
        add(
            format!("previous:{}", g.id),
            &g.previous,
            format!("{} · 上一位", g.name),
        )?;
    }
    Ok(map)
}
pub fn change(app: &tauri::AppHandle, old: &Bindings, keys: &Config) -> Result<Bindings, String> {
    let next = parse(keys)?;
    let g = app.global_shortcut();
    let mut added: Vec<Shortcut> = vec![];
    for k in next.keys().filter(|k| !old.contains_key(k)) {
        if let Err(e) = g.register(*k) {
            for a in added {
                let _ = g.unregister(a);
            }
            return Err(format!("快捷键注册失败 · {} · {k} · {e}", next[k]));
        }
        added.push(*k);
    }
    for k in old.keys().filter(|k| !next.contains_key(k)) {
        let _ = g.unregister(*k);
    }
    Ok(next)
}
#[test]
fn duplicate() {
    let mut k = Config::default();
    k.hotkeys
        .global
        .insert("toggle".into(), "Ctrl+Alt+1".into());
    k.rotation.groups.push(crate::storage::Group {
        name: "Alpha".into(),
        id: "a".into(),
        next: "Ctrl+Alt+1".into(),
        ..Default::default()
    });
    let e = parse(&k).unwrap_err();
    assert!(e.contains("Alpha") && e.contains("显隐"));
    k.hotkeys.global.clear();
    k.rotation.groups.push(crate::storage::Group {
        name: "Beta".into(),
        id: "b".into(),
        next: "Ctrl+Alt+2".into(),
        ..Default::default()
    });
    let map = parse(&k).unwrap();
    assert_eq!(map[&"Ctrl+Alt+2".parse::<Shortcut>().unwrap()], "next:b");
    assert_eq!(map[&"Ctrl+Alt+1".parse::<Shortcut>().unwrap()], "next:a");
}

#[test]
fn shared_account_key() {
    let mut c = Config::default();
    c.hotkeys.accounts.push(crate::storage::Account {
        id: "alpha".into(),
        name: "Alpha".into(),
        shortcut: "Ctrl+Alt+1".into(),
        ..Default::default()
    });
    assert_eq!(
        parse(&c).unwrap()[&"Ctrl+Alt+1".parse::<Shortcut>().unwrap()],
        "account:alpha"
    );
    c.hotkeys.global.insert("lock".into(), "Ctrl+Alt+1".into());
    let err = parse(&c).unwrap_err();
    assert!(err.contains("Alpha") && err.contains("锁定"));
}
