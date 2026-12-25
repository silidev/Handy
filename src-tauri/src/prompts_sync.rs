use crate::settings::{get_settings, write_settings, LLMPrompt};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter};

pub const PROMPTS_UPDATED_EVENT: &str = "prompts-updated";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ImportPromptsResult {
    pub total: usize,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
}

fn normalized_name(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn parse_prompts_json(content: &str) -> Result<Vec<LLMPrompt>, String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let parsed: Vec<LLMPrompt> = serde_json::from_str(content)
        .map_err(|e| format!("Failed to parse prompts JSON: {}", e))?;

    let mut out = Vec::with_capacity(parsed.len());
    for (idx, mut p) in parsed.into_iter().enumerate() {
        let name = p.name.trim().to_string();
        let prompt = p.prompt.trim().to_string();
        if name.is_empty() || prompt.is_empty() {
            continue;
        }
        p.name = name;
        p.prompt = prompt;
        if p.id.trim().is_empty() {
            p.id = format!("prompt_{}", idx + 1);
        }
        out.push(p);
    }
    Ok(out)
}

pub fn format_prompts_json(prompts: &[LLMPrompt]) -> Result<String, String> {
    serde_json::to_string_pretty(prompts)
        .map_err(|e| format!("Failed to serialize prompts JSON: {}", e))
}

/// Merges `incoming` prompts into `existing`, keeping existing entries on
/// conflict (matched by `id` or case-insensitive trimmed `name`).
/// Returns `(merged, added, updated, skipped)`.
pub fn merge_prompts(
    existing: &[LLMPrompt],
    incoming: &[LLMPrompt],
) -> (Vec<LLMPrompt>, usize, usize, usize) {
    let mut merged = existing.to_vec();
    let mut known_ids: HashSet<String> = existing.iter().map(|p| p.id.clone()).collect();
    let mut known_names: HashSet<String> =
        existing.iter().map(|p| normalized_name(&p.name)).collect();

    let mut added = 0;
    let mut skipped = 0;

    for prompt in incoming {
        let norm = normalized_name(&prompt.name);
        if prompt.name.trim().is_empty() || prompt.prompt.trim().is_empty() {
            continue;
        }
        if known_ids.contains(&prompt.id) || known_names.contains(&norm) {
            skipped += 1;
        } else {
            known_ids.insert(prompt.id.clone());
            known_names.insert(norm);
            merged.push(prompt.clone());
            added += 1;
        }
    }

    (merged, added, 0, skipped)
}

pub fn import_from_file(
    app: &AppHandle,
    path: &Path,
    replace_all: bool,
) -> Result<ImportPromptsResult, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let incoming = parse_prompts_json(&content)?;
    let mut settings = get_settings(app);

    let result = if replace_all {
        if incoming.is_empty() {
            return Err("Refusing to replace all prompts with an empty list".to_string());
        }
        let count = incoming.len();
        settings.post_process_prompts = incoming;
        if let Some(ref selected_id) = settings.post_process_selected_prompt_id {
            if !settings
                .post_process_prompts
                .iter()
                .any(|p| &p.id == selected_id)
            {
                settings.post_process_selected_prompt_id =
                    settings.post_process_prompts.first().map(|p| p.id.clone());
            }
        }
        ImportPromptsResult {
            total: count,
            added: count,
            updated: 0,
            skipped: 0,
        }
    } else {
        let total = incoming.len();
        let (merged, added, updated, skipped) =
            merge_prompts(&settings.post_process_prompts, &incoming);
        settings.post_process_prompts = merged;
        ImportPromptsResult {
            total,
            added,
            updated,
            skipped,
        }
    };

    write_settings(app, settings);
    let _ = app.emit(PROMPTS_UPDATED_EVENT, ());
    Ok(result)
}

pub fn export_to_file(app: &AppHandle, path: &Path) -> Result<usize, String> {
    let settings = get_settings(app);
    let count = settings.post_process_prompts.len();
    let content = format_prompts_json(&settings.post_process_prompts)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
        }
    }
    fs::write(path, content)
        .map_err(|e| format!("Failed to write '{}': {}", path.display(), e))?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prompts_with_bom_and_generates_missing_ids() {
        let raw = "\u{feff}[{\"id\":\"\",\"name\":\"  Clean  \",\"prompt\":\"Fix ${output}\"},{\"id\":\"x\",\"name\":\"\",\"prompt\":\"skip\"}]";
        let parsed = parse_prompts_json(raw).expect("parse should succeed");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "prompt_1");
        assert_eq!(parsed[0].name, "Clean");
        assert_eq!(parsed[0].prompt, "Fix ${output}");
    }

    #[test]
    fn formats_and_roundtrips_prompts() {
        let prompts = vec![LLMPrompt {
            id: "p1".to_string(),
            name: "Summary".to_string(),
            prompt: "Summarize ${output}".to_string(),
        }];
        let json = format_prompts_json(&prompts).expect("format should succeed");
        let parsed = parse_prompts_json(&json).expect("roundtrip parse should succeed");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "p1");
        assert_eq!(parsed[0].name, "Summary");
    }

    #[test]
    fn merge_prompts_skips_id_or_case_insensitive_name_conflicts() {
        let existing = vec![LLMPrompt {
            id: "p1".to_string(),
            name: "Clean Up".to_string(),
            prompt: "Old".to_string(),
        }];
        let incoming = vec![
            LLMPrompt {
                id: "p1".to_string(),
                name: "Different".to_string(),
                prompt: "New".to_string(),
            },
            LLMPrompt {
                id: "p2".to_string(),
                name: "clean up".to_string(),
                prompt: "New2".to_string(),
            },
            LLMPrompt {
                id: "p3".to_string(),
                name: "Translate".to_string(),
                prompt: "Translate ${output}".to_string(),
            },
        ];
        let (merged, added, updated, skipped) = merge_prompts(&existing, &incoming);
        assert_eq!(merged.len(), 2);
        assert_eq!(added, 1);
        assert_eq!(updated, 0);
        assert_eq!(skipped, 2);
        assert_eq!(merged[1].id, "p3");
    }
}
