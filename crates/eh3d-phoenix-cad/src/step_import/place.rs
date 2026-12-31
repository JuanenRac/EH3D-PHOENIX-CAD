// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/place.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Putting the parts of a STEP assembly where the file puts them.
//!
//! A STEP file lists each part once, in the frame of its own, and says where an assembly uses it
//! with a `NEXT_ASSEMBLY_USAGE_OCCURRENCE`. The place comes with the occurrence: its
//! `PRODUCT_DEFINITION_SHAPE` is the subject of a `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`, which
//! names a relationship between the shape representation of the part and that of the assembly,
//! with an `ITEM_DEFINED_TRANSFORMATION` of two `AXIS2_PLACEMENT_3D`: the placement that belongs to
//! the part (in its representation) and the one that belongs to the assembly. The part is moved so
//! that its placement falls on the other one (a rotation and a translation, never a scale or a
//! mirror, so the surface stays closed and keeps its sense). The motion of a part in an assembly
//! of several levels is the motions of its occurrences one after the other, from the part up to
//! the top product (see [`crate::step_import::StepNames::placements`]).
//!
//! Which of the two placements is the part's is decided by the file itself: the representation
//! that is the shape of the part (the related product definition of the occurrence) and the one
//! that is the shape of the assembly are looked for among the two of the relationship, in
//! whichever order the file lists them. A relationship that does not match them, a transformation
//! of another kind (`FUNCTIONALLY_DEFINED_TRANSFORMATION`), a placement that cannot be read, an
//! occurrence with no relationship and a chain that does not reach a top product give no motion,
//! and nothing is guessed in their place: reading with the placements on refuses the file and
//! names the solid (see `mesh.step_place_occurrences`).
//!
//! A solid that no occurrence places can be placed by mapped items instead (see the module
//! `mapped`).
//!
//! The reading with the placements on gives one solid for each place of each part, so a screw used
//! four times is four solids, each named by its path. It is off by default, and it has only been
//! tried on files written for the tests, so the reports of the reading say so.

use crate::interchange::Body;
use crate::mesh::Mesh;
use crate::step_curved::Frame;
use crate::step_round::ExactSolid;

use super::names::{make_different, shown, StepNames};

/// A rigid motion of the space: a turn and then a translation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    /// The turn, as the rows of the matrix: a point `v` goes to `rotation * v` before the offset.
    pub rotation: [[f64; 3]; 3],
    /// What is added after the turn, in nanometres.
    pub offset_nm: [f64; 3],
}

impl Affine {
    /// The motion that leaves every point where it is.
    pub const IDENTITY: Affine = Affine {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        offset_nm: [0.0; 3],
    };

    /// Where a point (in nanometres) goes, rounded to a whole nanometre.
    pub fn apply(&self, v: [f64; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (o, (row, offset)) in out.iter_mut().zip(self.rotation.iter().zip(self.offset_nm)) {
            *o = (row[0] * v[0] + row[1] * v[1] + row[2] * v[2] + offset).round() + 0.0;
        }
        out
    }

    /// The motion that does this one first and then `outer`.
    pub fn then(&self, outer: &Affine) -> Affine {
        let mut rotation = [[0.0; 3]; 3];
        for (row, outer_row) in rotation.iter_mut().zip(&outer.rotation) {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| outer_row[k] * self.rotation[k][j]).sum();
            }
        }
        let mut offset_nm = [0.0; 3];
        for (o, (row, offset)) in offset_nm
            .iter_mut()
            .zip(outer.rotation.iter().zip(outer.offset_nm))
        {
            *o = row[0] * self.offset_nm[0]
                + row[1] * self.offset_nm[1]
                + row[2] * self.offset_nm[2]
                + offset;
        }
        Affine {
            rotation,
            offset_nm,
        }
    }

    /// The motion that carries the frame `from` onto the frame `onto`: what a point has in the
    /// first it has in the second.
    pub(crate) fn between(from: &Frame, onto: &Frame) -> Affine {
        let (fx, fy) = from.plane_axes();
        let from_axes = [fx, fy, from.axis()];
        let (tx, ty) = onto.plane_axes();
        let onto_axes = [tx, ty, onto.axis()];
        let mut rotation = [[0.0; 3]; 3];
        for (i, row) in rotation.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| onto_axes[k][i] * from_axes[k][j]).sum();
            }
        }
        let origin = from.origin();
        let target = onto.origin();
        let mut offset_nm = [0.0; 3];
        for (o, (row, t)) in offset_nm.iter_mut().zip(rotation.iter().zip(target)) {
            *o = t - (row[0] * origin[0] + row[1] * origin[1] + row[2] * origin[2]);
        }
        Affine {
            rotation,
            offset_nm,
        }
    }
}

