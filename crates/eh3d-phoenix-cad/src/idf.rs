// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/idf.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! IDF 3.0 (Intermediate Data Format), the files that electronic and mechanical design programs
//! pass each other: a board file (`.emn`) and a library file (`.emp`). Written from the public
//! text of the version 3.0 of the specification.
//!
//! [`read`] turns them into the board of the suite ([`BoardArtifact`]): the first loop of
//! `.BOARD_OUTLINE` and its thickness, the holes of `.DRILLED_HOLES` of the chosen kind, and for
//! each placed component of `.PLACEMENT` whose outline is in the library the rectangle that holds
//! it and its height (the height of the library plus the mounting offset). Arcs become chords. A
//! component under the board is mirrored about its own `y` axis after the turn, as the figure of
//! the specification draws it. The other loops of the outline are the cutouts of the board and
//! `.ROUTE_KEEPOUT`, `.VIA_KEEPOUT` and `.PLACE_KEEPOUT` are its keep-outs; a cutout that cannot
//! be read stops the import. The board of the suite holds no routing or placement outlines: they
//! are counted and [`drawing`] writes them as layers of a DXF drawing. Notes are not read.
//!
//! [`write`] writes the board back: every part becomes a component of its own with a rectangular
//! outline, the cutouts become further loops of the outline and the keep-outs their sections.
//! Connectors have no place in the format.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::boardart::{
    id_from, BoardArtifact, Forbids, Keepout, KeepoutSide, Part, Ring, MAX_CUTOUTS, MAX_KEEPOUTS,
    MAX_PARTS,
};
use crate::config::MechanicalLimits;
use crate::mount::{BoardHole, BoardInterface};
use crate::{CadError, Length};

/// The most chords of one arc.
const MAX_CHORDS: usize = 10_000;
/// The most points of all the outlines of a library.
const MAX_LIBRARY_POINTS: usize = 1_000_000;

/// Which drilled holes become holes of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holes {
    /// The ones of the type `MTG`.
    Mounting,
    /// `MTG` and every hole that is not plated.
    Unplated,
    /// Every hole.
    All,
}

impl Holes {
    /// The choice of a word: `mtg`, `npth` or `all`.
    pub fn from_word(word: &str) -> Option<Holes> {
        match word {
            "mtg" => Some(Holes::Mounting),
            "npth" => Some(Holes::Unplated),
            "all" => Some(Holes::All),
            _ => None,
        }
    }
}

/// The sections of a board file with areas, with what they forbid; `None` for the ones that only
/// mark an area, which the board of the suite does not hold.
const REGIONS: [(&str, Option<Forbids>); 6] = [
    ("ROUTE_KEEPOUT", Some(Forbids::Route)),
    ("VIA_KEEPOUT", Some(Forbids::Via)),
    ("PLACE_KEEPOUT", Some(Forbids::Place)),
    ("ROUTE_OUTLINE", None),
    ("PLACE_OUTLINE", None),
    ("OTHER_OUTLINE", None),
];

/// One closed outline of a board file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// The layer it takes in a drawing: `BOARD`, `CUTOUT` or the name of its section.
    pub layer: &'static str,
    /// Its corners in nanometres, without the closing one.
    pub corners: Vec<(i64, i64)>,
}

/// What was read, and what was left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdfImport {
    /// The outline of the board, then its cutouts and the areas of the file, as they can be drawn.
    pub regions: Vec<Region>,
    /// Keep-outs carried into the board.
    pub keepouts: usize,
    /// Routing, placement and other outlines, which the board of the suite has not.
    pub other_outlines: usize,
    /// Keep-outs and outlines that could not be read as closed outlines.
    pub unreadable: usize,
    /// The board.
    pub artifact: BoardArtifact,
    /// Loops of the outline after the first: the cutouts carried into the board.
    pub cutouts: usize,
    /// Drilled holes of a kind that was not chosen.
    pub holes_left_out: usize,
    /// Components that are not placed.
    pub unplaced: usize,
    /// Placed components with no outline in the library, or no height above the board.
    pub without_shape: usize,
    /// Loops of components of the library after their first one, which are not drawn.
    pub library_loops_left: usize,
    /// Components the library lists again: the last one of a name and part number is the one used.
    pub library_repeats: usize,
}

fn bad(why: impl Into<String>) -> CadError {
    CadError::BoardArtifact(format!("IDF: {}", why.into()))
}

/// The fields of a line: parted by blanks, a text with blanks between quotes.
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            out.push(chars.by_ref().take_while(|c| *c != '"').collect());
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                word.push(c);
                chars.next();
            }
            out.push(word);
        }
    }
    out
}

/// One section: its name without the point and its records.
struct Section {
    name: String,
    records: Vec<Vec<String>>,
}

