// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/outside.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The files the window has read or written and another program changed since: a project or a sketch saved over by an editor or by a second window. What is remembered is a mark of
//! the content, not the date of the file, so a file that was only copied or touched is not taken for a changed one. The project file of the suite (`.eh3d`) is watched by its own
//! branch and does not use this.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::Hasher;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The mark of the content of a file, read in pieces so that a large file does not need its size in memory.
fn mark(path: &Path) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = DefaultHasher::new();
    let mut piece = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Some(hasher.finish()),
            Ok(n) => hasher.write(&piece[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// What each file held the last time the window read or wrote it.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    files: HashMap<PathBuf, u64>,
}

impl Seen {
    /// Remembers what the file holds now; a file that cannot be read is forgotten.
    pub fn remember(&mut self, path: &Path) {
        match mark(path) {
            Some(now) => {
                self.files.insert(path.to_path_buf(), now);
            }
            None => {
                self.files.remove(path);
            }
        }
    }

    /// Whether the file holds something else than what was remembered. A file that was never remembered, or that is gone, has not changed: there is nothing to write over.
    pub fn changed(&self, path: &Path) -> bool {
        match (self.files.get(path), mark(path)) {
            (Some(known), Some(now)) => *known != now,
            // there and not readable (held by another program): it is not known to be the same
            (Some(_), None) => path.exists(),
            _ => false,
        }
    }

    /// Asked right before a write. A file that was changed is answered `true` once: what it holds now is remembered, so that the next order to save writes over it.
    pub fn refuse(&mut self, path: &Path) -> bool {
        let changed = self.changed(path);
        if changed {
            self.remember(path);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::lang::{Lang, Msg};
    use crate::uiconfig::UiSettings;
    use crate::window::{Status, Window};

    #[test]
    fn a_plain_project_saved_by_another_program_needs_a_second_order_to_save() {
        let dir =
            std::env::temp_dir().join(format!("phoenix-cad-outside-win-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let file = dir.join("box.phoenixproj");
        let mut w =
            Window::new(Lang::En, Settings::defaults(), UiSettings::defaults()).expect("a window");
        assert!(w.save_to(&file));
        assert!(w.save_to(&file));
        std::fs::write(&file, "mine").expect("written");
        assert!(!w.save_to(&file));
        assert!(matches!(&w.status, Status::Problem(Msg::ChangedOutside, _)));
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "mine");
        assert!(w.save_to(&file));
        assert_ne!(std::fs::read(&file).expect("read"), b"mine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_changed_outside_is_refused_once_and_one_only_touched_or_gone_is_not() {
        let dir = std::env::temp_dir().join(format!("phoenix-cad-outside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let file = dir.join("a.txt");
        let mut seen = Seen::default();
        std::fs::write(&file, "one").expect("written");
        // never remembered: nothing to say
        assert!(!seen.refuse(&file));
        seen.remember(&file);
        std::fs::write(&file, "one").expect("written");
        assert!(!seen.refuse(&file));
        std::fs::write(&file, "two").expect("written");
        assert!(seen.refuse(&file));
        assert!(!seen.refuse(&file));
        std::fs::remove_file(&file).expect("removed");
        assert!(!seen.refuse(&file));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_there_and_cannot_be_read_is_not_taken_as_unchanged() {
        let dir = crate::testfolder::TestFolder::new("unreadable");
        let file = dir.join("job.phoenixproj");
        std::fs::write(&file, b"one").unwrap();
        let mut seen = Seen::default();
        seen.remember(&file);
        std::fs::remove_file(&file).unwrap();
        assert!(!seen.changed(&file));
        // a folder of that name is there and cannot be read as a file
        std::fs::create_dir(&file).unwrap();
        assert!(seen.changed(&file));
    }
}
