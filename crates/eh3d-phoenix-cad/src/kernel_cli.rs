// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/kernel_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line of the tools of the geometry kernel: `mesh-bool` (the union, the difference
//! and the intersection of two solids of triangles), `mesh-round` (rounding a straight edge),
//! `mesh-thread` (a threaded rod), `sketch-ellipse` and `sketch-spline` (outlines for a sketch
//! as a DXF drawing) and `tolerance-stack` (the gap a chain of dimensions leaves). Each answers
//! with a text and whether everything was in order (exit 0 for yes, 1 for no), the way the
//! commands of [`crate::mesh_cli`] do. A file is never written over one that exists unless
//! `--overwrite` is given.

use std::fs;
use std::path::PathBuf;

use crate::curves;
use crate::export::write_bytes;
use crate::interchange::Body;
use crate::iso286;
use crate::lang::{fill, Msg};
use crate::measurecmd;
use crate::mesh::P3;
use crate::mesh_cli::{point_nm, read_input, schema_of, write_out};
use crate::meshbool::{self, Op};
use crate::roundedge;
use crate::sketch::settings::SketchSettings;
use crate::thread;
use crate::tolstack;
use crate::tools_cli::{load_settings, Args};
use crate::window::error_text;

/// The commands of this module, for the program to know which words are theirs.
pub const COMMANDS: [&str; 6] = [
    "mesh-bool",
    "mesh-round",
    "mesh-thread",
    "sketch-ellipse",
    "sketch-spline",
    "tolerance-stack",
];

/// Runs one of the commands of [`COMMANDS`] and returns what it prints and whether all was in order.
pub fn run(command: &str, args: &[String]) -> Result<(String, bool), String> {
    match command {
        "mesh-bool" => boolean(args),
        "mesh-round" => round(args),
        "mesh-thread" => thread_rod(args),
        "sketch-ellipse" => ellipse(args),
        "sketch-spline" => spline(args),
        "tolerance-stack" => stack(args),
        other => Err(format!("{other}: unknown command (see help)")),
    }
}

fn mm_of(text: &str, a: &Args) -> Result<f64, String> {
    Ok(measurecmd::length_or_mm(text)
        .map_err(|e| error_text(&e, a.lang))?
        .get() as f64
        / 1.0e6)
}

fn max_triangles(a: &Args) -> Result<usize, String> {
    match a.value("--max-triangles") {
        None => Ok(meshbool::DEFAULT_MAX_TRIANGLES),
        Some(t) => t
            .parse::<usize>()
            .ok()
            .filter(|n| (12..=20_000_000).contains(n))
            .ok_or_else(|| format!("{t}: --max-triangles is a whole number from 12 to 20000000")),
    }
}

/// `mesh-bool FIRST SECOND OUT --op union|difference|intersection`.
fn boolean(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--op", "--max-triangles", "--schema"],
        &["--ascii", "--overwrite"],
    )?;
    let [first, second, output] = a.words.as_slice() else {
        return Err(
            "mesh-bool needs the first file, the second file and the file to write".to_owned(),
        );
    };
    let op = a
        .value("--op")
        .ok_or("mesh-bool needs --op union, difference or intersection")?;
    let op =
        Op::parse(op).ok_or_else(|| format!("{op}: --op is union, difference or intersection"))?;
    let max = max_triangles(&a)?;
    let (bodies, mut text, _, ui) = read_input(&PathBuf::from(first), a.value("--config"), a.lang)?;
    let (others, more, _, _) = read_input(&PathBuf::from(second), a.value("--config"), a.lang)?;
    text.push_str(&more);
    // the second file may hold several solids: they are one solid, their union
    let mut other = others[0].mesh.clone();
    for b in &others[1..] {
        other = meshbool::boolean(&other, &b.mesh, Op::Union, max)
            .map_err(|e| format!("{second}: {e}"))?
            .mesh;
    }
    let mut kept: Vec<Body> = Vec::new();
    let mut ok = true;
    for body in &bodies {
        let r = meshbool::boolean(&body.mesh, &other, op, max)
            .map_err(|e| format!("{}: {e}", body.name))?;
        if r.mesh.triangles.is_empty() {
            text.push_str(&fill(Msg::MeshBoolEmpty.tr(a.lang), &[&body.name]));
            text.push('\n');
            ok = false;
            continue;
        }
        text.push_str(&fill(
            Msg::MeshBoolDone.tr(a.lang),
            &[
                &body.name,
                &format!("{:.6}", r.mesh.volume_nm3() / 1.0e18),
                &r.mesh.triangles.len().to_string(),
            ],
        ));
        text.push('\n');
        if !r.closed {
            text.push_str(&fill(Msg::MeshBoolOpen.tr(a.lang), &[&body.name]));
            text.push('\n');
            ok = false;
        }
        kept.push(Body::new(body.name.clone(), r.mesh));
    }
    if kept.is_empty() {
        return Ok((text, false));
    }
    text.push_str(&write_out(
        &PathBuf::from(output),
        &kept,
        &a,
        &ui,
        schema_of(&a)?,
    )?);
    Ok((text, ok))
}

