// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/userkeys.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The keys of the entries of the menus of the program, changed by the person in the settings file: in the section `[key]`, `<name of the entry> = <shortcut>`, or `none` for no
//! key. A line that would take the key of another entry or of the frame, that could be typed into a text box, or that uses a key the window reads by itself is refused, the usual
//! key stays and the window says why.

use crate::lang::Msg;
use eh3d_dock::menu::{Act, Entry, Item, MenuBar};
use eh3d_dock::shortcuts::{DockKeys, Shortcut};

/// What every line of a key starts with, once the section is put before its name.
pub const PREFIX: &str = "key.";
/// The most lines of keys that are read.
pub const MAX_LINES: usize = 200;
/// The keys the window reads by itself (the keys of the sketch), with or without modifiers. `Ctrl+A` (select all) is another one.
pub const RESERVED: [&str; 4] = ["Escape", "Enter", "Delete", "Backspace"];

/// Why a line was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// No entry of the program has that name.
    Unknown,
    /// The value is not a shortcut.
    Unreadable,
    /// A key that would be typed into a text box: it needs Ctrl or Alt, or it is F1 to F24.
    Alone,
    /// The window reads that key by itself.
    Reserved,
    /// Another entry or the frame of panels has that shortcut.
    Taken,
}

impl Why {
    /// What the window says; its place `{0}` is the refused line.
    pub fn msg(self) -> Msg {
        match self {
            Why::Unknown => Msg::KeyUnknown,
            Why::Unreadable => Msg::KeyUnreadable,
            Why::Alone => Msg::KeyAlone,
            Why::Reserved => Msg::KeyReserved,
            Why::Taken => Msg::KeyTaken,
        }
    }
}

/// A line that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The line, cut short.
    pub line: String,
    /// Why.
    pub why: Why,
}

/// The lines of the section `[key]` of a settings text, each one as `key.<name> = <value>`.
pub fn lines_of(settings: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for raw in settings.lines() {
        let line = raw.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name.trim() == "key";
            continue;
        }
        if !inside || line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.split(" #").next().unwrap_or("");
            out.push_str(&format!("{PREFIX}{} = {}\n", k.trim(), v.trim()));
        }
    }
    out
}

/// The shortcuts of the frame of panels, with what the person changed in its `dock.key.` lines.
pub fn frame_keys(dock_text: &str) -> Vec<Shortcut> {
    let pairs: Vec<(String, String)> = dock_text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    DockKeys::from_pairs(&pairs)
        .0
        .named()
        .into_iter()
        .map(|(_, s)| s)
        .collect()
}

fn each<A>(items: &mut [Item<A>], f: &mut dyn FnMut(&mut Entry<A>)) {
    for item in items {
        match item {
            Item::Entry(e) => f(e),
            Item::Submenu(m) => each(&mut m.items, f),
            _ => {}
        }
    }
}

struct Known {
    id: String,
    own: bool,
    key: Option<Shortcut>,
}

struct Wanted {
    at: usize,
    key: Option<Shortcut>,
    line: String,
}

fn read_value(value: &str) -> Result<Option<Shortcut>, Why> {
    if value.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let s = Shortcut::parse(value).map_err(|_| Why::Unreadable)?;
    let all = Shortcut::parse("Ctrl+A").ok();
    if RESERVED.contains(&s.key.as_str()) || all.as_ref() == Some(&s) {
        return Err(Why::Reserved);
    }
    let function = s.key.len() > 1 && s.key.starts_with('F');
    if !s.has_modifier() && !function {
        return Err(Why::Alone);
    }
    Ok(Some(s))
}

