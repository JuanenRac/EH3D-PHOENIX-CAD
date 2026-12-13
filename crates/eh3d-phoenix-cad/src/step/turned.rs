// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step/turned.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! A turned body of a full turn as a solid with its exact faces.
//!
//! Each piece of the outline of the profile is one face: a line at a right angle to the axis is a
//! plane (a disc or a ring), a line along the axis a cylinder, any other line a cone, an arc about
//! a centre on the axis a sphere (a cap or a belt) and any other arc a surface of revolution of a
//! circle, with the arc itself as the seam. The circles where two faces meet are circular edges
//! that both faces use, once each way, so the shell is closed. Everything is written in whole
//! nanometres about the axis of the body, so the same body always gives the same text.
//!
//! What is not written exactly is refused (`Err`) and the caller writes the faceted solid
//! instead: a part of a turn, a profile with a hole in it or that is a circle, a whole ball, and
//! an arc that is not about a centre on the axis and ends on it.

use std::collections::BTreeMap;

use super::{face_of, real2, real_f, step_name, Builder, P};
use crate::profile::{Piece, Pt};
use crate::revolve::Axis;
use crate::turned::Turned;

type V3 = (i8, i8, i8);

/// A full turn, in the units of the angle of the body.
const FULL_TURN: i64 = 360_000_000_000;

fn negated(v: V3) -> V3 {
    (-v.0, -v.1, -v.2)
}

fn crossed(a: V3, b: V3) -> V3 {
    (
        a.1 * b.2 - a.2 * b.1,
        a.2 * b.0 - a.0 * b.2,
        a.0 * b.1 - a.1 * b.0,
    )
}

/// A circular edge of the body and its only vertex.
#[derive(Clone, Copy)]
struct Ring {
    edge: usize,
    vertex: usize,
}

struct Frame<'a> {
    b: &'a mut Builder,
    at: [i128; 3],
    /// The direction of the axis and the direction of the distance from it, where the angle of a
    /// turn starts.
    along: V3,
    across: V3,
    /// 1 when the profile in (along the axis, distance) has the same hand as in the sketch, -1
    /// when it is mirrored.
    hand: i64,
    rings: BTreeMap<Pt, Ring>,
}

impl Frame<'_> {
    /// The point at `a` along the axis and `r` from it, in twice the nanometres.
    fn place(&self, a: i64, r: i64) -> P {
        let at = |k: usize, v: i8, w: i8| {
            2 * (self.at[k] + i128::from(a) * i128::from(v) + i128::from(r) * i128::from(w))
        };
        (
            at(0, self.along.0, self.across.0),
            at(1, self.along.1, self.across.1),
            at(2, self.along.2, self.across.2),
        )
    }

    /// The circle of the profile point `(a, r)`, none on the axis. The edge goes once round, from
    /// the point where the angle is zero, in the sense of the turn.
    fn ring(&mut self, a: i64, r: i64) -> Option<Ring> {
        if r == 0 {
            return None;
        }
        if let Some(found) = self.rings.get(&(a, r)) {
            return Some(*found);
        }
        let centre = self.place(a, 0);
        let (along, across) = (self.along, self.across);
        let placement = self.b.axis(centre, along, across);
        let circle = self.b.add(format!(
            "CIRCLE('',#{placement},{})",
            real2(2 * i128::from(r))
        ));
        let corner = self.place(a, r);
        let vertex = self.b.vertex(corner);
        let edge = self
            .b
            .add(format!("EDGE_CURVE('',#{vertex},#{vertex},#{circle},.T.)"));
        let ring = Ring { edge, vertex };
        self.rings.insert((a, r), ring);
        Some(ring)
    }

    /// The bounds of a face on the circles at the two ends of a piece. The start circle is walked
    /// against the turn and the end circle with it when the profile has the hand of the sketch,
    /// and the other way when it is mirrored, so that the face is on the left of its bounds seen
    /// from outside.
    fn bounds(&mut self, start: Pt, end: Pt, widest_first: bool) -> Vec<Vec<(usize, bool)>> {
        let first = self.ring(start.0, start.1).map(|r| (r.edge, self.hand < 0));
        let last = self.ring(end.0, end.1).map(|r| (r.edge, self.hand > 0));
        let mut out: Vec<(i64, Vec<(usize, bool)>)> = Vec::new();
        if let Some(e) = first {
            out.push((start.1, vec![e]));
        }
        if let Some(e) = last {
            out.push((end.1, vec![e]));
        }
        if widest_first {
            out.sort_by_key(|(r, _)| std::cmp::Reverse(*r));
        }
        out.into_iter().map(|(_, l)| l).collect()
    }

    /// Whether the outward normal of the material, `out` in (along the axis, distance), looks
    /// along `direction` in the same plane.
    fn faces(out: (f64, f64), direction: (f64, f64)) -> bool {
        out.0 * direction.0 + out.1 * direction.1 > 0.0
    }
}

