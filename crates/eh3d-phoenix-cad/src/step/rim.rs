// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step/rim.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The outside of a box whose edges around the lid or the floor are rounded or chamfered, with
//! the exact faces.
//!
//! Each of the four edges of the lid (or of the floor) becomes a strip: a quarter cylinder when it
//! is rounded and a flat face when it is chamfered. Two neighbouring strips meet at the corner in a
//! mitre: the flat faces share a straight edge and two quarter cylinders of the same radius share a
//! quarter of an ellipse (the curve where two cylinders of one radius with crossing axes meet is
//! planar, in the plane that halves the corner). The flat lid (or floor) is a rectangle pulled in
//! by the size of the treatment, and the sides stop where the strips begin. The four vertical edges
//! must be sharp: how a rounded vertical edge meets a rounded rim is not defined by the model.
//!
//! The faces of the inner space, the holes and the shapes on the faces are the ones of the plain
//! box; they only have to lie on the flat part of their face, which [`check`] tests.

use super::{face_of, real_f, Builder, Circles, Opening, P};
use crate::enclosure::{Edging, Enclosure, Face, Treatment};
use crate::CadError;

type V = (f64, f64, f64);

fn cross(a: V, b: V) -> V {
    (
        a.1 * b.2 - a.2 * b.1,
        a.2 * b.0 - a.0 * b.2,
        a.0 * b.1 - a.1 * b.0,
    )
}

