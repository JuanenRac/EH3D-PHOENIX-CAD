// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/autosave/tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use crate::eh3dfile::tests::Scratch;
use eh3d_project::{Password, SaveOptions};

const EVERY: Option<Duration> = Some(Duration::from_secs(300));

fn at(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
}

fn project(file: &Path) -> Origin {
    Origin::Project(Some(file.to_path_buf()))
}

/// Puts the time of a file `seconds` before now.
fn older(file: &Path, seconds: u64) {
    File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

/// A window with unsaved work of `file` that has written its copy.
fn with_copy(file: &Path, bytes: &[u8]) -> Autosave {
    let mut auto = Autosave::new(None);
    let t = Instant::now();
    assert!(!auto.observe(project(file), false, EVERY, t));
    assert!(!auto.observe(project(file), true, EVERY, t));
    assert!(auto.observe(project(file), true, EVERY, at(t, 300)));
    auto.write(Slot::Project, bytes).unwrap();
    auto
}

fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn a_copy_is_due_after_the_minutes_of_unsaved_work_and_the_drawing_is_never_written() {
    let dir = Scratch::new("autosave-due");
    let file = dir.path("box.phoenixproj");
    fs::write(&file, b"saved").unwrap();
    let mut auto = Autosave::new(None);
    let t = Instant::now();
    assert!(!auto.observe(project(&file), false, EVERY, t));
    assert!(!auto.observe(project(&file), false, EVERY, at(t, 900)));
    assert!(!auto.observe(project(&file), true, EVERY, at(t, 1000)));
    assert_eq!(
        auto.wait(EVERY, at(t, 1100)),
        Some(Duration::from_secs(200))
    );
    assert!(!auto.observe(project(&file), true, EVERY, at(t, 1299)));
    assert!(auto.observe(project(&file), true, EVERY, at(t, 1300)));
    auto.write(Slot::Project, b"not saved").unwrap();
    assert_eq!(
        fs::read(dir.path("box.phoenixproj.autosave")).unwrap(),
        b"not saved"
    );
    assert_eq!(fs::read(&file).unwrap(), b"saved");
    assert!(!dir.path("box.phoenixproj.autosave.tmp").exists());
    assert!(!auto.observe(project(&file), true, EVERY, at(t, 1301)));
    assert!(auto.observe(project(&file), true, EVERY, at(t, 1600)));
    // 0 minutes: no copy is ever due
    assert!(!auto.observe(project(&file), true, None, at(t, 100_000)));
    assert_eq!(auto.wait(None, at(t, 100_000)), None);
}

#[test]
fn saving_and_discarding_remove_the_copy() {
    let dir = Scratch::new("autosave-clean");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.autosave");
    fs::write(&file, b"saved").unwrap();
    let mut auto = with_copy(&file, b"work");
    assert!(copy.exists());
    // saved
    assert!(!auto.observe(project(&file), false, EVERY, Instant::now()));
    assert!(!copy.exists());
    let mut auto = with_copy(&file, b"work");
    auto.discard(Slot::Project);
    assert!(!copy.exists());
    // the project is replaced by a new one
    let mut auto = with_copy(&file, b"work");
    auto.observe(Origin::Project(None), false, EVERY, Instant::now());
    assert!(!copy.exists());
}

#[test]
fn a_copy_newer_than_the_drawing_is_offered_and_is_not_written_over_while_it_waits() {
    let dir = Scratch::new("autosave-offer");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.autosave");
    fs::write(&file, b"saved").unwrap();
    fs::write(&copy, b"left behind").unwrap();
    older(&file, 60);
    let mut auto = Autosave::new(None);
    let t = Instant::now();
    auto.observe(project(&file), false, EVERY, t);
    auto.observe(project(&file), false, EVERY, at(t, 1));
    let offer = auto.offer().expect("offered").clone();
    assert_eq!((offer.origin.clone(), &offer.copy), (project(&file), &copy));
    assert_eq!(read_copy(&offer).unwrap(), b"left behind");
    auto.observe(project(&file), true, EVERY, at(t, 2));
    assert!(auto.observe(project(&file), true, EVERY, at(t, 400)));
    auto.write(Slot::Project, b"later work").unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"left behind");
    // taken: it stays until the work is saved
    auto.adopt(&offer);
    assert!(auto.offer().is_none() && copy.exists());
    auto.observe(project(&file), false, EVERY, at(t, 500));
    assert!(!copy.exists());
}

