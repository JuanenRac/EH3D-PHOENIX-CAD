// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step/swept.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! A swept body as a solid with its exact faces.
//!
//! The faces are one for each piece of the outline of the profile and each piece of the path. A
//! straight piece of the path gives a plane for a line of the profile (cut by the mitres of its
//! corners) and a cylinder for an arc; an arc of the path gives, for a line of the profile, a
//! cylinder about the axis of the bend, a plane or a cone, and for an arc of the profile a surface
//! of revolution of its circle. A circle, as a profile or as a path, is written as two halves, so
//! that no edge is closed. An open path ends in two planes that hold the profile with its holes; a
//! closed one has none, and then the holes of the profile are voids of the solid.
//!
//! An arc of the profile at a mitred corner is an arc of an ellipse, the curve where the two
//! cylinders of the two straight pieces meet.
//!
//! What is not written exactly is refused (`Err`) and the caller writes the faceted solid instead:
//! a mitre that leaves a side of no length.

use super::{face_of, real_f, step_name, Builder, P};
use crate::profile::{Outline, Piece};
use crate::revolve::arc_figures;
use crate::sweep::{directions, left, mitre, reversed};
use crate::swept::SweptBody;

/// A point or a direction of the model.
type V = (f64, f64, f64);

/// A side of the profile shorter than this, in nanometres, is no side.
const NO_LENGTH_NM: f64 = 2.0;

/// An outline of the profile as its pieces; a circle is its two halves, walked as `hole` says.
fn pieces_of(outline: &Outline, hole: bool) -> Vec<Piece> {
    match outline.circle_of() {
        Some(((x, y), r)) => {
            let (east, west) = ((x + r, y), (x - r, y));
            let half = |from, to| Piece::Arc {
                center: (x, y),
                from,
                to,
                ccw: !hole,
            };
            vec![half(east, west), half(west, east)]
        }
        None => outline.pieces().to_vec(),
    }
}

/// The path as its pieces and whether it closes; a circle is its two halves.
fn path_pieces(body: &SweptBody) -> (Vec<Piece>, bool) {
    match body.path.circle {
        Some(((x, y), r)) => {
            let (east, west) = ((x + r, y), (x - r, y));
            let half = |from, to| Piece::Arc {
                center: (x, y),
                from,
                to,
                ccw: true,
            };
            (vec![half(east, west), half(west, east)], true)
        }
        None => (body.path.pieces.clone(), body.path.closed),
    }
}

/// A place of the path where the profile stands: the point and the offset to the left for a unit of
/// the first coordinate of the profile (longer than one at a mitre).
struct Station {
    at: (f64, f64),
    offset: [f64; 2],
}

fn ends(piece: &Piece) -> ((f64, f64), (f64, f64)) {
    let (Piece::Line { from, to } | Piece::Arc { from, to, .. }) = *piece;
    ((from.0 as f64, from.1 as f64), (to.0 as f64, to.1 as f64))
}

/// The stations at the joints of the pieces.
fn stations(path: &[Piece], closed: bool) -> Vec<Station> {
    let dirs: Vec<_> = path.iter().map(directions).collect();
    let n = path.len();
    let mut out = Vec::with_capacity(n + 1);
    for (i, piece) in path.iter().enumerate() {
        let start = dirs[i].0;
        let before = if i > 0 {
            Some(dirs[i - 1].1)
        } else if closed {
            Some(dirs[n - 1].1)
        } else {
            None
        };
        let offset = match before {
            Some(b) => mitre(b, start),
            None => {
                let l = left(start);
                [l.0, l.1]
            }
        };
        out.push(Station {
            at: ends(piece).0,
            offset,
        });
    }
    if !closed {
        if let (Some(last), Some(dir)) = (path.last(), dirs.last()) {
            let l = left(dir.1);
            out.push(Station {
                at: ends(last).1,
                offset: [l.0, l.1],
            });
        }
    }
    out
}

struct Frame<'a> {
    b: &'a mut Builder,
    /// Where the origin of the plane of the sketches is in the model, in nanometres.
    shift: V,
    path: Vec<Piece>,
    closed: bool,
    stations: Vec<Station>,
}

/// The edges of one outline of the profile along the whole path.
struct Edges {
    /// For each station, the edge of each piece of the outline.
    cross: Vec<Vec<usize>>,
}

