// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/testfolder.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The folders of the tests in the temporary folder of the system: each is new, and is removed with
//! its files when the test ends, whether it passed or not.

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A folder of one test.
pub(crate) struct TestFolder(PathBuf);

impl TestFolder {
    pub(crate) fn new(tag: &str) -> TestFolder {
        let dir = std::env::temp_dir().join(format!(
            "phoenix-cad-test-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TestFolder(dir)
    }

    /// A file in a folder of its own, with these bytes.
    pub(crate) fn file(tag: &str, name: &str, bytes: &[u8]) -> TestFile {
        let folder = TestFolder::new(tag);
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        TestFile {
            path: path.to_string_lossy().into_owned(),
            _folder: folder,
        }
    }
}

impl Deref for TestFolder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TestFolder {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The path of a file of a test, as text; its folder lives as long as this value.
pub(crate) struct TestFile {
    path: String,
    _folder: TestFolder,
}

impl Deref for TestFile {
    type Target = String;

    fn deref(&self) -> &String {
        &self.path
    }
}

impl AsRef<OsStr> for TestFile {
    fn as_ref(&self) -> &OsStr {
        self.path.as_ref()
    }
}

impl AsRef<Path> for TestFile {
    fn as_ref(&self) -> &Path {
        self.path.as_ref()
    }
}

#[test]
fn a_test_folder_is_removed_with_its_files() {
    let file = TestFolder::file("itself", "a.txt", b"x");
    let path = PathBuf::from(&*file);
    assert!(path.is_file());
    let folder = path.parent().unwrap().to_path_buf();
    drop(file);
    assert!(!folder.exists());
}
