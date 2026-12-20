use super::{Result, Value, items, json, roster};
use regex::Regex;
use std::sync::LazyLock;

fn boundary(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(|c| !c.is_alphanumeric()),
        Some(c) => c.is_whitespace() || ",;:!?)".contains(c),
    }
}
pub(super) fn resolve(
    p: &Value,
    prompt: &str,
    selected: Option<&Value>,
    models: &Value,
    limit: usize,
) -> Result<(Vec<Value>, Vec<Value>)> {
    let bots = items(&p["bots"]);
    let groups = items(&p["departments"]);
    let mut roster: Vec<_> = bots.iter().chain(groups).collect();
    roster.sort_by_key(|b| std::cmp::Reverse(b["name"].as_str().unwrap_or_default().len()));
    let selected = match selected {
        None => &[][..],
        Some(v) => v.as_array().ok_or("Invalid agent mentions.")?.as_slice(),
    };
    for pick in selected {
        if !roster
            .iter()
            .any(|b| b["id"] == pick["id"] && b["name"] == pick["name"])
        {
            return Err("A selected agent was removed or renamed. Select it again.".into());
        }
    }
    static QUOTES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^[ \t]*>.*$|^[ \t]*(?:```(?s:.*?)(?:```|\z)|~~~(?s:.*?)(?:~~~|\z))|`+[^`\n]*`+|"[^"\n]*"|“[^”\n]*”|‘[^’\n]*’|(?:^|[^a-zA-Z0-9_])'[^'\n]*'"#).unwrap()
    });
    let text = QUOTES.replace_all(prompt, " ");
    let mut found: Vec<&Value> = Vec::new();
    for (pos, _) in text.match_indices('@') {
        if text[..pos]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace() && c != '(' && c != ',')
        {
            continue;
        }
        let tail = &text[pos + 1..];
        let matched = roster.iter().copied().find(|b| {
            let name = b["name"].as_str().unwrap_or_default();
            let end = tail
                .char_indices()
                .nth(name.chars().count())
                .map_or(tail.len(), |(i, _)| i);
            tail[..end].to_lowercase() == name.to_lowercase() && boundary(&tail[end..])
        });
        if let Some(person) = matched {
            if !found.contains(&person) {
                found.push(person)
            }
        } else {
            let end = tail
                .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                .unwrap_or(tail.len());
            if end > 0 && boundary(&tail[end..]) {
                return Err(format!(
                    "@{} is not on this team. Choose another agent or remove the mention.",
                    &tail[..end]
                ));
            }
        }
    }
    for pick in selected {
        if !found.iter().any(|b| b["id"] == pick["id"]) {
            return Err(format!(
                "Check the selected mention for @{}.",
                pick["name"].as_str().unwrap_or_default()
            ));
        }
    }
    // Expand only explicitly checked picker groups, never bare @mentions.
    for pick in selected {
        let Some(ids) = pick.get("memberIds") else {
            continue;
        };
        let invalid = "Invalid Include everyone selection. Select the department again.";
        let ids = ids.as_array().ok_or(invalid)?;
        if !groups.iter().any(|g| g["id"] == pick["id"]) || ids.is_empty() {
            return Err(invalid.into());
        }
        let members: Vec<_> = bots
            .iter()
            .filter(|b| b["departmentId"] == pick["id"])
            .collect();
        if members.len() != ids.len() || !members.iter().all(|b| ids.contains(&b["id"])) {
            return Err(format!(
                "@{} membership changed. Select Include everyone again.",
                pick["name"].as_str().unwrap_or_default()
            ));
        }
        for member in members {
            if !found.contains(&member) {
                found.push(member);
            }
        }
    }
    let mut mentions = Vec::new();
    let mut departments = Vec::new();
    let available = |b: &Value| roster::compatible(&roster::pins(b, groups), models);
    for b in &found {
        let name = b["name"].as_str().unwrap_or_default();
        let entry = json!({"id":b["id"],"name":name});
        if bots.contains(b) {
            if !available(b) {
                return Err(format!(
                    "The model or effort for @{name} is unavailable. Edit its settings in Team."
                ));
            }
            mentions.push(entry)
        } else {
            let mut members = bots
                .iter()
                .filter(|m| m["departmentId"] == b["id"])
                .peekable();
            if members.peek().is_none() {
                return Err(format!(
                    "@{name} has no members. Add an agent or choose another department."
                ));
            }
            if !members.any(available) {
                return Err(format!(
                    "No member of @{name} has an available model and effort."
                ));
            }
            departments.push(entry)
        }
    }
    let minimum = mentions.len()
        + departments
            .iter()
            .filter(|g| !found.iter().any(|b| b["departmentId"] == g["id"]))
            .count();
    if minimum > limit {
        return Err(format!(
            "These mentions require at least {minimum} agents. Increase the agent limit or remove a mention."
        ));
    }
    Ok((mentions, departments))
}
