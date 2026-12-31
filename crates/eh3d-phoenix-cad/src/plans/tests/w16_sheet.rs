// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/tests/w16_sheet.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the stacks of tolerances, the half sections and the marks of the symbols on a sheet.

use super::*;
use crate::plans::model::{StackLink, StackRec, Tol};
use crate::plans::panel::{FormAction, PlanForm, PlanState};
use crate::plans::prim::Shape;
use crate::symbols::{Contour, Lay, Machining, Marks, Weld};

const MM: i64 = 1_000_000;

/// The four views with the width of the box (`width`, +-0.1) and of its cavity (`hole`, +-0.05).
fn toleranced() -> Plan {
    let s = sheet();
    let mut p = Plan::new(&s);
    four_views(&mut p);
    for (n, name, node, tol) in [(0, "width", 2, 100_000), (1, "hole", 3, 50_000)] {
        let mut d = dim(
            n,
            DimKind::Linear,
            vec![
                face(node, Axis::X, Side::Min),
                face(node, Axis::X, Side::Max),
            ],
            id(100),
        );
        d.name = name.to_string();
        d.tol = Some(Tol::Dev {
            upper_nm: tol,
            lower_nm: -tol,
        });
        p.add_dim(d, &s).unwrap();
    }
    p
}

fn loaded(d: &FeatureDag, p: &Plan) -> PlanState {
    let mut st = PlanState::with_defaults();
    st.load_bytes(&project_bytes(d, Some(p)), None, Lang::En)
        .unwrap();
    st
}

fn gap(min_nm: Option<i64>) -> StackRec {
    StackRec {
        id: id(300),
        name: "Gap".to_string(),
        links: vec![
            StackLink {
                dim: id(200),
                minus: false,
            },
            StackLink {
                dim: id(201),
                minus: true,
            },
        ],
        min_nm,
        max_nm: None,
        extra: Vec::new(),
    }
}

#[test]
fn a_stack_follows_the_model_and_is_written_as_a_table() {
    let s = sheet();
    let mut p = toleranced();
    p.add_stack(gap(Some(29 * MM)), &s).unwrap();
    for (w, nominal) in [("40 mm", 30.0), ("50 mm", 40.0)] {
        let ev = run(&p, &hollow(w));
        assert!(ev.is_clean(), "{:?}", ev.issues);
        let g = ev.stacks[0].stack.as_ref().unwrap();
        assert!((g.nominal - nominal).abs() < 1.0e-9, "{}", g.nominal);
        assert!((g.worst_min - (nominal - 0.15)).abs() < 1.0e-9);
        assert!((g.worst_max - (nominal + 0.15)).abs() < 1.0e-9);
        // two links, three rows of results and the verdict
        assert_eq!(ev.stacks[0].rows.len(), 6);
        let svg = out::to_svg(&ev.scene, "p");
        assert!(svg.contains(">Gap<") && svg.contains("+ width"), "{svg}");
    }
    let bytes = p.to_bytes();
    assert_eq!(Plan::from_bytes(&bytes, &s).unwrap(), p);
    assert!(String::from_utf8(bytes)
        .unwrap()
        .contains("required 29000000 -\n"));
}

#[test]
fn a_gap_that_is_not_met_and_a_link_that_cannot_be_read_are_problems() {
    let s = sheet();
    let d = hollow("40 mm");
    // the worst case goes down to 29.85 mm
    let mut p = toleranced();
    p.add_stack(gap(Some(29_900_000)), &s).unwrap();
    let ev = run(&p, &d);
    assert_eq!(ev.issues.len(), 1);
    assert_eq!(ev.issues[0].code, "PHOENIX-CAD-058");
    assert_eq!(ev.issues[0].subject, "stack Gap");
    // a dimension without a tolerance, and one that is not on the sheet
    let mut bare = toleranced();
    bare.dims[1].tol = None;
    let mut lost = gap(None);
    lost.links[1].dim = id(999);
    bare.add_stack(gap(None), &s).unwrap();
    let ev = run(&bare, &d);
    assert!(
        ev.issues[0].detail.contains("no tolerance"),
        "{:?}",
        ev.issues
    );
    assert!(ev.stacks[0].stack.is_none() && ev.stacks[0].rows.is_empty());
    let mut p = toleranced();
    p.add_stack(lost, &s).unwrap();
    assert!(run(&p, &d).issues[0].detail.contains("not on the sheet"));
    // what the file refuses
    let mut empty = gap(None);
    empty.links.clear();
    assert!(toleranced().add_stack(empty, &s).is_err());
    let mut turned = gap(Some(2));
    turned.max_nm = Some(1);
    assert!(toleranced().add_stack(turned, &s).is_err());
    let mut twice = toleranced();
    twice.add_stack(gap(None), &s).unwrap();
    assert!(twice.add_stack(gap(None), &s).is_err());
    assert!(twice.remove_stack(id(300)).is_ok() && twice.remove_stack(id(300)).is_err());
}

