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
//! a centre on the axis a sphere (a cap, a belt or the whole ball, whose only bound is its seam)
//! and any other arc a surface of revolution of a circle, with the arc itself as the seam. An
//! outline that is one circle beside the axis is a torus, bounded by its two seam circles. The
//! circles where two faces meet are circular edges that both faces use, once each way, so the
//! shell is closed. Everything is written in whole nanometres about the axis of the body, so the
//! same body always gives the same text.
//!
//! A body turned by less than a full turn is written too ([`Part`]): the same faces, each one
//! bounded by two seam edges (the piece of the profile where the turn starts and where it ends)
//! and two circular arcs, and a plane at each end of the turn that holds the profile with its holes.
//!
//! A full turn of a profile with a hole in it has that hole as a void of the solid.
//!
//! What is not written exactly is refused (`Err`) and the caller writes the faceted solid
//! instead: a circle that touches the axis, and an arc that is not about a centre on the axis and
//! ends on it.

use std::collections::BTreeMap;

use super::{face_of, real2, real_f, step_name, Builder, P};
use crate::profile::{Outline, Piece, Pt};
use crate::revolve::Axis;
use crate::sweep::reversed;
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
    let full = turned.spec.angle.get() == FULL_TURN;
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
        if !full {
            let angle = turned.spec.angle.get() as f64 / 1.0e9 * std::f64::consts::PI / 180.0;
            let mut part = Part::new(frame.b, frame.at, along, across, angle);
            out.push(part.region(&region.outer, &region.holes, &name, mirrored, &at_of)?);
            continue;
        }
        let shell = match region.outer.circle_of() {
            Some((centre, radius)) => torus_shell(&mut frame, at_of(centre), radius)?,
            None => full_shell(&mut frame, region.outer.pieces(), &at_of, mirrored)?,
        };
        // a hole goes all round the axis, so it is a space inside the solid: its shell is built
        // looking out of the space (the outline walked the other way) and turned round
        let mut voids = Vec::new();
        for hole in &region.holes {
            let inner = match hole.circle_of() {
                Some((centre, radius)) => torus_shell(&mut frame, at_of(centre), radius)?,
                None => {
                    let back: Vec<Piece> = hole.pieces().iter().rev().map(reversed).collect();
                    full_shell(&mut frame, &back, &at_of, mirrored)?
                }
            };
            voids.push(
                frame
                    .b
                    .add(format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.F.)")),
            );
        }
        out.push(if voids.is_empty() {
            frame
                .b
                .add(format!("MANIFOLD_SOLID_BREP('{name}',#{shell})"))
        } else {
            let ids: Vec<String> = voids.iter().map(|v| format!("#{v}")).collect();
            frame.b.add(format!(
                "BREP_WITH_VOIDS('{name}',#{shell},({}))",
                ids.join(",")
            ))
        });
    }
    Ok(out)
}

