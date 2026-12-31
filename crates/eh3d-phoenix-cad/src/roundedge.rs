// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/roundedge.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Rounding a straight edge of a solid of triangles with a quarter cylinder of a given radius.
//!
//! The edge is given by its two ends and must run along an axis; it must be the convex edge of
//! two flat faces square to each other (the corner of a box). Which of the four quarters round
//! the edge holds the material is found by looking at what lies inside the solid just beside the
//! edge; the edge is refused unless exactly one quarter is inside. The tool that takes the
//! corner off is a square bar less a cylinder (both made here, as closed solids of triangles),
//! and the difference of the solid and that tool is made by [`crate::meshbool`], so the result
//! is a closed solid or the answer says it is not.
//!
//! The quarter cylinder is a polygon of `segments` sides for the whole circle (a multiple of 4
//! is not needed). The polygon is inside the circle, so the real fillet is a little deeper than
//! the circle: the volume taken away is within the error of the polygon (under 0.7 % of the
//! corner for 32 segments). The edge must run to the ends of the solid (the tool goes beyond
//! them), so an edge that stops at a neighbouring wall is not meant for this tool.

use crate::mesh::{Mesh, P3};
use crate::meshbool::{self, Op};

const NM: f64 = 1.0e6;

/// The fewest and the most sides of the polygon of the whole circle.
pub const SEGMENTS: std::ops::RangeInclusive<u32> = 8..=720;

/// The rounded solid.
#[derive(Debug, Clone, PartialEq)]
pub struct Rounded {
    /// The solid with the edge rounded.
    pub mesh: Mesh,
    /// Whether it is a closed surface.
    pub closed: bool,
    /// The axis the edge runs along (0 for x, 1 for y, 2 for z).
    pub axis: usize,
}

/// The vertices and triangles of a box `lo..hi`, turned outwards (right-handed axes).
fn cuboid(lo: P3, hi: P3) -> (Vec<P3>, Vec<[u32; 3]>) {
    let vertices: Vec<P3> = (0..8)
        .map(|i| {
            [
                if i & 1 == 0 { lo[0] } else { hi[0] },
                if i & 2 == 0 { lo[1] } else { hi[1] },
                if i & 4 == 0 { lo[2] } else { hi[2] },
            ]
        })
        .collect();
    let mut triangles = Vec::new();
    for q in [
        [0u32, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ] {
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    (vertices, triangles)
}

/// A prism along the third local axis whose base is a regular polygon, turned outwards.
fn polygon_prism(
    centre: [f64; 2],
    radius: f64,
    n: usize,
    k0: f64,
    k1: f64,
) -> (Vec<P3>, Vec<[u32; 3]>) {
    let mut vertices = Vec::with_capacity(2 * n);
    for k in [k0, k1] {
        for i in 0..n {
            // the corners are half a step off the axes, so that none lies on a flat face
            let a = std::f64::consts::TAU * (i as f64 + 0.5) / n as f64;
            vertices.push([
                centre[0] + radius * a.cos(),
                centre[1] + radius * a.sin(),
                k,
            ]);
        }
    }
    let top = n as u32;
    let mut triangles = Vec::new();
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        triangles.push([i, j, top + j]);
        triangles.push([i, top + j, top + i]);
    }
    for i in 1..n as u32 - 1 {
        triangles.push([0, i + 1, i]);
        triangles.push([top, top + i, top + i + 1]);
    }
    (vertices, triangles)
}

/// A local solid placed on the axes of the world: local (u, v, k) go to the world axes
/// (across.0, across.1, axis), a cyclic turn of the axes, so the triangles stay turned outwards.
fn placed(parts: (Vec<P3>, Vec<[u32; 3]>), axis: usize) -> Mesh {
    let (iu, iv) = across(axis);
    let vertices = parts
        .0
        .iter()
        .map(|p| {
            let mut w = [0.0; 3];
            w[iu] = p[0];
            w[iv] = p[1];
            w[axis] = p[2];
            w
        })
        .collect();
    Mesh {
        vertices,
        triangles: parts.1,
    }
}

fn across(axis: usize) -> (usize, usize) {
    match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    }
}

/// Rounds the straight edge from `a` to `b` (millimetres) with a quarter cylinder of `radius_mm`.
///
/// `max_triangles` limits the result. Refused when the edge does not run along an axis, when it is
/// not the convex edge of two flat faces square to each other, or when the radius does not fit.
pub fn round_edge(
    solid: &Mesh,
    a: P3,
    b: P3,
    radius_mm: f64,
    segments: u32,
    max_triangles: usize,
) -> Result<Rounded, String> {
    if !SEGMENTS.contains(&segments) {
        return Err(format!(
            "the segments are from {} to {}",
            SEGMENTS.start(),
            SEGMENTS.end()
        ));
    }
    if !(radius_mm.is_finite() && radius_mm > 0.0 && radius_mm < 10_000.0) {
        return Err("the radius must be above zero and under 10 m".to_owned());
    }
    if a.iter()
        .chain(b.iter())
        .any(|c| !c.is_finite() || c.abs() > 1.0e6)
    {
        return Err("the edge has a place that is not valid".to_owned());
    }
    let differs: Vec<usize> = (0..3).filter(|&k| (a[k] - b[k]).abs() > 1.0e-6).collect();
    let [axis] = differs.as_slice() else {
        return Err("the edge must be a straight line along x, y or z".to_owned());
    };
    let axis = *axis;
    let (iu, iv) = across(axis);
    let (lo, hi) = (a[axis].min(b[axis]) * NM, a[axis].max(b[axis]) * NM);
    let (eu, ev) = (a[iu] * NM, a[iv] * NM);
    let r = radius_mm * NM;
    // which quarter holds the material: look at the four points beside the middle of the edge
    let eps = (0.25 * r).max(1.0e3);
    let mid = (lo + hi) / 2.0;
    let signs = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let probes: Vec<P3> = signs
        .iter()
        .map(|&(su, sv)| {
            let mut p = [0.0; 3];
            p[iu] = eu + su * eps;
            p[iv] = ev + sv * eps;
            p[axis] = mid;
            p
        })
        .collect();
    let inside = meshbool::contains_each(solid, &probes);
    if inside.iter().filter(|&&x| x).count() != 1 {
        return Err(NOT_SQUARE.to_owned());
    }
    let (su, sv) = signs[inside.iter().position(|&x| x).unwrap_or(0)];
    // the tool: a bar over the corner square, less the cylinder of the fillet
    let over = 0.5 * r;
    let u_edge = [eu - su * over, eu + su * r];
    let v_edge = [ev - sv * over, ev + sv * r];
    let bar = placed(
        cuboid(
            [u_edge[0].min(u_edge[1]), v_edge[0].min(v_edge[1]), lo - r],
            [u_edge[0].max(u_edge[1]), v_edge[0].max(v_edge[1]), hi + r],
        ),
        axis,
    );
    let cylinder = placed(
        polygon_prism(
            [eu + su * r, ev + sv * r],
            r,
            segments as usize,
            lo - 2.0 * r,
            hi + 2.0 * r,
        ),
        axis,
    );
    let tool = meshbool::boolean(&bar, &cylinder, Op::Difference, max_triangles)?;
    if tool.mesh.triangles.is_empty() || !tool.closed {
        return Err("the tool that takes the corner off could not be made as a solid".to_owned());
    }
    let out = meshbool::boolean(solid, &tool.mesh, Op::Difference, max_triangles)?;
    Ok(Rounded {
        mesh: out.mesh,
        closed: out.closed,
        axis,
    })
}

