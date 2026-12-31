// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/later_tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Faceted STEP files of hollow solids, sweeps that run into themselves, lists of files of a form
//! and the panel of the drawing sheet.

use crate::config::Settings;
use crate::enclosure::{Face, Id};
use crate::featuredag::{FeatureDag, HistorySettings, Op};
use crate::lang::Lang;
use crate::mesh::Mesh;
use crate::plans::panel::{PlanState, SheetItem};
use crate::plans::settings::SheetSettings;
use crate::profile::{Profile, ProfileLimits};
use crate::project::Document;
use crate::sketch::{Sketch, SketchPlane};
use crate::step_faceted::{faceted_step, Schema};
use crate::step_import::{read_step, StepLimits};
use crate::sweep::{path_of, sweep};
use crate::testfolder::TestFolder;
use crate::Length;

/// A cube from `lo` to `hi` millimetres; `outward` false turns it into the wall of a cavity.
fn cube(mesh: &mut Mesh, lo: f64, hi: f64, outward: bool) {
    let base = mesh.vertices.len() as u32;
    let (lo, hi) = (lo * 1.0e6, hi * 1.0e6);
    for z in [lo, hi] {
        for y in [lo, hi] {
            for x in [lo, hi] {
                mesh.vertices.push([x, y, z]);
            }
        }
    }
    // corners are numbered x + 2y + 4z, each face counter-clockwise from outside
    let faces: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    for f in faces {
        let [a, b, c, d] = f.map(|i| base + i);
        for t in [[a, b, c], [a, c, d]] {
            mesh.triangles
                .push(if outward { t } else { [t[0], t[2], t[1]] });
        }
    }
}

fn step_limits() -> StepLimits {
    StepLimits::from_settings(&Settings::defaults().mesh)
}

#[test]
fn a_solid_with_a_cavity_is_written_with_its_void() {
    let mut mesh = Mesh::default();
    cube(&mut mesh, 0.0, 10.0, true);
    cube(&mut mesh, 3.0, 7.0, false);
    let text = faceted_step(&[("hollow", &mesh)], Schema::Ap214).unwrap();
    assert_eq!(text.matches("BREP_WITH_VOIDS(").count(), 1, "{text}");
    assert_eq!(text.matches("ORIENTED_CLOSED_SHELL(").count(), 1);
    assert_eq!(text.matches("=CLOSED_SHELL(").count(), 2);
    let bodies = read_step(&text, &step_limits()).unwrap();
    assert_eq!(bodies.len(), 1);
    assert!((bodies[0].mesh.volume_nm3() - (1000.0 - 64.0) * 1.0e18).abs() < 1.0e12);
}

#[test]
fn separate_pieces_of_one_body_are_separate_solids() {
    let mut mesh = Mesh::default();
    cube(&mut mesh, 0.0, 10.0, true);
    cube(&mut mesh, 20.0, 30.0, true);
    let text = faceted_step(&[("pair", &mesh)], Schema::Ap203).unwrap();
    assert_eq!(text.matches("FACETED_BREP(").count(), 2, "{text}");
    assert_eq!(text.matches("BREP_WITH_VOIDS(").count(), 0);
    assert_eq!(read_step(&text, &step_limits()).unwrap().len(), 2);
}

fn mm(v: i64) -> Length {
    Length::from_mm(v).unwrap()
}

fn sketch(name: &str) -> Sketch {
    Sketch::new(name, SketchPlane::on_face(Face::Front)).unwrap()
}

fn swept(points: &[(i64, i64)]) -> Result<(), String> {
    let mut path = sketch("path");
    let points: Vec<_> = points.iter().map(|(x, y)| (mm(*x), mm(*y))).collect();
    path.add_polyline(&points, false).unwrap();
    let mut outline = sketch("profile");
    outline
        .add_rectangle((mm(-2), mm(-2)), (mm(3), mm(3)))
        .unwrap();
    let profile = Profile::from_sketch(&outline, &ProfileLimits::shipped()).unwrap();
    path_of(&path, 5000)
        .and_then(|p| sweep(&profile, &p))
        .map(|_| ())
        .map_err(|e| e.code().to_string())
}

#[test]
fn a_path_that_runs_into_itself_is_refused() {
    let loops = [(0, 0), (50, 0), (50, 30), (20, 30), (20, -20)];
    assert_eq!(swept(&loops), Err("PHOENIX-CAD-036".to_string()));
    // two pieces that do not cross but lie closer than the profile is wide
    let touching = [(0, 0), (60, 0), (60, 20), (30, 3)];
    assert_eq!(swept(&touching), Err("PHOENIX-CAD-036".to_string()));
    // a U with room between its legs, and a path of corners, are swept as before
    assert_eq!(swept(&[(0, 0), (50, 0), (50, 30), (0, 30)]), Ok(()));
    assert_eq!(swept(&[(0, 0), (50, 0), (50, 8), (100, 8)]), Ok(()));
}

#[test]
fn a_list_of_files_keeps_a_path_with_spaces_whole() {
    let command = crate::toolbox::COMMANDS
        .iter()
        .find(|c| c.id == "mesh-merge")
        .unwrap();
    let mut values = vec![String::new(); command.args.len()];
    values[0] = "C:\\My parts\\a.stl\nC:\\My parts\\b.stl\n".to_string();
    values[1] = "all.stl".to_string();
    let line = crate::toolbox::line(command, &values, "en", None).unwrap();
    assert_eq!(
        &line.args[..3],
        ["mesh-merge", "C:\\My parts\\a.stl", "C:\\My parts\\b.stl"]
    );
}

fn id(n: u16) -> Id {
    Id::from_parts(1_700_000_000_000, n, u64::from(n) + 3).unwrap()
}

