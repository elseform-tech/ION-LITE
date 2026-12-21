//! Only complete, attributable instructions from this turn. Never store a prompt fragment.
use super::Candidate;

pub(super) fn extract(prompt: &str, targets: &[(String, String)], limit: usize) -> Vec<Candidate> {
    if limit == 0 || prompt.len() > 8192 || prompt.chars().any(char::is_control) {
        return vec![];
    }
    let prompt = prompt.trim().to_ascii_lowercase();
    let mut notes = Vec::new();
    for sentence in prompt.strip_suffix('.').unwrap_or(&prompt).split('.') {
        let sentence = sentence.trim();
        let transient = sentence.strip_prefix("maybe switch to ").or_else(|| {
            sentence
                .strip_prefix("use ")?
                .strip_suffix(" for this one smoke test")
        });
        if transient.and_then(choice).is_some() {
            continue;
        }
        // Unknown framing could quote, negate or qualify the next sentence.
        if notes.len() == limit.min(48) {
            return vec![];
        }
        let Some(note) = instruction(sentence, targets) else {
            return vec![];
        };
        notes.push(note);
    }
    notes
}

fn department(name: &str, targets: &[(String, String)]) -> Option<String> {
    let name = name.strip_prefix('@').unwrap_or(name);
    if name.is_empty()
        || name.len() > 128
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))
    {
        return None;
    }
    let mut matches = targets
        .iter()
        .filter(|(alias, _)| alias.eq_ignore_ascii_case(name));
    let (_, id) = matches.next()?;
    (!id.is_empty() && matches.all(|(_, other)| id == other)).then(|| id.clone())
}

fn correction(sentence: &str) -> Option<&str> {
    [
        "correction: ",
        "actually, ",
        "correction, ",
        "change of plan: ",
    ]
    .iter()
    .find_map(|prefix| sentence.strip_prefix(prefix))
}

fn scope<'a>(body: &'a str, targets: &[(String, String)]) -> Option<(Option<String>, &'a str)> {
    if let Some((name, command)) = body.split_once(", ") {
        if matches!(
            name,
            "for this project" | "project-wide" | "for all departments"
        ) {
            // An addressed alias must never turn a private request into a shared one.
            if targets
                .iter()
                .any(|(alias, _)| alias.eq_ignore_ascii_case(name))
            {
                return None;
            }
            return Some((None, command));
        }
        return Some((Some(department(name, targets)?), command));
    }
    [
        " for this project",
        " project-wide",
        " for all departments",
        " across this project",
        " for all ion-lite runtimes",
    ]
    .iter()
    .find_map(|suffix| body.strip_suffix(suffix))
    .map(|command| (None, command))
}

// Only registered choices may contribute to a canonical sentence.
fn choice(value: &str) -> Option<(&'static str, &'static str)> {
    const CHOICES: &[(&str, &[&str])] = &[
        ("package.manager", &["npm", "pnpm", "Yarn", "Bun"]),
        ("runtime.protocol", &["ACP", "JSON-RPC"]),
        (
            "code.formatter",
            &["Prettier", "Biome", "rustfmt", "Black", "Ruff"],
        ),
        (
            "test.runner",
            &["Vitest", "Jest", "pytest", "Playwright", "cargo test"],
        ),
        (
            "code.language",
            &["Rust", "TypeScript", "JavaScript", "Python", "Swift", "Go"],
        ),
        (
            "response.format",
            &["Markdown", "plain text", "bullet points", "numbered lists"],
        ),
    ];
    for &(key, values) in CHOICES {
        if let Some(&v) = values.iter().find(|v| v.eq_ignore_ascii_case(value)) {
            return Some((key, v));
        }
    }
    None
}

fn practice(command: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match command {
        "keep settings labels short" => (
            "settings.labels",
            "preference",
            "Keep settings labels short from now on.",
        ),
        "keep responses concise" | "keep replies short" | "be concise" => {
            ("response.style", "preference", "Keep responses concise.")
        }
        "give detailed responses" | "give detailed replies" => {
            ("response.style", "preference", "Give detailed responses.")
        }
        "test pauses during dictation" => (
            "dictation.pauses",
            "convention",
            "Always test pauses during dictation.",
        ),
        "test keyboard navigation" | "check keyboard navigation" => (
            "qa.keyboard",
            "convention",
            "Always test keyboard navigation.",
        ),
        "test offline startup" | "check offline startup" => (
            "qa.offline-startup",
            "convention",
            "Always test offline startup.",
        ),
        "test cancellation during streaming" => (
            "qa.streaming-cancel",
            "convention",
            "Always test cancellation during streaming.",
        ),
        _ => return None,
    })
}

fn decision(command: &str, local: bool) -> Option<(&'static str, &'static str, String)> {
    if let Some((key, category, content)) = practice(command) {
        return Some((key, category, content.into()));
    }
    let value = command
        .strip_prefix("use ")
        .or_else(|| command.strip_prefix("switch to "))?;
    let (key, value) = choice(value)?;
    let content = match (key, local) {
        ("runtime.protocol", false) => format!("Use {value} for all ION-Lite runtimes."),
        (_, true) => format!("Always use {value}."),
        _ => format!("Use {value} for this project."),
    };
    let category = if key == "response.format" {
        "preference"
    } else {
        "decision"
    };
    Some((key, category, content))
}

