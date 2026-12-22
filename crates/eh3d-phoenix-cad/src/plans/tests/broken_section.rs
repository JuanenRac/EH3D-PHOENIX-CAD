// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/tests/broken_section.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the broken section as a view of the sheet: a cut made of several planes joined by
//! steps (the model, the file, the scene, the panel and the drawn outputs).

use super::*;
use crate::plans::model::MAX_CUT_STEPS;
use crate::plans::panel::{parse_cut_steps, FormAction, PlanForm, PlanState};
use crate::plans::prim::Shape;
use crate::plans::sectioning::clip_cut;

const MM: i64 = 1_000_000;

/// A front section of the hollow box seen from the top view: the plane at 2 mm (in front of the
/// cavity) up to 15 mm along `x`, then the plane at 10 mm (through the cavity).
fn broken(label: &str) -> View {
    let mut v = section_of(0, ViewKind::Front, 101, 2, label);
    if let Some(c) = v.section.as_mut() {
        c.steps.push(CutStep {
            from_nm: 15 * MM,
            at_nm: 10 * MM,
        });
    }
    v
}

fn sheet_with(v: View) -> Plan {
    let s = sheet();
    let mut p = Plan::new(&s);
    four_views(&mut p);
    p.add_view(v, &s).unwrap();
    p
}

#[test]
fn each_plane_keeps_its_stretch_and_the_faces_add_up() {
    let d = hollow("40 mm");
    let solid = d.result().unwrap();
    let cut = broken("A").section.unwrap();
    assert!(cut.is_broken());
    assert_eq!(cut.planes(), vec![(i64::MIN, 2 * MM), (15 * MM, 10 * MM)]);
    let (kept, faces) = clip_cut(solid, ViewKind::Front, &cut, &Limits::default()).unwrap();
    // 15 by 10 millimetres at the first plane, and at the second one 25 by 10 less the cavity
    // (5 by 6) that the plane goes through
    let area: i128 = faces
        .iter()
        .map(|((a, b), (c, e))| i128::from(c - a) * i128::from(e - b))
        .sum();
    assert_eq!(area, (15 * 10 + 25 * 10 - 5 * 6) * 1_000_000_000_000);
    // the half that stays is the one with y above each plane
    let (lo, hi) = kept.bounds().unwrap();
    assert_eq!((lo[1], hi[1]), (2 * MM, 20 * MM));
    // a plane that is not broken is the ordinary section
    let mut plain = cut.clone();
    plain.steps.clear();
    let (one, faces_one) = clip_cut(solid, ViewKind::Front, &plain, &Limits::default()).unwrap();
    assert_eq!(
        one,
        clip_solid(solid, ViewKind::Front, 2 * MM, &Limits::default()).unwrap()
    );
    assert_eq!(faces_one, cut_face(&one, ViewKind::Front, 2 * MM));
}

