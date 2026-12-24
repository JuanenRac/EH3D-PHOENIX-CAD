// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_round.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Whole balls and whole tori of a STEP file (ISO 10303-42, `SPHERICAL_SURFACE` and
//! `TOROIDAL_SURFACE`), with the exact volume, centre of mass and tensor of inertia of the round
//! solid.
//!
//! In STEP the material of a solid lies on the side of a face that its normal turns away from. The
//! normal of a sphere points away from its centre and the normal of a torus points away from the
//! circle that runs down the middle of its tube; the `same_sense` of the face turns it round, and so
//! does a shell that is reversed (an `ORIENTED_CLOSED_SHELL` with `.F.`). A whole ball or a whole
//! torus is only a solid when the normal that results points away from the material of the
//! ball or the tube: with the other side the material would be outside the surface and have no end.
//! That is not guessed: the reader refuses it with `PHOENIX-CAD-070`.

use std::f64::consts::{PI, TAU};

use crate::mesh::P3;
use crate::step_curved::{Frame, ON_NM};
use crate::CadError;

/// The text of a refusal about the side of the material, with its code.
pub(crate) fn side_refused(why: &str) -> String {
    let e = CadError::StepSide(why.to_owned());
    format!("[{}] {e}", e.code())
}

/// The text of a refusal of a round face that is not read as a whole, with its code.
pub(crate) fn round_refused(why: &str) -> String {
    let e = CadError::StepRound(why.to_owned());
    format!("[{}] {e}", e.code())
}

/// The shape of a whole round solid, with its sizes in nanometres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RoundShape {
    /// A ball of this radius.
    Ball {
        /// The radius.
        radius_nm: f64,
    },
    /// A torus: the circle of the middle of its tube has the major radius and the tube the minor one.
    Torus {
        /// The radius of the circle that runs down the middle of the tube.
        major_nm: f64,
        /// The radius of the tube.
        minor_nm: f64,
    },
}

/// A whole ball or a whole torus that a file holds as a solid with no other face, with the values
/// that its formulas give (the faceted surface that the reader makes is a little smaller).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExactSolid {
    /// The shape and its sizes.
    pub shape: RoundShape,
    /// The centre, in nanometres: the centre of mass of both shapes.
    pub centre_nm: P3,
    /// The unit axis of the placement (the axis of the torus).
    pub axis: P3,
}

impl ExactSolid {
    /// The volume in cubic nanometres: `4/3 pi r^3` of a ball and `2 pi^2 R r^2` of a torus.
    pub fn volume_nm3(&self) -> f64 {
        match self.shape {
            RoundShape::Ball { radius_nm: r } => 4.0 * PI * r * r * r / 3.0,
            RoundShape::Torus {
                major_nm: big,
                minor_nm: r,
            } => 2.0 * PI * PI * big * r * r,
        }
    }

    /// The centre of mass, in nanometres.
    pub fn centroid_nm(&self) -> P3 {
        self.centre_nm
    }

    /// The tensor of inertia about the centre of mass for a density of one, in nanometres to the
    /// fifth power, with the axes of the world: `2/5 m r^2` of a ball, and `m (R^2 + 3/4 r^2)` about
    /// the axis and `m (R^2/2 + 5/8 r^2)` about a diameter of a torus.
    pub fn inertia_nm5(&self) -> [[f64; 3]; 3] {
        let m = self.volume_nm3();
        let (about, across) = match self.shape {
            RoundShape::Ball { radius_nm: r } => (0.4 * m * r * r, 0.4 * m * r * r),
            RoundShape::Torus {
                major_nm: big,
                minor_nm: r,
            } => (
                m * (big * big + 0.75 * r * r),
                m * (0.5 * big * big + 0.625 * r * r),
            ),
        };
        let z = self.axis;
        let mut t = [[0.0; 3]; 3];
        for (i, row) in t.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let same = if i == j { 1.0 } else { 0.0 };
                *cell = across * same + (about - across) * z[i] * z[j];
            }
        }
        t
    }
}

/// A whole round face that was accepted, with what is needed to cut it into triangles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Round {
    pub frame: Frame,
    pub shape: RoundShape,
}

impl Round {
    pub(crate) fn exact(&self) -> ExactSolid {
        ExactSolid {
            shape: self.shape,
            centre_nm: self.frame.origin(),
            axis: self.frame.axis(),
        }
    }
}

/// Whether a corner (angle about the axis, distance from it, height along it) lies on a torus
/// of the given radii, within `ON_NM`.
pub(crate) fn on_torus(radial: f64, height: f64, major: f64, minor: f64) -> bool {
    ((radial - major).hypot(height) - minor).abs() <= ON_NM
}