fn sections(text: &str) -> Result<Vec<Section>, CadError> {
    let mut out = Vec::new();
    let mut open: Option<Section> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let record = fields(line);
        let Some(first) = record.first() else {
            continue;
        };
        // a number such as `.5` starts with a point too
        let keyword = first
            .strip_prefix('.')
            .filter(|k| k.starts_with(|c: char| c.is_ascii_alphabetic()));
        if let Some(keyword) = keyword {
            let keyword = keyword.to_ascii_uppercase();
            match open.take() {
                None => {
                    open = Some(Section {
                        name: keyword,
                        records: Vec::new(),
                    });
                }
                Some(section) => {
                    if keyword != format!("END_{}", section.name) {
                        return Err(bad(format!("the section .{} is not ended", section.name)));
                    }
                    out.push(section);
                }
            }
        } else {
            open.as_mut()
                .ok_or_else(|| bad("a record stands outside the sections"))?
                .records
                .push(record);
        }
    }
    if let Some(section) = open {
        return Err(bad(format!("the section .{} is not ended", section.name)));
    }
    Ok(out)
}

fn number(record: &[String], at: usize) -> Result<f64, CadError> {
    record
        .get(at)
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            bad(format!(
                "a number is missing or wrong in: {}",
                record.join(" ")
            ))
        })
}

fn unit_nm(word: Option<&String>) -> Result<f64, CadError> {
    match word.map(|w| w.to_ascii_uppercase()).as_deref() {
        Some("MM") => Ok(1_000_000.0),
        Some("THOU") => Ok(25_400.0),
        _ => Err(bad("the units are MM or THOU")),
    }
}

/// Checks the header and gives its records.
fn header<'a>(sections: &'a [Section], kind: &str) -> Result<&'a [Vec<String>], CadError> {
    let header = sections
        .first()
        .filter(|s| s.name == "HEADER")
        .ok_or_else(|| bad("the file does not start with .HEADER"))?;
    let first = header
        .records
        .first()
        .ok_or_else(|| bad("the header is empty"))?;
    if first.first().is_none_or(|t| !t.eq_ignore_ascii_case(kind)) {
        return Err(bad(format!("this is not a {kind}")));
    }
    if number(first, 1)? != 3.0 {
        return Err(bad("only the version 3.0 is read"));
    }
    Ok(&header.records)
}

/// A point of a loop: its label, its place in nanometres and the angle of the way to it.
struct Point {
    label: i64,
    at: (f64, f64),
    angle: f64,
}

fn point(record: &[String], unit: f64) -> Result<Point, CadError> {
    let at = (number(record, 1)? * unit, number(record, 2)? * unit);
    if at.0.abs() >= (1u64 << 40) as f64 || at.1.abs() >= (1u64 << 40) as f64 {
        return Err(bad("a coordinate is outside the range of lengths"));
    }
    let angle = number(record, 3)?;
    if angle.abs() > 360.0 {
        return Err(bad("an angle is more than a turn"));
    }
    Ok(Point {
        label: number(record, 0)? as i64,
        at,
        angle,
    })
}

fn chords(radius: f64, sweep: f64, sag: f64) -> usize {
    let step = 2.0 * (1.0 - (sag / radius).min(1.0)).acos();
    let n = (sweep.abs() / step)
        .ceil()
        .max((sweep.abs() / (PI / 4.0)).ceil());
    (n.max(1.0) as usize).min(MAX_CHORDS)
}

