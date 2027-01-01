// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/shop_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line of the tools of the workshop: the pieces of a file of triangles
//! (`mesh-split`, `mesh-merge`), what printing it asks (`mesh-overhang`, `mesh-orient`,
//! `mesh-filament`), flat shapes as drawings (`sketch-gear`, `sketch-polygon`, `sketch-slot`,
//! `sketch-holes`) and calculations (`flat-length`, `stock-mass`, `spring-rate`,
//! `beam-deflection`, `tap-drill`). The sentences use the language of `--lang` (English without
//! it). A file is never written over one that exists unless `--overwrite` is given.

use std::path::{Path, PathBuf};

use crate::export::write_bytes;
use crate::interchange::Body;
use crate::lang::{fill, Msg};
use crate::measurecmd;
use crate::mesh::Mesh;
use crate::mesh_cli::{read_input, schema_of, write_out};
use crate::meshprint::{self, SIDES};
use crate::shapes::{self, Pt};
use crate::shopcalc::{self, Section, Support};
use crate::tools_cli::{load_settings, Args};
use crate::window::error_text;

/// The commands of this module, for the program to know which words are theirs.
pub const COMMANDS: [&str; 14] = [
    "mesh-split",
    "mesh-merge",
    "mesh-overhang",
    "mesh-orient",
    "mesh-filament",
    "sketch-gear",
    "sketch-polygon",
    "sketch-slot",
    "sketch-holes",
    "flat-length",
    "stock-mass",
    "spring-rate",
    "beam-deflection",
    "tap-drill",
];

/// Runs one of the commands of [`COMMANDS`] and returns what it prints and whether all was in order.
pub fn run(command: &str, args: &[String]) -> Result<(String, bool), String> {
    match command {
        "mesh-split" => split(args),
        "mesh-merge" => merge(args),
        "mesh-overhang" => overhang(args),
        "mesh-orient" => orient(args),
        "mesh-filament" => filament(args),
        "sketch-gear" => gear(args),
        "sketch-polygon" => polygon(args),
        "sketch-slot" => slot(args),
        "sketch-holes" => holes(args),
        "flat-length" => flat(args),
        "stock-mass" => mass(args),
        "spring-rate" => spring(args),
        "beam-deflection" => beam(args),
        "tap-drill" => tap(args),
        other => Err(format!("{other}: unknown command (see help)")),
    }
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{text}: {what} must be a number"))
}

fn whole(text: &str, what: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| format!("{text}: {what} must be a whole number"))
}

/// A length (with its unit, or millimetres) as millimetres.
fn mm(a: &Args, text: &str) -> Result<f64, String> {
    Ok(measurecmd::length_or_mm(text)
        .map_err(|e| error_text(&e, a.lang))?
        .get() as f64
        / 1.0e6)
}

fn need<'a>(a: &'a Args, flag: &str) -> Result<&'a str, String> {
    a.value(flag)
        .ok_or_else(|| format!("this command needs {flag}"))
}

fn need_mm(a: &Args, flag: &str) -> Result<f64, String> {
    mm(a, need(a, flag)?)
}

fn point(a: &Args, text: &str) -> Result<Pt, String> {
    let (x, y) = text
        .split_once(':')
        .ok_or_else(|| format!("{text}: a point is written X:Y"))?;
    Ok((mm(a, x)?, mm(a, y)?))
}

fn centre(a: &Args) -> Result<Pt, String> {
    a.value("--center").map_or(Ok((0.0, 0.0)), |t| point(a, t))
}

fn turn(a: &Args) -> Result<f64, String> {
    a.value("--turn").map_or(Ok(0.0), |t| number(t, "--turn"))
}

fn options_only(a: &Args) -> Result<(), String> {
    if a.words.is_empty() {
        Ok(())
    } else {
        Err(format!("{}: this command takes only options", a.words[0]))
    }
}

/// A line of the answer.
fn line(a: &Args, msg: Msg, values: &[&str]) -> String {
    format!("{}\n", fill(msg.tr(a.lang), values))
}

fn d(v: f64, places: usize) -> String {
    format!("{v:.places$}")
}

