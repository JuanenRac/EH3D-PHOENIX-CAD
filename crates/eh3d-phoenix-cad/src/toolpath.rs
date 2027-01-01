// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/toolpath.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The path of the centre of a round tool along the outlines of a sketch: the compensation of the
//! radius of the cutter in the drawing that goes to fabrication.
//!
//! It is off unless the person gives both the diameter of the tool and its side. The side is told
//! against the drawn area (between an outer outline and its holes): with [`ToolSide::Outside`] the
//! tool runs outside that area, so the part keeps its size (round the outer outline and inside each
//! hole); with [`ToolSide::Inside`] it runs within it, so the window or the pocket that was drawn
//! keeps its size.
//!
//! The offset of the outlines is the one of `eh3d-geometry` (EH3D-CORE-LIBS). What the tool cannot
//! make is found from that geometry: the area the tool really leaves (the path swept by the tool) is
//! compared with the drawn one, and every place that differs by more than the tolerance is reported:
//! a corner left rounded, a narrow place where the tool does not fit, or a whole outline that gets no
//! path. Nothing is left out of the drawing without its warning.

use eh3d_geometry::boolean::{difference, BooleanError, BooleanOptions};
use eh3d_geometry::offset::{offset, OffsetError, OffsetOptions};
use eh3d_geometry::polygon::{bounds, signed_area, Pt as Mm, Region};

use crate::drawing::{Drawing, Entity, Layer, View};
use crate::lang::{fill, Lang, Msg};
use crate::profile::{Outline, Piece, Profile, ProfileLimits, Pt};
use crate::scad::mm_text;
use crate::{CadError, Length};

/// The largest diameter of a tool, in nanometres (1000 mm).
pub const MAX_DIAMETER_NM: i64 = 1_000_000_000;

/// How finely the offset draws its round corners, in millimetres.
const OFFSET_TOLERANCE: f64 = 0.001;

/// The most edges of one offset or boolean.
const MAX_EDGES: usize = 200_000;

/// The side of the drawn area the tool runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSide {
    /// Within the drawn area: what was drawn is an opening that keeps its size.
    Inside,
    /// Outside the drawn area: what was drawn is a part that keeps its size.
    Outside,
}

impl ToolSide {
    /// The side of a word of the command line, `inside` or `outside`.
    pub fn from_name(name: &str) -> Option<ToolSide> {
        match name {
            "inside" => Some(ToolSide::Inside),
            "outside" => Some(ToolSide::Outside),
            _ => None,
        }
    }
}

/// A round tool and the side it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolComp {
    /// The diameter of the tool.
    pub diameter: Length,
    /// The side it runs on.
    pub side: ToolSide,
}

impl ToolComp {
    /// The compensation of a diameter written with its unit (`3 mm`, `1/8 in`). Refused when the
    /// text is not a length or when the diameter is not above zero and at most 1000 mm.
    pub fn parse(diameter: &str, side: ToolSide) -> Result<ToolComp, CadError> {
        let diameter = crate::units::parse_length(diameter)?;
        if diameter.get() <= 0 || diameter.get() > MAX_DIAMETER_NM {
            return Err(CadError::Export(
                "the diameter of the tool must be above zero and at most 1000 mm".into(),
            ));
        }
        Ok(ToolComp { diameter, side })
    }
}

/// What the tool cannot make at one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningKind {
    /// A corner the tool leaves rounded.
    Corner,
    /// A narrow place (or a curve tighter than the tool) where material is left.
    Narrow,
    /// A whole outline the tool does not fit: it has no path.
    Outline,
}

/// One place the tool cannot make as drawn, in millimetres of the sketch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Warning {
    /// What it is.
    pub kind: WarningKind,
    /// The corner, or the middle of the place.
    pub at: (f64, f64),
    /// The width and the height of the place or of the outline.
    pub size: (f64, f64),
}

fn text_of(mm: f64) -> String {
    // hundredths are enough to find the place
    mm_text(((mm * 100.0).round() * 10_000.0) as i64)
}

