// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The enclosure as a STEP file (ISO 10303-21, a boundary representation).
//!
//! The solid is the outer box with the inner space as a void (`BREP_WITH_VOIDS`) and the holes of
//! the model through its walls. A round hole is a cylindrical face between two circular edges, one
//! on the outer face and one on the face of the inner space; a countersink is a conical face and a
//! counterbore a second cylinder with the flat ring at its bottom; a rectangular hole is four flat
//! faces and a slot two flat faces and two half cylinders. The four vertical edges of the box may
//! be rounded (quarter cylinders) or chamfered (flat faces), a post may have its conical foot and
//! the lid its centring lip. Planar faces have their outline as outer bound and the openings of
//! their holes as further bounds.
//!
//! The extrusions and pockets of sketches and the cooling fins are part of the same solid: their
//! straight sides are flat faces and their arcs and circles exact cylinders. An island of a pocket
//! that goes through its face is held by nothing, so it is a solid of its own. The placed parts and
//! the turned and swept bodies are further solids of the file: a placed part and a turned body of
//! a full turn with their exact faces (`parts` and `turned`), the others one flat face for each
//! triangle of the surface that [`crate::solid`] makes of them (their round faces are the sides
//! of the circle table, not cylinders).
//!
//! The text is a pure function of the model: no date, no host, no program version. Lengths are in
//! millimetres with the digits they have (at most six decimals, and seven for a radius of an odd
//! number of nanometres), never rounded. Entities are numbered in the order they are made.
//!
//! The edges around the lid or the floor are drawn with their exact faces (strips of quarter
//! cylinders or planes that meet in a mitre) when the vertical edges are sharp, and [`to_step`]
//! gives the box alone, without the parts and bodies next to it and without checking the model:
//! use [`export_step`], which writes every solid, refuses what it cannot draw (`PHOENIX-CAD-022`:
//! the treated lid together with treated vertical edges, and a shape that reaches a treated edge) and
//! refuses what the solid of triangles refuses (`PHOENIX-CAD-048` to `-050`: a hole over a corner
//! of the walls, two shapes of a face that cross, a post in a wall) instead of writing a broken
//! file. The script of [`crate::scad`] says what it draws. A post is part of the void: its wall (and the cone of its
//! foot), its top ring, the wall of its bore and the bottom of the bore close the void, and the
//! floor of the inner space has a circle where the post stands. The centring lip is part of the
//! void too: the ceiling of the inner space is split in the part round the lip and the part inside
//! it.
//!
//! The file has only been checked for its structure (header, entity references, counts); no CAD
//! program has opened it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::config::{MeshSettings, Settings};
use crate::enclosure::{
    Edging, Enclosure, Face, Feature, FeatureKind, HoleStyle, Id, Operation, Treatment,
};
use crate::mesh::Mesh;
use crate::profile::{Outline, Piece};
use crate::CadError;

mod parts;
mod rim;
mod swept;
mod turned;

/// How far, in nanometres, the end of an arc of a sketch may be from the circle of its start.
const ARC_END_NM: f64 = 10.0;

/// A point in twice its nanometre coordinates, so that a radius of half a nanometre is exact.
type P = (i128, i128, i128);

/// A coordinate given in twice the nanometres, as a STEP real in millimetres.
fn real2(twice: i128) -> String {
    let sign = if twice < 0 { "-" } else { "" };
    let a = twice.unsigned_abs();
    let (nm, half) = (a / 2, a % 2);
    let (whole, frac) = (nm / 1_000_000, nm % 1_000_000);
    let digits = format!("{frac:06}{}", if half == 1 { "5" } else { "" });
    let digits = digits.trim_end_matches('0');
    format!("{sign}{whole}.{digits}")
}

/// A real number of the file with nine decimals at most and no trailing zeros (`1.`, `0.5`).
fn real_f(v: f64) -> String {
    let text = format!("{:.9}", v + 0.0);
    let trimmed = text.trim_end_matches('0');
    if trimmed == "-0." {
        "0.".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// A name that fits between the quotes of a STEP text: printable ASCII without quotes and
/// backslashes, `prism` when nothing is left.
fn step_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '\'' && c != '\\' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.trim_matches('_').is_empty() {
        "prism".to_owned()
    } else {
        cleaned
    }
}

fn unit(v: i8) -> &'static str {
    match v {
        -1 => "-1.",
        0 => "0.",
        _ => "1.",
    }
}

#[derive(Default)]
struct Builder {
    lines: Vec<String>,
}

impl Builder {
    fn add(&mut self, body: String) -> usize {
        self.lines.push(body);
        self.lines.len()
    }

    fn point(&mut self, p: P) -> usize {
        self.add(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real2(p.0),
            real2(p.1),
            real2(p.2)
        ))
    }

    fn direction(&mut self, d: (i8, i8, i8)) -> usize {
        self.add(format!(
            "DIRECTION('',({},{},{}))",
            unit(d.0),
            unit(d.1),
            unit(d.2)
        ))
    }

    fn direction_f(&mut self, d: (f64, f64, f64)) -> usize {
        self.add(format!(
            "DIRECTION('',({},{},{}))",
            real_f(d.0),
            real_f(d.1),
            real_f(d.2)
        ))
    }

    fn axis_f(&mut self, origin: P, axis: (f64, f64, f64), refdir: (f64, f64, f64)) -> usize {
        let (p, a, r) = (
            self.point(origin),
            self.direction_f(axis),
            self.direction_f(refdir),
        );
        self.add(format!("AXIS2_PLACEMENT_3D('',#{p},#{a},#{r})"))
    }

    /// A straight edge between two vertices that lie at `from` and `to` (twice the nanometres).
    fn line_edge(&mut self, va: usize, vb: usize, from: P, to: P) -> usize {
        let d = (
            (to.0 - from.0) as f64,
            (to.1 - from.1) as f64,
            (to.2 - from.2) as f64,
        );
        let length = (d.0 * d.0 + d.1 * d.1 + d.2 * d.2).sqrt();
        let start = self.point(from);
        let dir = self.direction_f((d.0 / length, d.1 / length, d.2 / length));
        let vector = self.add(format!("VECTOR('',#{dir},{})", real_f(length / 2.0e6)));
        let line = self.add(format!("LINE('',#{start},#{vector})"));
        self.add(format!("EDGE_CURVE('',#{va},#{vb},#{line},.T.)"))
    }

    fn axis(&mut self, origin: P, axis: (i8, i8, i8), refdir: (i8, i8, i8)) -> usize {
        let (p, a, r) = (
            self.point(origin),
            self.direction(axis),
            self.direction(refdir),
        );
        self.add(format!("AXIS2_PLACEMENT_3D('',#{p},#{a},#{r})"))
    }

    fn vertex(&mut self, p: P) -> usize {
        let point = self.point(p);
        self.add(format!("VERTEX_POINT('',#{point})"))
    }

    /// A loop of one closed edge, traversed forwards or backwards.
    fn loop_of(&mut self, edges: &[(usize, bool)]) -> usize {
        let oriented: Vec<String> = edges
            .iter()
            .map(|(edge, forward)| {
                let id = self.add(format!(
                    "ORIENTED_EDGE('',*,*,#{edge},{})",
                    if *forward { ".T." } else { ".F." }
                ));
                format!("#{id}")
            })
            .collect();
        self.add(format!("EDGE_LOOP('',({}))", oriented.join(",")))
    }

    /// Turns a face of the cavity round: its normal and the way of each of its bounds. A void
    /// shell is written with its faces as those of a solid; in the one shell of a box with holes
    /// they look the other way.
    fn turn_face(&mut self, face: usize) {
        let turned = |line: &str| match line.strip_suffix(".T.)") {
            Some(rest) => format!("{rest}.F.)"),
            None => format!("{}.T.)", line.strip_suffix(".F.)").unwrap_or(line)),
        };
        let line = self.lines[face - 1].clone();
        let bounds = line
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once("(#"))
            .and_then(|(_, rest)| rest.split_once(')'))
            .map_or("", |(list, _)| list);
        for id in bounds.split(",#") {
            if let Ok(id) = id.parse::<usize>() {
                self.lines[id - 1] = turned(&self.lines[id - 1]);
            }
        }
        self.lines[face - 1] = turned(&line);
    }
}

/// A point of the plane of a face: `u` to the right and `v` up, seen from outside, in twice the
/// nanometres.
type P2 = (i128, i128);

/// The way a face of the box lies: where its `u` and `v` start and go, and its outward normal.
#[derive(Debug, Clone, Copy)]
struct FaceFrame {
    origin: P,
    u: (i8, i8, i8),
    v: (i8, i8, i8),
    n: (i8, i8, i8),
}

impl FaceFrame {
    /// The frame of a face of a box of these outer sizes (twice the nanometres).
    fn of(face: Face, outer: P) -> FaceFrame {
        let (x, y, z) = outer;
        let (origin, u, v, n) = match face {
            Face::Front => ((0, 0, 0), (1, 0, 0), (0, 0, 1), (0, -1, 0)),
            Face::Back => ((x, y, 0), (-1, 0, 0), (0, 0, 1), (0, 1, 0)),
            Face::Left => ((0, y, 0), (0, -1, 0), (0, 0, 1), (-1, 0, 0)),
            Face::Right => ((x, 0, 0), (0, 1, 0), (0, 0, 1), (1, 0, 0)),
            Face::Top => ((0, 0, z), (1, 0, 0), (0, 1, 0), (0, 0, 1)),
            Face::Bottom => ((0, y, 0), (1, 0, 0), (0, -1, 0), (0, 0, -1)),
        };
        FaceFrame { origin, u, v, n }
    }

    /// The point at `p`, a depth into the material from the face.
    fn at(&self, p: P2, depth: i128) -> P {
        let along = |o: i128, u: i8, v: i8, n: i8| {
            o + i128::from(u) * p.0 + i128::from(v) * p.1 - i128::from(n) * depth
        };
        (
            along(self.origin.0, self.u.0, self.v.0, self.n.0),
            along(self.origin.1, self.u.1, self.v.1, self.n.1),
            along(self.origin.2, self.u.2, self.v.2, self.n.2),
        )
    }
}

/// The arc from one corner of a path to the next one.
#[derive(Debug, Clone, Copy)]
struct Arc {
    centre: P2,
    /// The radius in twice the nanometres.
    radius2: i128,
    /// Whether it goes counter-clockwise about its centre, seen from outside the face.
    ccw: bool,
}

impl Arc {
    fn ccw(centre: P2, radius2: i128) -> Option<Arc> {
        Some(Arc {
            centre,
            radius2,
            ccw: true,
        })
    }
}

/// A closed outline on the plane of a face.
#[derive(Debug, Clone)]
enum Opening {
    Circle {
        centre: P2,
        radius2: i128,
    },
    /// The corners counter-clockwise seen from outside, each with the arc to the next one, or
    /// none for a straight side.
    Path(Vec<(P2, Option<Arc>)>),
}

impl Opening {
    fn rectangle(low: P2, high: P2) -> Opening {
        Opening::Path(vec![
            ((low.0, low.1), None),
            ((high.0, low.1), None),
            ((high.0, high.1), None),
            ((low.0, high.1), None),
        ])
    }

    /// The smallest rectangle that holds it: low u, low v, high u, high v.
    fn bounds(&self) -> [i128; 4] {
        let mut out = [i128::MAX, i128::MAX, i128::MIN, i128::MIN];
        let mut take = |c: P2, r: i128| {
            out[0] = out[0].min(c.0 - r);
            out[1] = out[1].min(c.1 - r);
            out[2] = out[2].max(c.0 + r);
            out[3] = out[3].max(c.1 + r);
        };
        match self {
            Opening::Circle { centre, radius2 } => take(*centre, *radius2),
            Opening::Path(corners) => {
                for (point, arc) in corners {
                    take(*point, 0);
                    if let Some(arc) = arc {
                        take(arc.centre, arc.radius2);
                    }
                }
            }
        }
        out
    }
}

/// An outline made into edges at one depth of its face.
struct Ring {
    depth: i128,
    edges: Vec<usize>,
    /// The vertices and their places, for the straight edges that join two rings; none for a
    /// circle.
    vertices: Vec<(usize, P)>,
}

impl Ring {
    /// The edges of a further bound of a face that looks the way of the outline: the other way
    /// round.
    fn against(&self) -> Vec<(usize, bool)> {
        self.edges.iter().rev().map(|e| (*e, false)).collect()
    }

    fn along(&self) -> Vec<(usize, bool)> {
        self.edges.iter().map(|e| (*e, true)).collect()
    }
}

fn ring(b: &mut Builder, frame: &FaceFrame, opening: &Opening, depth: i128) -> Ring {
    match opening {
        Opening::Circle { centre, radius2 } => Ring {
            depth,
            edges: vec![circle_edge(b, frame.at(*centre, depth), frame.n, *radius2)],
            vertices: Vec::new(),
        },
        Opening::Path(corners) => {
            let vertices: Vec<(usize, P)> = corners
                .iter()
                .map(|(p, _)| {
                    let at = frame.at(*p, depth);
                    (b.vertex(at), at)
                })
                .collect();
            let edges = (0..corners.len())
                .map(|i| {
                    let (va, from) = vertices[i];
                    let (vb, to) = vertices[(i + 1) % vertices.len()];
                    match corners[i].1 {
                        None => b.line_edge(va, vb, from, to),
                        Some(arc) => {
                            let placement = b.axis(frame.at(arc.centre, depth), frame.n, frame.u);
                            let circle =
                                b.add(format!("CIRCLE('',#{placement},{})", real2(arc.radius2)));
                            let way = if arc.ccw { ".T." } else { ".F." };
                            b.add(format!("EDGE_CURVE('',#{va},#{vb},#{circle},{way})"))
                        }
                    }
                })
                .collect();
            Ring {
                depth,
                edges,
                vertices,
            }
        }
    }
}

/// A face from its bounds (the first is the outer one) on a surface.
fn face_of(b: &mut Builder, loops: &[Vec<(usize, bool)>], surface: usize, sense: bool) -> usize {
    let bounds: Vec<String> = loops
        .iter()
        .enumerate()
        .map(|(i, edges)| {
            let id = b.loop_of(edges);
            let kind = if i == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            format!("#{}", b.add(format!("{kind}('',#{id},.T.)")))
        })
        .collect();
    b.add(format!(
        "ADVANCED_FACE('',({}),#{surface},{})",
        bounds.join(","),
        if sense { ".T." } else { ".F." }
    ))
}

/// The direction an axis placement counts its angles from, for an axis along a coordinate.
fn across_of(n: (i8, i8, i8)) -> (i8, i8, i8) {
    if n.0 != 0 {
        (0, 1, 0)
    } else {
        (1, 0, 0)
    }
}

/// The walls between two rings of the same shape: their normals look inside the outline when the
/// second ring is deeper than the first, and outside it when it is shallower.
fn walls(
    b: &mut Builder,
    frame: &FaceFrame,
    opening: &Opening,
    from: &Ring,
    to: &Ring,
) -> Vec<usize> {
    walls_with(b, frame, opening, from, to, &BTreeMap::new())
}

/// The further bounds that some walls of a path have, by the number of the side (a hole in the
/// flat wall); [`walls`] with none.
type WallBounds = BTreeMap<usize, Vec<Vec<(usize, bool)>>>;

/// [`walls`], with further bounds on some of the sides of a path.
fn walls_with(
    b: &mut Builder,
    frame: &FaceFrame,
    opening: &Opening,
    from: &Ring,
    to: &Ring,
    extra: &WallBounds,
) -> Vec<usize> {
    let inwards = to.depth > from.depth;
    match opening {
        Opening::Circle { centre, radius2 } => {
            let placement = b.axis(frame.at(*centre, from.depth), frame.n, across_of(frame.n));
            let cylinder = b.add(format!(
                "CYLINDRICAL_SURFACE('',#{placement},{})",
                real2(*radius2)
            ));
            // the far circle goes the other way: it is on a face of the cavity turned round
            let loops = [vec![(from.edges[0], true)], vec![(to.edges[0], false)]];
            vec![face_of(b, &loops, cylinder, !inwards)]
        }
        Opening::Path(corners) => {
            let count = corners.len();
            let up: Vec<usize> = (0..count)
                .map(|i| {
                    let ((va, a), (vb, c)) = (from.vertices[i], to.vertices[i]);
                    b.line_edge(va, vb, a, c)
                })
                .collect();
            (0..count)
                .map(|i| {
                    let j = (i + 1) % count;
                    let mut edges = vec![vec![
                        (from.edges[i], true),
                        (up[j], true),
                        (to.edges[i], false),
                        (up[i], false),
                    ]];
                    if let Some(more) = extra.get(&i) {
                        edges.extend(more.iter().cloned());
                    }
                    match corners[i].1 {
                        None => {
                            let (p, q, r) =
                                (from.vertices[i].1, from.vertices[j].1, to.vertices[i].1);
                            let d = difference(q, p);
                            let rise = difference(r, p);
                            let normal = unit_f((
                                d.1 * rise.2 - d.2 * rise.1,
                                d.2 * rise.0 - d.0 * rise.2,
                                d.0 * rise.1 - d.1 * rise.0,
                            ));
                            let placement = b.axis_f(p, normal, unit_f(d));
                            let plane = b.add(format!("PLANE('',#{placement})"));
                            face_of(b, &edges, plane, true)
                        }
                        Some(arc) => {
                            let placement =
                                b.axis(frame.at(arc.centre, from.depth), frame.n, frame.u);
                            let cylinder = b.add(format!(
                                "CYLINDRICAL_SURFACE('',#{placement},{})",
                                real2(arc.radius2)
                            ));
                            // the normal of a cylinder looks away from its axis
                            let sense = if inwards { !arc.ccw } else { arc.ccw };
                            face_of(b, &edges, cylinder, sense)
                        }
                    }
                })
                .collect()
        }
    }
}

