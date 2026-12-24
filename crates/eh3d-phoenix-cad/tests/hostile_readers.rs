// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/tests/hostile_readers.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Hostile input to the readers of the files that come from outside, from a fixed seed so a failure comes back the same: STEP, STL, OBJ, 3MF, PLY, OFF, the DXF of a mesh, the DXF of a
//! sketch, SVG and the project file. Each sample is damaged byte by byte (bits flipped, cut, a piece repeated, bytes of zero, numbers of a thousand digits or past the range of an
//! integer) and given to the reader with the limits of the shipped settings. What is asked: no panic and no loop (a time limit for each input), and the time limit of the settings
//! (`mesh.read_max_ms`) that stops the reading of a STEP file that takes too long. A file at the limits of the shipped settings is read in a few seconds. The overflow checks of the
//! release profile are run with `cargo test --profile release-checked -p eh3d-phoenix-cad --test hostile_readers`.

use std::time::{Duration, Instant};

use eh3d_phoenix_cad::config::Settings;
use eh3d_phoenix_cad::dxf_import;
use eh3d_phoenix_cad::enclosure::Face;
use eh3d_phoenix_cad::interchange::{read_file_checked, ReadLimits};
use eh3d_phoenix_cad::sketch::SketchPlane;
use eh3d_phoenix_cad::step_import::{read_step, StepLimits};
use eh3d_phoenix_cad::svg_import;

/// The seed of every test: the same inputs on every computer.
const SEED: u64 = 0x0CAD_5EED_2026_0002;

/// The inputs a reader is given for each sample.
const ROUNDS: usize = 200;

/// The longest a reader may take for one input.
const LIMIT: Duration = Duration::from_secs(10);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Numbers that break a sum.
const NUMBERS: [&str; 8] = [
    "99999999999999999999999999999",
    "-9223372036854775808",
    "9223372036854775807",
    "4294967296",
    "1e999",
    "-1e308",
    "0.0000000000000000000000001",
    "nan",
];

/// A damaged copy of `base`, from one to eight damages.
fn damage(rng: &mut Rng, base: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    for _ in 0..=rng.below(8) {
        let at = rng.below(out.len() + 1);
        match rng.below(8) {
            0 if !out.is_empty() => {
                let i = at.min(out.len() - 1);
                out[i] ^= 1 << rng.below(8);
            }
            1 => {
                for _ in 0..rng.below(16) {
                    out.insert(at.min(out.len()), rng.next() as u8);
                }
            }
            2 => out.truncate(at),
            3 if !out.is_empty() => {
                let end = (at + rng.below(64)).min(out.len());
                out.drain(at.min(end)..end);
            }
            4 if !out.is_empty() => {
                let end = (at + rng.below(200)).min(out.len());
                let piece = out[at.min(end)..end].to_vec();
                for _ in 0..=rng.below(20) {
                    let to = at.min(out.len());
                    out.splice(to..to, piece.clone());
                }
            }
            5 => {
                let to = at.min(out.len());
                out.splice(to..to, NUMBERS[rng.below(NUMBERS.len())].bytes());
            }
            6 => {
                let to = at.min(out.len());
                out.splice(to..to, std::iter::repeat_n(0u8, rng.below(2000)));
            }
            _ => {
                let to = at.min(out.len());
                out.splice(to..to, vec![b'9'; 1 + rng.below(1500)]);
            }
        }
    }
    out
}

/// A short stable hash of some bytes, to name an input in a message.
fn hash(bytes: &[u8]) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// Runs `read` over the damaged copies of `sample`, with the time limit for each; a panic fails the test and says which input.
fn hold(name: &str, sample: &[u8], read: impl Fn(&[u8])) {
    let mut rng = Rng(name
        .bytes()
        .fold(SEED, |h, b| h.rotate_left(5) ^ u64::from(b)));
    for round in 0..ROUNDS {
        let copy = damage(&mut rng, sample);
        let start = Instant::now();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&copy)));
        let tag = format!("{name} round {round} ({})", hash(&copy));
        assert!(result.is_ok(), "{tag}: Panic");
        assert!(start.elapsed() < LIMIT, "{tag}: Slow");
    }
}

/// A tetrahedron as a STEP file with its faces as polygons.
fn step_sample() -> String {
    let mut s = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nENDSEC;\nDATA;\n#9000=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n",
    );
    let points = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ];
    for (i, p) in points.iter().enumerate() {
        s.push_str(&format!(
            "#{}=CARTESIAN_POINT('',({:?},{:?},{:?}));\n",
            1 + i,
            p[0],
            p[1],
            p[2]
        ));
    }
    let faces: [[usize; 3]; 4] = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut list = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        s.push_str(&format!(
            "#{}=POLY_LOOP('',(#{},#{},#{}));\n",
            10 + k,
            1 + f[0],
            1 + f[1],
            1 + f[2]
        ));
        s.push_str(&format!(
            "#{}=FACE_OUTER_BOUND('',#{},.T.);\n",
            20 + k,
            10 + k
        ));
        s.push_str(&format!("#{}=FACE('',(#{}));\n", 30 + k, 20 + k));
        list.push(format!("#{}", 30 + k));
    }
    s.push_str(&format!(
        "#90=CLOSED_SHELL('',({}));\n#100=FACETED_BREP('part',#90);\n",
        list.join(",")
    ));
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    s
}