/// The text of the refusal when an edge is not the corner of two flat faces square to each other.
const NOT_SQUARE: &str = "the edge is not the convex edge of two flat faces square to each other";

/// A prism along the third local axis whose base is a convex polygon given counter-clockwise, turned outwards.
fn convex_prism(points: &[[f64; 2]], k0: f64, k1: f64) -> (Vec<P3>, Vec<[u32; 3]>) {
    let n = points.len();
    let mut vertices = Vec::with_capacity(2 * n);
    for k in [k0, k1] {
        for p in points {
            vertices.push([p[0], p[1], k]);
        }
    }
    let top = n as u32;
    let mut triangles = Vec::new();
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        triangles.push([i, j, top + j]);
        triangles.push([i, top + j, top + i]);
    }
    for i in 1..n as u32 - 1 {
        triangles.push([0, i + 1, i]);
        triangles.push([top, top + i, top + i + 1]);
    }
    (vertices, triangles)
}

/// A prism along `axis` over a convex polygon given in the plane across it (the two axes in the order of the cyclic turn), as a solid of triangles turned
/// outwards whichever way round the corners are given.
pub fn prism_over(points: &[[f64; 2]], axis: usize, k0: f64, k1: f64) -> Mesh {
    let mut p = points.to_vec();
    let twice: f64 = (0..p.len())
        .map(|i| {
            let q = p[(i + 1) % p.len()];
            p[i][0] * q[1] - q[0] * p[i][1]
        })
        .sum();
    if twice < 0.0 {
        p.reverse();
    }
    placed(convex_prism(&p, k0, k1), axis)
}

/// Rounds the straight edge from `a` to `b` (millimetres) with a cylinder of `radius_mm` tangent to both faces, whatever angle the two flat faces make
/// (from 20 to 160 degrees between them; a square convex edge is [`round_edge`]).
///
/// The edge must run along an axis and both faces must be flat and parallel to it. A convex edge loses material; a concave one (the inner corner of an L)
/// is filled. The faces are found from the triangles that have a side on the edge: exactly two directions of their normals are accepted. The radius must fit
/// in the faces (the points where the cylinder touches them must lie on them). The tool is the kite from the centre of the cylinder out through both points
/// of contact, made wider than the faces, less the cylinder; the result is the difference (convex) or the union (concave) of the solid and the tool, closed
/// or said not to be.
pub fn round_edge_any(
    solid: &Mesh,
    a: P3,
    b: P3,
    radius_mm: f64,
    segments: u32,
    max_triangles: usize,
) -> Result<Rounded, String> {
    if !SEGMENTS.contains(&segments) {
        return Err(format!(
            "the segments are from {} to {}",
            SEGMENTS.start(),
            SEGMENTS.end()
        ));
    }
    if !(radius_mm.is_finite() && radius_mm > 0.0 && radius_mm < 10_000.0) {
        return Err("the radius must be above zero and under 10 m".to_owned());
    }
    let r = radius_mm * NM;
    let edge = Edge::find(solid, a, b, (0.25 * r).max(1.0e3))?;
    // two faces on planes across two axes, square to each other: the corner of a box
    let on_axis = |n: [f64; 2]| n[0].abs() < 1.0e-9 || n[1].abs() < 1.0e-9;
    let dotn = edge.n1[0] * edge.n2[0] + edge.n1[1] * edge.n2[1];
    let contact = r / (edge.alpha / 2.0).tan();
    edge.fits(contact, "radius")?;
    if !edge.concave && on_axis(edge.n1) && on_axis(edge.n2) && dotn.abs() < 1.0e-9 {
        return round_edge(solid, a, b, radius_mm, segments, max_triangles);
    }
    let centre_at = r / (edge.alpha / 2.0).sin();
    let (d1, d2) = (edge.d1, edge.d2);
    let inward = [d1[0] + d2[0], d1[1] + d2[1]];
    let il = inward[0].hypot(inward[1]);
    let c = [
        edge.e[0] + inward[0] / il * centre_at,
        edge.e[1] + inward[1] / il * centre_at,
    ];
    let [_, t1_out, x, t2_out, _] = edge.wedge(contact, 0.5 * r);
    let (axis, lo, hi) = (edge.axis, edge.lo, edge.hi);
    // beyond the ends of the edge to take off, just short of them to add
    let beyond = if edge.concave { -INTO * r } else { r };
    let bar = prism_over(&[c, t1_out, x, t2_out], axis, lo - beyond, hi + beyond);
    let cylinder = placed(
        polygon_prism(c, r, segments as usize, lo - 2.0 * r, hi + 2.0 * r),
        axis,
    );
    let tool = meshbool::boolean(&bar, &cylinder, Op::Difference, max_triangles)?;
    if tool.mesh.triangles.is_empty() || !tool.closed {
        return Err("the tool that takes the corner off could not be made as a solid".to_owned());
    }
    let tool = sunk(&edge, tool.mesh, r);
    let out = meshbool::boolean(solid, &tool, joined(edge.concave), max_triangles)?;
    Ok(Rounded {
        mesh: out.mesh,
        closed: out.closed,
        axis,
    })
}