/// The bytes of a project whose history is one cube.
fn cube_project() -> Vec<u8> {
    let cfg = Settings::defaults();
    let mut dag = FeatureDag::new(HistorySettings::defaults());
    dag.add_feature(
        id(2),
        "cube",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "10 mm"),
            ("sy", "10 mm"),
            ("sz", "10 mm"),
        ],
        &cfg,
    )
    .unwrap();
    dag.rebuild(&cfg).unwrap();
    let mut doc = Document::new();
    doc.set_history(&dag).unwrap();
    doc.to_bytes()
}

#[test]
fn the_panel_reads_and_keeps_the_sheet_of_a_project_of_the_suite() {
    let dir = TestFolder::new("later-suite");
    let path = dir.join("p.eh3d");
    crate::eh3dfile::save_cad_project(
        &path,
        &cube_project(),
        &crate::eh3dfile::SaveSettings::default(),
    )
    .unwrap();
    let mut panel = PlanState::with_defaults();
    panel.load(&path, Lang::En).unwrap();
    panel.create_sheet(Lang::En).unwrap();
    panel.save(Lang::En).unwrap();
    panel.refresh(Lang::En).unwrap();
    let mut again = PlanState::with_defaults();
    again.load(&path, Lang::En).unwrap();
    assert!(again.has_sheet());
    std::fs::remove_dir_all(dir).ok();
}

fn panel_with_sheet() -> PlanState {
    let mut panel = PlanState::with_defaults();
    panel.load_bytes(&cube_project(), None, Lang::En).unwrap();
    panel.create_sheet(Lang::En).unwrap();
    panel
}

#[test]
fn what_the_panel_adds_can_be_removed_and_undone() {
    let mut panel = panel_with_sheet();
    assert!(!panel.can_undo());
    let front = panel.view_choices()[0].0;
    let note = panel.add_note("check this", front, Lang::En).unwrap();
    let with_note = panel.plan.clone();
    // a view that a note points at is not taken away
    assert!(panel.remove(SheetItem::View(front), Lang::En).is_err());
    assert_eq!(panel.plan, with_note);
    panel.remove(SheetItem::Note(note), Lang::En).unwrap();
    assert!(panel.plan.as_ref().unwrap().notes.is_empty());
    assert!(panel.dirty && panel.can_undo());
    panel.undo(Lang::En).unwrap();
    assert_eq!(panel.plan, with_note);
}

#[test]
fn the_panel_of_the_window_takes_the_settings_of_the_window() {
    let mut window = crate::window::Window::new(
        Lang::En,
        Settings::defaults(),
        crate::uiconfig::UiSettings::defaults(),
    )
    .unwrap();
    let mut own = SheetSettings::defaults();
    own.max_dims = 7;
    window.sheet_settings = own;
    window.sketch_settings.max_sketches = 3;
    window.history_settings.max_nodes = 9;
    let panel = window.plan_state();
    assert_eq!(panel.sheet.max_dims, 7);
    assert_eq!(panel.sketch_settings.max_sketches, 3);
    assert_eq!(panel.hist.max_nodes, 9);
}

#[test]
fn an_arc_from_zero_to_a_full_turn_is_a_circle() {
    let text = "0\nSECTION\n2\nENTITIES\n0\nARC\n8\n0\n10\n10\n20\n10\n40\n5\n50\n0\n51\n360\n0\nENDSEC\n0\nEOF\n";
    let got = crate::dxf_import::from_dxf(
        text,
        "drawn",
        SketchPlane::on_face(Face::Front),
        1_000_000,
        1_000,
        100,
    )
    .unwrap();
    assert_eq!((got.circles, got.arcs), (1, 0));
}

#[test]
fn a_limit_below_a_micrometre_is_shown() {
    use crate::iso286::{limits, limits_text, Class, Table};
    let class = Class::parse("H7").unwrap();
    let found = limits(&Table::shipped(), 10.0005, &class).unwrap();
    let text = limits_text(10.0005, "H7", &found, Lang::En);
    assert!(text.contains("10.0185"), "{text}");
}

#[test]
fn an_obj_file_with_too_many_triangles_is_refused() {
    use crate::interchange::{read_file_checked, ReadLimits};
    let mut limits = ReadLimits::shipped();
    limits.max_triangles = 1;
    let quad = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
    let refused = read_file_checked("a.obj", quad, &limits).unwrap_err();
    assert!(refused.contains("more than 1 triangles"), "{refused}");
}

#[test]
fn a_value_that_looks_like_a_place_is_not_filled_again() {
    assert_eq!(crate::lang::fill("{0} {1}", &["{1}", "x"]), "{1} x");
}

#[test]
fn a_name_with_a_comma_keeps_its_column_in_the_placement_table() {
    let table = crate::placement::Table {
        rows: vec![crate::placement::Row {
            name: "left, upper".to_string(),
            part: "=1+1".to_string(),
            min: [0; 3],
            size: [0; 3],
            turn: "+x/0".to_string(),
        }],
        min: None,
        size: [0; 3],
    };
    let csv = crate::placement::table_csv(&table);
    assert!(csv.contains("\"left, upper\",'=1+1,"), "{csv}");
}

#[test]
fn a_text_stl_file_that_stops_between_facets_is_said_to() {
    let text = "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n";
    let got = crate::stlread::read(text.as_bytes(), 100).unwrap();
    assert!(
        got.warnings.iter().any(|w| w.name() == "missing_end_solid"),
        "{:?}",
        got.warnings
    );
}

#[test]
fn a_link_with_one_negative_deviation_is_refused() {
    use crate::iso286::Table;
    assert!(crate::tolstack::parse_link("a=50:-0.1", &Table::shipped()).is_err());
    assert!(crate::tolstack::parse_link("a=50:0.1", &Table::shipped()).is_ok());
}