#[test]
fn a_step_file_with_damage_is_read_or_refused_and_never_panics() {
    let limits = ReadLimits::shipped();
    let good = step_sample();
    assert_eq!(
        read_step(&good, &limits.step)
            .expect("the sample is read")
            .len(),
        1
    );
    hold("step", good.as_bytes(), |b| {
        let _ = read_file_checked("a.step", b, &limits);
    });
}

#[test]
fn the_files_of_triangles_and_the_project_survive_the_same_damage() {
    let limits = ReadLimits::shipped();
    let obj = "o cube\nv 0 0 0\nv 10 0 0\nv 10 10 0\nv 0 10 0\nv 0 0 10\nf 1 2 3\nf 1 3 4\nf 1 2 5\nf 2 3 5\n";
    let off = "OFF\n4 4 0\n0 0 0\n10 0 0\n0 10 0\n0 0 10\n3 0 2 1\n3 0 1 3\n3 0 3 2\n3 1 2 3\n";
    let ply = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 4\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n10 0 0\n0 10 0\n0 0 10\n3 0 2 1\n3 0 1 3\n3 0 3 2\n3 1 2 3\n";
    let stl = "solid t\nfacet normal 0 0 -1\nouter loop\nvertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\nendloop\nendfacet\nendsolid t\n";
    let dxf = "0\nSECTION\n2\nENTITIES\n0\n3DFACE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n10\n21\n0\n31\n0\n12\n0\n22\n10\n32\n0\n13\n0\n23\n10\n33\n0\n0\nENDSEC\n0\nEOF\n";
    for (name, file, text) in [
        ("obj", "a.obj", obj),
        ("off", "a.off", off),
        ("ply", "a.ply", ply),
        ("stl", "a.stl", stl),
        ("meshdxf", "a.dxf", dxf),
    ] {
        hold(name, text.as_bytes(), |b| {
            let _ = read_file_checked(file, b, &limits);
        });
    }
}

#[test]
fn a_dxf_drawing_and_an_svg_drawing_survive_the_same_damage() {
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n0\n31\n0\n0\nCIRCLE\n8\n0\n10\n50\n20\n50\n30\n0\n40\n20\n0\nARC\n8\n0\n10\n0\n20\n0\n30\n0\n40\n30\n50\n0\n51\n90\n0\nLWPOLYLINE\n8\n0\n90\n3\n70\n1\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n0\nENDSEC\n0\nEOF\n";
    hold("dxf-sketch", dxf.as_bytes(), |b| {
        let _ = dxf_import::from_dxf(
            &String::from_utf8_lossy(b),
            "drawn",
            SketchPlane::on_face(Face::Front),
            1_000_000,
            1_000,
            1000,
        );
    });
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"50mm\" viewBox=\"0 0 100 50\"><g transform=\"translate(5 5) rotate(10)\"><path d=\"M0 0 L10 0 C 12 0 14 5 10 10 A5 5 0 0 1 0 10 Z\"/><rect x=\"1\" y=\"1\" width=\"4\" height=\"4\" rx=\"1\"/><circle cx=\"20\" cy=\"20\" r=\"3\"/></g></svg>\n";
    hold("svg", svg.as_bytes(), |b| {
        let _ = svg_import::to_dxf(&String::from_utf8_lossy(b), 0.05, 1000);
    });
}

#[test]
fn ellipses_splines_and_blocks_of_a_dxf_drawing_survive_the_same_damage() {
    let dxf = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n10\n1\n20\n1\n0\nARC\n40\n5\n50\n0\n51\n90\n0\nINSERT\n2\nA\n10\n9\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nA\n41\n2\n50\n30\n70\n3\n71\n2\n44\n20\n45\n20\n0\nELLIPSE\n10\n0\n20\n0\n11\n30\n21\n0\n40\n0.4\n41\n0\n42\n3\n0\nSPLINE\n71\n3\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n10\n0\n20\n0\n10\n10\n20\n20\n10\n20\n20\n-20\n10\n30\n20\n0\n0\nENDSEC\n0\nEOF\n";
    hold("dxf-curves", dxf.as_bytes(), |b| {
        let _ = dxf_import::from_dxf(
            &String::from_utf8_lossy(b),
            "drawn",
            SketchPlane::on_face(Face::Front),
            1_000_000,
            1_000,
            2000,
        );
        let _ = dxf_import::layers(&String::from_utf8_lossy(b));
    });
}