fn difference(a: P, b: P) -> (f64, f64, f64) {
    ((a.0 - b.0) as f64, (a.1 - b.1) as f64, (a.2 - b.2) as f64)
}

fn unit_f(v: (f64, f64, f64)) -> (f64, f64, f64) {
    let length = (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
    (v.0 / length, v.1 / length, v.2 / length)
}

/// What joins a ring of a hole to the next one, from its mouth to the inner side.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Join {
    Wall,
    /// The cone of a countersink, from a wider circle to a narrower one.
    Cone,
    /// The flat ring at the bottom of a counterbore.
    Floor,
}

/// A hole made into rings: the face it is on, the outline and the depth of each ring and what
/// joins them.
struct HoleShape {
    face: Face,
    openings: Vec<(Opening, i128)>,
    joins: Vec<Join>,
}

/// The outlines of a hole, from its mouth on the outer face to the inner side.
fn hole_shape(enclosure: &Enclosure, h: &crate::enclosure::Hole) -> HoleShape {
    let p = enclosure.params();
    let thickness = match h.face {
        Face::Front | Face::Back | Face::Left | Face::Right => p.wall,
        Face::Top => p.lid,
        Face::Bottom => p.floor,
    };
    let t = 2 * i128::from(thickness.get());
    let centre: P2 = (2 * i128::from(h.u.get()), 2 * i128::from(h.v.get()));
    let d = i128::from(h.diameter.get());
    let circle = |radius2: i128| Opening::Circle { centre, radius2 };
    let through = |o: Opening| (vec![(o.clone(), 0), (o, t)], vec![Join::Wall]);
    let (openings, joins) = match h.style {
        HoleStyle::Plain => through(circle(d)),
        HoleStyle::Countersunk { head_diameter } => {
            let head = i128::from(head_diameter.get());
            // a cone of 90 degrees: as deep as half the difference of the diameters
            let deep = (head - d).min(t);
            let mut openings = vec![(circle(head), 0), (circle(d), deep)];
            let mut joins = vec![Join::Cone];
            if deep < t {
                openings.push((circle(d), t));
                joins.push(Join::Wall);
            }
            (openings, joins)
        }
        HoleStyle::Counterbored {
            head_diameter,
            depth,
        } => {
            let head = i128::from(head_diameter.get());
            let k = 2 * i128::from(depth.get());
            (
                vec![
                    (circle(head), 0),
                    (circle(head), k),
                    (circle(d), k),
                    (circle(d), t),
                ],
                vec![Join::Wall, Join::Floor, Join::Wall],
            )
        }
        HoleStyle::Rectangular { height } => {
            let high = i128::from(height.get());
            through(Opening::rectangle(
                (centre.0 - d, centre.1 - high),
                (centre.0 + d, centre.1 + high),
            ))
        }
        HoleStyle::Oval { length, vertical } => {
            // twice the distance from the centre of the slot to the centre of each end
            let apart = i128::from(length.get()) - d;
            let (cu, cv) = centre;
            if apart <= 0 {
                through(circle(d))
            } else if vertical {
                let (low, high) = ((cu, cv - apart), (cu, cv + apart));
                through(Opening::Path(vec![
                    ((cu - d, cv - apart), Arc::ccw(low, d)),
                    ((cu + d, cv - apart), None),
                    ((cu + d, cv + apart), Arc::ccw(high, d)),
                    ((cu - d, cv + apart), None),
                ]))
            } else {
                let (left, right) = ((cu - apart, cv), (cu + apart, cv));
                through(Opening::Path(vec![
                    ((cu + apart, cv - d), Arc::ccw(right, d)),
                    ((cu + apart, cv + d), None),
                    ((cu - apart, cv + d), Arc::ccw(left, d)),
                    ((cu - apart, cv - d), None),
                ]))
            }
        }
    };
    HoleShape {
        face: h.face,
        openings,
        joins,
    }
}

/// The centring lip as seen from above: the rectangle of its outer side and of its inner side
/// (low x, low y, high x, high y), the thickness of the lid and how far it hangs, all in twice the
/// nanometres.
struct LipPlace {
    outer: [i128; 4],
    inner: [i128; 4],
    lid: i128,
    depth: i128,
    clearance: i128,
}

fn lip_place(enclosure: &Enclosure) -> Option<LipPlace> {
    let lid = enclosure.lid()?;
    let lip = lid.lip.as_ref()?;
    let p = enclosure.params();
    let (x, y, _) = p.outer();
    let n = |v: crate::Length| 2 * i128::from(v.get());
    let start = n(p.wall) + n(lid.clearance);
    let t = n(lip.thickness);
    let outer = [
        start,
        start,
        n(x) - n(p.wall) - n(lid.clearance),
        n(y) - n(p.wall) - n(lid.clearance),
    ];
    Some(LipPlace {
        outer,
        inner: [outer[0] + t, outer[1] + t, outer[2] - t, outer[3] - t],
        lid: n(p.lid),
        depth: n(lip.depth),
        clearance: n(lid.clearance),
    })
}

/// Where the opening of a hole of the lid on its under side lies from the lip: inside the ring,
/// clear outside it, or over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LipSide {
    Inside,
    Outside,
    Over,
}

impl LipPlace {
    fn side(&self, [u0, v0, u1, v1]: [i128; 4]) -> LipSide {
        let [a, b, c, d] = self.inner;
        if u0 > a && v0 > b && u1 < c && v1 < d {
            return LipSide::Inside;
        }
        let [a, b, c, d] = self.outer;
        if u1 < a || u0 > c || v1 < b || v0 > d {
            LipSide::Outside
        } else {
            LipSide::Over
        }
    }
}

/// Whether every arc of an outline ends on the circle of its start and the outline has at least
/// two sides, as the faces of the file need.
fn check_outline(sketch: &str, outline: &Outline) -> Result<(), CadError> {
    if outline.circle_of().is_some() {
        return Ok(());
    }
    let pieces = outline.pieces();
    if pieces.len() < 2 {
        return Err(CadError::NotExported(format!(
            "an outline of the sketch {sketch} with fewer than two sides"
        )));
    }
    for (i, piece) in pieces.iter().enumerate() {
        if let Piece::Arc { center, from, .. } = *piece {
            let end = pieces[(i + 1) % pieces.len()].start();
            let far = |p: (i64, i64)| ((p.0 - center.0) as f64).hypot((p.1 - center.1) as f64);
            if (far(end) - far(from)).abs() > ARC_END_NM {
                return Err(CadError::NotExported(format!(
                    "an arc of the sketch {sketch} that does not end on its circle"
                )));
            }
        }
    }
    Ok(())
}

/// An outline of a sketch on its face, walked counter-clockwise seen from outside. `u0` and `v0`
/// are the origin of the plane of the sketch on the face, in nanometres.
fn outline_opening(outline: &Outline, u0: i64, v0: i64) -> Opening {
    let place = |p: (i64, i64)| -> P2 {
        (
            2 * (i128::from(u0) + i128::from(p.0)),
            2 * (i128::from(v0) + i128::from(p.1)),
        )
    };
    if let Some((centre, radius)) = outline.circle_of() {
        return Opening::Circle {
            centre: place(centre),
            radius2: 2 * i128::from(radius),
        };
    }
    let pieces = outline.pieces();
    let mut corners: Vec<(P2, Option<Arc>)> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let from = piece.start();
        let arc = match *piece {
            Piece::Line { .. } => None,
            Piece::Arc { center, ccw, .. } => {
                let radius = ((from.0 - center.0) as f64).hypot((from.1 - center.1) as f64);
                Some(Arc {
                    centre: place(center),
                    radius2: (2.0 * radius).round() as i128,
                    ccw,
                })
            }
        };
        corners.push((place(from), arc));
    }
    // the way the outline goes, from the corners of the straight lines that stand for it
    let polygon = outline.polygon();
    let twice_area: i128 = (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum();
    if twice_area < 0 {
        let n = corners.len();
        corners = (0..n)
            .map(|j| {
                let arc = corners[(2 * n - j - 1) % n]
                    .1
                    .map(|a| Arc { ccw: !a.ccw, ..a });
                (corners[(n - j) % n].0, arc)
            })
            .collect();
    }
    Opening::Path(corners)
}

/// A flat face at a depth of a face of the box, looking out of that face.
fn flat_at(b: &mut Builder, frame: &FaceFrame, depth: i128, loops: &[Vec<(usize, bool)>]) -> usize {
    let placement = b.axis(frame.at((0, 0), depth), frame.n, frame.u);
    let plane = b.add(format!("PLANE('',#{placement})"));
    face_of(b, loops, plane, true)
}

/// Where a shape starts, as a depth under the face of the box (negative above it), and what
/// stands on its end.
struct Stand {
    start: i128,
    nested: Vec<Vec<(usize, bool)>>,
}

impl Stand {
    /// On the face of the box, with nothing on its end.
    fn on_face() -> Stand {
        Stand {
            start: 0,
            nested: Vec::new(),
        }
    }
}

/// The outline of a shape and the one of its other end: the same unless it has a draft angle.
struct Sides {
    near: Opening,
    far: Opening,
}

/// The straight lines that stand for an outline, counter-clockwise seen from outside its face,
/// in twice the nanometres. A drafted shape is written with these (its arcs and circles become
/// flat sides), and `reverse` keeps the corners of its two ends one for one.
fn straight_opening(outline: &Outline, u0: i64, v0: i64, reverse: bool) -> Opening {
    let mut corners: Vec<(P2, Option<Arc>)> = outline
        .polygon()
        .iter()
        .map(|p| {
            let u = 2 * (i128::from(u0) + i128::from(p.0));
            let v = 2 * (i128::from(v0) + i128::from(p.1));
            ((u, v), None)
        })
        .collect();
    if reverse {
        corners.reverse();
    }
    Opening::Path(corners)
}