/// The density of `--density`, or of `--material` in the settings.
fn density_of(a: &Args) -> Result<f64, String> {
    match (a.value("--density"), a.value("--material")) {
        (Some(_), Some(_)) => Err("give --density or --material, not both".to_owned()),
        (Some(t), None) => number(t, "--density").and_then(|v| {
            if v > 0.0 {
                Ok(v)
            } else {
                Err("--density must be more than 0".to_owned())
            }
        }),
        (None, name) => {
            let (settings, _) = load_settings(a.value("--config"))?;
            let name = name.ok_or("this command needs --density or --material")?;
            settings
                .materials
                .get(name)
                .map(|v| f64::from(*v))
                .ok_or_else(|| {
                    format!(
                        "{name}: the materials of the settings are {}",
                        settings
                            .materials
                            .keys()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
        }
    }
}

fn one_file(a: &Args) -> Result<PathBuf, String> {
    Ok(PathBuf::from(a.only_word("mesh file")?))
}

/// `mesh-split FILE OUT`: `part.stl` writes `part-1.stl`, `part-2.stl`, ..., all or none.
fn split(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--config", "--schema"], &["--ascii", "--overwrite"])?;
    let [input, output] = a.words.as_slice() else {
        return Err(
            "mesh-split needs the file to read and the name of the files to write".to_owned(),
        );
    };
    let output = PathBuf::from(output);
    let (bodies, mut text, _, ui) = read_input(Path::new(input), a.value("--config"), a.lang)?;
    let mut pieces: Vec<(String, Mesh)> = Vec::new();
    for body in &bodies {
        for mesh in meshprint::split(&body.mesh) {
            pieces.push((format!("{}-{}", body.name, pieces.len() + 1), mesh));
        }
        if pieces.len() > 1000 {
            return Err("the file has more than 1000 separate pieces".to_owned());
        }
    }
    let stem = output
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or("the output needs a name")?;
    let extension = output
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or("the output needs an extension")?;
    let targets: Vec<PathBuf> = (1..=pieces.len())
        .map(|k| output.with_file_name(format!("{stem}-{k}.{extension}")))
        .collect();
    if let Some(there) = targets.iter().find(|t| t.is_dir()) {
        return Err(format!(
            "{}: a folder has that name (nothing was written)",
            there.display()
        ));
    }
    if !a.has("--overwrite") {
        if let Some(there) = targets.iter().find(|t| t.exists()) {
            return Err(format!(
                "{}: the file exists (nothing was written; --overwrite replaces it)",
                there.display()
            ));
        }
    }
    // every piece is written beside its place first, and moved there when all of them are
    let schema = schema_of(&a)?;
    let partial: Vec<PathBuf> = (1..=pieces.len())
        .map(|k| {
            output.with_file_name(format!(
                "{stem}-{k}.partial-{}.{extension}",
                std::process::id()
            ))
        })
        .collect();
    let discard = |files: &[PathBuf]| {
        for file in files {
            // one that was not written or was already moved is not there
            let _ = std::fs::remove_file(file);
        }
    };
    let mut written = Vec::new();
    for (((name, mesh), target), beside) in pieces.into_iter().zip(&targets).zip(&partial) {
        let triangles = mesh.triangles.len().to_string();
        let volume = d(mesh.volume_nm3() / 1.0e18, 3);
        let inwards = mesh.volume_nm3() < 0.0;
        if let Err(e) = write_out(beside, &[Body::new(name.clone(), mesh)], &a, &ui, schema) {
            discard(&partial);
            return Err(e);
        }
        written.push((name, triangles, volume, inwards, target));
    }
    for ((name, triangles, volume, inwards, target), beside) in written.into_iter().zip(&partial) {
        if let Err(e) = std::fs::rename(beside, target) {
            discard(&partial);
            return Err(format!("{}: {e}", target.display()));
        }
        text.push_str(&line(
            &a,
            Msg::ShopPiece,
            &[&name, &triangles, &volume, &target.display().to_string()],
        ));
        if inwards {
            text.push_str(&line(&a, Msg::ShopCavity, &[&name]));
        }
    }
    text.push_str(&line(&a, Msg::ShopPieces, &[&targets.len().to_string()]));
    // pieces of an earlier run beyond the last one stay: they are told apart from the new ones
    let earlier: Vec<String> = (targets.len() + 1..=1000)
        .map(|k| output.with_file_name(format!("{stem}-{k}.{extension}")))
        .take_while(|p| p.is_file())
        .map(|p| p.display().to_string())
        .collect();
    if !earlier.is_empty() {
        text.push_str(&line(&a, Msg::ShopPiecesLeft, &[&earlier.join(", ")]));
    }
    Ok((text, true))
}

/// `mesh-merge IN IN... --out OUT`: the solids of several files in one.
fn merge(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--schema", "--out"],
        &["--ascii", "--overwrite"],
    )?;
    let out = PathBuf::from(need(&a, "--out")?);
    if a.words.len() < 2 || a.words.len() > 100 {
        return Err("mesh-merge needs from 2 to 100 files to read".to_owned());
    }
    let mut all: Vec<Body> = Vec::new();
    let mut text = String::new();
    let mut ui = None;
    let mut triangles = 0usize;
    for input in &a.words {
        let (bodies, warnings, settings, u) =
            read_input(Path::new(input), a.value("--config"), a.lang)?;
        triangles += bodies.iter().map(|b| b.mesh.triangles.len()).sum::<usize>();
        if triangles > settings.mesh.max_triangles as usize {
            return Err(format!(
                "the files have more than {} triangles together (mesh.max_triangles)",
                settings.mesh.max_triangles
            ));
        }
        text.push_str(&warnings);
        all.extend(bodies);
        ui = Some(u);
    }
    let ui = ui.ok_or("nothing to read")?;
    text.push_str(&write_out(&out, &all, &a, &ui, schema_of(&a)?)?);
    Ok((text, true))
}

fn angle_of(a: &Args) -> Result<f64, String> {
    a.value("--angle")
        .map_or(Ok(45.0), |t| number(t, "--angle"))
}

/// `mesh-overhang FILE [--angle DEGREES]`.
fn overhang(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--config", "--angle"], &[])?;
    let angle = angle_of(&a)?;
    let (bodies, mut text, _, _) = read_input(&one_file(&a)?, a.value("--config"), a.lang)?;
    for body in &bodies {
        let o = meshprint::overhang(&body.mesh, angle)?;
        text.push_str(&line(
            &a,
            Msg::ShopOverhang,
            &[
                &body.name,
                &d(o.area_mm2, 2),
                &d(o.contact_mm2, 2),
                &d(o.height_mm, 3),
            ],
        ));
    }
    Ok((text, true))
}

/// `mesh-orient FILE [--angle DEGREES] [--out OUT]`.
fn orient(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--angle", "--out", "--schema"],
        &["--ascii", "--overwrite"],
    )?;
    let angle = angle_of(&a)?;
    let (mut bodies, mut text, _, ui) = read_input(&one_file(&a)?, a.value("--config"), a.lang)?;
    let meshes: Vec<&Mesh> = bodies.iter().map(|b| &b.mesh).collect();
    let ranked = meshprint::orientations(&meshes, angle)?;
    for (k, (side, o)) in ranked.iter().enumerate() {
        text.push_str(&line(
            &a,
            Msg::ShopSide,
            &[
                &(k + 1).to_string(),
                SIDES[*side].0,
                &d(o.area_mm2, 2),
                &d(o.contact_mm2, 2),
                &d(o.height_mm, 3),
            ],
        ));
    }
    if let Some(out) = a.value("--out") {
        let best = ranked.first().map_or(0, |r| r.0);
        // the solids turn together and then drop together, so that they keep their places
        let turned: Vec<Mesh> = bodies
            .iter()
            .map(|b| match SIDES[best].1 {
                Some((axis, degrees)) => crate::meshops::rotate(&b.mesh, axis, degrees, [0.0; 3]),
                None => Ok(b.mesh.clone()),
            })
            .collect::<Result<_, _>>()?;
        let low = turned
            .iter()
            .filter_map(meshprint::bounds)
            .map(|b| b.0[2])
            .fold(f64::INFINITY, f64::min);
        for (body, mesh) in bodies.iter_mut().zip(turned) {
            body.mesh = crate::meshops::translate(&mesh, [0.0, 0.0, -low])?;
            body.names = None;
        }
        text.push_str(&write_out(
            Path::new(out),
            &bodies,
            &a,
            &ui,
            schema_of(&a)?,
        )?);
        text.push_str(&line(&a, Msg::ShopLaid, &[SIDES[best].0, out]));
    } else if a.has("--overwrite") || a.has("--ascii") {
        return Err("--overwrite and --ascii need --out".to_owned());
    }
    Ok((text, true))
}

/// `mesh-filament FILE [--material NAME | --density KG_M3] [--diameter MM] [--price PER_KG]`.
fn filament(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--material",
            "--density",
            "--diameter",
            "--price",
        ],
        &[],
    )?;
    let density = if a.value("--material").is_none() && a.value("--density").is_none() {
        let (settings, _) = load_settings(a.value("--config"))?;
        f64::from(
            *settings
                .materials
                .get("PLA")
                .ok_or("give --material or --density")?,
        )
    } else {
        density_of(&a)?
    };
    let diameter = a.value("--diameter").map_or(Ok(1.75), |t| mm(&a, t))?;
    let price = a
        .value("--price")
        .map(|t| number(t, "--price"))
        .transpose()?;
    if price.is_some_and(|p| p < 0.0) {
        return Err("--price must not be negative".to_owned());
    }
    let (bodies, mut text, _, _) = read_input(&one_file(&a)?, a.value("--config"), a.lang)?;
    let mut all_closed = true;
    let mut grams = 0.0;
    for body in &bodies {
        let report = crate::meshcheck::analyse(&body.mesh);
        if report.open_edges > 0 {
            all_closed = false;
            text.push_str(&line(&a, Msg::ShopOpen, &[&body.name]));
        }
        let f = meshprint::filament(report.volume_mm3, density, diameter)?;
        grams += f.grams;
        text.push_str(&line(
            &a,
            Msg::ShopFilament,
            &[&body.name, &d(f.grams, 2), &d(f.metres, 2)],
        ));
    }
    if let Some(price) = price {
        text.push_str(&line(&a, Msg::ShopPrice, &[&d(grams / 1000.0 * price, 2)]));
    }
    Ok((text, all_closed))
}

