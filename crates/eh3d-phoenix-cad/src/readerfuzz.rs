// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/readerfuzz.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! One test that damages the files the program itself writes, with a fixed seed, and gives them to
//! every reader of the same kind of file: whatever the damage, a reader answers with a value or
//! with a text that says what is wrong, and never panics, never runs past the limits it was given
//! and never reads outside the bytes it has. The files are the ones of the writers of this
//! library (STL, OBJ, OFF, PLY, 3MF, GLB, the project file and the history), so the test needs no
//! file from another program.

use crate::catalog::Library;
use crate::config::Settings;
use crate::featuredag::{FeatureDag, HistorySettings, Op};
use crate::follow;
use crate::glb;
use crate::interchange;
use crate::iso286::{Class, Table};
use crate::mechanical::{Mechanical, MECHANICAL_DOMAIN};
use crate::mesh::{read_stl, stl_ascii, stl_binary, Mesh};
use crate::paramreport::parse_limits;
use crate::prism::{Limits, Prism, Solid};
use crate::project::Document;
use crate::sketch::settings::SketchSettings;
use crate::sketch::{domain as sketch_domain, file as sketch_file};
use crate::stlsolid;
use crate::threemf;
use crate::tolstack::parse_link;
use crate::variants::VariantSet;
use crate::zipread::ZipLimits;
use crate::{off, ply, stlread, Length};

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

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A damaged copy: flipped bytes, a cut, bytes inserted, a piece repeated or a byte set to an
/// extreme value; one of them, chosen by the seed.
fn damage(good: &[u8], seed: &mut Seed) -> Vec<u8> {
    let mut v = good.to_vec();
    if v.is_empty() {
        return vec![seed.below(256) as u8];
    }
    match seed.below(5) {
        0 => {
            for _ in 0..1 + seed.below(8) {
                let at = seed.below(v.len());
                v[at] ^= 1 << seed.below(8);
            }
        }
        1 => v.truncate(seed.below(v.len())),
        2 => {
            let at = seed.below(v.len() + 1);
            for _ in 0..1 + seed.below(16) {
                v.insert(at, seed.below(256) as u8);
            }
        }
        3 => {
            let a = seed.below(v.len());
            let b = a + seed.below((v.len() - a).min(64) + 1);
            let piece = v[a..b].to_vec();
            let at = seed.below(v.len() + 1);
            v.splice(at..at, piece);
        }
        _ => {
            let at = seed.below(v.len());
            v[at] = [0x00, 0xFF, 0x7F, 0x80][seed.below(4)];
        }
    }
    v
}

fn cube() -> Mesh {
    let vertices = vec![
        [0.0, 0.0, 0.0],
        [10.0e6, 0.0, 0.0],
        [10.0e6, 10.0e6, 0.0],
        [0.0, 10.0e6, 0.0],
        [0.0, 0.0, 10.0e6],
        [10.0e6, 0.0, 10.0e6],
        [10.0e6, 10.0e6, 10.0e6],
        [0.0, 10.0e6, 10.0e6],
    ];
    let triangles = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Mesh {
        vertices,
        triangles,
    }
}

fn solid() -> Solid {
    let l = |mm| Length::from_mm(mm).unwrap();
    Solid::from_prisms(
        &[
            Prism::new([l(0), l(0), l(0)], [l(10), l(10), l(10)]).unwrap(),
            Prism::new([l(10), l(0), l(0)], [l(5), l(5), l(5)]).unwrap(),
        ],
        &Limits::default(),
    )
    .unwrap()
}

fn project_bytes() -> Vec<u8> {
    let c = Settings::defaults();
    let id =
        |n: u16| crate::enclosure::Id::from_parts(1_700_000_000_000, n, u64::from(n) + 9).unwrap();
    let mut d = FeatureDag::new(HistorySettings::defaults());
    d.add_parameter(id(1), "side", "10 mm", &c).unwrap();
    d.add_feature(
        id(2),
        "cube",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "side"),
            ("sy", "side"),
            ("sz", "side"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(3),
        "both",
        Op::Mirror,
        &[id(2)],
        &[("axis", "0"), ("at", "-1 mm")],
        &c,
    )
    .unwrap();
    d.add_feature(
        id(4),
        "turned",
        Op::Rotate,
        &[id(3)],
        &[
            ("axis", "2"),
            ("quarters", "1"),
            ("cx", "0 mm"),
            ("cy", "0 mm"),
            ("cz", "0 mm"),
        ],
        &c,
    )
    .unwrap();
    let mut doc = Document::new();
    doc.set_history(&d).unwrap();
    doc.to_bytes()
}

