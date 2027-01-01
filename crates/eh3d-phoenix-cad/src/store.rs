// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/store.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Saving and loading files without losing work.
//!
//! [`save_atomic`] writes the new content to a temporary file next to the target, flushes it to
//! disk and only then puts it in place, so a crash leaves either the old file or the new one and
//! never half of one. The files it replaces are kept as numbered copies (`name.bak1` is the
//! newest), as many as the settings say. [`load_limited`] refuses a file larger than a limit
//! before reading it, because a file from outside is not trusted.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::CadError;

fn io(what: &str, e: &std::io::Error) -> CadError {
    CadError::Io(format!("{what}: {e}"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The path of the numbered copy of a file (`1` is the newest).
pub fn backup_path(path: &Path, number: u32) -> PathBuf {
    with_suffix(path, &format!(".bak{number}"))
}

/// Writes `data` to `path` atomically and keeps up to `backups` older copies of the file.
pub fn save_atomic(path: &Path, data: &[u8], backups: u32) -> Result<(), CadError> {
    // names of their own, so that two programs that save at once never write into one file
    static SAVES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let own = format!(
        ".{}-{}",
        std::process::id(),
        SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let tmp = with_suffix(path, &format!("{own}.tmp"));
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(io("cannot write the temporary file", &e));
    }
    // a file that only its owner can read stays that way
    #[cfg(unix)]
    if let Ok(meta) = fs::metadata(path) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    // the old content is set aside first and the numbered copies only move once the new file is in place, so a save that fails loses no copy
    let held = with_suffix(path, &format!("{own}.bak.new"));
    let keep = backups > 0 && path.exists();
    if keep {
        if let Err(e) = fs::copy(path, &held) {
            let _ = fs::remove_file(&held);
            let _ = fs::remove_file(&tmp);
            return Err(io("cannot keep the copies", &e));
        }
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&held);
        let _ = fs::remove_file(&tmp);
        return Err(io("cannot put the file in place", &e));
    }
    if keep {
        // the file is saved by now: a copy that cannot be moved stays where it is and the save still counts
        let rotate = || -> std::io::Result<()> {
            for n in (1..backups).rev() {
                let from = backup_path(path, n);
                if from.exists() {
                    fs::rename(&from, backup_path(path, n + 1))?;
                }
            }
            fs::rename(&held, backup_path(path, 1))
        };
        let _ = rotate();
    }
    Ok(())
}

/// Reads a whole file, refusing it before reading when it is larger than `max_bytes`.
pub fn load_limited(path: &Path, max_bytes: u64) -> Result<Vec<u8>, CadError> {
    let meta = fs::metadata(path).map_err(|e| io("cannot read the file", &e))?;
    if meta.len() > max_bytes {
        return Err(CadError::Io(format!(
            "the file has {} bytes, more than the {max_bytes} allowed",
            meta.len()
        )));
    }
    fs::read(path).map_err(|e| io("cannot read the file", &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder for one test, removed at the end of the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("phoenix-cad-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_file_is_written_whole_and_leaves_no_temporary_file() {
        let dir = Scratch::new("new");
        let path = dir.file("model.cfg");
        save_atomic(&path, b"first", 3).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(leftovers(&dir), 0);
        assert!(!backup_path(&path, 1).exists());
    }

    /// The temporary files and held copies that a save left in the folder.
    fn leftovers(dir: &Scratch) -> usize {
        fs::read_dir(&dir.0)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp") || n.ends_with(".bak.new"))
            .count()
    }

    #[test]
    fn a_save_does_not_share_its_temporary_file_with_another_program() {
        let dir = Scratch::new("own-temporary");
        let path = dir.file("model.cfg");
        // the name that another save of this file would be using, taken so it cannot be written
        fs::create_dir_all(with_suffix(&path, ".tmp")).unwrap();
        save_atomic(&path, b"mine", 0).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"mine");
    }

    #[test]
    fn saving_over_a_file_keeps_the_newest_copies_and_no_more() {
        let dir = Scratch::new("rotate");
        let path = dir.file("model.cfg");
        for text in ["one", "two", "three", "four", "five"] {
            save_atomic(&path, text.as_bytes(), 2).unwrap();
        }
        assert_eq!(fs::read(&path).unwrap(), b"five");
        assert_eq!(fs::read(backup_path(&path, 1)).unwrap(), b"four");
        assert_eq!(fs::read(backup_path(&path, 2)).unwrap(), b"three");
        assert!(!backup_path(&path, 3).exists());
        assert_eq!(leftovers(&dir), 0);
    }

    #[test]
    fn no_copies_are_kept_when_the_setting_is_zero() {
        let dir = Scratch::new("zero");
        let path = dir.file("model.cfg");
        save_atomic(&path, b"one", 0).unwrap();
        save_atomic(&path, b"two", 0).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert!(!backup_path(&path, 1).exists());
    }

    #[test]
    fn a_failed_save_leaves_the_old_file_alone() {
        let dir = Scratch::new("fail");
        let path = dir.file("model.cfg");
        save_atomic(&path, b"safe", 1).unwrap();
        // the folder of the target does not exist, so the temporary file cannot be made
        let missing = dir.file("nowhere").join("model.cfg");
        let err = save_atomic(&missing, b"lost", 1).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-012");
        assert_eq!(fs::read(&path).unwrap(), b"safe");
    }

    #[test]
    fn a_save_that_cannot_happen_leaves_every_older_copy_where_it_was() {
        let dir = Scratch::new("copies");
        let path = dir.file("model.cfg");
        // the target is a folder: it can be neither copied nor replaced
        fs::create_dir_all(&path).unwrap();
        fs::write(backup_path(&path, 1), b"older").unwrap();
        fs::write(backup_path(&path, 2), b"oldest").unwrap();
        for _ in 0..3 {
            assert!(save_atomic(&path, b"new", 3).is_err());
        }
        assert_eq!(fs::read(backup_path(&path, 1)).unwrap(), b"older");
        assert_eq!(fs::read(backup_path(&path, 2)).unwrap(), b"oldest");
        assert!(!backup_path(&path, 3).exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_open_by_another_program_keeps_its_copies_through_failed_saves() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = Scratch::new("held");
        let path = dir.file("model.cfg");
        for text in ["one", "two", "three"] {
            save_atomic(&path, text.as_bytes(), 3).unwrap();
        }
        // shared for reading only, so the new file cannot take its place
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        for _ in 0..3 {
            assert!(save_atomic(&path, b"four", 3).is_err());
        }
        drop(held);
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert_eq!(fs::read(backup_path(&path, 1)).unwrap(), b"two");
        assert_eq!(fs::read(backup_path(&path, 2)).unwrap(), b"one");
        assert!(!backup_path(&path, 3).exists());
        assert_eq!(leftovers(&dir), 0);
    }

    #[test]
    fn a_file_larger_than_the_limit_is_refused_before_it_is_read() {
        let dir = Scratch::new("limit");
        let path = dir.file("big.bin");
        save_atomic(&path, &[7u8; 100], 0).unwrap();
        assert_eq!(load_limited(&path, 100).unwrap().len(), 100);
        let err = load_limited(&path, 99).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-012");
        assert!(err.to_string().contains("100 bytes"));
        let missing = load_limited(&dir.file("absent"), 10).unwrap_err();
        assert_eq!(missing.code(), "PHOENIX-CAD-012");
    }
}