#[test]
fn the_panel_adds_a_stack_from_the_names_of_the_dimensions() {
    let d = hollow("40 mm");
    let mut st = loaded(&d, &toleranced());
    let mut form = PlanForm {
        text: "Gap: +width; -hole; min=29; max=31".into(),
        ..PlanForm::default()
    };
    form.apply(&mut st, FormAction::Stack, Lang::En).unwrap();
    let t = &st.plan.as_ref().unwrap().stacks[0];
    assert_eq!((t.min_nm, t.max_nm), (Some(29 * MM), Some(31 * MM)));
    assert!(st.eval.as_ref().unwrap().is_clean());
    for bad in ["no colon", "G: +nothing", "G:", "G: +width; min=x"] {
        assert!(st.add_stack_table(bad, Lang::En).is_err(), "{bad}");
    }
    assert_eq!(st.plan.as_ref().unwrap().stacks.len(), 1);
}

fn half(at_mm: i64, from_mm: i64) -> View {
    let mut v = section_of(0, ViewKind::Front, 101, at_mm, "A");
    if let Some(c) = v.section.as_mut() {
        c.half_nm = Some(from_mm * MM);
    }
    v
}

fn with_view(v: View) -> Plan {
    let s = sheet();
    let mut p = Plan::new(&s);
    four_views(&mut p);
    p.add_view(v, &s).unwrap();
    p
}

#[test]
fn a_half_section_hatches_one_half_and_has_a_centre_line_and_no_cut_line() {
    let s = sheet();
    let d = hollow("40 mm");
    let p = with_view(half(10, 15));
    let ev = run(&p, &d);
    assert!(ev.is_clean(), "{:?}", ev.issues);
    let r = ev.views.last().unwrap();
    assert_eq!(r.picture, ((0, 0), (40 * MM, 10 * MM)));
    // the hidden lines of the cavity stay only in the half seen from outside
    let split = r.origin.0 + 15_000;
    let mut centre = 0;
    for prim in &ev.scene.prims {
        let Shape::Line { a, b } = prim.shape else {
            continue;
        };
        let inside = |x: i64, y: i64| {
            x >= r.origin.0
                && x <= r.origin.0 + r.size.0
                && y >= r.origin.1
                && y <= r.origin.1 + r.size.1
        };
        if !inside(a.0, a.1) || !inside(b.0, b.1) {
            continue;
        }
        match prim.layer.as_str() {
            "HIDDEN" => assert!(a.0 <= split && b.0 <= split),
            "HATCH" => assert!(a.0 >= split && b.0 >= split),
            "CENTER" => {
                assert_eq!((a.0, b.0), (split, split));
                centre += 1;
            }
            _ => {}
        }
    }
    assert_eq!(centre, 1);
    assert!(!ev.scene.prims.iter().any(|p| p.layer == "SECTION"));
    assert!(!out::to_svg(&ev.scene, "p").contains(">A-A<"));
    let bytes = p.to_bytes();
    assert!(String::from_utf8(bytes.clone())
        .unwrap()
        .contains("half 15000000\n"));
    assert_eq!(Plan::from_bytes(&bytes, &s).unwrap(), p);
}

#[test]
fn what_a_half_section_cannot_be() {
    let s = sheet();
    let d = hollow("40 mm");
    for outside in [0, 40, 100] {
        let ev = run(&with_view(half(10, outside)), &d);
        assert_eq!(ev.issues[0].code, "PHOENIX-CAD-059", "{outside}");
    }
    let mut stepped = half(10, 15);
    if let Some(c) = stepped.section.as_mut() {
        c.steps.push(CutStep {
            from_nm: 20 * MM,
            at_nm: 5 * MM,
        });
    }
    let mut p = Plan::new(&s);
    four_views(&mut p);
    assert!(p.add_view(stepped, &s).is_err());
}

#[test]
fn the_panel_adds_a_half_section_from_the_middle_or_from_a_coordinate() {
    let d = hollow("40 mm");
    for (typed, want) in [("", 20 * MM), ("12.5", 12_500_000)] {
        let mut st = loaded(&d, &with_view(half(10, 15)));
        let mut form = PlanForm {
            view: 1,
            position: "10".into(),
            steps: typed.into(),
            ..PlanForm::default()
        };
        form.apply(&mut st, FormAction::HalfSection, Lang::En)
            .unwrap();
        let v = st.plan.as_ref().unwrap().views.last().unwrap();
        assert_eq!(v.section.as_ref().unwrap().half_nm, Some(want));
        assert!(st.eval.as_ref().unwrap().is_clean());
    }
}

