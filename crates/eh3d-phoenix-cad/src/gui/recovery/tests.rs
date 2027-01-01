// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/recovery/tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// SPDX-License-Identifier: GPL-3.0-or-later
// =============================================================================

use super::super::leave::{Answer, Leave};
use super::*;
use crate::autosave::Autosave;
use crate::eh3dfile::tests::Scratch;
use crate::project::ProjectUnits;
use crate::units::Unit;

const INCHES: ProjectUnits = ProjectUnits {
    unit: Unit::Inch,
    decimals: 4,
};

fn app() -> App {
    let win = Window::new(
        Lang::En,
        crate::config::Settings::defaults(),
        UiSettings::defaults(),
    )
    .unwrap();
    let sketch = SketchEditor::new(
        Lang::En,
        crate::config::Settings::defaults(),
        SketchSettings::defaults(),
        SketchUiSettings::defaults(),
    );
    let mut app = App::new(win, sketch, StartView::Model);
    app.autosave = Some(Autosave::new(None));
    app
}

/// Two frames, five minutes apart.
fn five_minutes(app: &mut App, ctx: &egui::Context) {
    let now = Instant::now();
    app.autosave_tick(ctx, now);
    app.autosave_tick(ctx, now + Duration::from_secs(300));
}

/// A project of the suite with its cad branch encrypted, open in the window.
fn open_encrypted(app: &mut App, file: &std::path::Path) {
    let password = "made up words 43";
    assert!(app.win.save_to(file));
    crate::eh3dfile::open_project(file)
        .unwrap()
        .encrypt_branch(
            crate::eh3dfile::BRANCH,
            &eh3d_project::Password::new(password.to_owned()),
            "cad",
            &eh3d_project::SaveOptions::default(),
        )
        .unwrap();
    crate::eh3dfile::unlock(file, crate::eh3dfile::BRANCH, password.to_owned()).unwrap();
    assert!(app.win.open(file));
}

fn draw(app: &mut App) {
    let mm = |v| crate::Length::from_mm(v).unwrap();
    app.sketch.sketch.add_point(mm(3), mm(4)).unwrap();
    app.sketch.dirty = true;
}