/// Writes a drawing to the file that is the only word of the arguments.
fn drawing(a: &Args, outline: &[Pt], circles: &[(Pt, f64)]) -> Result<String, String> {
    let output = PathBuf::from(a.only_word("file to write")?);
    let (_, ui) = load_settings(a.value("--config"))?;
    write_bytes(
        &output,
        shapes::dxf(outline, circles).as_bytes(),
        a.has("--overwrite"),
        None,
        ui.export.max_kib,
    )
    .map_err(|e| error_text(&e, a.lang))?;
    Ok(line(a, Msg::Saved, &[&output.display().to_string()]))
}

/// `sketch-gear OUT.dxf --module M --teeth N [--pressure DEG] [--bore D] [--mate N]`.
fn gear(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--module",
            "--teeth",
            "--pressure",
            "--bore",
            "--mate",
        ],
        &["--overwrite"],
    )?;
    let module = need_mm(&a, "--module")?;
    let teeth = whole(need(&a, "--teeth")?, "--teeth")?;
    let pressure = a
        .value("--pressure")
        .map_or(Ok(20.0), |t| number(t, "--pressure"))?;
    let mate = a.value("--mate").map(|t| whole(t, "--mate")).transpose()?;
    if mate.is_some_and(|m| !(5..=shapes::MAX_TEETH).contains(&m)) {
        return Err("--mate is a gear of 5 teeth or more".to_owned());
    }
    let (g, points) = shapes::spur_gear(module, teeth, pressure, 8)?;
    let mut circles = Vec::new();
    if let Some(t) = a.value("--bore") {
        let bore = mm(&a, t)?;
        if !(bore > 0.0 && bore < g.root) {
            return Err("the bore must be more than 0 and less than the root diameter".to_owned());
        }
        circles.push(((0.0, 0.0), bore / 2.0));
    }
    let mut text = drawing(&a, &points, &circles)?;
    text.push_str(&line(
        &a,
        Msg::ShopGear,
        &[&d(g.pitch, 3), &d(g.base, 3), &d(g.tip, 3), &d(g.root, 3)],
    ));
    if let Some(m) = mate {
        let distance = module * f64::from(teeth + m) / 2.0;
        text.push_str(&line(&a, Msg::ShopMate, &[&m.to_string(), &d(distance, 3)]));
    }
    if g.undercut {
        text.push_str(&line(&a, Msg::ShopUndercut, &[]));
    }
    Ok((text, true))
}