/// The corners of each loop, in the order the loops come, without the closing corner.
fn loops(points: &[Point], sag: f64) -> Result<Vec<Vec<(f64, f64)>>, CadError> {
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut total = 0usize;
    let mut label = None;
    let mut before = (0.0, 0.0);
    for p in points {
        if label != Some(p.label) {
            label = Some(p.label);
            out.push(vec![p.at]);
            before = p.at;
            total += 1;
            continue;
        }
        let shape = out.last_mut().ok_or_else(|| bad("a loop has no start"))?;
        if p.angle.abs() == 360.0 {
            // the point before is the centre, this one lies on the circle
            let radius = (p.at.0 - before.0).hypot(p.at.1 - before.1);
            if radius <= 0.0 {
                return Err(bad("a circle has no radius"));
            }
            let n = chords(radius, 2.0 * PI, sag).max(8);
            let from = (p.at.1 - before.1).atan2(p.at.0 - before.0);
            shape.clear();
            for i in 0..n {
                let a = from + p.angle.signum() * 2.0 * PI * i as f64 / n as f64;
                shape.push((before.0 + radius * a.cos(), before.1 + radius * a.sin()));
            }
            total += n;
        } else if p.angle == 0.0 {
            shape.push(p.at);
            total += 1;
        } else {
            let (dx, dy) = (p.at.0 - before.0, p.at.1 - before.1);
            let chord = dx.hypot(dy);
            if chord <= 0.0 {
                return Err(bad("an arc has no length"));
            }
            let sweep = p.angle * PI / 180.0;
            let half = sweep / 2.0;
            let h = (chord / 2.0) / half.tan();
            let centre = (
                (before.0 + p.at.0) / 2.0 - dy / chord * h,
                (before.1 + p.at.1) / 2.0 + dx / chord * h,
            );
            let radius = (chord / 2.0) / half.sin().abs();
            let n = chords(radius, sweep, sag);
            let from = (before.1 - centre.1).atan2(before.0 - centre.0);
            for i in 1..n {
                let a = from + sweep * i as f64 / n as f64;
                shape.push((centre.0 + radius * a.cos(), centre.1 + radius * a.sin()));
            }
            shape.push(p.at);
            total += n;
        }
        if total > MAX_LIBRARY_POINTS {
            return Err(bad("the outlines have too many points"));
        }
        before = p.at;
    }
    for shape in &mut out {
        if shape.len() > 1 {
            let (a, b) = (shape[0], shape[shape.len() - 1]);
            if (a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0 {
                shape.pop();
            }
        }
    }
    Ok(out)
}

/// A component of the library: its outline and its height in nanometres.
struct Shape {
    outline: Vec<(f64, f64)>,
    height: f64,
}

/// The components of a library and what of it is not used.
#[derive(Default)]
struct Library {
    /// The components by geometry name and part number.
    shapes: BTreeMap<(String, String), Shape>,
    /// Loops after the first one of a component.
    loops_left: usize,
    /// Components listed again.
    repeats: usize,
}

/// The components of a library by geometry name and part number.
fn library(text: &str, sag: f64) -> Result<Library, CadError> {
    let all = sections(text)?;
    header(&all, "LIBRARY_FILE")?;
    let mut out = Library::default();
    for section in all
        .iter()
        .filter(|s| s.name == "ELECTRICAL" || s.name == "MECHANICAL")
    {
        let first = section
            .records
            .first()
            .filter(|r| r.len() >= 4)
            .ok_or_else(|| bad("a component of the library has no name, unit and height"))?;
        let unit = unit_nm(first.get(2))?;
        let points = section.records[1..]
            .iter()
            .filter(|r| r.first().is_none_or(|t| !t.eq_ignore_ascii_case("PROP")))
            .map(|r| point(r, unit))
            .collect::<Result<Vec<_>, _>>()?;
        let mut found = loops(&points, sag)?.into_iter();
        let outline = found.next().unwrap_or_default();
        out.loops_left += found.count();
        let shape = Shape {
            outline,
            height: number(first, 3)? * unit,
        };
        let key = (first[0].clone(), first[1].clone());
        if out.shapes.insert(key, shape).is_some() {
            out.repeats += 1;
        }
    }
    Ok(out)
}

fn length(nm: f64) -> Result<Length, CadError> {
    if nm.is_nan() || nm.abs() >= (1u64 << 52) as f64 {
        return Err(bad("a length is out of range"));
    }
    Length::new(nm.round() as i64).map_err(|_| bad("a length is out of range"))
}

/// A name without control characters and no longer than the limit.
fn name(text: &str, most: usize) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > most {
            break;
        }
        out.push(c);
    }
    out
}

/// A loop as an area of a drawing, when it has at least three corners within the range of lengths.
fn region(layer: &'static str, shape: &[(f64, f64)]) -> Option<Region> {
    let corners = shape
        .iter()
        .map(|p| Some((length(p.0).ok()?.get(), length(p.1).ok()?.get())))
        .collect::<Option<Vec<_>>>()?;
    (corners.len() >= 3).then_some(Region { layer, corners })
}

/// The corners of an area as lengths of the board, running counter-clockwise whatever way the file
/// drew them.
fn ring_of(corners: &[(i64, i64)]) -> Result<Ring, CadError> {
    let mut ring = corners
        .iter()
        .map(|p| Ok((length(p.0 as f64)?, length(p.1 as f64)?)))
        .collect::<Result<Ring, CadError>>()?;
    let points = wound(&ring, true);
    if points.first() != corners.first() || points.get(1) != corners.get(1) {
        ring.reverse();
    }
    Ok(ring)
}

/// The layers and the height of a keep-out, from the record before its points. A side that is not
/// known forbids every layer; a height of nothing forbids every part.
fn keepout_header(
    records: &[Vec<String>],
    kind: Forbids,
    unit: f64,
) -> Result<(KeepoutSide, Option<Length>), CadError> {
    let header = records.iter().find(|r| r.len() < 4);
    let side = match header.and_then(|r| r.first()) {
        Some(word) if kind != Forbids::Via => KeepoutSide::EVERY
            .into_iter()
            .find(|s| s.name().eq_ignore_ascii_case(word))
            .unwrap_or(KeepoutSide::All),
        _ => KeepoutSide::All,
    };
    let height = match header {
        Some(r) if kind == Forbids::Place && r.len() > 1 => Some(length(number(r, 1)? * unit)?),
        _ => None,
    };
    Ok((side, height.filter(|h| h.get() > 0)))
}

