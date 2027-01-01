// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/kernel_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line of the tools of the geometry kernel: `mesh-bool` (the union, the difference
//! and the intersection of two solids of triangles), `mesh-round` (rounding a straight edge),
//! `mesh-round-rim` (rounding the circular rim of a flat face and a cylinder),
//! `mesh-thread` (a threaded rod), `sketch-ellipse` and `sketch-spline` (outlines for a sketch
//! as a DXF drawing) and `tolerance-stack` (the gap a chain of dimensions leaves). Each answers
//! with a text and whether everything was in order (exit 0 for yes, 1 for no), the way the
//! commands of [`crate::mesh_cli`] do. A file is never written over one that exists unless
//! `--overwrite` is given.

use std::fs;
use std::path::PathBuf;

use crate::assembly::Dim;
use crate::brokensection;
use crate::curves;
use crate::demould;
use crate::draft;
use crate::export::write_bytes;
use crate::interchange::Body;
use crate::iso286;
use crate::lang::{fill, Msg};
use crate::measurecmd;
use crate::mesh::P3;
use crate::mesh_cli::{point_nm, read_input, schema_of, write_out};
use crate::meshbool::{self, Op};
use crate::roundedge;
use crate::section;
use crate::sketch::settings::SketchSettings;
use crate::solid::Body as SolidBody;
use crate::symbols;
use crate::thread;
use crate::tolstack;
use crate::tools_cli::{load_settings, Args};
use crate::window::error_text;

/// The commands of this module, for the program to know which words are theirs.
pub const COMMANDS: [&str; 11] = [
    "mesh-bool",
    "mesh-round",
    "mesh-round-rim",
    "mesh-draft",
    "mesh-draft-check",
    "mesh-thread",
    "sketch-ellipse",
    "sketch-spline",
    "tolerance-stack",
    "section-broken",
    "drawing-symbol",
];

