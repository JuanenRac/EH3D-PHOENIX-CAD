// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/brokensection.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The section along a broken plane: a cutting plane made of several parallel planes joined by
//! steps, as an offset section is drawn so that one view shows the inside at several depths.
//!
//! The planes are across one axis; each one holds from a coordinate to the next along the first
//! axis that the drawing has (see [`crate::section`]: `y` for a plane across `x`, `x` for a
//! plane across `y` and across `z`). Each stage is the ordinary section at its own plane, cut
//! to its stretch of that coordinate, so the result is a [`Section`] of closed outlines that
//! meet along the lines where one stage gives way to the next; the areas of the outlines still
//! add up to the area of the material that the broken plane goes through. The step between two
//! planes is not drawn as material (a section shows no step: the cutting line marks it, see
//! [`crate::drawing::Drawing::add_broken_cut_line`]).

use crate::assembly::Dim;
use crate::drawing::{Drawing, Entity, Layer, Note, View};
use crate::section::{self, Contour, Section};
use crate::solid::Body;
use crate::Length;

/// The most stages of a broken plane.
pub const MAX_STAGES: usize = 16;

/// One plane of the broken plane and where it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    /// The coordinate of this plane along the axis it is across.
    pub position: Length,
    /// The coordinate along the first axis of the drawing where this plane begins (it holds up
    /// to the beginning of the next one). The first stage holds from minus infinity: its `from`
    /// is not used.
    pub from: Length,
}

/// Cuts a polygon to the strip `lo <= u <= hi` (Sutherland and Hodgman, one edge of the strip at
/// a time); the polygon keeps its way round.
fn strip(points: &[(f64, f64)], lo: f64, hi: f64) -> Vec<(f64, f64)> {
    let mut out = points.to_vec();
    for (keep_above, at) in [(true, lo), (false, hi)] {
        if !at.is_finite() || out.is_empty() {
            continue;
        }
        let inside = |p: &(f64, f64)| if keep_above { p.0 >= at } else { p.0 <= at };
        let input = std::mem::take(&mut out);
        for i in 0..input.len() {
            let (a, b) = (input[i], input[(i + 1) % input.len()]);
            match (inside(&a), inside(&b)) {
                (true, true) => out.push(a),
                (true, false) => {
                    out.push(a);
                    out.push(meet(a, b, at));
                }
                (false, true) => out.push(meet(a, b, at)),
                (false, false) => {}
            }
        }
    }
    out
}

/// The point of the segment `a`-`b` on the line `u = at`.
fn meet(a: (f64, f64), b: (f64, f64), at: f64) -> (f64, f64) {
    let t = (at - a.0) / (b.0 - a.0);
    (at, a.1 + t * (b.1 - a.1))
}

fn signed_area(points: &[(f64, f64)]) -> f64 {
    let mut twice = 0.0;
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        twice += p.0 * q.1 - q.0 * p.1;
    }
    twice / 2.0
}

/// The section of some solids along a broken plane across `axis` (see the module documentation).
/// The coordinates `from` of the stages after the first must grow. Refused when there is no
/// stage, more than [`MAX_STAGES`], or when the stretches do not follow each other.
pub fn cut(bodies: &[Body], axis: Dim, stages: &[Stage]) -> Result<Section, String> {
    if stages.is_empty() || stages.len() > MAX_STAGES {
        return Err(format!("a broken plane has from 1 to {MAX_STAGES} planes"));
    }
    if stages[1..].windows(2).any(|w| w[1].from <= w[0].from) {
        return Err("the planes must begin at growing coordinates".to_owned());
    }
    // the plane across y is drawn with x to the right and z up, which turns the other way
    let handed = if axis == Dim::Y { -1.0 } else { 1.0 };
    let mut contours: Vec<Contour> = Vec::new();
    for (i, stage) in stages.iter().enumerate() {
        let lo = if i == 0 {
            f64::NEG_INFINITY
        } else {
            stage.from.get() as f64
        };
        let hi = stages
            .get(i + 1)
            .map_or(f64::INFINITY, |next| next.from.get() as f64);
        for c in section::cut(bodies, axis, stage.position).contours {
            let points = strip(&c.points, lo, hi);
            if points.len() < 3 {
                continue;
            }
            let area_nm2 = handed * signed_area(&points);
            if area_nm2.abs() < 1.0 {
                continue;
            }
            contours.push(Contour {
                body: c.body,
                material: c.material,
                points,
                area_nm2,
            });
        }
    }
    Ok(Section {
        axis,
        position: stages[0].position,
        contours,
    })
}