#[test]
fn an_older_copy_is_not_offered_and_a_refused_or_broken_one_is_dealt_with() {
    let dir = Scratch::new("autosave-old");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.autosave");
    fs::write(&copy, b"old").unwrap();
    older(&copy, 60);
    fs::write(&file, b"saved").unwrap();
    let mut auto = Autosave::new(None);
    auto.observe(project(&file), false, EVERY, Instant::now());
    assert!(auto.offer().is_none());
    older(&file, 120);
    let mut auto = Autosave::new(None);
    auto.observe(project(&file), false, EVERY, Instant::now());
    let offer = auto.offer().expect("offered").clone();
    let aside = auto.set_aside(&offer);
    assert_eq!(aside, dir.path("box.phoenixproj.autosave.unreadable"));
    assert!(auto.offer().is_none() && !copy.exists() && aside.exists());
    fs::write(&copy, b"again").unwrap();
    let mut auto = Autosave::new(None);
    auto.observe(project(&file), false, EVERY, Instant::now());
    let offer = auto.offer().expect("offered").clone();
    auto.delete(&offer);
    assert!(auto.offer().is_none() && !copy.exists());
    assert_eq!(fs::read(&file).unwrap(), b"saved");
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_drawing_without_a_file_is_copied_in_the_folder_and_offered_when_its_window_is_gone() {
    let dir = Scratch::new("autosave-unnamed");
    let folder = dir.path("recovery");
    let mut first = Autosave::new(Some(folder.clone()));
    let t = Instant::now();
    first.observe(Origin::Project(None), true, EVERY, t);
    assert!(first.observe(Origin::Project(None), true, EVERY, at(t, 300)));
    first.write(Slot::Project, b"never saved").unwrap();
    // the window that wrote it is running: another one leaves it alone
    assert!(Autosave::new(Some(folder.clone())).offer().is_none());
    drop(first);
    let mut second = Autosave::new(Some(folder.clone()));
    let offer = second.offer().expect("offered").clone();
    assert_eq!(offer.origin, Origin::Project(None));
    assert!(offer.copy.starts_with(&folder));
    assert_eq!(read_copy(&offer).unwrap(), b"never saved");
    // it does not take the place of work that is not saved
    second.observe(Origin::Project(None), true, EVERY, t);
    assert!(second.offer().is_none());
    second.observe(Origin::Project(None), false, EVERY, t);
    assert!(second.offer().is_some());
    second.delete(&offer);
    assert!(!offer.copy.exists());
}

#[test]
fn a_sketch_of_a_project_has_a_copy_of_its_own() {
    let auto = Autosave::new(None);
    let file = PathBuf::from("box.phoenixproj");
    assert_eq!(
        auto.copy_path(&Origin::SketchIn(Some(file))),
        Some(PathBuf::from("box.phoenixproj.sketch.autosave"))
    );
    assert_eq!(
        auto.copy_path(&Origin::SketchFile(PathBuf::from("a.phoenixsketch"))),
        Some(PathBuf::from("a.phoenixsketch.autosave"))
    );
    assert_eq!(auto.copy_path(&Origin::SketchIn(None)), None);
}

fn encrypted(file: &Path, password: &str) {
    eh3dfile::save_cad_project(file, b"the saved words", &SaveSettings::default()).unwrap();
    eh3dfile::open_project(file)
        .unwrap()
        .encrypt_branch(
            BRANCH,
            &Password::new(password.to_owned()),
            "cad",
            &SaveOptions::default(),
        )
        .unwrap();
    eh3dfile::unlock(file, BRANCH, password.to_owned()).unwrap();
}

#[test]
fn the_copy_of_an_encrypted_file_is_encrypted_too() {
    let dir = Scratch::new("autosave-sealed");
    let file = dir.path("u.eh3d");
    let password = "made up words 41";
    encrypted(&file, password);
    let original = fs::read(&file).unwrap();
    for (origin, name) in [
        (project(&file), "u.eh3d.autosave"),
        (
            Origin::SketchIn(Some(file.clone())),
            "u.eh3d.sketch.autosave",
        ),
    ] {
        let mut auto = Autosave::new(None);
        let t = Instant::now();
        auto.observe(origin.clone(), true, EVERY, t);
        assert!(auto.observe(origin.clone(), true, EVERY, at(t, 300)));
        auto.write(origin.slot(), b"words that are not saved")
            .unwrap();
        let copy = dir.path(name);
        let on_disk = fs::read(&copy).unwrap();
        assert!(!holds(&on_disk, b"words that are not saved"), "{name}");
        assert!(!holds(&on_disk, password.as_bytes()), "{name}");
        assert_eq!(eh3dfile::encrypted_branches(&copy).unwrap(), [BRANCH]);
        assert!(!eh3dfile::is_unlocked(&copy, BRANCH));
        let offer = Offer { origin, copy };
        assert_eq!(read_copy(&offer).unwrap(), b"words that are not saved");
        assert!(!dir.path(&format!("{name}.new")).exists());
    }
    assert_eq!(fs::read(&file).unwrap(), original);
    // without the password nothing is written, in clear or otherwise
    eh3dfile::forget_file(&file);
    let mut auto = Autosave::new(None);
    let t = Instant::now();
    fs::remove_file(dir.path("u.eh3d.autosave")).unwrap();
    auto.observe(project(&file), true, EVERY, t);
    assert!(auto.write(Slot::Project, b"words in clear").is_err());
    assert!(!dir.path("u.eh3d.autosave").exists());
    assert!(!dir.path("u.eh3d.autosave.new").exists());
}

#[test]
fn an_encrypted_file_that_is_gone_gets_no_copy_in_clear() {
    let dir = Scratch::new("autosave-gone");
    let file = dir.path("u.eh3d");
    encrypted(&file, "made up words 42");
    let mut auto = Autosave::new(None);
    auto.observe(project(&file), true, EVERY, Instant::now());
    fs::remove_file(&file).unwrap();
    assert!(auto.write(Slot::Project, b"words in clear").is_err());
    assert!(!dir.path("u.eh3d.autosave").exists());
    eh3dfile::forget_file(&file);
    assert!(!eh3dfile::is_unlocked(&file, BRANCH));
}
