// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/meshprint.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! What a person who prints a solid of triangles asks of it: its separate pieces, the faces that
//! hang over, the side to lay it on and the filament it takes. Positions are in nanometres.

use std::collections::HashMap;

use crate::mesh::{Mesh, P3};
use crate::meshops::{self, Axis};

/// The separate pieces of a mesh: the triangles that share a vertex place are one piece, in the
/// order of their first triangle. A closed cavity inside a solid is a piece of its own.
pub fn split(mesh: &Mesh) -> Vec<Mesh> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // vertices at the same place are the same, whatever their number
    let mut places: HashMap<[u64; 3], usize> = HashMap::new();
    let ids: Vec<usize> = mesh
        .vertices
        .iter()
        .map(|v| {
            let next = places.len();
            *places.entry(v.map(|c| (c + 0.0).to_bits())).or_insert(next)
        })
        .collect();
    let mut parent: Vec<usize> = (0..places.len()).collect();
    for t in &mesh.triangles {
        let a = root(&mut parent, ids[t[0] as usize]);
        for &k in &t[1..] {
            let b = root(&mut parent, ids[k as usize]);
            parent[b] = a;
        }
    }
    let mut piece_of: HashMap<usize, usize> = HashMap::new();
    let mut pieces: Vec<(Mesh, HashMap<usize, u32>)> = Vec::new();
    for t in &mesh.triangles {
        let r = root(&mut parent, ids[t[0] as usize]);
        let next = pieces.len();
        let at = *piece_of.entry(r).or_insert(next);
        if at == pieces.len() {
            pieces.push((Mesh::default(), HashMap::new()));
        }
        let (piece, seen) = &mut pieces[at];
        let new = t.map(|k| {
            *seen.entry(ids[k as usize]).or_insert_with(|| {
                piece.vertices.push(mesh.vertices[k as usize]);
                (piece.vertices.len() - 1) as u32
            })
        });
        piece.triangles.push(new);
    }
    pieces.into_iter().map(|(m, _)| m).collect()
}

/// The lowest and highest coordinates, or nothing for a mesh with no vertex.
pub fn bounds(mesh: &Mesh) -> Option<(P3, P3)> {
    let first = *mesh.vertices.first()?;
    Some(
        mesh.vertices
            .iter()
            .fold((first, first), |(mut lo, mut hi), v| {
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
                (lo, hi)
            }),
    )
}

/// What hangs over and what rests on the bed of a solid printed along +z, in square millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Overhang {
    /// The area of the faces that hang over more than the angle and are not on the bed.
    pub area_mm2: f64,
    /// The area of the flat faces that rest on the bed.
    pub contact_mm2: f64,
    /// The height, in millimetres.
    pub height_mm: f64,
}

/// The overhang of a mesh: a face hangs over when it faces down and leans more than `degrees`
/// from the vertical (0 counts every face that looks down at all, 90 only none).
pub fn overhang(mesh: &Mesh, degrees: f64) -> Result<Overhang, String> {
    if !(degrees.is_finite() && (0.0..=89.0).contains(&degrees)) {
        return Err("the overhang angle must be from 0 to 89 degrees".to_owned());
    }
    let Some((lo, hi)) = bounds(mesh) else {
        return Ok(Overhang::default());
    };
    let limit = -degrees.to_radians().sin();
    let mut out = Overhang {
        height_mm: (hi[2] - lo[2]) / 1.0e6,
        ..Overhang::default()
    };
    for t in &mesh.triangles {
        let [a, b, c] = mesh.corners(t);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length <= 0.0 {
            continue;
        }
        let area = length / 2.0 / 1.0e12;
        // within a micrometre of the lowest point: on the bed
        if [a, b, c].iter().all(|p| p[2] - lo[2] <= 1000.0) {
            out.contact_mm2 += area;
        } else if n[2] / length < limit - 1.0e-9 {
            out.area_mm2 += area;
        }
    }
    Ok(out)
}

/// The six ways of laying a mesh on one of its sides: the direction of the model that then points
/// down, with the turn (axis and degrees) that does it.
pub const SIDES: [(&str, Option<(Axis, f64)>); 6] = [
    ("-z", None),
    ("+z", Some((Axis::X, 180.0))),
    ("-y", Some((Axis::X, 90.0))),
    ("+y", Some((Axis::X, -90.0))),
    ("-x", Some((Axis::Y, -90.0))),
    ("+x", Some((Axis::Y, 90.0))),
];

/// The mesh laid on a side of [`SIDES`], resting on z = 0.
pub fn laid(mesh: &Mesh, side: usize) -> Result<Mesh, String> {
    let turned = match SIDES.get(side).and_then(|s| s.1) {
        Some((axis, degrees)) => meshops::rotate(mesh, axis, degrees, [0.0; 3])?,
        None => mesh.clone(),
    };
    match bounds(&turned) {
        Some((lo, _)) => meshops::translate(&turned, [0.0, 0.0, -lo[2]]),
        None => Ok(turned),
    }
}