/// `sketch-polygon OUT.dxf --sides N (--across-flats L | --across-corners L) [--center X:Y]`.
fn polygon(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--sides",
            "--across-flats",
            "--across-corners",
            "--center",
            "--turn",
        ],
        &["--overwrite"],
    )?;
    let sides = whole(need(&a, "--sides")?, "--sides")?;
    let across = match (a.value("--across-flats"), a.value("--across-corners")) {
        (Some(t), None) => shapes::corners_of_flats(sides, mm(&a, t)?),
        (None, Some(t)) => mm(&a, t)?,
        _ => return Err("give one of --across-flats and --across-corners".to_owned()),
    };
    let points = shapes::polygon(sides, centre(&a)?, across, turn(&a)?)?;
    Ok((drawing(&a, &points, &[])?, true))
}

/// `sketch-slot OUT.dxf --length L --width W [--center X:Y] [--turn DEGREES]`.
fn slot(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--length", "--width", "--center", "--turn"],
        &["--overwrite"],
    )?;
    let points = shapes::slot(
        centre(&a)?,
        need_mm(&a, "--length")?,
        need_mm(&a, "--width")?,
        turn(&a)?,
        24,
    )?;
    Ok((drawing(&a, &points, &[])?, true))
}

/// `sketch-holes OUT.dxf --columns N --rows N --step X:Y --diameter D [--start X:Y]`.
fn holes(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--columns",
            "--rows",
            "--step",
            "--diameter",
            "--start",
        ],
        &["--overwrite"],
    )?;
    let columns = whole(need(&a, "--columns")?, "--columns")?;
    let rows = whole(need(&a, "--rows")?, "--rows")?;
    let step = point(&a, need(&a, "--step")?)?;
    let start = a
        .value("--start")
        .map_or(Ok((0.0, 0.0)), |t| point(&a, t))?;
    let diameter = need_mm(&a, "--diameter")?;
    if diameter <= 0.0 {
        return Err("--diameter must be more than 0".to_owned());
    }
    let centres = shapes::grid(columns, rows, start, step)?;
    let overlap = (columns > 1 && step.0 <= diameter) || (rows > 1 && step.1 <= diameter);
    if overlap {
        return Err(
            "the holes would run into each other: the step must be more than the diameter"
                .to_owned(),
        );
    }
    let circles: Vec<(Pt, f64)> = centres.into_iter().map(|c| (c, diameter / 2.0)).collect();
    Ok((drawing(&a, &[], &circles)?, true))
}