/// Chamfers the convex straight edge from `a` to `b` (millimetres): a flat face joins the two faces
/// of the edge, meeting each one `distance_mm` from it. The edge is found as by [`round_edge_any`];
/// a concave one is refused.
pub fn chamfer_edge(
    solid: &Mesh,
    a: P3,
    b: P3,
    distance_mm: f64,
    max_triangles: usize,
) -> Result<Rounded, String> {
    if !(distance_mm.is_finite() && distance_mm > 0.0 && distance_mm < 10_000.0) {
        return Err("the distance must be above zero and under 10 m".to_owned());
    }
    let d = distance_mm * NM;
    let edge = Edge::find(solid, a, b, (0.25 * d).max(1.0e3))?;
    if edge.concave {
        return Err("a concave straight edge is rounded, not chamfered".to_owned());
    }
    edge.fits(d, "distance")?;
    let (axis, lo, hi) = (edge.axis, edge.lo, edge.hi);
    let tool = prism_over(&edge.wedge(d, 0.5 * d), axis, lo - d, hi + d);
    let out = meshbool::boolean(solid, &tool, Op::Difference, max_triangles)?;
    Ok(Rounded {
        mesh: out.mesh,
        closed: out.closed,
        axis,
    })
}

/// A straight edge of a solid with its two flat faces, in the plane across the axis it runs along.
struct Edge<'a> {
    solid: &'a Mesh,
    axis: usize,
    lo: f64,
    hi: f64,
    /// Where the edge is.
    e: [f64; 2],
    /// The outward normals of the two faces.
    n1: [f64; 2],
    n2: [f64; 2],
    /// The way along each face from the edge.
    d1: [f64; 2],
    d2: [f64; 2],
    /// The angle between the two faces.
    alpha: f64,
    /// The faces turn inwards: the material is outside the angle between them.
    concave: bool,
}

