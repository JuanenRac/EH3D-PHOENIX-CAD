// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/thread.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The surface of a rod with an external thread, as a closed solid of triangles.
//!
//! The thread is a 60 degree V profile with a flat crest of an eighth of the pitch and a flat
//! root, worked out from the geometry (`depth = flank length / tan(30 degrees)`), not copied from
//! the tables of a standard: the diameter at the root follows from the pitch and is not the one
//! of ISO 262 or ISO 724, and no tolerance class is meant. The surface is a regular grid: `n`
//! columns round the axis and `n` rows for each pitch, so that the profile of the thread falls on
//! the nodes of the grid (the phase of a node is `row - column` in units of `pitch / n`) and the
//! rows are flat rings at a constant height. The two ends are flat discs.
//!
//! The length is a whole number of rows (`pitch / n` each): it is rounded to the nearest one and
//! the outcome says which length was made. An internal thread is the difference of a block and a
//! rod (see [`crate::meshbool`]).

use crate::mesh::{Mesh, P3};

/// The nanometres of a millimetre.
const NM: f64 = 1.0e6;

/// The fewest and the most columns round the axis.
pub const SEGMENTS: std::ops::RangeInclusive<u32> = 8..=256;

/// The most triangles of a rod.
pub const MAX_TRIANGLES: usize = 2_000_000;

/// A rod with a thread, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    /// The diameter of the crests.
    pub diameter_mm: f64,
    /// The distance along the axis from one crest to the next.
    pub pitch_mm: f64,
    /// The length of the rod (rounded to a whole number of rows).
    pub length_mm: f64,
    /// The columns round the axis and the rows for each pitch (a multiple of eight).
    pub segments: u32,
    /// How many threads run round the rod side by side; the lead, how far a turn advances along
    /// the axis, is that many pitches. At most an eighth of `segments`.
    pub starts: u32,
    /// A left hand thread.
    pub left: bool,
}

/// The thread that was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Rod {
    /// The closed surface, turned outwards, with the axis along z from 0.
    pub mesh: Mesh,
    /// The length made, in millimetres.
    pub length_mm: f64,
    /// The diameter at the root of the thread, in millimetres.
    pub root_diameter_mm: f64,
}

/// The radii of one turn of the profile in units of the pitch divided by `n`, at the phases
/// `0..n`: a crest, a flank down, a root and a flank up.
fn profile(n: u32, major: f64, minor: f64) -> Vec<f64> {
    let crest = n / 8;
    let flank = (n * 11 + 16) / 32;
    let root = n - crest - 2 * flank;
    let mut out = Vec::with_capacity(n as usize);
    out.extend(std::iter::repeat_n(major, crest as usize));
    for k in 0..flank {
        out.push(major + (minor - major) * (k as f64) / flank as f64);
    }
    out.extend(std::iter::repeat_n(minor, root as usize));
    for k in 0..flank {
        out.push(minor + (major - minor) * (k as f64) / flank as f64);
    }
    out
}