/// The names of the copies in a folder.
fn copies(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".autosave"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_sketch_of_an_encrypted_project_is_not_copied_in_clear_next_to_another() {
    let dir = Scratch::new("gui-sealed-open");
    let plain = dir.path("plain.phoenixproj");
    let ctx = egui::Context::default();
    let mut app = app();
    assert!(app.win.save_to(&plain));
    open_encrypted(&mut app, &dir.path("secret.eh3d"));
    draw(&mut app);
    five_minutes(&mut app, &ctx);
    assert_eq!(copies(&dir.path("")), ["secret.eh3d.sketch.autosave"]);
    assert!(app.win.open(&plain));
    five_minutes(&mut app, &ctx);
    // the encrypted copy stays, and none is written in clear
    assert_eq!(copies(&dir.path("")), ["secret.eh3d.sketch.autosave"]);
    // kept in the other project, that one is not copied in clear either
    app.keep_sketch();
    assert!(app.win.dirty);
    five_minutes(&mut app, &ctx);
    assert!(!dir.path("plain.phoenixproj.autosave").exists());
    assert!(!dir.path("plain.phoenixproj.sketch.autosave").exists());
}

#[test]
fn a_new_project_takes_no_clear_copy_of_an_encrypted_sketch_with_it() {
    let dir = Scratch::new("gui-sealed-new");
    let folder = dir.path("recovery");
    let ctx = egui::Context::default();
    let mut app = app();
    app.autosave = Some(Autosave::new(Some(folder.clone())));
    open_encrypted(&mut app, &dir.path("secret.eh3d"));
    draw(&mut app);
    five_minutes(&mut app, &ctx);
    app.leave(Leave::New, &ctx);
    assert!(app.win.path.is_none() && app.sketch.dirty);
    five_minutes(&mut app, &ctx);
    assert!(copies(&folder).is_empty());
    // the new project is not part of the encrypted design: it is copied as any other
    assert!(app.win.set_project_units(Some(INCHES)));
    five_minutes(&mut app, &ctx);
    let written = copies(&folder);
    assert_eq!(written.len(), 1, "{written:?}");
    assert!(written[0].ends_with(".phoenixproj.autosave"), "{written:?}");
}

#[test]
fn an_encrypted_design_saved_under_a_plain_name_gets_no_copy_in_clear() {
    let dir = Scratch::new("gui-sealed-as");
    let plain = dir.path("open.phoenixproj");
    let drawing = dir.path("open.phoenixsketch");
    let ctx = egui::Context::default();
    let mut app = app();
    open_encrypted(&mut app, &dir.path("secret.eh3d"));
    draw(&mut app);
    five_minutes(&mut app, &ctx);
    // what the person saves in clear is theirs to save; a copy is not asked for
    assert!(app.win.save_to(&plain));
    assert!(app.sketch.save_to(&drawing));
    five_minutes(&mut app, &ctx);
    assert!(app.win.set_project_units(Some(INCHES)));
    draw(&mut app);
    five_minutes(&mut app, &ctx);
    assert!(!dir.path("open.phoenixproj.autosave").exists());
    assert!(!dir.path("open.phoenixsketch.autosave").exists());
}

#[test]
fn unsaved_work_is_copied_offered_again_recovered_and_cleaned_by_a_save() {
    let dir = Scratch::new("gui-recovery");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.autosave");
    let ctx = egui::Context::default();
    let mut first = app();
    assert!(first.win.save_to(&file));
    let saved = std::fs::read(&file).unwrap();
    assert!(first.win.set_project_units(Some(INCHES)));
    five_minutes(&mut first, &ctx);
    assert!(copy.exists());
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    drop(first);

    let mut second = app();
    assert!(second.win.open(&file));
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(60))
        .unwrap();
    second.autosave_tick(&ctx, Instant::now());
    assert!(second.recovery_waits());
    let offer = second.autosave.as_ref().unwrap().offer().unwrap().clone();
    second.answer_recovery(&offer, true);
    assert!(!second.recovery_waits());
    assert!(second.win.dirty);
    assert_eq!(second.win.project_units(), Some(INCHES));
    assert_eq!(second.win.path.as_deref(), Some(file.as_path()));
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    second.autosave_tick(&ctx, Instant::now());
    assert!(copy.exists());
    assert!(second.win.save());
    second.autosave_tick(&ctx, Instant::now());
    assert!(!copy.exists());
}

#[test]
fn closing_without_saving_removes_the_copies_and_a_cancel_keeps_them() {
    let dir = Scratch::new("gui-discard");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.autosave");
    let ctx = egui::Context::default();
    let mut app = app();
    assert!(app.win.save_to(&file));
    assert!(app.win.set_project_units(Some(INCHES)));
    five_minutes(&mut app, &ctx);
    assert!(!app.may_close());
    app.answer_leave(Answer::Cancel, &ctx);
    assert!(copy.exists());
    app.leave(Leave::Quit, &ctx);
    app.answer_leave(Answer::Discard, &ctx);
    assert!(!copy.exists());
    five_minutes(&mut app, &ctx);
    assert!(!copy.exists());
}

#[test]
fn a_sketch_that_is_not_saved_is_copied_next_to_the_project_and_recovered() {
    let dir = Scratch::new("gui-sketch");
    let file = dir.path("box.phoenixproj");
    let copy = dir.path("box.phoenixproj.sketch.autosave");
    let ctx = egui::Context::default();
    let mut first = app();
    assert!(first.win.save_to(&file));
    let mm = |v| crate::Length::from_mm(v).unwrap();
    first.sketch.sketch.add_point(mm(3), mm(4)).unwrap();
    first.sketch.dirty = true;
    let drawn = first.sketch.sketch.clone();
    five_minutes(&mut first, &ctx);
    assert!(copy.exists());
    drop(first);

    let mut second = app();
    assert!(second.win.open(&file));
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(60))
        .unwrap();
    second.autosave_tick(&ctx, Instant::now());
    let offer = second.autosave.as_ref().unwrap().offer().unwrap().clone();
    second.answer_recovery(&offer, true);
    assert_eq!(second.sketch.sketch, drawn);
    assert!(second.sketch.dirty && second.sketch.path.is_none());
    second.autosave_tick(&ctx, Instant::now());
    assert!(copy.exists());
}