/// The section along a cutting line that is a path of vertical planes at any angle to each other (the plan of the model is the page, the line goes from
/// vertex to vertex of `path`, in nanometres), drawn as the aligned section of the drawing standards draws it: every leg is turned into the plane of
/// the drawing and the legs follow each other, so the width of the drawing is the length of the path and the height is the height of the model.
///
/// Each leg is the ordinary section of the model by the vertical plane through the leg, cut to the length of the leg. The result is a [`Section`] across
/// `y` (the first axis of the drawing is the length along the path, the second is `z`) of closed outlines that meet along the lines where one leg gives
/// way to the next; the areas of the outlines add up to the area of the material that the planes go through. Refused when the path has fewer than two
/// vertices, more than [`MAX_STAGES`] + 1, a leg shorter than a micrometre or a coordinate that is not a finite number.
pub fn cut_path(bodies: &[Body], path: &[(f64, f64)]) -> Result<Section, String> {
    if path.len() < 2 || path.len() > MAX_STAGES + 1 {
        return Err(format!(
            "a cutting path has from 2 to {} points",
            MAX_STAGES + 1
        ));
    }
    if path.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return Err("a point of the cutting path is not a number".to_owned());
    }
    let mut contours: Vec<Contour> = Vec::new();
    let mut walked = 0.0f64;
    for leg in path.windows(2) {
        let (a, b) = (leg[0], leg[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length < 1.0e3 {
            return Err("a leg of the cutting path is shorter than a micrometre".to_owned());
        }
        // the leg turned to run along x from the origin: the plane across y at 0
        let (c, s) = (dx / length, dy / length);
        let turned: Vec<Body> = bodies
            .iter()
            .map(|body| Body {
                name: body.name.clone(),
                material: body.material.clone(),
                expected_nm3: body.expected_nm3,
                mesh: body.mesh.mapped(|p| {
                    let (x, y) = (p[0] - a.0, p[1] - a.1);
                    [x * c + y * s, -x * s + y * c, p[2]]
                }),
            })
            .collect();
        for contour in section::cut(&turned, Dim::Y, Length::ZERO).contours {
            let mut points = strip(&contour.points, 0.0, length);
            if points.len() < 3 {
                continue;
            }
            for p in &mut points {
                p.0 += walked;
            }
            let area_nm2 = -signed_area(&points);
            if area_nm2.abs() < 1.0 {
                continue;
            }
            contours.push(Contour {
                body: contour.body,
                material: contour.material,
                points,
                area_nm2,
            });
        }
        walked += length;
    }
    Ok(Section {
        axis: Dim::Y,
        position: Length::ZERO,
        contours,
    })
}

/// How far the cutting line goes beyond the box at both ends, in millimetres.
const OVERSHOOT: f64 = 12.0;

/// The length of the arrow at each end of the cutting line, in millimetres.
const ARROW: f64 = 6.0;

/// The axis of the drawing along which the stages of a broken plane across `axis` follow each
/// other (the first axis that the drawing of the section has).
fn along_axis(axis: Dim) -> Dim {
    match axis {
        Dim::X => Dim::Y,
        Dim::Y | Dim::Z => Dim::X,
    }
}

impl Drawing {
    /// Draws the cutting line of a broken plane (see [`cut`]) on this view, the way
    /// [`Drawing::add_cut_line`] draws a straight one: a dashed line for each plane, a heavy line
    /// for each step between two planes, and at both ends a heavy mark with an arrow that points
    /// to the side the section is looked from and the letters `label`. The view must show the
    /// plane edge-on and run along the axis that the stages follow (the plan for a plane across
    /// `y`, the front for one across `z`, the plan for one across `x`); false, and nothing
    /// drawn, otherwise, or when a plane lies outside the box or the drawing is empty.
    pub fn add_broken_cut_line(&mut self, axis: Dim, stages: &[Stage], label: &str) -> bool {
        let (across, up) = match self.view {
            View::Top => (Dim::X, Dim::Y),
            View::Front => (Dim::X, Dim::Z),
            View::Side => (Dim::Y, Dim::Z),
        };
        let vertical = if axis == across {
            true
        } else if axis == up {
            false
        } else {
            return false;
        };
        let along = if vertical { up } else { across };
        if along != along_axis(axis) || stages.is_empty() || self.entities.is_empty() {
            return false;
        }
        let (width, height) = self.extent;
        let (reach, limit) = if vertical {
            (height, width)
        } else {
            (width, height)
        };
        let mm = |v: crate::Length| v.get() as f64 / 1.0e6;
        if stages
            .iter()
            .any(|s| mm(s.position) < 0.0 || mm(s.position) > limit)
        {
            return false;
        }
        let at = |p: f64, s: f64| if vertical { (p, s) } else { (s, p) };
        let end = reach + OVERSHOOT;
        // where each plane begins and ends along the line
        let begins: Vec<f64> = (0..stages.len())
            .map(|i| {
                if i == 0 {
                    -OVERSHOOT
                } else {
                    mm(stages[i].from)
                }
            })
            .collect();
        let mut drawn: Vec<(Layer, Entity)> = Vec::new();
        for (i, st) in stages.iter().enumerate() {
            let to = begins.get(i + 1).copied().unwrap_or(end);
            let p = mm(st.position);
            drawn.push((Layer::Axes, Entity::Line(at(p, begins[i]), at(p, to))));
            if let Some(next) = stages.get(i + 1) {
                drawn.push((
                    Layer::Outline,
                    Entity::Line(at(p, to), at(mm(next.position), to)),
                ));
            }
        }
        let side = if vertical { (1.0, 0.0) } else { (0.0, 1.0) };
        let mut notes = Vec::new();
        for (first, s_end, outward) in [(true, -OVERSHOOT, -1.0), (false, end, 1.0)] {
            let p = mm(if first {
                stages[0].position
            } else {
                stages[stages.len() - 1].position
            });
            let base = at(p, s_end);
            let tip = (base.0 + side.0 * ARROW, base.1 + side.1 * ARROW);
            let back = at(p, s_end - outward * ARROW * 0.5);
            drawn.push((
                Layer::Outline,
                Entity::Line(base, at(p, s_end - outward * 3.0)),
            ));
            drawn.push((Layer::Outline, Entity::Line(base, tip)));
            for k in [1.0, -1.0] {
                let head = (
                    tip.0 - side.0 * ARROW * 0.4 + (back.0 - base.0) * k,
                    tip.1 - side.1 * ARROW * 0.4 + (back.1 - base.1) * k,
                );
                drawn.push((Layer::Outline, Entity::Line(tip, head)));
            }
            notes.push(Note {
                at: at(p, s_end - outward * 5.0),
                text: label.to_owned(),
                measures: None,
                level: 0,
            });
        }
        self.entities.extend(drawn);
        self.notes.extend(notes);
        true
    }
}

impl Drawing {
    /// Draws the cutting line of a path of planes (see [`cut_path`]) on the plan: a dashed line along every leg (extended at both ends), a heavy mark
    /// at every vertex where the line turns, and at both ends a heavy mark with an arrow that points to the side the section is looked from (the left
    /// of the way along the path) and the letters `label`. `path` is in millimetres in the coordinates of the plan, like the entities of the drawing.
    /// False, and nothing drawn, when the view is not the plan, the path has fewer than two points or a leg has no length.
    pub fn add_path_cut_line(&mut self, path: &[(f64, f64)], label: &str) -> bool {
        if self.view != View::Top || path.len() < 2 || self.entities.is_empty() {
            return false;
        }
        let unit = |a: (f64, f64), b: (f64, f64)| {
            let l = (b.0 - a.0).hypot(b.1 - a.1);
            if l > 1.0e-9 {
                Some(((b.0 - a.0) / l, (b.1 - a.1) / l))
            } else {
                None
            }
        };
        let mut directions = Vec::new();
        for w in path.windows(2) {
            match unit(w[0], w[1]) {
                Some(d) => directions.push(d),
                None => return false,
            }
        }
        let mut drawn: Vec<(Layer, Entity)> = Vec::new();
        let last = path.len() - 1;
        for (i, w) in path.windows(2).enumerate() {
            let d = directions[i];
            let from = if i == 0 {
                (w[0].0 - d.0 * OVERSHOOT, w[0].1 - d.1 * OVERSHOOT)
            } else {
                w[0]
            };
            let to = if i + 1 == last {
                (w[1].0 + d.0 * OVERSHOOT, w[1].1 + d.1 * OVERSHOOT)
            } else {
                w[1]
            };
            drawn.push((Layer::Axes, Entity::Line(from, to)));
        }
        // a heavy tick across the line at every vertex where it turns
        for (i, v) in path.iter().enumerate().take(last).skip(1) {
            let (d0, d1) = (directions[i - 1], directions[i]);
            let mut n = (-(d0.1 + d1.1), d0.0 + d1.0);
            let l = n.0.hypot(n.1);
            if l < 1.0e-9 {
                n = (-d0.1, d0.0);
            } else {
                n = (n.0 / l, n.1 / l);
            }
            drawn.push((
                Layer::Outline,
                Entity::Line(
                    (v.0 - n.0 * 3.0, v.1 - n.1 * 3.0),
                    (v.0 + n.0 * 3.0, v.1 + n.1 * 3.0),
                ),
            ));
        }
        let mut notes = Vec::new();
        for (first, outward) in [(true, -1.0), (false, 1.0)] {
            let (p, d) = if first {
                (path[0], directions[0])
            } else {
                (path[last], directions[last - 1])
            };
            let base = (
                p.0 + d.0 * OVERSHOOT * outward,
                p.1 + d.1 * OVERSHOOT * outward,
            );
            // the side the section is looked from: the left of the way along the path
            let side = (-d.1, d.0);
            let tip = (base.0 + side.0 * ARROW, base.1 + side.1 * ARROW);
            let back = (d.0 * outward * ARROW * 0.5, d.1 * outward * ARROW * 0.5);
            drawn.push((
                Layer::Outline,
                Entity::Line(
                    (base.0 - d.0 * outward * 3.0, base.1 - d.1 * outward * 3.0),
                    (base.0 + d.0 * outward * 3.0, base.1 + d.1 * outward * 3.0),
                ),
            ));
            drawn.push((Layer::Outline, Entity::Line(base, tip)));
            for k in [1.0, -1.0] {
                let head = (
                    tip.0 - side.0 * ARROW * 0.4 + back.0 * k,
                    tip.1 - side.1 * ARROW * 0.4 + back.1 * k,
                );
                drawn.push((Layer::Outline, Entity::Line(tip, head)));
            }
            notes.push(Note {
                at: (base.0 + d.0 * outward * 5.0, base.1 + d.1 * outward * 5.0),
                text: label.to_owned(),
                measures: None,
                level: 0,
            });
        }
        self.entities.extend(drawn);
        self.notes.extend(notes);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Mesh;

    fn l(mm: i64) -> Length {
        Length::from_mm(mm).unwrap()
    }

    fn block(name: &str, lo: [i64; 3], hi: [i64; 3]) -> Body {
        let mut m = Mesh::default();
        for k in 0..8 {
            m.vertices.push([
                (if k & 1 == 0 { lo[0] } else { hi[0] }) as f64 * 1.0e6,
                (if k & 2 == 0 { lo[1] } else { hi[1] }) as f64 * 1.0e6,
                (if k & 4 == 0 { lo[2] } else { hi[2] }) as f64 * 1.0e6,
            ]);
        }
        for q in [
            [0u32, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ] {
            m.triangles.push([q[0], q[1], q[2]]);
            m.triangles.push([q[0], q[2], q[3]]);
        }
        let expected_nm3 = m.volume_nm3();
        Body {
            name: name.to_owned(),
            material: String::new(),
            mesh: m,
            expected_nm3,
        }
    }

    const MM2: f64 = 1.0e12;

    /// A low block on the left and a high block on the right: no plane meets both.
    fn stepped() -> Vec<Body> {
        vec![
            block("low", [0, 0, 0], [10, 6, 5]),
            block("high", [10, 0, 5], [20, 6, 10]),
        ]
    }

    #[test]
    fn each_stage_gives_its_own_stretch_of_the_section() {
        let bodies = stepped();
        // one plane across z at 2 mm meets only the low block
        let flat = section::cut(&bodies, Dim::Z, l(2));
        assert!((flat.area_nm2() / MM2 - 60.0).abs() < 1.0e-6);
        // z = 2 up to x = 10 and z = 7 after it: both blocks are cut
        let broken = cut(
            &bodies,
            Dim::Z,
            &[
                Stage {
                    position: l(2),
                    from: l(0),
                },
                Stage {
                    position: l(7),
                    from: l(10),
                },
            ],
        )
        .unwrap();
        assert!(
            (broken.area_nm2() / MM2 - 120.0).abs() < 1.0e-6,
            "{}",
            broken.area_nm2() / MM2
        );
        assert_eq!(broken.contours.len(), 2);
        let names: Vec<&str> = broken.contours.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(names, ["low", "high"]);
        assert_eq!(broken.position, l(2));
    }

    #[test]
    fn a_stage_that_ends_inside_a_part_cuts_the_outline_there() {
        let bodies = vec![block("bar", [0, 0, 0], [30, 10, 10])];
        let broken = cut(
            &bodies,
            Dim::Z,
            &[
                Stage {
                    position: l(3),
                    from: l(0),
                },
                Stage {
                    position: l(6),
                    from: l(12),
                },
            ],
        )
        .unwrap();
        // two pieces of the same bar: 12 mm and 18 mm long, 10 mm wide
        assert!((broken.area_nm2() / MM2 - 300.0).abs() < 1.0e-6);
        assert_eq!(broken.contours.len(), 2);
        // the pieces meet along x = 12
        for c in &broken.contours {
            assert!(c.points.iter().any(|p| (p.0 - 12.0e6).abs() < 1.0));
        }
    }

    #[test]
    fn the_plane_across_y_is_handed_the_other_way_and_still_adds_up() {
        let bodies = vec![block("bar", [0, 0, 0], [30, 10, 10])];
        let broken = cut(
            &bodies,
            Dim::Y,
            &[
                Stage {
                    position: l(2),
                    from: l(0),
                },
                Stage {
                    position: l(8),
                    from: l(15),
                },
            ],
        )
        .unwrap();
        assert!(
            (broken.area_nm2() / MM2 - 300.0).abs() < 1.0e-6,
            "{}",
            broken.area_nm2() / MM2
        );
    }

    fn plan() -> Drawing {
        Drawing {
            view: View::Top,
            entities: vec![(Layer::Outline, Entity::Line((0.0, 0.0), (100.0, 0.0)))],
            notes: Vec::new(),
            extent: (100.0, 50.0),
            dxf_dimensions: false,
        }
    }

    #[test]
    fn the_cutting_line_of_a_broken_plane_has_a_step_and_two_marks() {
        let stages = [
            Stage {
                position: l(10),
                from: l(0),
            },
            Stage {
                position: l(30),
                from: l(40),
            },
        ];
        let mut d = plan();
        assert!(d.add_broken_cut_line(Dim::Y, &stages, "A-A"));
        // the base line, two planes, one step and, at each end, a mark, an arrow and two strokes
        assert_eq!(d.entities.len(), 1 + 2 + 1 + 2 * 4);
        assert_eq!(d.notes.len(), 2);
        assert!(d.notes.iter().all(|n| n.text == "A-A"));
        // the step joins the two planes at x = 40
        assert!(d
            .entities
            .iter()
            .any(|(_, e)| *e == Entity::Line((40.0, 10.0), (40.0, 30.0))));
        // the plane across z is not edge-on in the plan, and a plane outside the box is refused
        let mut other = plan();
        assert!(!other.add_broken_cut_line(Dim::Z, &stages, "A-A"));
        let far = [Stage {
            position: l(80),
            from: l(0),
        }];
        assert!(!other.add_broken_cut_line(Dim::Y, &far, "A-A"));
        assert!(!other.add_broken_cut_line(Dim::Y, &[], "A-A"));
        assert_eq!(other.entities.len(), 1);
        // the planes across x follow y, which the plan runs along vertically
        let mut x = plan();
        assert!(x.add_broken_cut_line(Dim::X, &stages, "B-B"));
    }

    #[test]
    fn one_stage_is_the_plain_section_and_bad_stages_are_refused() {
        let bodies = stepped();
        let one = cut(
            &bodies,
            Dim::Z,
            &[Stage {
                position: l(2),
                from: l(0),
            }],
        )
        .unwrap();
        assert_eq!(one, section::cut(&bodies, Dim::Z, l(2)));
        assert!(cut(&bodies, Dim::Z, &[]).is_err());
        let many: Vec<Stage> = (0..17)
            .map(|k| Stage {
                position: l(1),
                from: l(k),
            })
            .collect();
        assert!(cut(&bodies, Dim::Z, &many).is_err());
        let back = [
            Stage {
                position: l(1),
                from: l(0),
            },
            Stage {
                position: l(2),
                from: l(10),
            },
            Stage {
                position: l(3),
                from: l(10),
            },
        ];
        assert!(cut(&bodies, Dim::Z, &back).is_err());
    }

    /// A block of 20 by 6 by 10 mm.
    fn slab() -> Vec<Body> {
        vec![block("slab", [0, 0, 0], [20, 6, 10])]
    }

    fn nm(x: f64, y: f64) -> (f64, f64) {
        (x * 1.0e6, y * 1.0e6)
    }

    #[test]
    fn a_path_of_planes_at_any_angle_adds_up_the_length_of_the_path() {
        // east along y = 1 for 10 mm, then north-east to (15, 6): 5 sqrt 2 mm more, all inside
        let path = [nm(0.0, 1.0), nm(10.0, 1.0), nm(15.0, 6.0)];
        let s = cut_path(&slab(), &path).unwrap();
        let area = s.area_nm2() / MM2;
        let expected = (10.0 + 50.0f64.sqrt()) * 10.0;
        assert!((area - expected).abs() < 1.0e-6, "{area} {expected}");
        // the outlines run from 0 to the length of the path
        let (lo, hi) = s
            .contours
            .iter()
            .flat_map(|c| c.points.iter())
            .fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.0), h.max(p.0)));
        assert!(lo.abs() < 1.0e-3);
        assert!((hi / 1.0e6 - (10.0 + 50.0f64.sqrt())).abs() < 1.0e-9);
        // a path that turns back on itself still adds up every leg
        let back = [nm(0.0, 1.0), nm(10.0, 1.0), nm(10.0, 5.0), nm(2.0, 5.0)];
        let b = cut_path(&slab(), &back).unwrap();
        assert!(((b.area_nm2() / MM2) - (10.0 + 4.0 + 8.0) * 10.0).abs() < 1.0e-6);
    }

    #[test]
    fn a_path_that_leaves_the_model_cuts_only_what_it_crosses() {
        // the first leg is outside the block (y = 8), the second goes through it
        let path = [nm(0.0, 8.0), nm(10.0, 8.0), nm(10.0, 2.0)];
        let s = cut_path(&slab(), &path).unwrap();
        assert!(((s.area_nm2() / MM2) - 4.0 * 10.0).abs() < 1.0e-6);
        // the material of the second leg starts after the first one
        let lo = s
            .contours
            .iter()
            .flat_map(|c| c.points.iter())
            .fold(f64::MAX, |l, p| l.min(p.0));
        assert!((lo / 1.0e6 - 12.0).abs() < 1.0e-9);
    }

    #[test]
    fn a_path_is_refused_when_it_has_no_legs_or_a_leg_has_no_length() {
        assert!(cut_path(&slab(), &[nm(0.0, 0.0)]).is_err());
        assert!(cut_path(&slab(), &[nm(1.0, 1.0), nm(1.0, 1.0)]).is_err());
        assert!(cut_path(&slab(), &[nm(1.0, 1.0), (f64::NAN, 2.0)]).is_err());
        let long: Vec<(f64, f64)> = (0..=MAX_STAGES + 1).map(|i| nm(i as f64, 0.0)).collect();
        assert!(cut_path(&slab(), &long).is_err());
    }

    #[test]
    fn the_cutting_line_of_a_path_marks_the_legs_the_turns_and_both_ends() {
        let mut d = plan();
        let before = d.entities.len();
        assert!(d.add_path_cut_line(&[(0.0, 1.0), (10.0, 1.0), (15.0, 6.0)], "A"));
        // two legs, one tick at the turn, and at each end a mark, an arrow and two barbs
        assert_eq!(d.entities.len() - before, 2 + 1 + 2 * 4);
        assert_eq!(d.notes.iter().filter(|n| n.text == "A").count(), 2);
        let mut front = plan();
        front.view = View::Front;
        assert!(!front.add_path_cut_line(&[(0.0, 0.0), (1.0, 0.0)], "A"));
        assert!(!d.add_path_cut_line(&[(1.0, 1.0), (1.0, 1.0)], "A"));
    }
}
