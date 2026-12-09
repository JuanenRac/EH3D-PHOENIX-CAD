// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/measure.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Measurements between references of the model: the distance between two points, a point and an
//! edge or two edges, and the angle between three points or between two edges.
//!
//! A reference is a point (the centre of a hole or of a post, a corner of the box) or an edge,
//! in millimetres in the frame of the model. The numbers are floating point and are a reading for
//! the person: nothing here decides anything about the model. A measurement keeps the lines that
//! show what was measured, so that the views can draw them.

use crate::enclosure::{EnclosureParams, Face};
use crate::projection::Point3;
use crate::{CadError, Length};

/// Anything shorter than this, in millimetres, counts as no length at all.
pub const EPSILON: f64 = 1e-9;

/// What a reference is, which the window turns into words in the language of the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    /// The centre of a hole of a face, by its name.
    Hole(String),
    /// The centre of a post, by its name.
    Post(String),
    /// A corner of the outer box.
    OuterCorner,
    /// A corner of the inner space.
    InnerCorner,
    /// An edge of the outer box.
    OuterEdge,
    /// An edge of the inner space.
    InnerEdge,
}

/// The shape of a reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Geometry {
    /// A point.
    Point(Point3),
    /// An edge, from one end to the other.
    Edge(Point3, Point3),
}

/// A point or an edge of the model that can be measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    /// What it is.
    pub label: Label,
    /// Where it is.
    pub geometry: Geometry,
}

impl Reference {
    /// A point.
    pub fn point(label: Label, at: Point3) -> Reference {
        Reference {
            label,
            geometry: Geometry::Point(at),
        }
    }

    /// An edge; refused when its two ends are the same point.
    pub fn edge(label: Label, a: Point3, b: Point3) -> Result<Reference, CadError> {
        if length(sub(b, a)) <= EPSILON {
            return Err(CadError::Measure("an edge has no length".into()));
        }
        Ok(Reference {
            label,
            geometry: Geometry::Edge(a, b),
        })
    }

    /// Whether it is a point.
    pub fn is_point(&self) -> bool {
        matches!(self.geometry, Geometry::Point(_))
    }
}

/// What a measurement gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// A distance, in millimetres.
    Distance,
    /// An angle, in degrees.
    Angle,
}

/// The result of a measurement and the lines that show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// A distance or an angle.
    pub quantity: Quantity,
    /// What was measured, in the order it was picked.
    pub refs: Vec<Reference>,
    /// Millimetres for a distance, degrees for an angle.
    pub value: f64,
    /// For a distance, the steps along x, y and z from the first reference to the second, in
    /// millimetres; zeros for an angle.
    pub delta: [f64; 3],
    /// The lines that show it: the shortest line between the two references, or the two legs of
    /// the angle.
    pub lines: Vec<(Point3, Point3)>,
}

fn sub(a: Point3, b: Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point3, b: Point3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point3, b: Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Point3) -> f64 {
    dot(a, a).sqrt()
}

fn along(a: Point3, d: Point3, t: f64) -> Point3 {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
}

/// The distance between two points, in millimetres.
pub fn distance_points(a: Point3, b: Point3) -> f64 {
    length(sub(b, a))
}

/// The point of the edge `a`-`b` that is nearest to `p`.
pub fn nearest_on_edge(p: Point3, a: Point3, b: Point3) -> Point3 {
    let d = sub(b, a);
    let len2 = dot(d, d);
    if len2 <= EPSILON * EPSILON {
        return a;
    }
    let t = (dot(sub(p, a), d) / len2).clamp(0.0, 1.0);
    along(a, d, t)
}

/// The nearest points of two edges, one on each (the standard way to find them: the two
/// parameters of the closest points of the lines, brought back into the edges one at a time).
pub fn nearest_between_edges(p1: Point3, q1: Point3, p2: Point3, q2: Point3) -> (Point3, Point3) {
    let d1 = sub(q1, p1);
    let d2 = sub(q2, p2);
    let r = sub(p1, p2);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    if a <= EPSILON * EPSILON && e <= EPSILON * EPSILON {
        return (p1, p2);
    }
    let (s, t) = if a <= EPSILON * EPSILON {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = dot(d1, r);
        if e <= EPSILON * EPSILON {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = dot(d1, d2);
            let denom = a * e - b * b;
            let s0 = if denom > EPSILON * a * e {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                ((-c / a).clamp(0.0, 1.0), 0.0)
            } else if t0 > 1.0 {
                (((b - c) / a).clamp(0.0, 1.0), 1.0)
            } else {
                (s0, t0)
            }
        }
    };
    (along(p1, d1, s), along(p2, d2, t))
}