/// `flat-length --thickness T --radius R [--k K] LEG ANGLE LEG [ANGLE LEG...]`.
fn flat(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--thickness", "--radius", "--k"], &[])?;
    if a.words.len() < 3 || a.words.len() % 2 == 0 {
        return Err(
            "flat-length needs LEG ANGLE LEG, and ANGLE LEG for each further bend".to_owned(),
        );
    }
    let mut legs = Vec::new();
    let mut angles = Vec::new();
    for (i, word) in a.words.iter().enumerate() {
        if i % 2 == 0 {
            legs.push(mm(&a, word)?);
        } else {
            angles.push(number(word, "a bend angle")?);
        }
    }
    let k = a.value("--k").map_or(Ok(0.44), |t| number(t, "--k"))?;
    let flat = shopcalc::flat_length(
        &legs,
        &angles,
        need_mm(&a, "--thickness")?,
        need_mm(&a, "--radius")?,
        k,
    )?;
    let mut text = String::new();
    for (i, (allowance, deduction)) in flat.allowances.iter().zip(&flat.deductions).enumerate() {
        text.push_str(&line(
            &a,
            Msg::ShopBend,
            &[&(i + 1).to_string(), &d(*allowance, 3), &d(*deduction, 3)],
        ));
    }
    text.push_str(&line(&a, Msg::ShopFlat, &[&d(flat.length, 3)]));
    Ok((text, true))
}