impl Warning {
    /// The sentence of the warning in a language, for a tool of `diameter`.
    pub fn text(&self, lang: Lang, diameter: Length) -> String {
        let (x, y) = (text_of(self.at.0), text_of(self.at.1));
        let (w, h) = (text_of(self.size.0), text_of(self.size.1));
        let radius = mm_text(diameter.get() / 2);
        match self.kind {
            WarningKind::Corner => fill(Msg::ToolWarnCorner.tr(lang), &[&x, &y, &radius]),
            WarningKind::Narrow => fill(Msg::ToolWarnPlace.tr(lang), &[&x, &y, &w, &h]),
            WarningKind::Outline => fill(Msg::ToolWarnOutline.tr(lang), &[&x, &y, &w, &h]),
        }
    }
}

/// The drawing of the path of the tool and what the tool cannot make.
#[derive(Debug, Clone, PartialEq)]
pub struct Compensated {
    /// The path: the loops that run counter-clockwise on `CONTORNO`, the others on `AGUJEROS`.
    pub drawing: Drawing,
    /// The places the tool cannot make, from the bottom up.
    pub warnings: Vec<Warning>,
}

/// A circle the path may follow: the arcs of the sketch moved by the radius and the round corners.
struct Circle {
    center: Mm,
    radius: f64,
    /// The widest angle one straight piece of it can span.
    step: f64,
}

fn mm(nm: i64) -> f64 {
    nm as f64 / 1_000_000.0
}

fn point(p: Pt) -> Mm {
    (mm(p.0), mm(p.1))
}

fn outlines(profile: &Profile) -> impl Iterator<Item = &Outline> {
    profile
        .regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(r.holes.iter()))
}

// `{ .. }` is needed where the refusal carries figures and useless, for clippy, where it carries none
#[allow(clippy::unneeded_struct_pattern)]
fn geometry_error(error: OffsetError) -> CadError {
    match error {
        OffsetError::Boolean(BooleanError::TooComplex { .. }) => CadError::ExportLimit(
            "the sketch is too complex for the compensation of the tool".into(),
        ),
        other => CadError::Export(format!(
            "the path of the tool could not be worked out: {other}"
        )),
    }
}

fn grow(region: &Region, distance: f64) -> Result<Region, CadError> {
    let options = OffsetOptions {
        tolerance: OFFSET_TOLERANCE,
        boolean: BooleanOptions {
            max_edges: MAX_EDGES,
            ..BooleanOptions::default()
        },
    };
    offset(region, distance, &options).map_err(geometry_error)
}

// some versions of the geometry library have more options than these two: the others keep their defaults
#[allow(clippy::needless_update)]
fn without(a: &Region, b: &Region) -> Result<Region, CadError> {
    // two edges that nearly meet can fail on one grid and join on another
    let mut last = BooleanError::Unjoinable;
    for grid in [1e-6, 1.37e-6, 0.73e-6, 1e-5] {
        let options = BooleanOptions {
            grid,
            max_edges: MAX_EDGES,
            ..BooleanOptions::default()
        };
        match difference(a, b, &options) {
            Ok(region) => return Ok(region),
            Err(BooleanError::Unjoinable) => last = BooleanError::Unjoinable,
            Err(other) => return Err(geometry_error(OffsetError::Boolean(other))),
        }
    }
    Err(geometry_error(OffsetError::Boolean(last)))
}

/// The corners of the sketch the tool cannot reach, with the length of each side that it leaves.
fn sharp_corners(profile: &Profile, side: ToolSide, radius: f64) -> Vec<(Mm, f64)> {
    fn direction(piece: &Piece, at_end: bool) -> Mm {
        match *piece {
            Piece::Line { from, to } => (mm(to.0 - from.0), mm(to.1 - from.1)),
            Piece::Arc {
                center,
                from,
                to,
                ccw,
            } => {
                let p = if at_end { to } else { from };
                let (x, y) = (mm(p.0 - center.0), mm(p.1 - center.1));
                if ccw {
                    (-y, x)
                } else {
                    (y, -x)
                }
            }
        }
    }
    let mut out = Vec::new();
    for outline in outlines(profile) {
        let pieces = outline.pieces();
        for (i, next) in pieces.iter().enumerate() {
            let before = &pieces[(i + pieces.len() - 1) % pieces.len()];
            let (a, b) = (direction(before, true), direction(next, false));
            let turn = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1);
            // the material is on the left: a turn to the left is a corner that sticks out of it,
            // one to the right a corner that points into it
            let hidden = match side {
                ToolSide::Inside => turn > 0.02,
                ToolSide::Outside => turn < -0.02,
            };
            if hidden {
                let half = (turn.abs() / 2.0).min(std::f64::consts::FRAC_PI_2 - 0.001);
                out.push((point(next.start()), radius * half.tan()));
            }
        }
    }
    out
}