type Solid = (Body, Option<ExactSolid>);

/// The solids of a file with each part put in each of its places: a solid that no occurrence
/// places stays as it is, and one that occurrences place becomes one solid for each path, moved by
/// the motion of the path and named by it (made different from every other name). Whether any solid
/// was placed is the second value. A path with no motion refuses the file, and so does a total of
/// triangles over `max_triangles`. The exact values of a moved solid are left out.
pub(super) fn place_solids(
    solids: Vec<Solid>,
    max_triangles: usize,
) -> Result<(Vec<Solid>, bool), String> {
    let mut bodies: Vec<Solid> = Vec::with_capacity(solids.len());
    let mut names: Vec<StepNames> = Vec::with_capacity(solids.len());
    let mut any = false;
    let mut triangles = 0usize;
    for (mut body, exact) in solids {
        let own = body.names.take().unwrap_or_default();
        if own.occurrences.is_empty() {
            triangles += body.mesh.triangles.len();
            names.push(own);
            bodies.push((body, exact));
            continue;
        }
        any = true;
        for (number, (path, motion)) in own.occurrences.iter().zip(&own.placements).enumerate() {
            let Some(motion) = motion else {
                return Err(format!(
                    "{}: the solid is placed as {path}, but the file does not say where in a way \
                     that is read (an occurrence with no ITEM_DEFINED_TRANSFORMATION between the \
                     representations of the part and of the assembly, a mapped item whose \
                     target is not a placement, or a placement that cannot be read)",
                    own.label
                ));
            };
            triangles += body.mesh.triangles.len();
            if triangles > max_triangles {
                return Err(format!(
                    "the placed solids have more than the {max_triangles} triangles that the \
                     settings allow"
                ));
            }
            let mut instance = own.clone();
            instance.occurrences = vec![path.clone()];
            instance.placements = vec![Some(*motion)];
            let of_place = own.placement_colours.get(number).copied().flatten();
            instance.colour = of_place.or(own.colour);
            instance.placement_colours = Vec::new();
            instance.label = shown(&instance);
            let mesh = Mesh {
                vertices: body
                    .mesh
                    .vertices
                    .iter()
                    .map(|v| motion.apply(*v))
                    .collect(),
                triangles: body.mesh.triangles.clone(),
            };
            bodies.push((
                Body {
                    materials: Vec::new(),
                    name: String::new(),
                    mesh,
                    names: None,
                    paint: None,
                },
                None,
            ));
            names.push(instance);
        }
    }
    make_different(&mut names);
    for ((body, _), n) in bodies.iter_mut().zip(names) {
        body.name = n.label.clone();
        body.names = Some(n);
    }
    Ok((bodies, any))
}

#[cfg(test)]
mod tests {
    use super::super::names::tests::{file, limits, product, tetra};
    use super::super::{read_step, read_step_names, read_step_with_notes, StepLimits};
    use super::*;
    use std::collections::BTreeSet;

    fn placed() -> StepLimits {
        StepLimits {
            place: true,
            ..limits()
        }
    }

    /// A product that holds no solid, numbered from `base`: its definition is `base + 2` and its
    /// representation `base + 4`.
    fn group(base: usize, name: &str) -> Vec<String> {
        vec![
            format!("#{base}=PRODUCT('{name}','{name}','',());"),
            format!("#{}=PRODUCT_DEFINITION_FORMATION('','',#{base});", base + 1),
            format!(
                "#{}=PRODUCT_DEFINITION('design','',#{},$);",
                base + 2,
                base + 1
            ),
            format!(
                "#{}=PRODUCT_DEFINITION_SHAPE('','',#{});",
                base + 2 + 1,
                base + 2
            ),
            format!("#{}=SHAPE_REPRESENTATION('{name} shape',(),$);", base + 4),
            format!(
                "#{}=SHAPE_DEFINITION_REPRESENTATION(#{},#{});",
                base + 5,
                base + 3,
                base + 4
            ),
        ]
    }

