// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/settingsedit.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The settings as data for the editor of the window: every key of every section with its default value and the explanation of the file, and
//! the change of a settings file that keeps the lines it does not touch.

use crate::config::DEFAULT_CONFIG;

/// A key of the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// Its section.
    pub section: String,
    /// Its name.
    pub name: String,
    /// The default value.
    pub value: String,
    /// The explanation of the settings file, in English.
    pub note: String,
}

/// The text of every setting with its default, as the command `config` prints it.
pub fn default_text() -> String {
    format!(
        "{DEFAULT_CONFIG}\n{}\n{}\n{}\n{}",
        crate::uiconfig::default_file(),
        crate::sketch::settings::default_file(),
        crate::featuredag::default_file(),
        crate::plans::settings::default_file()
    )
}

fn section_of(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix('[')
        .and_then(|l| l.split_once(']'))
        .map(|(name, _)| name.trim())
}

fn entry_of(line: &str) -> Option<(&str, &str, &str)> {
    let line = line.trim();
    if line.starts_with('#') || line.starts_with(';') {
        return None;
    }
    let (name, rest) = line.split_once('=')?;
    let (value, note) = rest.split_once('#').unwrap_or((rest, ""));
    Some((name.trim(), value.trim(), note.trim()))
}

/// The keys of a settings text, each once.
pub fn keys(text: &str) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        if let Some(name) = section_of(line) {
            section = name.to_string();
        } else if let Some((name, value, note)) = entry_of(line) {
            if !out.iter().any(|k| k.section == section && k.name == name) {
                out.push(Key {
                    section: section.clone(),
                    name: name.to_string(),
                    value: value.to_string(),
                    note: note.to_string(),
                });
            }
        }
    }
    out
}

/// The value a settings text gives a key, or `None` when it does not name it.
pub fn value_in(text: &str, section: &str, name: &str) -> Option<String> {
    keys(text)
        .into_iter()
        .find(|k| k.section == section && k.name == name)
        .map(|k| k.value)
}

/// A settings text with a key set: its line is changed in place, or it goes at the head of its section, or the section goes at the end.
pub fn with_value(text: &str, section: &str, name: &str, value: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let value: String = value
        .chars()
        .filter(|c| !matches!(c, '\n' | '\r' | '#'))
        .collect();
    let new = format!("{name} = {}", value.trim());
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut current = String::new();
    let mut head = None;
    for (i, line) in lines.iter_mut().enumerate() {
        if let Some(found) = section_of(line) {
            current = found.to_string();
            if current == section {
                head = Some(i);
            }
        } else if current == section && entry_of(line).is_some_and(|e| e.0 == name) {
            *line = new;
            return lines.join(eol) + eol;
        }
    }
    match head {
        Some(i) => lines.insert(i + 1, new),
        None => {
            lines.push(format!("[{section}]"));
            lines.push(new);
        }
    }
    lines.join(eol) + eol
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_listed_and_a_change_keeps_the_rest_of_the_file() {
        let all = keys(&default_text());
        assert!(all.len() > 200);
        assert!(all
            .iter()
            .any(|k| k.section == "units" && k.name == "display"));
        let user = "# mine\n[units]\ndisplay = in # inches\n[dock]\nws = 1\n";
        let changed = with_value(user, "units", "display", "mm");
        assert_eq!(changed, "# mine\n[units]\ndisplay = mm\n[dock]\nws = 1\n");
        let added = with_value(&changed, "units", "decimals", "2");
        assert_eq!(value_in(&added, "units", "decimals").as_deref(), Some("2"));
        let new_section = with_value("", "stock", "kerf", "2 mm");
        assert_eq!(new_section, "[stock]\nkerf = 2 mm\n");
    }
}