impl<'a> Edge<'a> {
    fn find(solid: &'a Mesh, a: P3, b: P3, eps: f64) -> Result<Edge<'a>, String> {
        let differs: Vec<usize> = (0..3).filter(|&k| (a[k] - b[k]).abs() > 1.0e-6).collect();
        let [axis] = differs.as_slice() else {
            return Err("the edge must be a straight line along x, y or z".to_owned());
        };
        let axis = *axis;
        let (iu, iv) = across(axis);
        let (lo, hi) = (a[axis].min(b[axis]) * NM, a[axis].max(b[axis]) * NM);
        let e = [a[iu] * NM, a[iv] * NM];
        // the faces: the triangles with two corners on the line of the edge, the directions of
        // their normals and the way into each face from the edge
        let near = |p: P3| (p[iu] - e[0]).hypot(p[iv] - e[1]) < 1.0e3;
        let mut faces: Vec<([f64; 2], [f64; 2])> = Vec::new();
        for t in &solid.triangles {
            let c = solid.corners(t);
            let on = c.iter().filter(|p| near(**p)).count();
            if on < 2
                || c.iter()
                    .all(|p| p[axis] < lo - 1.0e3 || p[axis] > hi + 1.0e3)
            {
                continue;
            }
            let n = solid.normal(t);
            let len = n.iter().map(|x| x * x).sum::<f64>().sqrt();
            if len < 1.0e-12 || (n[axis] / len).abs() > 1.0e-6 {
                continue;
            }
            let dir = [n[iu] / len, n[iv] / len];
            if faces
                .iter()
                .any(|(m, _)| (m[0] - dir[0]).abs() < 1.0e-6 && (m[1] - dir[1]).abs() < 1.0e-6)
            {
                continue;
            }
            let Some(third) = c.iter().find(|p| !near(**p)) else {
                continue;
            };
            let way = [-dir[1], dir[0]];
            let side = (third[iu] - e[0]) * way[0] + (third[iv] - e[1]) * way[1];
            let d = if side >= 0.0 { way } else { [-way[0], -way[1]] };
            faces.push((dir, d));
        }
        let [(n1, d1), (n2, d2)] = faces.as_slice() else {
            return Err(NOT_SQUARE.to_owned());
        };
        let (n1, n2, d1, d2) = (*n1, *n2, *d1, *d2);
        let sum = [n1[0] + n2[0], n1[1] + n2[1]];
        let sum_len = sum[0].hypot(sum[1]);
        if sum_len < 1.0e-6 || (n1[0] * n2[1] - n1[1] * n2[0]).abs() < 1.0e-6 {
            return Err("the two faces of the edge are parallel".to_owned());
        }
        let bis = [sum[0] / sum_len, sum[1] / sum_len];
        // the material lies on the inner side of the bisector of the normals and not on the outer
        let mid = (lo + hi) / 2.0;
        let probe = |s: f64| {
            let mut p = [0.0; 3];
            p[iu] = e[0] + s * eps * bis[0];
            p[iv] = e[1] + s * eps * bis[1];
            p[axis] = mid;
            p
        };
        let inside = meshbool::contains_each(solid, &[probe(-1.0), probe(1.0)]);
        if inside != [true, false] {
            return Err(NOT_SQUARE.to_owned());
        }
        // the face of one runs away from the normal of the other at a convex edge
        let concave = d1[0] * n2[0] + d1[1] * n2[1] > 0.0;
        let dotn = n1[0] * n2[0] + n1[1] * n2[1];
        let alpha = std::f64::consts::PI - dotn.clamp(-1.0, 1.0).acos();
        let limits = 20.0f64.to_radians()..=160.0f64.to_radians();
        if !limits.contains(&alpha) {
            return Err("the faces of the edge make an angle outside 20 to 160 degrees".to_owned());
        }
        Ok(Edge {
            solid,
            axis,
            lo,
            hi,
            e,
            n1,
            n2,
            d1,
            d2,
            alpha,
            concave,
        })
    }

    /// Refuses a `what` that reaches beyond one of the two faces.
    fn fits(&self, reach: f64, what: &str) -> Result<(), String> {
        let (iu, iv) = across(self.axis);
        let near = |p: P3| (p[iu] - self.e[0]).hypot(p[iv] - self.e[1]) < 1.0e3;
        // some vertex of each face reaches at least as far
        for (n, d) in [(self.n1, self.d1), (self.n2, self.d2)] {
            let mut best = 0.0f64;
            // the triangles of the plane of the face, and the ones joined to the edge through them
            let flat: Vec<&[u32; 3]> = self
                .solid
                .triangles
                .iter()
                .filter(|t| {
                    let m = self.solid.normal(t);
                    let len = m.iter().map(|x| x * x).sum::<f64>().sqrt();
                    len >= 1.0e-12
                        && (m[iu] / len - n[0]).abs() <= 1.0e-6
                        && (m[iv] / len - n[1]).abs() <= 1.0e-6
                        && self.solid.corners(t).iter().all(|p| {
                            ((p[iu] - self.e[0]) * n[0] + (p[iv] - self.e[1]) * n[1]).abs() < 1.0e3
                        })
                })
                .collect();
            let mut reached = vec![false; self.solid.vertices.len()];
            let mut taken = vec![false; flat.len()];
            for (i, t) in flat.iter().enumerate() {
                if self.solid.corners(t).iter().filter(|p| near(**p)).count() >= 2 {
                    taken[i] = true;
                    t.iter().for_each(|&v| reached[v as usize] = true);
                }
            }
            let mut grew = true;
            while grew {
                grew = false;
                for (i, t) in flat.iter().enumerate() {
                    if !taken[i] && t.iter().any(|&v| reached[v as usize]) {
                        taken[i] = true;
                        grew = true;
                        t.iter().for_each(|&v| reached[v as usize] = true);
                    }
                }
            }
            for (i, t) in flat.iter().enumerate() {
                if !taken[i] {
                    continue;
                }
                for p in self.solid.corners(t) {
                    best = best.max((p[iu] - self.e[0]) * d[0] + (p[iv] - self.e[1]) * d[1]);
                }
            }
            if best < reach {
                return Err(format!("the {what} does not fit in the faces of the edge"));
            }
        }
        Ok(())
    }

    /// The corners of the tool over the edge: the point of one face `reach` from the edge, the
    /// same moved `over` away from the material side that stays, the corner beyond the edge, and
    /// the two of the other face.
    fn wedge(&self, reach: f64, over: f64) -> [[f64; 2]; 5] {
        let (e, n1, n2) = (self.e, self.n1, self.n2);
        let s = if self.concave { -over } else { over };
        let dotn = n1[0] * n2[0] + n1[1] * n2[1];
        let t1 = [e[0] + self.d1[0] * reach, e[1] + self.d1[1] * reach];
        let t2 = [e[0] + self.d2[0] * reach, e[1] + self.d2[1] * reach];
        [
            t1,
            [t1[0] + s * n1[0], t1[1] + s * n1[1]],
            [
                e[0] + s * (n1[0] + n2[0]) / (1.0 + dotn),
                e[1] + s * (n1[1] + n2[1]) / (1.0 + dotn),
            ],
            [t2[0] + s * n2[0], t2[1] + s * n2[1]],
            t2,
        ]
    }
}

/// How far the tool that fills a concave edge goes into the material, as a part of the radius or
/// of the distance: its faces would otherwise touch the faces of the solid along whole lines.
const INTO: f64 = 2.0e-4;

/// The tool of a concave edge, moved into the material; the one of a convex edge as it is.
fn sunk(edge: &Edge<'_>, tool: Mesh, size: f64) -> Mesh {
    if !edge.concave {
        return tool;
    }
    let (iu, iv) = across(edge.axis);
    let dotn = edge.n1[0] * edge.n2[0] + edge.n1[1] * edge.n2[1];
    let k = INTO * size / (1.0 + dotn);
    let by = [k * (edge.n1[0] + edge.n2[0]), k * (edge.n1[1] + edge.n2[1])];
    tool.mapped(|p| {
        let mut q = p;
        q[iu] -= by[0];
        q[iv] -= by[1];
        q
    })
}

/// What is done with the tool: taken off a convex edge, added to a concave one.
fn joined(concave: bool) -> Op {
    if concave {
        Op::Union
    } else {
        Op::Difference
    }
}

/// The text of the refusal when a circle is not the convex rim of a flat face and a cylinder.
const NOT_RIM: &str =
    "the circle is not the convex rim of a flat face and a cylinder about the axis, square to each other";

/// A solid of revolution about the line through `(cu, cv)` along the local third axis: the polygon
/// of `(distance from the axis, height)` points turned round in `n` columns, the first column
/// `phase` of a step off the first local axis so that no corner lies on a flat face. Turned
/// outwards whichever way round the polygon is given.
fn revolved(
    polygon: &[[f64; 2]],
    cu: f64,
    cv: f64,
    n: usize,
    phase: f64,
) -> (Vec<P3>, Vec<[u32; 3]>) {
    let m = polygon.len();
    let mut vertices = Vec::with_capacity(m * n);
    for p in polygon {
        for i in 0..n {
            let a = std::f64::consts::TAU * (i as f64 + phase) / n as f64;
            vertices.push([cu + p[0] * a.cos(), cv + p[0] * a.sin(), p[1]]);
        }
    }
    let at = |k: usize, i: usize| (k * n + i % n) as u32;
    let mut triangles = Vec::with_capacity(2 * m * n);
    for k in 0..m {
        let k1 = (k + 1) % m;
        for i in 0..n {
            triangles.push([at(k, i), at(k, i + 1), at(k1, i + 1)]);
            triangles.push([at(k, i), at(k1, i + 1), at(k1, i)]);
        }
    }
    let probe = Mesh {
        vertices: vertices.clone(),
        triangles: triangles.clone(),
    };
    if probe.volume_nm3() < 0.0 {
        for t in &mut triangles {
            t.swap(1, 2);
        }
    }
    (vertices, triangles)
}

/// Rounds the circular edge of radius `circle_mm` about the line through `centre` along `axis`
/// (`centre` lies on the plane of the edge) with a quarter of a torus of the radius `radius_mm`.
///
/// The edge must be the convex rim of a flat face square to the axis and a cylinder about it: the
/// outer rim of a boss or a disc (the material inside the circle) or the rim of a hole (the
/// material outside it). Which of the four quarters round the edge holds the material is found by
/// looking at what lies inside the solid beside the edge at three places round the circle, and
/// the rim is refused unless exactly one quarter is inside everywhere. The tool that takes the corner
/// off is the corner of the profile less the circle of the fillet, turned round the axis (made
/// here as a closed solid of triangles, `segments` columns round the axis and a quarter of
/// `segments` steps along the arc, inscribed in the circle like the cylinder of [`round_edge`]),
/// and it is taken off the solid with [`crate::meshbool`], so the result is a closed solid or the
/// answer says it is not. The radius of the fillet must be smaller than the circle for the outer rim.
pub fn round_rim(
    solid: &Mesh,
    centre: P3,
    axis: usize,
    circle_mm: f64,
    radius_mm: f64,
    segments: u32,
    max_triangles: usize,
) -> Result<Rounded, String> {
    let steps = ((segments / 4).max(4)) as usize;
    rim(
        solid,
        centre,
        axis,
        circle_mm,
        radius_mm,
        segments,
        steps,
        max_triangles,
    )
}

/// Chamfers the circular edge of [`round_rim`]: the two faces are joined by a cone that meets each
/// one `distance_mm` from the edge. Convex rims lose material and concave ones gain it.
pub fn chamfer_rim(
    solid: &Mesh,
    centre: P3,
    axis: usize,
    circle_mm: f64,
    distance_mm: f64,
    segments: u32,
    max_triangles: usize,
) -> Result<Rounded, String> {
    rim(
        solid,
        centre,
        axis,
        circle_mm,
        distance_mm,
        segments,
        1,
        max_triangles,
    )
}

/// The rim with `steps` flat pieces across it (one is a chamfer).
#[allow(clippy::too_many_arguments)]
fn rim(
    solid: &Mesh,
    centre: P3,
    axis: usize,
    circle_mm: f64,
    radius_mm: f64,
    segments: u32,
    steps: usize,
    max_triangles: usize,
) -> Result<Rounded, String> {
    if axis > 2 {
        return Err("the axis is 0 for x, 1 for y or 2 for z".to_owned());
    }
    if !SEGMENTS.contains(&segments) {
        return Err(format!(
            "the segments are from {} to {}",
            SEGMENTS.start(),
            SEGMENTS.end()
        ));
    }
    for (value, what) in [(circle_mm, "circle"), (radius_mm, "radius")] {
        if !(value.is_finite() && value > 0.0 && value < 10_000.0) {
            return Err(format!("the {what} must be above zero and under 10 m"));
        }
    }
    if centre.iter().any(|c| !c.is_finite() || c.abs() > 1.0e6) {
        return Err("the centre has a place that is not valid".to_owned());
    }
    let (iu, iv) = across(axis);
    let (cu, cv, h0) = (centre[iu] * NM, centre[iv] * NM, centre[axis] * NM);
    let (big, r) = (circle_mm * NM, radius_mm * NM);
    let eps = (0.25 * r).max(1.0e3);
    let signs = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
    // the quarter of the profile that is alone: the material of a convex rim, the empty one of a
    // concave one
    let mut found: Option<((f64, f64), bool)> = None;
    for angle in [
        0.3,
        0.3 + std::f64::consts::FRAC_PI_2,
        0.3 + std::f64::consts::PI,
    ] {
        let (sin, cos) = angle.sin_cos();
        let probes: Vec<P3> = signs
            .iter()
            .map(|&(sr, sh)| {
                let rho = big + sr * eps;
                let mut p = [0.0; 3];
                p[iu] = cu + rho * cos;
                p[iv] = cv + rho * sin;
                p[axis] = h0 + sh * eps;
                p
            })
            .collect();
        let inside = meshbool::contains_each(solid, &probes);
        let concave = match inside.iter().filter(|&&x| x).count() {
            1 => false,
            3 => true,
            _ => return Err(NOT_RIM.to_owned()),
        };
        let at = inside.iter().position(|&x| x != concave).unwrap_or(0);
        let here = (signs[at], concave);
        match found {
            None => found = Some(here),
            Some(first) if first != here => return Err(NOT_RIM.to_owned()),
            Some(_) => {}
        }
    }
    let ((sr, sh), concave) = found.unwrap_or(((1.0, 1.0), false));
    if sr < 0.0 && r >= big {
        return Err("the radius of the fillet must be smaller than the circle".to_owned());
    }
    if !concave {
        // both faces of a convex rim must reach as far from the edge as they are cut
        let reach = 0.999 * r;
        let probes: Vec<P3> = [
            (big + sr * eps, h0 + sh * reach),
            (big + sr * reach, h0 + sh * eps),
        ]
        .iter()
        .map(|&(rho, height)| {
            let (sin, cos) = 0.3f64.sin_cos();
            let mut p = [0.0; 3];
            p[iu] = cu + rho * cos;
            p[iv] = cv + rho * sin;
            p[axis] = height;
            p
        })
        .collect();
        if meshbool::contains_each(solid, &probes).contains(&false) {
            return Err("the radius does not fit in the faces of the edge".to_owned());
        }
    }
    // the profile of the tool in (distance from the axis, height): the square at the corner of
    // the edge, reaching `over` outside the material and `r` into it, less the circle of the
    // fillet, whose centre is `r` into the material from both faces
    let over = (0.5 * r).min(0.5 * big);
    let centre_at = [big + sr * r, h0 + sh * r];
    let first = [0.0, -sh];
    let last = [-sr, 0.0];
    let mut polygon: Vec<[f64; 2]> = vec![
        [big - sr * over, h0 - sh * over],
        [big + sr * r, h0 - sh * over],
    ];
    for k in 0..=steps {
        let t = std::f64::consts::FRAC_PI_2 * k as f64 / steps as f64;
        let (sin, cos) = t.sin_cos();
        polygon.push([
            centre_at[0] + r * (first[0] * cos + last[0] * sin),
            centre_at[1] + r * (first[1] * cos + last[1] * sin),
        ]);
    }
    polygon.push([big - sr * over, h0 + sh * r]);
    if polygon.iter().any(|p| p[0] <= 0.0) {
        return Err("the radius does not fit inside the circle".to_owned());
    }
    if concave {
        for p in &mut polygon {
            p[0] -= sr * INTO * r;
            p[1] -= sh * INTO * r;
        }
    }
    let tool = placed(revolved(&polygon, cu, cv, segments as usize, 0.37), axis);
    if tool.triangles.len() > max_triangles || !meshbool::is_closed(&tool.triangles) {
        return Err("the tool that takes the corner off could not be made as a solid".to_owned());
    }
    let out = meshbool::boolean(solid, &tool, joined(concave), max_triangles)?;
    Ok(Rounded {
        mesh: out.mesh,
        closed: out.closed,
        axis,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(side: f64) -> Mesh {
        placed(cuboid([0.0; 3], [side * NM; 3]), 2)
    }

    fn mm3(m: &Mesh) -> f64 {
        m.volume_nm3() / 1.0e18
    }

    /// The volume a quarter fillet of radius `r` takes from an edge `len` long.
    fn taken(r: f64, len: f64) -> f64 {
        (1.0 - std::f64::consts::PI / 4.0) * r * r * len
    }

    #[test]
    fn a_vertical_edge_of_a_cube_is_rounded() {
        let c = cube(10.0);
        let r = round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 64, 400_000).unwrap();
        assert!(r.closed);
        assert_eq!(r.axis, 2);
        let want = 1000.0 - taken(2.0, 10.0);
        assert!(
            (mm3(&r.mesh) - want).abs() < 0.25,
            "{} {want}",
            mm3(&r.mesh)
        );
        // more segments follow the circle more closely
        let finer =
            round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 256, 400_000).unwrap();
        assert!((mm3(&finer.mesh) - want).abs() < (mm3(&r.mesh) - want).abs() + 1.0e-6);
    }

    #[test]
    fn edges_along_each_axis_and_each_corner_give_the_same_volume() {
        let c = cube(10.0);
        let want = 1000.0 - taken(1.5, 10.0);
        for (a, b) in [
            ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            ([10.0, 0.0, 10.0], [10.0, 10.0, 10.0]),
            ([0.0, 10.0, 0.0], [0.0, 10.0, 10.0]),
            ([0.0, 0.0, 10.0], [10.0, 0.0, 10.0]),
        ] {
            let r = round_edge(&c, a, b, 1.5, 64, 400_000).unwrap();
            assert!(r.closed, "{a:?}");
            assert!((mm3(&r.mesh) - want).abs() < 0.2, "{a:?} {}", mm3(&r.mesh));
        }
    }

    #[test]
    fn two_edges_one_after_the_other() {
        let c = cube(10.0);
        let one = round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 32, 400_000).unwrap();
        let two = round_edge(
            &one.mesh,
            [0.0, 10.0, 0.0],
            [0.0, 10.0, 10.0],
            2.0,
            32,
            400_000,
        )
        .unwrap();
        assert!(two.closed);
        let want = 1000.0 - 2.0 * taken(2.0, 10.0);
        assert!((mm3(&two.mesh) - want).abs() < 0.5, "{}", mm3(&two.mesh));
    }

