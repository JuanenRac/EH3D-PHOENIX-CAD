// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/tests/sheet_kept.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of a sheet kept from the panel while the window holds the same project: the next save of
//! the project must not put the older document back.

use std::path::Path;

use super::*;
use crate::uiconfig::UiSettings;
use crate::window::{Status, Window};

/// A window on a plain project that has a box, a history of features and, maybe, a sheet.
fn window_on(path: &Path, sheet_before: Option<&Plan>) -> Window {
    let mut w =
        Window::new(Lang::En, Settings::defaults(), UiSettings::defaults()).expect("a window");
    assert!(w.save_to(path));
    let mut doc = Document::from_bytes(&std::fs::read(path).unwrap(), 1 << 24).unwrap();
    doc.set_history(&hollow("40 mm")).unwrap();
    if let Some(p) = sheet_before {
        doc.set_plan(p).unwrap();
    }
    std::fs::write(path, doc.to_bytes()).unwrap();
    assert!(w.open(path), "{:?}", w.status);
    w
}

fn read(path: &Path) -> Document {
    Document::from_bytes(&std::fs::read(path).unwrap(), 1 << 24).unwrap()
}

#[test]
fn saving_the_project_after_keeping_the_sheet_leaves_the_sheet_in_it() {
    let s = sheet();
    let dir = temp_dir();
    let path = dir.join("kept.phoenixproj");
    let mut w = window_on(&path, None);
    let mut st = PlanState::with_defaults();
    st.load(&path, Lang::En).unwrap();
    st.create_sheet(Lang::En).unwrap();
    w.keep_sheet(&mut st).unwrap();
    assert!(w.save(), "{:?}", w.status);
    assert!(matches!(&w.status, Status::Done(..)));
    assert_eq!(read(&path).plan(&s).unwrap(), st.plan);
    // a change of a sheet that was already there is kept too, also under another name
    st.add_revision("A", "first issue", "me", Lang::En).unwrap();
    w.keep_sheet(&mut st).unwrap();
    assert!(w.save(), "{:?}", w.status);
    assert_eq!(read(&path).plan(&s).unwrap(), st.plan);
    let other = dir.join("other.phoenixproj");
    assert!(w.save_to(&other), "{:?}", w.status);
    assert_eq!(read(&other).plan(&s).unwrap(), st.plan);
}

#[test]
fn saving_the_project_after_keeping_the_sheet_leaves_the_attributes_in_the_history() {
    let s = sheet();
    let mut old = Plan::new(&s);
    old.set_attr(id(2), "partno", "A-100", &s).unwrap();
    let dir = temp_dir();
    let path = dir.join("attrs.phoenixproj");
    let mut w = window_on(&path, Some(&old));
    let mut st = PlanState::with_defaults();
    st.load(&path, Lang::En).unwrap();
    w.keep_sheet(&mut st).unwrap();
    assert!(w.save(), "{:?}", w.status);
    let after = read(&path);
    let dag = after
        .history(HistorySettings::defaults(), &cfg())
        .unwrap()
        .unwrap();
    assert_eq!(dag.attr(id(2), "partno"), Some("A-100"));
    assert_eq!(after.plan(&s).unwrap(), st.plan);
}
