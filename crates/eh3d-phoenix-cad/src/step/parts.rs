// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step/parts.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! A part placed from the catalog as a solid with its exact faces.
//!
//! A bar of a rectangular section is a prism (with the hollow of a tube as a further bound of its
//! ends), a screw is a shank cylinder with a head that is a cylinder, a cone (countersunk) or a
//! hexagonal prism, and an angle bracket is an L extruded across its width with a cylindrical hole
//! through each leg. The shape is made in the frame of the part and put in the model by the same
//! turn of the axes as the solid of triangles (`global = origin + columns * local`), so a part
//! turned any of the 24 ways has the same faces. What is refused (a head that is not wider than
//! its shank, a hole that does not fit its leg) is written as the faceted solid by the caller.

use std::collections::BTreeMap;

use super::{
    across_of, circle_edge, face_of, flat_at, id_list, real2, real_f, ring, step_name, walls,
    walls_with, Builder, FaceFrame, Opening, P,
};
use crate::catalog::{Head, PartInstance, Shape};

type D = (i8, i8, i8);

/// Where the frame of a part lies in the model and how its axes are turned.
struct Placer {
    /// The place of the origin of the part, in twice the nanometres.
    origin: P,
    /// Where each local axis points: the columns of the turn.
    cols: [[i8; 3]; 3],
}

impl Placer {
    fn of(part: &PartInstance) -> Placer {
        let (_, shift) = part.extent();
        let at = |k: usize| 2 * i128::from(part.at[k].get() + shift[k]);
        Placer {
            origin: (at(0), at(1), at(2)),
            cols: part.orientation.columns(),
        }
    }

    /// A point of the part (twice the nanometres) in the model.
    fn point(&self, p: P) -> P {
        let local = [p.0, p.1, p.2];
        let mut g = [self.origin.0, self.origin.1, self.origin.2];
        for (k, slot) in g.iter_mut().enumerate() {
            for (j, col) in self.cols.iter().enumerate() {
                *slot += i128::from(col[k]) * local[j];
            }
        }
        (g[0], g[1], g[2])
    }

    /// A direction of the part in the model.
    fn dir(&self, d: D) -> D {
        let local = [d.0, d.1, d.2];
        let mut g = [0i8; 3];
        for (k, slot) in g.iter_mut().enumerate() {
            for (j, col) in self.cols.iter().enumerate() {
                *slot += col[k] * local[j];
            }
        }
        (g[0], g[1], g[2])
    }

    /// A face frame at a point of the part, with its two directions and the direction it looks.
    fn frame(&self, at: P, u: D, v: D, n: D) -> FaceFrame {
        FaceFrame {
            origin: self.point(at),
            u: self.dir(u),
            v: self.dir(v),
            n: self.dir(n),
        }
    }
}

fn negated(d: D) -> D {
    (-d.0, -d.1, -d.2)
}

/// The solid of a placed part with its exact faces, or none when its shape is one that is written
/// as triangles. Nothing is added to `b` when it is none.
pub(super) fn part_solid(b: &mut Builder, part: &PartInstance) -> Option<usize> {
    let placer = Placer::of(part);
    let size = part.part.size(part.cut);
    let faces = match &part.part.shape {
        Shape::Profile { wall, .. } => {
            bar(b, &placer, size.map(i128::from), i128::from(wall.get()))
        }
        Shape::Screw {
            diameter,
            length,
            head,
            head_diameter,
            head_height,
            ..
        } => screw(
            b,
            &placer,
            [
                i128::from(diameter.get()),
                i128::from(length.get()),
                i128::from(head_diameter.get()),
                i128::from(head_height.get()),
            ],
            *head,
        ),
        Shape::Bracket {
            leg_a,
            leg_b,
            width,
            thickness,
            hole_diameter,
        } => bracket(
            b,
            &placer,
            [
                i128::from(leg_a.get()),
                i128::from(leg_b.get()),
                i128::from(width.get()),
                i128::from(thickness.get()),
                i128::from(hole_diameter.get()),
            ],
        ),
    }?;
    let shell = b.add(format!("CLOSED_SHELL('',({}))", id_list(&faces)));
    Some(b.add(format!(
        "MANIFOLD_SOLID_BREP('{}',#{shell})",
        step_name(&part.name)
    )))
}