/// What each piece of the area left wrong is.
fn classify(
    profile: &Profile,
    residual: &Region,
    corners: &[(Mm, f64)],
    tolerance: f64,
) -> Vec<Warning> {
    let loops: Vec<([f64; 4], f64)> = outlines(profile)
        .filter_map(|o| {
            let ring: Vec<Mm> = o.polygon().iter().map(|p| point(*p)).collect();
            bounds(&ring).map(|b| (b, signed_area(&ring).abs()))
        })
        .collect();
    let slack = 3.0 * tolerance;
    let mut out = Vec::new();
    for ring in &residual.rings {
        // a hole of a left-over piece is part of that piece
        let area = signed_area(ring);
        if area <= 0.0 {
            continue;
        }
        let Some(b) = bounds(ring) else { continue };
        let whole = loops
            .iter()
            .find(|(l, a)| (0..4).all(|k| (l[k] - b[k]).abs() <= slack) && area >= 0.8 * a);
        if let Some((l, _)) = whole {
            out.push(Warning {
                kind: WarningKind::Outline,
                at: ((l[0] + l[2]) / 2.0, (l[1] + l[3]) / 2.0),
                size: (l[2] - l[0], l[3] - l[1]),
            });
            continue;
        }
        let corner = corners.iter().find(|(c, length)| {
            ring.iter()
                .all(|p| (p.0 - c.0).hypot(p.1 - c.1) <= length + slack)
        });
        let size = (b[2] - b[0], b[3] - b[1]);
        out.push(match corner {
            Some((c, _)) => Warning {
                kind: WarningKind::Corner,
                at: *c,
                size,
            },
            None => Warning {
                kind: WarningKind::Narrow,
                at: ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0),
                size,
            },
        });
    }
    out.sort_by(|a, b| a.at.1.total_cmp(&b.at.1).then(a.at.0.total_cmp(&b.at.0)));
    out
}

/// The angle one straight piece spans on a circle of `radius` drawn within `chord`.
fn step_of(radius: f64, chord: f64) -> f64 {
    if radius <= chord {
        std::f64::consts::FRAC_PI_2
    } else {
        2.0 * (1.0 - chord / radius).acos()
    }
}

fn circles(profile: &Profile, radius: f64, chord: f64) -> Vec<Circle> {
    let mut out: Vec<Circle> = Vec::new();
    let mut add = |center: Mm, r: f64, step: f64| {
        if r > 0.0 {
            out.push(Circle {
                center,
                radius: r,
                step: step * 1.3,
            });
        }
    };
    for outline in outlines(profile) {
        if let Some((c, r)) = outline.circle_of() {
            let (c, r) = (point(c), mm(r));
            add(c, r + radius, step_of(r, chord));
            add(c, (r - radius).abs(), step_of(r, chord));
        }
        for piece in outline.pieces() {
            add(
                point(piece.start()),
                radius,
                step_of(radius, OFFSET_TOLERANCE),
            );
            if let Piece::Arc { center, from, .. } = *piece {
                let c = point(center);
                let p = point(from);
                let r = (p.0 - c.0).hypot(p.1 - c.1);
                add(c, r + radius, step_of(r, chord));
                add(c, (r - radius).abs(), step_of(r, chord));
            }
        }
    }
    out
}

fn angle(center: Mm, p: Mm) -> f64 {
    (p.1 - center.1).atan2(p.0 - center.0)
}

