// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/draft.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Draft: the side faces of a solid of triangles lean by an angle so that the part comes out of a
//! mould (or a print leaves its support) without scraping.
//!
//! The pull direction is an axis and the neutral plane is the plane across it where nothing
//! moves. A face is a side face when its normal is within a tenth of a unit of square to the axis
//! (about 5.7 degrees); every vertex of a side face that lies on the pull side of the neutral
//! plane is moved across the axis by the distance from the plane times the tangent of the angle,
//! inwards for a positive angle, so that each side face stays flat and tilts by the angle (the
//! displacement of a corner where two side faces meet solves both faces at once). The flat faces
//! square to the axis stay flat, because nothing moves along the axis, and the triangles are the
//! same ones, so a closed surface stays closed.
//!
//! A side face that crosses the neutral plane is refused (cut the solid there with `mesh-clip`
//! first): the lower part would stay and the upper part would lean, which no angle describes.
//! Vertices at the same place move together.

use std::collections::HashMap;

use crate::mesh::{Mesh, P3};
use crate::meshbool;

const NM: f64 = 1.0e6;

/// The largest angle accepted, in degrees.
pub const ANGLE_MAX: f64 = 30.0;

/// How far from square to the axis a face may be and still lean (the component of its unit
/// normal along the axis).
pub const SIDE_LIMIT: f64 = 0.1;

/// A distance under which a vertex is on the neutral plane, in nanometres.
const ON_PLANE: f64 = 1.0;

/// The solid with a draft.
#[derive(Debug, Clone, PartialEq)]
pub struct Drafted {
    /// The solid with its side faces leaning.
    pub mesh: Mesh,
    /// How many places of the surface moved.
    pub moved: usize,
    /// Whether it is a closed surface.
    pub closed: bool,
}

fn key(p: P3) -> [u64; 3] {
    // the same place gives the same bits, and -0.0 is 0.0
    let bits = |x: f64| if x == 0.0 { 0 } else { x.to_bits() };
    [bits(p[0]), bits(p[1]), bits(p[2])]
}

