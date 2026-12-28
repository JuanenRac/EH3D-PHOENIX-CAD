// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/paneltests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The panels and the windows of the program drawn with no screen: in every language no word of a panel is cut at the sides, no two widgets share an identity, every report window
//! and every form of the tools draws, and the window of the tools stays inside a small program window.

use super::*;

fn app(lang: Lang, view: StartView) -> App {
    let win = Window::new(
        lang,
        crate::config::Settings::defaults(),
        UiSettings::defaults(),
    )
    .unwrap();
    let sketch = SketchEditor::new(
        lang,
        crate::config::Settings::defaults(),
        SketchSettings::defaults(),
        SketchUiSettings::defaults(),
    );
    App::new(win, sketch, view)
}

fn input(size: Vec2) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    }
}

/// A text that was drawn: its words, where it lies and what of it can be seen.
struct Drawn {
    text: String,
    place: Rect,
    room: Rect,
}

/// Draws some frames until the sizes settle and gives back the texts of the last one.
fn settle(ctx: &egui::Context, size: Vec2, draw: &mut dyn FnMut(&mut egui::Ui)) -> Vec<Drawn> {
    for _ in 0..5 {
        ctx.run_ui(input(size), |ui| draw(ui))
            .drop_without_applying_deltas();
    }
    let out = ctx.run_ui(input(size), |ui| draw(ui));
    let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
    let texts = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => Some(Drawn {
                text: t.galley.text().to_string(),
                place: c.shape.visual_bounding_rect(),
                room: c.clip_rect.intersect(screen),
            }),
            _ => None,
        })
        .collect();
    out.drop_without_applying_deltas();
    texts
}

/// What egui itself complains of: two widgets with one identity are painted as a text that starts with a flame.
fn clashes(texts: &[Drawn], at: &str, found: &mut Vec<String>) {
    for t in texts.iter().filter(|t| t.text.starts_with('\u{1f525}')) {
        found.push(format!("{at}: {}", t.text));
    }
}

/// What is cut at a side. A box that holds a path scrolls it by design.
fn cuts(texts: &[Drawn], at: &str, found: &mut Vec<String>) {
    clashes(texts, at, found);
    for t in texts {
        let path = t.text.starts_with('/') || t.text.contains(":\\");
        if !path && (t.place.min.x < t.room.min.x - 1.0 || t.place.max.x > t.room.max.x + 1.0) {
            found.push(format!(
                "{at}: cut '{}' at {:.0}..{:.0} in {:.0}..{:.0}",
                t.text, t.place.min.x, t.place.max.x, t.room.min.x, t.room.max.x
            ));
        }
    }
}

fn report(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} faults, the first ones:\n{}",
        found.len(),
        found[..found.len().min(60)].join("\n")
    );
}

/// The panels made of words and boxes; the canvases (the 3D view, the sketch and the drawing sheet) cut their labels at their edges by design.
const WORD_PANELS: [(&str, PanelDraw); 10] = [
    ("model_tree", App::panel_model_tree),
    ("properties", App::panel_properties),
    ("tasks", App::panel_tasks),
    ("report", App::panel_report),
    ("console", App::panel_console),
    ("variables", App::panel_variables),
    ("sketch_tools", App::panel_sketch_tools),
    ("constraints", App::panel_constraints),
    ("dimensions", App::panel_dimensions),
    ("attachments", App::panel_attachments),
];

#[test]
fn no_panel_cuts_a_word_at_the_sides_in_any_language() {
    let mut found = Vec::new();
    for lang in Lang::ALL {
        for view in [StartView::Model, StartView::Sketch] {
            let mut app = app(lang, view);
            for width in [300.0, 480.0, 900.0] {
                for (name, panel) in WORD_PANELS {
                    let ctx = egui::Context::default();
                    let texts = settle(&ctx, Vec2::new(width, 4000.0), &mut |ui| {
                        panel(&mut app, ui)
                    });
                    cuts(
                        &texts,
                        &format!("{lang:?} {view:?} {width} {name}"),
                        &mut found,
                    );
                }
            }
        }
    }
    report(found);
}