/// Whether the corners of an outline run clockwise.
fn runs_clockwise(outline: &Outline) -> bool {
    let polygon = outline.polygon();
    let twice_area: i128 = (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum();
    twice_area < 0
}

fn sides_of(near: &Outline, far: Option<&Outline>, u0: i64, v0: i64) -> Sides {
    match far {
        None => Sides {
            near: outline_opening(near, u0, v0),
            far: outline_opening(near, u0, v0),
        },
        Some(far) => {
            let reverse = runs_clockwise(near);
            Sides {
                near: straight_opening(near, u0, v0, reverse),
                far: straight_opening(far, u0, v0, reverse),
            }
        }
    }
}

/// Material raised from a surface: the walls, the cap and, inside each hole of the outline, the
/// walls of the hole and the piece of the surface at its bottom. Returns the bound it opens in the
/// surface it starts from.
fn raised(
    b: &mut Builder,
    frame: &FaceFrame,
    outer: &Sides,
    holes: &[Sides],
    height: i128,
    stand: Stand,
    faces: &mut Vec<usize>,
) -> Vec<(usize, bool)> {
    let start = stand.start;
    let base = ring(b, frame, &outer.near, start);
    let top = ring(b, frame, &outer.far, start - height);
    faces.extend(walls(b, frame, &outer.near, &base, &top));
    let mut cap = vec![top.along()];
    for hole in holes {
        let low = ring(b, frame, &hole.near, start);
        let high = ring(b, frame, &hole.far, start - height);
        let hole = &hole.near;
        faces.extend(walls(b, frame, hole, &high, &low));
        cap.push(high.against());
        faces.push(flat_at(b, frame, start, &[low.along()]));
    }
    cap.extend(stand.nested);
    faces.push(flat_at(b, frame, start - height, &cap));
    base.against()
}

/// A pocket that stops inside the material: its walls, its floor and its islands, which stand on
/// the floor up to the surface it is cut into. Returns the bound it opens in that surface.
fn blind_pocket(
    b: &mut Builder,
    frame: &FaceFrame,
    outer: &Sides,
    islands: &[Sides],
    depth: i128,
    stand: Stand,
    faces: &mut Vec<usize>,
) -> Vec<(usize, bool)> {
    let start = stand.start;
    let mouth = ring(b, frame, &outer.near, start);
    let floor = ring(b, frame, &outer.far, start + depth);
    faces.extend(walls(b, frame, &outer.near, &mouth, &floor));
    let mut flat = vec![floor.along()];
    for island in islands {
        let top = ring(b, frame, &island.near, start);
        let low = ring(b, frame, &island.far, start + depth);
        let island = &island.near;
        faces.extend(walls(b, frame, island, &low, &top));
        flat.push(low.against());
        faces.push(flat_at(b, frame, start, &[top.along()]));
    }
    flat.extend(stand.nested);
    faces.push(flat_at(b, frame, start + depth, &flat));
    mouth.against()
}

/// One region of an extrusion or of a pocket with a floor, after what stands on its end (which is
/// written first, so a model with nothing standing is written as before). Returns the bound it
/// opens in the surface it starts from.
fn standing_region(
    b: &mut Builder,
    frame: &FaceFrame,
    enclosure: &Enclosure,
    id: &Id,
    feature: &Feature,
    at: usize,
    faces: &mut Vec<usize>,
) -> Option<Vec<(usize, bool)>> {
    let region = feature.profile.regions.get(at)?;
    let mut nested = Vec::new();
    for (child_id, child) in enclosure.standing_on(id, at) {
        for child_region in 0..child.profile.regions.len() {
            nested.extend(standing_region(
                b,
                frame,
                enclosure,
                &child_id,
                child,
                child_region,
                faces,
            ));
        }
    }
    let (u0, v0) = (feature.u0.get(), feature.v0.get());
    let last = feature.end.as_ref().and_then(|end| end.regions.get(at));
    let outer = sides_of(&region.outer, last.map(|r| &r.outer), u0, v0);
    let holes: Vec<Sides> = region
        .holes
        .iter()
        .enumerate()
        .map(|(i, h)| sides_of(h, last.and_then(|r| r.holes.get(i)), u0, v0))
        .collect();
    let depth = feature
        .depth
        .map_or(thickness2(enclosure, feature.face), |d| {
            2 * i128::from(d.get())
        });
    let stand = Stand {
        start: -2 * i128::from(feature.level.get()),
        nested,
    };
    Some(match feature.kind {
        FeatureKind::Extrude => raised(b, frame, &outer, &holes, depth, stand, faces),
        FeatureKind::Pocket => blind_pocket(b, frame, &outer, &holes, depth, stand, faces),
    })
}

/// The island of a pocket that goes through its face, as a solid of its own.
fn loose_island(b: &mut Builder, frame: &FaceFrame, island: &Opening, thickness: i128) -> usize {
    let top = ring(b, frame, island, 0);
    let low = ring(b, frame, island, thickness);
    let mut faces = walls(b, frame, island, &low, &top);
    faces.push(flat_at(b, frame, 0, &[top.along()]));
    let down = (-frame.n.0, -frame.n.1, -frame.n.2);
    let placement = b.axis(frame.at((0, 0), thickness), down, frame.u);
    let plane = b.add(format!("PLANE('',#{placement})"));
    faces.push(face_of(b, &[low.against()], plane, true));
    let shell = b.add(format!("CLOSED_SHELL('',({}))", id_list(&faces)));
    b.add(format!("MANIFOLD_SOLID_BREP('island',#{shell})"))
}

fn id_list(ids: &[usize]) -> String {
    ids.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The smallest rectangle of a face that holds an outline of a sketch (low u, low v, high u,
/// high v, in twice the nanometres), from the lines that stand for it.
fn outline_bounds(outline: &Outline, u0: i64, v0: i64) -> [i128; 4] {
    let mut out = [i128::MAX, i128::MAX, i128::MIN, i128::MIN];
    for p in outline.polygon() {
        let u = 2 * (i128::from(u0) + i128::from(p.0));
        let v = 2 * (i128::from(v0) + i128::from(p.1));
        out = [out[0].min(u), out[1].min(v), out[2].max(u), out[3].max(v)];
    }
    out
}

/// The thickness of the material of a face, in twice the nanometres.
fn thickness2(enclosure: &Enclosure, face: Face) -> i128 {
    let p = enclosure.params();
    let t = match face {
        Face::Front | Face::Back | Face::Left | Face::Right => p.wall,
        Face::Top => p.lid,
        Face::Bottom => p.floor,
    };
    2 * i128::from(t.get())
}

/// A closed surface of triangles as solids with a flat face for each triangle: one solid for each
/// piece of the surface that holds material, with the closed spaces inside it as voids.
fn faceted_solids(b: &mut Builder, name: &str, mesh: &Mesh) -> Result<Vec<usize>, CadError> {
    let refuse = |why: &str| CadError::NotExported(format!("{name}: {why}"));
    let places: Vec<P> = mesh
        .vertices
        .iter()
        .map(|v| {
            let twice = |x: f64| (2.0 * x).round() as i128;
            (twice(v[0]), twice(v[1]), twice(v[2]))
        })
        .collect();
    // the pieces of the surface: triangles that share a side belong together
    let mut parent: Vec<usize> = (0..mesh.triangles.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut owner: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, c) = (t[k], t[(k + 1) % 3]);
            if let Some(&other) = owner.get(&(a.min(c), a.max(c))) {
                let (x, y) = (root(&mut parent, i), root(&mut parent, other));
                parent[x.max(y)] = x.min(y);
            } else {
                owner.insert((a.min(c), a.max(c)), i);
            }
        }
    }
    let mut pieces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..mesh.triangles.len() {
        let r = root(&mut parent, i);
        pieces.entry(r).or_default().push(i);
    }
    // whether a piece holds material (its normals look out) or is a space inside another
    let holds = |list: &[usize]| -> bool {
        let base = mesh.vertices[mesh.triangles[list[0]][0] as usize];
        let sum: f64 = list
            .iter()
            .map(|&i| {
                let [p, q, r] = mesh.triangles[i].map(|v| {
                    let at = mesh.vertices[v as usize];
                    [at[0] - base[0], at[1] - base[1], at[2] - base[2]]
                });
                p[0] * (q[1] * r[2] - q[2] * r[1]) - p[1] * (q[0] * r[2] - q[2] * r[0])
                    + p[2] * (q[0] * r[1] - q[1] * r[0])
            })
            .sum();
        sum > 0.0
    };
    let (full, empty): (Vec<&Vec<usize>>, Vec<&Vec<usize>>) =
        pieces.values().partition(|list| holds(list));
    if full.is_empty() || (!empty.is_empty() && full.len() > 1) {
        return Err(refuse("closed spaces inside more than one piece"));
    }
    let mut vertices: BTreeMap<u32, usize> = BTreeMap::new();
    let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut shell = |b: &mut Builder, list: &[usize], turned: bool| -> Result<usize, CadError> {
        let mut faces = Vec::with_capacity(list.len());
        for &i in list {
            let mut t = mesh.triangles[i];
            if turned {
                t.swap(1, 2);
            }
            let at = t.map(|v| places[v as usize]);
            for &v in &t {
                vertices
                    .entry(v)
                    .or_insert_with(|| b.vertex(places[v as usize]));
            }
            let (d, e) = (difference(at[1], at[0]), difference(at[2], at[0]));
            let cross = (
                d.1 * e.2 - d.2 * e.1,
                d.2 * e.0 - d.0 * e.2,
                d.0 * e.1 - d.1 * e.0,
            );
            if cross == (0.0, 0.0, 0.0) {
                return Err(refuse("a triangle with no area"));
            }
            let mut walk = Vec::with_capacity(3);
            for k in 0..3 {
                let (a, c) = (t[k], t[(k + 1) % 3]);
                let key = (a.min(c), a.max(c));
                let edge = *edges.entry(key).or_insert_with(|| {
                    b.line_edge(
                        vertices[&key.0],
                        vertices[&key.1],
                        places[key.0 as usize],
                        places[key.1 as usize],
                    )
                });
                walk.push((edge, a < c));
            }
            let placement = b.axis_f(at[0], unit_f(cross), unit_f(d));
            let plane = b.add(format!("PLANE('',#{placement})"));
            faces.push(face_of(b, &[walk], plane, true));
        }
        Ok(b.add(format!("CLOSED_SHELL('',({}))", id_list(&faces))))
    };
    let name = step_name(name);
    let mut outer = Vec::with_capacity(full.len());
    for list in full {
        outer.push(shell(b, list, false)?);
    }
    if empty.is_empty() {
        return Ok(outer
            .into_iter()
            .map(|s| b.add(format!("MANIFOLD_SOLID_BREP('{name}',#{s})")))
            .collect());
    }
    let mut voids = Vec::with_capacity(empty.len());
    for list in empty {
        let inner = shell(b, list, true)?;
        voids.push(b.add(format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.F.)")));
    }
    Ok(vec![b.add(format!(
        "BREP_WITH_VOIDS('{name}',#{},({}))",
        outer[0],
        id_list(&voids)
    ))])
}

/// The circles of a post (its foot, the top of its conical foot when it has one, its top, the top
/// of its bore and the bottom of its bore) and the centres and diameters that its faces need.
struct PostRing {
    top_centre: P,
    bore_centre: P,
    outer: i128,
    bore: i128,
    foot_edge: usize,
    /// Where the cone of a reinforced foot ends: its circle, its centre, the diameter of the foot
    /// and the height of the cone.
    shoulder: Option<(usize, P, i128, i128)>,
    top_edge: usize,
    bore_top_edge: usize,
    bore_bottom_edge: usize,
}

/// One face of the box: which face, its four corners in order and the direction its normal points to.
type FaceSpec = (Face, [usize; 4], (i8, i8, i8));

/// The corners of a box are numbered `x + 2 y + 4 z` with 0 for the minimum and 1 for the maximum.
const FACES: [FaceSpec; 6] = [
    (Face::Bottom, [0, 2, 3, 1], (0, 0, -1)),
    (Face::Top, [4, 5, 7, 6], (0, 0, 1)),
    (Face::Front, [0, 1, 5, 4], (0, -1, 0)),
    (Face::Back, [3, 2, 6, 7], (0, 1, 0)),
    (Face::Left, [0, 4, 6, 2], (-1, 0, 0)),
    (Face::Right, [1, 3, 7, 5], (1, 0, 0)),
];

/// The further bounds of the faces of a box, each a loop of edges with the way each one is walked
/// (`true` is the way of the edge).
type Circles = BTreeMap<Face, Vec<Vec<(usize, bool)>>>;

/// The twelve edges, the eight corners and the six faces of a box. Returns the ids of the faces in
/// the order of [`FACES`].
fn box_faces(b: &mut Builder, min: P, max: P, circles: &Circles) -> Vec<usize> {
    let corner = |i: usize| -> P {
        (
            if i & 1 != 0 { max.0 } else { min.0 },
            if i & 2 != 0 { max.1 } else { min.1 },
            if i & 4 != 0 { max.2 } else { min.2 },
        )
    };
    let vertices: Vec<usize> = (0..8).map(|i| b.vertex(corner(i))).collect();
    let mut edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit != 0 {
                continue;
            }
            let c = a | bit;
            let (pa, pc) = (corner(a), corner(c));
            let length = (pc.0 - pa.0) + (pc.1 - pa.1) + (pc.2 - pa.2);
            let dir = (i8::from(bit == 1), i8::from(bit == 2), i8::from(bit == 4));
            let start = b.point(pa);
            let d = b.direction(dir);
            let vector = b.add(format!("VECTOR('',#{d},{})", real2(length)));
            let line = b.add(format!("LINE('',#{start},#{vector})"));
            let edge = b.add(format!(
                "EDGE_CURVE('',#{},#{},#{line},.T.)",
                vertices[a], vertices[c]
            ));
            edges.insert((a, c), edge);
        }
    }
    let mut faces = Vec::new();
    for (face, cycle, normal) in FACES {
        let sides: Vec<(usize, bool)> = (0..4)
            .map(|k| {
                let (from, to) = (cycle[k], cycle[(k + 1) % 4]);
                (edges[&(from.min(to), from.max(to))], from < to)
            })
            .collect();
        let outer_loop = b.loop_of(&sides);
        let mut bounds = vec![b.add(format!("FACE_OUTER_BOUND('',#{outer_loop},.T.)"))];
        for further in circles.get(&face).map(Vec::as_slice).unwrap_or(&[]) {
            let hole_loop = b.loop_of(further);
            bounds.push(b.add(format!("FACE_BOUND('',#{hole_loop},.T.)")));
        }
        let (p0, p1) = (corner(cycle[0]), corner(cycle[1]));
        let sign = |d: i128| i8::from(d > 0) - i8::from(d < 0);
        let refdir = (sign(p1.0 - p0.0), sign(p1.1 - p0.1), sign(p1.2 - p0.2));
        let placement = b.axis(p0, normal, refdir);
        let plane = b.add(format!("PLANE('',#{placement})"));
        let list: Vec<String> = bounds.iter().map(|i| format!("#{i}")).collect();
        faces.push(b.add(format!(
            "ADVANCED_FACE('',({}),#{plane},.T.)",
            list.join(",")
        )));
    }
    faces
}

/// A closed circular edge: its circle and the vertex where it starts and ends.
fn circle_edge(b: &mut Builder, centre: P, normal: (i8, i8, i8), radius2: i128) -> usize {
    let refdir = if normal.0 != 0 { (0, 1, 0) } else { (1, 0, 0) };
    let placement = b.axis(centre, normal, refdir);
    let circle = b.add(format!("CIRCLE('',#{placement},{})", real2(radius2)));
    let start = (
        centre.0 + i128::from(refdir.0) * radius2,
        centre.1 + i128::from(refdir.1) * radius2,
        centre.2 + i128::from(refdir.2) * radius2,
    );
    let vertex = b.vertex(start);
    b.add(format!("EDGE_CURVE('',#{vertex},#{vertex},#{circle},.T.)"))
}

/// The outside of a box whose vertical edges are rounded or chamfered: the floor, the lid and the
/// walls round the outline seen from above.
fn treated_faces(b: &mut Builder, outer: P, treatment: Treatment, holes: &Circles) -> Vec<usize> {
    let (x, y, z) = outer;
    let s = 2 * i128::from(treatment.size().get());
    let round = matches!(treatment, Treatment::Round(_));
    // the outline counter-clockwise seen from above: the corners and, from each to the next, the
    // face of a flat side or the centre of the corner that is rounded or chamfered
    let corners: [(i128, i128); 8] = [
        (s, 0),
        (x - s, 0),
        (x, s),
        (x, y - s),
        (x - s, y),
        (s, y),
        (0, y - s),
        (0, s),
    ];
    let sides: [(Option<Face>, (i128, i128)); 8] = [
        (Some(Face::Front), (0, 0)),
        (None, (x - s, s)),
        (Some(Face::Right), (0, 0)),
        (None, (x - s, y - s)),
        (Some(Face::Back), (0, 0)),
        (None, (s, y - s)),
        (Some(Face::Left), (0, 0)),
        (None, (s, s)),
    ];
    // a flat side that has gone to nothing is left out
    let kept: Vec<usize> = (0..8)
        .filter(|&i| corners[i] != corners[(i + 1) % 8])
        .collect();
    let count = kept.len();
    let point = |k: usize, h: i128| -> P { (corners[kept[k]].0, corners[kept[k]].1, h) };
    let level = |b: &mut Builder, h: i128| -> (Vec<usize>, Vec<usize>) {
        let vertices: Vec<usize> = (0..count).map(|k| b.vertex(point(k, h))).collect();
        let edges = (0..count)
            .map(|k| {
                let next = (k + 1) % count;
                let (va, vb) = (vertices[k], vertices[next]);
                let (face, centre) = sides[kept[k]];
                if face.is_none() && round {
                    let placement = b.axis((centre.0, centre.1, h), (0, 0, 1), (1, 0, 0));
                    let circle = b.add(format!("CIRCLE('',#{placement},{})", real2(s)));
                    b.add(format!("EDGE_CURVE('',#{va},#{vb},#{circle},.T.)"))
                } else {
                    b.line_edge(va, vb, point(k, h), point(next, h))
                }
            })
            .collect();
        (vertices, edges)
    };
    let (low, bottom) = level(b, 0);
    let (high, top) = level(b, z);
    let up: Vec<usize> = (0..count)
        .map(|k| b.line_edge(low[k], high[k], point(k, 0), point(k, z)))
        .collect();
    let further = |face: Face| holes.get(&face).cloned().unwrap_or_default();
    let mut faces = Vec::new();
    for (face, h, edges, normal) in [
        (Face::Bottom, 0, &bottom, (0, 0, -1)),
        (Face::Top, z, &top, (0, 0, 1)),
    ] {
        let walk: Vec<(usize, bool)> = if h == 0 {
            edges.iter().rev().map(|e| (*e, false)).collect()
        } else {
            edges.iter().map(|e| (*e, true)).collect()
        };
        let mut loops = vec![walk];
        loops.extend(further(face));
        let placement = b.axis(point(0, h), normal, (1, 0, 0));
        let plane = b.add(format!("PLANE('',#{placement})"));
        faces.push(face_of(b, &loops, plane, true));
    }
    for k in 0..count {
        let next = (k + 1) % count;
        let walk = vec![
            (bottom[k], true),
            (up[next], true),
            (top[k], false),
            (up[k], false),
        ];
        let (face, centre) = sides[kept[k]];
        let mut loops = vec![walk];
        if let Some(face) = face {
            loops.extend(further(face));
        }
        let surface = if face.is_none() && round {
            let placement = b.axis((centre.0, centre.1, 0), (0, 0, 1), (1, 0, 0));
            b.add(format!("CYLINDRICAL_SURFACE('',#{placement},{})", real2(s)))
        } else {
            let d = difference(point(next, 0), point(k, 0));
            let along = unit_f(d);
            let placement = b.axis_f(point(k, 0), (along.1, -along.0, 0.0), along);
            b.add(format!("PLANE('',#{placement})"))
        };
        faces.push(face_of(b, &loops, surface, true));
    }
    faces
}

/// The box as STEP text, with its holes, posts, lip, extrusions, pockets and fins and without
/// checking them or drawing what is next to it: [`export_step`] does both.
pub fn to_step(enclosure: &Enclosure) -> String {
    let (b, breps) = box_solids(enclosure);
    finish_file(b, &breps, "enclosure")
}

