// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/themefile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The look chosen in the window, kept in a small file of its own in the settings folder of the
//! user, so that the window opens as it was left. The file holds one word, `dark` or `light`; a
//! file that cannot be read or holds anything else is left aside. The language chosen in the
//! window is kept the same way, as its two letters.

use crate::lang::Lang;
use eh3d_dock::recent_store::user_dir;
use eh3d_dock::tokens::ThemeMode;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The name of the file.
const FILE: &str = "theme-phoenix-cad.txt";
/// The name of the file of the language.
const LANGUAGE_FILE: &str = "language-phoenix-cad.txt";
/// The largest file that is read.
const MAX_FILE: u64 = 64;

/// The file of the language of the user; none when the environment names no folder.
pub(super) fn language_for_user() -> Option<PathBuf> {
    user_dir(&|name| std::env::var(name).ok()).map(|dir| dir.join(LANGUAGE_FILE))
}

/// The language the file names.
pub(super) fn load_language(path: &Path) -> Option<Lang> {
    let mut text = String::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Lang::ALL.into_iter().find(|l| l.code() == text.trim())
}

/// Writes the language chosen.
pub(super) fn save_language(path: &Path, lang: Lang) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{}\n", lang.code()))
}

/// The file of the user; none when the environment names no folder.
pub(super) fn for_user() -> Option<PathBuf> {
    user_dir(&|name| std::env::var(name).ok()).map(|dir| dir.join(FILE))
}

/// The look the file names.
pub(super) fn load(path: &Path) -> Option<ThemeMode> {
    let mut text = String::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    ThemeMode::from_name(&text)
}

/// Writes the look chosen.
pub(super) fn save(path: &Path, mode: ThemeMode) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{}\n", mode.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_chosen_comes_back_and_other_words_are_left_aside() {
        let dir = std::env::temp_dir().join(format!("phoenix-cad-theme-{}", std::process::id()));
        let path = dir.join("inside").join(FILE);
        assert_eq!(load(&path), None);
        for mode in ThemeMode::ALL {
            save(&path, mode).expect("written");
            assert_eq!(load(&path), Some(mode));
        }
        std::fs::write(&path, "purple\n").expect("written");
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_language_chosen_comes_back_and_other_words_are_left_aside() {
        let dir = std::env::temp_dir().join(format!("phoenix-cad-lang-{}", std::process::id()));
        let path = dir.join("inside").join(LANGUAGE_FILE);
        assert_eq!(load_language(&path), None);
        for lang in Lang::ALL {
            save_language(&path, lang).expect("written");
            assert_eq!(load_language(&path), Some(lang));
        }
        std::fs::write(&path, "english\n").expect("written");
        assert_eq!(load_language(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
