// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/featuredag/tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use super::*;

/// One cubic millimetre in cubic nanometres.
const MM3: i128 = 1_000_000_000_000_000_000;

fn id(n: u16) -> Id {
    Id::from_parts(1_700_000_000_000, n, u64::from(n) * 7919 + 1).unwrap()
}

fn cfg() -> Settings {
    Settings::defaults()
}

fn dag() -> FeatureDag {
    FeatureDag::new(HistorySettings::defaults())
}

/// A plate with a square hole through it, from three parameters: ids 1 to 3 are the parameters,
/// 10 the plate, 11 the hole, 12 the plate with the hole.
fn plate() -> FeatureDag {
    let c = cfg();
    let mut d = dag();
    d.add_parameter(id(1), "width", "40 mm", &c).unwrap();
    d.add_parameter(id(2), "thick", "5 mm", &c).unwrap();
    d.add_parameter(id(3), "drill", "8 mm", &c).unwrap();
    d.add_feature(
        id(10),
        "plate",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "width"),
            ("sy", "width"),
            ("sz", "thick"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(11),
        "hole",
        Op::Box,
        &[],
        &[
            ("x", "width / 2 - drill / 2"),
            ("y", "width / 2 - drill / 2"),
            ("z", "0 mm"),
            ("sx", "drill"),
            ("sy", "drill"),
            ("sz", "thick"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(12),
        "drilled",
        Op::Difference,
        &[id(10), id(11)],
        &[],
        &c,
    )
    .unwrap();
    d.set_tip(Some(id(12)), &c).unwrap();
    d
}

#[test]
fn a_plate_with_a_hole_is_built_from_its_parameters() {
    let c = cfg();
    let mut d = plate();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    assert_eq!((r.computed(), r.reused()), (6, 0));
    let drilled = d.result().unwrap();
    assert_eq!(drilled.volume_nm3(), (40 * 40 * 5 - 8 * 8 * 5) * MM3);
    assert!(!drilled.contains([20_000_000, 20_000_000, 1_000_000]));
    assert!(drilled.contains([2_000_000, 2_000_000, 1_000_000]));
    assert_eq!(
        d.value("width").unwrap().to_length(0).unwrap().get(),
        40_000_000
    );
    assert!(d.solid(id(10)).is_some() && d.value("plate").is_none());
}

#[test]
fn a_second_rebuild_changes_nothing_and_an_edit_builds_only_what_it_touches() {
    let c = cfg();
    let mut d = plate();
    d.rebuild(&c).unwrap();
    let again = d.rebuild(&c).unwrap();
    assert_eq!((again.computed(), again.reused()), (0, 6));
    // the drill: the parameter, the hole and the plate with the hole; the plate is not touched
    d.set_expression(id(3), None, "10 mm", &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!((r.computed(), r.reused()), (3, 3), "{r:?}");
    assert_eq!(r.report(id(10)).unwrap().state, BuildState::Reused);
    assert_eq!(r.report(id(11)).unwrap().state, BuildState::Computed);
    assert_eq!(
        d.result().unwrap().volume_nm3(),
        (40 * 40 * 5 - 10 * 10 * 5) * MM3
    );
    // the width reaches the plate, the hole and the result, but not the other parameters
    d.set_expression(id(1), None, "50 mm", &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!((r.computed(), r.reused()), (4, 2), "{r:?}");
    assert_eq!(r.report(id(2)).unwrap().state, BuildState::Reused);
    // a parameter of a feature
    d.set_expression(id(10), Some("sz"), "6 mm", &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!((r.computed(), r.reused()), (2, 4), "{r:?}");
}

#[test]
fn what_depends_on_a_node_is_found() {
    let c = cfg();
    let d = plate();
    assert_eq!(d.dependents_of(id(3), &c).unwrap(), vec![id(11)]);
    assert_eq!(d.dependents_of(id(10), &c).unwrap(), vec![id(12)]);
    assert_eq!(
        d.affected_by(id(3), &c).unwrap(),
        vec![id(3), id(11), id(12)]
    );
    assert_eq!(d.affected_by(id(12), &c).unwrap(), vec![id(12)]);
    assert!(d.dependents_of(id(99), &c).is_err());
    assert!(d.affected_by(id(99), &c).is_err());
}

#[test]
fn a_parameter_that_depends_on_itself_is_a_cycle_and_the_history_stays_as_it_was() {
    let c = cfg();
    let mut d = plate();
    d.add_parameter(id(4), "second", "1 mm", &c).unwrap();
    d.add_parameter(id(5), "first", "second + 1 mm", &c)
        .unwrap();
    let before = d.to_bytes();
    let e = d
        .set_expression(id(4), None, "first + 1 mm", &c)
        .unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-013", "{e}");
    assert_eq!(d.to_bytes(), before);
    let e = d.set_expression(id(4), None, "second", &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-013", "{e}");
    assert_eq!(d.to_bytes(), before);
    assert!(d.rebuild(&c).unwrap().is_clean());
}

#[test]
fn features_that_would_depend_on_themselves_are_refused_too() {
    let c = cfg();
    let mut d = plate();
    // the plate would take the plate with the hole, which takes the plate
    let e = d.set_inputs(id(12), &[id(12), id(11)], &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-013");
    d.add_feature(id(13), "top", Op::Union, &[id(12), id(10)], &[], &c)
        .unwrap();
    let before = d.to_bytes();
    let e = d.set_inputs(id(12), &[id(13), id(11)], &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-013");
    assert_eq!(d.to_bytes(), before);
    // an input of the wrong number, one that is not there and one that is a parameter
    for inputs in [vec![id(10)], vec![id(10), id(77)], vec![id(10), id(1)]] {
        let e = d.set_inputs(id(12), &inputs, &c).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-051", "{inputs:?}");
        assert_eq!(d.to_bytes(), before);
    }
}

#[test]
fn the_order_is_the_same_whatever_the_order_the_nodes_were_added_in() {
    let c = cfg();
    let a = plate();
    // the same nodes, features first where that can be done
    let mut b = dag();
    for n in a.nodes().values() {
        if matches!(n.kind, Kind::Parameter { .. }) {
            if let Kind::Parameter { expr } = &n.kind {
                b.add_parameter(n.id, &n.name, expr, &c).unwrap();
            }
        }
    }
    let mut features: Vec<&Node> = a
        .nodes()
        .values()
        .filter(|n| matches!(n.kind, Kind::Feature { .. }))
        .collect();
    features.reverse();
    // the plate with the hole needs its inputs first
    features.sort_by_key(|n| match &n.kind {
        Kind::Feature { inputs, .. } => inputs.len(),
        Kind::Parameter { .. } => 0,
    });
    for n in features {
        if let Kind::Feature {
            op, inputs, params, ..
        } = &n.kind
        {
            let p: Vec<(&str, &str)> = params
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            b.add_feature(n.id, &n.name, *op, inputs, &p, &c).unwrap();
        }
    }
    b.set_tip(a.tip(), &c).unwrap();
    assert_eq!(a.order(&c).unwrap(), b.order(&c).unwrap());
    assert_eq!(a.to_bytes(), b.to_bytes());
    // a node comes after everything it depends on
    let order = a.order(&c).unwrap();
    let at = |i: Id| order.iter().position(|x| *x == i).unwrap();
    assert!(at(id(1)) < at(id(10)) && at(id(10)) < at(id(12)) && at(id(3)) < at(id(11)));
}

#[test]
fn a_node_that_fails_is_reported_with_its_code_and_the_rest_is_built() {
    let c = cfg();
    let mut d = plate();
    d.add_parameter(id(6), "gap", "0 mm", &c).unwrap();
    d.add_feature(
        id(14),
        "bad",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "gap"),
            ("sy", "1 mm"),
            ("sz", "1 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(15), "after", Op::Union, &[id(12), id(14)], &[], &c)
        .unwrap();
    d.set_tip(Some(id(15)), &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(!r.is_clean());
    assert_eq!((r.failed(), r.inherited()), (1, 1));
    let bad = r.report(id(14)).unwrap();
    assert_eq!(
        (bad.state, bad.code),
        (BuildState::Failed, Some("PHOENIX-CAD-052"))
    );
    let after = r.report(id(15)).unwrap();
    assert_eq!(
        (after.state, after.code),
        (BuildState::Inherited, Some("PHOENIX-CAD-052"))
    );
    assert!(after.detail.contains("bad"));
    // the rest of the model is built
    assert_eq!(r.report(id(12)).unwrap().state, BuildState::Computed);
    assert!(d.solid(id(12)).is_some() && d.solid(id(15)).is_none() && d.result().is_none());
    // the text is in the eight languages
    for (lang, word) in [
        ("en", "could not be built"),
        ("es", "No se pudo construir"),
        ("de", "nicht aufgebaut"),
        ("fr", "pas pu être construite"),
        ("it", "Impossibile costruire"),
        ("ja", "構築できませんでした"),
        ("zh", "无法构建"),
        ("pt", "Não foi possível"),
    ] {
        let t = bad.text(lang);
        assert!(
            t.contains(word) && t.contains("PHOENIX-CAD-052") && t.starts_with("bad"),
            "{lang}: {t}"
        );
    }
    // fixing the parameter builds the nodes that were left, and only those and the ones they feed
    d.set_expression(id(6), None, "3 mm", &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    assert_eq!(r.report(id(12)).unwrap().state, BuildState::Reused);
    assert!(d.result().is_some());
}

#[test]
fn an_expression_that_cannot_be_calculated_keeps_its_own_code() {
    let c = cfg();
    let mut d = plate();
    d.set_expression(id(2), None, "5 mm / (width - width)", &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    let t = r.report(id(2)).unwrap();
    assert_eq!(
        (t.state, t.code),
        (BuildState::Failed, Some("PHOENIX-CAD-024"))
    );
    // the plate and the hole read it, so they inherit it, with the same code
    for n in [10, 11, 12] {
        let x = r.report(id(n)).unwrap();
        assert_eq!(
            (x.state, x.code),
            (BuildState::Inherited, Some("PHOENIX-CAD-024")),
            "{n}"
        );
    }
    // a name that nothing defines
    let mut d = plate();
    d.set_expression(id(3), None, "nothing_defines_this", &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!(r.report(id(3)).unwrap().state, BuildState::Failed);
    // an expression that is not written in the language is refused when it is set
    let e = d.set_expression(id(3), None, "3 +", &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-023");
}

#[test]
fn a_suppressed_feature_is_skipped_and_comes_back() {
    let c = cfg();
    let mut d = plate();
    d.rebuild(&c).unwrap();
    d.set_suppressed(id(11), true, &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!(r.report(id(11)).unwrap().state, BuildState::Suppressed);
    assert_eq!(d.result().unwrap().volume_nm3(), 40 * 40 * 5 * MM3);
    // the one that makes the hole is skipped: it gives what its first input gave
    d.set_suppressed(id(11), false, &c).unwrap();
    d.set_suppressed(id(12), true, &c).unwrap();
    d.rebuild(&c).unwrap();
    assert_eq!(d.result().unwrap().volume_nm3(), 40 * 40 * 5 * MM3);
    d.set_suppressed(id(12), false, &c).unwrap();
    d.rebuild(&c).unwrap();
    assert_eq!(
        d.result().unwrap().volume_nm3(),
        (40 * 40 * 5 - 8 * 8 * 5) * MM3
    );
    // a parameter is not suppressed
    assert!(d.set_suppressed(id(1), true, &c).is_err());
}

#[test]
fn an_array_repeats_a_feature_along_a_step() {
    let c = cfg();
    let mut d = plate();
    d.add_feature(
        id(20),
        "row",
        Op::Array,
        &[id(10)],
        &[
            ("count", "3"),
            ("dx", "width + 2 mm"),
            ("dy", "0 mm"),
            ("dz", "0 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(21),
        "raised",
        Op::Move,
        &[id(20)],
        &[("dx", "0 mm"), ("dy", "0 mm"), ("dz", "thick")],
        &c,
    )
    .unwrap();
    d.set_tip(Some(id(21)), &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let s = d.result().unwrap();
    assert_eq!(s.volume_nm3(), 3 * 40 * 40 * 5 * MM3);
    assert_eq!(s.bounds().unwrap().0[2], 5_000_000);
    assert_eq!(s.bounds().unwrap().1[0], 124_000_000);
    // a count that is not allowed is a failure of the node
    for count in ["0", "1001", "2 mm", "1 / 2"] {
        d.set_expression(id(20), Some("count"), count, &c).unwrap();
        let r = d.rebuild(&c).unwrap();
        assert_eq!(
            r.report(id(20)).unwrap().code,
            Some("PHOENIX-CAD-052"),
            "{count}"
        );
    }
}

#[test]
fn a_solid_beyond_the_limits_is_a_failure_with_its_own_code() {
    let c = cfg();
    let mut d =
        FeatureDag::new(HistorySettings::with_user_config("[history]\nmax_prisms = 1\n").unwrap());
    for (i, x) in [(1u16, "0 mm"), (2, "10 mm")] {
        d.add_feature(
            id(i),
            &format!("b{i}"),
            Op::Box,
            &[],
            &[
                ("x", x),
                ("y", "0 mm"),
                ("z", "0 mm"),
                ("sx", "5 mm"),
                ("sy", "5 mm"),
                ("sz", "5 mm"),
            ],
            &c,
        )
        .unwrap();
    }
    d.add_feature(id(3), "both", Op::Union, &[id(1), id(2)], &[], &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!(r.report(id(3)).unwrap().code, Some("PHOENIX-CAD-053"));
}

#[test]
fn a_node_that_is_used_cannot_be_taken_away_and_one_that_is_not_can() {
    let c = cfg();
    let mut d = plate();
    let before = d.to_bytes();
    for used in [1, 3, 10, 11] {
        let e = d.remove(id(used), &c).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-016", "{used}");
        assert_eq!(d.to_bytes(), before);
    }
    d.remove(id(12), &c).unwrap();
    assert_eq!(d.tip(), None);
    d.remove(id(11), &c).unwrap();
    d.remove(id(3), &c).unwrap();
    assert_eq!(d.len(), 3);
    assert!(d.remove(id(3), &c).is_err());
    assert!(d.rebuild(&c).unwrap().is_clean());
}

#[test]
fn names_and_shapes_that_do_not_hold_are_refused_and_change_nothing() {
    let c = cfg();
    let mut d = plate();
    let before = d.to_bytes();
    let bad: Vec<Result<(), CadError>> = vec![
        d.add_parameter(id(1), "other", "1 mm", &c),
        d.add_parameter(id(50), "width", "1 mm", &c),
        d.add_parameter(id(51), "9lives", "1 mm", &c),
        d.add_parameter(id(52), "and", "1 mm", &c),
        d.add_feature(id(53), "f", Op::Box, &[], &[("x", "0 mm")], &c),
        d.add_feature(id(54), "g", Op::Union, &[id(10)], &[], &c),
        d.add_feature(
            id(55),
            "h",
            Op::Move,
            &[id(10)],
            &[("dx", "1 mm"), ("dy", "1 mm"), ("dz", "1 mm"), ("dw", "1")],
            &c,
        ),
        d.add_feature(
            id(56),
            "i",
            Op::Move,
            &[id(10)],
            &[("dx", "1 mm"), ("dy", "1 mm"), ("dz", "1 mm +")],
            &c,
        ),
        d.set_tip(Some(id(1)), &c),
        d.set_tip(Some(id(404)), &c),
        d.set_expression(id(1), Some("x"), "1 mm", &c),
        d.set_expression(id(10), None, "1 mm", &c),
        d.set_expression(id(10), Some("nope"), "1 mm", &c),
        d.add_extra(id(1), "not kept", &c),
        d.add_extra(id(1), "x-a\u{7}", &c),
    ];
    let codes: Vec<&str> = bad.iter().map(|r| r.as_ref().unwrap_err().code()).collect();
    assert_eq!(
        codes,
        [
            "PHOENIX-CAD-015",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-017",
            "PHOENIX-CAD-017",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-023",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051",
            "PHOENIX-CAD-051"
        ]
    );
    assert_eq!(d.to_bytes(), before);
    // more nodes than the settings allow
    let mut small =
        FeatureDag::new(HistorySettings::with_user_config("[history]\nmax_nodes = 2\n").unwrap());
    small.add_parameter(id(1), "a", "1 mm", &c).unwrap();
    small.add_parameter(id(2), "b", "1 mm", &c).unwrap();
    let e = small.add_parameter(id(3), "c", "1 mm", &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-051");
    assert_eq!(small.len(), 2);
}

#[test]
fn the_history_is_written_in_one_form_and_read_back_the_same() {
    let c = cfg();
    let mut d = plate();
    d.set_suppressed(id(11), true, &c).unwrap();
    let bytes = d.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.starts_with("history 1\ntip "), "{text}");
    assert!(
        text.contains("parameter ") && text.contains("feature ") && text.contains("suppressed 1\n")
    );
    let back = FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c).unwrap();
    assert_eq!(back.to_bytes(), bytes);
    assert_eq!(back.nodes(), d.nodes());
    assert_eq!(back.tip(), d.tip());
    // the same history built from the file gives the same solid
    let (mut a, mut b) = (d.clone(), back);
    a.rebuild(&c).unwrap();
    b.rebuild(&c).unwrap();
    assert_eq!(a.result(), b.result());
    // the file lives in a domain of the project, critical, and a project without it has none
    let mut doc = Document::new();
    assert!(doc
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .is_none());
    doc.set_history(&d).unwrap();
    assert!(doc.get(HISTORY_DOMAIN).unwrap().critical);
    let again = doc
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .unwrap();
    assert_eq!(again.to_bytes(), bytes);
    let opened = Document::open(&doc.to_bytes(), 1 << 20, &[HISTORY_DOMAIN]).unwrap();
    assert!(!opened.read_only);
    let unaware = Document::open(&doc.to_bytes(), 1 << 20, &[]).unwrap();
    assert!(unaware.read_only);
    // a program that edits the box keeps a history it can read, and one it cannot read makes the
    // project read-only with the reason
    let keep = |doc: &Document| {
        Document::open_keeping_history(&doc.to_bytes(), 1 << 20, HistorySettings::defaults(), &c)
            .unwrap()
    };
    let (opened, unknown) = keep(&doc);
    assert!(!opened.read_only && unknown.is_none());
    let mut newer = doc.clone();
    newer
        .set(HISTORY_DOMAIN, true, b"history 9\n".to_vec())
        .unwrap();
    let (opened, unknown) = keep(&newer);
    assert!(opened.read_only);
    assert_eq!(unknown.map(|e| e.code()), Some("PHOENIX-CAD-051"));
}

#[test]
fn lines_of_a_newer_program_are_kept_where_they_were() {
    let c = cfg();
    let mut d = plate();
    d.add_extra(id(10), "x-colour 3", &c).unwrap();
    d.add_extra(id(1), "x-note width of the plate", &c).unwrap();
    let bytes = d.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("x-colour 3\n") && text.contains("x-note width of the plate\n"));
    let back = FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c).unwrap();
    assert_eq!(
        back.node(id(10)).unwrap().extra,
        vec!["x-colour 3".to_string()]
    );
    assert_eq!(back.to_bytes(), bytes);
    // more of them than the settings allow
    let few = HistorySettings::with_user_config("[history]\nmax_extra_lines = 0\n").unwrap();
    assert_eq!(
        FeatureDag::from_bytes(&bytes, few, &c).unwrap_err().code(),
        "PHOENIX-CAD-051"
    );
}

#[test]
fn a_file_that_is_not_a_history_is_refused_with_its_line() {
    let c = cfg();
    let good = String::from_utf8(plate().to_bytes()).unwrap();
    let a = id(1).to_string();
    let cases: Vec<(String, &str)> = vec![
        (String::new(), "first line"),
        ("history 3\n".to_string(), "first line"),
        (good.replace("history 1", "history 1\n"), "empty"),
        (good.trim_end().to_string(), "line end"),
        (good.replace("parameter", "parametre"), "not understood"),
        (
            good.replace("feature", "feature  ").replacen("  ", " ", 1),
            "",
        ),
        (format!("history 1\ninput {a}\n"), "outside a feature"),
        ("history 1\nx-keep 1\n".to_string(), "before any node"),
        (
            format!("history 1\nparameter {a} one 1 mm\nparameter {a} two 2 mm\n"),
            "used twice",
        ),
        (
            "history 1\nparameter notanid one 1 mm\n".to_string(),
            "not an id",
        ),
        (format!("history 1\nparameter {a} one\n"), "three fields"),
        (
            format!("history 1\nfeature {a} sphere ball\n"),
            "no operation",
        ),
        (format!("history 1\nparameter {a} one 1  mm\n"), "canonical"),
        (
            format!("history 1\nparameter {a} one 1 mm\ntip {a}\n"),
            "tip comes first",
        ),
        (
            format!("history 1\nfeature {a} move m\nsuppressed 2\n"),
            "suppressed",
        ),
        (
            format!("history 1\nfeature {a} move m\nparam dx 1\nparam dx 2\n"),
            "twice",
        ),
        (
            format!("history 1\nfeature {a} move m\nparam dx\n"),
            "a key and an expression",
        ),
        (
            format!("history 1\nparameter {a} one 1 mm\u{1}\n"),
            "control",
        ),
    ];
    for (text, part) in cases {
        let r = FeatureDag::from_bytes(text.as_bytes(), HistorySettings::defaults(), &c);
        if part.is_empty() {
            continue;
        }
        let e = r.unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-051", "{text:?}: {e}");
        assert!(e.to_string().contains(part), "{text:?}: {e}");
    }
    // not text, and larger than the settings allow
    let e = FeatureDag::from_bytes(&[0xff, 0xfe], HistorySettings::defaults(), &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-051");
    let tiny = HistorySettings::with_user_config("[history]\nmax_file_bytes = 1024\n").unwrap();
    let big = format!("history 1\n{}", "x-fill\n".repeat(400));
    assert_eq!(
        FeatureDag::from_bytes(big.as_bytes(), tiny, &c)
            .unwrap_err()
            .code(),
        "PHOENIX-CAD-051"
    );
    // a cycle in a file is the code of the cycle
    let (p, q) = (id(1), id(2));
    let cyc = format!("history 1\nparameter {p} one two + 1 mm\nparameter {q} two one + 1 mm\n");
    let e = FeatureDag::from_bytes(cyc.as_bytes(), HistorySettings::defaults(), &c).unwrap_err();
    assert_eq!(e.code(), "PHOENIX-CAD-013");
}

#[test]
fn the_graph_can_be_written_for_graphviz() {
    let c = cfg();
    let dot = plate().to_dot(&c).unwrap();
    assert!(dot.starts_with("digraph"));
    for name in ["width", "plate", "hole", "drilled"] {
        assert!(dot.contains(name), "{name}");
    }
}

/// A generator of numbers with a fixed seed, the same on every system.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A history of random boxes joined by random booleans, from four parameters.
fn random_history(seed: &mut Seed) -> FeatureDag {
    let c = cfg();
    let mut d = dag();
    for (i, name) in ["pa", "pb", "pc", "pd"].iter().enumerate() {
        d.add_parameter(
            id(i as u16 + 1),
            name,
            &format!("{} mm", 1 + seed.below(6)),
            &c,
        )
        .unwrap();
    }
    let boxes = 3 + seed.below(4) as u16;
    let mut next = 100u16;
    let mut tips: Vec<Id> = Vec::new();
    for k in 0..boxes {
        let pick = |s: &mut Seed| ["pa", "pb", "pc", "pd"][s.below(4) as usize];
        let (px, py, pz) = (pick(seed), pick(seed), pick(seed));
        let (sx, sy, sz) = (pick(seed), pick(seed), pick(seed));
        let params: Vec<(&str, String)> = vec![
            ("x", format!("{px} + {} mm", seed.below(5))),
            ("y", format!("{py} * 2 - {py}")),
            ("z", pz.to_string()),
            ("sx", format!("{sx} + 1 mm")),
            ("sy", format!("{sy} + 1 mm")),
            ("sz", format!("{sz} + 1 mm")),
        ];
        let refs: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        d.add_feature(id(next), &format!("box{k}"), Op::Box, &[], &refs, &c)
            .unwrap_or_else(|e| panic!("{e}"));
        tips.push(id(next));
        next += 1;
    }
    // join them, one after the other, with random operations
    let mut acc = tips[0];
    for (k, t) in tips.iter().enumerate().skip(1) {
        let op = [Op::Union, Op::Difference, Op::Intersection, Op::Union][seed.below(4) as usize];
        let (a, b) = if seed.below(2) == 0 {
            (acc, *t)
        } else {
            (*t, acc)
        };
        d.add_feature(id(next), &format!("join{k}"), op, &[a, b], &[], &c)
            .unwrap();
        acc = id(next);
        next += 1;
    }
    d.set_tip(Some(acc), &c).unwrap();
    d
}

#[test]
fn editing_a_parameter_gives_the_same_solids_as_building_everything_again() {
    let c = cfg();
    let mut seed = Seed(0x5eed_00d1);
    for round in 0..40 {
        let mut d = random_history(&mut seed);
        d.rebuild(&c).unwrap();
        for _ in 0..4 {
            let p = 1 + seed.below(4) as u16;
            d.set_expression(id(p), None, &format!("{} mm", 1 + seed.below(6)), &c)
                .unwrap();
            let r = d.rebuild(&c).unwrap();
            assert!(r.is_clean(), "round {round}: {r:?}");
            // a fresh history from the same file, built from nothing
            let mut fresh =
                FeatureDag::from_bytes(&d.to_bytes(), HistorySettings::defaults(), &c).unwrap();
            let all = fresh.rebuild(&c).unwrap();
            assert_eq!(all.reused(), 0);
            assert_eq!(fresh.result(), d.result(), "round {round}");
            for n in d.nodes().keys() {
                assert_eq!(fresh.solid(*n), d.solid(*n), "round {round}");
            }
            // only what depends on the parameter was calculated
            let touched = d.affected_by(id(p), &c).unwrap();
            let computed: Vec<Id> = r
                .reports
                .iter()
                .filter(|x| x.state == BuildState::Computed)
                .map(|x| x.id)
                .collect();
            for x in &computed {
                assert!(
                    touched.contains(x),
                    "round {round}: {x} is not a user of the parameter"
                );
            }
        }
    }
}

#[test]
fn the_result_of_a_history_does_not_depend_on_the_order_it_was_built_in() {
    let c = cfg();
    let mut seed = Seed(0x5eed_00d2);
    for round in 0..30 {
        let mut d = random_history(&mut seed);
        d.rebuild(&c).unwrap();
        // the same text, read back, in the same order
        let order = d.order(&c).unwrap();
        let again = FeatureDag::from_bytes(&d.to_bytes(), HistorySettings::defaults(), &c).unwrap();
        assert_eq!(again.order(&c).unwrap(), order, "round {round}");
        // an order is a topological one
        for (k, n) in order.iter().enumerate() {
            for dep in d
                .nodes()
                .values()
                .find(|x| x.id == *n)
                .map(|x| match &x.kind {
                    Kind::Feature { inputs, .. } => inputs.clone(),
                    Kind::Parameter { .. } => Vec::new(),
                })
                .unwrap()
            {
                assert!(
                    order.iter().position(|x| *x == dep).unwrap() < k,
                    "round {round}"
                );
            }
        }
    }
}

#[test]
fn damaged_files_never_panic_and_what_is_read_is_what_is_written_with_a_fixed_seed() {
    let c = cfg();
    let mut seed = Seed(0x5eed_00d3);
    let mut sources: Vec<Vec<u8>> = vec![plate().to_bytes()];
    for _ in 0..3 {
        sources.push(random_history(&mut seed).to_bytes());
    }
    let (mut read, mut refused) = (0u32, 0u32);
    for round in 0..4000 {
        let mut bytes = sources[round % sources.len()].clone();
        for _ in 0..1 + seed.below(3) {
            if bytes.is_empty() {
                break;
            }
            let at = seed.below(bytes.len() as u64) as usize;
            match seed.below(5) {
                0 => bytes[at] ^= 1 << seed.below(8),
                1 => {
                    bytes.truncate(at);
                }
                2 => {
                    bytes.remove(at);
                }
                3 => bytes.insert(at, b" \n0xz-"[seed.below(6) as usize]),
                _ => {
                    let from = seed.below(bytes.len() as u64) as usize;
                    let piece: Vec<u8> = bytes[from..bytes.len().min(from + 12)].to_vec();
                    bytes.splice(at..at, piece);
                }
            }
        }
        match FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c) {
            Ok(d) => {
                read += 1;
                assert_eq!(d.to_bytes(), bytes, "round {round}");
            }
            Err(e) => {
                refused += 1;
                assert!(
                    [
                        "PHOENIX-CAD-051",
                        "PHOENIX-CAD-013",
                        "PHOENIX-CAD-017",
                        "PHOENIX-CAD-023",
                        "PHOENIX-CAD-024",
                        "PHOENIX-CAD-025",
                        "PHOENIX-CAD-026",
                        "PHOENIX-CAD-014"
                    ]
                    .contains(&e.code()),
                    "round {round}: {e}"
                );
            }
        }
    }
    assert!(read > 0 && refused > 1000, "{read} read, {refused} refused");
}

#[test]
fn the_settings_of_the_history_are_read_from_the_file_and_can_share_it() {
    let s = HistorySettings::defaults();
    assert_eq!(
        (s.max_nodes, s.max_array, s.max_extra_lines),
        (2000, 1000, 8)
    );
    assert_eq!(
        HistorySettings::with_user_config(default_file()).unwrap(),
        s
    );
    let both = format!(
        "{}\n{}\n{}",
        crate::config::DEFAULT_CONFIG,
        crate::sketch::settings::default_file(),
        default_file()
    );
    assert_eq!(HistorySettings::with_user_config(&both).unwrap(), s);
    assert!(Settings::with_user_config(&both).is_ok());
    for text in [
        "[history]\nmax_nodes = 0\n",
        "[history]\nmax_array = 0\n",
        "[history]\nmax_file_bytes = 10\n",
        "[history]\nmax_cells = 4\n",
        "[history]\nmax_prisms = 0\n",
        "[history]\nmax_extra_bytes = 2\n",
        "[history]\nmax_nodes = many\n",
    ] {
        let e = HistorySettings::with_user_config(text).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-011", "{text}");
    }
    assert_eq!(s.limits().max_cells, 2_000_000);
}

#[test]
fn the_operations_have_names_inputs_and_keys() {
    for op in Op::ALL {
        assert_eq!(Op::from_name(op.name()), Some(op));
    }
    assert_eq!(Op::from_name("sphere"), None);
    assert_eq!(
        Op::ALL.map(Op::inputs),
        [0, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 0, 1]
    );
    assert_eq!(Op::Box.keys().len(), 6);
    assert!(Op::Union.keys().is_empty());
}

/// A row of two boxes and a node on top of it, for the tests of the mirror and the turn.
fn lug(op: Op, params: &[(&str, &str)]) -> FeatureDag {
    let c = cfg();
    let mut d = dag();
    d.add_feature(
        id(30),
        "lug",
        Op::Box,
        &[],
        &[
            ("x", "2 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "3 mm"),
            ("sy", "4 mm"),
            ("sz", "5 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(31), "next", op, &[id(30)], params, &c)
        .unwrap();
    d.set_tip(Some(id(31)), &c).unwrap();
    d
}

#[test]
fn a_mirror_joins_the_input_and_its_reflection_and_follows_its_parameters() {
    let c = cfg();
    let mut d = lug(Op::Mirror, &[("axis", "0"), ("at", "0 mm")]);
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let s = d.result().unwrap();
    assert_eq!(s.volume_nm3(), 2 * 3 * 4 * 5 * MM3);
    assert_eq!(s.bounds().unwrap().0[0], -5_000_000);
    assert_eq!(s.bounds().unwrap().1[0], 5_000_000);
    // a plane across the box makes the two halves overlap and the union is smaller than twice
    d.set_expression(id(31), Some("at"), "3 mm", &c).unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    // the box is [2, 5) and its reflection [1, 4): together [1, 5), four wide
    assert_eq!(d.result().unwrap().volume_nm3(), 4 * 4 * 5 * MM3);
    // the axis must be a whole number from 0 to 2
    for axis in ["3", "-1", "1 / 2", "2 mm"] {
        d.set_expression(id(31), Some("axis"), axis, &c).unwrap();
        let r = d.rebuild(&c).unwrap();
        assert_eq!(
            r.report(id(31)).unwrap().code,
            Some("PHOENIX-CAD-052"),
            "{axis}"
        );
    }
}

#[test]
fn a_turn_moves_the_input_by_quarters_and_is_read_back_from_the_file() {
    let c = cfg();
    let params = [
        ("axis", "2"),
        ("quarters", "1"),
        ("cx", "0 mm"),
        ("cy", "0 mm"),
        ("cz", "0 mm"),
    ];
    let mut d = lug(Op::Rotate, &params);
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let s = d.result().unwrap().clone();
    // (x, y) goes to (-y, x): the box [2,5) x [0,4) becomes [-4,0) x [2,5)
    assert_eq!(s.bounds().unwrap().0, [-4_000_000, 2_000_000, 0]);
    assert_eq!(s.bounds().unwrap().1, [0, 5_000_000, 5_000_000]);
    assert_eq!(s.volume_nm3(), 3 * 4 * 5 * MM3);
    // four quarters give the box back, and a quarter count may be a formula
    d.set_expression(id(31), Some("quarters"), "2 + 2", &c)
        .unwrap();
    d.rebuild(&c).unwrap();
    assert_eq!(d.result(), d.solid(id(30)));
    // the file keeps the new operations in the canonical form and reads them back
    let bytes = d.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(
        text.contains("feature") && text.contains(" rotate next"),
        "{text}"
    );
    let mut back = FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c).unwrap();
    assert_eq!(back.to_bytes(), bytes);
    back.rebuild(&c).unwrap();
    assert_eq!(back.result(), d.result());
    // a feature that lacks a parameter of its operation is refused when it is added
    let mut e = lug(Op::Rotate, &params);
    let before = e.to_bytes();
    assert!(e
        .add_feature(id(32), "bad", Op::Mirror, &[id(31)], &[("axis", "0")], &c)
        .is_err());
    assert_eq!(e.to_bytes(), before);
}

#[test]
fn a_seeded_family_of_mirrors_and_turns_always_keeps_the_volume_of_the_input() {
    let c = cfg();
    let mut seed = 0x6d69_7272u64;
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for case in 0..40 {
        let axis = next(3).to_string();
        let at = format!("{} mm", next(11) as i64 - 5);
        let quarters = (next(9) as i64 - 4).to_string();
        let centre = format!("{} mm", next(7));
        let mut d = lug(
            Op::Rotate,
            &[
                ("axis", &axis),
                ("quarters", &quarters),
                ("cx", &centre),
                ("cy", &centre),
                ("cz", &centre),
            ],
        );
        let r = d.rebuild(&c).unwrap();
        assert!(r.is_clean(), "case {case}: {r:?}");
        assert_eq!(d.result().unwrap().volume_nm3(), 60 * MM3, "case {case}");
        // the mirror: the volume is that of the union, never less than the input and never more than twice
        let mut m = lug(Op::Mirror, &[("axis", &axis), ("at", &at)]);
        assert!(m.rebuild(&c).unwrap().is_clean());
        let v = m.result().unwrap().volume_nm3();
        assert!((60 * MM3..=120 * MM3).contains(&v), "case {case}: {v}");
    }
}

#[test]
fn grow_shrink_and_shell_work_the_input_and_follow_their_parameter() {
    let c = cfg();
    // the box is 3 x 4 x 5 mm, 60 mm3
    let mut d = lug(Op::Grow, &[("by", "1 mm")]);
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    assert_eq!(d.result().unwrap().volume_nm3(), 5 * 6 * 7 * MM3);
    assert_eq!(
        d.result().unwrap().bounds().unwrap().0,
        [1_000_000, -1_000_000, -1_000_000]
    );
    let mut s = lug(Op::Shrink, &[("by", "1 mm")]);
    assert!(s.rebuild(&c).unwrap().is_clean());
    assert_eq!(s.result().unwrap().volume_nm3(), 6 * MM3);
    let mut h = lug(Op::Shell, &[("by", "1 mm")]);
    assert!(h.rebuild(&c).unwrap().is_clean());
    assert_eq!(h.result().unwrap().volume_nm3(), 54 * MM3);
    // the distance is an expression and a change of it rebuilds the node
    h.set_expression(id(31), Some("by"), "2 * 0.5 mm", &c)
        .unwrap();
    h.rebuild(&c).unwrap();
    assert_eq!(h.result().unwrap().volume_nm3(), 54 * MM3);
    s.set_expression(id(31), Some("by"), "2 mm", &c).unwrap();
    assert!(s.rebuild(&c).unwrap().is_clean());
    assert!(s.result().unwrap().is_empty());
    // a negative distance, or one that is not a length, is a failure of the node
    for (by, code) in [
        ("-1 mm", "PHOENIX-CAD-052"),
        ("3", "PHOENIX-CAD-024"),
        ("1 / 0 mm", "PHOENIX-CAD-024"),
    ] {
        s.set_expression(id(31), Some("by"), by, &c).unwrap();
        let r = s.rebuild(&c).unwrap();
        assert_eq!(r.report(id(31)).unwrap().code, Some(code), "{by}");
    }
    // the file keeps the new operations in the canonical form and reads them back
    let bytes = h.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains(" shell next"), "{text}");
    let mut back = FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c).unwrap();
    assert_eq!(back.to_bytes(), bytes);
    back.rebuild(&c).unwrap();
    assert_eq!(back.result(), h.result());
    // a feature without its distance is refused when it is added
    let mut e = lug(Op::Grow, &[("by", "1 mm")]);
    let before = e.to_bytes();
    assert!(e
        .add_feature(id(32), "bad", Op::Shell, &[id(31)], &[], &c)
        .is_err());
    assert_eq!(e.to_bytes(), before);
}

#[test]
fn a_seeded_family_of_shells_always_splits_the_volume_of_the_input() {
    let c = cfg();
    let mut seed = 0x5e11_0ff5u64;
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for case in 0..40 {
        let by = format!("{} mm", next(4));
        let mut shell = lug(Op::Shell, &[("by", &by)]);
        let mut inner = lug(Op::Shrink, &[("by", &by)]);
        let mut outer = lug(Op::Grow, &[("by", &by)]);
        for d in [&mut shell, &mut inner, &mut outer] {
            let r = d.rebuild(&c).unwrap();
            assert!(r.is_clean(), "case {case}: {r:?}");
        }
        let (vs, vi, vo) = (
            shell.result().unwrap().volume_nm3(),
            inner.result().unwrap().volume_nm3(),
            outer.result().unwrap().volume_nm3(),
        );
        // the wall and the inside make up the box, and the grown box is never smaller
        assert_eq!(vs + vi, 60 * MM3, "case {case}: {by}");
        assert!(vo >= 60 * MM3, "case {case}");
        assert!(vi <= 60 * MM3, "case {case}");
    }
}

// ----- the free attributes of a node (version 2 of the text) -----

fn sheet_settings() -> SheetSettings {
    SheetSettings::defaults()
}

#[test]
fn a_history_with_a_free_attribute_is_version_two_and_one_without_stays_as_it_was() {
    let c = cfg();
    let s = sheet_settings();
    let mut d = plate();
    let plain = d.to_bytes();
    assert_eq!(d.version(), 1);
    assert!(!d.has_attrs());
    assert!(plain.starts_with(b"history 1\n"));
    d.set_attr(id(10), "partno", "A-100", &s).unwrap();
    d.set_attr(id(10), "finish", "anodised black", &s).unwrap();
    // a parameter is a node too
    d.set_attr(id(1), "note", "the width of the plate", &s)
        .unwrap();
    assert_eq!(d.version(), 2);
    assert!(d.has_attrs());
    let bytes = d.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.starts_with("history 2\ntip "), "{text}");
    assert!(
        text.contains("\nattr finish anodised black\nattr partno A-100\n"),
        "{text}"
    );
    let back = FeatureDag::from_bytes(&bytes, HistorySettings::defaults(), &c).unwrap();
    assert_eq!(back.to_bytes(), bytes);
    assert_eq!(back.attr(id(10), "partno"), Some("A-100"));
    assert_eq!(back.attrs(id(10)).unwrap().len(), 2);
    assert_eq!(back.attr(id(1), "note"), Some("the width of the plate"));
    assert_eq!(back.attr(id(11), "partno"), None);
    assert!(back.attrs(id(99)).is_none());
    assert_eq!(back.nodes(), d.nodes());
    // taking them all away writes the text it had before
    d.remove_attr(id(10), "partno").unwrap();
    d.remove_attr(id(10), "finish").unwrap();
    d.remove_attr(id(1), "note").unwrap();
    assert_eq!(d.version(), 1);
    assert_eq!(d.to_bytes(), plain);
    assert_eq!(
        d.remove_attr(id(10), "partno").unwrap_err().code(),
        "PHOENIX-CAD-014"
    );
    assert_eq!(
        d.remove_attr(id(99), "partno").unwrap_err().code(),
        "PHOENIX-CAD-014"
    );
    // the history of a project with them is a domain like any other
    let mut doc = Document::new();
    let mut with = plate();
    with.set_attr(id(10), "partno", "A-100", &s).unwrap();
    doc.set_history(&with).unwrap();
    let opened = Document::open(&doc.to_bytes(), 1 << 20, &[HISTORY_DOMAIN]).unwrap();
    assert!(!opened.read_only);
    let again = opened
        .document
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .unwrap();
    assert_eq!(again.attr(id(10), "partno"), Some("A-100"));
}

#[test]
fn the_attributes_of_the_history_keep_the_limits_of_the_sheet() {
    let s = sheet_settings();
    let mut d = plate();
    let code =
        |d: &mut FeatureDag, k: &str, v: &str| d.set_attr(id(10), k, v, &s).unwrap_err().code();
    assert_eq!(code(&mut d, "Part", "x"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "", "x"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "part no", "x"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, &"k".repeat(25), "x"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "k", ""), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "k", " x"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "k", "a\nb"), "PHOENIX-CAD-063");
    assert_eq!(code(&mut d, "k", &"v".repeat(81)), "PHOENIX-CAD-063");
    assert!(!d.has_attrs());
    // there is no such node
    assert_eq!(
        d.set_attr(id(99), "k", "v", &s).unwrap_err().code(),
        "PHOENIX-CAD-014"
    );
    // the most attributes of a node, and a node has its own count
    let two = SheetSettings::with_user_config("[sheet]\nattr.max_per_node = 2\n").unwrap();
    d.set_attr(id(10), "a", "1", &two).unwrap();
    d.set_attr(id(10), "b", "1", &two).unwrap();
    d.set_attr(id(10), "b", "2", &two).unwrap();
    assert_eq!(
        d.set_attr(id(10), "c", "1", &two).unwrap_err().code(),
        "PHOENIX-CAD-063"
    );
    d.set_attr(id(11), "a", "1", &two).unwrap();
    assert_eq!(d.attr(id(10), "b"), Some("2"));
    // the whole history can be checked against other limits
    assert!(d.validate_attrs(&two).is_ok());
    let one = SheetSettings::with_user_config("[sheet]\nattr.max_per_node = 1\n").unwrap();
    assert_eq!(
        d.validate_attrs(&one).unwrap_err().code(),
        "PHOENIX-CAD-063"
    );
    let ascii = SheetSettings::with_user_config("[sheet]\nattr.value_charset = ascii\n").unwrap();
    d.set_attr(id(12), "diameter", "\u{d8}20", &s).unwrap();
    assert!(d.validate_attrs(&s).is_ok());
    assert_eq!(
        d.validate_attrs(&ascii).unwrap_err().code(),
        "PHOENIX-CAD-063"
    );
}

#[test]
fn a_history_text_with_a_bad_attribute_line_is_refused_with_its_line() {
    let c = cfg();
    let s = sheet_settings();
    let mut d = plate();
    d.set_attr(id(10), "partno", "A-100", &s).unwrap();
    d.set_attr(id(10), "zeta", "z", &s).unwrap();
    let good = String::from_utf8(d.to_bytes()).unwrap();
    let parse = |t: &str| FeatureDag::from_bytes(t.as_bytes(), HistorySettings::defaults(), &c);
    assert!(parse(&good).is_ok());
    let line = "attr partno A-100\n";
    assert!(good.contains(line));
    let swapped = good.replacen(
        "attr partno A-100\nattr zeta z\n",
        "attr zeta z\nattr partno A-100\n",
        1,
    );
    let long_key = format!("attr {} v\n", "k".repeat(65));
    let long_value = format!("attr partno {}\n", "v".repeat(1001));
    let cases: Vec<(String, &str)> = vec![
        (
            good.replacen(line, "attr partno A-100\nattr partno B\n", 1),
            "given twice",
        ),
        (good.replacen(line, "attr partno\n", 1), "key and a value"),
        (good.replacen(line, "attr partno A-100 \n", 1), "not valid"),
        (good.replacen(line, "attr partno  A-100\n", 1), "not valid"),
        (good.replacen(line, &long_key, 1), "not valid"),
        (good.replacen(line, &long_value, 1), "not valid"),
        (
            good.replacen(line, "attr part\u{f8} A-100\n", 1),
            "not valid",
        ),
        (
            good.replacen(line, "attr partno A\u{1}100\n", 1),
            "control character",
        ),
        (swapped, "canonical"),
        (
            good.replacen(line, "x-keep 1\nattr partno A-100\n", 1),
            "after a line to keep",
        ),
        (good.replacen("history 2", "history 1", 1), "version 2"),
        (
            String::from_utf8(plate().to_bytes())
                .unwrap()
                .replacen("history 1", "history 2", 1),
            "canonical",
        ),
        ("history 2\nattr k v\n".to_string(), "before any node"),
        ("history 3\n".to_string(), "first line"),
    ];
    for (text, part) in cases {
        let e = parse(&text).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-051", "{text:?}: {e}");
        assert!(e.to_string().contains(part), "{text:?}: {e}");
    }
    // the node of an attribute that is a parameter is read too
    let a = id(1).to_string();
    let on_parameter = format!("history 2\nparameter {a} width 40 mm\nattr note wide\n");
    let read = parse(&on_parameter).unwrap();
    assert_eq!(read.attr(id(1), "note"), Some("wide"));
    assert_eq!(read.to_bytes(), on_parameter.as_bytes());
}

#[test]
fn attributes_do_not_change_what_is_built_and_go_away_with_their_node() {
    let c = cfg();
    let s = sheet_settings();
    let mut with = plate();
    with.set_attr(id(10), "partno", "A-100", &s).unwrap();
    let mut without = plate();
    let a = with.rebuild(&c).unwrap();
    let b = without.rebuild(&c).unwrap();
    assert!(a.is_clean(), "{a:?}");
    assert_eq!((a.computed(), a.reused()), (b.computed(), b.reused()));
    assert_eq!(with.result(), without.result());
    // changing only an attribute builds nothing again
    with.set_attr(id(10), "partno", "A-101", &s).unwrap();
    let r = with.rebuild(&c).unwrap();
    assert_eq!((r.computed(), r.reused()), (0, 6));
    // the node and its attributes go together
    with.set_attr(id(12), "partno", "Z-1", &s).unwrap();
    with.remove(id(12), &c).unwrap();
    assert!(with.attrs(id(12)).is_none());
    assert_eq!(with.attr(id(12), "partno"), None);
    assert_eq!(with.attr(id(10), "partno"), Some("A-101"));
}

// ----- a box that lies askew: the booleans of triangles -----

/// A cube of 10 mm at the origin (id 1) and the same cube turned `angle` about z through its
/// centre (id 2); a third feature (id 3) puts them together with `op`.
fn two_cubes(angle: &str, op: Op) -> FeatureDag {
    let c = cfg();
    let mut d = dag();
    let cube = [
        ("x", "0 mm"),
        ("y", "0 mm"),
        ("z", "0 mm"),
        ("sx", "10 mm"),
        ("sy", "10 mm"),
        ("sz", "10 mm"),
    ];
    d.add_feature(id(1), "cube", Op::Box, &[], &cube, &c)
        .unwrap();
    d.add_feature(id(4), "other", Op::Box, &[], &cube, &c)
        .unwrap();
    d.add_feature(
        id(2),
        "askew",
        Op::Turn,
        &[id(4)],
        &[
            ("axis", "2"),
            ("angle", angle),
            ("cx", "5 mm"),
            ("cy", "5 mm"),
            ("cz", "0 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(3), "both", op, &[id(1), id(2)], &[], &c)
        .unwrap();
    d.set_tip(Some(id(3)), &c).unwrap();
    d
}

#[test]
fn a_box_turned_by_an_angle_that_is_not_a_quarter_joins_the_others_as_triangles() {
    let c = cfg();
    // the square and the same square turned 45 degrees overlap in a regular octagon of
    // 2 (sqrt 2 - 1) s^2, 82.84 mm2 for a side of 10 mm, and the boxes are 10 mm tall
    let octagon = 2.0 * (2f64.sqrt() - 1.0) * 100.0 * 10.0;
    for (op, expected) in [
        (Op::Intersection, octagon),
        (Op::Union, 2000.0 - octagon),
        (Op::Difference, 1000.0 - octagon),
    ] {
        let mut d = two_cubes("45 deg", op);
        let r = d.rebuild(&c).unwrap();
        assert!(r.is_clean(), "{op:?} {r:?}");
        assert!(d.result().is_none(), "{op:?}");
        let mesh = d.result_mesh().unwrap().unwrap();
        crate::meshbool::is_closed(&mesh.triangles)
            .then_some(())
            .expect("closed");
        let volume = mesh.volume_nm3() / MM3 as f64;
        assert!(
            (volume - expected).abs() < 1e-3,
            "{op:?}: {volume} {expected}"
        );
    }
}

#[test]
fn a_turn_by_a_multiple_of_ninety_degrees_keeps_the_boxes_exact() {
    let c = cfg();
    let mut d = two_cubes("90 deg", Op::Union);
    d.rebuild(&c).unwrap();
    // the turned cube is another box of the same size, so the union is exact whole boxes
    assert!(d.skew(id(2)).is_none() && d.solid(id(2)).is_some());
    assert_eq!(d.result().unwrap().volume_nm3(), 1000 * MM3);
    let mut again = two_cubes("-270 deg", Op::Union);
    again.rebuild(&c).unwrap();
    assert_eq!(again.result(), d.result());
}

#[test]
fn a_solid_of_triangles_can_be_moved_and_repeated_but_not_grown() {
    let c = cfg();
    let mut d = two_cubes("30 deg", Op::Union);
    let s = &[("dx", "20 mm"), ("dy", "0 mm"), ("dz", "0 mm")];
    d.add_feature(id(5), "moved", Op::Move, &[id(2)], s, &c)
        .unwrap();
    d.add_feature(
        id(6),
        "row",
        Op::Array,
        &[id(2)],
        &[
            ("count", "3"),
            ("dx", "30 mm"),
            ("dy", "0 mm"),
            ("dz", "0 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(7), "fat", Op::Grow, &[id(2)], &[("by", "1 mm")], &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert_eq!(r.failed(), 1, "{r:?}");
    let fat = r.report(id(7)).unwrap();
    assert_eq!(fat.state, BuildState::Failed);
    assert!(fat.detail.contains("solid of triangles"), "{}", fat.detail);
    let volume = |n: u16| d.skew(id(n)).unwrap().volume_nm3() / MM3 as f64;
    assert!((volume(5) - 1000.0).abs() < 1e-6);
    assert!((volume(6) - 3000.0).abs() < 1e-6);
}

#[test]
fn a_difference_with_a_solid_of_several_boxes_is_exact_in_volume() {
    let c = cfg();
    let mut d = two_cubes("20 deg", Op::Difference);
    assert!(d.rebuild(&c).unwrap().is_clean());
    // an L of two boxes taken away from the turned cube
    let bar = |n: u16, name: &str, x: &str, sx: &str, sy: &str| {
        (
            id(n),
            name.to_owned(),
            [
                ("x", x.to_owned()),
                ("y", "0 mm".to_owned()),
                ("z", "0 mm".to_owned()),
                ("sx", sx.to_owned()),
                ("sy", sy.to_owned()),
                ("sz", "10 mm".to_owned()),
            ],
        )
    };
    for (n, name, x, sx, sy) in [
        (10, "foot", "0 mm", "10 mm", "3 mm"),
        (11, "wall", "0 mm", "3 mm", "10 mm"),
    ] {
        let (i, nm, p) = bar(n, name, x, sx, sy);
        let params: Vec<(&str, &str)> = p.iter().map(|(k, v)| (*k, v.as_str())).collect();
        d.add_feature(i, &nm, Op::Box, &[], &params, &c).unwrap();
    }
    d.add_feature(id(12), "ell", Op::Union, &[id(10), id(11)], &[], &c)
        .unwrap();
    d.add_feature(id(13), "cut", Op::Difference, &[id(2), id(12)], &[], &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let cut = d.skew(id(13)).unwrap();
    // the L covers 10x3 + 3x7 = 51 mm2 of the footprint of the turned cube, which fills it only
    // where the cube reaches: the volume is less than the whole cube and more than 0
    let v = cut.volume_nm3() / MM3 as f64;
    assert!(v > 400.0 && v < 1000.0, "{v}");
    assert!(crate::meshbool::is_closed(&cut.triangles));
}

#[test]
fn a_thread_is_a_rod_of_triangles_that_a_block_can_take_up_or_give() {
    let c = cfg();
    let mut d = dag();
    d.add_feature(
        id(1),
        "bolt",
        Op::Thread,
        &[],
        &[
            ("axis", "2"),
            ("x", "10 mm"),
            ("y", "10 mm"),
            ("z", "0 mm"),
            ("diameter", "6 mm"),
            ("pitch", "1 mm"),
            ("length", "8 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(2),
        "block",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "20 mm"),
            ("sy", "20 mm"),
            ("sz", "8 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(3), "tapped", Op::Difference, &[id(2), id(1)], &[], &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let rod = d.skew(id(1)).unwrap();
    let rod_volume = rod.volume_nm3() / MM3 as f64;
    // between the cylinder of the root and the one of the crests
    assert!(
        rod_volume > 8.0 * std::f64::consts::PI * 2.4 * 2.4
            && rod_volume < 8.0 * std::f64::consts::PI * 9.0
    );
    let tapped = d.skew(id(3)).unwrap();
    let left = tapped.volume_nm3() / MM3 as f64;
    assert!((left - (3200.0 - rod_volume)).abs() < 1.0e-3, "{left}");
    assert!(crate::meshbool::is_closed(&tapped.triangles));
    // along x the rod lies along the other axis
    let mut along_x = dag();
    along_x
        .add_feature(
            id(1),
            "bolt",
            Op::Thread,
            &[],
            &[
                ("axis", "0"),
                ("x", "0 mm"),
                ("y", "0 mm"),
                ("z", "0 mm"),
                ("diameter", "6 mm"),
                ("pitch", "1 mm"),
                ("length", "8 mm"),
            ],
            &c,
        )
        .unwrap();
    along_x.rebuild(&c).unwrap();
    let m = along_x.skew(id(1)).unwrap();
    let (lo, hi) = m.bounds().unwrap();
    assert!((hi[0] - lo[0] - 8.0e6).abs() < 1.0e3, "{lo:?} {hi:?}");
    assert!((hi[1] - lo[1] - 6.0e6).abs() < 1.0e3);
}

#[test]
fn the_booleans_of_triangles_work_at_every_angle_of_the_second_box() {
    let c = cfg();
    let mut report = String::new();
    for angle in [5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80, 85] {
        for op in [Op::Union, Op::Difference, Op::Intersection] {
            let mut d = two_cubes(&format!("{angle} deg"), op);
            let r = d.rebuild(&c).unwrap();
            report.push_str(&format!("{angle} {op:?} clean={}\n", r.is_clean()));
        }
    }
    assert!(!report.contains("clean=false"), "{report}");
}

#[test]
fn a_threaded_hole_is_a_block_less_a_rod_in_one_node() {
    let c = cfg();
    let mut d = dag();
    d.add_feature(
        id(1),
        "block",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "20 mm"),
            ("sy", "20 mm"),
            ("sz", "8 mm"),
        ],
        &c,
    )
    .unwrap();
    let hole = [
        ("axis", "2"),
        ("x", "10 mm"),
        ("y", "10 mm"),
        ("z", "-1 mm"),
        ("diameter", "6 mm"),
        ("pitch", "1 mm"),
        ("length", "10 mm"),
    ];
    d.add_feature(id(2), "tapped", Op::ThreadHole, &[id(1)], &hole, &c)
        .unwrap();
    // the same part made with a thread node and a difference
    d.add_feature(id(3), "bolt", Op::Thread, &[], &hole, &c)
        .unwrap();
    d.add_feature(id(4), "by_hand", Op::Difference, &[id(1), id(3)], &[], &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(r.is_clean(), "{r:?}");
    let one = d.skew(id(2)).unwrap();
    let two = d.skew(id(4)).unwrap();
    assert!(crate::meshbool::is_closed(&one.triangles));
    assert_eq!(one.triangles.len(), two.triangles.len());
    assert!((one.volume_nm3() - two.volume_nm3()).abs() < 1.0e6);
    // the hole goes through: the block lost the volume of the rod inside it (8 of its 10 mm)
    let rod = d.skew(id(3)).unwrap().volume_nm3() / MM3 as f64;
    let left = one.volume_nm3() / MM3 as f64;
    let inside = rod * 8.0 / 10.0;
    assert!(
        (left - (3200.0 - inside)).abs() < 0.05 * inside,
        "{left} {inside}"
    );
}

#[test]
fn a_threaded_hole_needs_a_solid_and_a_thread_that_can_be_made() {
    let c = cfg();
    let mut d = dag();
    let hole = [
        ("axis", "2"),
        ("x", "0 mm"),
        ("y", "0 mm"),
        ("z", "0 mm"),
        ("diameter", "6 mm"),
        ("pitch", "1 mm"),
        ("length", "5 mm"),
    ];
    assert!(d
        .add_feature(id(1), "alone", Op::ThreadHole, &[], &hole, &c)
        .is_err());
    d.add_feature(
        id(2),
        "block",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "10 mm"),
            ("sy", "10 mm"),
            ("sz", "5 mm"),
        ],
        &c,
    )
    .unwrap();
    // a pitch too coarse for the diameter: the node fails and says so
    let coarse = [
        ("axis", "2"),
        ("x", "5 mm"),
        ("y", "5 mm"),
        ("z", "0 mm"),
        ("diameter", "6 mm"),
        ("pitch", "6 mm"),
        ("length", "5 mm"),
    ];
    d.add_feature(id(3), "bad", Op::ThreadHole, &[id(2)], &coarse, &c)
        .unwrap();
    let r = d.rebuild(&c).unwrap();
    assert!(!r.is_clean());
}