impl Frame<'_> {
    /// A point of the model (without the shift) in twice the nanometres.
    fn twice(&self, p: V) -> P {
        let at = |v: f64, s: f64| (2.0 * (v + s)).round() as i128;
        (
            at(p.0, self.shift.0),
            at(p.1, self.shift.1),
            at(p.2, self.shift.2),
        )
    }

    /// The point of the profile `(u, v)` at a station.
    fn point(&self, station: usize, (u, v): (f64, f64)) -> V {
        let s = &self.stations[station];
        (s.at.0 + u * s.offset[0], s.at.1 + u * s.offset[1], v)
    }

    fn placement(&mut self, origin: V, axis: V, refdir: V) -> usize {
        let origin = self.twice(origin);
        self.b.axis_f(origin, axis, refdir)
    }

    fn circle(&mut self, centre: V, axis: V, refdir: V, radius: f64) -> usize {
        let placement = self.placement(centre, axis, refdir);
        self.b.add(format!(
            "CIRCLE('',#{placement},{})",
            real_f(radius / 1.0e6)
        ))
    }

    /// The curve of an arc of the profile of radius `r` standing at a station: a circle, or at a
    /// mitre, where the profile is stretched across the corner, the ellipse with the longer semi
    /// axis along the offset and the other one upright.
    fn section(&mut self, centre: V, offset: [f64; 2], r: f64) -> usize {
        let [mx, my] = offset;
        let stretch = mx.hypot(my);
        let along = (mx / stretch, my / stretch, 0.0);
        let normal = (along.1, -along.0, 0.0);
        if (stretch - 1.0).abs() <= 1.0e-9 {
            return self.circle(centre, normal, along, r);
        }
        let placement = self.placement(centre, normal, along);
        self.b.add(format!(
            "ELLIPSE('',#{placement},{},{})",
            real_f(r * stretch / 1.0e6),
            real_f(r / 1.0e6)
        ))
    }

    fn line(&mut self, a: (usize, V), b: (usize, V)) -> Result<usize, String> {
        let d = (b.1 .0 - a.1 .0, b.1 .1 - a.1 .1, b.1 .2 - a.1 .2);
        if d.0.hypot(d.1).hypot(d.2) < NO_LENGTH_NM {
            return Err("a side of no length".into());
        }
        let (from, to) = (self.twice(a.1), self.twice(b.1));
        Ok(self.b.line_edge(a.0, b.0, from, to))
    }

    /// The faces of one outline along the path, added to `faces`, and its edges at each station.
    fn outline(&mut self, outline: &[Piece], faces: &mut Vec<usize>) -> Result<Edges, String> {
        let corners: Vec<(f64, f64)> = outline.iter().map(|p| ends(p).0).collect();
        let m = corners.len();
        let count = self.stations.len();
        let mut vertices: Vec<Vec<(usize, V)>> = Vec::with_capacity(count);
        for j in 0..count {
            let mut ring = Vec::with_capacity(m);
            for &c in &corners {
                let p = self.point(j, c);
                let at = self.twice(p);
                ring.push((self.b.vertex(at), p));
            }
            vertices.push(ring);
        }
        let mut cross = Vec::with_capacity(count);
        for (j, ring) in vertices.iter().enumerate() {
            let mut list = Vec::with_capacity(m);
            for (k, piece) in outline.iter().enumerate() {
                let (a, b) = (ring[k], ring[(k + 1) % m]);
                list.push(match *piece {
                    Piece::Line { .. } => self.line(a, b)?,
                    Piece::Arc {
                        center,
                        from,
                        to,
                        ccw,
                    } => {
                        let (r, _, _) = arc_figures(center, from, to, ccw);
                        let offset = self.stations[j].offset;
                        let centre = self.point(j, (center.0 as f64, center.1 as f64));
                        let circle = self.section(centre, offset, r);
                        let way = if ccw { ".T." } else { ".F." };
                        self.b
                            .add(format!("EDGE_CURVE('',#{},#{},#{circle},{way})", a.0, b.0))
                    }
                });
            }
            cross.push(list);
        }
        for i in 0..self.path.len() {
            let next = (i + 1) % count;
            let leg = self.path[i];
            let mut long = Vec::with_capacity(m);
            for (k, &(u, v)) in corners.iter().enumerate() {
                let (a, b) = (vertices[i][k], vertices[next][k]);
                long.push(match leg {
                    Piece::Line { .. } => self.line(a, b)?,
                    Piece::Arc {
                        center,
                        from,
                        to,
                        ccw,
                    } => {
                        let (bend, _, _) = arc_figures(center, from, to, ccw);
                        let side = if ccw { 1.0 } else { -1.0 };
                        let radius = bend - side * u;
                        if radius < NO_LENGTH_NM {
                            return Err("the profile reaches the centre of a bend".into());
                        }
                        let centre = (center.0 as f64, center.1 as f64, v);
                        let out = (a.1 .0 - centre.0, a.1 .1 - centre.1);
                        let len = out.0.hypot(out.1);
                        let circle = self.circle(
                            centre,
                            (0.0, 0.0, side),
                            (out.0 / len, out.1 / len, 0.0),
                            radius,
                        );
                        self.b
                            .add(format!("EDGE_CURVE('',#{},#{},#{circle},.T.)", a.0, b.0))
                    }
                });
            }
            for (k, piece) in outline.iter().enumerate() {
                let (surface, sense) = self.surface(i, piece, vertices[i][k].1)?;
                let loops = [vec![
                    (cross[i][k], true),
                    (long[(k + 1) % m], true),
                    (cross[next][k], false),
                    (long[k], false),
                ]];
                faces.push(face_of(self.b, &loops, surface, sense));
            }
        }
        Ok(Edges { cross })
    }

    /// The surface of the face of a piece of the outline along a piece of the path, and whether
    /// its normal looks out of the material. `start` is the first corner of the face.
    fn surface(&mut self, leg: usize, piece: &Piece, start: V) -> Result<(usize, bool), String> {
        let (from, to) = ends(piece);
        let (du, dv) = (to.0 - from.0, to.1 - from.1);
        let path = self.path[leg];
        match path {
            Piece::Line { .. } => {
                let d = directions(&path).0;
                let l = left(d);
                match *piece {
                    Piece::Line { .. } => {
                        let len = du.hypot(dv);
                        let (tu, tv) = (du / len, dv / len);
                        // the outward normal is to the right of the way the outline is walked
                        let normal = (tv * l.0, tv * l.1, -tu);
                        let placement = self.placement(start, normal, (d.0, d.1, 0.0));
                        Ok((self.b.add(format!("PLANE('',#{placement})")), true))
                    }
                    Piece::Arc {
                        center,
                        from,
                        to,
                        ccw,
                    } => {
                        let (r, _, _) = arc_figures(center, from, to, ccw);
                        let origin = self.point(leg, (center.0 as f64, center.1 as f64));
                        let placement = self.placement(origin, (d.0, d.1, 0.0), (l.0, l.1, 0.0));
                        let surface = self.b.add(format!(
                            "CYLINDRICAL_SURFACE('',#{placement},{})",
                            real_f(r / 1.0e6)
                        ));
                        Ok((surface, ccw))
                    }
                }
            }
            Piece::Arc {
                center,
                from: a0,
                to: a1,
                ccw: turn,
            } => {
                let (bend, _, _) = arc_figures(center, a0, a1, turn);
                let side = if turn { 1.0 } else { -1.0 };
                let c = (center.0 as f64, center.1 as f64);
                let at = self.stations[leg].at;
                let len = (at.0 - c.0).hypot(at.1 - c.1);
                let e = ((at.0 - c.0) / len, (at.1 - c.1) / len, 0.0);
                match *piece {
                    Piece::Line { .. } => {
                        // the outward normal in (distance from the axis, height)
                        let outwards = -side * dv;
                        if du == 0.0 {
                            let placement = self.placement((c.0, c.1, 0.0), (0.0, 0.0, 1.0), e);
                            let surface = self.b.add(format!(
                                "CYLINDRICAL_SURFACE('',#{placement},{})",
                                real_f((bend - side * from.0) / 1.0e6)
                            ));
                            return Ok((surface, outwards > 0.0));
                        }
                        if dv == 0.0 {
                            let normal = (0.0, 0.0, -du.signum());
                            let placement =
                                self.placement((c.0, c.1, from.1), normal, (1.0, 0.0, 0.0));
                            return Ok((self.b.add(format!("PLANE('',#{placement})")), true));
                        }
                        // a cone: its placement is at the narrow end and its axis grows towards
                        // the wide one
                        let one = (bend - side * from.0, from.1);
                        let two = (bend - side * to.0, to.1);
                        let (narrow, wide) = if one.0 < two.0 {
                            (one, two)
                        } else {
                            (two, one)
                        };
                        let up = (wide.1 - narrow.1).signum();
                        let placement = self.placement((c.0, c.1, narrow.1), (0.0, 0.0, up), e);
                        let angle = (wide.0 - narrow.0).atan2((wide.1 - narrow.1).abs());
                        let surface = self.b.add(format!(
                            "CONICAL_SURFACE('',#{placement},{},{})",
                            real_f(narrow.0 / 1.0e6),
                            real_f(angle)
                        ));
                        Ok((surface, outwards > 0.0))
                    }
                    Piece::Arc {
                        center: m,
                        from,
                        to,
                        ccw,
                    } => {
                        let (r, _, _) = arc_figures(m, from, to, ccw);
                        let radius = bend - side * m.0 as f64;
                        let centre = (c.0 + radius * e.0, c.1 + radius * e.1, m.1 as f64);
                        // the circle goes from the axis of the bend to the distance from it
                        let circle = self.circle(centre, (-e.1, e.0, 0.0), (0.0, 0.0, 1.0), r);
                        let origin = self.twice((c.0, c.1, 0.0));
                        let origin = self.b.point(origin);
                        let direction = self.b.direction_f((0.0, 0.0, 1.0));
                        let axis = self
                            .b
                            .add(format!("AXIS1_PLACEMENT('',#{origin},#{direction})"));
                        let surface = self
                            .b
                            .add(format!("SURFACE_OF_REVOLUTION('',#{circle},#{axis})"));
                        // the normal of the surface looks to the centre of the circle turned
                        Ok((surface, !ccw))
                    }
                }
            }
        }
    }

    /// The plane at an end of an open path, with the outlines as its bounds (the outer one first).
    fn cap(&mut self, edges: &[Edges], at_end: bool) -> Option<usize> {
        let leg = if at_end {
            self.path.last()
        } else {
            self.path.first()
        }?;
        let dirs = directions(leg);
        let d = if at_end {
            dirs.1
        } else {
            (-dirs.0 .0, -dirs.0 .1)
        };
        let station = if at_end { self.stations.len() - 1 } else { 0 };
        let origin = self.point(station, (0.0, 0.0));
        let placement = self.placement(origin, (d.0, d.1, 0.0), (0.0, 0.0, 1.0));
        let plane = self.b.add(format!("PLANE('',#{placement})"));
        let loops: Vec<Vec<(usize, bool)>> = edges
            .iter()
            .map(|e| {
                let list = e.cross[station].iter();
                if at_end {
                    list.map(|i| (*i, true)).collect()
                } else {
                    list.rev().map(|i| (*i, false)).collect()
                }
            })
            .collect();
        Some(face_of(self.b, &loops, plane, true))
    }

    fn shell(&mut self, faces: &[usize]) -> usize {
        let ids: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        self.b.add(format!("CLOSED_SHELL('',({}))", ids.join(",")))
    }
}

