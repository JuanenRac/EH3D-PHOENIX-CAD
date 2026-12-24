// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/demould.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether a solid of triangles comes out of a mould of two halves that open along an axis.
//!
//! A face that looks towards the larger coordinates of the axis is formed by the upper half and one
//! that looks the other way by the lower half. Its draft is the angle between the face and the
//! axis: a wall along the axis has none and a flat face across it has 90 degrees. A face with less
//! draft than asked scrapes; a face that has more of the solid between it and the way out of its
//! half is an undercut, which a mould of two halves cannot form. A wall along the axis may leave
//! either way.
//!
//! The undercuts are found with straight lines along the axis from four places of each triangle, so
//! a shadow smaller than the distance between them can be missed. Where the two halves part is not
//! chosen and side cores are not thought of. This is a check of the shape, not of a mould.

use crate::mesh::{Mesh, P3};

/// The most triangles of one solid that are looked at.
pub const MAX_TRIANGLES: usize = 200_000;

/// The places of a triangle that are looked at, as weights of its corners.
const PLACES: [[f64; 3]; 4] = [
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
    [0.8, 0.1, 0.1],
    [0.1, 0.8, 0.1],
    [0.1, 0.1, 0.8],
];

/// The areas of a solid in square millimetres, by how they leave the mould.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Demould {
    /// Formed by the upper half, with enough draft.
    pub upper: f64,
    /// Formed by the lower half, with enough draft.
    pub lower: f64,
    /// Free to leave, with less draft than asked.
    pub scraping: f64,
    /// Shadowed by the solid itself.
    pub undercut: f64,
}

/// The triangles by the cells of the plane across the axis.
struct Grid {
    low: [f64; 2],
    step: [f64; 2],
    side: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    fn cell(&self, k: usize, v: f64) -> usize {
        (((v - self.low[k]) / self.step[k]).max(0.0) as usize).min(self.side - 1)
    }