/// The nearest points of two references, one on each.
fn nearest(a: &Geometry, b: &Geometry) -> (Point3, Point3) {
    match (*a, *b) {
        (Geometry::Point(p), Geometry::Point(q)) => (p, q),
        (Geometry::Point(p), Geometry::Edge(x, y)) => (p, nearest_on_edge(p, x, y)),
        (Geometry::Edge(x, y), Geometry::Point(q)) => (nearest_on_edge(q, x, y), q),
        (Geometry::Edge(x, y), Geometry::Edge(u, v)) => nearest_between_edges(x, y, u, v),
    }
}

/// The shortest distance between two references: the length of the line that joins the nearest
/// points, and its steps along the three axes.
pub fn distance(a: &Reference, b: &Reference) -> Measurement {
    let (p, q) = nearest(&a.geometry, &b.geometry);
    let delta = sub(q, p);
    Measurement {
        quantity: Quantity::Distance,
        refs: vec![a.clone(), b.clone()],
        value: length(delta),
        delta,
        lines: vec![(p, q)],
    }
}

/// The angle in degrees, from 0 to 180, between two directions; refused when one has no length.
fn between(u: Point3, v: Point3) -> Result<f64, CadError> {
    if length(u) <= EPSILON || length(v) <= EPSILON {
        return Err(CadError::Measure(
            "an angle needs two lines that have a length".into(),
        ));
    }
    Ok(length(cross(u, v)).atan2(dot(u, v)).to_degrees())
}

/// The angle at `vertex` between the lines to `a` and to `b`, from 0 to 180 degrees.
pub fn angle_at(a: &Reference, vertex: &Reference, b: &Reference) -> Result<Measurement, CadError> {
    let point = |r: &Reference| match r.geometry {
        Geometry::Point(p) => Ok(p),
        Geometry::Edge(..) => Err(CadError::Measure(
            "an angle at a vertex needs three points".into(),
        )),
    };
    let (pa, pv, pb) = (point(a)?, point(vertex)?, point(b)?);
    let value = between(sub(pa, pv), sub(pb, pv))?;
    Ok(Measurement {
        quantity: Quantity::Angle,
        refs: vec![a.clone(), vertex.clone(), b.clone()],
        value,
        delta: [0.0; 3],
        lines: vec![(pv, pa), (pv, pb)],
    })
}

/// The angle between two edges taken as lines, from 0 to 90 degrees: an edge has no direction of
/// its own, so the acute angle is the one that is read.
pub fn angle_between_edges(a: &Reference, b: &Reference) -> Result<Measurement, CadError> {
    let edge = |r: &Reference| match r.geometry {
        Geometry::Edge(x, y) => Ok((x, y)),
        Geometry::Point(_) => Err(CadError::Measure("this angle needs two edges".into())),
    };
    let ((a0, a1), (b0, b1)) = (edge(a)?, edge(b)?);
    let turn = between(sub(a1, a0), sub(b1, b0))?;
    Ok(Measurement {
        quantity: Quantity::Angle,
        refs: vec![a.clone(), b.clone()],
        value: turn.min(180.0 - turn),
        delta: [0.0; 3],
        lines: vec![(a0, a1), (b0, b1)],
    })
}

/// The angle of what was picked: two edges, or three points (the second is the vertex).
pub fn angle(refs: &[Reference]) -> Result<Measurement, CadError> {
    match refs {
        [a, b] => angle_between_edges(a, b),
        [a, v, b] => angle_at(a, v, b),
        _ => Err(CadError::Measure(
            "an angle needs two edges or three points".into(),
        )),
    }
}

/// How many references an angle starting with `first` needs: two when it starts with an edge,
/// three when it starts with a point.
pub fn angle_needs(first: &Reference) -> usize {
    if first.is_point() {
        3
    } else {
        2
    }
}