/// Runs one of the commands of [`COMMANDS`] and returns what it prints and whether all was in order.
pub fn run(command: &str, args: &[String]) -> Result<(String, bool), String> {
    match command {
        "mesh-bool" => boolean(args),
        "mesh-round" => round(args),
        "mesh-round-rim" => round_rim(args),
        "mesh-draft" => draft_cmd(args),
        "mesh-draft-check" => draft_check(args),
        "mesh-thread" => thread_rod(args),
        "sketch-ellipse" => ellipse(args),
        "sketch-spline" => spline(args),
        "tolerance-stack" => stack(args),
        "section-broken" => section_broken(args),
        "drawing-symbol" => drawing_symbol(args),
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

/// `mesh-round-rim FILE OUT --centre X:Y:Z --axis x|y|z --circle LENGTH --radius LENGTH [--segments N]`.
fn round_rim(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--centre",
            "--axis",
            "--circle",
            "--radius",
            "--segments",
            "--max-triangles",
            "--schema",
        ],
        &["--ascii", "--overwrite", "--chamfer"],
    )?;
    let [input, output] = a.words.as_slice() else {
        return Err("mesh-round-rim needs the file to read and the file to write".to_owned());
    };
    let centre = point_nm(
        a.value("--centre")
            .ok_or("mesh-round-rim needs --centre X:Y:Z")?,
        a.lang,
    )?;
    let centre = [centre[0] / 1.0e6, centre[1] / 1.0e6, centre[2] / 1.0e6];
    let axis = match a
        .value("--axis")
        .ok_or("mesh-round-rim needs --axis x, y or z")?
    {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        other => return Err(format!("{other}: the axis is x, y or z")),
    };
    let circle = mm_of(
        a.value("--circle")
            .ok_or("mesh-round-rim needs --circle LENGTH (the radius of the circle)")?,
        &a,
    )?;
    let radius = mm_of(
        a.value("--radius")
            .ok_or("mesh-round-rim needs --radius LENGTH (the radius of the fillet)")?,
        &a,
    )?;
    let segments = match a.value("--segments") {
        None => 96,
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
    let chamfer = a.has("--chamfer");
    for body in &bodies {
        let made = if chamfer {
            roundedge::chamfer_rim(&body.mesh, centre, axis, circle, radius, segments, max)
        } else {
            roundedge::round_rim(&body.mesh, centre, axis, circle, radius, segments, max)
        };
        match made {
            Ok(r) => {
                done += 1;
                text.push_str(&fill(
                    if chamfer {
                        Msg::MeshChamferDone
                    } else {
                        Msg::MeshRoundDone
                    }
                    .tr(a.lang),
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
                // a solid that goes to the file as it was is always named, with the reason
                text.push_str(&fill(
                    Msg::MeshNotChanged.tr(a.lang),
                    &[&body.name, &e.to_string()],
                ));
                text.push('\n');
                first_error.get_or_insert(e);
                out.push(Body::new(body.name.clone(), body.mesh.clone()));
            }
        }
    }
    if done == 0 {
        text.push_str(Msg::MeshRimNone.tr(a.lang));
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

/// `mesh-draft-check FILE --axis x|y|z [--angle DEGREES]`: exit 1 when a solid has an undercut or
/// a face with less draft than asked.
fn draft_check(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--config", "--axis", "--angle"], &[])?;
    let input = a.only_word("file to read")?;
    let axis = match a
        .value("--axis")
        .ok_or("mesh-draft-check needs --axis x, y or z")?
    {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        other => return Err(format!("{other}: the axis is x, y or z")),
    };
    let angle = match a.value("--angle") {
        None => 1.0,
        Some(t) => t
            .parse::<f64>()
            .map_err(|_| format!("{t}: --angle must be a number of degrees"))?,
    };
    let (bodies, mut text, _, _) = read_input(&PathBuf::from(input), a.value("--config"), a.lang)?;
    let mut ok = true;
    for body in &bodies {
        let r = demould::check(&body.mesh, axis, angle)?;
        let mm2 = |v: f64| format!("{v:.3}");
        text.push_str(&fill(
            Msg::MeshDraftCheck.tr(a.lang),
            &[
                &body.name,
                &mm2(r.upper),
                &mm2(r.lower),
                &mm2(r.scraping),
                &mm2(r.undercut),
            ],
        ));
        text.push('\n');
        // less than a hundredth of a square millimetre is not told as a fault
        let passes = r.scraping < 0.01 && r.undercut < 0.01;
        let verdict = if passes {
            Msg::MeshDraftCheckOk
        } else {
            Msg::MeshDraftCheckBad
        };
        text.push_str(&fill(verdict.tr(a.lang), &[&body.name]));
        text.push('\n');
        ok &= passes;
    }
    Ok((text, ok))
}

/// `mesh-draft FILE OUT --axis x|y|z --neutral LENGTH --angle DEGREES`.
fn draft_cmd(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--axis", "--neutral", "--angle", "--schema"],
        &["--ascii", "--overwrite"],
    )?;
    let [input, output] = a.words.as_slice() else {
        return Err("mesh-draft needs the file to read and the file to write".to_owned());
    };
    let axis = match a
        .value("--axis")
        .ok_or("mesh-draft needs --axis x, y or z")?
    {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        other => return Err(format!("{other}: the axis is x, y or z")),
    };
    let neutral = mm_of(
        a.value("--neutral")
            .ok_or("mesh-draft needs --neutral LENGTH (where the neutral plane cuts the axis)")?,
        &a,
    )?;
    let angle_text = a
        .value("--angle")
        .ok_or("mesh-draft needs --angle DEGREES")?;
    let angle = angle_text
        .parse::<f64>()
        .map_err(|_| format!("{angle_text}: --angle must be a number of degrees"))?;
    let (bodies, mut text, _, ui) = read_input(&PathBuf::from(input), a.value("--config"), a.lang)?;
    let mut out: Vec<Body> = Vec::new();
    let mut done = 0;
    let mut first_error = None;
    let mut ok = true;
    for body in &bodies {
        match draft::draft(&body.mesh, axis, neutral, angle) {
            Ok(r) => {
                done += 1;
                text.push_str(&fill(
                    Msg::MeshDraftDone.tr(a.lang),
                    &[
                        &body.name,
                        &format!("{:.6}", r.mesh.volume_nm3() / 1.0e18),
                        &r.moved.to_string(),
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
                // a solid that goes to the file as it was is always named, with the reason
                text.push_str(&fill(
                    Msg::MeshNotChanged.tr(a.lang),
                    &[&body.name, &e.to_string()],
                ));
                text.push('\n');
                first_error.get_or_insert(e);
                out.push(Body::new(body.name.clone(), body.mesh.clone()));
            }
        }
    }
    // a part without its draft angle is not a success
    ok &= first_error.is_none();
    if done == 0 {
        text.push_str(Msg::MeshDraftNone.tr(a.lang));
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
        &["--ascii", "--overwrite", "--chamfer"],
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
    let chamfer = a.has("--chamfer");
    for body in &bodies {
        let made = if chamfer {
            roundedge::chamfer_edge(&body.mesh, mm(p), mm(q), radius, max)
        } else {
            roundedge::round_edge_any(&body.mesh, mm(p), mm(q), radius, segments, max)
        };
        match made {
            Ok(r) => {
                done += 1;
                text.push_str(&fill(
                    if chamfer {
                        Msg::MeshChamferDone
                    } else {
                        Msg::MeshRoundDone
                    }
                    .tr(a.lang),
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
                // a solid that goes to the file as it was is always named, with the reason
                text.push_str(&fill(
                    Msg::MeshNotChanged.tr(a.lang),
                    &[&body.name, &e.to_string()],
                ));
                text.push('\n');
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
            "--starts",
            "--schema",
        ],
        &["--ascii", "--overwrite", "--left"],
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
    let starts = match a.value("--starts") {
        None => 1,
        Some(t) => t
            .parse::<u32>()
            .map_err(|_| format!("{t}: --starts must be a whole number"))?,
    };
    let rod = thread::rod(&thread::Spec {
        diameter_mm: get("--diameter")?,
        pitch_mm: get("--pitch")?,
        length_mm: get("--length")?,
        segments,
        starts,
        left: a.has("--left"),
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
    let a = Args::parse(args, &["--table", "--min", "--max"], &["--csv"])?;
    let bound = |name: &str| -> Result<Option<f64>, String> {
        a.value(name)
            .map(|t| {
                t.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("{t}: {name} is a gap in millimetres"))
            })
            .transpose()
    };
    let (min, max) = (bound("--min")?, bound("--max")?);
    if let (Some(lo), Some(hi)) = (min, max) {
        if lo > hi {
            return Err("--min is above --max".to_owned());
        }
    }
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
    let required = min.is_some() || max.is_some();
    let (worst_ok, rss_ok) = tolstack::meets(&s, min, max);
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
        if required {
            let side = |v: Option<f64>| v.map(number).unwrap_or_default();
            out.push_str(&format!(
                "required_min,,{},,,\nrequired_max,,{},,,\nworst_ok,,{},,,\nrss_ok,,{},,,\n",
                side(min),
                side(max),
                u8::from(worst_ok),
                u8::from(rss_ok)
            ));
        }
        return Ok((out, worst_ok));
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
    if required {
        let side = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), number);
        let verdict = match (worst_ok, rss_ok) {
            (true, _) => Msg::StackMet,
            (false, true) => Msg::StackMetRss,
            (false, false) => Msg::StackNotMet,
        };
        out.push_str(&fill(verdict.tr(a.lang), &[&side(min), &side(max)]));
        out.push('\n');
    }
    Ok((out, worst_ok))
}

fn dim_of(text: &str) -> Result<Dim, String> {
    match text.to_ascii_lowercase().as_str() {
        "x" => Ok(Dim::X),
        "y" => Ok(Dim::Y),
        "z" => Ok(Dim::Z),
        other => Err(format!("{other}: the axis is x, y or z")),
    }
}

/// Reads `P[@FROM],P[@FROM],...`: the plane of each stage and, for every stage after the first,
/// where along the drawing it begins.
fn stages_of(text: &str, a: &Args) -> Result<Vec<brokensection::Stage>, String> {
    let length = |t: &str| measurecmd::length_or_mm(t).map_err(|e| error_text(&e, a.lang));
    let mut out = Vec::new();
    for (i, part) in text.split(',').enumerate() {
        let (position, from) = match part.split_once('@') {
            Some((p, f)) => (length(p.trim())?, Some(length(f.trim())?)),
            None => (length(part.trim())?, None),
        };
        let from = match (i, from) {
            (0, f) => f.unwrap_or(crate::Length::ZERO),
            (_, Some(f)) => f,
            (_, None) => {
                return Err(format!(
                    "{part}: every plane after the first is written POSITION@FROM"
                ))
            }
        };
        out.push(brokensection::Stage { position, from });
    }
    Ok(out)
}

/// `section-broken FILE --axis x|y|z --planes P[@FROM],... [--svg OUT.svg] [--dxf OUT.dxf]`.
fn section_broken(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--axis", "--planes", "--path", "--svg", "--dxf"],
        &["--overwrite"],
    )?;
    let input = PathBuf::from(a.only_word("file to read")?);
    let path = match a.value("--path") {
        None => None,
        Some(text) => {
            if a.value("--axis").is_some() || a.value("--planes").is_some() {
                return Err(
                    "--path is for planes at any angle: do not give --axis or --planes with it"
                        .to_owned(),
                );
            }
            let mut points = Vec::new();
            for part in text.split(';') {
                let (x, y) = point2(part.trim(), &a)?;
                points.push((x * 1.0e6, y * 1.0e6));
            }
            Some(points)
        }
    };
    let (axis, stages) = if path.is_some() {
        (Dim::Y, Vec::new())
    } else {
        (
            dim_of(
                a.value("--axis")
                    .ok_or("section-broken needs --axis x, y or z, or --path X:Y;X:Y;...")?,
            )?,
            stages_of(
                a.value("--planes")
                    .ok_or("section-broken needs --planes POSITION[@FROM],POSITION@FROM,...")?,
                &a,
            )?,
        )
    };
    let (bodies, mut text, settings, ui) = read_input(&input, a.value("--config"), a.lang)?;
    if let Some(open) = bodies
        .iter()
        .find(|b| !crate::meshbool::is_closed(&b.mesh.triangles))
    {
        return Err(format!(
            "{}: the mesh is not closed, so its section cannot be told",
            open.name
        ));
    }
    let solids: Vec<SolidBody> = bodies
        .iter()
        .map(|b| SolidBody {
            name: b.name.clone(),
            material: String::new(),
            expected_nm3: b.mesh.volume_nm3(),
            mesh: b.mesh.clone(),
        })
        .collect();
    let section = match &path {
        Some(points) => brokensection::cut_path(&solids, points)?,
        None => brokensection::cut(&solids, axis, &stages)?,
    };
    text.push_str(&section::text_in(&section, a.lang));
    text.push('\n');
    if section.contours.is_empty() {
        return Ok((text, false));
    }
    for (flag, dxf) in [("--svg", false), ("--dxf", true)] {
        if let Some(path) = a.value(flag) {
            let drawing = section::hatched_drawing(&section, &settings.drawing)
                .map_err(|e| error_text(&e, a.lang))?;
            let body = if dxf {
                drawing.to_dxf()
            } else {
                drawing.to_svg(&settings.drawing)
            };
            write_bytes(
                &PathBuf::from(path),
                body.as_bytes(),
                a.has("--overwrite"),
                None,
                ui.export.max_kib,
            )
            .map_err(|e| error_text(&e, a.lang))?;
        }
    }
    Ok((text, true))
}

/// `drawing-symbol OUT.dxf --roughness X:Y [...] | --weld X:Y --from X:Y [...]`.
fn drawing_symbol(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--roughness",
            "--machining",
            "--text",
            "--weld",
            "--from",
            "--kind",
            "--size",
            "--height",
            "--contour",
            "--tail",
            "--lay",
            "--allowance",
        ],
        &[
            "--other-side",
            "--both-sides",
            "--all-around",
            "--field",
            "--overwrite",
        ],
    )?;
    let output = PathBuf::from(a.only_word("file to write")?);
    let h = match a.value("--height") {
        Some(t) => mm_of(t, &a)?,
        None => 2.5,
    };
    let mut marks = symbols::Marks {
        both: a.has("--both-sides"),
        tail: a.value("--tail").unwrap_or("").to_owned(),
        allowance: a.value("--allowance").unwrap_or("").to_owned(),
        ..symbols::Marks::default()
    };
    if let Some(w) = a.value("--contour") {
        marks.contour = Some(
            symbols::Contour::parse(w)
                .ok_or_else(|| format!("{w}: --contour is flush, convex or concave"))?,
        );
    }
    if let Some(w) = a.value("--lay") {
        marks.lay = Some(symbols::Lay::parse(w).ok_or_else(|| {
            format!("{w}: --lay is parallel, perpendicular, crossed, multi, circular, radial or particulate")
        })?);
    }
    let mut sheet = symbols::blank();
    match (a.value("--roughness"), a.value("--weld")) {
        (Some(at), None) => {
            let machining = match a.value("--machining") {
                None => symbols::Machining::Any,
                Some(w) => symbols::Machining::parse(w)
                    .ok_or_else(|| format!("{w}: --machining is any, required or prohibited"))?,
            };
            marks.around = a.has("--all-around");
            sheet.add_roughness_symbol_with(
                point2(at, &a)?,
                machining,
                a.value("--text").unwrap_or("Ra 1.6"),
                &marks,
                h,
            )?;
        }
        (None, Some(tip)) => {
            let kind = match a.value("--kind") {
                None => symbols::Weld::Fillet,
                Some(w) => symbols::Weld::parse(w).ok_or_else(|| {
                    format!(
                        "{w}: --kind is fillet, square, v, u, bevel, j, spot, seam, plug or back"
                    )
                })?,
            };
            let start = point2(a.value("--from").ok_or("--weld needs --from X:Y")?, &a)?;
            sheet.add_weld_symbol_with(
                point2(tip, &a)?,
                start,
                kind,
                a.has("--other-side"),
                a.value("--size").unwrap_or(""),
                a.has("--all-around"),
                a.has("--field"),
                &marks,
                h,
            )?;
        }
        _ => return Err("drawing-symbol needs one of --roughness X:Y and --weld X:Y".to_owned()),
    }
    let (_, ui) = load_settings(a.value("--config"))?;
    write_bytes(
        &output,
        sheet.to_dxf().as_bytes(),
        a.has("--overwrite"),
        None,
        ui.export.max_kib,
    )
    .map_err(|e| error_text(&e, a.lang))?;
    Ok((
        format!(
            "{}\n",
            fill(
                Msg::SymbolWrote.tr(a.lang),
                &[
                    &sheet.entities.len().to_string(),
                    &output.display().to_string()
                ]
            )
        ),
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn folder() -> crate::testfolder::TestFolder {
        crate::testfolder::TestFolder::new("kernelcli")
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
    fn the_draft_check_reports_the_walls_of_a_box_in_the_language_asked() {
        let dir = folder();
        let a = cube_file(&dir, "a.stl", 0.0, 10.0);
        let (text, ok) = run("mesh-draft-check", &args(&[&s(&a), "--axis", "z"])).unwrap();
        assert!(!ok, "{text}");
        assert!(
            text.contains("400.000") && text.contains("100.000"),
            "{text}"
        );
        let (text, ok) = run(
            "mesh-draft-check",
            &args(&[&s(&a), "--axis", "z", "--angle", "0", "--lang", "es"]),
        )
        .unwrap();
        assert!(ok, "{text}");
        assert!(text.contains("se desmoldea"), "{text}");
        for extra in [
            vec![],
            vec!["--axis", "w"],
            vec!["--axis", "z", "--angle", "ten"],
            vec!["--axis", "z", "--angle", "80"],
        ] {
            let mut v = vec![s(&a)];
            v.extend(extra.iter().map(|t| (*t).to_owned()));
            assert!(run("mesh-draft-check", &v).is_err(), "{extra:?}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_draft_is_written_and_a_bad_one_is_refused() {
        let dir = folder();
        let a = cube_file(&dir, "a.stl", 0.0, 10.0);
        let out = dir.join("drafted.stl");
        let (text, ok) = run(
            "mesh-draft",
            &args(&[
                &s(&a),
                &s(&out),
                "--axis",
                "z",
                "--neutral",
                "0",
                "--angle",
                "5",
            ]),
        )
        .unwrap();
        assert!(ok, "{text}");
        assert!(out.exists());
        let side = 10.0 - 2.0 * 10.0 * 5.0_f64.to_radians().tan();
        let want = 10.0 / 3.0 * (100.0 + side * side + 10.0 * side);
        let got = volume_in(&text, "draft applied, ");
        assert!((got - want).abs() < 1.0e-3, "{got} {want}");
        // it never writes over a file without --overwrite
        assert!(run(
            "mesh-draft",
            &args(&[
                &s(&a),
                &s(&out),
                "--axis",
                "z",
                "--neutral",
                "0",
                "--angle",
                "5"
            ])
        )
        .is_err());
        // wrong or missing values
        let bad = dir.join("bad.stl");
        for extra in [
            vec!["--axis", "z", "--neutral", "0"],
            vec!["--axis", "z", "--neutral", "0", "--angle", "ten"],
            vec!["--axis", "z", "--neutral", "0", "--angle", "60"],
            vec!["--axis", "z", "--neutral", "5", "--angle", "5"],
            vec!["--axis", "w", "--neutral", "0", "--angle", "5"],
            vec!["--neutral", "0", "--angle", "5"],
        ] {
            let mut v = vec![s(&a), s(&bad)];
            v.extend(extra.iter().map(|t| (*t).to_owned()));
            assert!(run("mesh-draft", &v).is_err(), "{extra:?}");
        }
        assert!(!bad.exists());
        assert!(COMMANDS.contains(&"mesh-draft"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_solid_that_is_left_as_it_was_is_named_and_the_command_does_not_succeed() {
        let dir = folder();
        // a solid 10 mm tall that starts at x and is w mm wide
        let boxed = |x: f64, w: f64| {
            let mut m = crate::mesh::Mesh::default();
            for z in [0.0, 10.0] {
                for y in [0.0, w] {
                    for dx in [0.0, w] {
                        m.vertices.push([(x + dx) * 1.0e6, y * 1.0e6, z * 1.0e6]);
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
            m
        };
        let (wide, thin) = (boxed(0.0, 20.0), boxed(40.0, 1.0));
        let input = dir.join("two.3mf");
        fs::write(
            &input,
            crate::interchange::three_mf(&[("wide", &wide), ("thin", &thin)]),
        )
        .unwrap();
        let out = dir.join("out.3mf");
        let (text, ok) = run(
            "mesh-draft",
            &args(&[
                &s(&input),
                &s(&out),
                "--axis",
                "z",
                "--neutral",
                "0",
                "--angle",
                "10",
            ]),
        )
        .unwrap();
        assert!(!ok, "{text}");
        assert!(text.contains("thin was NOT changed: "), "{text}");
        assert!(out.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_rim_that_is_not_there_or_is_badly_asked_for_is_refused() {
        let dir = folder();
        let a = cube_file(&dir, "a.stl", 0.0, 10.0);
        let out = dir.join("rim.stl");
        let ask = |extra: &[&str]| {
            let mut v = vec![s(&a), s(&out)];
            v.extend(extra.iter().map(|t| (*t).to_owned()));
            run("mesh-round-rim", &v)
        };
        // A cube has no circle for a rim.
        assert!(
            ask(&["--centre", "5:5:10", "--axis", "z", "--circle", "3", "--radius", "1"]).is_err()
        );
        // Missing and wrong values.
        assert!(ask(&["--axis", "z", "--circle", "3", "--radius", "1"]).is_err());
        assert!(
            ask(&["--centre", "5:5:10", "--axis", "w", "--circle", "3", "--radius", "1"]).is_err()
        );
        assert!(ask(&["--centre", "5:5:10", "--axis", "z", "--radius", "1"]).is_err());
        assert!(!out.exists());
        assert!(COMMANDS.contains(&"mesh-round-rim"));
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
        assert!(fs::read_to_string(&e).unwrap().contains("POLYLINE"));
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
    fn a_broken_section_adds_up_the_stretches_of_its_planes() {
        let dir = folder();
        // a low block on the left and a high one on the right: one file with both
        let mut m = crate::mesh::Mesh::default();
        let mut add = |lo: [f64; 3], hi: [f64; 3]| {
            let base = m.vertices.len() as u32;
            for k in 0..8 {
                m.vertices.push([
                    (if k & 1 == 0 { lo[0] } else { hi[0] }) * 1.0e6,
                    (if k & 2 == 0 { lo[1] } else { hi[1] }) * 1.0e6,
                    (if k & 4 == 0 { lo[2] } else { hi[2] }) * 1.0e6,
                ]);
            }
            for q in [
                [0u32, 4, 6, 2],
                [1, 3, 7, 5],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 2, 3, 1],
                [4, 5, 7, 6],
            ] {
                m.triangles.push([base + q[0], base + q[1], base + q[2]]);
                m.triangles.push([base + q[0], base + q[2], base + q[3]]);
            }
        };
        add([0.0, 0.0, 0.0], [10.0, 6.0, 5.0]);
        // the two blocks do not touch: a side shared by both would make the surface not closed
        add([10.0, 0.0, 6.0], [20.0, 6.0, 11.0]);
        let file = dir.join("two.stl");
        fs::write(&file, crate::mesh::stl_binary(&[("blocks", &m)])).unwrap();
        let svg = dir.join("s.svg");
        let (text, ok) = run(
            "section-broken",
            &args(&[
                &s(&file),
                "--axis",
                "z",
                "--planes",
                "2,7@10",
                "--svg",
                &s(&svg),
            ]),
        )
        .unwrap();
        assert!(ok, "{text}");
        assert!(text.contains("120"), "{text}");
        assert!(fs::read_to_string(&svg).unwrap().contains("<svg"));
        // one plane gives the low block only
        let (one, _) = run(
            "section-broken",
            &args(&[&s(&file), "--axis", "z", "--planes", "2"]),
        )
        .unwrap();
        assert!(one.contains("60") && !one.contains("120"), "{one}");
        // what is wrong
        assert!(run(
            "section-broken",
            &args(&[&s(&file), "--axis", "z", "--planes", "2,7"])
        )
        .is_err());
        assert!(run("section-broken", &args(&[&s(&file), "--planes", "2"])).is_err());
        assert!(run(
            "section-broken",
            &args(&[&s(&file), "--axis", "w", "--planes", "2"])
        )
        .is_err());
        // a plane that meets nothing: exit 1 and no drawing
        let (none, ok) = run(
            "section-broken",
            &args(&[&s(&file), "--axis", "z", "--planes", "50"]),
        )
        .unwrap();
        assert!(!ok, "{none}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_symbol_is_written_as_a_drawing() {
        let dir = folder();
        let r = dir.join("r.dxf");
        let (text, ok) = run(
            "drawing-symbol",
            &args(&[
                &s(&r),
                "--roughness",
                "10:5",
                "--text",
                "Ra 0.8",
                "--machining",
                "required",
            ]),
        )
        .unwrap();
        assert!(ok && text.contains("written to"), "{text}");
        let dxf = fs::read_to_string(&r).unwrap();
        assert!(dxf.contains("LINE") && dxf.contains("Ra 0.8"), "{dxf}");
        let w = dir.join("w.dxf");
        run(
            "drawing-symbol",
            &args(&[
                &s(&w),
                "--weld",
                "0:0",
                "--from",
                "10:8",
                "--kind",
                "v",
                "--size",
                "5",
                "--all-around",
            ]),
        )
        .unwrap();
        assert!(fs::read_to_string(&w).unwrap().contains("CIRCLE"));
        let es = run(
            "drawing-symbol",
            &args(&[&s(&dir.join("e.dxf")), "--roughness", "0:0", "--lang", "es"]),
        )
        .unwrap();
        assert!(es.0.contains("escritos en"), "{}", es.0);
        // what is wrong: neither or both symbols, a weld without its start, a bad kind
        assert!(run("drawing-symbol", &args(&[&s(&dir.join("x.dxf"))])).is_err());
        assert!(run(
            "drawing-symbol",
            &args(&[&s(&dir.join("x.dxf")), "--weld", "0:0"])
        )
        .is_err());
        assert!(run(
            "drawing-symbol",
            &args(&[
                &s(&dir.join("x.dxf")),
                "--roughness",
                "0:0",
                "--machining",
                "x"
            ])
        )
        .is_err());
        assert!(run(
            "drawing-symbol",
            &args(&[
                &s(&dir.join("x.dxf")),
                "--roughness",
                "0:0",
                "--height",
                "0"
            ])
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
        assert!(!text.contains("not verified"), "{text}");
        let (es, _) = run("tolerance-stack", &args(&["+10:0.1", "--lang", "es"])).unwrap();
        assert!(es.contains("Holgura nominal"), "{es}");
        assert!(run("tolerance-stack", &args(&[])).is_err());
        assert!(run("tolerance-stack", &args(&["abc"])).is_err());
    }

    #[test]
    fn a_broken_section_of_an_open_surface_is_refused() {
        let dir = folder();
        let file = dir.join("open.obj");
        std::fs::write(
            &file,
            "v 0 0 0\nv 10 0 0\nv 0 10 0\nv 0 0 10\nf 1 3 2\nf 1 2 4\nf 1 4 3\n",
        )
        .unwrap();
        let e = run(
            "section-broken",
            &args(&[&s(&file), "--axis", "z", "--planes", "2"]),
        )
        .unwrap_err();
        assert!(e.contains("not closed"), "{e}");
    }
}
