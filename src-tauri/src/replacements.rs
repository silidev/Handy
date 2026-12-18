use crate::settings::{get_settings, write_settings, ReplacementRule};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter};

pub const REPLACEMENTS_UPDATED_EVENT: &str = "replacements-updated";
const TSV_HEADER: &str = "# from\tto\tword|any\tcase|nocase\n";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Type)]
pub struct ImportReplacementsResult {
    pub total: usize,
    pub added: usize,
    pub skipped: usize,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn has_word_boundaries(text: &str, start: usize, end: usize) -> bool {
    let left_ok = text[..start]
        .chars()
        .next_back()
        .map_or(true, |c| !is_word_char(c));
    let right_ok = text[end..]
        .chars()
        .next()
        .map_or(true, |c| !is_word_char(c));
    left_ok && right_ok
}

/// Applies replacement rules in a single pass over `text`.
///
/// Overlapping matches are resolved by earliest start, then longest match,
/// then case-sensitive preference, then list order. Already-replaced spans are
/// never matched again.
pub fn apply_replacements(text: &str, rules: &[ReplacementRule]) -> String {
    if text.is_empty() || rules.is_empty() {
        return text.to_string();
    }

    let mut candidates: Vec<(usize, usize, usize, bool)> = Vec::new();
    for (idx, rule) in rules.iter().enumerate() {
        if rule.from.is_empty() {
            continue;
        }
        let Ok(re) = RegexBuilder::new(&regex::escape(&rule.from))
            .case_insensitive(!rule.case_sensitive)
            .build()
        else {
            continue;
        };
        for m in re.find_iter(text) {
            if !rule.whole_word || has_word_boundaries(text, m.start(), m.end()) {
                candidates.push((m.start(), m.end(), idx, rule.case_sensitive));
            }
        }
    }

    if candidates.is_empty() {
        return text.to_string();
    }

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| (b.1 - b.0).cmp(&(a.1 - a.0)))
            .then_with(|| (!a.3).cmp(&(!b.3)))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end, idx, _) in candidates {
        if start < cursor {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.push_str(&rules[idx].to);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Parses replacement rules from the Dictate TSV format:
/// `from<TAB>to[<TAB>word|any[<TAB>case|nocase]]`.
pub fn parse_tsv(content: &str) -> Vec<ReplacementRule> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut rules = Vec::new();

    for raw_line in content.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 || parts[0].is_empty() {
            continue;
        }
        let whole_word = !matches!(
            parts.get(2).map(|s| s.trim().to_ascii_lowercase()).as_deref(),
            Some("any")
        );
        let case_sensitive = matches!(
            parts.get(3).map(|s| s.trim().to_ascii_lowercase()).as_deref(),
            Some("case")
        );
        rules.push(ReplacementRule {
            from: parts[0].to_string(),
            to: parts[1].to_string(),
            whole_word,
            case_sensitive,
        });
    }

    rules
}

fn sanitize_tsv_field(value: &str) -> String {
    value.replace(['\t', '\r', '\n'], " ")
}

/// Formats replacement rules into the Dictate TSV format.
pub fn format_tsv(rules: &[ReplacementRule]) -> String {
    let mut out = String::from(TSV_HEADER);
    for rule in rules {
        if rule.from.is_empty() {
            continue;
        }
        let scope = if rule.whole_word { "word" } else { "any" };
        let casing = if rule.case_sensitive { "case" } else { "nocase" };
        out.push_str(&sanitize_tsv_field(&rule.from));
        out.push('\t');
        out.push_str(&sanitize_tsv_field(&rule.to));
        out.push('\t');
        out.push_str(scope);
        out.push('\t');
        out.push_str(casing);
        out.push('\n');
    }
    out
}

fn is_duplicate(a: &ReplacementRule, b: &ReplacementRule) -> bool {
    if !a.case_sensitive && !b.case_sensitive {
        a.from.to_lowercase() == b.from.to_lowercase()
    } else {
        a.from == b.from && a.case_sensitive == b.case_sensitive
    }
}

/// Merges `incoming` rules into `existing`, keeping existing entries on
/// conflict. Returns `(merged, added, skipped)`.
pub fn merge_replacements(
    existing: &[ReplacementRule],
    incoming: &[ReplacementRule],
) -> (Vec<ReplacementRule>, usize, usize) {
    let mut merged = existing.to_vec();
    let mut added = 0;
    let mut skipped = 0;

    for rule in incoming {
        if rule.from.is_empty() {
            continue;
        }
        if merged.iter().any(|e| is_duplicate(e, rule)) {
            skipped += 1;
        } else {
            merged.push(rule.clone());
            added += 1;
        }
    }

    (merged, added, skipped)
}

pub fn import_from_file(
    app: &AppHandle,
    path: &Path,
    replace_all: bool,
) -> Result<ImportReplacementsResult, String> {
    let content =
        fs::read_to_string(path).map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let incoming = parse_tsv(&content);
    let mut settings = get_settings(app);

    let result = if replace_all {
        let count = incoming.len();
        settings.replacements = incoming;
        ImportReplacementsResult {
            total: count,
            added: count,
            skipped: 0,
        }
    } else {
        let (merged, added, skipped) = merge_replacements(&settings.replacements, &incoming);
        settings.replacements = merged;
        ImportReplacementsResult {
            total: incoming.len(),
            added,
            skipped,
        }
    };

    write_settings(app, settings);
    let _ = app.emit(REPLACEMENTS_UPDATED_EVENT, ());
    Ok(result)
}

pub fn export_to_file(app: &AppHandle, path: &Path) -> Result<usize, String> {
    let settings = get_settings(app);
    let count = settings
        .replacements
        .iter()
        .filter(|r| !r.from.is_empty())
        .count();
    let content = format_tsv(&settings.replacements);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("Failed to write '{}': {}", path.display(), e))?;
    Ok(count)
}

#[cfg(test)]
#[path = "replacements_tests.rs"]
mod tests;