/// The closed shell of the faces that the pieces of an outline sweep in a full turn.
fn full_shell(
    frame: &mut Frame,
    pieces: &[Piece],
    at_of: &dyn Fn(Pt) -> Pt,
    mirrored: bool,
) -> Result<usize, String> {
    let mut faces: Vec<usize> = Vec::new();
    let mut ball = false;
    for piece in pieces {
        match *piece {
            Piece::Line { from, to } => {
                let (s, e) = (at_of(from), at_of(to));
                if let Some(face) = line_face(frame, s, e)? {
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
                ball |= c.1 == 0 && s.1 == 0 && e.1 == 0;
                faces.push(arc_face(frame, s, e, c, ccw != mirrored)?);
            }
        }
    }
    // a whole ball is one face; any other solid has two at least
    if faces.len() < 2 && !(ball && faces.len() == 1) {
        return Err("a profile with fewer than two faces".into());
    }
    let ids: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
    Ok(frame.b.add(format!("CLOSED_SHELL('',({}))", ids.join(","))))
}

/// The distance from the axis of the circle of the tube of a torus, checked: the circle of the
/// profile must stay clear of the axis by more than the ten microns that a reader tells apart.
fn tube_is_clear(centre: Pt, radius: i64) -> Result<(), String> {
    if radius <= 10_000 || centre.1 - radius <= 10_000 {
        return Err("a circle that touches the axis".into());
    }
    Ok(())
}

/// The closed shell of one whole torus, swept in a full turn by a circle of the profile with its
/// centre at `c` (along the axis, distance): one face whose bound is its two seam circles, the one
/// round the axis and the one round the tube, each walked there and back.
fn torus_shell(f: &mut Frame, c: Pt, radius: i64) -> Result<usize, String> {
    tube_is_clear(c, radius)?;
    let (along, across) = (f.along, f.across);
    let outermost = f.place(c.0, c.1 + radius);
    let vertex = f.b.vertex(outermost);
    let centre = f.place(c.0, 0);
    let place = f.b.axis(centre, along, across);
    let around = f.b.add(format!(
        "CIRCLE('',#{place},{})",
        real2(2 * i128::from(c.1 + radius))
    ));
    let middle = f.place(c.0, c.1);
    let tube_place = f.b.axis(middle, crossed(across, along), across);
    let tube = f.b.add(format!(
        "CIRCLE('',#{tube_place},{})",
        real2(2 * i128::from(radius))
    ));
    let mut seam = |circle: usize| {
        f.b.add(format!("EDGE_CURVE('',#{vertex},#{vertex},#{circle},.T.)"))
    };
    let (around, tube) = (seam(around), seam(tube));
    let surface_place = f.b.axis(centre, along, across);
    let surface = f.b.add(format!(
        "TOROIDAL_SURFACE('',#{surface_place},{},{})",
        real2(2 * i128::from(c.1)),
        real2(2 * i128::from(radius))
    ));
    let loops = [vec![
        (around, true),
        (tube, true),
        (around, false),
        (tube, false),
    ]];
    let face = face_of(f.b, &loops, surface, true);
    Ok(f.b.add(format!("CLOSED_SHELL('',(#{face}))")))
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
        let centre = f.place(c.0, 0);
        let placement = f.b.axis(centre, f.along, f.across);
        let ball = f.b.add(format!(
            "SPHERICAL_SURFACE('',#{placement},{})",
            real2(radius2)
        ));
        let loops = if s.1 == 0 && e.1 == 0 {
            // a whole ball: its only bound is the half circle from pole to pole, there and back
            let (start, end) = (f.place(s.0, 0), f.place(e.0, 0));
            let (from, to) = (f.b.vertex(start), f.b.vertex(end));
            let plane_normal = crossed(f.along, f.across);
            let meridian = f.b.axis(centre, plane_normal, f.along);
            let circle =
                f.b.add(format!("CIRCLE('',#{meridian},{})", real2(radius2)));
            let seam = f.b.add(format!(
                "EDGE_CURVE('',#{from},#{to},#{circle},{})",
                if ccw { ".T." } else { ".F." }
            ));
            vec![vec![(seam, true), (seam, false)]]
        } else {
            f.bounds(s, e, false)
        };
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

/// One piece of an outline in the plane of (along the axis, distance): where it starts and ends
/// with the material on its left, and the centre and sense when it is an arc.
struct Item {
    s: Pt,
    e: Pt,
    arc: Option<(Pt, bool)>,
}

/// The pieces of an outline walked with the material on the left in the plane of (along the axis,
/// distance), whatever the hand of the sketch.
fn items(outline: &Outline, at_of: &dyn Fn(Pt) -> Pt, mirrored: bool) -> Vec<Item> {
    let mut list: Vec<Item> = outline
        .pieces()
        .iter()
        .map(|piece| match *piece {
            Piece::Line { from, to } => Item {
                s: at_of(from),
                e: at_of(to),
                arc: None,
            },
            Piece::Arc {
                center,
                from,
                to,
                ccw,
            } => Item {
                s: at_of(from),
                e: at_of(to),
                arc: Some((at_of(center), ccw != mirrored)),
            },
        })
        .collect();
    if mirrored {
        list.reverse();
        for item in &mut list {
            std::mem::swap(&mut item.s, &mut item.e);
            if let Some((_, ccw)) = &mut item.arc {
                *ccw = !*ccw;
            }
        }
    }
    list
}

/// A body turned by less than a full turn: the cosine and the sine of the angle, and the edges and
/// vertices made so far for one region (so each is used by the two faces that meet at it).
struct Part<'a> {
    b: &'a mut Builder,
    at: [i128; 3],
    along: V3,
    across: V3,
    third: V3,
    cos: f64,
    sin: f64,
    /// The vertices, by profile point and whether it is at the end of the turn.
    vertices: BTreeMap<(Pt, bool), usize>,
    /// The circular edge of each profile point off the axis, from the start of the turn to its end.
    rings: BTreeMap<Pt, usize>,
    /// The edges that lie on the axis, which the start and the end of the turn share.
    axis_edges: BTreeMap<(Pt, Pt), usize>,
}

impl<'a> Part<'a> {
    fn new(b: &'a mut Builder, at: [i128; 3], along: V3, across: V3, angle: f64) -> Part<'a> {
        let snap = |v: f64| {
            let v = if v.abs() < 1.0e-12 { 0.0 } else { v };
            if (v - 1.0).abs() < 1.0e-12 {
                1.0
            } else if (v + 1.0).abs() < 1.0e-12 {
                -1.0
            } else {
                v
            }
        };
        Part {
            b,
            at,
            along,
            across,
            third: crossed(along, across),
            cos: snap(angle.cos()),
            sin: snap(angle.sin()),
            vertices: BTreeMap::new(),
            rings: BTreeMap::new(),
            axis_edges: BTreeMap::new(),
        }
    }

    /// The point at `p.0` along the axis and `p.1` from it, where the turn starts or ends, in twice
    /// the nanometres.
    fn place(&self, p: Pt, end: bool) -> P {
        let (c, s) = if end {
            (self.cos, self.sin)
        } else {
            (1.0, 0.0)
        };
        let k = |i: usize, v: i8, across: i8, third: i8| -> i128 {
            let radial = 2.0 * p.1 as f64 * (c * f64::from(across) + s * f64::from(third));
            2 * (self.at[i] + i128::from(p.0) * i128::from(v)) + radial.round() as i128
        };
        (
            k(0, self.along.0, self.across.0, self.third.0),
            k(1, self.along.1, self.across.1, self.third.1),
            k(2, self.along.2, self.across.2, self.third.2),
        )
    }

    /// The direction of the third axis turned to the end of the turn.
    fn third_at(&self, end: bool) -> (f64, f64, f64) {
        let (c, s) = if end {
            (self.cos, self.sin)
        } else {
            (1.0, 0.0)
        };
        let f = |across: i8, third: i8| c * f64::from(third) - s * f64::from(across);
        (
            f(self.across.0, self.third.0),
            f(self.across.1, self.third.1),
            f(self.across.2, self.third.2),
        )
    }

    fn vertex(&mut self, p: Pt, end: bool) -> usize {
        let key = (p, end && p.1 != 0);
        if let Some(found) = self.vertices.get(&key) {
            return *found;
        }
        let at = self.place(p, key.1);
        let id = self.b.vertex(at);
        self.vertices.insert(key, id);
        id
    }

    /// The circular edge of a point of the profile off the axis, none for one on it.
    fn ring(&mut self, p: Pt) -> Option<usize> {
        if p.1 == 0 {
            return None;
        }
        if let Some(found) = self.rings.get(&p) {
            return Some(*found);
        }
        let centre = self.place((p.0, 0), false);
        let placement = self.b.axis(centre, self.along, self.across);
        let circle = self.b.add(format!(
            "CIRCLE('',#{placement},{})",
            real2(2 * i128::from(p.1))
        ));
        let (from, to) = (self.vertex(p, false), self.vertex(p, true));
        let edge = self
            .b
            .add(format!("EDGE_CURVE('',#{from},#{to},#{circle},.T.)"));
        self.rings.insert(p, edge);
        Some(edge)
    }

    /// The edge of a piece where the turn starts or ends, and the circle of an arc.
    fn seam(&mut self, item: &Item, end: bool) -> Result<(usize, Option<usize>), String> {
        if item.s == item.e {
            return Err("a side of no length".into());
        }
        let on_axis = item.arc.is_none() && item.s.1 == 0 && item.e.1 == 0;
        if on_axis {
            if let Some(found) = self.axis_edges.get(&(item.s, item.e)) {
                return Ok((*found, None));
            }
        }
        let (va, vb) = (self.vertex(item.s, end), self.vertex(item.e, end));
        let made = match item.arc {
            None => {
                let from = self.place(item.s, end);
                let to = self.place(item.e, end);
                (self.b.line_edge(va, vb, from, to), None)
            }
            Some((c, ccw)) => {
                let radius =
                    (((item.s.0 - c.0) as f64).hypot((item.s.1 - c.1) as f64)).round() as i128;
                if radius == 0 {
                    return Err("an arc of no radius".into());
                }
                let centre = self.place(c, end);
                let (n, along) = (
                    self.third_at(end),
                    (
                        f64::from(self.along.0),
                        f64::from(self.along.1),
                        f64::from(self.along.2),
                    ),
                );
                let placement = self.b.axis_f(centre, n, along);
                let circle = self
                    .b
                    .add(format!("CIRCLE('',#{placement},{})", real2(2 * radius)));
                let edge = self.b.add(format!(
                    "EDGE_CURVE('',#{va},#{vb},#{circle},{})",
                    if ccw { ".T." } else { ".F." }
                ));
                (edge, Some(circle))
            }
        };
        if on_axis {
            self.axis_edges.insert((item.s, item.e), made.0);
        }
        Ok(made)
    }

    /// The face of a piece, with its normal looking away from the material, none for a line on
    /// the axis.
    fn side(
        &mut self,
        item: &Item,
        seams: ((usize, Option<usize>), (usize, Option<usize>)),
    ) -> Result<Option<usize>, String> {
        let (s, e) = (item.s, item.e);
        if item.arc.is_none() && s.1 == 0 && e.1 == 0 {
            return Ok(None);
        }
        let (rs, re) = (self.ring(s), self.ring(e));
        let mut walk: Vec<(usize, bool)> = vec![(seams.0 .0, true)];
        if let Some(r) = re {
            walk.push((r, true));
        }
        walk.push((seams.1 .0, false));
        if let Some(r) = rs {
            walk.push((r, false));
        }
        let loops = [walk];
        let (da, dr) = ((e.0 - s.0) as f64, (e.1 - s.1) as f64);
        // the outward normal of the material is to the right of the way the outline is walked
        let out = (dr, -da);
        let (surface, sense) = match item.arc {
            None if e.0 == s.0 => {
                let up = if out.0 > 0.0 {
                    self.along
                } else {
                    negated(self.along)
                };
                let at = self.place((s.0, 0), false);
                let placement = self.b.axis(at, up, self.across);
                (self.b.add(format!("PLANE('',#{placement})")), true)
            }
            None if e.1 == s.1 => {
                let at = self.place((s.0, 0), false);
                let placement = self.b.axis(at, self.along, self.across);
                let wall = self.b.add(format!(
                    "CYLINDRICAL_SURFACE('',#{placement},{})",
                    real2(2 * i128::from(s.1))
                ));
                (wall, out.1 > 0.0)
            }
            None => {
                let (narrow, wide) = if s.1.abs() < e.1.abs() {
                    (s, e)
                } else {
                    (e, s)
                };
                let axis = if wide.0 > narrow.0 {
                    self.along
                } else {
                    negated(self.along)
                };
                let at = self.place((narrow.0, 0), false);
                let placement = self.b.axis(at, axis, self.across);
                let angle =
                    ((wide.1 - narrow.1).abs() as f64).atan2((wide.0 - narrow.0).abs() as f64);
                let cone = self.b.add(format!(
                    "CONICAL_SURFACE('',#{placement},{},{})",
                    real2(2 * i128::from(narrow.1)),
                    real_f(angle)
                ));
                (cone, out.1 > 0.0)
            }
            Some((c, ccw)) => {
                let (rx, ry) = ((s.0 - c.0) as f64, (s.1 - c.1) as f64);
                let radius = (rx.hypot(ry)).round() as i128;
                let way = if ccw { 1.0 } else { -1.0 };
                let tangent = (-ry * way, rx * way);
                let out = (tangent.1, -tangent.0);
                if c.1 == 0 {
                    let at = self.place((c.0, 0), false);
                    let placement = self.b.axis(at, self.along, self.across);
                    let ball = self.b.add(format!(
                        "SPHERICAL_SURFACE('',#{placement},{})",
                        real2(2 * radius)
                    ));
                    (ball, Frame::faces(out, (rx, ry)))
                } else {
                    if rs.is_none() || re.is_none() {
                        return Err("an arc about a centre off the axis that ends on it".into());
                    }
                    let Some(circle) = seams.0 .1 else {
                        return Err("an arc with no circle".into());
                    };
                    let origin = self.b.point(self.place((0, 0), false));
                    let direction = self.b.direction(self.along);
                    let axis = self
                        .b
                        .add(format!("AXIS1_PLACEMENT('',#{origin},#{direction})"));
                    let surface = self
                        .b
                        .add(format!("SURFACE_OF_REVOLUTION('',#{circle},#{axis})"));
                    (surface, Frame::faces(out, (-rx, -ry)))
                }
            }
        };
        Ok(Some(face_of(self.b, &loops, surface, sense)))
    }

    /// The part of a torus that a circle of the profile sweeps: the face, and the circle of the
    /// profile where the turn starts and where it ends, walked with the material on the left as
    /// the other edges of an outline are. The face is bounded by those two circles and by the
    /// seam, the arc round the axis from the outermost point of one to that of the other.
    fn torus_part(
        &mut self,
        c: Pt,
        radius: i64,
        hole: bool,
    ) -> Result<(usize, usize, usize), String> {
        tube_is_clear(c, radius)?;
        let outermost = (c.0, c.1 + radius);
        let mut ends = [0usize; 2];
        for (edge, end) in ends.iter_mut().zip([false, true]) {
            let vertex = self.vertex(outermost, end);
            let centre = self.place(c, end);
            let along = (
                f64::from(self.along.0),
                f64::from(self.along.1),
                f64::from(self.along.2),
            );
            let normal = self.third_at(end);
            let placement = self.b.axis_f(centre, normal, along);
            let circle = self.b.add(format!(
                "CIRCLE('',#{placement},{})",
                real2(2 * i128::from(radius))
            ));
            // the material of an outer circle is inside it, that of a hole outside
            *edge = self.b.add(format!(
                "EDGE_CURVE('',#{vertex},#{vertex},#{circle},{})",
                if hole { ".F." } else { ".T." }
            ));
        }
        let [start, end] = ends;
        let Some(around) = self.ring(outermost) else {
            return Err("a circle that touches the axis".into());
        };
        let at = self.place((c.0, 0), false);
        let placement = self.b.axis(at, self.along, self.across);
        let torus = self.b.add(format!(
            "TOROIDAL_SURFACE('',#{placement},{},{})",
            real2(2 * i128::from(c.1)),
            real2(2 * i128::from(radius))
        ));
        let walk = if hole {
            vec![(start, true), (around, true), (end, false), (around, false)]
        } else {
            vec![(around, true), (end, false), (around, false), (start, true)]
        };
        Ok((face_of(self.b, &[walk], torus, !hole), start, end))
    }

    /// The solid of one region of the profile: a face for each piece of its outlines and a plane
    /// at each end of the turn that holds the outline with its holes.
    fn region(
        &mut self,
        outer: &Outline,
        holes: &[Outline],
        name: &str,
        mirrored: bool,
        at_of: &dyn Fn(Pt) -> Pt,
    ) -> Result<usize, String> {
        let mut faces: Vec<usize> = Vec::new();
        let mut starts: Vec<Vec<usize>> = Vec::new();
        let mut ends: Vec<Vec<usize>> = Vec::new();
        for (index, outline) in std::iter::once(outer).chain(holes.iter()).enumerate() {
            if let Some((centre, radius)) = outline.circle_of() {
                let (face, start, end) = self.torus_part(at_of(centre), radius, index > 0)?;
                faces.push(face);
                starts.push(vec![start]);
                ends.push(vec![end]);
                continue;
            }
            let mut first = Vec::new();
            let mut last = Vec::new();
            for item in items(outline, at_of, mirrored) {
                let (a, b) = (self.seam(&item, false)?, self.seam(&item, true)?);
                if let Some(face) = self.side(&item, (a, b))? {
                    faces.push(face);
                }
                first.push(a.0);
                last.push(b.0);
            }
            starts.push(first);
            ends.push(last);
        }
        // the plane where the turn starts looks against the turn and the one where it ends with it
        let third = self.third_at(false);
        let start_axis = self.b.axis_f(
            self.place((0, 0), false),
            (-third.0, -third.1, -third.2),
            (
                f64::from(self.along.0),
                f64::from(self.along.1),
                f64::from(self.along.2),
            ),
        );
        let start_plane = self.b.add(format!("PLANE('',#{start_axis})"));
        let end_third = self.third_at(true);
        let end_axis = self.b.axis_f(
            self.place((0, 0), false),
            end_third,
            (
                f64::from(self.along.0),
                f64::from(self.along.1),
                f64::from(self.along.2),
            ),
        );
        let end_plane = self.b.add(format!("PLANE('',#{end_axis})"));
        let backwards: Vec<Vec<(usize, bool)>> = starts
            .iter()
            .map(|l| l.iter().rev().map(|e| (*e, false)).collect())
            .collect();
        let forwards: Vec<Vec<(usize, bool)>> = ends
            .iter()
            .map(|l| l.iter().map(|e| (*e, true)).collect())
            .collect();
        faces.push(face_of(self.b, &backwards, start_plane, true));
        faces.push(face_of(self.b, &forwards, end_plane, true));
        let ids: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = self.b.add(format!("CLOSED_SHELL('',({}))", ids.join(",")));
        Ok(self
            .b
            .add(format!("MANIFOLD_SOLID_BREP('{name}',#{shell})")))
    }
}