/// `mesh-round FILE OUT --edge A..B --radius LENGTH [--segments N]`.
fn round(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--edge",
            "--radius",
            "--segments",
            "--max-triangles",
            "--schema",
        ],
        &["--ascii", "--overwrite"],
    )?;
    let [input, output] = a.words.as_slice() else {
        return Err("mesh-round needs the file to read and the file to write".to_owned());
    };
    let edge = a
        .value("--edge")
        .ok_or("mesh-round needs --edge X:Y:Z..X:Y:Z")?;
    let (from, to) = edge
        .split_once("..")
        .ok_or_else(|| format!("{edge}: an edge is written X:Y:Z..X:Y:Z"))?;
    let (p, q) = (point_nm(from, a.lang)?, point_nm(to, a.lang)?);
    let mm = |v: P3| [v[0] / 1.0e6, v[1] / 1.0e6, v[2] / 1.0e6];
    let radius = mm_of(
        a.value("--radius")
            .ok_or("mesh-round needs --radius LENGTH")?,
        &a,
    )?;
    let segments = match a.value("--segments") {
        None => 32,
        Some(t) => t
            .parse::<u32>()
            .map_err(|_| format!("{t}: --segments must be a whole number"))?,
    };
    let max = max_triangles(&a)?;
    let (bodies, mut text, _, ui) = read_input(&PathBuf::from(input), a.value("--config"), a.lang)?;
    let mut out: Vec<Body> = Vec::new();
    let mut done = 0;
    let mut first_error = None;
    let mut ok = true;
    for body in &bodies {
        match roundedge::round_edge(&body.mesh, mm(p), mm(q), radius, segments, max) {
            Ok(r) => {
                done += 1;
                text.push_str(&fill(
                    Msg::MeshRoundDone.tr(a.lang),
                    &[
                        &body.name,
                        &format!("{:.6}", r.mesh.volume_nm3() / 1.0e18),
                        &r.mesh.triangles.len().to_string(),
                    ],
                ));
                text.push('\n');
                if !r.closed {
                    text.push_str(&fill(Msg::MeshBoolOpen.tr(a.lang), &[&body.name]));
                    text.push('\n');
                    ok = false;
                }
                out.push(Body::new(body.name.clone(), r.mesh));
            }
            Err(e) => {
                first_error.get_or_insert(e);
                out.push(Body::new(body.name.clone(), body.mesh.clone()));
            }
        }
    }
    if done == 0 {
        text.push_str(Msg::MeshRoundNone.tr(a.lang));
        text.push('\n');
        if let Some(e) = first_error {
            return Err(format!("{text}{e}"));
        }
        return Ok((text, false));
    }
    text.push_str(&write_out(
        &PathBuf::from(output),
        &out,
        &a,
        &ui,
        schema_of(&a)?,
    )?);
    Ok((text, ok))
}