/// The triangles of a whole torus, counter-clockwise seen from outside it: a ring of `segments`
/// corners round the axis for each of `segments` places round the tube, the first at the angle `u0`
/// about the axis and the angle `v0` about the tube (from the outward direction towards the axis
/// direction), so that a corner of the file is a corner of the surface. The corners are made by
/// `vertex`.
pub(crate) fn torus_whole(
    frame: &Frame,
    (major, minor): (f64, f64),
    (u0, v0): (f64, f64),
    segments: u32,
    vertex: &mut dyn FnMut(P3) -> u32,
) -> Vec<[u32; 3]> {
    let n = segments.max(3) as usize;
    let mut ids = vec![0u32; n * n];
    for i in 0..n {
        let u = u0 + TAU * i as f64 / n as f64;
        for j in 0..n {
            let v = v0 + TAU * j as f64 / n as f64;
            ids[i * n + j] = vertex(frame.point(u, major + minor * v.cos(), minor * v.sin()));
        }
    }
    let at = |i: usize, j: usize| ids[(i % n) * n + (j % n)];
    let mut out = Vec::with_capacity(2 * n * n);
    for i in 0..n {
        for j in 0..n {
            out.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            out.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Builder;

    fn frame() -> Frame {
        Frame::new([1.0e6, -2.0e6, 3.0e6], Some([0.0, 0.0, 1.0]), None).unwrap()
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1.0)
    }

    #[test]
    fn the_formulas_of_the_ball_and_the_torus_are_the_textbook_ones() {
        let ball = ExactSolid {
            shape: RoundShape::Ball { radius_nm: 10.0e6 },
            centre_nm: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
        };
        assert!(close(ball.volume_nm3(), 4.0 / 3.0 * PI * 1.0e21, 1e-12));
        let i = ball.inertia_nm5();
        assert!(close(i[0][0], 0.4 * ball.volume_nm3() * 1.0e14, 1e-12));
        assert_eq!(i[0][1], 0.0);
        let torus = ExactSolid {
            shape: RoundShape::Torus {
                major_nm: 25.0e6,
                minor_nm: 8.0e6,
            },
            centre_nm: [1.0, 2.0, 3.0],
            axis: [0.0, 0.0, 1.0],
        };
        assert!(close(
            torus.volume_nm3(),
            2.0 * PI * PI * 25.0e6 * 64.0e12,
            1e-12
        ));
        assert_eq!(torus.centroid_nm(), [1.0, 2.0, 3.0]);
        let t = torus.inertia_nm5();
        let m = torus.volume_nm3();
        assert!(close(t[2][2], m * (625.0e12 + 0.75 * 64.0e12), 1e-12));
        assert!(close(
            t[0][0],
            m * (0.5 * 625.0e12 + 0.625 * 64.0e12),
            1e-12
        ));
        assert!(close(t[0][0], t[1][1], 1e-12));
        // the axis of the torus turns the tensor with it
        let tilted = ExactSolid {
            axis: [1.0, 0.0, 0.0],
            ..torus
        };
        let t = tilted.inertia_nm5();
        assert!(close(t[0][0], m * (625.0e12 + 0.75 * 64.0e12), 1e-12));
        assert!(close(
            t[2][2],
            m * (0.5 * 625.0e12 + 0.625 * 64.0e12),
            1e-12
        ));
    }

    #[test]
    fn the_faceted_torus_is_closed_and_a_little_smaller_than_the_round_one() {
        let (major, minor) = (25.0e6, 8.0e6);
        let mut b = Builder::new(100_000);
        let triangles = torus_whole(&frame(), (major, minor), (0.3, 0.7), 72, &mut |p| {
            b.vertex(p)
        });
        assert_eq!(triangles.len(), 2 * 72 * 72);
        for [x, y, z] in triangles {
            b.triangle(x, y, z).unwrap();
        }
        let mesh = b.finish();
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let exact = 2.0 * PI * PI * major * minor * minor;
        let got = mesh.volume_nm3();
        // positive: the triangles face away from the material
        assert!(got > 0.98 * exact && got < exact, "{got} against {exact}");
        let centre = mesh.centroid_nm().unwrap();
        for (c, e) in centre.iter().zip([1.0e6, -2.0e6, 3.0e6]) {
            assert!((c - e).abs() < 1.0e3, "{centre:?}");
        }
    }

    #[test]
    fn a_corner_is_on_a_torus_only_within_ten_microns() {
        assert!(on_torus(25.0e6 + 8.0e6, 0.0, 25.0e6, 8.0e6));
        assert!(on_torus(25.0e6, 8.0e6 + 9_000.0, 25.0e6, 8.0e6));
        assert!(!on_torus(25.0e6, 8.0e6 + 11_000.0, 25.0e6, 8.0e6));
        assert!(!on_torus(0.0, 0.0, 25.0e6, 8.0e6));
    }

    #[test]
    fn refusals_carry_their_codes() {
        assert!(side_refused("x").starts_with("[PHOENIX-CAD-070] "));
        assert!(round_refused("x").starts_with("[PHOENIX-CAD-071] "));
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;
    use crate::interchange::Body;
    use crate::mesh::Mesh;
    use crate::step_import::{read_step, read_step_exact, StepLimits};

    const MM: &str = "#900=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";

    fn limits() -> StepLimits {
        StepLimits::from_settings(&crate::config::Settings::defaults().mesh)
    }

    fn file(data: &[String]) -> String {
        let mut s =
            String::from("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nENDSEC;\nDATA;\n");
        s.push_str(MM);
        s.push('\n');
        for d in data {
            s.push_str(d);
            s.push('\n');
        }
        s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        s
    }

    fn dot3(a: P3, b: P3) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn cross3(a: P3, b: P3) -> P3 {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn pt(p: P3) -> String {
        format!("({:.6},{:.6},{:.6})", p[0], p[1], p[2])
    }

    fn dir(p: P3) -> String {
        format!("({:.9},{:.9},{:.9})", p[0], p[1], p[2])
    }

    /// Where a round solid is and how it is turned, in millimetres.
    #[derive(Clone, Copy)]
    struct Place {
        centre: P3,
        z: P3,
        x: P3,
    }

    impl Place {
        fn upright() -> Place {
            Place {
                centre: [0.0; 3],
                z: [0.0, 0.0, 1.0],
                x: [1.0, 0.0, 0.0],
            }
        }

        fn y(&self) -> P3 {
            cross3(self.z, self.x)
        }

        /// The point `along_x` along the reference direction and `along_z` along the axis.
        fn at(&self, along_x: f64, along_z: f64) -> P3 {
            [0, 1, 2].map(|k| self.centre[k] + along_x * self.x[k] + along_z * self.z[k])
        }
    }

    #[derive(Clone, Copy)]
    enum Shell {
        Plain,
        Forward,
        Reversed,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Bound {
        Vertex,
        Seams,
        SeamsApart,
    }

    fn placement(p: &Place) -> Vec<String> {
        vec![
            format!("#1=CARTESIAN_POINT('',{});", pt(p.centre)),
            format!("#3=DIRECTION('',{});", dir(p.z)),
            format!("#4=DIRECTION('',{});", dir(p.x)),
            "#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);".to_owned(),
        ]
    }

    /// The face #25 on the surface #24 with the bound #23, its shell and its solid.
    fn solid(sense: &str, shell: Shell) -> Vec<String> {
        let mut v = vec![
            format!("#25=ADVANCED_FACE('',(#23),#24,{sense});"),
            "#26=CLOSED_SHELL('',(#25));".to_owned(),
        ];
        let target = match shell {
            Shell::Plain => "#26",
            Shell::Forward => {
                v.push("#28=ORIENTED_CLOSED_SHELL('',*,#26,.T.);".to_owned());
                "#28"
            }
            Shell::Reversed => {
                v.push("#28=ORIENTED_CLOSED_SHELL('',*,#26,.F.);".to_owned());
                "#28"
            }
        };
        v.push(format!("#27=MANIFOLD_SOLID_BREP('round',{target});"));
        v
    }

    /// A whole ball whose face has one vertex as its only bound.
    fn ball(place: &Place, radius: f64, vertex: P3, sense: &str, shell: Shell) -> String {
        let mut data = placement(place);
        data.extend([
            format!("#24=SPHERICAL_SURFACE('',#5,{radius:.6});"),
            format!("#10=CARTESIAN_POINT('',{});", pt(vertex)),
            "#11=VERTEX_POINT('',#10);".to_owned(),
            "#22=VERTEX_LOOP('',#11);".to_owned(),
            "#23=FACE_OUTER_BOUND('',#22,.T.);".to_owned(),
        ]);
        data.extend(solid(sense, shell));
        file(&data)
    }

    /// A whole torus whose face has one vertex or its four seam edges as its only bound.
    fn torus(
        place: &Place,
        (major, minor): (f64, f64),
        bound: Bound,
        sense: &str,
        shell: Shell,
    ) -> String {
        let mut data = placement(place);
        data.push(format!(
            "#24=TOROIDAL_SURFACE('',#5,{major:.6},{minor:.6});"
        ));
        data.push(format!(
            "#10=CARTESIAN_POINT('',{});",
            pt(place.at(major + minor, 0.0))
        ));
        data.push("#11=VERTEX_POINT('',#10);".to_owned());
        if bound == Bound::Vertex {
            data.push("#22=VERTEX_LOOP('',#11);".to_owned());
        } else {
            data.extend([
                format!("#8=CIRCLE('',#5,{:.6});", major + minor),
                format!("#12=CARTESIAN_POINT('',{});", pt(place.at(major, 0.0))),
                format!("#13=DIRECTION('',{});", dir(place.y())),
                "#7=AXIS2_PLACEMENT_3D('',#12,#13,#4);".to_owned(),
                format!("#9=CIRCLE('',#7,{minor:.6});"),
                "#14=EDGE_CURVE('',#11,#11,#8,.T.);".to_owned(),
                "#15=EDGE_CURVE('',#11,#11,#9,.T.);".to_owned(),
                "#16=ORIENTED_EDGE('',*,*,#14,.T.);".to_owned(),
                "#17=ORIENTED_EDGE('',*,*,#15,.T.);".to_owned(),
                "#18=ORIENTED_EDGE('',*,*,#14,.F.);".to_owned(),
                "#19=ORIENTED_EDGE('',*,*,#15,.F.);".to_owned(),
            ]);
            let order = if bound == Bound::Seams {
                "#16,#17,#18,#19"
            } else {
                "#16,#18,#17,#19"
            };
            data.push(format!("#22=EDGE_LOOP('',({order}));"));
        }
        data.push("#23=FACE_OUTER_BOUND('',#22,.T.);".to_owned());
        data.extend(solid(sense, shell));
        file(&data)
    }

    fn read_one(text: &str) -> Result<(Mesh, Option<ExactSolid>), String> {
        let bodies = read_step(text, &limits())?;
        let exact = read_step_exact(text, &limits())?;
        let mesh = bodies.into_iter().next().ok_or("no solid")?.mesh;
        Ok((mesh, exact.into_iter().next().flatten()))
    }

    fn ball_mm3(r: f64) -> f64 {
        4.0 / 3.0 * PI * r * r * r
    }

    fn torus_mm3(big: f64, small: f64) -> f64 {
        2.0 * PI * PI * big * small * small
    }

    fn near(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs()
    }

    #[test]
    fn a_whole_ball_with_one_vertex_is_read_closed_with_its_exact_values() {
        let place = Place::upright();
        let text = ball(&place, 5.0, place.at(5.0, 0.0), ".T.", Shell::Plain);
        let (mesh, exact) = read_one(&text).unwrap();
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let exact = exact.expect("a ball has exact values");
        match exact.shape {
            RoundShape::Ball { radius_nm } => assert!(near(radius_nm, 5.0e6, 1e-12)),
            other => panic!("{other:?}"),
        }
        assert!(near(exact.volume_nm3(), ball_mm3(5.0) * 1.0e18, 1e-9));
        assert_eq!(exact.centroid_nm(), [0.0; 3]);
        // the pieces lie inside the sphere: a little less than the ball, never more
        let got = mesh.volume_nm3();
        assert!(got < exact.volume_nm3() && got > 0.97 * exact.volume_nm3());
    }

    #[test]
    fn a_whole_torus_with_one_vertex_or_its_four_seams_is_read_closed_with_its_exact_values() {
        let place = Place::upright();
        for bound in [Bound::Vertex, Bound::Seams] {
            let text = torus(&place, (25.0, 8.0), bound, ".T.", Shell::Plain);
            let (mesh, exact) = read_one(&text).unwrap();
            assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
            let exact = exact.expect("a torus has exact values");
            match exact.shape {
                RoundShape::Torus { major_nm, minor_nm } => {
                    assert!(near(major_nm, 25.0e6, 1e-12));
                    assert!(near(minor_nm, 8.0e6, 1e-12));
                }
                other => panic!("{other:?}"),
            }
            assert!(near(
                exact.volume_nm3(),
                torus_mm3(25.0, 8.0) * 1.0e18,
                1e-9
            ));
            let got = mesh.volume_nm3();
            assert!(got < exact.volume_nm3() && got > 0.98 * exact.volume_nm3());
            let centre = mesh.centroid_nm().unwrap();
            assert!(centre.iter().all(|c| c.abs() < 1.0e4), "{centre:?}");
        }
    }

    #[test]
    fn the_side_of_the_material_follows_the_sense_of_the_face_and_of_the_shell() {
        let place = Place::upright();
        for (sense, shell, accepted) in [
            (".T.", Shell::Plain, true),
            (".F.", Shell::Plain, false),
            (".T.", Shell::Forward, true),
            (".F.", Shell::Forward, false),
            (".T.", Shell::Reversed, false),
            (".F.", Shell::Reversed, true),
        ] {
            let texts = [
                ball(&place, 5.0, place.at(5.0, 0.0), sense, shell),
                torus(&place, (25.0, 8.0), Bound::Vertex, sense, shell),
                torus(&place, (25.0, 8.0), Bound::Seams, sense, shell),
            ];
            for text in &texts {
                if accepted {
                    let (mesh, exact) = read_one(text).unwrap_or_else(|e| panic!("{sense}: {e}"));
                    assert!(mesh.volume_nm3() > 0.0);
                    assert!(mesh.check_closed().is_ok());
                    assert!(exact.is_some());
                } else {
                    let why = read_step(text, &limits()).unwrap_err();
                    assert!(why.contains("[PHOENIX-CAD-070]"), "{why}");
                    assert!(why.contains("#25"), "{why}");
                    assert_eq!(read_step_exact(text, &limits()).unwrap_err(), why);
                }
            }
        }
    }

    #[test]
    fn a_sense_that_is_not_said_leaves_the_side_unknown_and_is_refused() {
        let place = Place::upright();
        for sense in ["$", ".U."] {
            let text = ball(&place, 5.0, place.at(5.0, 0.0), sense, Shell::Plain);
            let why = read_step(&text, &limits()).unwrap_err();
            assert!(
                why.contains("[PHOENIX-CAD-070]") && why.contains("is not said"),
                "{why}"
            );
        }
        // a shell that is oriented with no sense said
        let text = ball(&place, 5.0, place.at(5.0, 0.0), ".T.", Shell::Forward)
            .replace("#26,.T.);", "#26,$);");
        let why = read_step(&text, &limits()).unwrap_err();
        assert!(why.contains("[PHOENIX-CAD-070]"), "{why}");
    }

    #[test]
    fn a_vertex_that_is_not_on_the_surface_does_not_make_a_whole_ball_or_torus() {
        let place = Place::upright();
        // the centre of the ball, as a simple hand-made file puts it
        let text = ball(&place, 10.0, place.at(0.0, 0.0), ".T.", Shell::Plain);
        let why = read_step(&text, &limits()).unwrap_err();
        assert!(
            why.contains("[PHOENIX-CAD-071]") && why.contains("not on the sphere"),
            "{why}"
        );
        let text = torus(&place, (25.0, 8.0), Bound::Vertex, ".T.", Shell::Plain)
            .replace(&pt(place.at(33.0, 0.0)), &pt(place.at(0.0, 0.0)));
        let why = read_step(&text, &limits()).unwrap_err();
        assert!(
            why.contains("[PHOENIX-CAD-071]") && why.contains("not on the torus"),
            "{why}"
        );
    }

    #[test]
    fn a_part_of_a_torus_and_seams_that_are_not_the_two_of_a_torus_are_refused() {
        let place = Place::upright();
        let good = torus(&place, (25.0, 8.0), Bound::Seams, ".T.", Shell::Plain);
        let apart = torus(&place, (25.0, 8.0), Bound::SeamsApart, ".T.", Shell::Plain);
        let why = read_step(&apart, &limits()).unwrap_err();
        assert!(
            why.contains("[PHOENIX-CAD-071]") && why.contains("not the two seams"),
            "{why}"
        );
        let two_edges = good.replace("#16,#17,#18,#19", "#16,#18");
        let why = read_step(&two_edges, &limits()).unwrap_err();
        assert!(
            why.contains("[PHOENIX-CAD-071]") && why.contains("has 2 edges"),
            "{why}"
        );
        let two_bounds = good.replace("(#23),#24", "(#23,#23),#24");
        let why = read_step(&two_bounds, &limits()).unwrap_err();
        assert!(
            why.contains("[PHOENIX-CAD-071]") && why.contains("2 bounds"),
            "{why}"
        );
        // a seam that is a straight line
        let line = good.replace(
            "#15=EDGE_CURVE('',#11,#11,#9,.T.);",
            "#15=EDGE_CURVE('',#11,#11,#32,.T.);\n#31=VECTOR('',#3,1.);\n#32=LINE('',#10,#31);",
        );
        let why = read_step(&line, &limits()).unwrap_err();
        assert!(why.contains("only circles are read"), "{why}");
        // a circle round the tube that is not the tube of the torus
        let wide = good.replace("#9=CIRCLE('',#7,8.000000);", "#9=CIRCLE('',#7,8.500000);");
        assert!(read_step(&wide, &limits()).is_err());
    }

    #[test]
    fn sizes_that_are_not_a_torus_or_a_ball_are_refused() {
        let place = Place::upright();
        // a spindle torus and a torus with no hole
        for (major, minor) in [(5.0, 8.0), (8.0, 8.0), (25.0, 0.005), (1.0e10, 8.0)] {
            let text = torus(&place, (major, minor), Bound::Vertex, ".T.", Shell::Plain);
            assert!(read_step(&text, &limits()).is_err(), "{major} {minor}");
        }
        let text = torus(&place, (25.0, 8.0), Bound::Vertex, ".T.", Shell::Plain);
        let why = read_step(
            &text.replace("25.000000,8.000000", "5.000000,8.000000"),
            &limits(),
        )
        .unwrap_err();
        assert!(why.contains("[PHOENIX-CAD-071]"), "{why}");
        let text = ball(&place, 0.005, place.at(0.005, 0.0), ".T.", Shell::Plain);
        assert!(read_step(&text, &limits()).is_err());
    }

    #[test]
    fn the_pieces_of_a_turn_and_the_triangle_limit_apply_to_a_whole_torus() {
        let place = Place::upright();
        let text = torus(&place, (25.0, 8.0), Bound::Seams, ".T.", Shell::Plain);
        for segments in [8, 24] {
            let few = StepLimits {
                segments_per_turn: segments,
                ..limits()
            };
            let bodies = read_step(&text, &few).unwrap();
            assert_eq!(
                bodies[0].mesh.triangles.len(),
                2 * (segments * segments) as usize
            );
            assert!(bodies[0].mesh.check_closed().is_ok());
        }
        let tight = StepLimits {
            max_triangles: 100,
            ..limits()
        };
        let why = read_step(&text, &tight).unwrap_err();
        assert!(why.contains("triangles"), "{why}");
    }

    /// A solid of a round wall between a disc at the height zero of the radius `low` and one at
    /// the height `high.1` of the radius `high.0`: the face on `surface`, bounded by the two
    /// circles and by its seam, the arc from one to the other whose centre is at `arc.0` along the
    /// reference direction and whose radius is `arc.1`. With `high.0` zero the wall ends at a
    /// point of the axis and there is no top disc.
    fn walled(
        place: &Place,
        surface: &str,
        low: f64,
        high: (f64, f64),
        arc: (f64, f64),
        sense: &str,
    ) -> String {
        let mut data = placement(place);
        let (top_r, top_z) = high;
        data.extend([
            format!("#24={surface};"),
            format!("#10=CARTESIAN_POINT('',{});", pt(place.at(low, 0.0))),
            "#11=VERTEX_POINT('',#10);".to_owned(),
            format!("#40=CARTESIAN_POINT('',{});", pt(place.at(top_r, top_z))),
            "#41=VERTEX_POINT('',#40);".to_owned(),
            format!("#8=CIRCLE('',#5,{low:.6});"),
            "#14=EDGE_CURVE('',#11,#11,#8,.T.);".to_owned(),
            format!("#12=CARTESIAN_POINT('',{});", pt(place.at(arc.0, 0.0))),
            format!("#13=DIRECTION('',{});", dir(place.y().map(|v| -v))),
            "#7=AXIS2_PLACEMENT_3D('',#12,#13,#4);".to_owned(),
            format!("#9=CIRCLE('',#7,{:.6});", arc.1),
            "#15=EDGE_CURVE('',#11,#41,#9,.T.);".to_owned(),
            "#16=ORIENTED_EDGE('',*,*,#14,.T.);".to_owned(),
            "#17=ORIENTED_EDGE('',*,*,#15,.T.);".to_owned(),
            "#19=ORIENTED_EDGE('',*,*,#15,.F.);".to_owned(),
            // the bottom disc looks against the axis
            "#50=ORIENTED_EDGE('',*,*,#14,.F.);".to_owned(),
            "#51=EDGE_LOOP('',(#50));".to_owned(),
            "#52=FACE_OUTER_BOUND('',#51,.T.);".to_owned(),
            "#53=PLANE('',#5);".to_owned(),
            "#54=ADVANCED_FACE('',(#52),#53,.F.);".to_owned(),
        ]);
        let mut faces = "#25,#54".to_owned();
        if top_r > 0.0 {
            data.extend([
                format!("#60=CARTESIAN_POINT('',{});", pt(place.at(0.0, top_z))),
                "#61=AXIS2_PLACEMENT_3D('',#60,#3,#4);".to_owned(),
                format!("#62=CIRCLE('',#61,{top_r:.6});"),
                "#63=EDGE_CURVE('',#41,#41,#62,.T.);".to_owned(),
                "#18=ORIENTED_EDGE('',*,*,#63,.F.);".to_owned(),
                "#64=ORIENTED_EDGE('',*,*,#63,.T.);".to_owned(),
                "#65=EDGE_LOOP('',(#64));".to_owned(),
                "#66=FACE_OUTER_BOUND('',#65,.T.);".to_owned(),
                "#67=PLANE('',#61);".to_owned(),
                "#68=ADVANCED_FACE('',(#66),#67,.T.);".to_owned(),
                "#22=EDGE_LOOP('',(#16,#17,#18,#19));".to_owned(),
            ]);
            faces.push_str(",#68");
        } else {
            data.push("#22=EDGE_LOOP('',(#16,#17,#19));".to_owned());
        }
        data.extend([
            "#23=FACE_OUTER_BOUND('',#22,.T.);".to_owned(),
            format!("#25=ADVANCED_FACE('',(#23),#24,{sense});"),
            format!("#26=CLOSED_SHELL('',({faces}));"),
            "#27=MANIFOLD_SOLID_BREP('round',#26);".to_owned(),
        ]);
        file(&data)
    }

    #[test]
    fn a_part_of_a_torus_between_two_circles_and_its_seam_is_read_as_that_part() {
        let mut state = 0x6C07_8965_2F1B_4A3Du64;
        for round in 0..12 {
            let place = if round == 0 {
                Place::upright()
            } else {
                random_place(&mut state)
            };
            let (big, small) = if round == 0 {
                (20.0, 5.0)
            } else {
                (
                    between(&mut state, 8.0, 30.0),
                    between(&mut state, 1.0, 6.0),
                )
            };
            // the rounded rim of a disc: a quarter of the tube all round the axis
            let torus = format!("TOROIDAL_SURFACE('',#5,{big:.6},{small:.6})");
            let text = walled(
                &place,
                &torus,
                big + small,
                (big, small),
                (big, small),
                ".T.",
            );
            let (mesh, exact) = read_one(&text).unwrap_or_else(|e| panic!("round {round}: {e}"));
            assert!(mesh.check_closed().is_ok(), "round {round}");
            assert!(exact.is_none(), "a part has no exact values");
            let want = PI
                * (big * big * small
                    + PI * big * small * small / 2.0
                    + 2.0 * small * small * small / 3.0)
                * 1.0e18;
            let got = mesh.volume_nm3();
            assert!(
                near(got, want, 5.0e-3),
                "round {round}: {got} against {want}"
            );
            // the other side of the outline is the rest of the torus, which is not guessed
            let turned = walled(
                &place,
                &torus,
                big + small,
                (big, small),
                (big, small),
                ".F.",
            );
            let why = read_step(&turned, &limits()).unwrap_err();
            assert!(
                why.contains("[PHOENIX-CAD-071]") && why.contains("the other way round"),
                "round {round}: {why}"
            );
        }
    }

    #[test]
    fn a_cap_and_a_belt_of_a_sphere_cut_open_along_their_seam_are_read() {
        let mut state = 0x1D87_2B41_A2C5_F96Bu64;
        for round in 0..8 {
            let place = if round == 0 {
                Place::upright()
            } else {
                random_place(&mut state)
            };
            let r = if round == 0 {
                10.0
            } else {
                between(&mut state, 3.0, 30.0)
            };
            let sphere = format!("SPHERICAL_SURFACE('',#5,{r:.6})");
            // half a ball, and the part of it below the height of half the radius
            let dome = walled(&place, &sphere, r, (0.0, r), (0.0, r), ".T.");
            let flat_top = (r * 3f64.sqrt() / 2.0, r / 2.0);
            let belt = walled(&place, &sphere, r, flat_top, (0.0, r), ".T.");
            let h = r / 2.0;
            for (text, want) in [
                (dome, 2.0 / 3.0 * PI * r * r * r),
                (belt, PI * (r * r * h - h * h * h / 3.0)),
            ] {
                let (mesh, exact) =
                    read_one(&text).unwrap_or_else(|e| panic!("round {round}: {e}"));
                assert!(mesh.check_closed().is_ok(), "round {round}");
                assert!(exact.is_none());
                let got = mesh.volume_nm3();
                assert!(
                    near(got, want * 1.0e18, 1.0e-2),
                    "round {round}: {got} against {want}"
                );
            }
        }
    }

    #[test]
    fn a_sphere_written_in_two_halves_with_an_equator_is_read_as_two_caps() {
        let place = Place::upright();
        let r = 10.0;
        let north = walled(
            &place,
            &format!("SPHERICAL_SURFACE('',#5,{r:.6})"),
            r,
            (0.0, r),
            (0.0, r),
            ".T.",
        );
        // the disc at the bottom gives way to the other half of the ball
        let south = [
            format!(
                "#70=CARTESIAN_POINT('',{});\n#71=VERTEX_POINT('',#70);",
                pt(place.at(0.0, -r))
            ),
            format!("#72=DIRECTION('',{});", dir(place.y())),
            "#73=AXIS2_PLACEMENT_3D('',#1,#72,#4);".to_owned(),
            format!("#74=CIRCLE('',#73,{r:.6});"),
            "#75=EDGE_CURVE('',#11,#71,#74,.T.);".to_owned(),
            "#76=ORIENTED_EDGE('',*,*,#75,.T.);".to_owned(),
            "#77=ORIENTED_EDGE('',*,*,#75,.F.);".to_owned(),
            "#51=EDGE_LOOP('',(#50,#76,#77));".to_owned(),
        ]
        .join("\n");
        let text = north.replace("#51=EDGE_LOOP('',(#50));", &south).replace(
            "#54=ADVANCED_FACE('',(#52),#53,.F.);",
            "#54=ADVANCED_FACE('',(#52),#24,.T.);",
        );
        let (mesh, exact) = read_one(&text).unwrap();
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        assert!(exact.is_none());
        let want = ball_mm3(r) * 1.0e18;
        assert!(
            near(mesh.volume_nm3(), want, 1.0e-2),
            "{}",
            mesh.volume_nm3()
        );
    }

    /// The next number of a fixed sequence (xorshift), so that a failure can be repeated.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn between(state: &mut u64, low: f64, high: f64) -> f64 {
        low + (high - low) * ((next(state) >> 11) as f64 / (1u64 << 53) as f64)
    }

    fn random_unit(state: &mut u64) -> P3 {
        loop {
            let v = [
                between(state, -1.0, 1.0),
                between(state, -1.0, 1.0),
                between(state, -1.0, 1.0),
            ];
            let n = dot3(v, v).sqrt();
            if n > 0.2 {
                return v.map(|c| c / n);
            }
        }
    }

    fn random_place(state: &mut u64) -> Place {
        let z = random_unit(state);
        let x = loop {
            let v = random_unit(state);
            let d = dot3(v, z);
            let w = [v[0] - d * z[0], v[1] - d * z[1], v[2] - d * z[2]];
            let n = dot3(w, w).sqrt();
            if n > 0.2 {
                break w.map(|c| c / n);
            }
        };
        Place {
            centre: [
                between(state, -50.0, 50.0),
                between(state, -50.0, 50.0),
                between(state, -50.0, 50.0),
            ],
            z,
            x,
        }
    }

    #[test]
    fn random_balls_and_tori_follow_the_rule_of_the_side_and_have_exact_values_with_a_fixed_seed() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let (mut read, mut refused) = (0, 0);
        for round in 0..48 {
            let place = random_place(&mut state);
            let shell =
                [Shell::Plain, Shell::Forward, Shell::Reversed][(next(&mut state) % 3) as usize];
            let sense = if next(&mut state).is_multiple_of(2) {
                ".T."
            } else {
                ".F."
            };
            let accepted = (sense == ".T.") != matches!(shell, Shell::Reversed);
            let big = between(&mut state, 6.0, 40.0);
            let small = between(&mut state, 1.0, big - 1.5);
            let radius = between(&mut state, 2.0, 30.0);
            let bound = if next(&mut state).is_multiple_of(2) {
                Bound::Vertex
            } else {
                Bound::Seams
            };
            let texts = [
                (
                    ball(&place, radius, place.at(radius, 0.0), sense, shell),
                    ball_mm3(radius),
                ),
                (
                    torus(&place, (big, small), bound, sense, shell),
                    torus_mm3(big, small),
                ),
            ];
            for (k, (text, want_mm3)) in texts.iter().enumerate() {
                let result = read_one(text);
                if !accepted {
                    refused += 1;
                    let why = result.unwrap_err();
                    assert!(why.contains("[PHOENIX-CAD-070]"), "round {round}: {why}");
                    continue;
                }
                read += 1;
                let (mesh, exact) =
                    result.unwrap_or_else(|e| panic!("round {round} shape {k}: {e}"));
                assert!(mesh.check_closed().is_ok(), "round {round} shape {k}");
                let exact = exact.expect("exact values");
                let want = want_mm3 * 1.0e18;
                assert!(
                    near(exact.volume_nm3(), want, 1.0e-5),
                    "round {round} shape {k}"
                );
                let got = mesh.volume_nm3();
                assert!(
                    got < exact.volume_nm3() && got > 0.98 * exact.volume_nm3(),
                    "round {round} shape {k}: {got}"
                );
                let centre = mesh.centroid_nm().unwrap();
                for (c, e) in centre.iter().zip(exact.centroid_nm()) {
                    assert!((c - e).abs() < 1.0e4, "round {round} shape {k}: {centre:?}");
                }
                // the tensor of the faceted solid is the exact one, a little smaller
                let (m, t) = (mesh.inertia_nm5().unwrap(), exact.inertia_nm5());
                let biggest = t[0][0].max(t[1][1]).max(t[2][2]);
                for (i, (mine, theirs)) in m.iter().zip(t.iter()).enumerate() {
                    for (j, (a, b)) in mine.iter().zip(theirs.iter()).enumerate() {
                        assert!(
                            (a - b).abs() <= 0.02 * biggest,
                            "round {round} shape {k} cell {i}{j}"
                        );
                    }
                }
            }
        }
        assert!(read > 20 && refused > 20, "{read} read, {refused} refused");
    }

    #[test]
    fn damaged_round_files_are_read_or_refused_and_never_panic_with_a_fixed_seed() {
        let place = Place::upright();
        let texts = [
            ball(&place, 5.0, place.at(5.0, 0.0), ".T.", Shell::Forward),
            torus(&place, (25.0, 8.0), Bound::Vertex, ".T.", Shell::Plain),
            torus(&place, (25.0, 8.0), Bound::Seams, ".T.", Shell::Reversed),
        ];
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let (mut read, mut refused) = (0, 0);
        for i in 0..1500 {
            let mut lines: Vec<String> = texts[i % 3].lines().map(str::to_owned).collect();
            let at = (next(&mut state) % lines.len() as u64) as usize;
            match next(&mut state) % 5 {
                0 => {
                    lines.remove(at);
                }
                1 => {
                    let copy = lines[at].clone();
                    lines.insert(at, copy);
                }
                2 => {
                    let mut chars: Vec<char> = lines[at].chars().collect();
                    if !chars.is_empty() {
                        let k = (next(&mut state) % chars.len() as u64) as usize;
                        chars[k] = (b' ' + (next(&mut state) % 95) as u8) as char;
                    }
                    lines[at] = chars.into_iter().collect();
                }
                3 => lines[at] = lines[at].replace(".T.", ".F."),
                _ => {
                    let keep = (next(&mut state) % (lines.len() as u64 + 1)) as usize;
                    lines.truncate(keep);
                }
            }
            let copy = lines.join("\n");
            match (
                read_step(&copy, &limits()),
                read_step_exact(&copy, &limits()),
            ) {
                (Ok(bodies), Ok(exact)) => {
                    read += 1;
                    assert_eq!(bodies.len(), exact.len());
                    for Body { mesh, .. } in &bodies {
                        for t in &mesh.triangles {
                            assert!(t.iter().all(|v| (*v as usize) < mesh.vertices.len()));
                        }
                        assert!(mesh
                            .vertices
                            .iter()
                            .flatten()
                            .all(|v| v.is_finite() && v.abs() <= 1.0e15));
                    }
                }
                (Err(a), Err(b)) => {
                    refused += 1;
                    assert!(!a.is_empty() && a == b);
                }
                _ => panic!("the two readers disagree"),
            }
        }
        assert!(
            read > 100 && refused > 100,
            "{read} read, {refused} refused"
        );
    }
}