/// The outlines of a board file as a text DXF drawing in millimetres, one layer for each kind, which
/// `sketch-import --layers` takes one at a time.
pub fn drawing(regions: &[Region]) -> String {
    let mut out = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for area in regions {
        for (at, a) in area.corners.iter().enumerate() {
            let b = area.corners[(at + 1) % area.corners.len()];
            if *a == b {
                continue;
            }
            let _ = write!(
                out,
                "0\nLINE\n8\n{}\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
                area.layer,
                mm(a.0),
                mm(a.1),
                mm(b.0),
                mm(b.1)
            );
        }
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

/// Reads a board file and, for the outlines and heights of the components, its library file.
/// Arcs are cut into chords that sag by no more than `chord_nm`.
pub fn read(
    board: &str,
    library_text: Option<&str>,
    holes: Holes,
    chord_nm: i64,
    limits: &MechanicalLimits,
) -> Result<IdfImport, CadError> {
    if board.len() > limits.max_bytes || library_text.is_some_and(|l| l.len() > limits.max_bytes) {
        return Err(bad("the file is larger than the limit"));
    }
    let sag = chord_nm.max(1) as f64;
    let all = sections(board)?;
    let unit = unit_nm(
        header(&all, "BOARD_FILE")?
            .get(1)
            .and_then(|record| record.get(1)),
    )?;
    let components = match library_text {
        Some(text) => library(text, sag)?,
        None => Library::default(),
    };

    let outline = all
        .iter()
        .find(|s| s.name == "BOARD_OUTLINE")
        .ok_or_else(|| bad("there is no .BOARD_OUTLINE"))?;
    let first = outline
        .records
        .first()
        .ok_or_else(|| bad("the outline is empty"))?;
    let thickness = length(number(first, 0)? * unit)?;
    if thickness.get() <= 0 {
        return Err(bad("the thickness of the board is not positive"));
    }
    let points = outline.records[1..]
        .iter()
        .map(|r| point(r, unit))
        .collect::<Result<Vec<_>, _>>()?;
    let mut shapes = loops(&points, sag)?.into_iter();
    let shape = shapes.next().unwrap_or_default();
    let rest: Vec<_> = shapes.collect();
    let cutouts = rest.len();
    if shape.len() < 3 {
        return Err(bad("the outline has fewer than three points"));
    }
    if shape.len() > limits.max_outline_points {
        return Err(bad("the outline has more points than the limit"));
    }
    let corners = shape
        .iter()
        .map(|p| Ok((length(p.0)?, length(p.1)?)))
        .collect::<Result<Vec<_>, CadError>>()?;

    let mut regions = vec![Region {
        layer: "BOARD",
        corners: corners.iter().map(|(x, y)| (x.get(), y.get())).collect(),
    }];
    let (mut other_outlines, mut unreadable) = (0, 0);
    if rest.len() > MAX_CUTOUTS {
        return Err(bad("there are more cutouts than the limit"));
    }
    let mut openings = Vec::new();
    for hole in &rest {
        // a board is never made without one of its cutouts
        let area = region("CUTOUT", hole)
            .filter(|a| a.corners.len() <= limits.max_outline_points)
            .ok_or_else(|| bad("a cutout of the board cannot be read"))?;
        openings.push(ring_of(&area.corners)?);
        regions.push(area);
    }
    let mut kept = Vec::new();
    for (name, forbids) in REGIONS {
        for section in all.iter().filter(|s| s.name == name) {
            // the first record of most of these sections names layers, a side or a height: a point
            // of a loop has four fields
            let found = section
                .records
                .iter()
                .filter(|r| r.len() >= 4)
                .map(|r| point(r, unit))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|points| loops(&points, sag));
            let Ok(found) = found else {
                unreadable += 1;
                continue;
            };
            if found.is_empty() {
                unreadable += 1;
            }
            for shape in &found {
                let Some(area) = region(name, shape) else {
                    unreadable += 1;
                    continue;
                };
                match forbids {
                    Some(kind) => {
                        if area.corners.len() > limits.max_outline_points {
                            return Err(bad("a keep-out has more points than the limit"));
                        }
                        if kept.len() >= MAX_KEEPOUTS {
                            return Err(bad("there are more keep-outs than the limit"));
                        }
                        let (side, height) = keepout_header(&section.records, kind, unit)?;
                        kept.push(Keepout {
                            kind,
                            side,
                            height,
                            outline: ring_of(&area.corners)?,
                        });
                    }
                    None => other_outlines += 1,
                }
                regions.push(area);
            }
        }
    }

    let mut drilled = Vec::new();
    let mut holes_left_out = 0;
    let mut ids = BTreeSet::new();
    for record in all
        .iter()
        .filter(|s| s.name == "DRILLED_HOLES")
        .flat_map(|s| &s.records)
    {
        let diameter = length(number(record, 0)? * unit)?;
        let (x, y) = (
            length(number(record, 1)? * unit)?,
            length(number(record, 2)? * unit)?,
        );
        let is =
            |at: usize, word: &str| record.get(at).is_some_and(|t| t.eq_ignore_ascii_case(word));
        let chosen = match holes {
            Holes::Mounting => is(5, "MTG"),
            Holes::Unplated => is(5, "MTG") || is(3, "NPTH"),
            Holes::All => true,
        };
        if !chosen || diameter.get() <= 0 {
            holes_left_out += 1;
            continue;
        }
        let label = format!("H{}", drilled.len() + 1);
        let id = id_from(&format!("hole {label} {} {}", x.get(), y.get()))?;
        if !ids.insert(id) {
            holes_left_out += 1;
            continue;
        }
        if drilled.len() >= limits.max_board_holes {
            return Err(bad("there are more holes than the limit"));
        }
        drilled.push(BoardHole {
            id,
            name: label,
            x,
            y,
            diameter,
        });
    }

    let mut parts = Vec::new();
    let mut unplaced = 0;
    let mut without_shape = 0;
    for section in all.iter().filter(|s| s.name == "PLACEMENT") {
        if !section.records.len().is_multiple_of(2) {
            return Err(bad("a component of the placement has one record only"));
        }
        for pair in section.records.chunks(2) {
            let (who, place) = (&pair[0], &pair[1]);
            if who.len() < 3 || place.len() < 6 {
                return Err(bad("a record of the placement has too few fields"));
            }
            if place[5].eq_ignore_ascii_case("UNPLACED") {
                unplaced += 1;
                continue;
            }
            let bottom = if place[4].eq_ignore_ascii_case("BOTTOM") {
                true
            } else if place[4].eq_ignore_ascii_case("TOP") {
                false
            } else {
                return Err(bad("the side of a component is TOP or BOTTOM"));
            };
            let at = (number(place, 0)? * unit, number(place, 1)? * unit);
            let offset = number(place, 2)? * unit;
            let (sin, cos) = (number(place, 3)? * PI / 180.0).sin_cos();
            let shape = components.shapes.get(&(who[0].clone(), who[1].clone()));
            let Some(shape) = shape.filter(|s| !s.outline.is_empty()) else {
                without_shape += 1;
                continue;
            };
            let mut low = (f64::MAX, f64::MAX);
            let mut high = (f64::MIN, f64::MIN);
            for p in &shape.outline {
                let turned = (cos * p.0 - sin * p.1, sin * p.0 + cos * p.1);
                let x = at.0 + if bottom { -turned.0 } else { turned.0 };
                let y = at.1 + turned.1;
                low = (low.0.min(x), low.1.min(y));
                high = (high.0.max(x), high.1.max(y));
            }
            let (x, y) = (length(low.0)?, length(low.1)?);
            let width = length(high.0 - low.0)?;
            let depth = length(high.1 - low.1)?;
            let height = length(shape.height + offset)?;
            if width.get() <= 0 || depth.get() <= 0 || height.get() <= 0 {
                without_shape += 1;
                continue;
            }
            if parts.len() >= MAX_PARTS {
                return Err(bad("there are more components than the limit"));
            }
            let reference = &who[2];
            let label = if ["NOREFDES", "BOARD"]
                .iter()
                .any(|w| reference.eq_ignore_ascii_case(w))
            {
                &who[1]
            } else {
                reference
            };
            parts.push(Part {
                name: name(label, limits.max_name_bytes),
                x,
                y,
                width,
                depth,
                height,
                bottom,
            });
        }
    }

    let tallest = parts.iter().filter(|p| !p.bottom).map(|p| p.height).max();
    let keepouts = kept.len();
    Ok(IdfImport {
        artifact: BoardArtifact {
            board: BoardInterface {
                outline: corners,
                holes: drilled,
                thickness,
                tallest_component: tallest,
                placement: None,
            },
            parts,
            connectors: Vec::new(),
            cutouts: openings,
            keepouts: kept,
        },
        regions,
        keepouts,
        other_outlines,
        unreadable,
        cutouts,
        holes_left_out,
        unplaced,
        without_shape,
        library_loops_left: components.loops_left,
        library_repeats: components.repeats,
    })
}

/// Millimetres with all the nanometres and no useless zeros, at least one decimal.
fn mm(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let n = nm.unsigned_abs();
    let mut out = format!("{sign}{}.{:06}", n / 1_000_000, n % 1_000_000);
    while out.ends_with('0') && !out.ends_with(".0") {
        out.pop();
    }
    out
}

/// A field between quotes, with nothing in it that would end it early.
fn quoted(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c == '"' || c.is_control() { '_' } else { c })
        .collect();
    format!("\"{clean}\"")
}