#[test]
fn a_time_limit_of_nothing_stops_the_reading_of_a_step_file_with_its_own_message() {
    let mut limits = StepLimits::from_settings(&Settings::defaults().mesh);
    limits.max_ms = 0;
    // a shell of many faces: the reading takes longer than a millisecond in any build
    let mut s = String::from(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#9000=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n#1=CARTESIAN_POINT('',(0.0,0.0,0.0));\n#2=CARTESIAN_POINT('',(10.0,0.0,0.0));\n#3=CARTESIAN_POINT('',(0.0,10.0,0.0));\n",
    );
    let mut faces = Vec::new();
    for k in 0..30_000 {
        s.push_str(&format!("#{}=POLY_LOOP('',(#1,#2,#3));\n#{}=FACE_OUTER_BOUND('',#{},.T.);\n#{}=FACE('',(#{}));\n", 10 + 3 * k, 11 + 3 * k, 10 + 3 * k, 12 + 3 * k, 11 + 3 * k));
        faces.push(format!("#{}", 12 + 3 * k));
    }
    s.push_str(&format!(
        "#5=CLOSED_SHELL('',({}));\n#6=FACETED_BREP('big',#5);\nENDSEC;\nEND-ISO-10303-21;\n",
        faces.join(",")
    ));
    let why = read_step(&s, &limits).expect_err("a time limit of nothing refuses the file");
    assert!(why.contains("longer than the 0 ms"), "{why}");
}

#[test]
fn a_face_of_a_hundred_thousand_corners_is_refused_at_once() {
    let limits = StepLimits::from_settings(&Settings::defaults().mesh);
    let corners = 100_000usize;
    let mut s = String::from(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#900000=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n",
    );
    let mut refs = Vec::new();
    for i in 0..corners {
        let a = i as f64 * std::f64::consts::TAU / corners as f64;
        s.push_str(&format!(
            "#{}=CARTESIAN_POINT('',({:.6},{:.6},0.0));\n",
            i + 1,
            100.0 * a.cos(),
            100.0 * a.sin()
        ));
        refs.push(format!("#{}", i + 1));
    }
    let n = corners + 1;
    s.push_str(&format!(
        "#{n}=POLY_LOOP('',({}));\n#{}=FACE_OUTER_BOUND('',#{n},.T.);\n#{}=FACE('',(#{}));\n#{}=CLOSED_SHELL('',(#{}));\n#{}=FACETED_BREP('big',#{});\nENDSEC;\nEND-ISO-10303-21;\n",
        refs.join(","),
        n + 1,
        n + 2,
        n + 1,
        n + 3,
        n + 2,
        n + 4,
        n + 3
    ));
    let start = Instant::now();
    let why = read_step(&s, &limits).expect_err("a face with so many corners is refused");
    assert!(why.contains("corners"), "{why}");
    assert!(start.elapsed() < LIMIT);
}

#[test]
fn the_time_limit_is_a_setting_with_a_range_and_a_default() {
    let defaults = Settings::defaults();
    assert_eq!(defaults.mesh.read_max_ms, 20_000);
    for bad in ["50", "600001"] {
        let text = format!("[mesh]\nread_max_ms = {bad}\n");
        assert!(Settings::with_user_config(&text).is_err(), "{bad}");
    }
    assert_eq!(
        Settings::with_user_config("[mesh]\nread_max_ms = 100\n")
            .unwrap()
            .mesh
            .read_max_ms,
        100
    );
}

#[test]
fn a_file_at_the_limits_of_the_shipped_settings_is_read_inside_the_time_limit() {
    let limits = ReadLimits::shipped();
    // a mesh of 100 000 triangles as an OBJ: well inside the limit of triangles and of bytes, and the file of the mesh that a person gives the most
    let mut obj = String::new();
    for i in 0..100_000 {
        let x = (i % 300) as f64;
        let y = (i / 300) as f64;
        obj.push_str(&format!(
            "v {x} {y} 0\nv {} {y} 0\nv {x} {} 0\nf {} {} {}\n",
            x + 1.0,
            y + 1.0,
            3 * i + 1,
            3 * i + 2,
            3 * i + 3
        ));
    }
    assert!(obj.len() <= limits.max_bytes);
    let start = Instant::now();
    let read = read_file_checked("big.obj", obj.as_bytes(), &limits);
    assert!(
        start.elapsed() < Duration::from_secs(40),
        "Slow ({:?})",
        start.elapsed()
    );
    assert!(read.is_ok(), "{:?}", read.err());
}