/// Every side of [`SIDES`] with what printing on it gives, the best first: the least overhang,
/// then the most contact with the bed, then the lowest.
pub fn orientations(meshes: &[&Mesh], degrees: f64) -> Result<Vec<(usize, Overhang)>, String> {
    let mut out = Vec::new();
    for side in 0..SIDES.len() {
        // every solid turns alike and the lowest point of them all is on the bed
        let mut all = Mesh::default();
        for mesh in meshes {
            let base = all.vertices.len() as u32;
            all.vertices.extend_from_slice(&mesh.vertices);
            all.triangles
                .extend(mesh.triangles.iter().map(|t| t.map(|k| k + base)));
        }
        out.push((side, overhang(&laid(&all, side)?, degrees)?));
    }
    // areas are compared to a hundredth of a square millimetre, so that rounding does not decide
    let key = |v: f64| (v * 100.0).round() as i64;
    out.sort_by_key(|(side, o)| {
        (
            key(o.area_mm2),
            -key(o.contact_mm2),
            key(o.height_mm),
            *side,
        )
    });
    Ok(out)
}

/// The filament a solid takes when it is printed solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filament {
    /// The mass in grams.
    pub grams: f64,
    /// The length of filament in metres.
    pub metres: f64,
}

/// The filament of a volume in cubic millimetres, of a density in kilograms per cubic metre and
/// a filament diameter in millimetres.
pub fn filament(volume_mm3: f64, density: f64, diameter: f64) -> Result<Filament, String> {
    if !(diameter.is_finite() && diameter > 0.1 && diameter <= 20.0) {
        return Err("the filament diameter must be from 0.1 to 20 mm".to_owned());
    }
    if !(density.is_finite() && density > 0.0 && volume_mm3.is_finite()) {
        return Err("the density must be more than 0".to_owned());
    }
    let volume = volume_mm3.abs();
    Ok(Filament {
        grams: volume * density * 1.0e-6,
        metres: volume / (std::f64::consts::PI / 4.0 * diameter * diameter) / 1000.0,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box from `low` to `high` in millimetres.
    pub(crate) fn block(low: [f64; 3], high: [f64; 3]) -> Mesh {
        let mut vertices = Vec::new();
        for z in [low[2], high[2]] {
            for y in [low[1], high[1]] {
                for x in [low[0], high[0]] {
                    vertices.push([x * 1.0e6, y * 1.0e6, z * 1.0e6]);
                }
            }
        }
        Mesh {
            vertices,
            triangles: vec![
                [0, 2, 1],
                [1, 2, 3],
                [4, 5, 6],
                [5, 7, 6],
                [0, 1, 4],
                [1, 5, 4],
                [2, 6, 3],
                [3, 6, 7],
                [0, 4, 2],
                [2, 4, 6],
                [1, 3, 5],
                [3, 7, 5],
            ],
        }
    }

    fn joined(a: &Mesh, b: &Mesh) -> Mesh {
        let mut out = a.clone();
        let base = out.vertices.len() as u32;
        out.vertices.extend_from_slice(&b.vertices);
        out.triangles
            .extend(b.triangles.iter().map(|t| t.map(|k| k + base)));
        out
    }

    #[test]
    fn two_boxes_apart_are_two_pieces_and_each_keeps_its_volume() {
        let both = joined(
            &block([0.0; 3], [10.0, 10.0, 10.0]),
            &block([20.0, 0.0, 0.0], [25.0, 5.0, 5.0]),
        );
        let pieces = split(&both);
        assert_eq!(pieces.len(), 2);
        assert!((pieces[0].volume_nm3() - 1.0e21).abs() < 1.0e9);
        assert!((pieces[1].volume_nm3() - 1.25e20).abs() < 1.0e9);
        assert_eq!(pieces[1].vertices.len(), 8);
        // repeated vertices at the same place join the triangles of one solid
        let mut soup = Mesh::default();
        for t in &both.triangles {
            let base = soup.vertices.len() as u32;
            soup.vertices.extend(both.corners(t));
            soup.triangles.push([base, base + 1, base + 2]);
        }
        assert_eq!(split(&soup).len(), 2);
    }

    #[test]
    fn a_table_hangs_over_and_is_better_upside_down() {
        // a top of 30 x 30 x 2 on a leg of 4 x 4 x 10
        let table = joined(
            &block([13.0, 13.0, 0.0], [17.0, 17.0, 10.0]),
            &block([0.0, 0.0, 10.0], [30.0, 30.0, 12.0]),
        );
        let o = overhang(&table, 45.0).unwrap();
        assert!((o.area_mm2 - 900.0).abs() < 1.0e-6, "{o:?}");
        assert!((o.contact_mm2 - 16.0).abs() < 1.0e-6);
        assert_eq!(o.height_mm, 12.0);
        let best = orientations(&[&table], 45.0).unwrap();
        assert_eq!(SIDES[best[0].0].0, "+z");
        assert!((best[0].1.contact_mm2 - 900.0).abs() < 1.0e-6);
        let down = laid(&table, best[0].0).unwrap();
        assert_eq!(bounds(&down).unwrap().0[2], 0.0);
        assert!(overhang(&table, 90.0).is_err());
    }

    #[test]
    fn a_cube_of_ten_millimetres_takes_its_filament() {
        let f = filament(1000.0, 1240.0, 1.75).unwrap();
        assert!((f.grams - 1.24).abs() < 1.0e-9);
        assert!((f.metres - 0.41575).abs() < 1.0e-4, "{}", f.metres);
        assert!(filament(1.0, 0.0, 1.75).is_err());
        assert!(filament(1.0, 1.0, 0.0).is_err());
    }
}