/// `mesh-thread OUT --diameter L --pitch L --length L [--segments N]`.
fn thread_rod(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--diameter",
            "--pitch",
            "--length",
            "--segments",
            "--schema",
        ],
        &["--ascii", "--overwrite"],
    )?;
    let output = PathBuf::from(a.only_word("file to write")?);
    let get = |flag: &str| -> Result<f64, String> {
        mm_of(
            a.value(flag)
                .ok_or_else(|| format!("mesh-thread needs {flag} LENGTH"))?,
            &a,
        )
    };
    let segments = match a.value("--segments") {
        None => 32,
        Some(t) => t
            .parse::<u32>()
            .map_err(|_| format!("{t}: --segments must be a whole number"))?,
    };
    let rod = thread::rod(&thread::Spec {
        diameter_mm: get("--diameter")?,
        pitch_mm: get("--pitch")?,
        length_mm: get("--length")?,
        segments,
    })?;
    let (_, ui) = load_settings(a.value("--config"))?;
    let mut text = fill(
        Msg::MeshThreadDone.tr(a.lang),
        &[
            &format!("{}", get("--diameter")?),
            &format!("{}", get("--pitch")?),
            &format!("{:.4}", rod.length_mm),
            &format!("{:.4}", rod.root_diameter_mm),
            &rod.mesh.triangles.len().to_string(),
        ],
    );
    text.push('\n');
    text.push_str(&write_out(
        &output,
        &[Body::new("thread", rod.mesh)],
        &a,
        &ui,
        schema_of(&a)?,
    )?);
    Ok((text, true))
}

/// The tolerance of the chords: the option, or `sketch.profile_chord` of the settings.
fn chord(a: &Args) -> Result<f64, String> {
    match a.value("--tolerance") {
        Some(t) => mm_of(t, a),
        None => match a.value("--config") {
            Some(c) => {
                let text = fs::read_to_string(c).map_err(|e| format!("{c}: {e}"))?;
                Ok(SketchSettings::with_user_config(&text)
                    .map_err(|e| format!("{c}: {e}"))?
                    .profile_chord)
            }
            None => Ok(SketchSettings::defaults().profile_chord),
        },
    }
}

fn write_drawing(a: &Args, points: &[curves::Pt], closed: bool) -> Result<String, String> {
    let output = PathBuf::from(a.only_word("file to write")?);
    let (_, ui) = load_settings(a.value("--config"))?;
    let bytes = curves::polyline_dxf(points, closed).into_bytes();
    write_bytes(
        &output,
        &bytes,
        a.has("--overwrite"),
        None,
        ui.export.max_kib,
    )
    .map_err(|e| error_text(&e, a.lang))?;
    Ok(format!(
        "{}\n",
        fill(
            Msg::CurveWrote.tr(a.lang),
            &[&points.len().to_string(), &output.display().to_string()]
        )
    ))
}

fn point2(text: &str, a: &Args) -> Result<curves::Pt, String> {
    let (x, y) = text
        .split_once(':')
        .ok_or_else(|| format!("{text}: a point is written X:Y"))?;
    Ok((mm_of(x, a)?, mm_of(y, a)?))
}

/// `sketch-ellipse OUT.dxf --semi-a L --semi-b L [--center X:Y] [--turn DEGREES] [--tolerance L]`.
fn ellipse(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--semi-a",
            "--semi-b",
            "--center",
            "--turn",
            "--tolerance",
        ],
        &["--overwrite"],
    )?;
    let centre = match a.value("--center") {
        Some(t) => point2(t, &a)?,
        None => (0.0, 0.0),
    };
    let turn = match a.value("--turn") {
        Some(t) => t
            .parse::<f64>()
            .map_err(|_| format!("{t}: --turn is an angle in degrees"))?,
        None => 0.0,
    };
    let semi = |flag: &str| {
        mm_of(
            a.value(flag)
                .ok_or_else(|| format!("sketch-ellipse needs {flag} LENGTH"))?,
            &a,
        )
    };
    let points = curves::ellipse(
        centre,
        semi("--semi-a")?,
        semi("--semi-b")?,
        turn,
        chord(&a)?,
    )?;
    let text = write_drawing(&a, &points, true)?;
    Ok((text, true))
}