#[test]
fn the_panel_fills_the_title_block_a_part_a_balloon_and_a_tolerance() {
    let d = hollow("40 mm");
    let mut st = loaded(&d, &toleranced());
    let mut form = PlanForm::default();
    for (typed, action) in [
        ("title=Bracket", FormAction::Field),
        ("body: steel; Frame", FormAction::Part),
        ("body", FormAction::Balloon),
        ("width: +0.2 -0.1", FormAction::Tolerance),
        ("hole:", FormAction::Tolerance),
    ] {
        form.text = typed.into();
        form.apply(&mut st, action, Lang::En).unwrap();
        assert!(form.text.is_empty());
    }
    let plan = st.plan.as_ref().unwrap();
    assert_eq!(
        plan.fields.get("title").map(String::as_str),
        Some("Bracket")
    );
    let part = &plan.parts[&id(4)];
    assert_eq!(part.material.as_deref(), Some("steel"));
    assert_eq!(part.description.as_deref(), Some("Frame"));
    assert_eq!(plan.balloons.len(), 1);
    assert_eq!(plan.balloons[0].part, id(4));
    assert_eq!(
        plan.dims[0].tol,
        Some(Tol::Dev {
            upper_nm: 200_000,
            lower_nm: -100_000,
        })
    );
    assert_eq!(plan.dims[1].tol, None);
    // what is not there is refused and nothing changes
    let before = st.plan.clone();
    for (typed, action) in [
        ("nobody", FormAction::Balloon),
        ("nothing: H7", FormAction::Tolerance),
        ("width: 1 2 3", FormAction::Tolerance),
        ("no equals sign", FormAction::Field),
    ] {
        form.text = typed.into();
        assert!(form.apply(&mut st, action, Lang::En).is_err(), "{typed}");
    }
    assert_eq!(st.plan, before);
}

#[test]
fn a_half_section_that_cannot_be_made_adds_nothing() {
    let d = hollow("40 mm");
    let mut st = loaded(&d, &with_view(half(10, 15)));
    let before = st.plan.clone();
    let mut form = PlanForm {
        view: 1,
        position: "1000".into(),
        ..PlanForm::default()
    };
    assert!(form
        .apply(&mut st, FormAction::HalfSection, Lang::En)
        .is_err());
    assert_eq!(st.plan, before);
    assert!(!st.dirty);
}

#[test]
fn two_stacks_cannot_share_an_identity() {
    let s = sheet();
    let mut p = Plan::new(&s);
    for _ in 0..2 {
        p.stacks.push(gap(None));
    }
    let e = p.validate(&s).unwrap_err();
    assert!(e.to_string().contains("used twice"), "{e}");
}

#[test]
fn the_marks_of_a_symbol_are_kept_in_the_sheet_and_drawn() {
    let s = sheet();
    let d = hollow("40 mm");
    let note = |n: u16, symbol: Option<SheetSymbol>, marks: Marks| crate::plans::model::Note {
        id: id(400 + n),
        text: "4".to_string(),
        anchor: NoteAnchor::View {
            view: id(100),
            u_nm: 0,
            v_nm: 0,
        },
        at: (60_000 + i64::from(n) * 30_000, 150_000),
        centre: false,
        symbol,
        marks,
        layer: "NOTE".to_string(),
        extra: Vec::new(),
    };
    let weld = Some(SheetSymbol::Weld {
        kind: Weld::Bevel,
        other_side: false,
        all_around: false,
        field: false,
    });
    let rough = Some(SheetSymbol::Roughness(Machining::Required));
    let mut p = Plan::new(&s);
    four_views(&mut p);
    let plain = {
        let mut q = p.clone();
        q.add_note(note(0, weld, Marks::default()), &s).unwrap();
        q.add_note(note(1, rough, Marks::default()), &s).unwrap();
        run(&q, &d).scene.prims.len()
    };
    let welded = Marks {
        both: true,
        contour: Some(Contour::Convex),
        tail: "111".to_string(),
        ..Marks::default()
    };
    let turned = Marks {
        lay: Some(Lay::Crossed),
        around: true,
        allowance: "0.5".to_string(),
        ..Marks::default()
    };
    p.add_note(note(0, weld, welded.clone()), &s).unwrap();
    p.add_note(note(1, rough, turned.clone()), &s).unwrap();
    let ev = run(&p, &d);
    assert!(ev.is_clean(), "{:?}", ev.issues);
    assert!(ev.scene.prims.len() > plain + 8);
    let svg = out::to_svg(&ev.scene, "p");
    assert!(svg.contains(">111<") && svg.contains(">0.5<"));
    let bytes = p.to_bytes();
    assert_eq!(Plan::from_bytes(&bytes, &s).unwrap(), p);
    // a mark needs a symbol of its kind, and a text one line
    for (symbol, marks) in [(None, welded.clone()), (weld, turned), (rough, welded)] {
        let mut q = Plan::new(&s);
        four_views(&mut q);
        assert!(q.add_note(note(0, symbol, marks), &s).is_err());
    }
    let long = Marks {
        tail: "a\nb".to_string(),
        ..Marks::default()
    };
    assert!(p.clone().add_note(note(2, weld, long), &s).is_err());
}