    fn new(flat: &[[[f64; 3]; 3]]) -> Grid {
        let mut low = [f64::MAX; 2];
        let mut high = [f64::MIN; 2];
        for t in flat {
            for p in t {
                for k in 0..2 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
        }
        let mut side = ((flat.len() as f64).sqrt() as usize).clamp(1, 256);
        loop {
            let mut grid = Grid {
                low,
                step: std::array::from_fn(|k| ((high[k] - low[k]) / side as f64).max(1.0)),
                side,
                cells: vec![Vec::new(); side * side],
            };
            let mut entries = 0usize;
            for (i, t) in flat.iter().enumerate() {
                let range = |k: usize| {
                    let a = t[0][k].min(t[1][k]).min(t[2][k]);
                    let b = t[0][k].max(t[1][k]).max(t[2][k]);
                    grid.cell(k, a)..=grid.cell(k, b)
                };
                let (us, vs) = (range(0), range(1));
                for v in vs {
                    for u in us.clone() {
                        grid.cells[v * side + u].push(i as u32);
                        entries += 1;
                    }
                }
                if entries > 8_000_000 {
                    break;
                }
            }
            if entries <= 8_000_000 || side == 1 {
                return grid;
            }
            side /= 2;
        }
    }
}

/// Whether the line from `from` along the axis, upwards or downwards, meets a triangle other than
/// its own. The points are `(u, v, height)`.
fn shadowed(grid: &Grid, flat: &[[[f64; 3]; 3]], own: usize, from: [f64; 3], up: bool) -> bool {
    let cell = grid.cell(1, from[1]) * grid.side + grid.cell(0, from[0]);
    grid.cells[cell].iter().any(|&i| {
        if i as usize == own {
            return false;
        }
        let [a, b, c] = flat[i as usize];
        let (e, f) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let det = e[0] * f[1] - e[1] * f[0];
        if det.abs() < 1.0 {
            return false;
        }
        let d = [from[0] - a[0], from[1] - a[1]];
        let s = (d[0] * f[1] - d[1] * f[0]) / det;
        let t = (e[0] * d[1] - e[1] * d[0]) / det;
        if s < -1e-9 || t < -1e-9 || s + t > 1.0 + 1e-9 {
            return false;
        }
        let height = a[2] + s * (b[2] - a[2]) + t * (c[2] - a[2]);
        if up {
            height > from[2] + 1.0
        } else {
            height < from[2] - 1.0
        }
    })
}

/// The areas of the solid for a mould that opens along the axis (0, 1 or 2) and needs a draft of
/// `angle` degrees.
pub fn check(mesh: &Mesh, axis: usize, angle: f64) -> Result<Demould, String> {
    if axis > 2 {
        return Err("the axis is x, y or z".to_owned());
    }
    if !(angle.is_finite() && (0.0..=45.0).contains(&angle)) {
        return Err("the angle of a draft is from 0 to 45 degrees".to_owned());
    }
    if mesh.triangles.len() > MAX_TRIANGLES {
        return Err(format!(
            "{} triangles, more than the {MAX_TRIANGLES} this looks at",
            mesh.triangles.len()
        ));
    }
    // the other two axes in the order that keeps the sense of the triangles, then the axis
    let order = [(axis + 1) % 3, (axis + 2) % 3, axis];
    let turned = |p: P3| -> [f64; 3] { order.map(|k| p[k]) };
    let flat: Vec<[[f64; 3]; 3]> = mesh
        .triangles
        .iter()
        .map(|t| mesh.corners(t).map(turned))
        .collect();
    let grid = Grid::new(&flat);
    let needed = angle.to_radians().sin();
    let mut out = Demould::default();
    for (i, &[a, b, c]) in flat.iter().enumerate() {
        let e: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let f: [f64; 3] = std::array::from_fn(|k| c[k] - a[k]);
        let n = [
            e[1] * f[2] - e[2] * f[1],
            e[2] * f[0] - e[0] * f[2],
            e[0] * f[1] - e[1] * f[0],
        ];
        let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(size > 0.0) {
            continue;
        }
        let lean = n[2] / size;
        // a wall within a millionth of the axis is along it
        let wall = lean.abs() < 1e-6;
        let area = size / 2.0 / 1.0e12;
        let part = area / PLACES.len() as f64;
        for w in PLACES {
            // a hair out of the solid, so that a neighbour in the same plane is not in the way
            let from: [f64; 3] = std::array::from_fn(|k| {
                w[0] * a[k] + w[1] * b[k] + w[2] * c[k] + 2.0 * n[k] / size
            });
            let blocked = if wall {
                shadowed(&grid, &flat, i, from, true) && shadowed(&grid, &flat, i, from, false)
            } else {
                shadowed(&grid, &flat, i, from, lean > 0.0)
            };
            if blocked {
                out.undercut += part;
            } else if lean.abs() + 1e-9 < needed || (wall && needed > 0.0) {
                out.scraping += part;
            } else if lean >= 0.0 {
                out.upper += part;
            } else {
                out.lower += part;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: f64 = 1.0e6;

    /// A closed prism of an outline in the plane `(x, z)`, counter-clockwise, 10 mm long in y; the
    /// outline has to be seen from its first corner.
    fn prism(outline: &[(f64, f64)]) -> Mesh {
        let n = outline.len() as u32;
        let mut mesh = Mesh::default();
        for y in [0.0, 10.0 * MM] {
            for &(x, z) in outline {
                mesh.vertices.push([x * MM, y, z * MM]);
            }
        }
        for i in 1..n - 1 {
            mesh.triangles.push([0, i, i + 1]);
            mesh.triangles.push([n, n + i + 1, n + i]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            mesh.triangles.push([i, n + i, n + j]);
            mesh.triangles.push([i, n + j, j]);
        }
        mesh
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_box_scrapes_on_its_walls_and_only_there() {
        let cube = prism(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        assert!(cube.volume_nm3() > 0.0);
        let r = check(&cube, 2, 1.0).unwrap();
        assert!(near(r.upper, 100.0) && near(r.lower, 100.0), "{r:?}");
        assert!(near(r.scraping, 400.0) && near(r.undercut, 0.0), "{r:?}");
        let none = check(&cube, 2, 0.0).unwrap();
        assert!(
            near(none.scraping, 0.0) && near(none.upper + none.lower, 600.0),
            "{none:?}"
        );
    }

    #[test]
    fn walls_that_lean_enough_do_not_scrape() {
        // wider below, the sides leaning 2 in 10
        let r = check(
            &prism(&[(0.0, 0.0), (14.0, 0.0), (12.0, 10.0), (2.0, 10.0)]),
            2,
            5.0,
        )
        .unwrap();
        assert!(near(r.undercut, 0.0), "{r:?}");
        // only the two faces across the length of the prism, along the axis, scrape
        assert!(near(r.scraping, 2.0 * 120.0), "{r:?}");
    }

    #[test]
    fn a_ledge_is_an_undercut_along_one_axis_and_not_along_another() {
        // two plates, one above the other with room between them
        let mut plates = prism(&[(0.0, 0.0), (10.0, 0.0), (10.0, 3.0), (0.0, 3.0)]);
        let above = prism(&[(0.0, 7.0), (10.0, 7.0), (10.0, 10.0), (0.0, 10.0)]);
        let first = plates.vertices.len() as u32;
        plates.vertices.extend(above.vertices);
        plates
            .triangles
            .extend(above.triangles.iter().map(|t| t.map(|v| v + first)));
        // the two faces that look at each other cannot be formed
        let along_z = check(&plates, 2, 0.0).unwrap();
        assert!(near(along_z.undercut, 200.0), "{along_z:?}");
        assert!(near(check(&plates, 0, 0.0).unwrap().undercut, 0.0));
    }

    #[test]
    fn wrong_requests_are_refused() {
        let cube = prism(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        assert!(check(&cube, 3, 1.0).is_err());
        for angle in [-1.0, 46.0, f64::NAN] {
            assert!(check(&cube, 2, angle).is_err());
        }
        assert_eq!(check(&Mesh::default(), 2, 1.0).unwrap(), Demould::default());
    }
}