/// Puts the keys of the lines of `text` on the entries of the program in `bar`. `frame` holds the shortcuts of the frame of panels. Gives the lines that were refused.
pub fn apply<A>(bar: &mut MenuBar<A>, text: &str, frame: &[Shortcut]) -> Vec<Refused> {
    let mut known: Vec<Known> = Vec::new();
    for menu in &mut bar.menus {
        each(&mut menu.items, &mut |e| {
            known.push(Known {
                id: e.id.clone(),
                own: matches!(e.action, Act::App(_)),
                key: e.shortcut.clone(),
            });
        });
    }
    let mut refused = Vec::new();
    let mut wanted: Vec<Wanted> = Vec::new();
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(PREFIX))
        .take(MAX_LINES);
    for line in lines {
        let shown: String = line.chars().take(80).collect();
        let Some((name, value)) = line[PREFIX.len()..].split_once('=') else {
            refused.push(Refused {
                line: shown,
                why: Why::Unreadable,
            });
            continue;
        };
        let name = name.trim();
        let Some(at) = known.iter().position(|k| k.own && k.id == name) else {
            refused.push(Refused {
                line: shown,
                why: Why::Unknown,
            });
            continue;
        };
        match read_value(value.trim()) {
            Ok(key) => {
                // the last line of an entry is the one that counts
                wanted.retain(|w| w.at != at);
                wanted.push(Wanted {
                    at,
                    key,
                    line: shown,
                });
            }
            Err(why) => refused.push(Refused { line: shown, why }),
        }
    }
    // a refused line gives its entry the usual key again, which may clash with another line: so this goes on until nothing clashes
    loop {
        let now = |i: usize| {
            wanted
                .iter()
                .find(|w| w.at == i)
                .map_or(known[i].key.as_ref(), |w| w.key.as_ref())
        };
        let clash = wanted.iter().rposition(|w| {
            w.key.as_ref().is_some_and(|s| {
                frame.contains(s) || (0..known.len()).any(|i| i != w.at && now(i) == Some(s))
            })
        });
        let Some(position) = clash else {
            break;
        };
        let gone = wanted.remove(position);
        refused.push(Refused {
            line: gone.line,
            why: Why::Taken,
        });
    }
    for w in wanted {
        let id = &known[w.at].id;
        for menu in &mut bar.menus {
            each(&mut menu.items, &mut |e| {
                if &e.id == id {
                    e.shortcut = w.key.clone();
                }
            });
        }
    }
    refused
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dockui::{menu_bar, Cmd};

    fn key_of<A>(items: &[Item<A>], id: &str) -> Option<String> {
        items.iter().find_map(|item| match item {
            Item::Entry(e) if e.id == id => e.shortcut.as_ref().map(ToString::to_string),
            Item::Submenu(m) => key_of(&m.items, id),
            _ => None,
        })
    }

    fn key(bar: &MenuBar<Cmd>, id: &str) -> Option<String> {
        bar.menus.iter().find_map(|m| key_of(&m.items, id))
    }

    #[test]
    fn the_section_of_the_keys_is_read_and_nothing_else() {
        let text = "[view]\nyaw = 1\n[key]\n# a note\ntools.variants = Ctrl+K # mine\n[dock]\nversion = 1\n";
        assert_eq!(lines_of(text), "key.tools.variants = Ctrl+K\n");
        // the settings of the library and of the window accept the section
        crate::config::Settings::with_user_config(text).unwrap();
        crate::uiconfig::UiSettings::with_user_config(text).unwrap();
    }

    #[test]
    fn the_keys_of_the_entries_can_be_changed_and_a_line_that_clashes_is_refused() {
        let frame = frame_keys("");
        let mut bar = menu_bar();
        let text = "key.tools.variants = Ctrl+F5\nkey.view.fit = F6\n";
        assert!(apply(&mut bar, text, &frame).is_empty());
        assert_eq!(key(&bar, "tools.variants").as_deref(), Some("Ctrl+F5"));
        assert_eq!(key(&bar, "view.fit").as_deref(), Some("F6"));
        let mut bar = menu_bar();
        let text = "key.tools.variants = K\nkey.view.fit = Ctrl+A\nkey.tools.edit_model = Banana\n\
                    key.nothing = Ctrl+K\nkey.tools.drawings = Ctrl+F7\nkey.tools.edit_sketch = Ctrl+F7\n";
        let why: Vec<Why> = apply(&mut bar, text, &frame)
            .iter()
            .map(|r| r.why)
            .collect();
        assert_eq!(why.len(), 5, "{why:?}");
        for expected in [
            Why::Alone,
            Why::Reserved,
            Why::Unreadable,
            Why::Unknown,
            Why::Taken,
        ] {
            assert!(why.contains(&expected), "{expected:?}");
        }
        assert_eq!(key(&bar, "tools.drawings").as_deref(), Some("Ctrl+F7"));
    }
}
