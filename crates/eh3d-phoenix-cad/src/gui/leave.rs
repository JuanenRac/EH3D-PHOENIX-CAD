// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/leave.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// SPDX-License-Identifier: GPL-3.0-or-later
// =============================================================================
//! Work that is not saved: the question before it is left behind (closing the program, a new
//! project, another one opened), the file of another project that a save would replace, and the
//! drawing sheet that goes along when the project takes another name.

use super::*;

/// What was asked for and would drop what is not saved.
pub(super) enum Leave {
    New,
    Open,
    SuiteOpen,
    /// A file chosen without a dialog: dropped on the window or taken from a recent list.
    File(PathBuf),
    /// The project of the server with this name.
    Server(String),
    Quit,
}

/// The answer to the question.
#[derive(Clone, Copy)]
pub(super) enum Answer {
    Save,
    Discard,
    Cancel,
}

impl App {
    /// Whether the drawing sheet of the project that is open has changes that are not saved.
    pub(super) fn sheet_unsaved(&self) -> bool {
        self.plans.dirty && self.plans_seen == self.win.path
    }

    /// Which of the sketch and the project (with its drawing sheet) `what` would replace.
    fn replaced_by(&self, what: &Leave) -> (bool, bool) {
        match what {
            Leave::Quit => (true, true),
            Leave::New | Leave::Open if self.workspace == StartView::Sketch => (true, false),
            Leave::File(path) if crate::shot::is_sketch_file(path) => (true, false),
            _ => (false, true),
        }
    }

    fn holds_unsaved(&self, what: &Leave) -> bool {
        let (sketch, project) = self.replaced_by(what);
        (sketch && self.sketch.dirty) || (project && (self.win.dirty || self.sheet_unsaved()))
    }

    /// Does what was asked for, or asks first when that would lose work.
    pub(super) fn leave(&mut self, what: Leave, ctx: &egui::Context) {
        if self.holds_unsaved(&what) {
            self.leaving = Some(what);
        } else {
            self.perform(what, ctx);
        }
    }

    /// Whether the program may close now; otherwise the question is put up.
    pub(super) fn may_close(&mut self) -> bool {
        // the window that is there to be photographed closes by itself
        if self.shot.is_some() || self.quit_agreed || !self.holds_unsaved(&Leave::Quit) {
            return true;
        }
        self.leaving = Some(Leave::Quit);
        false
    }

