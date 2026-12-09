// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/tests/attrs_history.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the free attributes of the parts now that they live in the history: handing over what
//! an older drawing still holds, reading them for the bill and the title block, and the project
//! files of the version before.

use super::*;
use crate::plans::prim::Shape;
use crate::plans::scene::Evaluation;

/// How many times a text is drawn on the layer of the texts.
fn drawn(e: &Evaluation, text: &str) -> usize {
    e.scene
        .prims
        .iter()
        .filter(|p| p.layer == "TEXT")
        .filter(|p| matches!(&p.shape, Shape::Text { text: t, .. } if t == text))
        .count()
}

/// The project of the version before, as it was saved: a history of version 1 and a drawing of
/// version 2 that holds the attributes of the part.
const OLDER: &[u8] =
    include_bytes!("../../../tests/fixtures/drawing-2-with-attributes.phoenixproj");

fn older_node() -> Id {
    "018bcfe5-6800-7002-8000-000000000002"
        .parse::<Id>()
        .unwrap()
}

#[test]
fn a_drawing_that_still_holds_attributes_hands_them_over_to_the_history() {
    let s = sheet();
    let mut d = hollow("40 mm");
    let mut p = Plan::new(&s);
    p.set_attr(id(2), "partno", "A-100", &s).unwrap();
    p.set_attr(id(2), "finish", "anodised", &s).unwrap();
    // a parameter is a node of the history too
    p.set_attr(id(1), "note", "width", &s).unwrap();
    // a node that the history does not have
    p.set_attr(id(77), "gone", "x", &s).unwrap();
    assert_eq!(d.version(), 1);
    let m = p.hand_attrs_over(&mut d, &s).unwrap();
    assert_eq!(m, AttrMove { moved: 3, left: 1 });
    assert_eq!(d.version(), 2);
    assert_eq!(d.attr(id(2), "partno"), Some("A-100"));
    assert_eq!(d.attr(id(2), "finish"), Some("anodised"));
    assert_eq!(d.attr(id(1), "note"), Some("width"));
    // what could not go is still in the drawing, and only that
    assert_eq!(p.attr(id(77), "gone"), Some("x"));
    assert_eq!(p.attr(id(2), "partno"), None);
    assert_eq!(p.parts.len(), 1);
    assert!(p.to_bytes().starts_with(b"drawing 2\n"));
    // doing it again moves nothing
    let again = p.hand_attrs_over(&mut d, &s).unwrap();
    assert_eq!(again, AttrMove { moved: 0, left: 1 });
    // a drawing with nothing left to say about attributes is version 1 again
    p.remove_attr(id(77), "gone").unwrap();
    assert!(p.parts.is_empty());
    assert!(p.to_bytes().starts_with(b"drawing 1\n"));
}

#[test]
fn what_the_history_already_holds_wins_and_what_the_limits_refuse_stays_in_the_drawing() {
    let s = sheet();
    let mut d = hollow("40 mm");
    let mut p = Plan::new(&s);
    d.set_attr(id(3), "partno", "H-1", &s).unwrap();
    d.set_attr(id(3), "same", "x", &s).unwrap();
    p.set_attr(id(3), "partno", "D-1", &s).unwrap();
    p.set_attr(id(3), "same", "x", &s).unwrap();
    let m = p.hand_attrs_over(&mut d, &s).unwrap();
    // the equal one is in the history already and leaves the drawing; the other one stays there
    assert_eq!(m, AttrMove { moved: 1, left: 1 });
    assert_eq!(d.attr(id(3), "partno"), Some("H-1"));
    assert_eq!(p.attr(id(3), "partno"), Some("D-1"));
    assert_eq!(p.attr(id(3), "same"), None);
    // the limits of the settings are the ones of the sheet
    let tight = SheetSettings::with_user_config("[sheet]\nattr.max_per_node = 1\n").unwrap();
    let mut d2 = hollow("40 mm");
    let mut p2 = Plan::new(&s);
    p2.set_attr(id(2), "a", "1", &s).unwrap();
    p2.set_attr(id(2), "b", "1", &s).unwrap();
    let m = p2.hand_attrs_over(&mut d2, &tight).unwrap();
    assert_eq!(m, AttrMove { moved: 1, left: 1 });
    assert_eq!(d2.attr(id(2), "a"), Some("1"));
    assert_eq!(p2.attr(id(2), "b"), Some("1"));
}