#[test]
fn damaged_files_never_panic_a_reader_nor_pass_its_limits() {
    let mesh = cube();
    let named: [(&str, &Mesh); 1] = [("cube", &mesh)];
    let c = Settings::defaults();
    let zip = ZipLimits {
        max_entries: 64,
        max_entry_bytes: 1 << 20,
        max_total_bytes: 4 << 20,
    };
    let stl_b = stl_binary(&named);
    let stl_a = stl_ascii(&named).into_bytes();
    let stl_s = stlsolid::solid_to_stl(&solid(), 10_000, &Limits::default()).unwrap();
    let obj = interchange::obj(&named).into_bytes();
    let off_text = off::write(&named).into_bytes();
    let ply_a = ply::write_ascii(&named).into_bytes();
    let ply_b = ply::write_binary(&named);
    let mf = interchange::three_mf(&named);
    let glb_bytes = glb::solid_to_glb(&solid(), "fuzz", 10_000).unwrap();
    let scene_mesh = cube();
    let scene_bytes = crate::glbscene::scene_to_glb(
        &[crate::glbscene::SceneBody {
            name: "fuzz",
            material: "PLA",
            mesh: &scene_mesh,
        }],
        40,
        10_000,
    )
    .unwrap();
    let project = project_bytes();
    let history = Document::from_bytes(&project, 1 << 20)
        .unwrap()
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .unwrap()
        .to_bytes();
    let mut seed = Seed(0xf0cc_ac1d);
    let cap = 20usize;
    for round in 0..250 {
        for good in [&stl_b, &stl_a, &stl_s] {
            let bad = damage(good, &mut seed);
            if let Ok(file) = stlread::read(&bad, cap) {
                let total: usize = file.solids.iter().map(|(_, t)| t.len()).sum();
                assert!(
                    total <= cap,
                    "round {round}: {total} triangles past the limit"
                );
            }
            let _ = read_stl(&bad);
        }
        let bad = damage(&obj, &mut seed);
        let _ = interchange::read_obj(&String::from_utf8_lossy(&bad));
        let bad = damage(&off_text, &mut seed);
        let _ = off::read(&String::from_utf8_lossy(&bad), cap);
        for good in [&ply_a, &ply_b] {
            let bad = damage(good, &mut seed);
            let _ = ply::read(&bad, cap);
        }
        let bad = damage(&mf, &mut seed);
        let _ = threemf::read_package(&bad, &zip, cap);
        let _ = interchange::read_stored_zip(&bad);
        let bad = damage(&glb_bytes, &mut seed);
        let _ = glb::check_glb(&bad);
        let bad = damage(&scene_bytes, &mut seed);
        let _ = crate::glbscene::read_scene(&bad);
        let bad = damage(&project, &mut seed);
        if let Ok(doc) = Document::from_bytes(&bad, 1 << 20) {
            if let Ok(Some(mut dag)) = doc.history(HistorySettings::defaults(), &c) {
                // a history that is read must be built or refused, never panic
                let _ = dag.rebuild(&c);
            }
        }
        let bad = damage(&history, &mut seed);
        if let Ok(mut dag) = FeatureDag::from_bytes(&bad, HistorySettings::defaults(), &c) {
            let _ = dag.rebuild(&c);
        }
    }
}

/// A history with grow, shrink and shell nodes, whose distances the damage can make anything.
fn shell_history() -> Vec<u8> {
    let c = Settings::defaults();
    let id =
        |n: u16| crate::enclosure::Id::from_parts(1_700_000_000_000, n, u64::from(n) + 9).unwrap();
    let mut d = FeatureDag::new(HistorySettings::defaults());
    d.add_feature(
        id(1),
        "block",
        Op::Box,
        &[],
        &[
            ("x", "0 mm"),
            ("y", "0 mm"),
            ("z", "0 mm"),
            ("sx", "12 mm"),
            ("sy", "8 mm"),
            ("sz", "6 mm"),
        ],
        &c,
    )
    .unwrap();
    d.add_feature(id(2), "fat", Op::Grow, &[id(1)], &[("by", "1 mm")], &c)
        .unwrap();
    d.add_feature(id(3), "thin", Op::Shrink, &[id(2)], &[("by", "0.5 mm")], &c)
        .unwrap();
    d.add_feature(id(4), "hull", Op::Shell, &[id(3)], &[("by", "2 mm")], &c)
        .unwrap();
    d.set_tip(Some(id(4)), &c).unwrap();
    let mut doc = Document::new();
    doc.set_history(&d).unwrap();
    doc.to_bytes()
}