/// The entities of the box and the solids made of them (the box first).
fn box_solids(enclosure: &Enclosure) -> (Builder, Vec<usize>) {
    let p = enclosure.params();
    let (x, y, z) = p.outer();
    let n = |v: i64| 2 * i128::from(v);
    let mut b = Builder::default();
    let outer_min = (0, 0, 0);
    let outer_max = (n(x.get()), n(y.get()), n(z.get()));
    let lip = lip_place(enclosure);

    // the outlines of the holes: the first on the outer face, the last on the face of the inner
    // space (or on the ceiling inside the centring lip)
    let mut outer_circles = Circles::new();
    let mut inner_circles = Circles::new();
    let mut within_lip: Vec<Vec<(usize, bool)>> = Vec::new();
    let mut hole_rings = Vec::new();
    let all_holes = enclosure.all_holes();
    for hole in &all_holes {
        let shape = hole_shape(enclosure, hole);
        let frame = FaceFrame::of(shape.face, outer_max);
        let rings: Vec<Ring> = shape
            .openings
            .iter()
            .map(|(opening, depth)| ring(&mut b, &frame, opening, *depth))
            .collect();
        if let (Some(mouth), Some(inner)) = (rings.first(), rings.last()) {
            outer_circles
                .entry(hole.face)
                .or_default()
                .push(mouth.against());
            let under_lip = hole.face == Face::Top
                && lip.as_ref().is_some_and(|lip| {
                    shape
                        .openings
                        .last()
                        .is_some_and(|(o, _)| lip.side(o.bounds()) == LipSide::Inside)
                });
            if under_lip {
                within_lip.push(inner.against());
            } else {
                inner_circles
                    .entry(hole.face)
                    .or_default()
                    .push(inner.against());
            }
        }
        hole_rings.push((shape, frame, rings));
    }
    // the extrusions, the pockets and the fins: their faces and the bounds they open in the box
    let mut added: Vec<usize> = Vec::new();
    let mut loose: Vec<usize> = Vec::new();
    let mut through = false;
    for (id, feature) in enclosure.features() {
        // what stands on another feature is written with the end it stands on
        if feature.host.is_some() {
            continue;
        }
        let frame = FaceFrame::of(feature.face, outer_max);
        let thickness = thickness2(enclosure, feature.face);
        let (u0, v0) = (feature.u0.get(), feature.v0.get());
        let depth = feature.depth.map_or(thickness, |d| 2 * i128::from(d.get()));
        for (at, region) in feature.profile.regions.iter().enumerate() {
            let bound = match feature.kind {
                FeatureKind::Pocket if depth >= thickness => {
                    let outer = outline_opening(&region.outer, u0, v0);
                    let holes: Vec<Opening> = region
                        .holes
                        .iter()
                        .map(|h| outline_opening(h, u0, v0))
                        .collect();
                    through = true;
                    let mouth = ring(&mut b, &frame, &outer, 0);
                    let far = ring(&mut b, &frame, &outer, thickness);
                    added.extend(walls(&mut b, &frame, &outer, &mouth, &far));
                    let under_lip = feature.face == Face::Top
                        && lip.as_ref().is_some_and(|lip| {
                            lip.side(outline_bounds(&region.outer, u0, v0)) == LipSide::Inside
                        });
                    if under_lip {
                        within_lip.push(far.against());
                    } else {
                        inner_circles
                            .entry(feature.face)
                            .or_default()
                            .push(far.against());
                    }
                    for island in &holes {
                        loose.push(loose_island(&mut b, &frame, island, thickness));
                    }
                    mouth.against()
                }
                _ => {
                    let Some(bound) =
                        standing_region(&mut b, &frame, enclosure, id, feature, at, &mut added)
                    else {
                        continue;
                    };
                    bound
                }
            };
            outer_circles.entry(feature.face).or_default().push(bound);
        }
    }
    for set in enclosure.fins().values() {
        let frame = FaceFrame::of(set.face, outer_max);
        let height = 2 * i128::from(set.height.get());
        for r in set.rects() {
            let fin = Sides {
                near: Opening::rectangle((r.u0, r.v0), (r.u1, r.v1)),
                far: Opening::rectangle((r.u0, r.v0), (r.u1, r.v1)),
            };
            let bound = raised(
                &mut b,
                &frame,
                &fin,
                &[],
                height,
                Stand::on_face(),
                &mut added,
            );
            outer_circles.entry(set.face).or_default().push(bound);
        }
    }
    // the circles of the posts: the foot is a bound of the floor of the inner space
    let mut rings: Vec<PostRing> = Vec::new();
    for post in enclosure.posts().values() {
        let cx = 2 * i128::from(p.wall.get() + post.x.get());
        let cy = 2 * i128::from(p.wall.get() + post.y.get());
        let floor = i128::from(p.floor.get());
        let top_z = 2 * (floor + i128::from(post.height.get()));
        let bore_z = 2 * (floor + i128::from(post.height.get() - post.bore_depth.get()));
        let (outer, bore) = (
            i128::from(post.outer_diameter.get()),
            i128::from(post.bore_diameter.get()),
        );
        let up = (0, 0, 1);
        let wide = post
            .base
            .map_or(outer, |base| i128::from(base.diameter.get()));
        let foot_edge = circle_edge(&mut b, (cx, cy, 2 * floor), up, wide);
        let shoulder = post.base.map(|base| {
            let height = 2 * i128::from(base.height.get());
            let centre = (cx, cy, 2 * floor + height);
            (circle_edge(&mut b, centre, up, outer), centre, wide, height)
        });
        let top_edge = circle_edge(&mut b, (cx, cy, top_z), up, outer);
        let bore_top_edge = circle_edge(&mut b, (cx, cy, top_z), up, bore);
        let bore_bottom_edge = circle_edge(&mut b, (cx, cy, bore_z), up, bore);
        inner_circles
            .entry(Face::Bottom)
            .or_default()
            .push(vec![(foot_edge, true)]);
        rings.push(PostRing {
            top_centre: (cx, cy, top_z),
            bore_centre: (cx, cy, bore_z),
            outer,
            bore,
            foot_edge,
            shoulder,
            top_edge,
            bore_top_edge,
            bore_bottom_edge,
        });
    }
    // the outlines of the lip: at the ceiling and at its lower side, outer and inner
    let lip_rings = lip.as_ref().map(|lip| {
        let frame = FaceFrame::of(Face::Top, outer_max);
        let outline = |r: [i128; 4]| Opening::rectangle((r[0], r[1]), (r[2], r[3]));
        let (outer, inner) = (outline(lip.outer), outline(lip.inner));
        let low = lip.lid + lip.depth;
        let outer_up = ring(&mut b, &frame, &outer, lip.lid);
        let outer_down = ring(&mut b, &frame, &outer, low);
        let inner_up = ring(&mut b, &frame, &inner, lip.lid);
        let inner_down = ring(&mut b, &frame, &inner, low);
        inner_circles
            .entry(Face::Top)
            .or_default()
            .push(outer_up.against());
        (
            frame,
            [outer, inner],
            [outer_up, outer_down, inner_up, inner_down],
        )
    });

    let inner_min = (n(p.wall.get()), n(p.wall.get()), n(p.floor.get()));
    let inner_max = (
        n(p.wall.get() + p.inner_length.get()),
        n(p.wall.get() + p.inner_width.get()),
        n(p.floor.get() + p.inner_height.get()),
    );
    let edging = enclosure.edging();
    let vertical = edging.vertical;
    let mut faces = if !edging.top.is_sharp() || !edging.bottom.is_sharp() {
        rim::faces(&mut b, outer_max, edging, &outer_circles)
    } else if vertical.is_sharp() {
        box_faces(&mut b, outer_min, outer_max, &outer_circles)
    } else {
        treated_faces(&mut b, outer_max, vertical, &outer_circles)
    };
    let mut cavity = box_faces(&mut b, inner_min, inner_max, &inner_circles);

    // the walls of the holes, from their mouths to the inner side
    for (shape, frame, made) in &hole_rings {
        for (i, join) in shape.joins.iter().enumerate() {
            let (from, to) = (&made[i], &made[i + 1]);
            match (join, &shape.openings[i].0, &shape.openings[i + 1].0) {
                (
                    Join::Cone,
                    Opening::Circle { radius2: wide, .. },
                    Opening::Circle {
                        centre,
                        radius2: narrow,
                    },
                ) => {
                    let placement =
                        b.axis(frame.at(*centre, to.depth), frame.n, across_of(frame.n));
                    let angle = ((wide - narrow) as f64).atan2((to.depth - from.depth) as f64);
                    let cone = b.add(format!(
                        "CONICAL_SURFACE('',#{placement},{},{})",
                        real2(*narrow),
                        real_f(angle)
                    ));
                    let loops = [vec![(from.edges[0], true)], vec![(to.edges[0], false)]];
                    faces.push(face_of(&mut b, &loops, cone, false));
                }
                (Join::Floor, Opening::Circle { centre, .. }, _) => {
                    let placement =
                        b.axis(frame.at(*centre, from.depth), frame.n, across_of(frame.n));
                    let plane = b.add(format!("PLANE('',#{placement})"));
                    // the ring looks out of the material, towards the mouth
                    faces.push(face_of(&mut b, &[from.along(), to.against()], plane, true));
                }
                (_, opening, _) => faces.extend(walls(&mut b, frame, opening, from, to)),
            }
        }
    }

    // the faces of the posts close the void: the wall of the post and the wall of its bore are
    // cylinders, the foot a cone, the top ring and the bottom of the bore are planes whose normal
    // points down
    for post in rings {
        let along = (0, 0, 1);
        let down = (0, 0, -1);
        let across = (1, 0, 0);
        let wall_axis = b.axis(post.top_centre, along, across);
        let wall = b.add(format!(
            "CYLINDRICAL_SURFACE('',#{wall_axis},{})",
            real2(post.outer)
        ));
        let low = post.shoulder.map_or(post.foot_edge, |s| s.0);
        let loops = [vec![(post.top_edge, true)], vec![(low, false)]];
        cavity.push(face_of(&mut b, &loops, wall, false));

        if let Some((shoulder, centre, wide, height)) = post.shoulder {
            // the cone grows downwards from where the straight wall ends
            let cone_axis = b.axis(centre, down, across);
            let angle = ((wide - post.outer) as f64).atan2(height as f64);
            let cone = b.add(format!(
                "CONICAL_SURFACE('',#{cone_axis},{},{})",
                real2(post.outer),
                real_f(angle)
            ));
            let loops = [vec![(shoulder, true)], vec![(post.foot_edge, false)]];
            cavity.push(face_of(&mut b, &loops, cone, false));
        }

        let ring_axis = b.axis(post.top_centre, down, across);
        let ring_plane = b.add(format!("PLANE('',#{ring_axis})"));
        let loops = [
            vec![(post.top_edge, false)],
            vec![(post.bore_top_edge, true)],
        ];
        cavity.push(face_of(&mut b, &loops, ring_plane, true));

        let bore_axis = b.axis(post.top_centre, along, across);
        let bore_wall = b.add(format!(
            "CYLINDRICAL_SURFACE('',#{bore_axis},{})",
            real2(post.bore)
        ));
        let loops = [
            vec![(post.bore_top_edge, false)],
            vec![(post.bore_bottom_edge, true)],
        ];
        cavity.push(face_of(&mut b, &loops, bore_wall, true));

        let bottom_axis = b.axis(post.bore_centre, down, across);
        let bottom_plane = b.add(format!("PLANE('',#{bottom_axis})"));
        let loops = [vec![(post.bore_bottom_edge, false)]];
        cavity.push(face_of(&mut b, &loops, bottom_plane, true));
    }

    // the centring lip: its two walls, its lower side and the ceiling inside it
    if let (Some(lip), Some((frame, [outer, inner], made))) = (&lip, &lip_rings) {
        let [outer_up, outer_down, inner_up, inner_down] = made;
        cavity.extend(walls(&mut b, frame, outer, outer_up, outer_down));
        cavity.extend(walls(&mut b, frame, inner, inner_down, inner_up));
        let corner = (lip.outer[0], lip.outer[1]);
        let under = b.axis(frame.at(corner, lip.lid + lip.depth), (0, 0, 1), (1, 0, 0));
        let under = b.add(format!("PLANE('',#{under})"));
        let loops = [outer_down.along(), inner_down.against()];
        cavity.push(face_of(&mut b, &loops, under, true));
        let ceiling = b.axis(frame.at(corner, lip.lid), (0, 0, 1), (1, 0, 0));
        let ceiling = b.add(format!("PLANE('',#{ceiling})"));
        let mut loops = vec![inner_up.along()];
        loops.append(&mut within_lip);
        cavity.push(face_of(&mut b, &loops, ceiling, true));
    }

    faces.append(&mut added);
    let brep = if all_holes.is_empty() && !through {
        let shell = b.add(format!("CLOSED_SHELL('',({}))", id_list(&faces)));
        let void_shell = b.add(format!("CLOSED_SHELL('',({}))", id_list(&cavity)));
        let oriented_void = b.add(format!("ORIENTED_CLOSED_SHELL('',*,#{void_shell},.F.)"));
        b.add(format!(
            "BREP_WITH_VOIDS('enclosure',#{shell},(#{oriented_void}))"
        ))
    } else {
        // a hole joins the cavity to the outside: the walls are one surface
        for &face in &cavity {
            b.turn_face(face);
        }
        faces.append(&mut cavity);
        let shell = b.add(format!("CLOSED_SHELL('',({}))", id_list(&faces)));
        b.add(format!("MANIFOLD_SOLID_BREP('enclosure',#{shell})"))
    };

    let mut breps = vec![brep];
    breps.append(&mut loose);
    (b, breps)
}