/// The rod of a specification.
pub fn rod(spec: &Spec) -> Result<Rod, String> {
    let n = spec.segments;
    if !SEGMENTS.contains(&n) || !n.is_multiple_of(8) {
        return Err(format!(
            "the segments are a multiple of eight from {} to {}",
            SEGMENTS.start(),
            SEGMENTS.end()
        ));
    }
    for (value, what) in [
        (spec.diameter_mm, "diameter"),
        (spec.pitch_mm, "pitch"),
        (spec.length_mm, "length"),
    ] {
        if !(value.is_finite() && value > 0.0 && value < 10_000.0) {
            return Err(format!("the {what} must be above zero and under 10 m"));
        }
    }
    if spec.starts == 0 || spec.starts > n / 8 {
        return Err(format!(
            "the starts are from 1 to an eighth of the segments ({})",
            n / 8
        ));
    }
    let crest = n / 8;
    let flank = (n * 11 + 16) / 32;
    if n < crest + 2 * flank + 1 {
        return Err("the profile of the thread has no root with so few segments".to_owned());
    }
    // the flank has a slope of 30 degrees from the axis of the profile: depth = axial run / tan 30
    let run = spec.pitch_mm * f64::from(flank) / f64::from(n);
    let depth = run / (30.0f64).to_radians().tan();
    let major = spec.diameter_mm / 2.0;
    let minor = major - depth;
    if minor <= 0.0 || minor < 0.25 * major {
        return Err(
            "the pitch is too coarse for the diameter: the root of the thread would be too thin"
                .to_owned(),
        );
    }
    let row_mm = spec.pitch_mm / f64::from(n);
    let rows = (spec.length_mm / row_mm).round() as usize;
    if rows < 1 {
        return Err("the length is shorter than one row of the thread".to_owned());
    }
    let columns = n as usize;
    if 2 * columns * rows + 2 * columns > MAX_TRIANGLES {
        return Err(format!(
            "the rod would have more than {MAX_TRIANGLES} triangles"
        ));
    }
    let radii = profile(n, major, minor);
    let mut vertices: Vec<P3> = Vec::with_capacity(columns * (rows + 1) + 2);
    for j in 0..=rows {
        for i in 0..columns {
            // a turn advances a lead: `starts` pitches, the other way for a left hand
            let turned = i * spec.starts as usize % columns;
            let phase = if spec.left {
                (j + turned) % columns
            } else {
                (j + columns - turned) % columns
            };
            let r = radii[phase] * NM;
            let angle = std::f64::consts::TAU * i as f64 / columns as f64;
            vertices.push([r * angle.cos(), r * angle.sin(), j as f64 * row_mm * NM]);
        }
    }
    let bottom = vertices.len() as u32;
    vertices.push([0.0, 0.0, 0.0]);
    let top = vertices.len() as u32;
    vertices.push([0.0, 0.0, rows as f64 * row_mm * NM]);
    let at = |i: usize, j: usize| (j * columns + i % columns) as u32;
    let mut triangles = Vec::with_capacity(2 * columns * rows + 2 * columns);
    for j in 0..rows {
        for i in 0..columns {
            // the diagonal follows the crest, which climbs the other way on a left hand
            if spec.left {
                triangles.push([at(i, j), at(i + 1, j), at(i, j + 1)]);
                triangles.push([at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            } else {
                triangles.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                triangles.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
    }
    for i in 0..columns {
        triangles.push([bottom, at(i + 1, 0), at(i, 0)]);
        triangles.push([top, at(i, rows), at(i + 1, rows)]);
    }
    Ok(Rod {
        mesh: Mesh {
            vertices,
            triangles,
        },
        length_mm: rows as f64 * row_mm,
        root_diameter_mm: 2.0 * minor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meshbool;

    fn spec(segments: u32) -> Spec {
        Spec {
            diameter_mm: 8.0,
            pitch_mm: 1.25,
            length_mm: 10.0,
            segments,
            starts: 1,
            left: false,
        }
    }

    fn closed(m: &Mesh) -> bool {
        meshbool::is_closed(&m.triangles)
    }

    #[test]
    fn a_rod_is_a_closed_solid_between_its_root_and_its_crest() {
        for n in [8, 16, 32, 64] {
            let r = rod(&spec(n)).unwrap();
            assert!(closed(&r.mesh), "n = {n}");
            let v = r.mesh.volume_nm3() / 1.0e18;
            let l = r.length_mm;
            let core = std::f64::consts::PI * (r.root_diameter_mm / 2.0).powi(2) * l;
            let full = std::f64::consts::PI * 16.0 * l;
            assert!(
                v > core && v < full,
                "n = {n}: {v} not between {core} and {full}"
            );
            assert!((l - 10.0).abs() <= 1.25 / f64::from(n), "n = {n}: {l}");
        }
    }

    #[test]
    fn the_volume_follows_the_profile() {
        let r = rod(&spec(64)).unwrap();
        let (major, minor) = (4.0, r.root_diameter_mm / 2.0);
        let radii = profile(64, major, minor);
        let mean_sq = radii.iter().map(|x| x * x).sum::<f64>() / 64.0;
        let want = std::f64::consts::PI * mean_sq * r.length_mm;
        let got = r.mesh.volume_nm3() / 1.0e18;
        assert!((got - want).abs() < 0.02 * want, "{got} is not {want}");
    }

    #[test]
    fn the_root_follows_from_the_pitch() {
        let fine = rod(&Spec {
            pitch_mm: 0.5,
            ..spec(32)
        })
        .unwrap();
        let coarse = rod(&spec(32)).unwrap();
        assert!(fine.root_diameter_mm > coarse.root_diameter_mm);
        // 60 degree flanks: about 0.60 pitch of depth with 32 rows
        let depth = 4.0 - coarse.root_diameter_mm / 2.0;
        assert!((depth / 1.25 - 0.5954).abs() < 0.01, "{depth}");
    }

    #[test]
    fn the_same_spec_gives_the_same_rod() {
        assert_eq!(rod(&spec(32)).unwrap(), rod(&spec(32)).unwrap());
    }

    #[test]
    fn a_left_hand_thread_is_the_mirror_image_and_several_starts_keep_the_volume() {
        let right = rod(&spec(32)).unwrap();
        let left = rod(&Spec {
            left: true,
            ..spec(32)
        })
        .unwrap();
        assert!(closed(&left.mesh));
        assert_ne!(left.mesh, right.mesh);
        // the crest at height zero goes down going round one way and up the other
        let radius = |m: &Mesh, i: usize, j: usize| {
            let p = m.vertices[j * 32 + i];
            p[0].hypot(p[1])
        };
        for j in 0..64 {
            for i in 0..32 {
                let mirrored = radius(&left.mesh, (32 - i) % 32, j);
                assert!((radius(&right.mesh, i, j) - mirrored).abs() < 1.0e-3);
            }
        }
        let two = rod(&Spec {
            starts: 2,
            ..spec(32)
        })
        .unwrap();
        assert!(closed(&two.mesh));
        // two pitches along the axis for each turn: half a turn is a whole pitch
        assert!((radius(&two.mesh, 16, 0) - radius(&two.mesh, 0, 0)).abs() < 1.0e-3);
        let (a, b) = (two.mesh.volume_nm3(), right.mesh.volume_nm3());
        assert!((a - b).abs() < 0.03 * b, "{a} {b}");
        for starts in [0, 5] {
            assert!(rod(&Spec { starts, ..spec(32) }).is_err());
        }
    }

    #[test]
    fn what_cannot_be_made_is_refused() {
        for bad in [
            Spec {
                segments: 12,
                ..spec(32)
            },
            Spec {
                segments: 512,
                ..spec(32)
            },
            Spec {
                diameter_mm: 0.0,
                ..spec(32)
            },
            Spec {
                pitch_mm: f64::NAN,
                ..spec(32)
            },
            Spec {
                length_mm: -1.0,
                ..spec(32)
            },
            Spec {
                pitch_mm: 6.0,
                ..spec(32)
            },
            Spec {
                length_mm: 0.001,
                ..spec(32)
            },
        ] {
            assert!(rod(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_threaded_rod_can_be_cut_from_a_block_for_a_nut() {
        // an internal thread is the block less the rod: here a cube of 12 mm with the rod through
        let r = rod(&Spec {
            length_mm: 6.0,
            ..spec(16)
        })
        .unwrap();
        let mut rod_mesh = r.mesh;
        for v in &mut rod_mesh.vertices {
            v[0] += 6.0e6;
            v[1] += 6.0e6;
            v[2] -= 1.0e6;
        }
        let mut block = Mesh::default();
        for z in [0.0, 1.0] {
            for y in [0.0, 1.0] {
                for x in [0.0, 1.0] {
                    block.vertices.push([x * 12.0e6, y * 12.0e6, z * 4.0e6]);
                }
            }
        }
        for q in [
            [0u32, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ] {
            block.triangles.push([q[0], q[1], q[2]]);
            block.triangles.push([q[0], q[2], q[3]]);
        }
        // a rod that is longer than the block, so that it goes right through
        let nut =
            meshbool::boolean(&block, &rod_mesh, meshbool::Op::Difference, 2_000_000).unwrap();
        assert!(nut.closed);
        let v = nut.mesh.volume_nm3() / 1.0e18;
        let hole = rod_mesh.volume_nm3() / 1.0e18 * (4.0 / 6.0);
        assert!(v < 12.0 * 12.0 * 4.0 && v > 12.0 * 12.0 * 4.0 - 2.0 * hole);
    }

    #[test]
    fn the_two_hands_of_a_thread_hold_the_same_volume() {
        let hand = |left| {
            let spec = Spec {
                length_mm: 5.0,
                left,
                ..spec(32)
            };
            rod(&spec).unwrap().mesh.volume_nm3() / 1.0e18
        };
        let (right, left) = (hand(false), hand(true));
        assert!((right - left).abs() < 1e-6, "{right} {left}");
    }
}
