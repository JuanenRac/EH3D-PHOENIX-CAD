// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/standing_tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the sketches drawn on the end of an extrusion or on the floor of a pocket, and of
//! the script and the model for fabrication with extrusions and pockets. The volumes are worked
//! out by hand.

use eh3d_container::ObjectId;

use crate::config::Settings;
use crate::enclosure::{Enclosure, EnclosureParams, Face, Id, Operation};
use crate::sketch::{Sketch, SketchPlane};
use crate::units::Angle;
use crate::{CadError, Length};

const MM3: i128 = 1_000_000_000_000_000_000;

fn mm(v: i64) -> Length {
    Length::from_mm(v).unwrap()
}

fn id(n: u64) -> Id {
    ObjectId::from_parts(1_700_000_000_000, n as u16, n).unwrap()
}

fn params() -> EnclosureParams {
    EnclosureParams {
        inner_length: mm(100),
        inner_width: mm(60),
        inner_height: mm(30),
        wall: mm(2),
        floor: mm(2),
        lid: mm(3),
        edge_margin: mm(3),
        min_web: mm(2),
    }
}

/// A rectangle on the lid, `offset` millimetres off it, in the coordinates of the lid.
fn rect(name: &str, offset: i64, from: (i64, i64), to: (i64, i64)) -> Sketch {
    let plane = SketchPlane {
        face: Face::Top,
        u0: Length::ZERO,
        v0: Length::ZERO,
        offset: mm(offset),
    };
    let mut s = Sketch::new(name, plane).unwrap();
    s.add_rectangle((mm(from.0), mm(from.1)), (mm(to.0), mm(to.1)))
        .unwrap();
    s
}

fn extrude(n: u64, sketch: &str, height: i64) -> Operation {
    Operation::Extrude {
        id: id(n),
        sketch: sketch.into(),
        height: mm(height),
        outlines: Vec::new(),
        taper: crate::units::Angle::ZERO,
    }
}

fn pocket(n: u64, sketch: &str, depth: Option<i64>) -> Operation {
    Operation::Pocket {
        id: id(n),
        sketch: sketch.into(),
        depth: depth.map(mm),
        outlines: Vec::new(),
        taper: crate::units::Angle::ZERO,
    }
}

/// A plate of 40 x 30 x 5 mm on the lid with a boss of 10 x 10 x 3 mm and a dent of 15 x 15 x 2 mm
/// on it, and a pin of 5 x 5 x 4 mm on the floor of the dent.
fn stacked() -> Enclosure {
    let mut e = Enclosure::new(params()).unwrap();
    e.set_sketches(
        vec![
            rect("base", 0, (10, 10), (50, 40)),
            rect("boss", 5, (15, 15), (25, 25)),
            rect("dent", 5, (30, 15), (45, 30)),
            rect("pin", 3, (33, 18), (38, 23)),
        ],
        None,
    );
    for op in [
        extrude(1, "base", 5),
        extrude(2, "boss", 3),
        pocket(3, "dent", Some(2)),
        extrude(4, "pin", 4),
    ] {
        e.apply(op).unwrap();
    }
    e
}

fn refused(e: &mut Enclosure, op: Operation) {
    let before = e.clone();
    let err: CadError = e.apply(op).unwrap_err();
    assert_eq!(err.code(), "PHOENIX-CAD-037", "{err}");
    assert_eq!(*e, before);
}

#[test]
fn shapes_stand_on_the_ends_of_others_and_the_solids_have_the_volume() {
    let e = stacked();
    let (added, removed) = e.features_volume_nm3();
    assert_eq!(added, (6_000 + 300 + 100) * MM3);
    assert_eq!(removed, 450 * MM3);
    // the solid of triangles is checked against this volume and for being closed
    let mesh = Settings::defaults().mesh;
    let bodies = crate::solid::bodies(&e, &mesh).unwrap();
    bodies[0].mesh.check_closed().unwrap();
    crate::step::export_step(&e).unwrap();
}