    #[test]
    fn what_is_not_a_convex_edge_is_refused() {
        let c = cube(10.0);
        // not along an axis
        assert!(round_edge(&c, [0.0; 3], [10.0, 10.0, 0.0], 1.0, 32, 400_000).is_err());
        // a point (no length)
        assert!(round_edge(&c, [0.0; 3], [0.0; 3], 1.0, 32, 400_000).is_err());
        // in the middle of a face: four quarters inside
        let err = round_edge(&c, [5.0, 5.0, 2.0], [5.0, 5.0, 8.0], 1.0, 32, 400_000).unwrap_err();
        assert!(err.contains("convex edge"), "{err}");
        // outside the solid: none inside
        assert!(round_edge(&c, [20.0, 20.0, 0.0], [20.0, 20.0, 10.0], 1.0, 32, 400_000).is_err());
        // bad numbers
        assert!(round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 0.0, 32, 400_000).is_err());
        assert!(round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 1.0, 4, 400_000).is_err());
        assert!(round_edge(
            &c,
            [f64::NAN, 10.0, 0.0],
            [10.0, 10.0, 10.0],
            1.0,
            32,
            400_000
        )
        .is_err());
    }

    /// A prism 10 mm tall over the parallelogram with a 45 degree corner at the origin and a 135 degree one at (10, 0), in mm.
    fn slanted() -> Mesh {
        let h = 10.0 / 2.0f64.sqrt();
        let pts = [[0.0, 0.0], [10.0, 0.0], [10.0 + h, h], [h, h]].map(|p| [p[0] * NM, p[1] * NM]);
        prism_over(&pts, 2, 0.0, 10.0 * NM)
    }

    /// The area a cylinder of radius `r` takes from a corner of `alpha` degrees, in square millimetres: the kite less the sector.
    fn corner_area(r: f64, alpha: f64) -> f64 {
        let a = alpha.to_radians();
        r * r * (1.0 / (a / 2.0).tan() - (std::f64::consts::PI - a) / 2.0)
    }

    #[test]
    fn an_edge_that_is_not_square_is_rounded_with_the_cylinder_tangent_to_both_faces() {
        let m = slanted();
        let whole = mm3(&m);
        let h = 10.0 / 2.0f64.sqrt();
        assert!((whole - 10.0 * h * 10.0).abs() < 1.0e-6, "{whole}");
        for (edge, alpha, r) in [
            ([0.0, 0.0], 45.0, 1.0),
            ([10.0, 0.0], 135.0, 2.0),
            ([0.0, 0.0], 45.0, 2.0),
        ] {
            let out = round_edge_any(
                &m,
                [edge[0], edge[1], 0.0],
                [edge[0], edge[1], 10.0],
                r,
                256,
                400_000,
            )
            .unwrap_or_else(|e| panic!("{edge:?}: {e}"));
            assert!(out.closed && out.axis == 2);
            let want = whole - corner_area(r, alpha) * 10.0;
            let got = mm3(&out.mesh);
            assert!(
                (got - want).abs() / want < 0.003,
                "{edge:?} {alpha}: {got} {want}"
            );
        }
        // the 90 degree corners of a cube go the way they always went
        let c = cube(10.0);
        let any =
            round_edge_any(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 64, 400_000).unwrap();
        let old = round_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 64, 400_000).unwrap();
        assert_eq!(any, old);
    }

    #[test]
    fn an_edge_that_is_not_a_corner_of_two_flat_faces_is_refused() {
        let m = slanted();
        // a radius that does not reach the contact points (the faces are 10 mm long: the tangent length at 45 degrees is r / tan 22.5)
        let big = round_edge_any(&m, [0.0, 0.0, 0.0], [0.0, 0.0, 10.0], 5.0, 64, 400_000);
        assert!(big.unwrap_err().contains("does not fit"));
        // the middle of a face is no edge
        assert!(round_edge_any(&m, [5.0, 0.0, 0.0], [5.0, 0.0, 10.0], 1.0, 64, 400_000).is_err());
        // an edge that does not run along an axis
        assert!(round_edge_any(&m, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 1.0, 64, 400_000).is_err());
    }

    /// A closed cylinder of `n` sides (the polygon of `polygon_prism`, inscribed) about the line
    /// through `(cu, cv)` along z, from `z0` to `z1`, in nanometres.
    fn cylinder(cu: f64, cv: f64, radius_mm: f64, n: usize, z0: f64, z1: f64) -> Mesh {
        placed(
            polygon_prism([cu, cv], radius_mm * NM, n, z0 * NM, z1 * NM),
            2,
        )
    }

    /// The volume a quarter of a torus fillet of radius `r` takes from a rim of radius `big`: the
    /// corner of the profile turned round the axis (its centroid lies `0.2232 r` inside the wall).
    fn taken_rim(big: f64, r: f64, outer: bool) -> f64 {
        let area = (1.0 - std::f64::consts::PI / 4.0) * r * r;
        let c = (5.0 / 6.0 - std::f64::consts::PI / 4.0) / (1.0 - std::f64::consts::PI / 4.0) * r;
        let rho = if outer { big - c } else { big + c };
        std::f64::consts::TAU * rho * area
    }

    #[test]
    fn the_circular_rim_of_a_cylinder_is_rounded() {
        let solid = cylinder(0.0, 0.0, 10.0, 96, 0.0, 20.0);
        let before = mm3(&solid);
        let r = round_rim(&solid, [0.0, 0.0, 20.0], 2, 10.0, 2.0, 96, 800_000).unwrap();
        assert!(r.closed);
        assert_eq!(r.axis, 2);
        let want = before - taken_rim(10.0, 2.0, true);
        assert!((mm3(&r.mesh) - want).abs() < 0.8, "{} {want}", mm3(&r.mesh));
        // the bottom rim too, which has the material above it
        let low = round_rim(&solid, [0.0, 0.0, 0.0], 2, 10.0, 2.0, 96, 800_000).unwrap();
        assert!(low.closed);
        assert!((mm3(&low.mesh) - want).abs() < 0.8);
        // both ends rounded: the second rim of the result is still the rim it was
        let both = round_rim(&r.mesh, [0.0, 0.0, 0.0], 2, 10.0, 2.0, 96, 800_000).unwrap();
        assert!(both.closed);
        assert!((mm3(&both.mesh) - (before - 2.0 * taken_rim(10.0, 2.0, true))).abs() < 1.2);
    }

    #[test]
    fn the_rim_of_a_hole_is_rounded() {
        // a block of 40 by 40 by 10 mm with a hole of radius 10 mm through its middle
        let block = placed(cuboid([0.0; 3], [40.0 * NM, 40.0 * NM, 10.0 * NM]), 2);
        let hole = cylinder(20.0 * NM, 20.0 * NM, 10.0, 96, -1.0, 11.0);
        let holed = meshbool::boolean(&block, &hole, Op::Difference, 800_000).unwrap();
        assert!(holed.closed);
        let before = mm3(&holed.mesh);
        let r = round_rim(&holed.mesh, [20.0, 20.0, 10.0], 2, 10.0, 2.0, 96, 800_000).unwrap();
        assert!(r.closed);
        let want = before - taken_rim(10.0, 2.0, false);
        assert!((mm3(&r.mesh) - want).abs() < 0.8, "{} {want}", mm3(&r.mesh));
    }

    #[test]
    fn a_circle_that_is_not_the_rim_of_a_flat_face_and_a_cylinder_is_refused() {
        let solid = cylinder(0.0, 0.0, 10.0, 96, 0.0, 20.0);
        // halfway up the wall there is no edge
        let e = round_rim(&solid, [0.0, 0.0, 10.0], 2, 10.0, 2.0, 96, 800_000).unwrap_err();
        assert!(e.contains("convex rim"), "{e}");
        // a circle that does not run along the wall
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 2, 7.0, 2.0, 96, 800_000).is_err());
        // a fillet as big as the circle, a bad axis, a bad number
        let e = round_rim(&solid, [0.0, 0.0, 20.0], 2, 10.0, 10.0, 96, 800_000).unwrap_err();
        assert!(e.contains("smaller than the circle"), "{e}");
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 3, 10.0, 2.0, 96, 800_000).is_err());
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 2, 10.0, 0.0, 96, 800_000).is_err());
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 2, f64::NAN, 2.0, 96, 800_000).is_err());
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 2, 10.0, 2.0, 3, 800_000).is_err());
        // the wrong axis: the edge is not a rim about x
        assert!(round_rim(&solid, [0.0, 0.0, 20.0], 0, 10.0, 2.0, 96, 800_000).is_err());
    }

    #[test]
    fn the_same_rim_gives_the_same_solid() {
        let solid = cylinder(0.0, 0.0, 10.0, 64, 0.0, 12.0);
        let a = round_rim(&solid, [0.0, 0.0, 12.0], 2, 10.0, 1.5, 64, 800_000).unwrap();
        let b = round_rim(&solid, [0.0, 0.0, 12.0], 2, 10.0, 1.5, 64, 800_000).unwrap();
        assert_eq!(a.mesh, b.mesh);
    }

    /// An L: a box of 20 by 20 by 10 mm less the quarter beyond 10 mm in x and in y.
    fn corner_piece() -> Mesh {
        let big = placed(cuboid([0.0; 3], [20.0 * NM, 20.0 * NM, 10.0 * NM]), 2);
        let cut = placed(
            cuboid(
                [10.0 * NM, 10.0 * NM, -NM],
                [25.0 * NM, 25.0 * NM, 11.0 * NM],
            ),
            2,
        );
        meshbool::boolean(&big, &cut, Op::Difference, 400_000)
            .unwrap()
            .mesh
    }

    #[test]
    fn a_square_edge_is_chamfered() {
        let c = cube(10.0);
        let r = chamfer_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 2.0, 400_000).unwrap();
        assert!(r.closed);
        assert!((mm3(&r.mesh) - 980.0).abs() < 1.0e-3, "{}", mm3(&r.mesh));
        assert!(chamfer_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 12.0, 400_000).is_err());
        assert!(chamfer_edge(&c, [10.0, 10.0, 0.0], [10.0, 10.0, 10.0], 0.0, 400_000).is_err());
    }

    #[test]
    fn an_inner_corner_is_rounded_by_filling_it() {
        let l = corner_piece();
        let before = mm3(&l);
        let (a, b) = ([10.0, 10.0, 0.0], [10.0, 10.0, 10.0]);
        let r = round_edge_any(&l, a, b, 3.0, 128, 400_000).unwrap();
        assert!(r.closed);
        let added = mm3(&r.mesh) - before;
        assert!((added - taken(3.0, 10.0)).abs() < 0.1, "{added}");
        assert!(chamfer_edge(&l, a, b, 3.0, 400_000).is_err());
    }

    /// A disc of radius 10 and height 4 with a boss of radius 4 up to height 10.
    fn boss() -> Mesh {
        let disc = placed(polygon_prism([0.0, 0.0], 10.0 * NM, 96, 0.0, 4.0 * NM), 2);
        let pin = revolved(
            &[
                [1.0e3, 3.0 * NM],
                [4.0 * NM, 3.0 * NM],
                [4.0 * NM, 10.0 * NM],
                [1.0e3, 10.0 * NM],
            ],
            0.0,
            0.0,
            96,
            0.37,
        );
        meshbool::boolean(&disc, &placed(pin, 2), Op::Union, 400_000)
            .unwrap()
            .mesh
    }

    #[test]
    fn the_root_of_a_boss_is_filled_with_a_fillet_and_with_a_chamfer() {
        let solid = boss();
        let before = mm3(&solid);
        let fillet = round_rim(&solid, [0.0, 0.0, 4.0], 2, 4.0, 1.0, 96, 400_000).unwrap();
        assert!(fillet.closed);
        let ring = 2.0 * std::f64::consts::PI * 4.22;
        let added = mm3(&fillet.mesh) - before;
        assert!(
            (added - (1.0 - std::f64::consts::PI / 4.0) * ring).abs() < 0.3,
            "{added}"
        );
        let flat = chamfer_rim(&solid, [0.0, 0.0, 4.0], 2, 4.0, 1.0, 96, 400_000).unwrap();
        assert!(flat.closed);
        let added = mm3(&flat.mesh) - before;
        // half a square millimetre round a circle a third of a millimetre out from the boss
        assert!((added - 0.5 * 2.0 * std::f64::consts::PI * (4.0 + 1.0 / 3.0)).abs() < 0.3);
    }

    #[test]
    fn a_radius_over_the_thickness_is_refused_on_a_box_edge_and_on_a_rim() {
        let plate = placed(cuboid([0.0; 3], [20.0 * NM, 20.0 * NM, 2.0 * NM]), 2);
        let edge = round_edge_any(
            &plate,
            [20.0, 0.0, 2.0],
            [20.0, 20.0, 2.0],
            5.0,
            64,
            400_000,
        );
        assert!(edge.unwrap_err().contains("does not fit"));
        let disc = cylinder(0.0, 0.0, 10.0, 96, 0.0, 1.0);
        let rim = round_rim(&disc, [0.0, 0.0, 1.0], 2, 10.0, 2.0, 96, 800_000);
        assert!(rim.unwrap_err().contains("does not fit"));
    }
}