    /// The line of a vector of three numbers.
    fn three(v: [f64; 3]) -> String {
        format!("({:?},{:?},{:?})", v[0], v[1], v[2])
    }

    /// An occurrence of the part `child` (definition, representation) in `parent`, numbered from
    /// `base`: the part is moved to `at` (millimetres) with its z along `z` and its x along `x`.
    /// When `swapped` the relationship lists the assembly first and its placement first.
    #[allow(clippy::too_many_arguments)]
    fn link(
        base: usize,
        name: &str,
        parent: (usize, usize),
        child: (usize, usize),
        at: [f64; 3],
        z: [f64; 3],
        x: [f64; 3],
        swapped: bool,
    ) -> Vec<String> {
        let (first, second) = if swapped {
            (parent.1, child.1)
        } else {
            (child.1, parent.1)
        };
        let (item_1, item_2) = if swapped {
            (base + 9, base + 5)
        } else {
            (base + 5, base + 9)
        };
        let mut out = occurrence(base, name, parent.0, child.0);
        out.extend([
            format!("#{}=CARTESIAN_POINT('',(0.0,0.0,0.0));", base + 2),
            format!("#{}=DIRECTION('',(0.0,0.0,1.0));", base + 3),
            format!("#{}=DIRECTION('',(1.0,0.0,0.0));", base + 4),
            format!(
                "#{}=AXIS2_PLACEMENT_3D('',#{},#{},#{});",
                base + 5,
                base + 2,
                base + 3,
                base + 4
            ),
            format!("#{}=CARTESIAN_POINT('',{});", base + 6, three(at)),
            format!("#{}=DIRECTION('',{});", base + 7, three(z)),
            format!("#{}=DIRECTION('',{});", base + 8, three(x)),
            format!(
                "#{}=AXIS2_PLACEMENT_3D('',#{},#{},#{});",
                base + 9,
                base + 6,
                base + 7,
                base + 8
            ),
            format!(
                "#{}=ITEM_DEFINED_TRANSFORMATION('','',#{item_1},#{item_2});",
                base + 10
            ),
            format!(
                "#{}=(REPRESENTATION_RELATIONSHIP('','',#{first},#{second}) \
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{}) \
                 SHAPE_REPRESENTATION_RELATIONSHIP());",
                base + 11,
                base + 10
            ),
            format!(
                "#{}=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{});",
                base + 12,
                base + 11,
                base + 1
            ),
        ]);
        out
    }

    /// The occurrence and its shape definition alone: no transformation.
    fn occurrence(base: usize, name: &str, parent: usize, child: usize) -> Vec<String> {
        vec![
            format!(
                "#{base}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('{base}','{name}','',#{parent},#{child},$);"
            ),
            format!("#{}=PRODUCT_DEFINITION_SHAPE('','',#{base});", base + 1),
        ]
    }

    const BOLT: (usize, usize) = (1302, 1304);
    const RACK: (usize, usize) = (1502, 1504);
    const SHELF: (usize, usize) = (1702, 1704);
    const UP: [f64; 3] = [0.0, 0.0, 1.0];
    const ALONG: [f64; 3] = [1.0, 0.0, 0.0];

    /// A tetrahedron of 10 mm named `plate`, as the part `Bolt`, in a rack, plus the lines given.
    fn rack(extra: Vec<Vec<String>>) -> String {
        let mut parts = vec![
            tetra(1000, "plate"),
            product(1300, "B-1", "Bolt", 1100),
            group(1500, "Rack"),
        ];
        parts.extend(extra);
        file(&parts)
    }

    fn corners_mm(body: &Body) -> BTreeSet<[i64; 3]> {
        body.mesh
            .vertices
            .iter()
            .map(|v| (*v).map(|c| (c / 1.0e6).round() as i64))
            .collect()
    }