#[test]
fn what_is_not_held_by_an_end_is_refused_and_nothing_changes() {
    let mut e = stacked();
    let mut sketches = e.sketches().to_vec();
    sketches.extend([
        rect("air", 4, (15, 30), (20, 35)),
        rect("over", 5, (45, 32), (60, 38)),
        rect("free", 5, (15, 30), (20, 35)),
    ]);
    e.set_sketches(sketches, None);
    refused(&mut e, extrude(9, "air", 2));
    refused(&mut e, extrude(9, "over", 2));
    // a pocket may not reach the face the plate stands on, nor go through
    refused(&mut e, pocket(9, "free", Some(5)));
    refused(&mut e, pocket(9, "free", None));
    // what something stands on stays
    refused(&mut e, Operation::RemoveFeature { id: id(1) });
    refused(&mut e, Operation::RemoveFeature { id: id(3) });
    e.apply(pocket(9, "free", Some(4))).unwrap();
}

#[test]
fn a_floor_inside_the_lid_holds_shapes_while_the_lid_is_thick_enough() {
    let mut e = Enclosure::new(params()).unwrap();
    e.set_sketches(
        vec![
            rect("well", 0, (60, 10), (90, 40)),
            rect("island", -1, (65, 15), (75, 25)),
            rect("deeper", -1, (78, 15), (85, 25)),
        ],
        None,
    );
    e.apply(pocket(1, "well", Some(1))).unwrap();
    e.apply(extrude(2, "island", 2)).unwrap();
    refused(&mut e, pocket(3, "deeper", Some(2)));
    e.apply(pocket(3, "deeper", Some(1))).unwrap();
    crate::solid::bodies(&e, &Settings::defaults().mesh).unwrap();
    crate::step::export_step(&e).unwrap();
    let mut thin = params();
    thin.lid = mm(1);
    refused(&mut e, Operation::SetParams(thin));
}

#[test]
fn the_end_of_a_feature_has_a_name_that_gives_the_plane_of_a_sketch() {
    let e = stacked();
    let name = format!("feature:{}:cap", id(3));
    assert!(e.element_names().contains(&name));
    assert_eq!(e.resolve(&name).unwrap().name(), name);
    assert_eq!(e.cap_plane(&id(1)).unwrap().offset, mm(5));
    assert_eq!(e.cap_plane(&id(3)).unwrap().offset, mm(3));
    assert_eq!(e.cap_plane(&id(4)).unwrap().offset, mm(7));
    assert_eq!(e.cap_plane(&id(8)).unwrap_err().code(), "PHOENIX-CAD-010");
    // a pocket through the face has no floor
    let mut through = Enclosure::new(params()).unwrap();
    through.set_sketches(vec![rect("well", 0, (60, 10), (90, 40))], None);
    through.apply(pocket(1, "well", None)).unwrap();
    assert!(through.resolve(&format!("feature:{}:cap", id(1))).is_err());
}

#[test]
fn the_script_draws_the_extrusions_and_pockets_on_what_they_stand_on() {
    let text = crate::scad::to_scad(&stacked());
    assert_eq!(text.matches("linear_extrude").count(), 4, "{text}");
    assert_eq!(text.matches("// extrusion of the sketch").count(), 3);
    assert_eq!(text.matches("// pocket of the sketch dent").count(), 1);
    // the pocket is cut after the plate is there and before the pin stands on its floor
    let at = |what: &str| text.find(what).unwrap();
    assert!(at("sketch base") < at("sketch dent"), "{text}");
    assert!(at("sketch dent") < at("sketch pin"), "{text}");
    assert_eq!(text, crate::scad::to_scad(&stacked()));
}