    fn perform(&mut self, what: Leave, ctx: &egui::Context) {
        match what {
            Leave::New => {
                if self.workspace == StartView::Sketch {
                    self.sketch.new_sketch();
                } else {
                    self.win.new_project();
                    self.drop_sheet();
                }
            }
            Leave::Open => {
                if self.workspace == StartView::Sketch {
                    self.open_sketch_dialog();
                } else {
                    self.open_dialog();
                }
            }
            Leave::SuiteOpen => self.suite_dialog(SuiteAsk::Open),
            Leave::File(path) => {
                let opened = if crate::shot::is_sketch_file(&path) {
                    self.fit_next = self.sketch.open_file(&path);
                    self.workspace = StartView::Sketch;
                    self.pending_active.push(dockui::id::SKETCH);
                    self.fit_next
                } else {
                    let opened = suitewin::open_any(&mut self.win, &path);
                    if opened {
                        self.drop_sheet();
                    }
                    opened
                };
                if opened {
                    self.recent_added.push(path.display().to_string());
                }
                self.refresh_branches();
            }
            Leave::Server(name) => {
                let name = name.trim().to_string();
                self.server_start(crate::window::ServerAsk::Open { name }, ctx);
            }
            Leave::Quit => {
                self.quit_agreed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Forgets the drawing sheet: the panel reads the one of the project again.
    pub(super) fn drop_sheet(&mut self) {
        self.plans = PlanState::with_defaults();
        self.plans_seen = None;
    }

    /// The project took another name (it was at `before`): the sheet that is not saved yet goes
    /// with it.
    pub(super) fn sheet_follows(&mut self, before: &Option<PathBuf>) {
        if self.plans.dirty && self.plans_seen == *before && self.win.path != *before {
            self.plans.path = self.win.path.clone();
            self.plans_seen = self.win.path.clone();
        }
    }

    /// Saves what `what` would lose. False when something is still not saved: a name has to be
    /// asked for, or a write was refused.
    fn save_before(&mut self, what: &Leave) -> bool {
        let (sketch, project) = self.replaced_by(what);
        if sketch && self.sketch.dirty {
            self.save_sketch_or_ask();
            if self.sketch.dirty {
                return false;
            }
        }
        if project {
            if self.sheet_unsaved() {
                if let Err(e) = self.win.keep_sheet(&mut self.plans) {
                    self.win.status = Status::Error(e);
                    return false;
                }
            }
            if self.win.dirty {
                self.save_or_ask();
                if self.win.dirty {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn answer_leave(&mut self, answer: Answer, ctx: &egui::Context) {
        let Some(what) = self.leaving.take() else {
            return;
        };
        match answer {
            Answer::Save => {
                if self.save_before(&what) {
                    self.perform(what, ctx);
                }
            }
            Answer::Discard => {
                // the other answers drop work as the window changes; closing it changes nothing
                // first, so the copies of what is thrown away are removed here
                if matches!(what, Leave::Quit) {
                    let (sketch, project) = self.replaced_by(&what);
                    self.drop_copies(sketch, project);
                    self.autosave = None;
                }
                self.perform(what, ctx)
            }
            Answer::Cancel => {}
        }
    }

    /// The question itself. Escape and a click outside are a Cancel.
    pub(super) fn leave_window(&mut self, ctx: &egui::Context) {
        if self.leaving.is_none() {
            return;
        }
        let lang = self.win.lang;
        let mut answer = None;
        let shown = egui::Modal::new(egui::Id::unique("unsaved_work")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(
                egui::RichText::new(Msg::LeaveAsk.tr(lang))
                    .strong()
                    .color(warn_ink()),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(Msg::Save.tr(lang)).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.button(Msg::LeaveDiscard.tr(lang)).clicked() {
                    answer = Some(Answer::Discard);
                }
                if ui.button(Msg::Cancel.tr(lang)).clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        if let Some(answer) = answer.or(shown.should_close().then_some(Answer::Cancel)) {
            self.answer_leave(answer, ctx);
        }
    }

    /// Whether a save named `path` may be written: another file that is already there is
    /// replaced only by a second order with the same name.
    pub(super) fn name_is_free(&mut self, path: &Path, own: Option<&Path>) -> bool {
        if !path.exists() || own == Some(path) || self.name_asked.as_deref() == Some(path) {
            self.name_asked = None;
            return true;
        }
        self.name_asked = Some(path.to_path_buf());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        App::new(win, sketch, StartView::Model)
    }

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("phoenix-cad-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn work_that_is_not_saved_is_left_only_after_an_answer() {
        let mut app = app();
        let ctx = egui::Context::default();
        let folder = folder("leave");
        let file = folder.join("box.phoenixproj");
        assert!(app.win.save_to(&file));
        // nothing to lose: no question
        assert!(app.may_close());
        app.win.dirty = true;

        app.run_cmd(Cmd::Std(StdAction::New), &ctx);
        assert!(app.leaving.is_some());
        assert_eq!(app.win.path.as_deref(), Some(file.as_path()));
        app.answer_leave(Answer::Cancel, &ctx);
        assert!(app.leaving.is_none() && app.win.dirty);

        assert!(!app.may_close());
        app.answer_leave(Answer::Cancel, &ctx);
        assert!(!app.may_close());
        app.answer_leave(Answer::Save, &ctx);
        assert!(!app.win.dirty && app.may_close());

        app.quit_agreed = false;
        app.win.dirty = true;
        app.run_cmd(Cmd::Std(StdAction::New), &ctx);
        app.answer_leave(Answer::Discard, &ctx);
        assert!(app.win.path.is_none());

        app.win.dirty = true;
        assert!(!app.may_close());
        app.answer_leave(Answer::Discard, &ctx);
        assert!(app.may_close());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_file_of_another_project_is_replaced_only_by_a_second_order() {
        let mut app = app();
        let folder = folder("name-taken");
        let other = folder.join("other.phoenixproj");
        std::fs::write(&other, b"not mine").unwrap();
        assert!(app.name_is_free(&folder.join("new.phoenixproj"), None));
        assert!(app.name_is_free(&other, Some(&other)));
        assert!(!app.name_is_free(&other, None));
        assert!(app.name_is_free(&other, None));
        assert!(!app.name_is_free(&other, None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_sheet_that_is_not_saved_goes_with_the_project_to_its_new_name() {
        let mut app = app();
        let old = Some(PathBuf::from("old.phoenixproj"));
        app.win.path = Some(PathBuf::from("new.phoenixproj"));
        app.plans_seen = old.clone();
        app.plans.dirty = true;
        app.sheet_follows(&old);
        assert_eq!(app.plans_seen, app.win.path);
        assert_eq!(app.plans.path, app.win.path);
        assert!(app.plans.dirty && app.holds_unsaved(&Leave::Quit));
    }
}