/// The solids, one for each region of the profile, of a swept body; the entities are added to `b`.
/// On a refusal nothing is left in `b`.
pub(super) fn swept_solids(b: &mut Builder, body: &SweptBody) -> Result<Vec<usize>, String> {
    let mark = b.lines.len();
    let made = solids(b, body);
    if made.is_err() {
        b.lines.truncate(mark);
    }
    made
}

fn solids(b: &mut Builder, body: &SweptBody) -> Result<Vec<usize>, String> {
    let (path, closed) = path_pieces(body);
    if path.is_empty() {
        return Err("a path with no piece".into());
    }
    let stations = stations(&path, closed);
    let [x, y, z] = body.spec.at.map(|v| v.get() as f64);
    let name = step_name(&body.spec.name);
    let mut frame = Frame {
        b,
        shift: (x, y, z),
        path,
        closed,
        stations,
    };
    let mut out = Vec::new();
    for region in &body.profile.regions {
        let mut faces = Vec::new();
        let mut edges = vec![frame.outline(&pieces_of(&region.outer, false), &mut faces)?];
        let mut voids = Vec::new();
        for hole in &region.holes {
            let mut pieces = pieces_of(hole, true);
            if frame.closed {
                // the hole is a space of its own inside the solid: its shell is built looking out
                // of the space and turned round
                pieces.reverse();
                let pieces: Vec<Piece> = pieces.iter().map(reversed).collect();
                let mut inner = Vec::new();
                frame.outline(&pieces, &mut inner)?;
                let shell = frame.shell(&inner);
                voids.push(
                    frame
                        .b
                        .add(format!("ORIENTED_CLOSED_SHELL('',*,#{shell},.F.)")),
                );
            } else {
                edges.push(frame.outline(&pieces, &mut faces)?);
            }
        }
        if !frame.closed {
            faces.extend(frame.cap(&edges, false));
            faces.extend(frame.cap(&edges, true));
        }
        let shell = frame.shell(&faces);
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