/// `sketch-spline OUT.dxf --points X:Y,X:Y,... [--closed] [--tolerance L]`.
fn spline(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--points", "--tolerance"],
        &["--closed", "--overwrite"],
    )?;
    let list = a
        .value("--points")
        .ok_or("sketch-spline needs --points X:Y,X:Y,...")?;
    let through: Vec<curves::Pt> = list
        .split(',')
        .map(|p| point2(p.trim(), &a))
        .collect::<Result<_, _>>()?;
    let closed = a.has("--closed");
    let points = curves::spline(&through, closed, chord(&a)?)?;
    let text = write_drawing(&a, &points, closed)?;
    Ok((text, true))
}

fn number(v: f64) -> String {
    format!("{v:.6}")
}

/// `tolerance-stack LINK... [--table FILE] [--csv]`: each link is `[NAME=][+|-]NOMINAL[:TOL|:UP:LOW|:CLASS]`.
fn stack(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--table"], &["--csv"])?;
    let table = match a.value("--table") {
        Some(path) => {
            let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            iso286::Table::parse(&text).map_err(|e| format!("{path}: {e}"))?
        }
        None => iso286::Table::shipped(),
    };
    let links: Vec<tolstack::Link> = a
        .words
        .iter()
        .map(|w| tolstack::parse_link(w, &table))
        .collect::<Result<_, _>>()?;
    let s = tolstack::stack(&links)?;
    if a.has("--csv") {
        let mut out = String::from("name,sign,nominal_mm,upper_mm,lower_mm,share_pct\n");
        for (l, (_, share)) in links.iter().zip(&s.shares) {
            out.push_str(&format!(
                "{},{},{},{},{},{:.3}\n",
                l.name.replace(',', ";"),
                if l.sign > 0.0 { "+" } else { "-" },
                number(l.nominal),
                number(l.upper),
                number(l.lower),
                share
            ));
        }
        out.push_str(&format!(
            "nominal,,{},,,\nworst_min,,{},,,\nworst_max,,{},,,\nrss_mean,,{},,,\nrss_half,,{},,,\n",
            number(s.nominal),
            number(s.worst_min),
            number(s.worst_max),
            number(s.rss_mean),
            number(s.rss_half)
        ));
        return Ok((out, true));
    }
    let mut out = String::new();
    let lines = [
        fill(Msg::StackNominal.tr(a.lang), &[&number(s.nominal)]),
        fill(
            Msg::StackWorst.tr(a.lang),
            &[&number(s.worst_min), &number(s.worst_max)],
        ),
        fill(
            Msg::StackRss.tr(a.lang),
            &[
                &number(s.rss_mean),
                &number(s.rss_half),
                &number(s.rss_mean - s.rss_half),
                &number(s.rss_mean + s.rss_half),
            ],
        ),
    ];
    for l in lines {
        out.push_str(&l);
        out.push('\n');
    }
    for (name, share) in &s.shares {
        out.push_str(&fill(
            Msg::StackShare.tr(a.lang),
            &[name, &format!("{share:.1}")],
        ));
        out.push('\n');
    }
    if !table.verified
        && a.words.iter().any(|w| {
            w.split(':')
                .nth(1)
                .is_some_and(|t| t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        })
    {
        out.push_str(Msg::IsoUnverified.tr(a.lang));
        out.push('\n');
    }
    Ok((out, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "eh3d-kernel-cli-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn s(p: &Path) -> String {
        p.display().to_string()
    }

    /// The number that follows `marker` in a report.
    fn volume_in(text: &str, marker: &str) -> f64 {
        let at = text.find(marker).unwrap() + marker.len();
        text[at..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }

    fn cube_file(dir: &Path, name: &str, lo: f64, hi: f64) -> PathBuf {
        let mut m = crate::mesh::Mesh::default();
        for z in [lo, hi] {
            for y in [lo, hi] {
                for x in [lo, hi] {
                    m.vertices.push([x * 1.0e6, y * 1.0e6, z * 1.0e6]);
                }
            }
        }
        for q in [
            [0u32, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ] {
            m.triangles.push([q[0], q[1], q[2]]);
            m.triangles.push([q[0], q[2], q[3]]);
        }
        let path = dir.join(name);
        fs::write(&path, crate::mesh::stl_binary(&[("solid", &m)])).unwrap();
        path
    }

    #[test]
    fn two_files_make_a_union_a_difference_and_an_intersection() {
        let dir = folder();
        let a = cube_file(&dir, "a.stl", 0.0, 10.0);
        let b = cube_file(&dir, "b.stl", 5.0, 15.0);
        for (op, volume) in [
            ("union", 1875.0),
            ("difference", 875.0),
            ("intersection", 125.0),
        ] {
            let out = dir.join(format!("{op}.stl"));
            let (text, ok) =
                run("mesh-bool", &args(&[&s(&a), &s(&b), &s(&out), "--op", op])).unwrap();
            assert!(ok, "{text}");
            let got = volume_in(&text, "solid: ");
            assert!((got - volume).abs() < 1.0e-3, "{op}: {text}");
            assert!(out.exists());
        }
        // not over a file that exists, unless asked
        let out = dir.join("union.stl");
        assert!(run(
            "mesh-bool",
            &args(&[&s(&a), &s(&b), &s(&out), "--op", "union"])
        )
        .is_err());
        assert!(run(
            "mesh-bool",
            &args(&[&s(&a), &s(&b), &s(&out), "--op", "union", "--overwrite"])
        )
        .is_ok());
        // what is wrong
        assert!(run(
            "mesh-bool",
            &args(&[&s(&a), &s(&b), &s(&dir.join("x.stl"))])
        )
        .is_err());
        assert!(run(
            "mesh-bool",
            &args(&[&s(&a), &s(&b), &s(&dir.join("x.stl")), "--op", "xor"])
        )
        .is_err());
        assert!(run("mesh-bool", &args(&[&s(&a), "--op", "union"])).is_err());
        // two cubes that do not meet have an empty intersection: exit 1 and nothing written
        let far = cube_file(&dir, "far.stl", 30.0, 40.0);
        let none = dir.join("none.stl");
        let (text, ok) = run(
            "mesh-bool",
            &args(&[&s(&a), &s(&far), &s(&none), "--op", "intersection"]),
        )
        .unwrap();
        assert!(!ok && text.contains("nothing is left"), "{text}");
        assert!(!none.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_edge_is_rounded_and_a_wrong_edge_is_refused() {
        let dir = folder();
        let a = cube_file(&dir, "a.stl", 0.0, 10.0);
        let out = dir.join("round.stl");
        let (text, ok) = run(
            "mesh-round",
            &args(&[
                &s(&a),
                &s(&out),
                "--edge",
                "10:10:0..10:10:10",
                "--radius",
                "2",
            ]),
        )
        .unwrap();
        assert!(ok, "{text}");
        let got = volume_in(&text, "edge rounded, ");
        assert!((got - 991.4).abs() < 0.3, "{text}");
        let mid = dir.join("mid.stl");
        assert!(run(
            "mesh-round",
            &args(&[&s(&a), &s(&mid), "--edge", "5:5:1..5:5:9", "--radius", "1"])
        )
        .is_err());
        assert!(!mid.exists());
        assert!(run("mesh-round", &args(&[&s(&a), &s(&mid), "--radius", "1"])).is_err());
        assert!(run(
            "mesh-round",
            &args(&[&s(&a), &s(&mid), "--edge", "10:10:0", "--radius", "1"])
        )
        .is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_thread_is_written_and_a_bad_one_is_refused() {
        let dir = folder();
        let out = dir.join("m8.stl");
        let (text, ok) = run(
            "mesh-thread",
            &args(&[
                &s(&out),
                "--diameter",
                "8",
                "--pitch",
                "1.25",
                "--length",
                "10",
            ]),
        )
        .unwrap();
        assert!(ok && out.exists(), "{text}");
        assert!(
            text.contains("Thread of 8 mm with a pitch of 1.25 mm"),
            "{text}"
        );
        let other = dir.join("bad.stl");
        assert!(run(
            "mesh-thread",
            &args(&[
                &s(&other),
                "--diameter",
                "8",
                "--pitch",
                "9",
                "--length",
                "10"
            ])
        )
        .is_err());
        assert!(run("mesh-thread", &args(&[&s(&other), "--diameter", "8"])).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_curves_are_written_as_drawings_the_importer_reads() {
        let dir = folder();
        let e = dir.join("e.dxf");
        let (text, ok) = run(
            "sketch-ellipse",
            &args(&[
                &s(&e),
                "--semi-a",
                "30",
                "--semi-b",
                "12",
                "--center",
                "50:40",
            ]),
        )
        .unwrap();
        assert!(
            ok && text.contains("points of the outline written"),
            "{text}"
        );
        assert!(fs::read_to_string(&e).unwrap().contains("LWPOLYLINE"));
        let sp = dir.join("s.dxf");
        run(
            "sketch-spline",
            &args(&[
                &s(&sp),
                "--points",
                "0:0,10:5,20:0,30:-5",
                "--tolerance",
                "0.01",
            ]),
        )
        .unwrap();
        assert!(fs::read_to_string(&sp).unwrap().contains("70\n0\n"));
        let closed = dir.join("c.dxf");
        run(
            "sketch-spline",
            &args(&[&s(&closed), "--points", "10:0,0:10,-10:0,0:-10", "--closed"]),
        )
        .unwrap();
        assert!(fs::read_to_string(&closed).unwrap().contains("70\n1\n"));
        assert!(run(
            "sketch-ellipse",
            &args(&[&s(&dir.join("x.dxf")), "--semi-a", "5"])
        )
        .is_err());
        assert!(run(
            "sketch-spline",
            &args(&[&s(&dir.join("x.dxf")), "--points", "1:1"])
        )
        .is_err());
        assert!(run(
            "sketch-ellipse",
            &args(&[&s(&e), "--semi-a", "5", "--semi-b", "3"])
        )
        .is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_chain_of_dimensions_gives_its_gap_in_words_and_in_values() {
        let (text, ok) = run(
            "tolerance-stack",
            &args(&["+100:0.1", "-40:0.05", "-59:0.05"]),
        )
        .unwrap();
        assert!(ok);
        assert!(text.contains("Nominal gap: 1.000000 mm"), "{text}");
        assert!(
            text.contains("Worst case: from 0.800000 to 1.200000 mm"),
            "{text}"
        );
        assert!(text.contains("Statistical"), "{text}");
        let (csv, _) = run("tolerance-stack", &args(&["--csv", "+10:0.1", "-4:0.1"])).unwrap();
        assert!(csv.starts_with("name,sign,nominal_mm"), "{csv}");
        assert!(csv.contains("worst_min,,5.800000"), "{csv}");
        let (text, _) = run("tolerance-stack", &args(&["+25:H7", "-25:g6"])).unwrap();
        assert!(text.contains("not verified"), "{text}");
        let (es, _) = run("tolerance-stack", &args(&["+10:0.1", "--lang", "es"])).unwrap();
        assert!(es.contains("Holgura nominal"), "{es}");
        assert!(run("tolerance-stack", &args(&[])).is_err());
        assert!(run("tolerance-stack", &args(&["abc"])).is_err());
    }
}