#[test]
fn the_bill_and_the_title_block_read_the_attributes_of_the_history_and_of_an_older_drawing() {
    let user = "[sheet]\nbom.attr_columns = partno vendor\ntitleblock.from_attr = number:partno\ntitleblock.fields = title number\n";
    let s = SheetSettings::with_user_config(user).unwrap();
    let c = cfg();
    // in the history
    let mut d = plain_box();
    let mut p = Plan::new(&s);
    p.add_view(view(0, ViewKind::Front, false), &s).unwrap();
    d.set_attr(id(2), "partno", "A-100", &s).unwrap();
    let model = Model {
        dag: Some(&d),
        sketches: &[],
    };
    let e = evaluate(&p, &model, &c, &s, Lang::En).unwrap();
    assert!(e.is_clean(), "{:?}", e.issues);
    assert_eq!(e.bom[0].attrs, vec!["A-100".to_string(), String::new()]);
    assert_eq!(drawn(&e, "A-100"), 2);
    // still in an older drawing: the same bill and the same title block
    let mut older = Plan::new(&s);
    older.add_view(view(0, ViewKind::Front, false), &s).unwrap();
    older.set_attr(id(2), "partno", "A-200", &s).unwrap();
    let mut bare = plain_box();
    let model = Model {
        dag: Some(&bare),
        sketches: &[],
    };
    let before = evaluate(&older, &model, &c, &s, Lang::En).unwrap();
    assert_eq!(before.bom[0].attrs[0], "A-200");
    assert_eq!(drawn(&before, "A-200"), 2);
    // after the attributes are handed over nothing on the sheet changes
    older.hand_attrs_over(&mut bare, &s).unwrap();
    assert!(older.parts.is_empty());
    let model = Model {
        dag: Some(&bare),
        sketches: &[],
    };
    let after = evaluate(&older, &model, &c, &s, Lang::En).unwrap();
    assert_eq!(after.bom[0].attrs, before.bom[0].attrs);
    assert_eq!(drawn(&after, "A-200"), 2);
    // when both say something the history is the one that counts
    older.set_attr(id(2), "partno", "A-300", &s).unwrap();
    let model = Model {
        dag: Some(&bare),
        sketches: &[],
    };
    let both = evaluate(&older, &model, &c, &s, Lang::En).unwrap();
    assert_eq!(both.bom[0].attrs[0], "A-200");
}

#[test]
fn saving_the_panel_moves_the_attributes_of_the_older_project_to_the_history_without_losing_one() {
    let dir = temp_dir();
    let path = dir.join("older.phoenixproj");
    std::fs::write(&path, OLDER).unwrap();
    let node = older_node();
    // the file as the version before saved it
    let before = Document::from_bytes(OLDER, 1 << 24).unwrap();
    assert!(before
        .get("history")
        .unwrap()
        .data
        .starts_with(b"history 1\n"));
    assert!(before
        .get("drawing")
        .unwrap()
        .data
        .starts_with(b"drawing 2\n"));
    let mut st = PlanState::with_defaults();
    st.load(&path, Lang::En).unwrap();
    // read as it is: the sheet knows them before anything is moved
    assert_eq!(
        st.plan.as_ref().unwrap().attr(node, "partno"),
        Some("A-100")
    );
    st.save(Lang::En).unwrap();
    let after = Document::from_bytes(&std::fs::read(&path).unwrap(), 1 << 24).unwrap();
    // the history is version 2 with the attributes and the drawing has none
    let history = String::from_utf8(after.get("history").unwrap().data.clone()).unwrap();
    assert!(history.starts_with("history 2\n"), "{history}");
    assert!(
        history.contains("\nattr finish anodised\nattr partno A-100\n"),
        "{history}"
    );
    let drawing = String::from_utf8(after.get("drawing").unwrap().data.clone()).unwrap();
    assert!(drawing.starts_with("drawing 1\n"), "{drawing}");
    assert!(!drawing.contains("attr "), "{drawing}");
    let dag = after
        .history(HistorySettings::defaults(), &cfg())
        .unwrap()
        .unwrap();
    assert_eq!(dag.attr(node, "partno"), Some("A-100"));
    assert_eq!(dag.attr(node, "finish"), Some("anodised"));
    assert_eq!(
        after.plan(&sheet()).unwrap().unwrap().attr(node, "partno"),
        None
    );
    // opened again, the sheet takes them from the history, and a second save changes nothing
    let mut again = PlanState::with_defaults();
    again.load(&path, Lang::En).unwrap();
    let saved = std::fs::read(&path).unwrap();
    again.save(Lang::En).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_attribute_whose_node_is_gone_stays_in_the_drawing_when_the_rest_are_moved() {
    let s = sheet();
    let d = hollow("40 mm");
    let mut p = Plan::new(&s);
    p.set_attr(id(2), "partno", "A-1", &s).unwrap();
    p.set_attr(id(77), "orphan", "kept", &s).unwrap();
    let dir = temp_dir();
    let path = dir.join("orphan.phoenixproj");
    std::fs::write(&path, project_bytes(&d, Some(&p))).unwrap();
    let mut st = PlanState::with_defaults();
    st.load(&path, Lang::En).unwrap();
    st.save(Lang::En).unwrap();
    let after = Document::from_bytes(&std::fs::read(&path).unwrap(), 1 << 24).unwrap();
    let dag = after
        .history(HistorySettings::defaults(), &cfg())
        .unwrap()
        .unwrap();
    assert_eq!(dag.attr(id(2), "partno"), Some("A-1"));
    let plan = after.plan(&sheet()).unwrap().unwrap();
    assert_eq!(plan.attr(id(77), "orphan"), Some("kept"));
    assert_eq!(plan.attr(id(2), "partno"), None);
    assert!(after
        .get("drawing")
        .unwrap()
        .data
        .starts_with(b"drawing 2\n"));
    // a project that has a drawing and no history keeps everything the drawing holds
    let mut doc = Document::new();
    doc.set_plan(&p).unwrap();
    let alone = dir.join("alone.phoenixproj");
    std::fs::write(&alone, doc.to_bytes()).unwrap();
    let mut st = PlanState::with_defaults();
    st.load(&alone, Lang::En).unwrap();
    st.save(Lang::En).unwrap();
    let kept = Document::from_bytes(&std::fs::read(&alone).unwrap(), 1 << 24).unwrap();
    assert!(kept.get("history").is_none());
    let plan = kept.plan(&sheet()).unwrap().unwrap();
    assert_eq!(plan.attr(id(2), "partno"), Some("A-1"));
    assert_eq!(plan.attr(id(77), "orphan"), Some("kept"));
    let _ = std::fs::remove_dir_all(&dir);
}
