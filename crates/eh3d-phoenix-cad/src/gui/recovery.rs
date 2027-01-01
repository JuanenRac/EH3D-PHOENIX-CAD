// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/recovery.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// SPDX-License-Identifier: GPL-3.0-or-later
// =============================================================================
//! The recovery copies in the window: what is written at each frame and the question about a copy
//! that was found. What is decided is in `crate::autosave`.

use super::*;
use crate::autosave::{self, Offer, Origin, Slot};
use std::time::{Duration, Instant};

impl App {
    /// Whether a recovery copy waits for an answer.
    pub(super) fn recovery_waits(&self) -> bool {
        self.autosave.as_ref().is_some_and(|a| a.offer().is_some())
    }

    /// Keeps the recovery copies up to date with what the window holds.
    pub(super) fn autosave_tick(&mut self, ctx: &egui::Context, now: Instant) {
        let every = match self.win.ui.autosave_minutes {
            0 => None,
            minutes => Some(Duration::from_secs(u64::from(minutes) * 60)),
        };
        let sheet = self.sheet_unsaved();
        let project_dirty = self.win.dirty || sheet;
        let Some(auto) = self.autosave.as_mut() else {
            return;
        };
        // a sketch that was just kept in the project is in no file yet: the project is copied first
        if !self.sketch.dirty && project_dirty && auto.has_copy(Slot::Sketch) {
            auto.due_now(Slot::Project);
        }
        let origin = Origin::Project(self.win.path.clone());
        auto.came_from_encrypted(Slot::Project, self.win.from_encrypted);
        if auto.observe(origin, project_dirty, every, now) {
            let written = self
                .win
                .recovery_bytes(sheet.then_some(&self.plans))
                .and_then(|bytes| auto.write(Slot::Project, &bytes));
            if let Err(e) = written {
                let text = error_text(&e, self.win.lang);
                self.win.status = Status::Problem(Msg::AutosaveFailed, vec![text]);
            }
        }
        let origin = match &self.sketch.path {
            Some(path) => Origin::SketchFile(path.clone()),
            None => Origin::SketchIn(self.win.path.clone()),
        };
        // a sketch without a file of its own, drawn with an encrypted project open, is part of
        // that design whatever is opened next
        self.sketch.from_encrypted |=
            self.sketch.dirty && self.sketch.path.is_none() && self.win.from_encrypted;
        auto.came_from_encrypted(Slot::Sketch, self.sketch.from_encrypted);
        if auto.observe(origin, self.sketch.dirty, every, now) {
            let text = self.sketch.recovery_text();
            if let Err(e) = auto.write(Slot::Sketch, text.as_bytes()) {
                let text = error_text(&e, self.win.lang);
                self.sketch.status = Status::Problem(Msg::AutosaveFailed, vec![text]);
            }
        }
        if let Some(wait) = auto.wait(every, now) {
            ctx.request_repaint_after(wait);
        }
    }

    /// The person discarded what is not saved of these: their copies go.
    pub(super) fn drop_copies(&mut self, sketch: bool, project: bool) {
        if let Some(auto) = self.autosave.as_mut() {
            if sketch {
                auto.discard(Slot::Sketch);
            }
            if project {
                auto.discard(Slot::Project);
            }
        }
    }

    /// The window closes: the copies of work that was saved go, and nothing is written again.
    pub(super) fn close_copies(&mut self) {
        let project = !self.win.dirty && !self.sheet_unsaved();
        let sketch = !self.sketch.dirty;
        self.drop_copies(sketch, project);
        self.autosave = None;
    }

    /// Takes the work of an offered copy into the window, or removes the copy.
    pub(super) fn answer_recovery(&mut self, offer: &Offer, recover: bool) {
        let Some(auto) = self.autosave.as_mut() else {
            return;
        };
        if !recover {
            auto.delete(offer);
            return;
        }
        let lang = self.win.lang;
        let file = offer.origin.file();
        let shown = file
            .unwrap_or(&offer.copy)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let taken = autosave::read_copy(offer)
            .map_err(|e| error_text(&e, lang))
            .and_then(|bytes| {
                let (done, status) = match offer.origin.slot() {
                    Slot::Project => (self.win.recover(&bytes, file), &self.win.status),
                    Slot::Sketch => {
                        // a sketch without a file keeps none
                        let own = match &offer.origin {
                            Origin::SketchFile(path) => Some(path.as_path()),
                            _ => None,
                        };
                        let done = self.sketch.recover(&bytes, own);
                        if done {
                            self.sketch.from_encrypted =
                                file.is_some_and(autosave::read_from_encrypted);
                        }
                        (done, &self.sketch.status)
                    }
                };
                if done {
                    Ok(bytes)
                } else {
                    Err(status.text(lang))
                }
            });
        match taken {
            Ok(bytes) => {
                auto.adopt(offer);
                match offer.origin.slot() {
                    Slot::Project => {
                        // the panel of the sheets shows the one of the copy, not the one of the file
                        self.plans = PlanState::with_defaults();
                        self.plans_seen = self.win.path.clone();
                        if let Some(path) = self.win.path.clone() {
                            if let Err(e) = self.plans.load_bytes(&bytes, Some(path), lang) {
                                self.plans.note = Some(PlanState::error_line(&e, lang));
                            }
                        }
                        self.win.status = Status::Done(Msg::RecoveryDone, vec![shown]);
                    }
                    Slot::Sketch => {
                        self.fit_next = true;
                        self.workspace = StartView::Sketch;
                        self.pending_active.push(dockui::id::SKETCH);
                        self.sketch.status = Status::Done(Msg::RecoveryDone, vec![shown]);
                    }
                }
            }
            Err(why) => {
                let aside = auto.set_aside(offer);
                self.win.status =
                    Status::Problem(Msg::RecoveryFailed, vec![aside.display().to_string(), why]);
            }
        }
    }

    /// The question about a copy that was found. It stays until it is answered.
    pub(super) fn recovery_window(&mut self, ctx: &egui::Context) {
        // one question at a time
        if self.asking.is_some()
            || self.leaving.is_some()
            || self.dialog.is_some()
            || self.win.pending_unlock.is_some()
        {
            return;
        }
        let Some(offer) = self.autosave.as_ref().and_then(|a| a.offer().cloned()) else {
            return;
        };
        let lang = self.win.lang;
        let text = match offer.origin.file() {
            Some(file) => fill(Msg::RecoveryAsk.tr(lang), &[&file.display().to_string()]),
            None => fill(
                Msg::RecoveryUnnamedAsk.tr(lang),
                &[&offer.copy.display().to_string()],
            ),
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("recovery_copy")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(egui::RichText::new(text).strong().color(warn_ink()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(Msg::RecoveryRecover.tr(lang)).clicked() {
                    answer = Some(true);
                }
                if ui.button(Msg::RecoveryDelete.tr(lang)).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(recover) = answer {
            self.answer_recovery(&offer, recover);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests;
