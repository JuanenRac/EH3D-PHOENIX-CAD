// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/serverwait.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// SPDX-License-Identifier: GPL-3.0-or-later
// =============================================================================
//! The calls to the server from the window: they are made on a thread of their own, so the window
//! goes on drawing while a server answers slowly or not at all. One call is waited for at a time,
//! and a project that was read is not put in the place of work that changed while it was coming.

use std::sync::mpsc::{Receiver, TryRecvError};

use super::*;
use crate::mechanical::Mechanical;
use crate::plans::model::Plan;
use crate::window::{ask_in_background, ServerAsk, ServerTold};

/// What a project that is being read would take the place of.
type Replaced = (Option<PathBuf>, Mechanical, Option<Plan>);

/// The call that is waited for.
pub(super) struct ServerWait {
    told: Receiver<ServerTold>,
    /// The work as it was when a project was asked for.
    mark: Option<Replaced>,
    /// The text goes to the panel of the comparison.
    compare: bool,
    /// The text goes to the panel of the server.
    listed: bool,
}

impl App {
    fn replaced_work(&self) -> Replaced {
        (
            self.win.path.clone(),
            self.win.mech.clone(),
            self.plans.plan.clone(),
        )
    }

    /// Sends an order to the server, unless one is still waited for.
    pub(super) fn server_start(&mut self, ask: ServerAsk, ctx: &egui::Context) {
        if self.server_wait.is_some() {
            return;
        }
        let mark = matches!(ask, ServerAsk::Open { .. }).then(|| self.replaced_work());
        let compare = matches!(ask, ServerAsk::Compare { .. });
        let listed = matches!(ask, ServerAsk::List { .. } | ServerAsk::Station { .. });
        let repaint = ctx.clone();
        let told = ask_in_background(
            self.win.settings.server.clone(),
            self.win.lang,
            self.win.settings.mechanical.max_bytes,
            ask,
            move || repaint.request_repaint(),
        );
        self.server_wait = Some(ServerWait {
            told,
            mark,
            compare,
            listed,
        });
    }

    /// Takes the answer of the server when it has arrived.
    pub(super) fn server_poll(&mut self, ctx: &egui::Context) {
        let Some(wait) = self.server_wait.take() else {
            return;
        };
        match wait.told.try_recv() {
            Ok(told) => self.server_arrived(&wait, told),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                self.server_wait = Some(wait);
            }
            Err(TryRecvError::Disconnected) => {}
        }
    }

    fn server_arrived(&mut self, wait: &ServerWait, told: ServerTold) {
        let loaded = matches!(told, ServerTold::Loaded { .. });
        if loaded
            && wait
                .mark
                .as_ref()
                .is_some_and(|m| *m != self.replaced_work())
        {
            self.win.status = Status::Problem(Msg::ServerChangedMeanwhile, Vec::new());
            return;
        }
        let (done, text) = self.win.server_take(told);
        if loaded && done {
            self.drop_sheet();
        }
        if wait.compare {
            self.panels.compare_text = text;
        } else if wait.listed {
            self.panels.server_list = text;
        }
    }
}