/// Which circle the straight piece from `p` to `q` follows, and whether it goes counter-clockwise.
fn follows(all: &[Circle], p: Mm, q: Mm, eps: f64) -> Option<(usize, bool)> {
    all.iter().enumerate().find_map(|(i, c)| {
        let on = |v: Mm| ((v.0 - c.center.0).hypot(v.1 - c.center.1) - c.radius).abs() <= eps;
        if !on(p) || !on(q) {
            return None;
        }
        let mut span = angle(c.center, q) - angle(c.center, p);
        if span > std::f64::consts::PI {
            span -= std::f64::consts::TAU;
        } else if span < -std::f64::consts::PI {
            span += std::f64::consts::TAU;
        }
        (span.abs() <= c.step).then_some((i, span > 0.0))
    })
}

/// One loop of the path as lines, arcs and circles.
fn ring_entities(all: &[Circle], ring: &[Mm], eps: f64, out: &mut Vec<(Layer, Entity)>) {
    let layer = if signed_area(ring) > 0.0 {
        Layer::Outline
    } else {
        Layer::Holes
    };
    let n = ring.len();
    let edges: Vec<Option<(usize, bool)>> = (0..n)
        .map(|i| follows(all, ring[i], ring[(i + 1) % n], eps))
        .collect();
    // start where one run ends and the next begins
    let Some(first) = (0..n).find(|&i| edges[i] != edges[(i + n - 1) % n] || edges[i].is_none())
    else {
        if let Some((k, _)) = edges.first().copied().flatten() {
            out.push((layer, Entity::Circle(all[k].center, all[k].radius)));
        }
        return;
    };
    let mut done = 0;
    while done < n {
        let i = (first + done) % n;
        let Some((k, ccw)) = edges[i] else {
            out.push((layer, Entity::Line(ring[i], ring[(i + 1) % n])));
            done += 1;
            continue;
        };
        let mut len = 1;
        while done + len < n && edges[(i + len) % n] == Some((k, ccw)) {
            len += 1;
        }
        let c = &all[k];
        let (p, q) = (ring[i], ring[(i + len) % n]);
        // DXF arcs run counter-clockwise: a clockwise run is the same arc walked backwards
        let (a, b) = if ccw { (p, q) } else { (q, p) };
        let mut start = angle(c.center, a).to_degrees();
        let mut end = angle(c.center, b).to_degrees();
        if end <= start {
            end += 360.0;
        }
        if start < 0.0 {
            start += 360.0;
            end += 360.0;
        }
        out.push((layer, Entity::Arc(c.center, c.radius, start, end)));
        done += len;
    }
}