/// The same program and no date, so that the same board gives the same bytes; the format asks for
/// a date and gets the first one.
const SOURCE: &str = "\"EH3D-PHOENIX-CAD\" 1970/01/01.00:00:00 1";

fn loop_of(out: &mut String, label: usize, corners: &[(i64, i64)]) {
    for (x, y) in corners.iter().chain(corners.first()) {
        let _ = writeln!(out, "{label} {} {} 0.0", mm(*x), mm(*y));
    }
}

/// The corners of a ring, running counter-clockwise or clockwise as asked.
fn wound(ring: &[(Length, Length)], counter_clockwise: bool) -> Vec<(i64, i64)> {
    let mut corners: Vec<(i64, i64)> = ring.iter().map(|(x, y)| (x.get(), y.get())).collect();
    let twice_area: i128 = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1))
        .sum();
    if (twice_area < 0) == counter_clockwise {
        corners.reverse();
    }
    corners
}

/// The board file and the library file of a board.
pub fn write(artifact: &BoardArtifact, board_name: &str) -> (String, String) {
    let board = &artifact.board;
    let mut emn = format!(
        ".HEADER\nBOARD_FILE 3.0 {SOURCE}\n{} MM\n.END_HEADER\n.BOARD_OUTLINE UNOWNED\n{}\n",
        quoted(board_name),
        mm(board.thickness.get())
    );
    // the outline of a board runs counter-clockwise, its cutouts clockwise
    loop_of(&mut emn, 0, &wound(&board.outline, true));
    for (i, cutout) in artifact.cutouts.iter().enumerate() {
        loop_of(&mut emn, i + 1, &wound(cutout, false));
    }
    emn.push_str(".END_BOARD_OUTLINE\n.DRILLED_HOLES\n");
    for h in &board.holes {
        let _ = writeln!(
            emn,
            "{} {} {} NPTH BOARD MTG UNOWNED",
            mm(h.diameter.get()),
            mm(h.x.get()),
            mm(h.y.get())
        );
    }
    emn.push_str(".END_DRILLED_HOLES\n");
    for k in &artifact.keepouts {
        let (section, header) = match k.kind {
            Forbids::Route => ("ROUTE_KEEPOUT", Some(k.side.name().to_ascii_uppercase())),
            Forbids::Via => ("VIA_KEEPOUT", None),
            Forbids::Place => {
                let side = match k.side {
                    KeepoutSide::Top => "TOP",
                    KeepoutSide::Bottom => "BOTTOM",
                    _ => "BOTH",
                };
                let height = mm(k.height.map_or(0, Length::get));
                ("PLACE_KEEPOUT", Some(format!("{side} {height}")))
            }
        };
        let _ = writeln!(emn, ".{section} UNOWNED");
        if let Some(header) = header {
            let _ = writeln!(emn, "{header}");
        }
        loop_of(&mut emn, 0, &wound(&k.outline, true));
        let _ = writeln!(emn, ".END_{section}");
    }
    emn.push_str(".PLACEMENT\n");
    let mut emp = format!(".HEADER\nLIBRARY_FILE 3.0 {SOURCE}\n.END_HEADER\n");
    for (i, part) in artifact.parts.iter().enumerate() {
        let n = i + 1;
        let _ = writeln!(emn, "G{n} P{n} {}", quoted(&part.name));
        // a part under the board is mirrored by the reader, so its outline lies the other way
        let side = if part.bottom { "BOTTOM" } else { "TOP" };
        let _ = writeln!(
            emn,
            "{} {} 0.0 0.0 {side} PLACED",
            mm(part.x.get()),
            mm(part.y.get())
        );
        let _ = writeln!(emp, ".ELECTRICAL\nG{n} P{n} MM {}", mm(part.height.get()));
        let across = if part.bottom {
            -part.width.get()
        } else {
            part.width.get()
        };
        let depth = part.depth.get();
        let mut rect = vec![(0, 0), (across, 0), (across, depth), (0, depth)];
        if part.bottom {
            rect.reverse();
        }
        loop_of(&mut emp, 0, &rect);
        emp.push_str(".END_ELECTRICAL\n");
    }
    emn.push_str(".END_PLACEMENT\n");
    (emn, emp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    const MM: i64 = 1_000_000;

    fn limits() -> MechanicalLimits {
        Settings::defaults().mechanical
    }

    fn take(board: &str, lib: Option<&str>, holes: Holes) -> IdfImport {
        read(board, lib, holes, 5_000, &limits()).unwrap()
    }

    const HEAD: &str = ".HEADER\nBOARD_FILE 3.0 \"a tool\" 2000/01/01.00:00:00 1\n\"my board\" THOU\n.END_HEADER\n";
    const SQUARE: &str = ".BOARD_OUTLINE MCAD\n62\n0 0 0 0\n0 1000 0 0\n0 1000 1000 0\n0 0 1000 0\n0 0 0 0\n1 500 500 0\n1 500 600 360\n.END_BOARD_OUTLINE\n";
    const HOLES: &str = "# a note\n.DRILLED_HOLES\n125 100 100 NPTH BOARD MTG ECAD\n125 900 100 NPTH BOARD TOOL ECAD\n30 500 100 PTH J1 PIN ECAD\n.END_DRILLED_HOLES\n";
    const PLACED: &str = ".PLACEMENT\ng1 p1 J1\n500 500 0 90 TOP PLACED\ng1 p1 J2\n500 500 10 90 BOTTOM ECAD\ng2 p2 U1\n0 0 0 0 TOP PLACED\ng1 p1 J3\n0 0 0 0 TOP UNPLACED\n.END_PLACEMENT\n";
    const LIBRARY: &str = ".HEADER\nLIBRARY_FILE 3.0 x 2000/01/01.00:00:00 1\n.END_HEADER\n.ELECTRICAL\ng1 p1 THOU 100\n0 0 0 0\n0 200 0 0\n0 200 50 0\n0 0 50 0\n0 0 0 0\nPROP CAPACITANCE 1\n.END_ELECTRICAL\n";

    #[test]
    fn a_board_in_thou_is_read_with_its_holes_and_turned_parts() {
        let text = format!("{HEAD}{SQUARE}{HOLES}{PLACED}");
        let got = take(&text, Some(LIBRARY), Holes::Mounting);
        let thou = 25_400;
        let board = &got.artifact.board;
        assert_eq!(board.thickness.get(), 62 * thou);
        assert_eq!(board.outline.len(), 4);
        assert_eq!(got.cutouts, 1);
        // the outline and the cutout can be drawn, each on its layer, and read back as a sketch
        assert_eq!(
            (got.keepouts, got.other_outlines, got.unreadable),
            (0, 0, 0)
        );
        let layers: Vec<&str> = got.regions.iter().map(|r| r.layer).collect();
        assert_eq!(layers, ["BOARD", "CUTOUT"]);
        let found = crate::dxf_import::layers(&drawing(&got.regions)).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["BOARD", "CUTOUT"]);
        assert_eq!(found["BOARD"], got.regions[0].corners.len());
        assert_eq!(found["CUTOUT"], got.regions[1].corners.len());
        assert_eq!((board.holes.len(), got.holes_left_out), (1, 2));
        assert_eq!(board.holes[0].diameter.get(), 125 * thou);
        assert_eq!((got.unplaced, got.without_shape), (1, 1));
        let part = |i: usize| {
            let p = &got.artifact.parts[i];
            [
                p.x.get(),
                p.y.get(),
                p.width.get(),
                p.depth.get(),
                p.height.get(),
            ]
            .map(|v| v / thou)
        };
        // 200 x 50 turned a quarter turn at (500, 500)
        assert_eq!(part(0), [450, 500, 50, 200, 100]);
        // under the board it is mirrored, and lifted by its offset
        assert_eq!(part(1), [500, 500, 50, 200, 110]);
        assert!(got.artifact.parts[1].bottom);
        assert_eq!(board.tallest_component.unwrap().get(), 100 * thou);
        assert_eq!(
            take(&text, None, Holes::Unplated)
                .artifact
                .board
                .holes
                .len(),
            2
        );
        assert_eq!(take(&text, None, Holes::All).holes_left_out, 0);
        assert_eq!(take(&text, None, Holes::All).without_shape, 3);
    }

    #[test]
    fn arcs_and_circles_of_the_outline_become_chords_on_the_curve() {
        let head = ".HEADER\nBOARD_FILE 3.0 t d 1\nb MM\n.END_HEADER\n.BOARD_OUTLINE ECAD\n1.6\n";
        let round = format!("{head}0 10 10 0\n0 15 10 360\n.END_BOARD_OUTLINE\n");
        let got = take(&round, None, Holes::All).artifact.board.outline;
        assert!(got.len() > 16);
        for (x, y) in got {
            let r = ((x.get() - 10 * MM) as f64).hypot((y.get() - 10 * MM) as f64);
            assert!((r - 5.0 * MM as f64).abs() < 2.0, "{r}");
        }
        // half a turn counter-clockwise from the right end to the left end goes over the top
        let half = format!("{head}0 10 0 0\n0 -10 0 180\n0 10 0 0\n.END_BOARD_OUTLINE\n");
        let got = take(&half, None, Holes::All).artifact.board.outline;
        assert!(got.iter().all(|p| p.1.get() >= 0));
        assert_eq!(got.iter().map(|p| p.1.get()).max().unwrap(), 10 * MM);
    }

    #[test]
    fn a_board_written_is_read_again_the_same() {
        let text = format!("{HEAD}{SQUARE}{HOLES}{PLACED}");
        let first = take(&text, Some(LIBRARY), Holes::All).artifact;
        let (emn, emp) = write(&first, "a \"board\"");
        assert_eq!(write(&first, "a \"board\""), (emn.clone(), emp.clone()));
        let again = take(&emn, Some(&emp), Holes::Mounting);
        assert_eq!(again.artifact, first);
        assert_eq!(
            (again.cutouts, again.holes_left_out, again.without_shape),
            (1, 0, 0)
        );
    }

    #[test]
    fn cutouts_and_keepouts_go_to_idf_and_come_back() {
        let board = crate::boardart::tests::shaped();
        let (emn, emp) = write(&board, "shaped");
        let got = take(&emn, Some(&emp), Holes::Mounting);
        assert_eq!((got.cutouts, got.keepouts, got.unreadable), (1, 3, 0));
        assert_eq!(got.artifact.cutouts, board.cutouts);
        assert_eq!(got.artifact.keepouts, board.keepouts);
        assert_eq!(got.artifact.version(), 2);
        // a cutout that cannot be read stops the import
        let broken = emn.replace(".END_BOARD_OUTLINE", "9 1.0 1.0 0.0\n.END_BOARD_OUTLINE");
        let error = read(&broken, Some(&emp), Holes::All, 5_000, &limits()).unwrap_err();
        assert_eq!(error.code(), "PHOENIX-CAD-066");
    }

    #[test]
    fn broken_files_are_refused_and_damage_never_panics() {
        let good = format!("{HEAD}{SQUARE}{HOLES}{PLACED}");
        for wrong in [
            "",
            "hello",
            ".HEADER\n",
            ".HEADER\nPANEL_FILE 3.0 t d 1\nb MM\n.END_HEADER\n",
            ".HEADER\nBOARD_FILE 2.0 t d 1\nb MM\n.END_HEADER\n",
            ".HEADER\nBOARD_FILE 3.0 t d 1\nb CM\n.END_HEADER\n",
            &good.replace(".END_BOARD_OUTLINE", ".END_NOTES"),
            &good.replace("62\n", "0\n"),
            &good.replace("0 1000 0 0\n", "0 1e30 0 0\n"),
        ] {
            let err = read(wrong, None, Holes::All, 5_000, &limits()).unwrap_err();
            assert_eq!(err.code(), "PHOENIX-CAD-066", "{wrong}");
        }
        let mut seed = 0x0CAD_1DF0_u64;
        for _ in 0..3000 {
            let mut bytes = good.clone().into_bytes();
            for _ in 0..4 {
                if bytes.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let at = (seed >> 33) as usize % bytes.len();
                match seed % 3 {
                    0 => bytes[at] = b"0123456789.- \n\"#e"[(seed >> 20) as usize % 17],
                    1 => {
                        bytes.remove(at);
                    }
                    _ => bytes.truncate(at + 1),
                }
            }
            let damaged = String::from_utf8_lossy(&bytes);
            let _ = read(&damaged, Some(LIBRARY), Holes::All, 5_000, &limits());
            let _ = read(&good, Some(&damaged), Holes::All, 5_000, &limits());
        }
    }

    #[test]
    fn the_extra_outlines_and_repeats_of_a_library_are_counted() {
        let part = ".ELECTRICAL\nBOX PN1 MM 2.0\n0 0.0 0.0 0.0\n0 1.0 0.0 0.0\n0 1.0 1.0 0.0\n0 0.0 0.0 0.0\n\
                    1 0.2 0.2 0.0\n1 0.4 0.2 0.0\n1 0.4 0.4 0.0\n1 0.2 0.2 0.0\n.END_ELECTRICAL\n";
        let text = format!(
            ".HEADER\nLIBRARY_FILE 3.0 \"t\" 2000/01/01.00:00:00 1\n.END_HEADER\n{part}{part}"
        );
        let got = library(&text, 1000.0).unwrap();
        assert_eq!(
            (got.shapes.len(), got.loops_left, got.repeats),
            (1, 2, 1)
        );
    }

    #[test]
    fn a_record_that_starts_with_a_decimal_point_is_not_a_section() {
        let holes = ".DRILLED_HOLES\n.5e3 500 500 NPTH BOARD MTG ECAD\n.END_DRILLED_HOLES\n";
        let text = format!("{HEAD}{SQUARE}{holes}");
        assert!(read(&text, None, Holes::Mounting, 5_000, &limits()).is_ok());
    }
}