/// A bar `w` by `h` along `x` and `y` and `len` long along `z`, hollow when `wall` is above zero.
/// The frame looks along the local `z` from its far end, into the bar.
fn bar(b: &mut Builder, placer: &Placer, size: [i128; 3], wall: i128) -> Option<Vec<usize>> {
    let [w, h, len] = size;
    if w <= 0 || h <= 0 || len <= 0 || (wall > 0 && (2 * wall >= w || 2 * wall >= h)) {
        return None;
    }
    let frame = placer.frame((0, 0, 2 * len), (1, 0, 0), (0, 1, 0), (0, 0, 1));
    let outer = Opening::rectangle((0, 0), (2 * w, 2 * h));
    let (top, low) = (ring(b, &frame, &outer, 0), ring(b, &frame, &outer, 2 * len));
    let mut faces = walls(b, &frame, &outer, &low, &top);
    let mut top_bounds = vec![top.along()];
    let mut low_bounds = vec![low.against()];
    if wall > 0 {
        let hollow = Opening::rectangle((2 * wall, 2 * wall), (2 * (w - wall), 2 * (h - wall)));
        let (hollow_top, hollow_low) = (
            ring(b, &frame, &hollow, 0),
            ring(b, &frame, &hollow, 2 * len),
        );
        faces.extend(walls(b, &frame, &hollow, &hollow_top, &hollow_low));
        top_bounds.push(hollow_top.against());
        low_bounds.push(hollow_low.along());
    }
    faces.push(flat_at(b, &frame, 0, &top_bounds));
    faces.push(bottom(b, &frame, 2 * len, &low_bounds));
    Some(faces)
}

/// The flat face at a depth that looks into the material, away from the frame.
fn bottom(b: &mut Builder, frame: &FaceFrame, depth: i128, bounds: &[Vec<(usize, bool)>]) -> usize {
    let placement = b.axis(frame.at((0, 0), depth), negated(frame.n), frame.u);
    let plane = b.add(format!("PLANE('',#{placement})"));
    face_of(b, bounds, plane, true)
}

/// A screw from its tip: `[shank, length, head diameter, head height]`. The frame stands on the
/// tip and looks along the axis of the screw, towards where the shank points, so the head is deepest.
fn screw(b: &mut Builder, placer: &Placer, size: [i128; 4], head: Head) -> Option<Vec<usize>> {
    let [shank, length, head_d, head_h] = size;
    if shank <= 0 || length <= 0 || head_h <= 0 || head_d <= shank {
        return None;
    }
    let wide = head_d;
    let frame = placer.frame(
        (wide, wide, 2 * (head_h + length)),
        (1, 0, 0),
        (0, 1, 0),
        (0, 0, 1),
    );
    let round = |d: i128| Opening::Circle {
        centre: (0, 0),
        radius2: d,
    };
    let (neck, hind) = (2 * length, 2 * (length + head_h));
    let (tip, base) = (
        ring(b, &frame, &round(shank), 0),
        ring(b, &frame, &round(shank), neck),
    );
    let mut faces = walls(b, &frame, &round(shank), &base, &tip);
    faces.push(flat_at(b, &frame, 0, &[tip.along()]));
    let rear = match head {
        Head::Cylinder | Head::Hex => {
            let opening = if head == Head::Hex {
                // the distance across the flats is the head diameter
                let radius = 2.0 * head_d as f64 / 3.0_f64.sqrt();
                let half = 3.0_f64.sqrt() / 2.0;
                let corner =
                    |x: f64, y: f64| ((radius * x).round() as i128, (radius * y).round() as i128);
                let corners = [
                    corner(1.0, 0.0),
                    corner(0.5, half),
                    corner(-0.5, half),
                    corner(-1.0, 0.0),
                    corner(-0.5, -half),
                    corner(0.5, -half),
                ];
                Opening::Path(corners.map(|c| (c, None)).to_vec())
            } else {
                round(head_d)
            };
            let (top, low) = (
                ring(b, &frame, &opening, neck),
                ring(b, &frame, &opening, hind),
            );
            faces.extend(walls(b, &frame, &opening, &low, &top));
            faces.push(flat_at(b, &frame, neck, &[top.along(), base.against()]));
            low
        }
        Head::Countersunk => {
            let low = ring(b, &frame, &round(head_d), hind);
            // a cone placed at its narrow end, growing towards the head
            let placement = b.axis(
                frame.at((0, 0), neck),
                negated(frame.n),
                across_of(negated(frame.n)),
            );
            let angle = ((head_d - shank) as f64).atan2((hind - neck) as f64);
            let cone = b.add(format!(
                "CONICAL_SURFACE('',#{placement},{},{})",
                real2(shank),
                real_f(angle)
            ));
            let bounds = [vec![(low.edges[0], true)], vec![(base.edges[0], false)]];
            faces.push(face_of(b, &bounds, cone, true));
            low
        }
    };
    faces.push(bottom(b, &frame, hind, &[rear.against()]));
    Some(faces)
}