#[test]
fn every_window_of_the_reports_menu_draws_inside_the_program_window() {
    let mut found = Vec::new();
    for lang in Lang::ALL {
        let mut app = app(lang, StartView::Model);
        for size in [Vec2::new(760.0, 480.0), Vec2::new(1180.0, 760.0)] {
            for panel in Panel::ALL {
                app.panels.open = Some(panel);
                let ctx = egui::Context::default();
                let texts = settle(&ctx, size, &mut |ui| app.panel_window(ui.ctx()));
                assert!(!texts.is_empty(), "{lang:?} {panel:?}");
                cuts(
                    &texts,
                    &format!("{lang:?} {} {panel:?}", size.x),
                    &mut found,
                );
            }
        }
    }
    report(found);
}

#[test]
fn every_form_of_the_tools_and_every_section_of_the_settings_draws() {
    let mut found = Vec::new();
    let sections: Vec<String> = {
        let mut all: Vec<String> = crate::settingsedit::keys(&crate::settingsedit::default_text())
            .into_iter()
            .map(|k| k.section)
            .collect();
        all.dedup();
        all
    };
    for lang in Lang::ALL {
        let mut app = app(lang, StartView::Model);
        let asked = crate::toolbox::COMMANDS
            .iter()
            .map(|c| format!("tools:{}", c.id))
            .chain(sections.iter().map(|s| format!("settings:{s}")))
            .chain(["notyet".to_string()]);
        for what in asked {
            app.open_toolbox(&what);
            let ctx = egui::Context::default();
            let size = Vec2::new(1180.0, 760.0);
            let texts = settle(&ctx, size, &mut |ui| app.toolbox_window(ui.ctx()));
            clashes(&texts, &format!("{lang:?} {what}"), &mut found);
        }
    }
    report(found);
}

#[test]
fn the_window_of_the_tools_and_its_run_button_stay_inside_a_small_program_window() {
    for lang in Lang::ALL {
        let mut app = app(lang, StartView::Model);
        // a command with one box, so that its button is in sight without scrolling
        app.open_toolbox("tools:check");
        for size in [Vec2::new(760.0, 480.0), Vec2::new(1180.0, 760.0)] {
            let ctx = egui::Context::default();
            let texts = settle(&ctx, size, &mut |ui| app.toolbox_window(ui.ctx()));
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            let run = match lang {
                Lang::En => "Run",
                Lang::Es => "Ejecutar",
                Lang::It => "Esegui",
                Lang::De => "Ausführen",
                Lang::Fr => "Exécuter",
                Lang::Pt => "Executar",
                Lang::Zh => "运行",
                Lang::Ja => "実行",
            };
            let button = texts
                .iter()
                .find(|t| t.text == run)
                .unwrap_or_else(|| panic!("{lang:?} {size:?}: no button to run"));
            assert!(
                screen.contains_rect(button.place)
                    && button.room.expand(1.0).contains_rect(button.place),
                "{lang:?} {size:?}: {:?} in {:?}",
                button.place,
                button.room
            );
        }
    }
}

#[test]
fn the_whole_frame_draws_every_workspace_with_every_panel_in_front() {
    let mut found = Vec::new();
    for lang in [Lang::En, Lang::De, Lang::Ja] {
        for size in [Vec2::new(760.0, 480.0), Vec2::new(1180.0, 760.0)] {
            let mut shell = Shell::new(app(lang, StartView::Model), None, "", None);
            let ctx = egui::Context::default();
            for workspace in ["Model", "Review", "Compact"] {
                shell
                    .app
                    .borrow_mut()
                    .pending_dock
                    .push(DockAction::SwitchWorkspace(workspace.to_string()));
                for panel in dockui::id::ALL {
                    shell
                        .app
                        .borrow_mut()
                        .pending_dock
                        .push(DockAction::ShowPanel(panel.to_string()));
                    let texts = settle(&ctx, size, &mut |ui| shell.draw(ui));
                    clashes(
                        &texts,
                        &format!("{lang:?} {} {workspace} {panel}", size.x),
                        &mut found,
                    );
                }
            }
        }
    }
    report(found);
}