    fn set(points: &[[i64; 3]]) -> BTreeSet<[i64; 3]> {
        points.iter().copied().collect()
    }

    #[test]
    fn a_part_in_more_places_than_are_placed_is_refused_rather_than_cut_short() {
        let many = || -> Vec<Vec<String>> {
            (0..=super::super::names::MAX_PATHS)
                .map(|k| {
                    link(
                        2000 + 20 * k,
                        &format!("Bolt {k}"),
                        RACK,
                        BOLT,
                        [20.0 * k as f64, 0.0, 0.0],
                        UP,
                        ALONG,
                        false,
                    )
                })
                .collect()
        };
        let err = read_step(&rack(many()), &placed()).unwrap_err();
        assert!(err.contains("more places"), "{err}");
        // with the placements off the part is read once, as before
        assert_eq!(read_step(&rack(many()), &limits()).unwrap().len(), 1);
    }

    #[test]
    fn a_part_is_moved_to_the_place_of_its_occurrence_and_not_moved_when_the_placements_are_off() {
        let text = rack(vec![link(
            1600,
            "Bolt 1",
            RACK,
            BOLT,
            [100.0, 200.0, 300.0],
            UP,
            ALONG,
            false,
        )]);
        // off: the part stays in its own frame, and the motion is told in the names
        let own = read_step(&text, &limits()).unwrap();
        assert_eq!(own.len(), 1);
        assert_eq!(
            corners_mm(&own[0]),
            set(&[[0, 0, 0], [10, 0, 0], [0, 10, 0], [0, 0, 10]])
        );
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names[0].occurrences, ["Rack / Bolt 1"]);
        let motion = names[0].placements[0].unwrap();
        assert_eq!(motion.apply([0.0; 3]), [100.0e6, 200.0e6, 300.0e6]);
        assert_eq!(
            motion.apply([1.0e6, 2.0e6, 3.0e6]),
            [101.0e6, 202.0e6, 303.0e6]
        );
        // on: the part is where the occurrence says, with the same shape
        let (bodies, notes) = read_step_with_notes(&text, &placed()).unwrap();
        assert!(notes.placed && !notes.swept);
        assert_eq!(bodies.len(), 1);
        assert_eq!(
            corners_mm(&bodies[0]),
            set(&[
                [100, 200, 300],
                [110, 200, 300],
                [100, 210, 300],
                [100, 200, 310]
            ])
        );
        assert_eq!(bodies[0].name, "Rack / Bolt 1 (plate)");
        assert_eq!(bodies[0].mesh.triangles, own[0].mesh.triangles);
        let (before, after) = (own[0].mesh.volume_nm3(), bodies[0].mesh.volume_nm3());
        assert!(after > 0.0 && ((after - before) / before).abs() < 1e-9);
        assert!(bodies[0].mesh.check_closed().is_ok());
        let kept = bodies[0].names.as_ref().unwrap();
        assert_eq!(kept.occurrences, ["Rack / Bolt 1"]);
        assert_eq!(kept.placements.len(), 1);
    }

    #[test]
    fn a_turned_placement_turns_the_part_in_either_order_of_the_relationship() {
        // x of the part along y of the assembly, so its y goes along minus x
        let expected = set(&[[5, 5, 5], [5, 15, 5], [-5, 5, 5], [5, 5, 15]]);
        let mut seen = Vec::new();
        for swapped in [false, true] {
            let text = rack(vec![link(
                1600,
                "Bolt 1",
                RACK,
                BOLT,
                [5.0, 5.0, 5.0],
                UP,
                [0.0, 1.0, 0.0],
                swapped,
            )]);
            let bodies = read_step(&text, &placed()).unwrap();
            assert_eq!(corners_mm(&bodies[0]), expected, "swapped {swapped}");
            let volume = bodies[0].mesh.volume_nm3();
            assert!((volume - 1.0e21 / 6.0).abs() < 1.0e9, "{volume}");
            seen.push(bodies[0].mesh.clone());
        }
        assert_eq!(seen[0], seen[1]);
        // a part turned a quarter about x: its z goes along minus y
        let text = rack(vec![link(
            1600,
            "Bolt 1",
            RACK,
            BOLT,
            [0.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            ALONG,
            false,
        )]);
        let bodies = read_step(&text, &placed()).unwrap();
        assert_eq!(
            corners_mm(&bodies[0]),
            set(&[[0, 0, 0], [10, 0, 0], [0, 0, 10], [0, -10, 0]])
        );
    }

    #[test]
    fn a_part_used_twice_is_two_solids_with_their_own_names_and_places() {
        let text = rack(vec![
            link(
                1600,
                "Bolt 1",
                RACK,
                BOLT,
                [100.0, 0.0, 0.0],
                UP,
                ALONG,
                false,
            ),
            link(
                1620,
                "Bolt 2",
                RACK,
                BOLT,
                [0.0, 50.0, 0.0],
                UP,
                ALONG,
                false,
            ),
        ]);
        let own = read_step(&text, &limits()).unwrap();
        assert_eq!(own.len(), 1);
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names[0].occurrences, ["Rack / Bolt 1", "Rack / Bolt 2"]);
        assert!(names[0].placements.iter().all(Option::is_some));
        let bodies = read_step(&text, &placed()).unwrap();
        let told: Vec<&str> = bodies.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(told, ["Rack / Bolt 1 (plate)", "Rack / Bolt 2 (plate)"]);
        assert_eq!(
            corners_mm(&bodies[0]),
            set(&[[100, 0, 0], [110, 0, 0], [100, 10, 0], [100, 0, 10]])
        );
        assert_eq!(
            corners_mm(&bodies[1]),
            set(&[[0, 50, 0], [10, 50, 0], [0, 60, 0], [0, 50, 10]])
        );
        // each solid tells its own path and its own motion
        for (body, path) in bodies.iter().zip(["Rack / Bolt 1", "Rack / Bolt 2"]) {
            let n = body.names.as_ref().unwrap();
            assert_eq!(
                (n.occurrences.clone(), n.placements.len()),
                (vec![path.to_owned()], 1)
            );
        }
        let names = read_step_names(&text, &placed()).unwrap();
        assert_eq!(names.len(), 2);
        // two places with the same path are told apart by a number
        let same = rack(vec![
            link(1600, "Bolt", RACK, BOLT, [0.0; 3], UP, ALONG, false),
            link(1620, "Bolt", RACK, BOLT, [20.0, 0.0, 0.0], UP, ALONG, false),
        ]);
        let told: Vec<String> = read_step(&same, &placed())
            .unwrap()
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(told, ["Rack / Bolt (plate)", "Rack / Bolt (plate) (2)"]);
    }

    #[test]
    fn the_motions_of_an_assembly_of_two_levels_follow_one_another() {
        let text = rack(vec![
            group(1700, "Shelf"),
            link(
                1600,
                "Shelf A",
                RACK,
                SHELF,
                [100.0, 0.0, 0.0],
                UP,
                ALONG,
                false,
            ),
            link(
                1620,
                "Bolt 1",
                SHELF,
                BOLT,
                [10.0, 0.0, 0.0],
                UP,
                ALONG,
                true,
            ),
        ]);
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names[0].occurrences, ["Rack / Shelf A / Bolt 1"]);
        let bodies = read_step(&text, &placed()).unwrap();
        assert_eq!(
            corners_mm(&bodies[0]),
            set(&[[110, 0, 0], [120, 0, 0], [110, 10, 0], [110, 0, 10]])
        );
        // the shelf turned a quarter about z, then the bolt moved along the shelf's x
        let text = rack(vec![
            group(1700, "Shelf"),
            link(
                1600,
                "Shelf A",
                RACK,
                SHELF,
                [0.0, 0.0, 0.0],
                UP,
                [0.0, 1.0, 0.0],
                false,
            ),
            link(
                1620,
                "Bolt 1",
                SHELF,
                BOLT,
                [10.0, 0.0, 0.0],
                UP,
                ALONG,
                false,
            ),
        ]);
        let bodies = read_step(&text, &placed()).unwrap();
        // the bolt at x = 10 of the shelf is at y = 10 of the rack, and it is turned with the shelf
        assert_eq!(
            corners_mm(&bodies[0]),
            set(&[[0, 10, 0], [0, 20, 0], [-10, 10, 0], [0, 10, 10]])
        );
    }

    #[test]
    fn a_part_that_no_occurrence_places_is_left_as_it_is_and_nothing_is_noted() {
        let text = file(&[tetra(1000, "plate"), product(1300, "B-1", "Bolt", 1100)]);
        let (bodies, notes) = read_step_with_notes(&text, &placed()).unwrap();
        assert!(!notes.placed);
        assert_eq!(bodies, read_step(&text, &limits()).unwrap());
        // two parts, one placed and one not
        let parts = vec![
            tetra(1000, "plate"),
            product(1300, "B-1", "Bolt", 1100),
            group(1500, "Rack"),
            tetra(2000, "loose"),
            link(
                1600,
                "Bolt 1",
                RACK,
                BOLT,
                [100.0, 0.0, 0.0],
                UP,
                ALONG,
                false,
            ),
        ];
        let text = file(&parts);
        let bodies = read_step(&text, &placed()).unwrap();
        assert_eq!(bodies.len(), 2);
        let names: Vec<&str> = bodies.iter().map(|b| b.name.as_str()).collect();
        assert!(names.contains(&"loose"), "{names:?}");
    }

    #[test]
    fn an_occurrence_with_no_motion_is_told_so_and_refuses_the_placed_reading_by_name() {
        let bad_axis = link(1600, "Bolt 1", RACK, BOLT, [0.0; 3], UP, UP, false);
        let not_item: Vec<String> = link(1600, "Bolt 1", RACK, BOLT, [0.0; 3], UP, ALONG, false)
            .into_iter()
            .map(|l| {
                l.replace(
                    "ITEM_DEFINED_TRANSFORMATION",
                    "FUNCTIONALLY_DEFINED_TRANSFORMATION",
                )
            })
            .collect();
        let both_parts: Vec<String> = link(1600, "Bolt 1", RACK, BOLT, [0.0; 3], UP, ALONG, false)
            .into_iter()
            .map(|l| l.replace("#1504", "#1304"))
            .collect();
        let none = occurrence(1600, "Bolt 1", RACK.0, BOLT.0);
        for (what, lines) in [
            ("a placement with its two directions as one", bad_axis),
            ("a transformation of another kind", not_item),
            ("representations that are both the part's", both_parts),
            ("no relationship", none),
        ] {
            let text = rack(vec![lines]);
            // the names are told, with no motion, and the plain reading is not refused
            let names = read_step_names(&text, &limits()).unwrap();
            assert_eq!(names[0].occurrences, ["Rack / Bolt 1"], "{what}");
            assert_eq!(names[0].placements, [None], "{what}");
            assert_eq!(read_step(&text, &limits()).unwrap().len(), 1, "{what}");
            let why = read_step(&text, &placed()).unwrap_err();
            assert!(
                why.contains("plate")
                    && why.contains("Rack / Bolt 1")
                    && why.contains("does not say"),
                "{what}: {why}"
            );
        }
        // a chain that never reaches a top product has no motion either
        let looped = rack(vec![
            group(1700, "Shelf"),
            link(1600, "Up", SHELF, RACK, [0.0; 3], UP, ALONG, false),
            link(1620, "Down", RACK, SHELF, [0.0; 3], UP, ALONG, false),
            link(1640, "Bolt 1", RACK, BOLT, [0.0; 3], UP, ALONG, false),
        ]);
        let names = read_step_names(&looped, &limits()).unwrap();
        assert!(names[0].placements.iter().any(Option::is_none));
        assert!(read_step(&looped, &placed()).is_err());
    }

    #[test]
    fn the_triangles_of_all_the_places_are_limited_by_the_settings() {
        let text = rack(vec![
            link(1600, "Bolt 1", RACK, BOLT, [0.0; 3], UP, ALONG, false),
            link(
                1620,
                "Bolt 2",
                RACK,
                BOLT,
                [20.0, 0.0, 0.0],
                UP,
                ALONG,
                false,
            ),
        ]);
        // the tetrahedron has four triangles: one place fits in six, two do not
        let few = StepLimits {
            max_triangles: 6,
            place: true,
            ..limits()
        };
        assert_eq!(
            read_step(
                &text,
                &StepLimits {
                    place: false,
                    ..few
                }
            )
            .unwrap()
            .len(),
            1
        );
        let why = read_step(&text, &few).unwrap_err();
        assert!(why.contains("triangles that the settings allow"), "{why}");
        let roomy = StepLimits {
            max_triangles: 8,
            ..few
        };
        assert_eq!(read_step(&text, &roomy).unwrap().len(), 2);
    }

    #[test]
    fn the_motions_compose_and_a_frame_is_carried_onto_another() {
        let shift = |by: [f64; 3]| Affine {
            offset_nm: by,
            ..Affine::IDENTITY
        };
        let a = shift([1.0e6, 0.0, 0.0]);
        let b = shift([0.0, 2.0e6, 0.0]);
        assert_eq!(a.then(&b).apply([0.0; 3]), [1.0e6, 2.0e6, 0.0]);
        assert_eq!(Affine::IDENTITY.apply([3.0, 4.0, 5.0]), [3.0, 4.0, 5.0]);
        assert_eq!(a.then(&Affine::IDENTITY), a);
        // a quarter turn about z and then a shift: the turn comes first
        let quarter = Affine {
            rotation: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            offset_nm: [0.0; 3],
        };
        assert_eq!(
            quarter.then(&a).apply([1.0e6, 0.0, 0.0]),
            [1.0e6, 1.0e6, 0.0]
        );
        assert_eq!(a.then(&quarter).apply([1.0e6, 0.0, 0.0]), [0.0, 2.0e6, 0.0]);
        // the frame at (1, 2, 3) mm with z up carried onto the one at the origin turned a quarter
        let from = Frame::new([1.0e6, 2.0e6, 3.0e6], Some(UP), Some(ALONG)).unwrap();
        let onto = Frame::new([0.0; 3], Some(UP), Some([0.0, 1.0, 0.0])).unwrap();
        let motion = Affine::between(&from, &onto);
        assert_eq!(motion.apply([1.0e6, 2.0e6, 3.0e6]), [0.0; 3]);
        assert_eq!(motion.apply([2.0e6, 2.0e6, 3.0e6]), [0.0, 1.0e6, 0.0]);
        assert_eq!(
            Affine::between(&from, &from).apply([7.0, 8.0, 9.0]),
            [7.0, 8.0, 9.0]
        );
    }

    #[test]
    fn reading_with_the_placements_on_says_so_with_one_stable_warning_in_eight_languages() {
        use crate::stlread::ReadWarning::UnverifiedPlacement;
        let text = rack(vec![link(
            1600,
            "Bolt 1",
            RACK,
            BOLT,
            [100.0, 0.0, 0.0],
            UP,
            ALONG,
            false,
        )]);
        let mut limits = crate::interchange::ReadLimits::shipped();
        // off by default: the part stays where it is, and the reading says that it was not placed
        let read =
            crate::interchange::read_file_checked("a.step", text.as_bytes(), &limits).unwrap();
        assert_eq!(
            read.warnings,
            vec![crate::stlread::ReadWarning::AssemblyNotPlaced(1, 0)]
        );
        limits.step.place = true;
        let read =
            crate::interchange::read_file_checked("a.step", text.as_bytes(), &limits).unwrap();
        assert_eq!(read.warnings, vec![UnverifiedPlacement]);
        assert_eq!(read.warnings[0].name(), "unverified_placement");
        // a file with nothing placed has nothing to say even with the switch on
        let plain = file(&[tetra(1000, "plate")]);
        let read =
            crate::interchange::read_file_checked("a.step", plain.as_bytes(), &limits).unwrap();
        assert!(read.warnings.is_empty());
        let mut seen = BTreeSet::new();
        for lang in crate::lang::Lang::ALL {
            let said = crate::mesh_cli::warning_text(&UnverifiedPlacement, lang);
            assert!(said.contains("STEP"), "{said}");
            assert!(seen.insert(said), "{lang:?} repeats another language");
        }
        assert_eq!(seen.len(), 8);
    }
}