/// An angle bracket: `[leg along x, leg along z, width along y, thickness, hole]`. The L of the
/// legs is seen from the side that looks along `-y`, and extruded across the width.
fn bracket(b: &mut Builder, placer: &Placer, size: [i128; 5]) -> Option<Vec<usize>> {
    let [a, c, w, t, hole] = size;
    if a <= t || c <= t || w <= 0 || t <= 0 || hole < 0 {
        return None;
    }
    if hole > 0 && (hole >= a - t || hole >= c - t || hole >= w) {
        return None;
    }
    let frame = placer.frame((0, 0, 0), (1, 0, 0), (0, 0, 1), (0, -1, 0));
    let outline = Opening::Path(
        [
            (0, 0),
            (2 * a, 0),
            (2 * a, 2 * t),
            (2 * t, 2 * t),
            (2 * t, 2 * c),
            (0, 2 * c),
        ]
        .map(|p| (p, None))
        .to_vec(),
    );
    let (front, rear) = (
        ring(b, &frame, &outline, 0),
        ring(b, &frame, &outline, 2 * w),
    );
    // the bounds that a hole adds to the flat sides of the L, by the number of the side
    let mut extra: BTreeMap<usize, Vec<Vec<(usize, bool)>>> = BTreeMap::new();
    let mut tubes = Vec::new();
    if hole > 0 {
        let (along_z, along_x) = (placer.dir((0, 0, 1)), placer.dir((1, 0, 0)));
        // a hole through the leg along x (the floor, side 0, and the shelf, side 2) and one
        // through the leg along z (the back, side 5, and the inner side, side 3)
        let floor_at = placer.point((a + t, w, 0));
        let floor = circle_edge(b, floor_at, along_z, hole);
        let shelf = circle_edge(b, placer.point((a + t, w, 2 * t)), along_z, hole);
        let back_at = placer.point((0, w, c + t));
        let back = circle_edge(b, back_at, along_x, hole);
        let inner = circle_edge(b, placer.point((2 * t, w, c + t)), along_x, hole);
        extra.insert(0, vec![vec![(floor, true)]]);
        extra.insert(2, vec![vec![(shelf, false)]]);
        extra.insert(3, vec![vec![(inner, false)]]);
        extra.insert(5, vec![vec![(back, true)]]);
        tubes.push((floor_at, along_z, shelf, floor));
        tubes.push((back_at, along_x, inner, back));
    }
    let mut faces = walls_with(b, &frame, &outline, &rear, &front, &extra);
    for (at, axis, near, far) in tubes {
        let placement = b.axis(at, axis, across_of(axis));
        let cylinder = b.add(format!(
            "CYLINDRICAL_SURFACE('',#{placement},{})",
            real2(hole)
        ));
        let bounds = [vec![(near, true)], vec![(far, false)]];
        faces.push(face_of(b, &bounds, cylinder, false));
    }
    faces.push(flat_at(b, &frame, 0, &[front.along()]));
    faces.push(bottom(b, &frame, 2 * w, &[rear.against()]));
    Some(faces)
}