fn unit(v: V) -> V {
    let length = (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
    (v.0 / length, v.1 / length, v.2 / length)
}

/// A side of the box: its face, its outward direction and its direction of travel.
type Side = (Face, (i8, i8), (i8, i8));

/// The sides in the order they are walked seen from above, each with its face, its outward
/// direction and its direction of travel (the next corner is that way).
const SIDES: [Side; 4] = [
    (Face::Front, (0, -1), (1, 0)),
    (Face::Right, (1, 0), (0, 1)),
    (Face::Back, (0, 1), (-1, 0)),
    (Face::Left, (-1, 0), (0, -1)),
];

/// The corners of the plan, walked counter-clockwise from the front left one.
fn corners(outer: P) -> [(i128, i128); 4] {
    [(0, 0), (outer.0, 0), (outer.0, outer.1), (0, outer.1)]
}

/// One end of the box (the lid or the floor): the vertices and edges where its sides stop and
/// where its flat face starts, and the faces of the strips between them.
struct End {
    wall_vertices: [usize; 4],
    wall_edges: [usize; 4],
    plane_edges: [usize; 4],
    first_corner: P,
    /// The height where the sides stop, in twice the nanometres.
    wall_z: i128,
    faces: Vec<usize>,
}

fn level(b: &mut Builder, points: [P; 4]) -> ([usize; 4], [usize; 4]) {
    let vertices = points.map(|p| b.vertex(p));
    let edges = std::array::from_fn(|i| {
        let j = (i + 1) % 4;
        b.line_edge(vertices[i], vertices[j], points[i], points[j])
    });
    (vertices, edges)
}

/// The treatment of one end made into vertices, edges and faces. `size` is in twice the
/// nanometres and zero for a sharp end; `top` tells the lid from the floor.
fn end(b: &mut Builder, outer: P, treatment: Treatment, top: bool) -> End {
    let size = 2 * i128::from(treatment.size().get());
    let plane_z = if top { outer.2 } else { 0 };
    let wall_z = if top { outer.2 - size } else { size };
    let base = corners(outer);
    let inward: [(i128, i128); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];
    let wall_points: [P; 4] = base.map(|(x, y)| (x, y, wall_z));
    let (wall_vertices, wall_edges) = level(b, wall_points);
    let first_corner = (size, size, plane_z);
    if size == 0 {
        return End {
            wall_vertices,
            wall_edges,
            plane_edges: wall_edges,
            first_corner: (0, 0, plane_z),
            wall_z,
            faces: Vec::new(),
        };
    }
    let plane_points: [P; 4] = std::array::from_fn(|i| {
        (
            base[i].0 + inward[i].0 * size,
            base[i].1 + inward[i].1 * size,
            plane_z,
        )
    });
    let (plane_vertices, plane_edges) = level(b, plane_points);
    let round = matches!(treatment, Treatment::Round(_));
    let up = if top { 1.0 } else { -1.0 };
    let outward = |i: usize| (f64::from(SIDES[i].1 .0), f64::from(SIDES[i].1 .1));
    // the strip between the wall and the flat face meets the next one in a mitre
    let mitres: [usize; 4] = std::array::from_fn(|i| {
        if !round {
            return b.line_edge(
                wall_vertices[i],
                plane_vertices[i],
                wall_points[i],
                plane_points[i],
            );
        }
        let (before, now) = (outward((i + 3) % 4), outward(i));
        let along = unit((before.0 + now.0, before.1 + now.1, 0.0));
        let normal = if top {
            cross(along, (0.0, 0.0, 1.0))
        } else {
            cross((0.0, 0.0, 1.0), along)
        };
        let centre = (plane_points[i].0, plane_points[i].1, wall_z);
        let placement = b.axis_f(centre, normal, along);
        let across = size as f64 / 2.0e6;
        let ellipse = b.add(format!(
            "ELLIPSE('',#{placement},{},{})",
            real_f(across * std::f64::consts::SQRT_2),
            real_f(across)
        ));
        b.add(format!(
            "EDGE_CURVE('',#{},#{},#{ellipse},.T.)",
            wall_vertices[i], plane_vertices[i]
        ))
    });
    let mut faces = Vec::with_capacity(4);
    for i in 0..4 {
        let j = (i + 1) % 4;
        let walk = if top {
            vec![
                (wall_edges[i], true),
                (mitres[j], true),
                (plane_edges[i], false),
                (mitres[i], false),
            ]
        } else {
            vec![
                (plane_edges[i], true),
                (mitres[j], false),
                (wall_edges[i], false),
                (mitres[i], true),
            ]
        };
        let (out, travel) = (outward(i), SIDES[i].2);
        let travel = (f64::from(travel.0), f64::from(travel.1), 0.0);
        let surface = if round {
            // the axis lies one radius inside the wall, at the height where the wall stops
            let at = (
                base[i].0 - i128::from(SIDES[i].1 .0) * size,
                base[i].1 - i128::from(SIDES[i].1 .1) * size,
                wall_z,
            );
            let placement = b.axis_f(at, travel, (out.0, out.1, 0.0));
            b.add(format!(
                "CYLINDRICAL_SURFACE('',#{placement},{})",
                real_f(size as f64 / 2.0e6)
            ))
        } else {
            let normal = unit((out.0, out.1, up));
            let placement = b.axis_f(wall_points[i], normal, travel);
            b.add(format!("PLANE('',#{placement})"))
        };
        faces.push(face_of(b, &[walk], surface, true));
    }
    End {
        wall_vertices,
        wall_edges,
        plane_edges,
        first_corner,
        wall_z,
        faces,
    }
}

/// The outer faces of the box with a treated lid or floor: the flat lid and floor, the four
/// sides, and the strips of the treated edges. `holes` holds the further bounds of the faces.
pub(super) fn faces(b: &mut Builder, outer: P, edging: &Edging, holes: &Circles) -> Vec<usize> {
    let mut lid = end(b, outer, edging.top, true);
    let mut floor = end(b, outer, edging.bottom, false);
    let further = |face: Face| holes.get(&face).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (end, face, normal, forward) in [
        (&lid, Face::Top, (0, 0, 1), true),
        (&floor, Face::Bottom, (0, 0, -1), false),
    ] {
        let walk: Vec<(usize, bool)> = if forward {
            end.plane_edges.iter().map(|e| (*e, true)).collect()
        } else {
            end.plane_edges.iter().rev().map(|e| (*e, false)).collect()
        };
        let mut loops = vec![walk];
        loops.extend(further(face));
        let placement = b.axis(end.first_corner, normal, (1, 0, 0));
        let plane = b.add(format!("PLANE('',#{placement})"));
        out.push(face_of(b, &loops, plane, true));
    }
    // the vertical edges between the end of the floor strips and the start of the lid strips
    let (z_low, z_high) = (floor.wall_z, lid.wall_z);
    let up: [usize; 4] = std::array::from_fn(|i| {
        let (low, high) = (floor.wall_vertices[i], lid.wall_vertices[i]);
        let (x, y) = corners(outer)[i];
        b.line_edge(low, high, (x, y, z_low), (x, y, z_high))
    });
    for (i, (face, o, d)) in SIDES.iter().enumerate() {
        let j = (i + 1) % 4;
        let walk = vec![
            (floor.wall_edges[i], true),
            (up[j], true),
            (lid.wall_edges[i], false),
            (up[i], false),
        ];
        let mut loops = vec![walk];
        loops.extend(further(*face));
        let (x, y) = corners(outer)[i];
        let placement = b.axis((x, y, z_low), (o.0, o.1, 0), (d.0, d.1, 0));
        let plane = b.add(format!("PLANE('',#{placement})"));
        out.push(face_of(b, &loops, plane, true));
    }
    out.append(&mut lid.faces);
    out.append(&mut floor.faces);
    out
}

/// Whether a model with treated edges around the lid or the floor can be written with exact
/// faces: the vertical edges are sharp, the sides keep some height and the lid and the floor some
/// width, and every hole, extrusion, pocket and fin lies on the flat part of its face.
pub(super) fn check(enclosure: &Enclosure) -> Result<(), CadError> {
    let refuse = |why: String| Err(CadError::NotExported(why));
    let edging = enclosure.edging();
    if !edging.vertical.is_sharp() {
        return refuse(
            "rounded or chamfered edges around the lid or the floor together with rounded or \
             chamfered vertical edges (how they meet at the corner is not defined)"
                .into(),
        );
    }
    let (x, y, z) = enclosure.params().outer();
    let (x, y, z) = (
        2 * i128::from(x.get()),
        2 * i128::from(y.get()),
        2 * i128::from(z.get()),
    );
    let top = 2 * i128::from(edging.top.size().get());
    let bottom = 2 * i128::from(edging.bottom.size().get());
    if top + bottom >= z {
        return refuse("edges around the lid and the floor that leave no flat side".into());
    }
    if 2 * top >= x.min(y) || 2 * bottom >= x.min(y) {
        return refuse("an edge around the lid or the floor that leaves no flat face".into());
    }
    // the flat part of a face: low u, low v, high u, high v
    let flat = |face: Face| -> [i128; 4] {
        match face {
            Face::Top => [top, top, x - top, y - top],
            Face::Bottom => [bottom, bottom, x - bottom, y - bottom],
            _ => [i128::MIN, bottom, i128::MAX, z - top],
        }
    };
    let on = |face: Face, bounds: [i128; 4]| {
        let f = flat(face);
        bounds[0] >= f[0] && bounds[1] >= f[1] && bounds[2] <= f[2] && bounds[3] <= f[3]
    };
    for hole in enclosure.all_holes() {
        let shape = super::hole_shape(enclosure, &hole);
        if let Some((mouth, _)) = shape.openings.first() {
            if !on(hole.face, mouth.bounds()) {
                return refuse(format!(
                    "hole {} reaches a rounded or chamfered edge around the lid or the floor",
                    hole.name
                ));
            }
        }
    }
    for feature in enclosure.features().values() {
        let (u0, v0) = (feature.u0.get(), feature.v0.get());
        for region in &feature.profile.regions {
            if !on(feature.face, super::outline_bounds(&region.outer, u0, v0)) {
                return refuse(format!(
                    "the sketch {} reaches a rounded or chamfered edge around the lid or the floor",
                    feature.sketch
                ));
            }
        }
    }
    for set in enclosure.fins().values() {
        for r in set.rects() {
            let rect = Opening::rectangle((r.u0, r.v0), (r.u1, r.v1));
            if !on(set.face, rect.bounds()) {
                return refuse(
                    "cooling fins reach a rounded or chamfered edge around the lid or the floor"
                        .into(),
                );
            }
        }
    }
    Ok(())
}
