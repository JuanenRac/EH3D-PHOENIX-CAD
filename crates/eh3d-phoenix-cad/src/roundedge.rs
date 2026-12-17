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
        return Err(
            "the edge is not the convex edge of two flat faces square to each other".to_owned(),
        );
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
}