/// Leans the side faces of `solid` by `angle_deg` about the plane at `neutral_mm` across `axis`
/// (0 for x, 1 for y, 2 for z), on the side of larger coordinates. A positive angle makes the solid
/// narrower away from the plane, a negative one wider.
pub fn draft(
    solid: &Mesh,
    axis: usize,
    neutral_mm: f64,
    angle_deg: f64,
) -> Result<Drafted, String> {
    if axis > 2 {
        return Err("the axis is 0 for x, 1 for y or 2 for z".to_owned());
    }
    if !angle_deg.is_finite() || angle_deg == 0.0 || angle_deg.abs() > ANGLE_MAX {
        return Err(format!(
            "the angle must be a number other than 0 and at most {ANGLE_MAX} degrees either way"
        ));
    }
    if !neutral_mm.is_finite() {
        return Err("the neutral plane must be a number".to_owned());
    }
    if solid.triangles.is_empty() {
        return Err("the solid has no triangles".to_owned());
    }
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let neutral = neutral_mm * NM;
    let tangent = angle_deg.to_radians().tan();
    // for each place: the sums over its side faces of the unit normal across the axis (the
    // weight is the area, so the normals of tiny triangles count for little)
    let mut places: HashMap<[u64; 3], [f64; 6]> = HashMap::new();
    for t in &solid.triangles {
        let [a, b, c] = solid.corners(t);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !len.is_finite() || len == 0.0 {
            continue;
        }
        if (n[axis] / len).abs() >= SIDE_LIMIT {
            continue;
        }
        let across = (n[u] * n[u] + n[v] * n[v]).sqrt();
        if across == 0.0 {
            continue;
        }
        let (nu, nv) = (n[u] / across, n[v] / across);
        let heights = [a[axis] - neutral, b[axis] - neutral, c[axis] - neutral];
        if heights.iter().any(|h| *h > ON_PLANE) && heights.iter().any(|h| *h < -ON_PLANE) {
            return Err(
                "a side face crosses the neutral plane: cut the solid there first".to_owned(),
            );
        }
        for p in [a, b, c] {
            let s = places.entry(key(p)).or_insert([0.0; 6]);
            // weights: the number of side triangles at the place, so the sums are of unit normals
            s[0] += nu * nu;
            s[1] += nu * nv;
            s[2] += nv * nv;
            s[3] += nu;
            s[4] += nv;
            s[5] += 1.0;
        }
    }
    let mut mesh = solid.clone();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &solid.vertices {
        for (k, (l, h)) in lo.iter_mut().zip(hi.iter_mut()).enumerate() {
            *l = l.min(p[k]);
            *h = h.max(p[k]);
        }
    }
    let half_width = 0.5 * (hi[u] - lo[u]).min(hi[v] - lo[v]);
    let mut shifts: HashMap<[u64; 3], [f64; 2]> = HashMap::new();
    for (k, s) in &places {
        let p = [
            f64::from_bits(k[0]),
            f64::from_bits(k[1]),
            f64::from_bits(k[2]),
        ];
        let h = p[axis] - neutral;
        if h <= ON_PLANE {
            continue;
        }
        let t = -h * tangent;
        let (a, b, c) = (s[0], s[1], s[2]);
        let det = a * c - b * b;
        let (bu, bv) = (t * s[3], t * s[4]);
        let shift = if det > 1.0e-9 * (a + c) * (a + c) {
            [(c * bu - b * bv) / det, (a * bv - b * bu) / det]
        } else {
            // every side face there is square to one direction: its first sums say which
            let norm = (s[3] * s[3] + s[4] * s[4]).sqrt();
            let d = if norm > 1.0e-12 {
                [s[3] / norm, s[4] / norm]
            } else {
                [1.0, 0.0]
            };
            let along = (bu * d[0] + bv * d[1]) / (a + c).max(1.0e-12);
            [along * d[0], along * d[1]]
        };
        if shift[0].is_finite() && shift[1].is_finite() {
            if shift[0].hypot(shift[1]) >= half_width {
                return Err(
                    "the draft turns the solid inside out: the angle is too large for its width"
                        .to_owned(),
                );
            }
            shifts.insert(*k, shift);
        }
    }
    for p in &mut mesh.vertices {
        if let Some(shift) = shifts.get(&key(*p)) {
            p[u] += shift[0];
            p[v] += shift[1];
        }
    }
    if shifts.is_empty() {
        return Err("no side face lies on the pull side of the neutral plane".to_owned());
    }
    // walls that lean past each other turn over the faces between them, whatever the whole solid
    // still weighs
    let turned = solid.triangles.iter().any(|t| {
        let (before, after) = (solid.normal(t), mesh.normal(t));
        before.iter().zip(after).map(|(a, b)| a * b).sum::<f64>() < 0.0
    });
    if turned {
        return Err(
            "the draft turns the solid inside out: the angle is too large for a thin part of it"
                .to_owned(),
        );
    }
    if mesh.volume_nm3() <= 0.0 {
        return Err("the draft turns the solid inside out: the angle is too large".to_owned());
    }
    let closed = meshbool::is_closed(&mesh.triangles);
    Ok(Drafted {
        mesh,
        moved: shifts.len(),
        closed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `lo` to `hi` in millimetres.
    fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
        let vertices: Vec<P3> = (0..8)
            .map(|i| {
                [
                    NM * if i & 1 == 0 { lo[0] } else { hi[0] },
                    NM * if i & 2 == 0 { lo[1] } else { hi[1] },
                    NM * if i & 4 == 0 { lo[2] } else { hi[2] },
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
        Mesh {
            vertices,
            triangles,
        }
    }

    fn mm3(m: &Mesh) -> f64 {
        m.volume_nm3() / 1.0e18
    }

    fn frustum(height: f64, a0: f64, a1: f64) -> f64 {
        height / 3.0 * (a0 + a1 + (a0 * a1).sqrt())
    }

    #[test]
    fn a_box_leans_into_a_frustum_with_the_volume_of_one() {
        let b = cuboid([0.0; 3], [10.0; 3]);
        let d = draft(&b, 2, 0.0, 5.0).unwrap();
        assert!(d.closed);
        assert_eq!(d.moved, 4);
        let side = 10.0 - 2.0 * 10.0 * 5.0_f64.to_radians().tan();
        let want = frustum(10.0, 100.0, side * side);
        assert!(
            (mm3(&d.mesh) - want).abs() < 1.0e-6 * want,
            "{}",
            mm3(&d.mesh)
        );
        // the top is still flat and the bottom has not moved
        let tops: Vec<f64> = d
            .mesh
            .vertices
            .iter()
            .filter(|p| p[2] > 5.0 * NM)
            .map(|p| p[2])
            .collect();
        assert!(tops.iter().all(|z| (*z - 10.0 * NM).abs() < 1.0e-6));
        // a negative angle widens it
        let wide = draft(&b, 2, 0.0, -5.0).unwrap();
        assert!(mm3(&wide.mesh) > 1000.0);
    }

    #[test]
    fn the_same_draft_gives_the_same_solid_and_works_about_any_axis() {
        let b = cuboid([0.0; 3], [10.0, 20.0, 30.0]);
        let a = draft(&b, 0, 0.0, 3.0).unwrap();
        let again = draft(&b, 0, 0.0, 3.0).unwrap();
        assert_eq!(a, again);
        let t = 3.0_f64.to_radians().tan();
        let (sy, sz) = (20.0 - 2.0 * 10.0 * t, 30.0 - 2.0 * 10.0 * t);
        let want = 10.0 / 6.0 * (20.0 * 30.0 + (20.0 + sy) * (30.0 + sz) + sy * sz);
        assert!((mm3(&a.mesh) - want).abs() < 1.0e-6 * want);
    }

    #[test]
    fn a_polygon_prism_leans_with_every_face_by_the_angle() {
        let n = 12usize;
        let (r, h) = (10.0_f64, 20.0_f64);
        let mut vertices: Vec<P3> = Vec::new();
        for z in [0.0, h] {
            for i in 0..n {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                vertices.push([r * a.cos() * NM, r * a.sin() * NM, z * NM]);
            }
        }
        vertices.push([0.0, 0.0, 0.0]);
        vertices.push([0.0, 0.0, h * NM]);
        let (cb, ct) = (2 * n as u32, 2 * n as u32 + 1);
        let mut triangles = Vec::new();
        for i in 0..n as u32 {
            let j = (i + 1) % n as u32;
            let (bi, bj, ti, tj) = (i, j, i + n as u32, j + n as u32);
            triangles.push([bi, bj, tj]);
            triangles.push([bi, tj, ti]);
            triangles.push([cb, bj, bi]);
            triangles.push([ct, ti, tj]);
        }
        let prism = Mesh {
            vertices,
            triangles,
        };
        assert!(mm3(&prism) > 0.0);
        let d = draft(&prism, 2, 0.0, 2.0).unwrap();
        assert!(d.closed);
        let apothem = r * (std::f64::consts::PI / n as f64).cos();
        let top = apothem - h * 2.0_f64.to_radians().tan();
        let area = |a: f64| n as f64 * a * a * (std::f64::consts::PI / n as f64).tan();
        let want = frustum(h, area(apothem), area(top));
        assert!(
            (mm3(&d.mesh) - want).abs() < 1.0e-6 * want,
            "{} {want}",
            mm3(&d.mesh)
        );
    }

    #[test]
    fn what_cannot_be_drafted_is_refused_with_the_reason() {
        let b = cuboid([0.0; 3], [10.0; 3]);
        assert!(draft(&b, 3, 0.0, 5.0).is_err());
        assert!(draft(&b, 2, 0.0, 0.0).is_err());
        assert!(draft(&b, 2, 0.0, f64::NAN).is_err());
        assert!(draft(&b, 2, 0.0, 45.0).is_err());
        assert!(draft(&b, 2, f64::INFINITY, 5.0).is_err());
        // the neutral plane through the middle of the side faces
        let e = draft(&b, 2, 5.0, 5.0).unwrap_err();
        assert!(e.contains("neutral plane"), "{e}");
        // everything lies on the other side of the plane
        let e = draft(&b, 2, 10.0, 5.0).unwrap_err();
        assert!(e.contains("pull side"), "{e}");
        assert!(draft(&Mesh::default(), 2, 0.0, 5.0).is_err());
        // an angle so large that the top would pass its own centre
        let thin = cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 20.0]);
        assert!(draft(&thin, 2, 0.0, 10.0).is_err());
    }

    #[test]
    fn a_draft_that_crosses_the_walls_of_a_thin_rib_is_refused() {
        let mut solid = cuboid([0.0; 3], [100.0, 100.0, 10.0]);
        let rib = cuboid([49.5, 25.0, 10.0], [50.5, 75.0, 60.0]);
        let first = solid.vertices.len() as u32;
        solid.vertices.extend(rib.vertices.iter().copied());
        solid
            .triangles
            .extend(rib.triangles.iter().map(|t| t.map(|i| i + first)));
        let refused = draft(&solid, 2, 10.0, 2.0).unwrap_err();
        assert!(refused.contains("inside out"), "{refused}");
        assert!(draft(&solid, 2, 10.0, 0.5).is_ok());
    }
}