/// The section of `--round D`, `--tube D --wall T`, `--rect W:H` or `--rect W:H --wall T`.
fn section(a: &Args) -> Result<Section, String> {
    let wall = a.value("--wall").map(|t| mm(a, t)).transpose()?;
    match (a.value("--round"), a.value("--rect")) {
        (Some(d), None) => {
            let d = mm(a, d)?;
            Ok(wall.map_or(Section::Round(d), |t| Section::Tube(d, t)))
        }
        (None, Some(r)) => {
            let (w, h) = point(a, r)?;
            Ok(wall.map_or(Section::Rect(w, h), |t| Section::RectTube(w, h, t)))
        }
        _ => Err(
            "give the section with --round D or --rect W:H (--wall T makes it a tube)".to_owned(),
        ),
    }
}

/// `stock-mass SECTION --length L (--material NAME | --density KG_M3) [--count N]`.
fn mass(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--config",
            "--round",
            "--rect",
            "--wall",
            "--length",
            "--material",
            "--density",
            "--count",
        ],
        &[],
    )?;
    options_only(&a)?;
    let section = section(&a)?;
    let length = need_mm(&a, "--length")?;
    let count = a.value("--count").map_or(Ok(1), |t| whole(t, "--count"))?;
    let grams = shopcalc::stock_mass(section, length, density_of(&a)?)? * f64::from(count);
    Ok((
        line(
            &a,
            Msg::ShopMass,
            &[
                &d(grams, 2),
                &d(section.area(), 3),
                &d(length * f64::from(count), 3),
            ],
        ),
        true,
    ))
}

/// `spring-rate --wire d --outer D --coils n --modulus GPa [--travel L]`.
fn spring(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--wire", "--outer", "--coils", "--modulus", "--travel"],
        &[],
    )?;
    options_only(&a)?;
    let s = shopcalc::spring(
        need_mm(&a, "--wire")?,
        need_mm(&a, "--outer")?,
        number(need(&a, "--coils")?, "--coils")?,
        number(need(&a, "--modulus")?, "--modulus")?,
    )?;
    let mut text = line(
        &a,
        Msg::ShopSpring,
        &[&d(s.rate, 4), &d(s.index, 2), &d(s.solid_length, 3)],
    );
    if let Some(t) = a.value("--travel") {
        let travel = mm(&a, t)?;
        if travel < 0.0 {
            return Err("--travel must not be negative".to_owned());
        }
        text.push_str(&line(
            &a,
            Msg::ShopForce,
            &[&d(travel, 3), &d(s.rate * travel, 3)],
        ));
    }
    if !(4.0..=12.0).contains(&s.index) {
        text.push_str(&line(&a, Msg::ShopSpringIndex, &[]));
    }
    Ok((text, true))
}

/// `beam-deflection --support cantilever|simple SECTION --length L --load N --modulus GPa`.
fn beam(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &[
            "--support",
            "--round",
            "--rect",
            "--wall",
            "--length",
            "--load",
            "--modulus",
        ],
        &[],
    )?;
    options_only(&a)?;
    let support = match need(&a, "--support")? {
        "cantilever" => Support::Cantilever,
        "simple" => Support::Simple,
        other => return Err(format!("{other}: --support is cantilever or simple")),
    };
    let (deflection, stress) = shopcalc::beam(
        support,
        section(&a)?,
        need_mm(&a, "--length")?,
        number(need(&a, "--load")?, "--load")?,
        number(need(&a, "--modulus")?, "--modulus")?,
    )?;
    Ok((
        line(&a, Msg::ShopBeam, &[&d(deflection, 4), &d(stress, 2)]),
        true,
    ))
}