/// Which side of a wall of the box a face is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The outer face of the wall.
    Outer,
    /// The face of the wall that looks at the inner space.
    Inner,
}

/// What lies between two faces of the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceMeasurement {
    /// The distance between the two planes in millimetres: how far apart parallel faces are, and
    /// zero for faces that are not parallel (their planes meet).
    pub distance: f64,
    /// The angle between the two faces in degrees: 0 for parallel faces and 90 for faces that
    /// meet at a right angle.
    pub angle: f64,
    /// For parallel faces, the line that shows the distance: from the middle of the first face to
    /// the foot of the perpendicular on the plane of the second one.
    pub line: Option<(Point3, Point3)>,
}

/// The axis across a face (0 for X, 1 for Y, 2 for Z) and whether it is the face at the high end.
fn face_axis(face: Face) -> (usize, bool) {
    match face {
        Face::Left => (0, false),
        Face::Right => (0, true),
        Face::Front => (1, false),
        Face::Back => (1, true),
        Face::Bottom => (2, false),
        Face::Top => (2, true),
    }
}

/// The corners of the box a face belongs to, low and high, in millimetres in the frame of the model
/// (the outer box starts at the origin).
fn box_of(params: &EnclosureParams, side: Side) -> (Point3, Point3) {
    let mm = |l: Length| l.get() as f64 / 1_000_000.0;
    let (wall, floor) = (mm(params.wall), mm(params.floor));
    match side {
        Side::Outer => {
            let (x, y, z) = params.outer();
            ([0.0; 3], [mm(x), mm(y), mm(z)])
        }
        Side::Inner => (
            [wall, wall, floor],
            [
                wall + mm(params.inner_length),
                wall + mm(params.inner_width),
                floor + mm(params.inner_height),
            ],
        ),
    }
}

/// The middle of a face of a box.
fn face_middle(low: Point3, high: Point3, face: Face) -> Point3 {
    let (axis, at_high) = face_axis(face);
    let mut p = [
        (low[0] + high[0]) / 2.0,
        (low[1] + high[1]) / 2.0,
        (low[2] + high[2]) / 2.0,
    ];
    p[axis] = if at_high { high[axis] } else { low[axis] };
    p
}