/// The path of the tool along a profile. `tolerance` is how far, in millimetres, what the tool
/// leaves may be from the drawn outline without a warning. Refused when the tool fits nowhere (there
/// is no path to write) and when the sketch is too complex for the offset.
pub fn compensate(
    profile: &Profile,
    tool: ToolComp,
    limits: &ProfileLimits,
    tolerance: f64,
) -> Result<Compensated, CadError> {
    let radius = mm(tool.diameter.get()) / 2.0;
    let chord = mm(limits.chord_nm);
    let tolerance = tolerance + chord;
    let region = Region {
        rings: outlines(profile)
            .map(|o| o.polygon().iter().map(|p| point(*p)).collect())
            .collect(),
    };
    let signed = match tool.side {
        ToolSide::Outside => radius,
        ToolSide::Inside => -radius,
    };
    let path = grow(&region, signed)?;
    if path.rings.is_empty() {
        return Err(CadError::Export(
            "the tool does not fit anywhere in this sketch: there is no path to write".into(),
        ));
    }
    let reach = grow(&path, -signed)?;
    let residual = match tool.side {
        ToolSide::Outside => without(&reach, &grow(&region, tolerance)?)?,
        ToolSide::Inside => without(&region, &grow(&reach, tolerance)?)?,
    };
    let corners = sharp_corners(profile, tool.side, radius);
    let warnings = classify(profile, &residual, &corners, tolerance);

    let all = circles(profile, radius, chord);
    let mut entities = Vec::new();
    for ring in &path.rings {
        if ring.len() >= 3 {
            ring_entities(&all, ring, chord + OFFSET_TOLERANCE, &mut entities);
        }
    }
    let points: Vec<Mm> = path.rings.iter().flatten().copied().collect();
    let extent = bounds(&points).map_or((0.0, 0.0), |b| (b[2] - b[0], b[3] - b[1]));
    Ok(Compensated {
        drawing: Drawing {
            view: View::Top,
            entities,
            notes: Vec::new(),
            extent,
            dxf_dimensions: false,
        },
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enclosure::Face;
    use crate::sketch::{Sketch, SketchPlane};

    fn mmv(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn polygon(s: &mut Sketch, corners: &[(i64, i64)]) {
        let ids: Vec<_> = corners
            .iter()
            .map(|(x, y)| s.add_point(mmv(*x), mmv(*y)).unwrap())
            .collect();
        for i in 0..ids.len() {
            s.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
        }
    }

    fn circle(s: &mut Sketch, x: i64, y: i64, r: i64) {
        let c = s.add_point(mmv(x), mmv(y)).unwrap();
        s.add_circle(c, mmv(r)).unwrap();
    }

    fn sketch(corners: &[(i64, i64)], holes: &[(i64, i64, i64)]) -> Profile {
        let mut s = Sketch::new("plate", SketchPlane::on_face(Face::Top)).unwrap();
        polygon(&mut s, corners);
        for (x, y, r) in holes {
            circle(&mut s, *x, *y, *r);
        }
        Profile::from_sketch(&s, &ProfileLimits::shipped()).unwrap()
    }

    const PLATE: [(i64, i64); 4] = [(0, 0), (40, 0), (40, 25), (0, 25)];
    const ELL: [(i64, i64); 6] = [(0, 0), (30, 0), (30, 10), (10, 10), (10, 30), (0, 30)];

    fn run(profile: &Profile, diameter: &str, side: ToolSide) -> Result<Compensated, CadError> {
        let tool = ToolComp::parse(diameter, side).unwrap();
        compensate(profile, tool, &ProfileLimits::shipped(), 0.02)
    }

    fn kinds(c: &Compensated) -> Vec<WarningKind> {
        c.warnings.iter().map(|w| w.kind).collect()
    }

    fn circle_radii(c: &Compensated, layer: Layer) -> Vec<f64> {
        c.drawing
            .entities
            .iter()
            .filter_map(|(l, e)| match e {
                Entity::Circle(_, r) if *l == layer => Some(*r),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn outside_a_plate_the_path_grows_and_its_hole_shrinks_with_no_warning() {
        let c = run(&sketch(&PLATE, &[(20, 12, 5)]), "3 mm", ToolSide::Outside).unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert!(
            (c.drawing.extent.0 - 43.0).abs() < 0.01,
            "{:?}",
            c.drawing.extent
        );
        assert!(
            (c.drawing.extent.1 - 28.0).abs() < 0.01,
            "{:?}",
            c.drawing.extent
        );
        // the hole stays a circle, smaller by the radius of the tool
        assert_eq!(circle_radii(&c, Layer::Holes), vec![3.5]);
        // the four sides and the four round corners of the outline
        let arcs = c
            .drawing
            .entities
            .iter()
            .filter(|(l, e)| *l == Layer::Outline && matches!(e, Entity::Arc(..)))
            .count();
        assert_eq!(arcs, 4, "{:?}", c.drawing.entities);
        assert_eq!(c.drawing.count(Layer::Outline), 8);
    }

    #[test]
    fn inside_a_window_its_four_sharp_corners_are_warned() {
        let c = run(&sketch(&PLATE, &[]), "3 mm", ToolSide::Inside).unwrap();
        assert!(
            (c.drawing.extent.0 - 37.0).abs() < 0.01,
            "{:?}",
            c.drawing.extent
        );
        assert!(
            (c.drawing.extent.1 - 22.0).abs() < 0.01,
            "{:?}",
            c.drawing.extent
        );
        assert_eq!(c.drawing.count(Layer::Outline), 4);
        assert_eq!(kinds(&c), vec![WarningKind::Corner; 4]);
        assert_eq!(c.warnings[0].at, (0.0, 0.0));
        assert_eq!(c.warnings[3].at, (40.0, 25.0));
    }

    #[test]
    fn outside_only_the_corner_that_points_into_the_part_is_warned() {
        let c = run(&sketch(&ELL, &[]), "4 mm", ToolSide::Outside).unwrap();
        assert_eq!(kinds(&c), vec![WarningKind::Corner]);
        assert_eq!(c.warnings[0].at, (10.0, 10.0));
    }

    #[test]
    fn a_hole_smaller_than_the_tool_is_warned_and_has_no_path() {
        let c = run(&sketch(&PLATE, &[(20, 12, 1)]), "3 mm", ToolSide::Outside).unwrap();
        assert_eq!(kinds(&c), vec![WarningKind::Outline]);
        assert_eq!(c.warnings[0].at, (20.0, 12.0));
        assert_eq!(c.drawing.count(Layer::Holes), 0);
    }

    #[test]
    fn a_slot_narrower_than_the_tool_is_warned_and_not_cut_in_silence() {
        let slotted = [
            (0, 0),
            (40, 0),
            (40, 25),
            (22, 25),
            (22, 10),
            (20, 10),
            (20, 25),
            (0, 25),
        ];
        let c = run(&sketch(&slotted, &[]), "3 mm", ToolSide::Outside).unwrap();
        assert!(kinds(&c).contains(&WarningKind::Narrow), "{:?}", c.warnings);
        let narrow = c.warnings.iter().find(|w| w.kind == WarningKind::Narrow);
        let at = narrow.unwrap().at;
        assert!(
            (at.0 - 21.0).abs() < 0.1 && at.1 > 10.0 && at.1 < 25.0,
            "{at:?}"
        );
    }

    #[test]
    fn a_neck_narrower_than_the_tool_splits_the_path_inside_and_is_warned() {
        let neck = [
            (0, 0),
            (20, 0),
            (20, 9),
            (30, 9),
            (30, 0),
            (50, 0),
            (50, 20),
            (30, 20),
            (30, 11),
            (20, 11),
            (20, 20),
            (0, 20),
        ];
        let c = run(&sketch(&neck, &[]), "3 mm", ToolSide::Inside).unwrap();
        let loops = c
            .drawing
            .entities
            .iter()
            .filter(|(l, _)| *l == Layer::Outline);
        assert!(loops.count() >= 8);
        assert!(
            c.warnings
                .iter()
                .any(|w| w.kind == WarningKind::Narrow && (w.at.0 - 25.0).abs() < 1.0),
            "{:?}",
            c.warnings
        );
    }

    #[test]
    fn a_tool_that_fits_nowhere_writes_nothing() {
        let e = run(&sketch(&PLATE, &[]), "30 mm", ToolSide::Inside).unwrap_err();
        assert!(e.to_string().contains("does not fit"), "{e}");
    }

    #[test]
    fn a_round_part_stays_a_circle_on_either_side() {
        let mut s = Sketch::new("disc", SketchPlane::on_face(Face::Top)).unwrap();
        circle(&mut s, 0, 0, 10);
        let p = Profile::from_sketch(&s, &ProfileLimits::shipped()).unwrap();
        let out = run(&p, "2 mm", ToolSide::Outside).unwrap();
        assert_eq!(circle_radii(&out, Layer::Outline), vec![11.0]);
        let within = run(&p, "2 mm", ToolSide::Inside).unwrap();
        assert_eq!(circle_radii(&within, Layer::Outline), vec![9.0]);
        assert!(out.warnings.is_empty() && within.warnings.is_empty());
    }

    #[test]
    fn the_diameter_must_be_a_length_above_zero_and_the_warnings_speak_every_language() {
        assert!(ToolComp::parse("0 mm", ToolSide::Inside).is_err());
        assert!(ToolComp::parse("-1 mm", ToolSide::Inside).is_err());
        assert!(ToolComp::parse("1001 mm", ToolSide::Inside).is_err());
        assert!(ToolComp::parse("3", ToolSide::Inside).is_err());
        assert_eq!(ToolSide::from_name("left"), None);
        let c = run(&sketch(&PLATE, &[]), "3 mm", ToolSide::Inside).unwrap();
        for lang in Lang::ALL {
            let text = c.warnings[0].text(lang, mmv(3));
            assert!(text.contains("1.5") && !text.contains('{'), "{text}");
        }
    }
}