/// The product structure, the units and the header around a solid: the text of the file.
fn finish_file(mut b: Builder, breps: &[usize], name: &str) -> String {
    let solids: String = breps.iter().map(|i| format!(",#{i}")).collect();
    let origin = b.axis((0, 0, 0), (0, 0, 1), (1, 0, 0));
    let unc_unit = b.add("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))".to_owned());
    let angle = b.add("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))".to_owned());
    let solid = b.add("(NAMED_UNIT(*) SOLID_ANGLE_UNIT() SI_UNIT($,.STERADIAN.))".to_owned());
    let uncertainty = b.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{unc_unit},'distance_accuracy_value','')"
    ));
    let context = b.add(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{uncertainty})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{unc_unit},#{angle},#{solid})) REPRESENTATION_CONTEXT('{name}','3D'))"
    ));
    let representation = b.add(format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('{name}',(#{origin}{solids}),#{context})"
    ));
    let app = b.add(
        "APPLICATION_CONTEXT('core data for automotive mechanical design processes')".to_owned(),
    );
    b.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let product_context = b.add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let product = b.add(format!(
        "PRODUCT('{name}','{name}','',(#{product_context}))"
    ));
    b.add(format!(
        "PRODUCT_RELATED_PRODUCT_CATEGORY('part','',(#{product}))"
    ));
    let formation = b.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let definition_context = b.add(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let definition = b.add(format!(
        "PRODUCT_DEFINITION('design','',#{formation},#{definition_context})"
    ));
    let shape = b.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
    b.add(format!(
        "SHAPE_DEFINITION_REPRESENTATION(#{shape},#{representation})"
    ));

    let mut out = String::new();
    out.push_str("ISO-10303-21;\nHEADER;\n");
    let _ = writeln!(out, "FILE_DESCRIPTION(('EH3D-PHOENIX-CAD {name}'),'2;1');");
    let _ = writeln!(
        out,
        "FILE_NAME('{name}.step','',(''),(''),'EH3D-PHOENIX-CAD','','');"
    );
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
    out.push_str("ENDSEC;\nDATA;\n");
    for (i, body) in b.lines.iter().enumerate() {
        let _ = writeln!(out, "#{}={};", i + 1, body);
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

/// The closed surface of triangles of a box whose edges around the lid or the floor are treated
/// (the vertical edges sharp): the box of the STEP file read back, so the strips are cut into the
/// same triangles that a reader of the file makes. It has one piece: a pocket through a face that
/// leaves an island is refused, as the solid of triangles refuses it. Refused with
/// `PHOENIX-CAD-048` when [`export_step`] would refuse the shape.
pub(crate) fn rimmed_mesh(enclosure: &Enclosure, mesh: &MeshSettings) -> Result<Mesh, CadError> {
    let refuse = |why: String| CadError::MeshShape(why);
    rim::check(enclosure).map_err(|e| match e {
        CadError::NotExported(why) => refuse(why),
        other => other,
    })?;
    let limits = crate::step_import::StepLimits::from_settings(mesh);
    let mut bodies = crate::step_import::read_step(&to_step(enclosure), &limits)
        .map_err(|why| refuse(format!("the box with treated edges: {why}")))?;
    match bodies.pop() {
        Some(body) if bodies.is_empty() => Ok(body.mesh),
        _ => Err(refuse(
            "the box with treated edges around the lid or the floor has an island of a pocket \
             that is held by nothing"
                .into(),
        )),
    }
}

/// [`export_step_with`] with the shipped settings of the surfaces.
pub fn export_step(enclosure: &Enclosure) -> Result<String, CadError> {
    export_step_with(enclosure, &Settings::defaults().mesh)
}

/// The whole model as STEP text: the box with everything on it and then every placed part, turned
/// body and swept body as further solids. Refused with `PHOENIX-CAD-022` when the model has a
/// shape that the file does not draw (a rounded or chamfered edge around the lid or the floor, a
/// centring lip with no clearance to the walls, a hole or a through pocket of the lid that opens
/// over the lip, an arc of a sketch that does not end on its circle) and with the codes of the
/// solid of triangles (`PHOENIX-CAD-048` to `-050`) when the model cannot be made into closed
/// solids with its exact volume, so a broken file is never written. The settings give the sides
/// of the circles of the parts and bodies and the limit of their triangles.
pub fn export_step_with(enclosure: &Enclosure, mesh: &MeshSettings) -> Result<String, CadError> {
    let edging = enclosure.edging();
    let rimmed = !edging.top.is_sharp() || !edging.bottom.is_sharp();
    if rimmed {
        rim::check(enclosure)?;
    }
    if let Some(lip) = lip_place(enclosure) {
        if lip.clearance <= 0 {
            return Err(CadError::NotExported(
                "a centring lip with no clearance to the walls".into(),
            ));
        }
        for hole in enclosure.all_holes() {
            if hole.face != Face::Top {
                continue;
            }
            // the lid is seen from above, so the u and v of its holes are x and y
            let shape = hole_shape(enclosure, &hole);
            if shape
                .openings
                .last()
                .is_some_and(|(o, _)| lip.side(o.bounds()) == LipSide::Over)
            {
                return Err(CadError::NotExported(format!(
                    "hole {} over the centring lip",
                    hole.name
                )));
            }
        }
        for feature in enclosure.features().values() {
            let through = match feature.depth {
                Some(depth) => depth >= enclosure.params().lid,
                None => true,
            };
            let opens = through && feature.kind == FeatureKind::Pocket && feature.face == Face::Top;
            let (u0, v0) = (feature.u0.get(), feature.v0.get());
            if opens
                && feature
                    .profile
                    .regions
                    .iter()
                    .any(|r| lip.side(outline_bounds(&r.outer, u0, v0)) == LipSide::Over)
            {
                return Err(CadError::NotExported(format!(
                    "the pocket of the sketch {} over the centring lip",
                    feature.sketch
                )));
            }
        }
    }
    for feature in enclosure.features().values() {
        for region in &feature.profile.regions {
            for outline in std::iter::once(&region.outer).chain(region.holes.iter()) {
                check_outline(&feature.sketch, outline)?;
            }
        }
    }
    // the same checks as the solid of triangles, which also gives the surfaces of the others
    // (the triangles do not make a rounded or chamfered lid or floor, so the box without them
    // is the one that is checked: the shapes on its faces are the same)
    let bodies = if rimmed {
        let mut plain = enclosure.clone();
        plain.apply(Operation::SetEdging(Edging {
            top: Treatment::Sharp,
            bottom: Treatment::Sharp,
            ..*edging
        }))?;
        crate::solid::bodies(&plain, mesh)?
    } else {
        crate::solid::bodies(enclosure, mesh)?
    };
    let (mut b, mut breps) = box_solids(enclosure);
    // the bodies after the box are the placed parts, then the turned bodies and the swept ones
    let placed_map = enclosure.placed_parts();
    let placed: Vec<&crate::catalog::PartInstance> = placed_map.values().collect();
    for (at, body) in bodies.iter().enumerate().skip(1) {
        // placed parts, turned bodies and swept bodies have their exact faces; what cannot be
        // written so is written as the faceted solid of its triangles
        let exact = if !mesh.step_exact_turned {
            None
        } else if let Some(part) = placed.get(at - 1) {
            parts::part_solid(&mut b, part).map(|solid| vec![solid])
        } else {
            enclosure
                .turned()
                .values()
                .find(|t| t.spec.name == body.name)
                .and_then(|t| turned::turned_solids(&mut b, t).ok())
                .or_else(|| {
                    enclosure
                        .swept()
                        .values()
                        .find(|s| s.spec.name == body.name)
                        .and_then(|s| swept::swept_solids(&mut b, s).ok())
                })
        };
        match exact {
            Some(solids) => breps.extend(solids),
            None => breps.extend(faceted_solids(&mut b, &body.name, &body.mesh)?),
        }
    }
    Ok(finish_file(b, &breps, "enclosure"))
}

/// A prism as STEP text: the profile of a sketch raised from the plane `z0` by `height` (both in
/// nanometres) along the third axis. Every region of the profile is a solid of its own, with its
/// holes through it; the outlines are the straight lines that stand for them (a circle or an arc
/// is the polygon the profile draws), so every face is flat and the file can be read back by
/// [`crate::step_import::read_step`] to the volume of the polygons.
pub fn prism_to_step(
    name: &str,
    profile: &crate::profile::Profile,
    z0: i64,
    height: i64,
) -> Result<String, CadError> {
    if height <= 0 {
        return Err(CadError::NotPositive("the height of the prism"));
    }
    let z1 = z0
        .checked_add(height)
        .filter(|z| z.abs() < crate::LENGTH_LIMIT_NM)
        .ok_or(CadError::LengthOutOfRange(i64::MAX))?;
    let name = step_name(name);
    let mut b = Builder::default();
    let mut solids = Vec::new();
    for region in &profile.regions {
        let rings: Vec<&[crate::profile::Pt]> = std::iter::once(&region.outer)
            .chain(region.holes.iter())
            .map(|o| o.polygon())
            .collect();
        let at = |p: crate::profile::Pt, z: i64| -> P {
            (2 * i128::from(p.0), 2 * i128::from(p.1), 2 * i128::from(z))
        };
        // for each ring: the edges along the bottom, along the top and the rising ones
        let mut faces: Vec<usize> = Vec::new();
        let mut bottoms: Vec<(Vec<usize>, bool)> = Vec::new();
        let mut tops: Vec<(Vec<usize>, bool)> = Vec::new();
        let mut sides: Vec<usize> = Vec::new();
        for (k, ring) in rings.iter().enumerate() {
            let n = ring.len();
            if n < 3 {
                return Err(CadError::NotExported(
                    "an outline with fewer than three corners".into(),
                ));
            }
            let vb: Vec<usize> = ring.iter().map(|p| b.vertex(at(*p, z0))).collect();
            let vt: Vec<usize> = ring.iter().map(|p| b.vertex(at(*p, z1))).collect();
            let mut edge_bottom = Vec::new();
            let mut edge_top = Vec::new();
            let mut edge_up = Vec::new();
            for i in 0..n {
                let j = (i + 1) % n;
                if ring[i] == ring[j] {
                    return Err(CadError::NotExported(
                        "an outline with a side of no length".into(),
                    ));
                }
                edge_bottom.push(b.line_edge(vb[i], vb[j], at(ring[i], z0), at(ring[j], z0)));
                edge_top.push(b.line_edge(vt[i], vt[j], at(ring[i], z1), at(ring[j], z1)));
                edge_up.push(b.line_edge(vb[i], vt[i], at(ring[i], z0), at(ring[i], z1)));
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let loop_id = b.loop_of(&[
                    (edge_bottom[i], true),
                    (edge_up[j], true),
                    (edge_top[i], false),
                    (edge_up[i], false),
                ]);
                let bound = b.add(format!("FACE_OUTER_BOUND('',#{loop_id},.T.)"));
                let (dx, dy) = (
                    (ring[j].0 - ring[i].0) as f64,
                    (ring[j].1 - ring[i].1) as f64,
                );
                let length = (dx * dx + dy * dy).sqrt();
                let (ux, uy) = (dx / length, dy / length);
                let placement = b.axis_f(at(ring[i], z0), (uy, -ux, 0.0), (ux, uy, 0.0));
                let plane = b.add(format!("PLANE('',#{placement})"));
                sides.push(b.add(format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)")));
            }
            bottoms.push((edge_bottom, k == 0));
            tops.push((edge_top, k == 0));
        }
        // the floor looks down and walks every ring backwards; the roof looks up and walks them as they are
        for (rings_edges, up) in [(&bottoms, false), (&tops, true)] {
            let mut bounds = Vec::new();
            for (edges, outer) in rings_edges {
                let walk: Vec<(usize, bool)> = if up {
                    edges.iter().map(|e| (*e, true)).collect()
                } else {
                    edges.iter().rev().map(|e| (*e, false)).collect()
                };
                let loop_id = b.loop_of(&walk);
                bounds.push(b.add(format!(
                    "{}('',#{loop_id},.T.)",
                    if *outer {
                        "FACE_OUTER_BOUND"
                    } else {
                        "FACE_BOUND"
                    }
                )));
            }
            let z = if up { z1 } else { z0 };
            let placement = b.axis(
                at(rings[0][0], z),
                (0, 0, if up { 1 } else { -1 }),
                (1, 0, 0),
            );
            let plane = b.add(format!("PLANE('',#{placement})"));
            let list: Vec<String> = bounds.iter().map(|i| format!("#{i}")).collect();
            faces.push(b.add(format!(
                "ADVANCED_FACE('',({}),#{plane},.T.)",
                list.join(",")
            )));
        }
        faces.extend(sides);
        let list: Vec<String> = faces.iter().map(|i| format!("#{i}")).collect();
        let shell = b.add(format!("CLOSED_SHELL('',({}))", list.join(",")));
        solids.push(b.add(format!("MANIFOLD_SOLID_BREP('{name}',#{shell})")));
    }
    if solids.is_empty() {
        return Err(CadError::NotExported("a profile with no outline".into()));
    }
    Ok(finish_file(b, &solids, &name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enclosure::{EnclosureParams, Hole, Operation};
    use crate::Length;
    use eh3d_container::ObjectId;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn enclosure(holes: &[(Face, i64, i64, i64)]) -> Enclosure {
        let mut e = Enclosure::new(EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(3),
            min_web: mm(2),
        })
        .unwrap();
        for (i, (face, u, v, d)) in holes.iter().enumerate() {
            e.apply(Operation::AddHole {
                id: ObjectId::from_parts(1_700_000_000_000, i as u16 + 1, i as u64 + 7).unwrap(),
                hole: Hole {
                    name: format!("h{i}"),
                    face: *face,
                    u: mm(*u),
                    v: mm(*v),
                    diameter: mm(*d),
                    style: crate::enclosure::HoleStyle::Plain,
                },
            })
            .unwrap();
        }
        e
    }

    fn count(text: &str, word: &str) -> usize {
        text.lines()
            .filter(|l| l.split_once('=').is_some_and(|(_, b)| b.starts_with(word)))
            .count()
    }

    #[test]
    fn reals_are_exact() {
        assert_eq!(real2(0), "0.");
        assert_eq!(real2(2_000_000), "1.");
        assert_eq!(real2(3_000_000), "1.5");
        assert_eq!(real2(-3_000_000), "-1.5");
        assert_eq!(real2(1), "0.0000005");
        assert_eq!(real2(2), "0.000001");
        assert_eq!(real2(-2_000_002), "-1.000001");
    }

    #[test]
    fn the_file_has_a_header_a_data_section_and_an_end() {
        let text = to_step(&enclosure(&[]));
        assert!(text.starts_with("ISO-10303-21;\nHEADER;\n"));
        assert!(text.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
        assert_eq!(text.matches("DATA;").count(), 1);
        assert!(text.contains("FILE_SCHEMA(('AUTOMOTIVE_DESIGN"));
    }

    #[test]
    fn a_box_without_holes_has_twelve_faces_and_one_void() {
        let text = to_step(&enclosure(&[]));
        assert_eq!(count(&text, "ADVANCED_FACE"), 12);
        assert_eq!(count(&text, "PLANE"), 12);
        assert_eq!(count(&text, "EDGE_CURVE"), 24);
        assert_eq!(count(&text, "VERTEX_POINT"), 16);
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 1);
        assert_eq!(count(&text, "ORIENTED_CLOSED_SHELL"), 1);
        assert_eq!(count(&text, "CLOSED_SHELL"), 2);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 0);
        assert_eq!(count(&text, "FACE_BOUND"), 0);
    }

    #[test]
    fn each_hole_adds_a_cylinder_a_face_and_two_circles() {
        let holes = [
            (Face::Front, 20, 15, 8),
            (Face::Front, 60, 15, 8),
            (Face::Top, 30, 30, 10),
            (Face::Left, 30, 15, 6),
        ];
        let text = to_step(&enclosure(&holes));
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 4);
        assert_eq!(count(&text, "CIRCLE"), 8);
        // the circles are closed edges: the same vertex at both ends
        let closed = text
            .lines()
            .filter(|l| {
                let Some((_, body)) = l.split_once("EDGE_CURVE('',#") else {
                    return false;
                };
                let mut ids = body.split(',');
                let a = ids.next().unwrap_or("");
                ids.next().is_some_and(|b| b.trim_start_matches('#') == a)
            })
            .count();
        assert_eq!(closed, 8);
        // each circle is a bound of a planar face and of a cylinder: 8 holes bounds on planes,
        // 4 cylinders with two bounds each (one outer bound, one more)
        assert_eq!(count(&text, "FACE_BOUND"), 8 + 4);
        assert_eq!(count(&text, "FACE_OUTER_BOUND"), 12 + 4);
    }

    #[test]
    fn every_reference_points_to_an_entity_made_before_it() {
        let text = to_step(&enclosure(&[
            (Face::Back, 40, 10, 7),
            (Face::Bottom, 50, 30, 12),
        ]));
        let data = text.split("DATA;\n").nth(1).unwrap();
        let mut defined = 0usize;
        for line in data.lines().take_while(|l| *l != "ENDSEC;") {
            let (id, body) = line.split_once('=').unwrap();
            let id: usize = id.trim_start_matches('#').parse().unwrap();
            assert_eq!(id, defined + 1, "numbered in order");
            let mut rest = body;
            while let Some(i) = rest.find('#') {
                let digits: String = rest[i + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                let target: usize = digits.parse().unwrap();
                assert!(target <= defined, "{line} refers to a later entity");
                rest = &rest[i + 1..];
            }
            assert!(line.ends_with(';'));
            defined = id;
        }
        assert!(defined > 100);
    }

    /// The entities of a file by their number.
    fn by_number(text: &str) -> BTreeMap<usize, &str> {
        text.lines()
            .filter_map(|l| l.strip_prefix('#')?.split_once('='))
            .filter_map(|(id, body)| Some((id.parse().ok()?, body.strip_suffix(';')?)))
            .collect()
    }

    /// The numbers an entity refers to, in order.
    fn references(body: &str) -> Vec<usize> {
        body.split('#')
            .skip(1)
            .filter_map(|part| {
                let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().ok()
            })
            .collect()
    }

    /// Each shell of a file: every edge is walked once each way by the faces of the shell.
    fn assert_every_edge_once_each_way(text: &str) {
        let map = by_number(text);
        let against = |body: &str| body.ends_with(".F.)");
        let mut shells = 0;
        for shell in map.values().filter(|b| b.starts_with("CLOSED_SHELL")) {
            shells += 1;
            let mut ways: BTreeMap<usize, Vec<bool>> = BTreeMap::new();
            for face in references(shell) {
                let named = references(map[&face]);
                // the last number of a face is its surface
                for bound in &named[..named.len() - 1] {
                    let turned = against(map[bound]);
                    let edges = references(map[&references(map[bound])[0]]);
                    for oriented in edges {
                        let edge = references(map[&oriented])[0];
                        ways.entry(edge)
                            .or_default()
                            .push(against(map[&oriented]) != turned);
                    }
                }
            }
            for (edge, mut seen) in ways {
                seen.sort_unstable();
                assert_eq!(seen, vec![false, true], "edge #{edge}");
            }
        }
        assert!(shells > 0);
    }

    #[test]
    fn a_hole_joins_the_cavity_and_the_outside_in_one_closed_shell() {
        let mut e = enclosure(&[(Face::Front, 20, 15, 8), (Face::Top, 30, 30, 10)]);
        add_post(&mut e, 1, a_post("p", 60, 40));
        let text = to_step(&e);
        assert_eq!(count(&text, "CLOSED_SHELL"), 1);
        assert_eq!(count(&text, "MANIFOLD_SOLID_BREP"), 1);
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 0);
        assert_every_edge_once_each_way(&text);
        let mut posts_only = enclosure(&[]);
        add_post(&mut posts_only, 1, a_post("p", 60, 40));
        let text = to_step(&posts_only);
        assert_eq!(count(&text, "CLOSED_SHELL"), 2);
        assert_every_edge_once_each_way(&text);
    }

    #[test]
    fn the_same_model_gives_the_same_text_whatever_the_order_of_the_operations() {
        let a = to_step(&enclosure(&[
            (Face::Front, 20, 15, 8),
            (Face::Top, 30, 30, 10),
        ]));
        let b = to_step(&enclosure(&[
            (Face::Front, 20, 15, 8),
            (Face::Top, 30, 30, 10),
        ]));
        assert_eq!(a, b);
        let c = to_step(&enclosure(&[(Face::Front, 20, 15, 9)]));
        assert_ne!(a, c);
    }

    #[test]
    fn the_outer_size_is_in_the_corner_points() {
        let text = to_step(&enclosure(&[]));
        // outer size 104 x 64 x 35 mm, inner space from (2, 2, 2) to (102, 62, 32)
        assert!(text.contains("CARTESIAN_POINT('',(104.,64.,35.))"));
        assert!(text.contains("CARTESIAN_POINT('',(2.,2.,2.))"));
        assert!(text.contains("CARTESIAN_POINT('',(102.,62.,32.))"));
    }

    #[test]
    fn a_shape_that_the_file_does_not_draw_is_refused_instead_of_left_out() {
        let plain = enclosure(&[(Face::Front, 20, 15, 8)]);
        assert_eq!(export_step(&plain).unwrap(), to_step(&plain));
        // the corner where a treated vertical edge meets a treated lid is not defined
        for edging in [
            crate::enclosure::Edging {
                vertical: crate::enclosure::Treatment::Round(mm(2)),
                top: crate::enclosure::Treatment::Round(mm(2)),
                ..crate::enclosure::Edging::default()
            },
            crate::enclosure::Edging {
                vertical: crate::enclosure::Treatment::Chamfer(mm(2)),
                bottom: crate::enclosure::Treatment::Chamfer(mm(2)),
                ..crate::enclosure::Edging::default()
            },
        ] {
            let mut rounded = enclosure(&[]);
            rounded.apply(Operation::SetEdging(edging)).unwrap();
            let err = export_step(&rounded).unwrap_err();
            assert_eq!(err.code(), "PHOENIX-CAD-022");
        }
    }

    #[test]
    fn treated_edges_of_the_lid_and_the_floor_are_drawn_with_their_faces() {
        use crate::enclosure::{Edging, Treatment};
        // the treatment of the lid, of the floor, the strips, the cylinders, the ellipses where
        // two round strips meet and the planes (the six faces of the inner space and the sides
        // and the lid and floor are planes, and so is each chamfered strip)
        let cases = [
            (Treatment::Round(mm(2)), Treatment::Sharp, 4, 4, 4, 12),
            (Treatment::Sharp, Treatment::Round(mm(2)), 4, 4, 4, 12),
            (
                Treatment::Round(mm(2)),
                Treatment::Round(mm(2)),
                8,
                8,
                8,
                12,
            ),
            (Treatment::Chamfer(mm(3)), Treatment::Sharp, 4, 0, 0, 16),
            (
                Treatment::Chamfer(mm(3)),
                Treatment::Chamfer(mm(3)),
                8,
                0,
                0,
                20,
            ),
            (
                Treatment::Round(mm(2)),
                Treatment::Chamfer(mm(3)),
                8,
                4,
                4,
                16,
            ),
        ];
        for (top, bottom, strips, cylinders, ellipses, planes) in cases {
            let mut e = enclosure(&[(Face::Front, 20, 15, 8), (Face::Top, 30, 30, 10)]);
            e.apply(Operation::SetEdging(Edging {
                top,
                bottom,
                ..Edging::default()
            }))
            .unwrap();
            let text = export_step(&e).unwrap();
            // the box has twelve faces and two holes add one each
            assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 2 + strips, "{top:?}");
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 2 + cylinders);
            assert_eq!(count(&text, "ELLIPSE"), ellipses);
            assert_eq!(count(&text, "PLANE"), planes, "{top:?} {bottom:?}");
            assert_every_edge_once_each_way(&text);
            assert_references_in_order(&text);
        }
    }

    #[test]
    fn a_treated_lid_and_floor_with_no_shapes_in_the_way_give_the_same_text_every_time() {
        use crate::enclosure::{Edging, Treatment};
        let mut e = enclosure(&[]);
        e.apply(Operation::SetEdging(Edging {
            top: Treatment::Round(mm(2)),
            bottom: Treatment::Chamfer(mm(2)),
            ..Edging::default()
        }))
        .unwrap();
        assert_eq!(export_step(&e).unwrap(), export_step(&e).unwrap());
    }

    fn styled(face: Face, u: i64, v: i64, d: i64, style: HoleStyle) -> Enclosure {
        let mut e = enclosure(&[]);
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole: Hole {
                name: "h".into(),
                face,
                u: mm(u),
                v: mm(v),
                diameter: mm(d),
                style,
            },
        })
        .unwrap();
        e
    }

    #[test]
    fn each_style_of_hole_has_its_faces_and_walks_every_edge_once_each_way() {
        // the style, the faces beside the twelve of the box, the cylinders and the cones
        let cases = [
            (
                HoleStyle::Countersunk {
                    head_diameter: mm(7),
                },
                2,
                1,
                1,
            ),
            (
                HoleStyle::Counterbored {
                    head_diameter: mm(8),
                    depth: mm(1),
                },
                3,
                2,
                0,
            ),
            (HoleStyle::Rectangular { height: mm(6) }, 4, 0, 0),
            (
                HoleStyle::Oval {
                    length: mm(12),
                    vertical: false,
                },
                4,
                2,
                0,
            ),
            (
                HoleStyle::Oval {
                    length: mm(12),
                    vertical: true,
                },
                4,
                2,
                0,
            ),
            // a slot as long as it is wide is a round hole
            (
                HoleStyle::Oval {
                    length: mm(4),
                    vertical: false,
                },
                1,
                1,
                0,
            ),
        ];
        for (style, faces, cylinders, cones) in cases {
            for face in [
                Face::Front,
                Face::Back,
                Face::Left,
                Face::Right,
                Face::Top,
                Face::Bottom,
            ] {
                let e = styled(face, 30, 16, 4, style);
                let text = export_step(&e).unwrap();
                assert_eq!(
                    count(&text, "ADVANCED_FACE"),
                    12 + faces,
                    "{style:?} {face:?}"
                );
                assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), cylinders, "{style:?}");
                assert_eq!(count(&text, "CONICAL_SURFACE"), cones, "{style:?}");
                assert_every_edge_once_each_way(&text);
                assert_references_in_order(&text);
            }
        }
    }

    #[test]
    fn rounded_and_chamfered_vertical_edges_are_drawn_with_their_faces() {
        use crate::enclosure::{Edging, Treatment};
        for (treatment, cylinders, planes) in [
            (Treatment::Round(mm(5)), 4, 12),
            (Treatment::Chamfer(mm(3)), 0, 16),
        ] {
            let mut e = enclosure(&[]);
            e.apply(Operation::SetEdging(Edging {
                vertical: treatment,
                ..Edging::default()
            }))
            .unwrap();
            let text = export_step(&e).unwrap();
            // the floor, the lid and eight sides outside; the six faces of the inner space
            assert_eq!(count(&text, "ADVANCED_FACE"), 10 + 6);
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), cylinders);
            assert_eq!(count(&text, "PLANE"), planes);
            assert_eq!(count(&text, "BREP_WITH_VOIDS"), 1);
            assert_every_edge_once_each_way(&text);
            assert_references_in_order(&text);
        }
    }

    use crate::mount::{Base, BoreKind, Lid, LidFixing, Lip, Post};

    fn a_post(name: &str, x: i64, y: i64) -> Post {
        Post {
            name: name.into(),
            board_hole: None,
            x: mm(x),
            y: mm(y),
            outer_diameter: mm(8),
            height: mm(6),
            kind: BoreKind::Insert,
            bore_diameter: Length::new(4_200_000).unwrap(),
            bore_depth: mm(5),
            base: None,
        }
    }

    fn add_post(e: &mut Enclosure, n: u64, p: Post) {
        e.apply(Operation::AddPost {
            id: ObjectId::from_parts(1_700_000_000_000, n as u16, n + 40).unwrap(),
            post: p,
        })
        .unwrap();
    }

    fn a_lid(style: HoleStyle, lip: Option<Lip>) -> Lid {
        Lid {
            fixing: LidFixing::Auto { inset: mm(6) },
            screw: "M3".into(),
            hole_diameter: Length::new(3_400_000).unwrap(),
            style,
            clearance: Length::new(200_000).unwrap(),
            lip,
        }
    }

    /// Every entity is numbered in order and refers only to earlier ones.
    fn assert_references_in_order(text: &str) {
        let data = text.split("DATA;\n").nth(1).unwrap();
        let mut defined = 0usize;
        for line in data.lines().take_while(|l| *l != "ENDSEC;") {
            let (id, body) = line.split_once('=').unwrap();
            let id: usize = id.trim_start_matches('#').parse().unwrap();
            assert_eq!(id, defined + 1, "numbered in order");
            let mut rest = body;
            while let Some(i) = rest.find('#') {
                let digits: String = rest[i + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                let target: usize = digits.parse().unwrap();
                assert!(target <= defined, "{line} refers to a later entity");
                rest = &rest[i + 1..];
            }
            defined = id;
        }
    }

    #[test]
    fn a_post_closes_the_void_with_four_faces_two_cylinders_and_four_circles() {
        let mut e = enclosure(&[]);
        add_post(&mut e, 1, a_post("p", 25, 15));
        let text = to_step(&e);
        // the box has 12 faces; the post adds its wall, its top ring, the wall of its bore and
        // the bottom of its bore
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 2);
        assert_eq!(count(&text, "PLANE"), 12 + 2);
        // four circles, each a closed edge with its own vertex
        assert_eq!(count(&text, "CIRCLE"), 4);
        assert_eq!(count(&text, "EDGE_CURVE"), 24 + 4);
        assert_eq!(count(&text, "VERTEX_POINT"), 16 + 4);
        // the foot of the post is a bound of the floor; the wall, the ring and the wall of the
        // bore each have one more; the four faces of the post have an outer bound each
        assert_eq!(count(&text, "FACE_BOUND"), 4);
        assert_eq!(count(&text, "FACE_OUTER_BOUND"), 12 + 4);
        assert_eq!(count(&text, "CLOSED_SHELL"), 2);
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 1);
        // the centre of the post is at 2 + 25 and 2 + 15 mm; the floor is 2 mm thick, the post 6 mm
        // high and the bore 5 mm deep, so its bottom is 3 mm above the bottom of the box
        assert!(text.contains("CARTESIAN_POINT('',(27.,17.,2.))"));
        assert!(text.contains("CARTESIAN_POINT('',(27.,17.,8.))"));
        assert!(text.contains("CARTESIAN_POINT('',(27.,17.,3.))"));
        // the radii: 4 mm for the post, 2.1 mm for the bore
        let radii: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("CYLINDRICAL_SURFACE"))
            .map(|l| l.rsplit(',').next().unwrap_or(""))
            .collect();
        assert_eq!(radii, vec!["4.);", "2.1);"]);
        assert_references_in_order(&text);
    }

    #[test]
    fn each_post_adds_its_own_faces_and_the_text_does_not_depend_on_the_order() {
        let build = |order: [u64; 3]| {
            let mut e = enclosure(&[(Face::Front, 20, 15, 8)]);
            for n in order {
                add_post(&mut e, n, a_post(&format!("p{n}"), 20 * n as i64, 40));
            }
            e
        };
        let a = to_step(&build([1, 2, 3]));
        let b = to_step(&build([3, 1, 2]));
        assert_eq!(a, b);
        // the hole of the front adds one face and one cylinder
        assert_eq!(count(&a, "ADVANCED_FACE"), 12 + 1 + 3 * 4);
        assert_eq!(count(&a, "CYLINDRICAL_SURFACE"), 1 + 3 * 2);
        assert_references_in_order(&a);
    }

    #[test]
    fn the_foot_of_a_post_is_a_cone() {
        let mut footed = enclosure(&[]);
        let mut p = a_post("p", 25, 15);
        p.base = Some(Base {
            diameter: mm(12),
            height: mm(2),
        });
        add_post(&mut footed, 1, p);
        let text = export_step(&footed).unwrap();
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 5);
        assert_eq!(count(&text, "CONICAL_SURFACE"), 1);
        assert_eq!(count(&text, "CIRCLE"), 5);
        assert_every_edge_once_each_way(&text);
        assert_references_in_order(&text);
    }

    fn a_lip() -> Lip {
        Lip {
            thickness: Length::new(1_200_000).unwrap(),
            depth: mm(3),
        }
    }

    #[test]
    fn the_centring_lip_splits_the_ceiling_and_its_holes_stay_inside_it() {
        let mut lipped = enclosure(&[]);
        lipped
            .apply(Operation::SetLid(Some(a_lid(
                HoleStyle::Plain,
                Some(a_lip()),
            ))))
            .unwrap();
        let text = export_step(&lipped).unwrap();
        // the box, four holes, the eight walls of the lip, its lower side and the ceiling inside
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4 + 8 + 2);
        assert_every_edge_once_each_way(&text);
        assert_references_in_order(&text);
    }

    #[test]
    fn the_holes_of_the_lid_are_drawn_with_their_recesses() {
        let mut plain = enclosure(&[]);
        plain
            .apply(Operation::SetLid(Some(a_lid(HoleStyle::Plain, None))))
            .unwrap();
        let text = export_step(&plain).unwrap();
        // the four corner holes, each a cylinder with its face
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 4);
        assert!(text.contains("CARTESIAN_POINT('',(8.,8.,35.))"));
        assert_references_in_order(&text);
        let mut sunk = enclosure(&[]);
        let head = HoleStyle::Countersunk {
            head_diameter: Length::new(6_300_000).unwrap(),
        };
        sunk.apply(Operation::SetLid(Some(a_lid(head, None))))
            .unwrap();
        let text = export_step(&sunk).unwrap();
        assert_eq!(count(&text, "CONICAL_SURFACE"), 4);
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 8);
        assert_every_edge_once_each_way(&text);
    }

    fn catalog_part(kind: &str) -> crate::catalog::Part {
        use crate::catalog::{Head, Part, Shape};
        let um = |v: i64| Length::from_um(v).unwrap();
        match kind {
            "tube" => Part {
                name: "tube-20x20".into(),
                material: "aluminium".into(),
                shape: Shape::Profile {
                    width: um(20_000),
                    height: um(20_000),
                    wall: um(1_500),
                    default_cut: um(300_000),
                    max_cut: um(2_000_000),
                },
            },
            "bolt" => Part {
                name: "bolt".into(),
                material: "steel".into(),
                shape: Shape::Screw {
                    metric: "M3".into(),
                    diameter: um(3_000),
                    length: um(10_000),
                    head: Head::Cylinder,
                    head_diameter: um(5_500),
                    head_height: um(3_000),
                },
            },
            "flat" => Part {
                name: "flat".into(),
                material: "steel".into(),
                shape: Shape::Screw {
                    metric: "M3".into(),
                    diameter: um(3_000),
                    length: um(8_000),
                    head: Head::Countersunk,
                    head_diameter: um(6_000),
                    head_height: um(1_700),
                },
            },
            "hex" => Part {
                name: "hex".into(),
                material: "stainless".into(),
                shape: Shape::Screw {
                    metric: "M4".into(),
                    diameter: um(4_000),
                    length: um(16_000),
                    head: Head::Hex,
                    head_diameter: um(7_000),
                    head_height: um(2_800),
                },
            },
            _ => Part {
                name: "angle-30".into(),
                material: "aluminium".into(),
                shape: Shape::Bracket {
                    leg_a: um(30_000),
                    leg_b: um(30_000),
                    width: um(20_000),
                    thickness: um(3_000),
                    hole_diameter: um(4_500),
                },
            },
        }
    }

    fn place(
        e: &mut Enclosure,
        n: u64,
        kind: &str,
        at: [i64; 3],
        axis: crate::catalog::Axis,
        roll: u8,
        cut: Option<i64>,
    ) {
        use crate::catalog::{Orientation, PartInstance};
        e.apply(Operation::AddPart {
            id: ObjectId::from_parts(1_700_000_000_000, n as u16, n).unwrap(),
            part: PartInstance {
                name: format!("piece {n}"),
                library: "lib".into(),
                part: catalog_part(kind),
                at: at.map(mm),
                orientation: Orientation { axis, roll },
                cut: cut.map(mm),
            },
        })
        .unwrap();
    }

    // ---- extrusions, pockets, fins, parts and bodies ----

    use crate::sketch::{Sketch, SketchPlane};

    fn read_back(text: &str) -> Vec<(String, crate::mesh::Mesh)> {
        // the tests run unoptimised and beside other builds: the time limit is not what they check
        let mut settings = Settings::defaults().mesh;
        settings.read_max_ms = 600_000;
        let limits = crate::step_import::StepLimits::from_settings(&settings);
        let bodies = crate::step_import::read_step(text, &limits).unwrap();
        bodies
            .into_iter()
            .map(|b| {
                b.mesh.check_closed().unwrap();
                (b.name, b.mesh)
            })
            .collect()
    }

    fn numbers(body: &str) -> Vec<f64> {
        body.rsplit_once("',(")
            .and_then(|(_, rest)| rest.split_once(')'))
            .map_or_else(Vec::new, |(list, _)| {
                list.split(',').filter_map(|n| n.parse().ok()).collect()
            })
    }

    /// Every flat face with straight sides: its outer bound goes counter-clockwise about the
    /// normal of the face and its other bounds clockwise. Returns the faces looked at.
    fn assert_flat_faces_turn_their_way(text: &str) -> usize {
        let map = by_number(text);
        let mut looked = 0;
        for face in map.values().filter(|b| b.starts_with("ADVANCED_FACE")) {
            let named = references(face);
            let surface = map[named.last().unwrap()];
            if !surface.starts_with("PLANE") {
                continue;
            }
            let placement = map[&references(surface)[0]];
            let axis = numbers(map[&references(placement)[1]]);
            let sense = if face.ends_with(".T.)") { 1.0 } else { -1.0 };
            for bound in &named[..named.len() - 1] {
                let bound = map[bound];
                let mut corners: Vec<Vec<f64>> = Vec::new();
                let mut straight = true;
                for oriented in references(map[&references(bound)[0]]) {
                    let oriented = map[&oriented];
                    let edge = map[&references(oriented)[0]];
                    let ends = references(edge);
                    straight &= map[&ends[2]].starts_with("LINE");
                    let start = usize::from(oriented.ends_with(".F.)"));
                    corners.push(numbers(map[&references(map[&ends[start]])[0]]));
                }
                if !straight {
                    continue;
                }
                if bound.ends_with(".F.)") {
                    corners.reverse();
                }
                let mut normal = [0.0f64; 3];
                for i in 0..corners.len() {
                    let (a, b) = (&corners[i], &corners[(i + 1) % corners.len()]);
                    normal[0] += a[1] * b[2] - a[2] * b[1];
                    normal[1] += a[2] * b[0] - a[0] * b[2];
                    normal[2] += a[0] * b[1] - a[1] * b[0];
                }
                let way = sense * (0..3).map(|k| normal[k] * axis[k]).sum::<f64>();
                let outer = bound.starts_with("FACE_OUTER_BOUND");
                assert_eq!(way > 0.0, outer, "{face}: {bound}");
                looked += 1;
            }
        }
        looked
    }

    /// The senses of the faces on cylinders, those that look out first and those that look in
    /// second.
    fn cylinder_senses(text: &str) -> (usize, usize) {
        let map = by_number(text);
        let mut out = (0, 0);
        for face in map.values().filter(|b| b.starts_with("ADVANCED_FACE")) {
            let surface = map[references(face).last().unwrap()];
            if surface.starts_with("CYLINDRICAL_SURFACE") {
                if face.ends_with(".T.)") {
                    out.0 += 1;
                } else {
                    out.1 += 1;
                }
            }
        }
        out
    }

    fn with_sketch(sketch: Sketch, kind: FeatureKind, depth: Option<i64>) -> Enclosure {
        let name = sketch.name().to_string();
        let mut e = enclosure(&[]);
        e.set_sketches(vec![sketch], None);
        let id = ObjectId::from_parts(1_700_000_000_000, 40, 41).unwrap();
        e.apply(match kind {
            FeatureKind::Extrude => Operation::Extrude {
                id,
                sketch: name,
                height: mm(depth.unwrap()),
                outlines: Vec::new(),
                taper: crate::units::Angle::ZERO,
            },
            FeatureKind::Pocket => Operation::Pocket {
                id,
                sketch: name,
                depth: depth.map(mm),
                outlines: Vec::new(),
                taper: crate::units::Angle::ZERO,
            },
        })
        .unwrap();
        e
    }

    #[test]
    fn an_extrusion_of_one_outline_of_two_raises_only_that_one() {
        let mut k = on_lid("two");
        let small = k.add_rectangle((mm(0), mm(0)), (mm(10), mm(5))).unwrap();
        let big = k.add_rectangle((mm(20), mm(0)), (mm(40), mm(10))).unwrap();
        let mut e = enclosure(&[]);
        e.set_sketches(vec![k], None);
        let bare = crate::solid::enclosure_volume_nm3(&e).unwrap();
        let id = ObjectId::from_parts(1_700_000_000_000, 40, 41).unwrap();
        let step = |outlines| Operation::Extrude {
            id,
            sketch: "two".to_string(),
            height: mm(2),
            outlines,
            taper: crate::units::Angle::ZERO,
        };
        // a point draws no outline, and the refused step leaves the box as it was
        assert!(e.apply(step(vec![crate::sketch::ElementId(1)])).is_err());
        assert!(e.features().is_empty());
        for (line, area) in [(small.lines[2], 50.0), (big.lines[0], 200.0)] {
            let undo = e.apply(step(vec![line])).unwrap();
            let added = crate::solid::enclosure_volume_nm3(&e).unwrap() - bare;
            assert!((added / 1.0e18 - area * 2.0).abs() < 1e-6, "{added}");
            assert_flat_model(&e, 1);
            // taking the step away and putting it back keeps the outlines
            let redo = e.apply(undo).unwrap();
            assert_eq!(redo, step(vec![line]));
        }
    }

    fn on_lid(name: &str) -> Sketch {
        let plane = SketchPlane {
            u0: mm(20),
            v0: mm(20),
            ..SketchPlane::on_face(Face::Top)
        };
        Sketch::new(name, plane).unwrap()
    }

    /// A rectangle of 40 by 25 mm with a rectangle of 10 by 5 mm in it.
    fn frame_sketch() -> Sketch {
        let mut k = on_lid("frame");
        k.add_rectangle((mm(0), mm(0)), (mm(40), mm(25))).unwrap();
        k.add_rectangle((mm(10), mm(10)), (mm(20), mm(15))).unwrap();
        k
    }

    /// A shape of 20 by 10 mm whose right side is a half circle that bulges out and whose left
    /// side is one that goes in, so its area is 200 mm2.
    fn arcs_sketch() -> Sketch {
        let mut k = on_lid("arcs");
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(20), mm(0)).unwrap();
        let c = k.add_point(mm(20), mm(10)).unwrap();
        let d = k.add_point(mm(0), mm(10)).unwrap();
        let right = k.add_point(mm(20), mm(5)).unwrap();
        let left = k.add_point(mm(0), mm(5)).unwrap();
        k.add_line(a, b).unwrap();
        k.add_arc(right, b, c).unwrap();
        k.add_line(c, d).unwrap();
        k.add_arc(left, a, d).unwrap();
        k
    }

    fn assert_flat_model(e: &Enclosure, solids: usize) -> String {
        let text = export_step(e).unwrap();
        assert_eq!(text, to_step(e));
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        assert!(assert_flat_faces_turn_their_way(&text) > 12);
        let bodies = read_back(&text);
        assert_eq!(bodies.len(), solids);
        let volume: f64 = bodies.iter().map(|b| b.1.volume_nm3()).sum();
        let expected = crate::solid::enclosure_volume_nm3(e).unwrap();
        assert!(
            (volume - expected).abs() < 1.0e-9 * expected,
            "{volume} {expected}"
        );
        text
    }

    #[test]
    fn an_extrusion_with_a_hole_is_part_of_the_box_with_its_exact_volume() {
        let e = with_sketch(frame_sketch(), FeatureKind::Extrude, Some(5));
        let text = assert_flat_model(&e, 1);
        // 12 faces of the box, 4 walls outside, 4 inside, the cap and the piece in the hole
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4 + 4 + 1 + 1);
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 1);
    }

    #[test]
    fn a_pocket_with_an_island_stops_at_its_floor_and_a_through_one_leaves_a_loose_solid() {
        let blind = with_sketch(frame_sketch(), FeatureKind::Pocket, Some(1));
        let text = assert_flat_model(&blind, 1);
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4 + 4 + 1 + 1);
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 1);

        let through = with_sketch(frame_sketch(), FeatureKind::Pocket, None);
        let text = assert_flat_model(&through, 2);
        // the walls of the opening join the inside and the outside; the island stands alone
        assert_eq!(count(&text, "BREP_WITH_VOIDS"), 0);
        assert_eq!(count(&text, "MANIFOLD_SOLID_BREP"), 2);
        assert!(text.contains("MANIFOLD_SOLID_BREP('island',"));
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 4 + 6);
    }

    #[test]
    fn the_arcs_of_a_sketch_are_cylinders_that_look_away_from_the_material() {
        for (kind, depth, solids) in [
            (FeatureKind::Extrude, Some(4), 1),
            (FeatureKind::Pocket, Some(2), 1),
            (FeatureKind::Pocket, None, 1),
        ] {
            let e = with_sketch(arcs_sketch(), kind, depth);
            let text = export_step(&e).unwrap();
            assert_references_in_order(&text);
            assert_every_edge_once_each_way(&text);
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 2, "{kind:?} {depth:?}");
            // one half circle of each kind, whether the material is raised or taken away
            assert_eq!(cylinder_senses(&text), (1, 1), "{kind:?} {depth:?}");
            let bodies = read_back(&text);
            assert_eq!(bodies.len(), solids);
            let expected = crate::solid::enclosure_volume_nm3(&e).unwrap();
            let volume = bodies[0].1.volume_nm3();
            assert!(
                (volume - expected).abs() < 1.0e-3 * expected,
                "{kind:?} {depth:?} {volume} {expected}"
            );
        }
    }

    #[test]
    fn a_round_extrusion_looks_out_and_a_round_pocket_looks_in() {
        let round = || {
            let mut k = on_lid("round");
            let c = k.add_point(mm(10), mm(10)).unwrap();
            k.add_circle(c, mm(4)).unwrap();
            k
        };
        let boss = export_step(&with_sketch(round(), FeatureKind::Extrude, Some(3))).unwrap();
        assert_eq!(cylinder_senses(&boss), (1, 0));
        assert_every_edge_once_each_way(&boss);
        let sunk = export_step(&with_sketch(round(), FeatureKind::Pocket, Some(1))).unwrap();
        assert_eq!(cylinder_senses(&sunk), (0, 1));
        assert_every_edge_once_each_way(&sunk);
        assert!(boss.contains(",4.)"), "the radius is exact");
    }

    #[test]
    fn placed_parts_are_further_solids_with_the_volume_of_their_triangles() {
        use crate::catalog::Axis;
        let mut e = enclosure(&[]);
        for (n, kind) in ["tube", "bolt", "flat", "hex", "angle"].iter().enumerate() {
            let at = [150 + 60 * n as i64, 0, 0];
            // only a profile is cut to a length
            let cut = (*kind == "tube").then_some(40);
            place(&mut e, n as u64 + 1, kind, at, Axis::PlusZ, 0, cut);
        }
        let mesh = Settings::defaults().mesh;
        let text = export_step_with(&e, &mesh).unwrap();
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        assert!(assert_flat_faces_turn_their_way(&text) > 30);
        let read = read_back(&text);
        let made = crate::solid::bodies(&e, &mesh).unwrap();
        assert!(read.len() >= made.len(), "{} {}", read.len(), made.len());
        let volume: f64 = read.iter().map(|b| b.1.volume_nm3()).sum();
        let expected: f64 = made.iter().map(|b| b.mesh.volume_nm3()).sum();
        // the parts have round faces that the reader cuts into straight pieces inside the circle
        assert!(
            (volume - expected).abs() < 2.0e-4 * expected,
            "{volume} {expected}"
        );
        // with the setting at 0 every part is the faceted solid of its triangles
        let mut faceted = mesh;
        faceted.step_exact_turned = false;
        let rough = export_step_with(&e, &faceted).unwrap();
        let volume: f64 = read_back(&rough).iter().map(|b| b.1.volume_nm3()).sum();
        assert!((volume - expected).abs() < 1.0e-6 * expected);
        assert!(count(&rough, "ADVANCED_FACE") > 10 * count(&text, "ADVANCED_FACE"));
        assert!(text.contains("MANIFOLD_SOLID_BREP('piece_1',"), "named");
        // the box alone has none of them
        assert_eq!(count(&to_step(&e), "MANIFOLD_SOLID_BREP"), 0);
        assert_eq!(text, export_step_with(&e, &mesh).unwrap());
    }

    #[test]
    fn a_placed_part_has_its_exact_faces_turned_any_of_the_24_ways() {
        use crate::catalog::Orientation;
        let mesh = Settings::defaults().mesh;
        // the faces of each part besides the twelve of the box
        for (kind, faces) in [
            ("tube", 10),
            ("bolt", 5),
            ("flat", 4),
            ("hex", 10),
            ("angle", 10),
        ] {
            let many = matches!(kind, "tube" | "angle");
            for (i, o) in Orientation::all().into_iter().enumerate() {
                if !many && i % 7 != 0 {
                    continue;
                }
                let mut e = enclosure(&[]);
                let cut = (kind == "tube").then_some(40);
                place(&mut e, 1, kind, [150, 20, 10], o.axis, o.roll, cut);
                let text = export_step_with(&e, &mesh).unwrap();
                let what = format!("{kind} {o:?}");
                assert_eq!(count(&text, "ADVANCED_FACE"), 12 + faces, "{what}");
                assert_references_in_order(&text);
                assert_every_edge_once_each_way(&text);
                // the twelve faces of the box, and those of a part that have straight sides
                assert!(assert_flat_faces_turn_their_way(&text) >= 12, "{what}");
                let read = read_back(&text);
                assert_eq!(read.len(), 2, "{what}");
                let parts = e.placed_parts();
                let part = parts.values().next().unwrap();
                let (low, high) = part.bounds().unwrap();
                let mesh_of_part = &read[1].1;
                for k in 0..3 {
                    let max = mesh_of_part
                        .vertices
                        .iter()
                        .map(|v| v[k])
                        .fold(f64::MIN, f64::max);
                    let min = mesh_of_part
                        .vertices
                        .iter()
                        .map(|v| v[k])
                        .fold(f64::MAX, f64::min);
                    // the corners of a hexagon of the width given across its flats reach out of
                    // the box of the part, as they do in the solid of triangles
                    let slack = if kind == "hex" { 1.2e6 } else { 2.0 };
                    assert!((min - low[k] as f64).abs() < slack, "{what} {min} {low:?}");
                    assert!(
                        (max - high[k] as f64).abs() < slack,
                        "{what} {max} {high:?}"
                    );
                }
                // a quarter of a percent covers the pieces of the circles, which lie inside them
                let exact = part.volume_nm3().unwrap() as f64;
                let got = mesh_of_part.volume_nm3();
                assert!((got - exact).abs() < 3.0e-3 * exact, "{what} {got} {exact}");
            }
        }
    }

    /// A model with the sketch turned by a full turn, away from the box.
    fn with_turned(sketch: Sketch, axis: crate::revolve::Axis) -> Enclosure {
        let name = sketch.name().to_string();
        let mut e = enclosure(&[]);
        e.set_sketches(vec![sketch], None);
        let mut spec = crate::turned::TurnedSpec::full_turn("spindle", &name, "PLA").unwrap();
        spec.axis = axis;
        spec.at = [mm(150), mm(0), mm(0)];
        e.apply(Operation::AddTurned {
            id: ObjectId::from_parts(1_700_000_000_000, 50, 51).unwrap(),
            turned: spec,
        })
        .unwrap();
        e
    }

    /// The text of a model with a turned body, checked: every edge once each way, every reference
    /// made before it is used, and the body read back with the volume of its profile (within what
    /// the straight pieces of the circles give).
    fn exact_turned(e: &Enclosure, faces: usize) -> String {
        let text = export_step(e).unwrap();
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + faces, "{text}");
        let read = read_back(&text);
        let body = read.iter().find(|b| b.0 == "spindle").expect("the body");
        let exact = e.turned().values().next().unwrap().volume_nm3().unwrap() as f64;
        let volume = body.1.volume_nm3();
        assert!(
            (volume - exact).abs() < 0.005 * exact,
            "read {volume}, exact {exact}"
        );
        let triangles: usize = read.iter().map(|b| b.1.triangles.len()).sum();
        let faceted = export_step_with(e, &{
            let mut m = Settings::defaults().mesh;
            m.step_exact_turned = false;
            m
        })
        .unwrap();
        assert!(faceted.len() > text.len(), "the exact file is the smaller");
        assert!(triangles > 0);
        text
    }

    /// A stepped spindle seen from the side: a cylinder, a cone and a disc at each end; the line
    /// along the axis is not a face.
    fn spindle_sketch() -> Sketch {
        let mut k = on_lid("spindle-profile");
        let p: Vec<_> = [(0, 0), (30, 0), (30, 10), (20, 10), (10, 6), (0, 6)]
            .iter()
            .map(|&(x, y)| k.add_point(mm(x), mm(y)).unwrap())
            .collect();
        for i in 0..p.len() {
            k.add_line(p[i], p[(i + 1) % p.len()]).unwrap();
        }
        k
    }

    #[test]
    fn a_turned_body_has_a_cylinder_a_cone_and_discs_with_its_exact_volume() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            let e = with_turned(spindle_sketch(), axis);
            let text = exact_turned(&e, 5);
            // about the first axis the two sides of the profile that are parallel to it are
            // cylinders, about the second one only the outer wall is
            let cylinders = if axis == crate::revolve::Axis::X {
                2
            } else {
                1
            };
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), cylinders, "{axis:?}");
            assert_eq!(count(&text, "CONICAL_SURFACE"), 1);
            assert_eq!(text, export_step(&e).unwrap(), "{axis:?}");
        }
    }

    #[test]
    fn a_cap_of_a_ball_and_a_rounded_edge_are_a_sphere_and_a_surface_of_revolution() {
        let mut dome = on_lid("dome-profile");
        let (a, b) = (
            dome.add_point(mm(0), mm(0)).unwrap(),
            dome.add_point(mm(20), mm(0)).unwrap(),
        );
        let (top, flat, pole) = (
            dome.add_point(mm(10), mm(10)).unwrap(),
            dome.add_point(mm(0), mm(10)).unwrap(),
            dome.add_point(mm(10), mm(0)).unwrap(),
        );
        dome.add_line(a, b).unwrap();
        dome.add_arc(pole, b, top).unwrap();
        dome.add_line(top, flat).unwrap();
        dome.add_line(flat, a).unwrap();
        let e = with_turned(dome, crate::revolve::Axis::X);
        let text = exact_turned(&e, 3);
        assert_eq!(count(&text, "SPHERICAL_SURFACE"), 1);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 1);

        let mut ring = on_lid("ring-profile");
        let p: Vec<_> = [(0, 5), (20, 5), (20, 13), (18, 15), (0, 15), (18, 13)]
            .iter()
            .map(|&(x, y)| ring.add_point(mm(x), mm(y)).unwrap())
            .collect();
        ring.add_line(p[0], p[1]).unwrap();
        ring.add_line(p[1], p[2]).unwrap();
        ring.add_arc(p[5], p[2], p[3]).unwrap();
        ring.add_line(p[3], p[4]).unwrap();
        ring.add_line(p[4], p[0]).unwrap();
        let e = with_turned(ring, crate::revolve::Axis::X);
        let text = exact_turned(&e, 5);
        assert_eq!(count(&text, "SURFACE_OF_REVOLUTION"), 1);
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 2);
    }

    #[test]
    fn a_body_that_is_not_written_exactly_is_the_faceted_solid_of_its_triangles() {
        // the setting that turns the exact faces off
        let e = with_turned(spindle_sketch(), crate::revolve::Axis::X);
        let faceted = export_step_with(&e, &{
            let mut m = Settings::defaults().mesh;
            m.step_exact_turned = false;
            m
        })
        .unwrap();
        assert_eq!(count(&faceted, "CONICAL_SURFACE"), 0);
        assert!(count(&faceted, "ADVANCED_FACE") > 12 + 5);
    }

    #[test]
    fn a_full_turn_of_a_profile_with_a_hole_has_the_hole_as_a_void() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            let e = with_turned_by(holed_sketch(), axis, 360);
            // the box has one void of its own only without holes, which is this box
            let voids = count(
                &export_step(&enclosure(&[])).unwrap(),
                "ORIENTED_CLOSED_SHELL",
            );
            let faces = if axis == crate::revolve::Axis::X {
                8
            } else {
                7
            };
            let text = exact_turned(&e, faces);
            assert_eq!(count(&text, "ORIENTED_CLOSED_SHELL"), voids + 1, "{axis:?}");
        }
    }

    /// A sketch of circles with one centre, the first the outline and the rest inside it.
    fn discs(centre: (i64, i64), radii: &[i64]) -> Sketch {
        let mut k = on_lid("disc-profile");
        for &r in radii {
            let c = k.add_point(mm(centre.0), mm(centre.1)).unwrap();
            k.add_circle(c, mm(r)).unwrap();
        }
        k
    }

    /// A rectangle beside both axes with a round hole in it.
    fn drilled() -> Sketch {
        let mut k = on_lid("drilled-profile");
        k.add_rectangle((mm(5), mm(5)), (mm(25), mm(25))).unwrap();
        let c = k.add_point(mm(15), mm(15)).unwrap();
        k.add_circle(c, mm(4)).unwrap();
        k
    }

    #[test]
    fn a_circle_turned_beside_the_axis_is_a_torus_whole_or_a_part_of_it() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            for degrees in [30, 200, 360] {
                // the two ends of a part of a turn are two more faces
                let ends = if degrees == 360 { 0 } else { 2 };
                for (sketch, faces, tori) in [
                    (discs((15, 12), &[4]), 1, 1),
                    (discs((15, -12), &[4]), 1, 1),
                    (discs((15, 12), &[4, 2]), 2, 2),
                    (drilled(), 5, 1),
                ] {
                    let what = format!("{axis:?} {degrees} {faces}");
                    // a circle below the first axis is beside the second one too, but a ring
                    // that crosses an axis is not a model
                    let e = with_turned_by(sketch, axis, degrees);
                    eprintln!("CASE {what}");
                    let text = exact_turned(&e, faces + ends);
                    assert_eq!(count(&text, "TOROIDAL_SURFACE"), tori, "{what}");
                    assert_eq!(text, export_step(&e).unwrap(), "{what}");
                }
            }
        }
    }

    #[test]
    fn a_half_disc_on_the_axis_turns_into_a_whole_ball() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            let mut half = on_lid("ball-profile");
            let at = |a: i64, r: i64| match axis {
                crate::revolve::Axis::X => (mm(a), mm(r)),
                crate::revolve::Axis::Y => (mm(r), mm(a)),
            };
            let p: Vec<_> = [at(0, 0), at(20, 0), at(10, 0)]
                .iter()
                .map(|&(x, y)| half.add_point(x, y).unwrap())
                .collect();
            half.add_line(p[0], p[1]).unwrap();
            // counter-clockwise from the first end to the second
            if axis == crate::revolve::Axis::X {
                half.add_arc(p[2], p[1], p[0]).unwrap();
            } else {
                half.add_arc(p[2], p[0], p[1]).unwrap();
            }
            let e = with_turned(half, axis);
            let text = exact_turned(&e, 1);
            assert_eq!(count(&text, "SPHERICAL_SURFACE"), 1, "{axis:?}");
        }
    }

    #[test]
    fn a_circle_that_all_but_touches_the_axis_is_written_as_triangles() {
        let mut k = on_lid("near-profile");
        let c = k
            .add_point(mm(15), Length::new(4_005_000).unwrap())
            .unwrap();
        k.add_circle(c, mm(4)).unwrap();
        let text = export_step(&with_turned(k, crate::revolve::Axis::X)).unwrap();
        assert_eq!(count(&text, "TOROIDAL_SURFACE"), 0);
        read_back(&text);
    }

    /// A model with a profile swept along a path, away from the box.
    fn with_swept(profile: Sketch, path: Sketch) -> Enclosure {
        let spec = crate::swept::SweptSpec {
            name: "rail".into(),
            profile: profile.name().to_string(),
            path: path.name().to_string(),
            at: [mm(200), mm(20), mm(5)],
            material: "PLA".into(),
        };
        let mut e = enclosure(&[]);
        e.set_sketches(vec![profile, path], None);
        e.apply(Operation::AddSwept {
            id: ObjectId::from_parts(1_700_000_000_000, 60, 61).unwrap(),
            swept: spec,
        })
        .unwrap();
        e
    }

    fn outline_of(name: &str, corners: &[(i64, i64)]) -> Sketch {
        let mut k = on_lid(name);
        let p: Vec<_> = corners.iter().map(|&(x, y)| (mm(x), mm(y))).collect();
        k.add_polyline(&p, true).unwrap();
        k
    }

    fn rings(name: &str, radii: &[i64]) -> Sketch {
        let mut k = on_lid(name);
        for &r in radii {
            let c = k.add_point(mm(0), mm(0)).unwrap();
            k.add_circle(c, mm(r)).unwrap();
        }
        k
    }

    /// A line of 40 mm and a quarter of a circle of 30 mm radius tangent to it, turning to the
    /// side given.
    fn bent_path(left: bool) -> Sketch {
        let mut k = on_lid("way");
        let y = if left { 30 } else { -30 };
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(40), mm(0)).unwrap();
        let o = k.add_point(mm(40), mm(y)).unwrap();
        let c = k.add_point(mm(70), mm(y)).unwrap();
        k.add_line(a, b).unwrap();
        if left {
            k.add_arc(o, b, c).unwrap();
        } else {
            k.add_arc(o, c, b).unwrap();
        }
        k
    }

    /// The exact file of a swept body, read back with the volume of the model.
    fn exact_swept(e: &Enclosure) -> String {
        let text = export_step(e).unwrap();
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        let faceted = export_step_with(e, &{
            let mut m = Settings::defaults().mesh;
            m.step_exact_turned = false;
            m
        })
        .unwrap();
        assert!(faceted.len() > text.len(), "written as triangles");
        let read = read_back(&text);
        let body = read.iter().find(|b| b.0 == "rail").expect("the body");
        let exact = e.swept().values().next().unwrap().volume_nm3().unwrap() as f64;
        let volume = body.1.volume_nm3();
        assert!(
            (volume - exact).abs() < 0.01 * exact,
            "read {volume}, exact {exact}"
        );
        text
    }

    #[test]
    fn a_swept_polygon_has_planes_cylinders_and_cones_with_its_exact_volume() {
        // a mitred corner: every face is a plane
        let mut corner = on_lid("way");
        corner
            .add_polyline(&[(mm(0), mm(0)), (mm(50), mm(0)), (mm(50), mm(40))], false)
            .unwrap();
        let square = || outline_of("shape", &[(-3, 0), (3, 0), (3, 4), (-3, 4)]);
        let text = exact_swept(&with_swept(square(), corner));
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 0);
        for left in [true, false] {
            // two sides stand up and become cylinders in the bend, two stay flat
            let text = exact_swept(&with_swept(square(), bent_path(left)));
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 2, "{left}");
            // a slanted side is a cone in the bend
            let wedge = outline_of("shape", &[(-3, 0), (3, 0), (0, 4)]);
            let text = exact_swept(&with_swept(wedge, bent_path(left)));
            assert_eq!(count(&text, "CONICAL_SURFACE"), 2, "{left}");
        }
    }

    #[test]
    fn a_swept_tube_has_cylinders_and_surfaces_of_revolution() {
        for left in [true, false] {
            let text = exact_swept(&with_swept(rings("shape", &[5, 3]), bent_path(left)));
            // two halves of each circle along the line and along the bend
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 4, "{left}");
            assert_eq!(count(&text, "SURFACE_OF_REVOLUTION"), 4, "{left}");
        }
    }

    #[test]
    fn a_holed_profile_along_a_closed_path_has_a_void() {
        let mut way = on_lid("way");
        let c = way.add_point(mm(0), mm(0)).unwrap();
        way.add_circle(c, mm(40)).unwrap();
        let mut shape = outline_of("shape", &[(-6, 0), (6, 0), (6, 10), (-6, 10)]);
        shape
            .add_polyline(
                &[
                    (mm(-3), mm(3)),
                    (mm(3), mm(3)),
                    (mm(3), mm(7)),
                    (mm(-3), mm(7)),
                ],
                true,
            )
            .unwrap();
        let text = exact_swept(&with_swept(shape, way));
        assert!(text.contains("BREP_WITH_VOIDS('rail'"), "{text}");
    }

    #[test]
    fn a_round_profile_at_a_mitred_corner_has_cylinders_that_meet_in_ellipses() {
        // a square corner, a sharp one, a turn to the right and a slanted way
        for corners in [
            [(0, 0), (50, 0), (50, 40)],
            [(0, 0), (60, 0), (20, 30)],
            [(0, 0), (50, 0), (50, -40)],
            [(3, 1), (47, 18), (31, 55)],
        ] {
            let mut way = on_lid("way");
            let points: Vec<_> = corners.iter().map(|&(x, y)| (mm(x), mm(y))).collect();
            way.add_polyline(&points, false).unwrap();
            let text = exact_swept(&with_swept(rings("shape", &[3]), way));
            // two halves of the circle along each of the two straight pieces
            assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 4, "{corners:?}");
            assert_eq!(count(&text, "ELLIPSE"), 2, "{corners:?}");
        }
    }

    #[test]
    fn a_holed_profile_with_arcs_round_the_corners_of_a_closed_path_has_a_void() {
        let mut way = on_lid("way");
        way.add_rectangle((mm(0), mm(0)), (mm(60), mm(40))).unwrap();
        let text = exact_swept(&with_swept(rings("shape", &[5, 3]), way));
        assert!(text.contains("BREP_WITH_VOIDS('rail'"), "{text}");
        assert_eq!(count(&text, "CYLINDRICAL_SURFACE"), 16);
        // each half of each circle at each of the four corners
        assert_eq!(count(&text, "ELLIPSE"), 16);
    }

    /// A rectangle with a rectangular hole in it, seen from the side.
    fn holed_sketch() -> Sketch {
        let mut k = on_lid("holed");
        let mut square = |x0: i64, y0: i64, x1: i64, y1: i64| {
            let p: Vec<_> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                .iter()
                .map(|&(x, y)| k.add_point(mm(x), mm(y)).unwrap())
                .collect();
            for i in 0..4 {
                k.add_line(p[i], p[(i + 1) % 4]).unwrap();
            }
        };
        square(0, 5, 30, 20);
        square(8, 9, 22, 16);
        k
    }

    /// A model with the sketch turned by an angle, away from the box.
    fn with_turned_by(sketch: Sketch, axis: crate::revolve::Axis, degrees: i64) -> Enclosure {
        let name = sketch.name().to_string();
        let mut e = enclosure(&[]);
        e.set_sketches(vec![sketch], None);
        let mut spec = crate::turned::TurnedSpec::full_turn("spindle", &name, "PLA").unwrap();
        spec.axis = axis;
        spec.angle = crate::units::Angle::from_deg(degrees).unwrap();
        spec.at = [mm(150), mm(0), mm(0)];
        e.apply(Operation::AddTurned {
            id: ObjectId::from_parts(1_700_000_000_000, 50, 51).unwrap(),
            turned: spec,
        })
        .unwrap();
        e
    }

    #[test]
    fn a_part_of_a_turn_has_its_exact_faces_and_a_plane_at_each_end() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            for degrees in [90, 180, 270, 45] {
                let e = with_turned_by(spindle_sketch(), axis, degrees);
                // the five faces of the full turn and the two planes where the turn starts and ends
                let text = exact_turned(&e, 5 + 2);
                assert_eq!(count(&text, "CONICAL_SURFACE"), 1, "{axis:?} {degrees}");
                assert_eq!(text, export_step(&e).unwrap(), "{axis:?} {degrees}");
            }
        }
    }

    #[test]
    fn a_part_of_a_turn_of_a_profile_with_a_hole_is_a_tunnel_with_the_hole_in_both_ends() {
        for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
            for degrees in [90, 200] {
                let e = with_turned_by(holed_sketch(), axis, degrees);
                // the sides of the rectangle and of the hole (the side of the rectangle on the axis
                // is no face when the body is turned about the second axis) and the two ends
                let (sides, cylinders) = if axis == crate::revolve::Axis::X {
                    (8, 4)
                } else {
                    (7, 3)
                };
                let text = exact_turned(&e, sides + 2);
                assert_eq!(
                    count(&text, "CYLINDRICAL_SURFACE"),
                    cylinders,
                    "{axis:?} {degrees}"
                );
            }
        }
    }

    /// A circle of 10 mm radius about a point of the axis cut into a profile: a half disc (a
    /// part of a ball), a cap that ends on the axis, or a belt between two circles.
    fn round_about_the_axis(kind: &str) -> Sketch {
        let mut k = on_lid("round");
        let centre = k.add_point(mm(20), mm(0)).unwrap();
        let mut at = |x: i64, y: i64| k.add_point(mm(x), mm(y)).unwrap();
        match kind {
            "ball" => {
                let (a, b) = (at(10, 0), at(30, 0));
                k.add_line(a, b).unwrap();
                k.add_arc(centre, b, a).unwrap();
            }
            "cap" => {
                // from (26, 8) round to the axis
                let (low, right, top) = (at(26, 0), at(30, 0), at(26, 8));
                k.add_line(low, right).unwrap();
                k.add_arc(centre, right, top).unwrap();
                k.add_line(top, low).unwrap();
            }
            _ => {
                // from (28, 6) to (12, 6) over the top, above the axis
                let (left, right) = (at(12, 6), at(28, 6));
                k.add_line(left, right).unwrap();
                k.add_arc(centre, right, left).unwrap();
            }
        }
        k
    }

    #[test]
    fn a_sphere_swept_by_part_of_a_turn_is_read_back_with_its_volume() {
        for kind in ["ball", "cap", "belt"] {
            for axis in [crate::revolve::Axis::X, crate::revolve::Axis::Y] {
                for degrees in [45, 90, 180, 270, 350] {
                    // the sketch is drawn with its axis as x, so turned about y it is another
                    // body with no sphere
                    if axis == crate::revolve::Axis::Y {
                        continue;
                    }
                    let e = with_turned_by(round_about_the_axis(kind), axis, degrees);
                    let text = export_step(&e).unwrap();
                    assert_references_in_order(&text);
                    assert_every_edge_once_each_way(&text);
                    assert_eq!(count(&text, "SPHERICAL_SURFACE"), 1, "{kind} {degrees}");
                    let read = read_back(&text);
                    let body = read.iter().find(|b| b.0 == "spindle").expect("the body");
                    let exact = e.turned().values().next().unwrap().volume_nm3().unwrap() as f64;
                    let volume = body.1.volume_nm3();
                    assert!(
                        (volume - exact).abs() < 0.01 * exact,
                        "{kind} {degrees}: read {volume}, exact {exact}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_part_of_a_turn_of_a_rounded_profile_has_a_sphere_and_a_surface_of_revolution() {
        let mut dome = on_lid("dome-profile");
        let (a, b) = (
            dome.add_point(mm(0), mm(0)).unwrap(),
            dome.add_point(mm(20), mm(0)).unwrap(),
        );
        let (top, flat, pole) = (
            dome.add_point(mm(10), mm(10)).unwrap(),
            dome.add_point(mm(0), mm(10)).unwrap(),
            dome.add_point(mm(10), mm(0)).unwrap(),
        );
        dome.add_line(a, b).unwrap();
        dome.add_arc(pole, b, top).unwrap();
        dome.add_line(top, flat).unwrap();
        dome.add_line(flat, a).unwrap();
        let e = with_turned_by(dome, crate::revolve::Axis::X, 120);
        let text = export_step(&e).unwrap();
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        assert_eq!(count(&text, "SPHERICAL_SURFACE"), 1);
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 3 + 2);
        let mut ring = on_lid("ring-profile");
        let p: Vec<_> = [(0, 5), (20, 5), (20, 13), (18, 15), (0, 15), (18, 13)]
            .iter()
            .map(|&(x, y)| ring.add_point(mm(x), mm(y)).unwrap())
            .collect();
        ring.add_line(p[0], p[1]).unwrap();
        ring.add_line(p[1], p[2]).unwrap();
        ring.add_arc(p[5], p[2], p[3]).unwrap();
        ring.add_line(p[3], p[4]).unwrap();
        ring.add_line(p[4], p[0]).unwrap();
        let e = with_turned_by(ring, crate::revolve::Axis::X, 100);
        let text = export_step(&e).unwrap();
        assert_references_in_order(&text);
        assert_every_edge_once_each_way(&text);
        assert_eq!(count(&text, "SURFACE_OF_REVOLUTION"), 1);
        assert_eq!(count(&text, "ADVANCED_FACE"), 12 + 5 + 2);
    }

    #[test]
    fn a_model_that_cannot_be_closed_is_refused_and_not_written_broken() {
        // a hole whose centre is over the corner column of the walls
        let mut e = Enclosure::new(EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(5),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(1),
            min_web: mm(2),
        })
        .unwrap();
        let hole = Hole {
            name: "corner".into(),
            face: Face::Front,
            u: mm(5),
            v: mm(15),
            diameter: mm(6),
            style: crate::enclosure::HoleStyle::Plain,
        };
        let id = ObjectId::from_parts(1_700_000_000_000, 50, 51).unwrap();
        e.apply(Operation::AddHole { id, hole }).unwrap();
        assert!(crate::solid::bodies(&e, &Settings::defaults().mesh).is_err());
        assert_eq!(export_step(&e).unwrap_err().code(), "PHOENIX-CAD-048");
    }
}