/// `tap-drill DIAMETER PITCH [--drill D]`.
fn tap(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--drill"], &[])?;
    let [diameter, pitch] = a.words.as_slice() else {
        return Err("tap-drill needs the diameter and the pitch of the thread".to_owned());
    };
    // M6 is 6 mm
    let diameter = diameter.strip_prefix(['M', 'm']).unwrap_or(diameter);
    let t = shopcalc::tap(
        mm(&a, diameter)?,
        mm(&a, pitch)?,
        a.value("--drill").map(|t| mm(&a, t)).transpose()?,
    )?;
    Ok((
        line(
            &a,
            Msg::ShopTap,
            &[&d(t.drill, 3), &d(t.minor, 3), &d(t.engagement, 1)],
        ),
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::stl_binary;
    use crate::meshprint::tests::block;
    use std::fs;

    fn folder() -> crate::testfolder::TestFolder {
        crate::testfolder::TestFolder::new("shopcli")
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    fn stl(dir: &Path, name: &str, meshes: &[Mesh]) -> PathBuf {
        let mut all = Mesh::default();
        for m in meshes {
            let base = all.vertices.len() as u32;
            all.vertices.extend_from_slice(&m.vertices);
            all.triangles
                .extend(m.triangles.iter().map(|t| t.map(|k| k + base)));
        }
        let path = dir.join(name);
        fs::write(&path, stl_binary(&[("part", &all)])).unwrap();
        path
    }

    fn cube() -> Mesh {
        block([0.0; 3], [10.0, 10.0, 10.0])
    }

    #[test]
    fn the_cavity_of_a_hollow_part_is_told_apart_from_a_part() {
        let dir = folder();
        let mut hollow = block([2.0; 3], [8.0; 3]);
        for t in &mut hollow.triangles {
            t.swap(1, 2);
        }
        let both = stl(&dir, "hollow.stl", &[cube(), hollow]);
        let (text, _) = run("mesh-split", &args(&[&s(&both), &s(&dir.join("p.stl"))])).unwrap();
        assert_eq!(text.matches("turned inwards").count(), 1, "{text}");
    }

    #[test]
    fn a_file_of_two_boxes_splits_into_two_and_merges_back() {
        let dir = folder();
        let both = stl(
            &dir,
            "both.stl",
            &[cube(), block([20.0, 0.0, 0.0], [25.0, 5.0, 5.0])],
        );
        let out = dir.join("part.stl");
        let (text, ok) = run("mesh-split", &args(&[&s(&both), &s(&out)])).unwrap();
        assert!(ok && text.contains("Wrote 2 pieces"), "{text}");
        let (one, two) = (dir.join("part-1.stl"), dir.join("part-2.stl"));
        assert!(one.is_file() && two.is_file());
        // a piece that is there stops the whole write
        fs::remove_file(&one).unwrap();
        let again = run("mesh-split", &args(&[&s(&both), &s(&out)])).unwrap_err();
        assert!(again.contains("nothing was written"), "{again}");
        assert!(!one.exists());
        run("mesh-split", &args(&[&s(&both), &s(&out), "--overwrite"])).unwrap();
        let merged = dir.join("merged.3mf");
        let (text, _) = run(
            "mesh-merge",
            &args(&[&s(&one), &s(&two), "--out", &s(&merged)]),
        )
        .unwrap();
        assert!(text.contains("2 solid(s) and 24 triangles"), "{text}");
        assert!(run("mesh-merge", &args(&[&s(&one), "--out", &s(&merged)])).is_err());
    }

    #[test]
    fn a_slab_is_laid_on_its_largest_side() {
        let dir = folder();
        let slab = stl(&dir, "slab.stl", &[block([0.0; 3], [2.0, 30.0, 20.0])]);
        let out = dir.join("laid.stl");
        let (text, ok) = run("mesh-orient", &args(&[&s(&slab), "--out", &s(&out)])).unwrap();
        assert!(ok && text.contains("height 2.000"), "{text}");
        let (text, _) = run("mesh-overhang", &args(&[&s(&out), "--lang", "es"])).unwrap();
        assert!(text.contains("600.00"), "{text}");
        assert!(run("mesh-orient", &args(&[&s(&slab), "--overwrite"])).is_err());
    }

    #[test]
    fn the_filament_of_a_cube_and_its_cost() {
        let dir = folder();
        let file = stl(&dir, "cube.stl", &[cube()]);
        let (text, ok) = run(
            "mesh-filament",
            &args(&[&s(&file), "--density", "1240", "--price", "20"]),
        )
        .unwrap();
        assert!(
            ok && text.contains("1.24 g") && text.contains("0.42 m"),
            "{text}"
        );
        assert!(text.contains("0.02"), "{text}");
        let none = run(
            "mesh-filament",
            &args(&[&s(&file), "--material", "nothing"]),
        );
        assert!(none.unwrap_err().contains("PLA"));
    }

    #[test]
    fn the_drawings_of_the_shapes_are_written_once() {
        let dir = folder();
        for (command, extra) in [
            (
                "sketch-gear",
                vec![
                    "--module", "2", "--teeth", "20", "--bore", "8", "--mate", "40",
                ],
            ),
            (
                "sketch-polygon",
                vec!["--sides", "6", "--across-flats", "10"],
            ),
            ("sketch-slot", vec!["--length", "20", "--width", "5"]),
            (
                "sketch-holes",
                vec![
                    "--columns",
                    "3",
                    "--rows",
                    "2",
                    "--step",
                    "10:10",
                    "--diameter",
                    "3",
                ],
            ),
        ] {
            let out = s(&dir.join(format!("{command}.dxf")));
            let mut line = vec![out.as_str()];
            line.extend(extra);
            let (text, ok) = run(command, &args(&line)).unwrap();
            assert!(ok && text.contains(command), "{text}");
            assert!(run(command, &args(&line)).is_err(), "{command} wrote over");
            if command == "sketch-gear" {
                assert!(text.contains("60.000") && text.contains("40.000"), "{text}");
            }
        }
        let holes = fs::read_to_string(dir.join("sketch-holes.dxf")).unwrap();
        assert_eq!(holes.matches("CIRCLE").count(), 6);
        let close = s(&dir.join("close.dxf"));
        assert!(run(
            "sketch-holes",
            &args(&[
                &close,
                "--columns",
                "2",
                "--rows",
                "1",
                "--step",
                "2:0",
                "--diameter",
                "3"
            ])
        )
        .is_err());
    }

    #[test]
    fn the_calculations_print_their_numbers_in_the_language() {
        let (text, _) = run(
            "flat-length",
            &args(&["50", "90", "30", "--thickness", "2", "--radius", "2"]),
        )
        .unwrap();
        assert!(text.contains("Flat length: 76.524 mm"), "{text}");
        let (text, _) = run(
            "stock-mass",
            &args(&["--round", "10", "--length", "1 m", "--density", "7850"]),
        )
        .unwrap();
        assert!(text.contains("616.54 g"), "{text}");
        let (text, _) = run(
            "spring-rate",
            &args(&[
                "--wire",
                "1",
                "--outer",
                "11",
                "--coils",
                "10",
                "--modulus",
                "80",
                "--travel",
                "5",
            ]),
        )
        .unwrap();
        assert!(
            text.contains("1.0000 N/mm") && text.contains("5.000 N"),
            "{text}"
        );
        let (text, _) = run(
            "beam-deflection",
            &args(&[
                "--support",
                "cantilever",
                "--rect",
                "20:10",
                "--length",
                "100",
                "--load",
                "50",
                "--modulus",
                "200",
            ]),
        )
        .unwrap();
        assert!(text.contains("15.00 MPa"), "{text}");
        let (text, _) = run("tap-drill", &args(&["M6", "1", "--lang", "es"])).unwrap();
        assert!(text.contains("5.000"), "{text}");
        assert!(run("tap-drill", &args(&["6"])).is_err());
        assert!(run("flat-length", &args(&["50", "90"])).is_err());
    }

    #[test]
    fn a_split_writes_all_its_pieces_or_none_and_names_the_ones_of_an_earlier_run() {
        let dir = folder();
        let both = stl(
            &dir,
            "both.stl",
            &[cube(), block([20.0, 0.0, 0.0], [25.0, 5.0, 5.0])],
        );
        let out = dir.join("part.stl");
        fs::create_dir(dir.join("part-2.stl")).unwrap();
        let words = args(&[&s(&both), &s(&out), "--overwrite"]);
        assert!(run("mesh-split", &words).is_err());
        assert!(!dir.join("part-1.stl").exists());
        fs::remove_dir(dir.join("part-2.stl")).unwrap();
        fs::write(dir.join("part-3.stl"), b"of an earlier run").unwrap();
        let (text, ok) = run("mesh-split", &words).unwrap();
        assert!(ok && text.contains("part-3.stl"), "{text}");
        assert!(dir.join("part-2.stl").is_file());
        assert!(!fs::read_dir(&*dir).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("partial")));
    }
}