#[test]
fn damaged_exports_of_a_solid_and_damaged_shell_histories_never_panic() {
    let c = Settings::defaults();
    let lim = Limits::default();
    let project = shell_history();
    let mut dag = Document::from_bytes(&project, 1 << 20)
        .unwrap()
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .unwrap();
    dag.rebuild(&c).unwrap();
    let hull = dag.result().unwrap().clone();
    assert!(!hull.is_empty());
    let files: Vec<(String, Vec<u8>)> = stlsolid::FileFormat::ALL
        .into_iter()
        .map(|f| {
            (
                format!("hull.{}", f.extension()),
                stlsolid::solid_to_file(&hull, f, "hull", 100_000, &lim).unwrap(),
            )
        })
        .collect();
    let history = Document::from_bytes(&project, 1 << 20)
        .unwrap()
        .history(HistorySettings::defaults(), &c)
        .unwrap()
        .unwrap()
        .to_bytes();
    let mut seed = Seed(0x5e11_f0cc);
    for _ in 0..200 {
        for (name, good) in &files {
            let bad = damage(good, &mut seed);
            // the reader of the extension answers with a value or with a text, never a panic
            let _ = interchange::read_file_bytes(name, &bad);
        }
        let bad = damage(&project, &mut seed);
        if let Ok(doc) = Document::from_bytes(&bad, 1 << 20) {
            if let Ok(Some(mut dag)) = doc.history(HistorySettings::defaults(), &c) {
                let _ = dag.rebuild(&c);
            }
        }
        let bad = damage(&history, &mut seed);
        if let Ok(mut dag) = FeatureDag::from_bytes(&bad, HistorySettings::defaults(), &c) {
            let _ = dag.rebuild(&c);
            if let Some(s) = dag.result() {
                // whatever the damage left, what is written from it is a file or a refusal
                let _ = stlsolid::solid_to_file(s, stlsolid::FileFormat::Obj, "x", 10_000, &lim);
            }
        }
    }
}

#[test]
fn the_damage_itself_is_the_same_on_every_system() {
    // the seed gives the same damaged bytes everywhere, so a failure can be reproduced
    let mut seed = Seed(7);
    let a = damage(b"0123456789abcdef", &mut seed);
    let mut again = Seed(7);
    assert_eq!(a, damage(b"0123456789abcdef", &mut again));
}

/// The files a person writes or edits by hand and the domains of a project file that the test
/// above does not reach: settings, libraries of parts, sketches, variable links, variants, the
/// recipe of the enclosure, the table of limits and fits, the limits of the parameters and the
/// links of a chain of tolerances.
#[test]
fn damaged_settings_libraries_and_domains_never_panic_a_reader() {
    let c = Settings::defaults();
    let ss = SketchSettings::defaults();
    let sketch = sketch_file::from_text(include_str!("../examples/box.phoenixsketch"))
        .expect("the example sketch");
    let sketches = sketch_domain::to_bytes(&[sketch], &ss).unwrap();
    let mechanical: Vec<Vec<u8>> = [
        &include_bytes!("../examples/box.phoenixproj")[..],
        &include_bytes!("../examples/plate.phoenixproj")[..],
    ]
    .into_iter()
    .map(|bytes| {
        let doc = Document::from_bytes(bytes, 1 << 20).unwrap();
        doc.get(MECHANICAL_DOMAIN).unwrap().data.clone()
    })
    .collect();
    let libraries: [&[u8]; 3] = [
        include_bytes!("../examples/chassis.phoenixlib"),
        include_bytes!("../examples/metric-screws.phoenixlib"),
        include_bytes!("../examples/vslot.phoenixlib"),
    ];
    let settings = crate::config::DEFAULT_CONFIG.as_bytes();
    let table_text = include_bytes!("../phoenix-cad-iso286.default.cfg");
    let links = b"PHOENIX-CAD-LINKS 1\nfollow side plate 3\nfollow depth plate 4\n";
    let variants =
        b"PHOENIX-CAD-VARIANTS 3\nvariant wide\nset side 40000000\nnumber n 3000000000\nangle a 45000000000\noff base\n";
    let limits = b"wall.min = 1 mm\nwall.max = 5 mm\nwall.step = 0.5 mm\n";
    let chain: &[u8] = b"shaft=-20.5:+0.1:-0.05";
    let table = Table::shipped();
    let mut seed = Seed(0x7e97_f11e);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    for _ in 0..200 {
        let _ = Settings::with_user_config(&text(&damage(settings, &mut seed)));
        for good in libraries {
            let _ = Library::from_text(&text(&damage(good, &mut seed)), &c.design.catalog);
        }
        let _ = sketch_domain::from_bytes(&damage(&sketches, &mut seed), &ss);
        for good in &mechanical {
            let bad = damage(good, &mut seed);
            if let Ok(m) = Mechanical::from_bytes(&bad, &c.expr, &c.mechanical) {
                // a recipe that is read is built or refused
                let _ = m.build(&c.constants, &c.expr);
            }
        }
        let _ = follow::from_bytes(&damage(links, &mut seed));
        let _ = VariantSet::from_bytes(&damage(variants, &mut seed), &c.variants);
        let _ = Table::parse(&text(&damage(table_text, &mut seed)));
        let _ = parse_limits(&text(&damage(limits, &mut seed)));
        let bad = text(&damage(chain, &mut seed));
        let _ = parse_link(&bad, &table);
        let _ = Class::parse(&bad);
    }
}