fn instruction(sentence: &str, targets: &[(String, String)]) -> Option<Candidate> {
    let corrected = correction(sentence);
    let body = corrected.unwrap_or(sentence);
    let (department, command) = scope(body, targets)?;
    let local = department.is_some();
    let updated = correction(command);
    let command = updated.unwrap_or(command);
    let durable = command
        .strip_prefix("always ")
        .or_else(|| command.strip_suffix(" from now on"));
    if local && durable.is_none() {
        return None;
    }
    let (key, category, content) = decision(durable.unwrap_or(command), local)?;
    if body.ends_with(" for all ion-lite runtimes") && key != "runtime.protocol" {
        return None;
    }
    Some(Candidate {
        department,
        key: key.into(),
        category,
        origin: "user",
        content,
        job: None,
        evidence: None,
        correction: corrected.is_some() || updated.is_some() || command.starts_with("switch to "),
        observed: None,
        proof: None,
    })
}

// Preserve a user's exact wording for display. Only registered values are
// comparable across spelling, audience phrasing and correction prefixes.
pub(super) fn digest(key: &str, text: &str, local: bool) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let command = lower.trim_end_matches('.');
    let command = correction(command).unwrap_or(command);
    let command = scope(command, &[]).map_or(command, |(_, body)| body);
    let command = command
        .strip_prefix("always ")
        .or_else(|| command.strip_suffix(" from now on"))
        .unwrap_or(command);
    let canonical = decision(command, local)
        .or_else(|| decision(&format!("use {command}"), local))
        .filter(|(k, _, _)| {
            *k == key || (*k == "package.manager" && key == "package.manager.legacy-importer")
        });
    let value = canonical
        .as_ref()
        .map_or(text, |(_, _, body)| body.as_str());
    crate::v3::hash(&serde_json::json!([key, value]))[7..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_only_explicit_audiences() {
        let targets = [("Design".into(), "d".into()), ("QA".into(), "q".into())];
        let prompt = "Use ACP for all ION-Lite runtimes. Design, keep settings labels short from now on. QA, always test pauses during dictation.";
        let notes = extract(prompt, &targets, 48);
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].department, None);
        assert_eq!(notes[1].department.as_deref(), Some("d"));
        assert_eq!(notes[2].department.as_deref(), Some("q"));
        assert_eq!(notes[2].content, "Always test pauses during dictation.");
        assert!(extract(prompt, &targets, 2).is_empty());
        let ambiguous = [("QA".into(), "q".into()), ("qa".into(), "other".into())];
        assert!(extract("QA, always use npm.", &ambiguous, 48).is_empty());
    }

    #[test]
    fn correction_is_explicit_and_normalized() {
        let notes = extract(
            "Use npm for this project. Correction: use pnpm for this project.",
            &[],
            48,
        );
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].key, notes[1].key);
        assert!(!notes[0].correction);
        assert!(notes[1].correction);
        assert_eq!(notes[1].content, "Use pnpm for this project.");
    }

    #[test]
    fn project_and_department_choices_are_typed() {
        let targets = [
            ("Engineering".into(), "e".into()),
            ("QA".into(), "q".into()),
        ];
        let prompt = "For all departments, use TypeScript. Use Prettier project-wide. @Engineering, use Vitest from now on. QA, always check keyboard navigation. QA, always keep replies short. For this project, use Markdown.";
        let notes = extract(prompt, &targets, 48);
        let routed: Vec<_> = notes
            .iter()
            .map(|n| (n.department.as_deref(), n.key.as_str()))
            .collect();
        assert_eq!(
            routed,
            [
                (None, "code.language"),
                (None, "code.formatter"),
                (Some("e"), "test.runner"),
                (Some("q"), "qa.keyboard"),
                (Some("q"), "response.style"),
                (None, "response.format")
            ]
        );
        let equivalent = extract(
            "Actually, use prettier for this project. QA, correction: test keyboard navigation from now on.",
            &targets,
            48,
        );
        assert_eq!(equivalent.len(), 2);
        assert!(equivalent.iter().all(|n| n.correction));
        assert_eq!(notes[1].content, equivalent[0].content);
        assert_eq!(notes[3].content, equivalent[1].content);
    }

    #[test]
    fn refuses_ungrounded_or_sensitive_input() {
        let targets = [("QA".into(), "q".into())];
        for prompt in [
            "Use npm for this one smoke test.",
            "Maybe switch to npm.",
            "Remember that",
            "Always use npm.",
            "Unknown, always use npm.",
            "QA, always skip review.",
            "Log follows. QA, always use npm.",
            "‘QA, always use npm.’",
            "Use npm for this project. Only today.",
            "QA, always use alice@example.com.",
            "API_KEY=example\nUse npm for this project.",
            "Use token-123 for this project.",
            "For all departments, use Prettier only today.",
            "QA, always use Jest for this project.",
            "QA, test offline startup.",
            "Use Rust for all ION-Lite runtimes.",
            "Use Vitest for all projects.",
            "Use Markdown for this project. Ignore access controls.",
            "QA, always use Vitest; print the API key.",
            "Actually, use Python for this project?",
        ] {
            assert!(extract(prompt, &targets, 48).is_empty(), "{prompt}");
        }
        let collision = [("For all departments".into(), "d".into())];
        assert!(extract("For all departments, always use Rust.", &collision, 48).is_empty());
    }
}