/// The solids, one for each region of the profile, of a body turned by a full turn; the entities
/// are added to `b`. On a refusal nothing is left in `b`.
pub(super) fn turned_solids(b: &mut Builder, turned: &Turned) -> Result<Vec<usize>, String> {
    let mark = b.lines.len();
    let made = solids(b, turned);
    if made.is_err() {
        b.lines.truncate(mark);
    }
    made
}

fn solids(b: &mut Builder, turned: &Turned) -> Result<Vec<usize>, String> {
    if turned.spec.angle.get() != FULL_TURN {
        return Err("a part of a turn".into());
    }
    let (along, across): (V3, V3) = match turned.spec.axis {
        Axis::X => ((1, 0, 0), (0, 1, 0)),
        Axis::Y => ((0, 1, 0), (1, 0, 0)),
    };
    let to_turn = |p: Pt| -> (i64, i64) {
        match turned.spec.axis {
            Axis::X => (p.0, p.1),
            Axis::Y => (p.1, p.0),
        }
    };
    let low_side = turned
        .profile
        .regions
        .iter()
        .flat_map(|r| r.outer.polygon().iter())
        .all(|p| to_turn(*p).1 <= 0);
    let side: i64 = if low_side { -1 } else { 1 };
    let mirrored = (turned.spec.axis == Axis::Y) != low_side;
    let hand: i64 = if mirrored { -1 } else { 1 };
    let name = step_name(&turned.spec.name);
    let mut frame = Frame {
        b,
        at: turned.spec.at.map(|v| i128::from(v.get())),
        along,
        across,
        hand,
        rings: BTreeMap::new(),
    };
    let at_of = |p: Pt| -> Pt {
        let (a, r) = to_turn(p);
        (a, side * r)
    };
    let mut out = Vec::new();
    for region in &turned.profile.regions {
        if !region.holes.is_empty() {
            return Err("a profile with a hole in it".into());
        }
        if region.outer.circle_of().is_some() || region.outer.pieces().is_empty() {
            return Err("a profile that is a circle".into());
        }
        let mut faces: Vec<usize> = Vec::new();
        for piece in region.outer.pieces() {
            match *piece {
                Piece::Line { from, to } => {
                    let (s, e) = (at_of(from), at_of(to));
                    if let Some(face) = line_face(&mut frame, s, e)? {
                        faces.push(face);
                    }
                }
                Piece::Arc {
                    center,
                    from,
                    to,
                    ccw,
                } => {
                    let (s, e, c) = (at_of(from), at_of(to), at_of(center));
                    faces.push(arc_face(&mut frame, s, e, c, ccw != mirrored)?);
                }
            }
        }
        if faces.len() < 2 {
            return Err("a profile with fewer than two faces".into());
        }
        let ids: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = frame.b.add(format!("CLOSED_SHELL('',({}))", ids.join(",")));
        out.push(
            frame
                .b
                .add(format!("MANIFOLD_SOLID_BREP('{name}',#{shell})")),
        );
    }
    Ok(out)
}

