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
