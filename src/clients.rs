use crate::{
    platform::{Desktop, Source, WindowSwitcher},
    storage::*,
};
use std::collections::{HashMap, HashSet};
#[derive(Clone, Debug, serde::Serialize)]
pub struct Client {
    pub source: Source,
    pub id: String,
    pub name: String,
    pub temporary: bool,
    pub conflict: bool,
}
pub fn role(title: &str) -> Option<&str> {
    let v = title
        .strip_prefix("EVE ")?
        .trim_start()
        .strip_prefix(['-', '—', '–'])?
        .trim();
    (!v.is_empty()).then_some(v)
}
pub fn refresh(
    config: &mut Config,
    sources: Vec<Source>,
    manual: &mut HashMap<String, (String, String)>,
) -> Vec<Client> {
    manual.retain(|id, (title, _)| sources.iter().any(|s| &s.id == id && &s.title == title));
    let roster = &mut config.roster;
    let mut list = vec![];
    for (index, source) in sources.into_iter().enumerate() {
        let name = manual
            .get(&source.id)
            .map(|(_, v)| v.as_str())
            .or_else(|| role(&source.title));
        let temp = name.is_none();
        let name = name
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Client {:02}", index + 1));
        let id = if temp {
            format!("guest-slot-{}", index + 1)
        } else if let Some(c) = roster
            .characters
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&name))
        {
            c.id.clone()
        } else {
            let mut i = roster.characters.len() + 1;
            while roster
                .characters
                .iter()
                .any(|c| c.id == format!("pilot-{i}"))
            {
                i += 1
            }
            let id = format!("pilot-{i}");
            roster.characters.push(Character {
                id: id.clone(),
                name: name.clone(),
                ..Default::default()
            });

            id
        };
        list.push(Client {
            source,
            id,
            name,
            temporary: temp,
            conflict: false,
        });
    }
    let mut seen = HashSet::new();
    let mut dup = HashSet::new();
    for c in &list {
        if !seen.insert(c.id.clone()) {
            dup.insert(c.id.clone());
        }
    }
    for c in &mut list {
        c.conflict = dup.contains(&c.id);
    }
    list
}
pub fn account_target(list: &[Client], account: &Account) -> Result<String, String> {
    let mut found = list
        .iter()
        .filter(|c| !c.temporary && account.members.contains(&c.id));
    let c = found
        .next()
        .ok_or_else(|| format!("{} · 没有在线角色", account.name))?;
    if c.conflict || found.next().is_some() {
        return Err(format!("{} · 多个窗口匹配，请检查账号分组", account.name));
    }
    Ok(c.id.clone())
}
pub fn members(list: &[Client], group: &Group) -> Vec<Client> {
    group
        .members
        .iter()
        .filter_map(|id| {
            list.iter()
                .find(|c| !c.conflict && !c.temporary && &c.id == id)
                .cloned()
        })
        .collect()
}
pub fn activate(list: &[Client], id: &str, active: &str) -> Result<(), String> {
    let source = &target(list, id, active)?.source;
    #[cfg(target_os = "macos")]
    let start = std::time::Instant::now();
    let result = Desktop::activate(source);
    #[cfg(target_os = "macos")]
    crate::platform::interaction::record(format_args!(
        "switch source={} confirmed={} elapsed_ms={}",
        source.handle,
        result.is_ok(),
        start.elapsed().as_millis()
    ));
    result
}
pub(crate) fn target<'a>(list: &'a [Client], id: &str, active: &str) -> Result<&'a Client, String> {
    let eligible: Vec<_> = list.iter().filter(|c| !c.conflict).collect();
    if eligible.is_empty() {
        return Err("没有可切换的客户端".into());
    }
    let n = eligible.len();
    let pos = eligible.iter().position(|c| c.id == active);
    let c = match id {
        "next_client" => eligible[pos.map_or(0, |i| (i + 1) % n)],
        "previous_client" => eligible[pos.map_or(n - 1, |i| (i + n - 1) % n)],
        _ => eligible
            .iter()
            .find(|c| c.id == id)
            .copied()
            .ok_or("角色离线或绑定冲突")?,
    };
    Ok(c)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle_orders_and_conflicts() {
        let mut config = Config::default();
        let mut manual = HashMap::new();
        let src = |i: isize| Source {
            id: i.to_string(),
            title: format!("EVE - Pilot {i}"),
            handle: i,
            width: 1920,
            height: 1080,
            minimized: false,
        };
        refresh(&mut config, (1..=5).map(src).collect(), &mut manual);
        assert!(config.rotation.groups.is_empty());
        let mut list = refresh(&mut config, vec![src(2), src(4), src(5)], &mut manual);
        list[1].conflict = true;
        assert!(members(&list, &Group::default()).is_empty());
        let group = Group {
            members: vec![
                "pilot-5".into(),
                "pilot-1".into(),
                "pilot-4".into(),
                "pilot-2".into(),
            ],
            ..Default::default()
        };
        let other = Group {
            members: vec!["pilot-2".into()],
            ..Default::default()
        };
        assert_eq!(members(&list, &other).len(), 1);
        let mut account = Account {
            members: vec!["pilot-1".into()],
            ..Default::default()
        };
        assert!(account_target(&list, &account).is_err());
        account.members.push("pilot-2".into());
        assert_eq!(account_target(&list, &account).unwrap(), "pilot-2");
        account.members.push("pilot-5".into());
        assert!(account_target(&list, &account).is_err());
        let list = members(&list, &group);
        assert!(target(&list, "pilot-4", "").is_err());
        assert!(target(&list, "pilot-1", "").is_err());
        let mut active = "";
        for i in 0..100 {
            let c = target(
                &list,
                if i % 3 == 0 {
                    "next_client"
                } else if i % 3 == 1 {
                    "previous_client"
                } else if i % 2 == 0 {
                    "pilot-5"
                } else {
                    "pilot-2"
                },
                active,
            )
            .unwrap();
            assert_eq!(c.source.handle, if i % 2 == 0 { 5 } else { 2 });
            active = &c.id;
        }
    }
    #[test]
    fn rename() {
        let mut c = Config::default();
        let mut m = HashMap::new();
        let src = |id: &str, t: &str| Source {
            id: id.into(),
            title: t.into(),
            handle: 1,
            width: 1,
            height: 1,
            minimized: false,
        };
        assert!(refresh(&mut c, vec![src("1", "EVE")], &mut m)[0].temporary);
        let a = refresh(&mut c, vec![src("1", "EVE — A-B")], &mut m)[0]
            .id
            .clone();
        assert_eq!(
            refresh(&mut c, vec![src("2", "EVE - A-B")], &mut m)[0].id,
            a
        );
        assert!(
            refresh(
                &mut c,
                vec![src("1", "EVE - A-B"), src("2", "EVE - A-B")],
                &mut m
            )
            .iter()
            .all(|c| c.conflict)
        );
    }
}