#[test]
fn the_model_for_fabrication_takes_the_outlines_only_when_the_settings_say_so() {
    let e = stacked();
    let mut printer = Settings::defaults().printer;
    assert!(!printer.sketch_outlines);
    assert_eq!(
        printer.for_fabrication(&e).unwrap_err().code(),
        "PHOENIX-CAD-022"
    );
    printer.sketch_outlines = true;
    let made = printer.for_fabrication(&e).unwrap();
    assert_eq!(made.features(), e.features());
}

/// A square of 20 mm on the lid, from (10, 10) to (30, 30), and two smaller ones 5 mm off it.
fn square() -> Enclosure {
    let mut e = Enclosure::new(params()).unwrap();
    e.set_sketches(
        vec![
            rect("plate", 0, (10, 10), (30, 30)),
            rect("middle", 5, (16, 16), (24, 24)),
            rect("wide", 5, (12, 12), (20, 20)),
        ],
        None,
    );
    e
}

fn drafted(mut op: Operation, degrees: i64) -> Operation {
    if let Operation::Extrude { taper, .. } | Operation::Pocket { taper, .. } = &mut op {
        *taper = Angle::from_deg(degrees).unwrap();
    }
    op
}

fn near_thirds(value: i128, thirds: i128) {
    assert!((value - thirds * MM3 / 3).abs() < MM3 / 1000, "{value}");
}

#[test]
fn a_draft_angle_makes_a_frustum_that_holds_shapes_on_its_narrower_end() {
    let mut e = square();
    let undo = e.apply(drafted(extrude(1, "plate", 5), 45)).unwrap();
    // 20 x 20 below and 10 x 10 above, 5 high: 5 / 3 * (400 + 100 + 200) mm3
    near_thirds(e.features_volume_nm3().0, 3_500);
    refused(&mut e, extrude(2, "wide", 2));
    e.apply(extrude(2, "middle", 2)).unwrap();
    let mesh = Settings::defaults().mesh;
    let bodies = crate::solid::bodies(&e, &mesh).unwrap();
    bodies[0].mesh.check_closed().unwrap();
    crate::step::export_step(&e).unwrap();
    let text = crate::scad::to_scad(&e);
    assert_eq!(text.matches("polyhedron").count(), 1, "{text}");
    let mut printer = Settings::defaults().printer;
    printer.sketch_outlines = true;
    assert_eq!(
        printer.for_fabrication(&e).unwrap().features(),
        e.features()
    );
    // taking it away gives back the step that made it
    e.apply(Operation::RemoveFeature { id: id(2) }).unwrap();
    let remade = e.apply(Operation::RemoveFeature { id: id(1) }).unwrap();
    assert_eq!(remade, drafted(extrude(1, "plate", 5), 45));
    assert_eq!(undo, Operation::RemoveFeature { id: id(1) });
}

#[test]
fn a_drafted_pocket_narrows_to_its_floor_and_what_cannot_be_is_refused() {
    let mut e = square();
    e.apply(drafted(pocket(1, "plate", Some(2)), 45)).unwrap();
    // 20 x 20 at the mouth and 16 x 16 on the floor, 2 deep: 2 / 3 * (400 + 256 + 320) mm3
    near_thirds(e.features_volume_nm3().1, 1_952);
    let mesh = Settings::defaults().mesh;
    let bodies = crate::solid::bodies(&e, &mesh).unwrap();
    bodies[0].mesh.check_closed().unwrap();
    crate::step::export_step(&e).unwrap();
    assert!(crate::scad::to_scad(&e).contains("polyhedron"));
    // no floor, an angle beyond the range and a side that vanishes
    let mut f = square();
    refused(&mut f, drafted(pocket(2, "plate", None), 5));
    refused(&mut f, drafted(pocket(2, "plate", Some(3)), 5));
    refused(&mut f, drafted(extrude(2, "plate", 5), 70));
    refused(&mut f, drafted(extrude(2, "plate", 5), -5));
    let err = f.apply(drafted(extrude(2, "plate", 15), 45)).unwrap_err();
    assert_eq!(err.code(), "PHOENIX-CAD-036", "{err}");
}