#[test]
fn the_view_is_hatched_and_the_line_has_a_step() {
    let d = hollow("40 mm");
    let p = sheet_with(broken("A"));
    let ev = run(&p, &d);
    assert!(ev.is_clean(), "{:?}", ev.issues);
    assert!(count_layer(&ev, "HATCH") > 5);
    assert!(has_text(&ev, "A-A"));
    // the letters at both ends of the line and the field of the title block
    let letters = ev
        .scene
        .prims
        .iter()
        .filter(|q| matches!(&q.shape, Shape::Text { text, .. } if text == "A"))
        .count();
    assert_eq!(letters, 3);
    // two chain lines, one for each plane, at different heights of the top view, that meet at the
    // coordinate where the second plane begins
    let lines: Vec<((i64, i64), (i64, i64))> = ev
        .scene
        .prims
        .iter()
        .filter_map(|q| match (&q.layer[..], &q.shape) {
            ("SECTION", Shape::Line { a, b }) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    let top = ev.views.iter().find(|v| v.name == "top").unwrap();
    let (n, dd) = (i64::from(ev.scale.0), i64::from(ev.scale.1));
    let s = sheet();
    assert_eq!(lines[0].0 .1, top.origin.1 + 2_000 * n / dd);
    assert_eq!(lines[1].0 .1, top.origin.1 + 10_000 * n / dd);
    assert_eq!(lines[0].1 .0, top.origin.0 + 15_000 * n / dd);
    assert_eq!(lines[1].0 .0, lines[0].1 .0);
    assert_eq!(lines[0].0 .0, top.origin.0 - s.section.overshoot_um);
    assert_eq!(
        lines[1].1 .0,
        top.origin.0 + top.size.0 + s.section.overshoot_um
    );
    // the same sheet gives the same list
    assert_eq!(ev.scene, run(&p, &d).scene);
    // a broken line cannot be dragged: it is not offered to the pointer
    assert!(ev.cuts.is_empty());
}

#[test]
fn the_section_view_shows_both_stretches() {
    // the picture of the section is wider than the first stretch alone: the second plane adds the
    // material from 15 mm on, with the cavity that the second plane goes through
    let d = hollow("40 mm");
    let broken_ev = run(&sheet_with(broken("A")), &d);
    let straight_ev = run(&sheet_with(section_of(0, ViewKind::Front, 101, 2, "A")), &d);
    let width = |e: &Evaluation| e.views.iter().find(|v| v.name == "A").unwrap().picture;
    assert_eq!(width(&broken_ev), width(&straight_ev));
    assert_ne!(
        count_layer(&broken_ev, "HATCH"),
        count_layer(&straight_ev, "HATCH")
    );
    assert_ne!(broken_ev.scene, straight_ev.scene);
}

#[test]
fn the_file_keeps_the_steps_and_an_old_file_reads_the_same() {
    let s = sheet();
    let p = sheet_with(broken("A"));
    let bytes = p.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("section "), "{text}");
    assert!(text.contains(&format!("\ncutstep {} {}\n", 15 * MM, 10 * MM)));
    let back = Plan::from_bytes(&bytes, &s).unwrap();
    assert_eq!(back, p);
    assert_eq!(back.to_bytes(), bytes);
    // a sheet whose sections are not broken is written without the new line and reads as before
    let plain = sheet_with(section_of(0, ViewKind::Front, 101, 2, "A"));
    let old = plain.to_bytes();
    assert!(!String::from_utf8(old.clone()).unwrap().contains("cutstep"));
    let back = Plan::from_bytes(&old, &s).unwrap();
    assert!(!back
        .views
        .last()
        .unwrap()
        .section
        .as_ref()
        .unwrap()
        .is_broken());
    assert_eq!(back, plain);
    // the line comes after the section line of its view, and has two numbers
    let lone = text.replace("\nsection ", "\nx-section ");
    assert!(Plan::from_bytes(lone.as_bytes(), &s).is_err());
    let one = text.replace(
        &format!("cutstep {} {}", 15 * MM, 10 * MM),
        "cutstep 15000000",
    );
    assert!(Plan::from_bytes(one.as_bytes(), &s).is_err());
    let word = text.replace(&format!("cutstep {} ", 15 * MM), "cutstep ten ");
    assert!(Plan::from_bytes(word.as_bytes(), &s).is_err());
}

#[test]
fn a_broken_cut_that_does_not_fit_the_views_is_refused() {
    let s = sheet();
    let mut p = Plan::new(&s);
    four_views(&mut p);
    // the right view (parent 102) shows y and z: it does not show the axis along which the planes
    // of a front section follow each other
    let mut v = broken("A");
    v.section.as_mut().unwrap().parent = id(102);
    assert_eq!(code(p.add_view(v, &s).unwrap_err()), "PHOENIX-CAD-059");
    // the planes begin at growing coordinates
    let mut v = broken("A");
    v.section.as_mut().unwrap().steps.push(CutStep {
        from_nm: 15 * MM,
        at_nm: 5 * MM,
    });
    assert_eq!(code(p.add_view(v, &s).unwrap_err()), "PHOENIX-CAD-059");
    // not too many planes
    let mut v = broken("A");
    {
        let c = v.section.as_mut().unwrap();
        c.steps.clear();
        for k in 0..=MAX_CUT_STEPS {
            c.steps.push(CutStep {
                from_nm: (k as i64 + 1) * MM,
                at_nm: 3 * MM,
            });
        }
    }
    assert_eq!(code(p.add_view(v, &s).unwrap_err()), "PHOENIX-CAD-059");
    // the right section of the top view follows y; the top section of the front view follows x
    let mut right = section_of(1, ViewKind::Right, 101, 10, "B");
    right.section.as_mut().unwrap().steps.push(CutStep {
        from_nm: 8 * MM,
        at_nm: 30 * MM,
    });
    p.add_view(right, &s).unwrap();
    let mut top = section_of(2, ViewKind::Top, 100, 5, "C");
    top.section.as_mut().unwrap().steps.push(CutStep {
        from_nm: 20 * MM,
        at_nm: 8 * MM,
    });
    p.add_view(top, &s).unwrap();
    let ev = run(&p, &hollow("40 mm"));
    assert!(ev.is_clean(), "{:?}", ev.issues);
}

#[test]
fn moving_a_broken_cut_moves_every_plane() {
    let s = sheet();
    let mut p = sheet_with(broken("A"));
    let view = p.views.last().unwrap().id;
    p.move_cut(view, 4 * MM, &s).unwrap();
    let cut = p.view(view).unwrap().section.clone().unwrap();
    assert_eq!(cut.at_nm, 4 * MM);
    assert_eq!(cut.steps[0].at_nm, 12 * MM);
    assert_eq!(cut.steps[0].from_nm, 15 * MM);
}

#[test]
fn the_panel_adds_a_broken_section_from_the_form() {
    let d = hollow("40 mm");
    let mut st = PlanState::with_defaults();
    st.load_bytes(&project_bytes(&d, None), None, Lang::En)
        .unwrap();
    st.create_sheet(Lang::En).unwrap();
    // the second view of a new sheet is the top, which can carry the cut of a front view
    let mut form = PlanForm {
        view: 1,
        position: "2".into(),
        steps: "15:10".into(),
        ..PlanForm::default()
    };
    let said = form
        .apply(&mut st, FormAction::BrokenSection, Lang::En)
        .unwrap();
    assert!(said.text.contains("A-A"), "{}", said.text);
    let cut = st
        .plan
        .as_ref()
        .unwrap()
        .views
        .last()
        .unwrap()
        .section
        .clone()
        .unwrap();
    assert_eq!((cut.at_nm, cut.steps.len()), (2 * MM, 1));
    assert!(st.eval.as_ref().unwrap().is_clean());
    assert!(st.dirty);
    // the steps are typed as FROM:POSITION apart by semicolons
    assert_eq!(
        parse_cut_steps(" 15:10 ; 25 mm : 4 mm ").unwrap(),
        vec![
            CutStep {
                from_nm: 15 * MM,
                at_nm: 10 * MM
            },
            CutStep {
                from_nm: 25 * MM,
                at_nm: 4 * MM
            }
        ]
    );
    for bad in ["", " ; ", "15", "15:ten", "x:1"] {
        assert!(parse_cut_steps(bad).is_err(), "{bad:?}");
        let mut f = PlanForm {
            view: 1,
            position: "2".into(),
            steps: bad.into(),
            ..PlanForm::default()
        };
        assert!(f
            .apply(&mut st, FormAction::BrokenSection, Lang::En)
            .is_err());
    }
    // the ordinary button still makes an ordinary section
    let mut plain = PlanForm {
        view: 1,
        position: "3".into(),
        steps: "15:10".into(),
        ..PlanForm::default()
    };
    plain.apply(&mut st, FormAction::Section, Lang::En).unwrap();
    let last = st.plan.as_ref().unwrap().views.last().unwrap().clone();
    assert!(!last.section.unwrap().is_broken());
}

#[test]
fn the_drawn_outputs_carry_the_line_and_the_hatching() {
    let d = hollow("40 mm");
    let p = sheet_with(broken("A"));
    let ev = run(&p, &d);
    let plain = run(&sheet_with(section_of(0, ViewKind::Front, 101, 2, "A")), &d);
    // SVG: the same bytes for the same sheet, the layers of the line and the hatching
    let svg = out::to_svg(&ev.scene, "p");
    assert_eq!(svg, out::to_svg(&run(&p, &d).scene, "p"));
    assert!(svg.contains("layer-SECTION") && svg.contains("layer-HATCH"));
    assert_ne!(svg, out::to_svg(&plain.scene, "p"));
    // DXF: lines on the layer of the cut and on the one of the hatching
    let dxf = out::to_dxf(&ev.scene);
    assert!(dxf.ends_with("0\nEOF\n"));
    assert!(dxf.contains("\nSECTION\n") && dxf.contains("\nHATCH\n"));
    assert_ne!(dxf, out::to_dxf(&plain.scene));
    // PDF: a well formed page, the same bytes every time
    let pdf = out::to_pdf(&ev.scene, "p");
    assert!(crate::pdf::check(&pdf).is_some());
    assert_eq!(pdf, out::to_pdf(&run(&p, &d).scene, "p"));
    assert_ne!(pdf, out::to_pdf(&plain.scene, "p"));
}

#[test]
fn the_new_words_of_the_panel_have_their_eight_texts() {
    use crate::lang::Msg;
    for m in [Msg::PlAddBrokenSection, Msg::PlSteps, Msg::PlAddDimsAll] {
        let en = m.tr(Lang::En);
        for l in Lang::ALL {
            assert!(!m.tr(l).trim().is_empty());
        }
        assert_ne!(m.tr(Lang::Ja), en);
        assert_ne!(m.tr(Lang::Zh), en);
        assert_ne!(m.tr(Lang::Es), en);
    }
}

#[test]
fn the_whole_sheet_is_dimensioned_in_one_pass() {
    let d = hollow("40 mm");
    let mut st = PlanState::with_defaults();
    st.load_bytes(&project_bytes(&d, None), None, Lang::En)
        .unwrap();
    st.create_sheet(Lang::En).unwrap();
    // the front, top and right views get their two overall sizes; the isometric one gets none
    let mut form = PlanForm::default();
    let said = form.apply(&mut st, FormAction::DimsAll, Lang::En).unwrap();
    assert!(said.text.contains('6'), "{}", said.text);
    let plan = st.plan.as_ref().unwrap();
    assert_eq!(plan.dims.len(), 6);
    assert!(st.eval.as_ref().unwrap().is_clean());
    // a second pass finds every view dimensioned already and adds nothing
    assert_eq!(st.add_sheet_dims(Lang::En).unwrap(), 0);
    assert_eq!(st.plan.as_ref().unwrap().dims.len(), 6);
    // a sheet that does not exist is refused
    let mut empty = PlanState::with_defaults();
    assert!(empty.add_sheet_dims(Lang::En).is_err());
}