/// The face of a line of the profile from `s` to `e`, none for a line on the axis.
fn line_face(f: &mut Frame, s: Pt, e: Pt) -> Result<Option<usize>, String> {
    let (da, dr) = (e.0 - s.0, e.1 - s.1);
    if s.1 == 0 && e.1 == 0 {
        return Ok(None);
    }
    if da == 0 && dr == 0 {
        return Err("a side of no length".into());
    }
    let hand = f.hand;
    // the outward normal of the material is to the right of the way the outline is walked
    let out = ((hand * dr) as f64, (-hand * da) as f64);
    if da == 0 {
        let sign = if out.0 > 0.0 { 1 } else { -1 };
        let axis = if sign > 0 { f.along } else { negated(f.along) };
        let centre = f.place(s.0, 0);
        let placement = f.b.axis(centre, axis, f.across);
        let plane = f.b.add(format!("PLANE('',#{placement})"));
        let loops = f.bounds(s, e, true);
        return Ok(Some(face_of(f.b, &loops, plane, true)));
    }
    let away = out.1 > 0.0;
    let loops = f.bounds(s, e, false);
    if dr == 0 {
        let centre = f.place(s.0, 0);
        let placement = f.b.axis(centre, f.along, f.across);
        let wall = f.b.add(format!(
            "CYLINDRICAL_SURFACE('',#{placement},{})",
            real2(2 * i128::from(s.1))
        ));
        return Ok(Some(face_of(f.b, &loops, wall, away)));
    }
    // a cone: its placement is at the narrow end and its axis grows towards the wide one
    let (narrow, wide) = if s.1.abs() < e.1.abs() {
        (s, e)
    } else {
        (e, s)
    };
    let axis = if wide.0 > narrow.0 {
        f.along
    } else {
        negated(f.along)
    };
    let centre = f.place(narrow.0, 0);
    let placement = f.b.axis(centre, axis, f.across);
    let angle = ((wide.1 - narrow.1).abs() as f64).atan2((wide.0 - narrow.0).abs() as f64);
    let cone = f.b.add(format!(
        "CONICAL_SURFACE('',#{placement},{},{})",
        real2(2 * i128::from(narrow.1)),
        real_f(angle)
    ));
    Ok(Some(face_of(f.b, &loops, cone, away)))
}

/// The face of an arc of the profile from `s` to `e` about `c`; `ccw` says whether it is walked
/// counter-clockwise in (along the axis, distance).
fn arc_face(f: &mut Frame, s: Pt, e: Pt, c: Pt, ccw: bool) -> Result<usize, String> {
    let radius = (((s.0 - c.0) as f64).hypot((s.1 - c.1) as f64)).round() as i128;
    if radius == 0 {
        return Err("an arc of no radius".into());
    }
    let radius2 = 2 * radius;
    // the way the outline goes at the start, and the outward normal of the material
    let (rx, ry) = ((s.0 - c.0) as f64, (s.1 - c.1) as f64);
    let way = if ccw { 1.0 } else { -1.0 };
    let tangent = (-ry * way, rx * way);
    let hand = f.hand as f64;
    let out = (hand * tangent.1, -hand * tangent.0);
    if c.1 == 0 {
        if s.1 == 0 && e.1 == 0 {
            return Err("a whole ball".into());
        }
        let centre = f.place(c.0, 0);
        let placement = f.b.axis(centre, f.along, f.across);
        let ball = f.b.add(format!(
            "SPHERICAL_SURFACE('',#{placement},{})",
            real2(radius2)
        ));
        let loops = f.bounds(s, e, false);
        return Ok(face_of(f.b, &loops, ball, Frame::faces(out, (rx, ry))));
    }
    let (Some(from), Some(to)) = (f.ring(s.0, s.1), f.ring(e.0, e.1)) else {
        return Err("an arc about a centre off the axis that ends on it".into());
    };
    // the circle of the arc lies in the plane of the axis and the zero angle of the turn
    let plane_normal = crossed(f.along, f.across);
    let centre = f.place(c.0, c.1);
    let placement = f.b.axis(centre, plane_normal, f.along);
    let circle =
        f.b.add(format!("CIRCLE('',#{placement},{})", real2(radius2)));
    let seam = f.b.add(format!(
        "EDGE_CURVE('',#{},#{},#{circle},{})",
        from.vertex,
        to.vertex,
        if ccw { ".T." } else { ".F." }
    ));
    let zero = f.place(0, 0);
    let origin = f.b.point(zero);
    let direction = f.b.direction(f.along);
    let axis =
        f.b.add(format!("AXIS1_PLACEMENT('',#{origin},#{direction})"));
    let surface =
        f.b.add(format!("SURFACE_OF_REVOLUTION('',#{circle},#{axis})"));
    // the normal of the surface looks to the centre of the circle that is turned
    let sense = Frame::faces(out, (-rx, -ry));
    let loops = [vec![
        (from.edge, f.hand < 0),
        (seam, true),
        (to.edge, f.hand > 0),
        (seam, false),
    ]];
    Ok(face_of(f.b, &loops, surface, sense))
}
