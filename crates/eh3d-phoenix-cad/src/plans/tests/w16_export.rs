// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/tests/w16_export.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of what the PDF and DXF files of a sheet carry: the patterns of the lines, the extents,
//! the layers that can be switched off and the title.

use super::*;
use crate::plans::scene::Scene;

/// A sketch view of the plate, which has a circle and its centre marks (a dash-dot layer).
fn plate_scene() -> Scene {
    let s = sheet();
    let sk = [plate()];
    let mut p = Plan::new(&s);
    let mut v = view(1, ViewKind::Sketch, false);
    v.source = Source::Sketch("plate".into());
    p.add_view(v, &s).unwrap();
    evaluate(
        &p,
        &Model {
            dag: None,
            sketches: &sk,
        },
        &cfg(),
        &s,
        Lang::En,
    )
    .unwrap()
    .scene
}

/// The value of the group `code` of the record of the DXF table that is named `name`.
fn after<'a>(dxf: &'a str, name: &str, code: &str) -> &'a str {
    let at = dxf.find(&format!("\n2\n{name}\n70\n0\n3\n")).unwrap();
    let rest = &dxf[at..];
    let at = rest.find(&format!("\n{code}\n")).unwrap() + code.len() + 2;
    rest[at..].lines().next().unwrap()
}

#[test]
fn the_pdf_writes_the_dot_of_the_centre_lines() {
    let pdf = String::from_utf8(out::to_pdf(&plate_scene(), "p")).unwrap();
    let four = pdf
        .lines()
        .any(|l| l.ends_with("] 0 d") && l.starts_with('[') && l.split(' ').count() == 6);
    assert!(four, "no pattern of four lengths");
}

#[test]
fn the_dxf_line_types_are_the_patterns_of_the_settings() {
    let scene = plate_scene();
    let dxf = out::to_dxf(&scene);
    assert_eq!(after(&dxf, "CONTINUOUS", "73"), "0");
    assert_eq!(after(&dxf, "DASHED", "73"), "2");
    assert_eq!(after(&dxf, "DASHDOT", "73"), "4");
    // the length of the pattern is the sum of its parts, and the gaps are negative
    let at = dxf.find("\n2\nDASHDOT\n70\n0\n").unwrap();
    let record = &dxf[at..at + dxf[at..].find("\n0\nENDTAB\n").unwrap()];
    let lines: Vec<&str> = record.lines().collect();
    let values: Vec<f64> = lines
        .windows(2)
        .filter(|w| w[0] == "49")
        .map(|w| w[1].parse().unwrap())
        .collect();
    assert_eq!(values.len(), 4);
    assert!(values[1] < 0.0 && values[3] < 0.0);
    let total: f64 = after(&dxf, "DASHDOT", "40").parse().unwrap();
    let sum: f64 = values.iter().map(|v| v.abs()).sum();
    assert!((total - sum).abs() < 1.0e-3, "{total} {sum}");
    // the dash of the settings is in tenths of the width of the thinnest line of the type
    let width = scene
        .layers
        .values()
        .filter(|(_, _, t)| *t == LineType::DashDot)
        .map(|(_, w, _)| *w)
        .min()
        .unwrap();
    let want = f64::from(scene.dash_dot.dash) * (width as f64 / 1000.0).max(0.25) / 10.0;
    assert!((values[0] - want).abs() < 1.0e-3, "{} {want}", values[0]);
}

#[test]
fn the_dxf_says_the_extents_of_the_paper() {
    let dxf = out::to_dxf(&plate_scene());
    assert!(dxf.contains("9\n$EXTMIN\n10\n0.000\n20\n0.000\n"));
    assert!(dxf.contains("9\n$EXTMAX\n10\n297.000\n20\n210.000\n"));
    assert!(dxf.contains("9\n$LIMMAX\n10\n297.000\n20\n210.000\n"));
}

#[test]
fn the_pdf_has_one_optional_content_group_for_each_layer() {
    let scene = plate_scene();
    let pdf = out::to_pdf(&scene, "p");
    assert!(crate::pdf::check(&pdf).is_some());
    let text = String::from_utf8(pdf).unwrap();
    assert!(text.starts_with("%PDF-1.5\n"));
    assert!(text.contains("/OCProperties << /OCGs ["));
    assert_eq!(text.matches("/Type /OCG").count(), scene.layers.len());
    assert_eq!(text.matches(" BDC\n").count(), scene.layers.len());
    assert_eq!(text.matches("EMC\n").count(), scene.layers.len());
    for name in scene.layers.keys() {
        assert!(
            text.contains(&format!("/Type /OCG /Name ({name})")),
            "{name}"
        );
    }
}

#[test]
fn a_title_with_other_letters_is_written_in_utf_16() {
    let pdf = out::to_pdf(&plate_scene(), "pl\u{e4}n \u{56f3}");
    assert!(crate::pdf::check(&pdf).is_some());
    assert!(pdf.is_ascii());
    let text = String::from_utf8(pdf).unwrap();
    assert!(
        text.contains("/Title <FEFF0070006C00E4006E002056F3>"),
        "title"
    );
    let plain = String::from_utf8(out::to_pdf(&plate_scene(), "a(1)")).unwrap();
    assert!(plain.contains("/Title (a\\(1\\))"));
}