/// Measures between two faces of the box, each the outer face or the inner one of its wall:
/// parallel faces (the same axis) are some distance apart, as the two sides of a wall, the inner
/// height or the outer width are; faces that meet (different axes) are at 90 degrees and no
/// distance apart. The same face on the same side is refused, as there is nothing between a face
/// and itself.
pub fn between_faces(
    params: &EnclosureParams,
    first: (Face, Side),
    second: (Face, Side),
) -> Result<FaceMeasurement, CadError> {
    if first == second {
        return Err(CadError::Measure(
            "two different faces are needed: a face is not measured against itself".into(),
        ));
    }
    let ((la, ha), (lb, hb)) = (box_of(params, first.1), box_of(params, second.1));
    let (axis_a, _) = face_axis(first.0);
    let (axis_b, _) = face_axis(second.0);
    if axis_a != axis_b {
        return Ok(FaceMeasurement {
            distance: 0.0,
            angle: 90.0,
            line: None,
        });
    }
    let from = face_middle(la, ha, first.0);
    let to_plane = face_middle(lb, hb, second.0)[axis_a];
    let mut foot = from;
    foot[axis_a] = to_plane;
    Ok(FaceMeasurement {
        distance: (to_plane - from[axis_a]).abs(),
        angle: 0.0,
        line: Some((from, foot)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn pt(x: f64, y: f64, z: f64) -> Reference {
        Reference::point(Label::OuterCorner, [x, y, z])
    }

    fn edge(a: Point3, b: Point3) -> Reference {
        Reference::edge(Label::OuterEdge, a, b).unwrap()
    }

    #[test]
    fn the_nearest_point_of_an_edge_is_clamped_to_the_edge_and_a_point_edge_is_its_point() {
        let (a, b) = ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        assert_eq!(distance_points(a, [1.0, 2.0, 2.0]), 3.0);
        assert_eq!(distance_points(b, b), 0.0);
        assert_eq!(nearest_on_edge([4.0, 3.0, 5.0], a, b), [4.0, 0.0, 0.0]);
        assert_eq!(nearest_on_edge([-7.0, 3.0, 5.0], a, b), a);
        assert_eq!(nearest_on_edge([77.0, 3.0, 5.0], a, b), b);
        // an edge with no length is its own nearest point, whatever the point is
        assert_eq!(nearest_on_edge([9.0, 9.0, 9.0], a, a), a);
        // on a slanted edge the nearest point is the foot of the perpendicular
        let foot = nearest_on_edge([0.0, 4.0, 0.0], [0.0, 0.0, 0.0], [4.0, 4.0, 0.0]);
        assert!(
            close(foot[0], 2.0) && close(foot[1], 2.0) && close(foot[2], 0.0),
            "{foot:?}"
        );
    }

    #[test]
    fn the_nearest_points_of_two_edges_cover_skew_parallel_and_empty_edges() {
        let (p1, q1) = ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        // skew: the second runs over the middle of the first, 5 up
        let (u, v) = nearest_between_edges(p1, q1, [5.0, -5.0, 5.0], [5.0, 5.0, 5.0]);
        assert_eq!((u, v), ([5.0, 0.0, 0.0], [5.0, 0.0, 5.0]));
        // the first has no length: its point against the second
        let (u, v) = nearest_between_edges(p1, p1, [3.0, 4.0, 0.0], [9.0, 4.0, 0.0]);
        assert_eq!((u, v), (p1, [3.0, 4.0, 0.0]));
        // the second has no length: its point against the first
        let (u, v) = nearest_between_edges(p1, q1, [6.0, 3.0, 4.0], [6.0, 3.0, 4.0]);
        assert_eq!((u, v), ([6.0, 0.0, 0.0], [6.0, 3.0, 4.0]));
        // neither has: the two points
        let (u, v) = nearest_between_edges(p1, p1, q1, q1);
        assert_eq!((u, v), (p1, q1));
        // parallel and overlapping: any pair of the overlap, 3 apart
        let (u, v) = nearest_between_edges(p1, q1, [2.0, 3.0, 0.0], [8.0, 3.0, 0.0]);
        assert!(close(distance_points(u, v), 3.0));
    }

    #[test]
    fn the_nearest_points_of_edges_lie_on_them_are_symmetric_and_never_beat_an_end() {
        // a deterministic spread of edges (a small linear congruential sequence)
        let mut seed: u64 = 12345;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 41) as f64 - 20.0
        };
        for _ in 0..200 {
            let mut pts = [[0.0; 3]; 4];
            for p in &mut pts {
                *p = [next(), next(), next()];
            }
            let (u, v) = nearest_between_edges(pts[0], pts[1], pts[2], pts[3]);
            let (v2, u2) = nearest_between_edges(pts[2], pts[3], pts[0], pts[1]);
            let d = distance_points(u, v);
            assert!((d - distance_points(u2, v2)).abs() < 1e-9, "{pts:?}");
            // each nearest point is on its edge: nearer to the edge's own line than any tolerance
            for (point, a, b) in [(u, pts[0], pts[1]), (v, pts[2], pts[3])] {
                let on = nearest_on_edge(point, a, b);
                assert!(distance_points(on, point) < 1e-9, "{pts:?}");
            }
            // no end of one edge is nearer to the other edge than the pair found
            let best_end = [
                distance_points(pts[0], nearest_on_edge(pts[0], pts[2], pts[3])),
                distance_points(pts[1], nearest_on_edge(pts[1], pts[2], pts[3])),
                distance_points(pts[2], nearest_on_edge(pts[2], pts[0], pts[1])),
                distance_points(pts[3], nearest_on_edge(pts[3], pts[0], pts[1])),
            ];
            let least = best_end.iter().fold(f64::MAX, |m, e| m.min(*e));
            assert!(d <= least + 1e-9, "{d} {least} {pts:?}");
        }
    }

    #[test]
    fn the_distance_between_two_points_is_the_length_of_the_line_that_joins_them() {
        // 3, 4 and 12 make 13 (9 + 16 + 144 = 169)
        let m = distance(&pt(0.0, 0.0, 0.0), &pt(3.0, 4.0, 12.0));
        assert_eq!(m.quantity, Quantity::Distance);
        assert!(close(m.value, 13.0), "{}", m.value);
        assert_eq!(m.delta, [3.0, 4.0, 12.0]);
        assert_eq!(m.lines, vec![([0.0, 0.0, 0.0], [3.0, 4.0, 12.0])]);
        // the other way round the steps change their sign
        let back = distance(&pt(3.0, 4.0, 12.0), &pt(0.0, 0.0, 0.0));
        assert!(close(back.value, 13.0));
        assert_eq!(back.delta, [-3.0, -4.0, -12.0]);
    }

    #[test]
    fn the_distance_to_an_edge_is_to_its_nearest_point() {
        let e = edge([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        // above the middle: 3 mm up
        let m = distance(&pt(4.0, 3.0, 0.0), &e);
        assert!(close(m.value, 3.0));
        assert_eq!(m.lines, vec![([4.0, 3.0, 0.0], [4.0, 0.0, 0.0])]);
        // beyond the end the nearest point is the end: 3, 4 make 5
        let m = distance(&e, &pt(13.0, 4.0, 0.0));
        assert!(close(m.value, 5.0), "{}", m.value);
        assert_eq!(m.lines, vec![([10.0, 0.0, 0.0], [13.0, 4.0, 0.0])]);
        // before the start
        let m = distance(&pt(-3.0, 0.0, 4.0), &e);
        assert!(close(m.value, 5.0));
    }

    #[test]
    fn the_distance_between_two_edges_is_that_of_their_nearest_points() {
        let x = edge([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        // parallel, 3 up and 4 across: 5
        let parallel = edge([2.0, 3.0, 4.0], [8.0, 3.0, 4.0]);
        assert!(close(distance(&x, &parallel).value, 5.0));
        // parallel and apart along their length: from (10, 0, 0) to (20, 3, 4), 100 + 9 + 16
        let apart = edge([20.0, 3.0, 4.0], [30.0, 3.0, 4.0]);
        let m = distance(&x, &apart);
        assert!(close(m.value, 125f64.sqrt()), "{}", m.value);
        assert_eq!(m.lines, vec![([10.0, 0.0, 0.0], [20.0, 3.0, 4.0])]);
        // skew: the second is above the middle of the first and across it
        let skew = edge([5.0, -2.0, 4.0], [5.0, 6.0, 4.0]);
        let m = distance(&x, &skew);
        assert!(close(m.value, 4.0), "{}", m.value);
        assert_eq!(m.lines, vec![([5.0, 0.0, 0.0], [5.0, 0.0, 4.0])]);
        // edges that cross are 0 apart
        let cross = edge([5.0, -2.0, 0.0], [5.0, 6.0, 0.0]);
        assert!(close(distance(&x, &cross).value, 0.0));
        // the nearest points are on the edges, not on their lines: the end of a short edge
        let short = edge([12.0, 1.0, 0.0], [12.0, 5.0, 0.0]);
        let m = distance(&x, &short);
        assert!(close(m.value, 5f64.sqrt()), "{}", m.value);
        assert_eq!(m.lines, vec![([10.0, 0.0, 0.0], [12.0, 1.0, 0.0])]);
    }

    #[test]
    fn an_edge_needs_a_length() {
        let e = Reference::edge(Label::InnerEdge, [1.0, 2.0, 3.0], [1.0, 2.0, 3.0]);
        assert_eq!(e.unwrap_err().code(), "PHOENIX-CAD-038");
    }

    #[test]
    fn the_angle_at_a_vertex_is_read_between_the_lines_to_the_other_two_points() {
        let o = pt(0.0, 0.0, 0.0);
        let right = angle_at(&pt(1.0, 0.0, 0.0), &o, &pt(0.0, 1.0, 0.0)).unwrap();
        assert_eq!(right.quantity, Quantity::Angle);
        assert!(close(right.value, 90.0), "{}", right.value);
        assert_eq!(
            right.lines,
            vec![([0.0; 3], [1.0, 0.0, 0.0]), ([0.0; 3], [0.0, 1.0, 0.0])]
        );
        assert!(close(
            angle_at(&pt(1.0, 0.0, 0.0), &o, &pt(1.0, 1.0, 0.0))
                .unwrap()
                .value,
            45.0
        ));
        assert!(close(
            angle_at(&pt(1.0, 0.0, 0.0), &o, &pt(-5.0, 0.0, 0.0))
                .unwrap()
                .value,
            180.0
        ));
        assert!(close(
            angle_at(&pt(1.0, 0.0, 0.0), &o, &pt(7.0, 0.0, 0.0))
                .unwrap()
                .value,
            0.0
        ));
        // (1, 1, 1) against (1, 0, 0): cos = 1 / sqrt 3
        let skew = angle_at(&pt(1.0, 1.0, 1.0), &o, &pt(1.0, 0.0, 0.0)).unwrap();
        assert!(
            (skew.value - 54.735_610_317_245_35).abs() < 1e-9,
            "{}",
            skew.value
        );
    }

    #[test]
    fn an_angle_needs_the_lines_to_have_a_length() {
        let o = pt(0.0, 0.0, 0.0);
        let same = angle_at(&pt(1.0, 0.0, 0.0), &o, &o).unwrap_err();
        assert_eq!(same.code(), "PHOENIX-CAD-038");
        let edges = angle_at(&edge([0.0; 3], [1.0, 0.0, 0.0]), &o, &o).unwrap_err();
        assert_eq!(edges.code(), "PHOENIX-CAD-038");
        assert!(angle_between_edges(&o, &o).is_err());
    }

    #[test]
    fn the_angle_between_edges_is_the_acute_one() {
        let x = edge([0.0; 3], [1.0, 0.0, 0.0]);
        // a diagonal in the plane, the same diagonal the other way round, and one in space
        let up = edge([0.0; 3], [1.0, 1.0, 0.0]);
        let down = edge([1.0, 1.0, 0.0], [0.0; 3]);
        assert!(close(angle_between_edges(&x, &up).unwrap().value, 45.0));
        assert!(close(angle_between_edges(&x, &down).unwrap().value, 45.0));
        let space = edge([0.0; 3], [1.0, 1.0, 1.0]);
        let m = angle_between_edges(&x, &space).unwrap();
        assert!((m.value - 54.735_610_317_245_35).abs() < 1e-9);
        assert_eq!(
            m.lines,
            vec![([0.0; 3], [1.0, 0.0, 0.0]), ([0.0; 3], [1.0, 1.0, 1.0])]
        );
        // parallel edges, whichever way they run: 0
        let back = edge([5.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        assert!(close(angle_between_edges(&x, &back).unwrap().value, 0.0));
        // perpendicular: 90
        let y = edge([0.0; 3], [0.0, 3.0, 0.0]);
        assert!(close(angle_between_edges(&x, &y).unwrap().value, 90.0));
    }

    #[test]
    fn the_angle_of_what_was_picked_follows_how_many_were_picked() {
        let o = pt(0.0, 0.0, 0.0);
        let a = pt(1.0, 0.0, 0.0);
        let b = pt(0.0, 2.0, 0.0);
        assert!(close(
            angle(&[a.clone(), o.clone(), b]).unwrap().value,
            90.0
        ));
        let x = edge([0.0; 3], [1.0, 0.0, 0.0]);
        let y = edge([0.0; 3], [0.0, 1.0, 0.0]);
        assert!(close(angle(&[x.clone(), y]).unwrap().value, 90.0));
        assert_eq!(
            angle(std::slice::from_ref(&x)).unwrap_err().code(),
            "PHOENIX-CAD-038"
        );
        assert_eq!(
            angle(&[a.clone(), o.clone()]).unwrap_err().code(),
            "PHOENIX-CAD-038"
        );
        assert_eq!(angle_needs(&a), 3);
        assert_eq!(angle_needs(&x), 2);
    }

    fn box_params(l: i64, w: i64, h: i64, wall: i64, floor: i64, lid: i64) -> EnclosureParams {
        let mm = |v: i64| Length::from_mm(v).unwrap();
        EnclosureParams {
            inner_length: mm(l),
            inner_width: mm(w),
            inner_height: mm(h),
            wall: mm(wall),
            floor: mm(floor),
            lid: mm(lid),
            edge_margin: mm(3),
            min_web: mm(2),
        }
    }

    #[test]
    fn parallel_faces_are_some_distance_apart_and_faces_that_meet_are_at_a_right_angle() {
        let p = box_params(100, 60, 30, 2, 2, 3);
        let both = |a, b| between_faces(&p, a, b).unwrap();
        let (o, i) = (Side::Outer, Side::Inner);
        // the outer box is 104 x 64 x 35 and the inner space 100 x 60 x 30
        assert!(close(
            both((Face::Left, o), (Face::Right, o)).distance,
            104.0
        ));
        assert!(close(
            both((Face::Front, o), (Face::Back, o)).distance,
            64.0
        ));
        assert!(close(
            both((Face::Bottom, o), (Face::Top, o)).distance,
            35.0
        ));
        assert!(close(
            both((Face::Left, i), (Face::Right, i)).distance,
            100.0
        ));
        assert!(close(
            both((Face::Front, i), (Face::Back, i)).distance,
            60.0
        ));
        assert!(close(
            both((Face::Bottom, i), (Face::Top, i)).distance,
            30.0
        ));
        // the thickness of each wall: the wall, the floor and the lid
        assert!(close(both((Face::Left, o), (Face::Left, i)).distance, 2.0));
        assert!(close(
            both((Face::Bottom, o), (Face::Bottom, i)).distance,
            2.0
        ));
        assert!(close(both((Face::Top, i), (Face::Top, o)).distance, 3.0));
        // an outer face against the inner face across the box
        assert!(close(
            both((Face::Left, o), (Face::Right, i)).distance,
            102.0
        ));
        // faces that meet
        let corner = both((Face::Front, o), (Face::Left, i));
        assert_eq!(
            (corner.distance, corner.angle, corner.line),
            (0.0, 90.0, None)
        );
        // parallel faces have an angle of zero and a line that shows the distance
        let wall = both((Face::Left, o), (Face::Right, o));
        assert_eq!(wall.angle, 0.0);
        let (from, to) = wall.line.unwrap();
        assert_eq!((from, to), ([0.0, 32.0, 17.5], [104.0, 32.0, 17.5]));
    }

    #[test]
    fn a_face_is_not_measured_against_itself_and_the_order_does_not_matter() {
        let p = box_params(100, 60, 30, 2, 2, 3);
        for face in Face::ALL {
            for side in [Side::Outer, Side::Inner] {
                assert!(between_faces(&p, (face, side), (face, side)).is_err());
            }
        }
        // a deterministic spread of boxes (a small linear congruential sequence)
        let mut seed: u64 = 4242;
        let mut next = |m: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            1 + (seed >> 33) % m
        };
        for _ in 0..200 {
            let p = box_params(
                10 + next(200) as i64,
                10 + next(200) as i64,
                5 + next(100) as i64,
                1 + next(5) as i64,
                1 + next(5) as i64,
                1 + next(5) as i64,
            );
            for a in Face::ALL {
                for b in Face::ALL {
                    for (sa, sb) in [
                        (Side::Outer, Side::Outer),
                        (Side::Outer, Side::Inner),
                        (Side::Inner, Side::Inner),
                    ] {
                        if (a, sa) == (b, sb) {
                            continue;
                        }
                        let ab = between_faces(&p, (a, sa), (b, sb)).unwrap();
                        let ba = between_faces(&p, (b, sb), (a, sa)).unwrap();
                        assert!(close(ab.distance, ba.distance));
                        assert_eq!(ab.angle, ba.angle);
                        // the line is as long as the distance and across the faces
                        if let Some((from, to)) = ab.line {
                            assert!(close(distance_points(from, to), ab.distance));
                        }
                        // opposite faces of the outer box are as far apart as the outer size
                        if sa == Side::Outer && sb == Side::Outer && b == a.opposite() {
                            let (x, y, z) = p.outer();
                            let size = match a {
                                Face::Left | Face::Right => x,
                                Face::Front | Face::Back => y,
                                Face::Top | Face::Bottom => z,
                            };
                            assert!(close(ab.distance, size.get() as f64 / 1_000_000.0));
                        }
                    }
                }
            }
        }
    }
}
