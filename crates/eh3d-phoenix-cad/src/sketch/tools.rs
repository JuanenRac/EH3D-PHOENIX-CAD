// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch/tools.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! What the drawing tools of the ellipse, the spline and the tangent line make, shared by the
//! window and the command `sketch-edit`.
//!
//! A tangent line is a line with a tangent constraint for each curve it touches. Its ends start at
//! the points of contact and are not tied to the curve: a point that lies on a circle together with
//! a tangent line says the same thing twice at the point of contact, and the solver would call the
//! sketch over-constrained.

use super::{bad_element, Constraint, Element, ElementId, Sketch};
use crate::{CadError, Length};

/// A place in millimetres, in the calculations of this file.
type P = (f64, f64);

const NM: f64 = 1_000_000.0;

fn length(mm: f64) -> Result<Length, CadError> {
    let nm = (mm * NM).round();
    if !nm.is_finite() || nm.abs() >= 9.0e18 {
        return Err(bad_element("a coordinate is out of range"));
    }
    Length::new(nm as i64)
}

fn mm(value: Length) -> f64 {
    value.get() as f64 / NM
}

fn distance(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A circle or an ellipse as a centre, the direction of its first axis and its two semi-axes: a
/// circle is an ellipse with two equal ones.
struct Round {
    center: P,
    axis: P,
    a: f64,
    b: f64,
}

impl Round {
    /// Into the frame where the curve is the circle of radius 1 about the origin.
    fn unit(&self, p: P) -> P {
        let d = (p.0 - self.center.0, p.1 - self.center.1);
        (
            (d.0 * self.axis.0 + d.1 * self.axis.1) / self.a,
            (d.1 * self.axis.0 - d.0 * self.axis.1) / self.b,
        )
    }

    fn back(&self, p: P) -> P {
        let (x, y) = (p.0 * self.a, p.1 * self.b);
        (
            self.center.0 + x * self.axis.0 - y * self.axis.1,
            self.center.1 + x * self.axis.1 + y * self.axis.0,
        )
    }
}

impl Sketch {
    fn place_of(&self, id: ElementId) -> Result<P, CadError> {
        match self.element(id) {
            Some(Element::Point { x, y }) => Ok((mm(*x), mm(*y))),
            _ => Err(bad_element(format!("{id} is not a point"))),
        }
    }

    fn round_of(&self, id: ElementId) -> Result<Round, CadError> {
        match self.element(id) {
            Some(Element::Circle { center, radius }) => Ok(Round {
                center: self.place_of(*center)?,
                axis: (1.0, 0.0),
                a: mm(*radius),
                b: mm(*radius),
            }),
            Some(Element::Arc { center, start, .. }) => {
                let c = self.place_of(*center)?;
                let r = distance(c, self.place_of(*start)?);
                Ok(Round {
                    center: c,
                    axis: (1.0, 0.0),
                    a: r,
                    b: r,
                })
            }
            Some(Element::Ellipse {
                center,
                axis_end,
                semi_minor,
            }) => {
                let c = self.place_of(*center)?;
                let e = self.place_of(*axis_end)?;
                let a = distance(c, e);
                if a <= 0.0 {
                    return Err(bad_element("the ellipse has no first semi-axis"));
                }
                Ok(Round {
                    center: c,
                    axis: ((e.0 - c.0) / a, (e.1 - c.1) / a),
                    a,
                    b: mm(*semi_minor),
                })
            }
            _ => Err(bad_element(format!(
                "{id} is not a circle, an arc or an ellipse"
            ))),
        }
    }

    /// Spans of a uniform cubic B-spline over a chain of control points: each four in a row make
    /// one span, so the spans share three points with the next one and the curve is smooth. A
    /// chain that is to close repeats its first three points at its end.
    pub fn add_spline_chain(&mut self, points: &[ElementId]) -> Result<Vec<ElementId>, CadError> {
        if points.len() < 4 {
            return Err(bad_element("a spline needs four control points or more"));
        }
        let before = self.clone();
        let mut made = Vec::with_capacity(points.len() - 3);
        for four in points.windows(4) {
            match self.add_spline([four[0], four[1], four[2], four[3]]) {
                Ok(id) => made.push(id),
                Err(e) => {
                    *self = before;
                    return Err(e);
                }
            }
        }
        Ok(made)
    }

    /// A line from the point `start` that touches a circle, an arc or an ellipse: of the two there
    /// are, the one whose point of contact is nearer to `near` (millimetres). The point of contact
    /// is a new point. Returns the line.
    pub fn add_tangent_line(
        &mut self,
        start: ElementId,
        curve: ElementId,
        near: (f64, f64),
    ) -> Result<ElementId, CadError> {
        let round = self.round_of(curve)?;
        let from = round.unit(self.place_of(start)?);
        let d = from.0.hypot(from.1);
        // the small margin keeps out a start that lies on the curve to the rounding of a nanometre
        if d <= 1.000_001 {
            return Err(bad_element(
                "the start of a tangent line lies outside the curve",
            ));
        }
        let base = from.1.atan2(from.0);
        let half = (1.0 / d).acos();
        let [p, q] = [base + half, base - half].map(|t| round.back((t.cos(), t.sin())));
        let contact = if distance(p, near) <= distance(q, near) {
            p
        } else {
            q
        };
        let before = self.clone();
        let made = (|| {
            let end = self.add_point(length(contact.0)?, length(contact.1)?)?;
            let line = self.add_line(start, end)?;
            self.add_constraint(Constraint::Tangent(line, curve))?;
            Ok(line)
        })();
        if made.is_err() {
            *self = before;
        }
        made
    }

    /// A line that touches two circles or arcs. The side of each on which it touches is the side
    /// of the line through the two centres where `near_first` and `near_second` (millimetres) are,
    /// so clicks on the same side give an outer tangent and clicks on opposite sides a crossed one.
    pub fn add_common_tangent(
        &mut self,
        first: ElementId,
        near_first: (f64, f64),
        second: ElementId,
        near_second: (f64, f64),
    ) -> Result<ElementId, CadError> {
        for id in [first, second] {
            if !matches!(
                self.element(id),
                Some(Element::Circle { .. } | Element::Arc { .. })
            ) {
                return Err(bad_element(
                    "a line tangent to two curves takes circles and arcs",
                ));
            }
        }
        let (one, two) = (self.round_of(first)?, self.round_of(second)?);
        let (c1, c2) = (one.center, two.center);
        let d = distance(c1, c2);
        let none = || bad_element("the two circles have no such common tangent");
        if d <= 0.0 {
            return Err(none());
        }
        let u = ((c2.0 - c1.0) / d, (c2.1 - c1.1) / d);
        let v = (-u.1, u.0);
        let side = |c: P, p: P| {
            if (p.0 - c.0) * v.0 + (p.1 - c.1) * v.1 < 0.0 {
                -1.0
            } else {
                1.0
            }
        };
        let (s1, s2) = (side(c1, near_first), side(c2, near_second));
        // n is the unit vector from each centre to its contact, up to the sign s of each side
        let along = (s1 * one.a - s2 * two.a) * s1 / d;
        if along.abs() >= 1.0 {
            return Err(none());
        }
        let across = (1.0 - along * along).sqrt();
        let n = (u.0 * along + v.0 * across, u.1 * along + v.1 * across);
        let p1 = (c1.0 + one.a * n.0, c1.1 + one.a * n.1);
        let flip = s1 * s2;
        let p2 = (c2.0 + flip * two.a * n.0, c2.1 + flip * two.a * n.1);
        // n points to the side of the first click only when that side is the positive one
        let (p1, p2) = if s1 > 0.0 {
            (p1, p2)
        } else {
            let mirror = |p: P| {
                let h = (p.0 - c1.0) * v.0 + (p.1 - c1.1) * v.1;
                (p.0 - 2.0 * h * v.0, p.1 - 2.0 * h * v.1)
            };
            (mirror(p1), mirror(p2))
        };
        let before = self.clone();
        let made = (|| {
            let a = self.add_point(length(p1.0)?, length(p1.1)?)?;
            let b = self.add_point(length(p2.0)?, length(p2.1)?)?;
            let line = self.add_line(a, b)?;
            self.add_constraint(Constraint::Tangent(line, first))?;
            self.add_constraint(Constraint::Tangent(line, second))?;
            Ok(line)
        })();
        if made.is_err() {
            *self = before;
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enclosure::Face;
    use crate::sketch::settings::SketchSettings;
    use crate::sketch::SketchPlane;

    fn at(s: &mut Sketch, x: f64, y: f64) -> ElementId {
        s.add_point(length(x).unwrap(), length(y).unwrap()).unwrap()
    }

    fn circle(s: &mut Sketch, x: f64, y: f64, r: f64) -> ElementId {
        let c = at(s, x, y);
        s.add_circle(c, length(r).unwrap()).unwrap()
    }

    fn ends(s: &Sketch, line: ElementId) -> (P, P) {
        match s.element(line) {
            Some(Element::Line { a, b }) => (s.place_of(*a).unwrap(), s.place_of(*b).unwrap()),
            _ => panic!("{line} is not a line"),
        }
    }

    /// The distance from a point to the whole line through two points.
    fn off(line: (P, P), c: P) -> f64 {
        let (a, b) = line;
        ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / distance(a, b)
    }

    #[test]
    fn a_tangent_from_a_point_touches_the_circle_on_the_side_asked_for() {
        let mut s = Sketch::new("s", SketchPlane::on_face(Face::Top)).unwrap();
        let round = circle(&mut s, 0.0, 0.0, 3.0);
        let start = at(&mut s, 5.0, 0.0);
        let line = s.add_tangent_line(start, round, (0.0, 10.0)).unwrap();
        let (_, b) = ends(&s, line);
        assert!(distance(b, (1.8, 2.4)) < 1e-5, "{b:?}");
        assert!((off(ends(&s, line), (0.0, 0.0)) - 3.0).abs() < 1e-5);
        let inside = at(&mut s, 1.0, 0.0);
        let before = s.clone();
        assert!(s.add_tangent_line(inside, round, (0.0, 1.0)).is_err());
        assert!(s.add_tangent_line(start, line, (0.0, 1.0)).is_err());
        assert_eq!(s, before);
    }

    #[test]
    fn a_tangent_to_an_ellipse_touches_it_and_the_solver_keeps_it() {
        let mut s = Sketch::new("s", SketchPlane::on_face(Face::Top)).unwrap();
        let c = at(&mut s, 0.0, 0.0);
        let e = at(&mut s, 4.0, 0.0);
        let ellipse = s.add_ellipse(c, e, length(2.0).unwrap()).unwrap();
        let start = at(&mut s, 8.0, 0.0);
        let line = s.add_tangent_line(start, ellipse, (0.0, 5.0)).unwrap();
        let (_, b) = ends(&s, line);
        // the point of contact is on the ellipse, at x = a*a/d = 2
        assert!((b.0 - 2.0).abs() < 1e-5, "{b:?}");
        assert!((b.0 * b.0 / 16.0 + b.1 * b.1 / 4.0 - 1.0).abs() < 1e-5);
        assert!(s
            .solve(&SketchSettings::defaults())
            .unwrap()
            .into_result()
            .is_ok());
    }

    #[test]
    fn common_tangents_are_outer_or_crossed_by_the_sides_of_the_clicks() {
        for (first, second) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            let mut s = Sketch::new("s", SketchPlane::on_face(Face::Top)).unwrap();
            let a = circle(&mut s, 0.0, 0.0, 2.0);
            let b = circle(&mut s, 10.0, 0.0, 1.0);
            let line = s
                .add_common_tangent(a, (0.0, 2.0 * first), b, (10.0, second))
                .unwrap();
            let (p, q) = ends(&s, line);
            assert!(p.1 * first > 0.0 && q.1 * second > 0.0, "{p:?} {q:?}");
            assert!((off((p, q), (0.0, 0.0)) - 2.0).abs() < 1e-5);
            assert!((off((p, q), (10.0, 0.0)) - 1.0).abs() < 1e-5);
            assert!(s
                .solve(&SketchSettings::defaults())
                .unwrap()
                .into_result()
                .is_ok());
        }
        let mut s = Sketch::new("s", SketchPlane::on_face(Face::Top)).unwrap();
        let big = circle(&mut s, 0.0, 0.0, 5.0);
        let inner = circle(&mut s, 1.0, 0.0, 1.0);
        assert!(s
            .add_common_tangent(big, (0.0, 5.0), inner, (1.0, 1.0))
            .is_err());
    }

    #[test]
    fn a_chain_of_control_points_makes_a_span_for_each_four() {
        let mut s = Sketch::new("s", SketchPlane::on_face(Face::Top)).unwrap();
        let p: Vec<ElementId> = [(0.0, 0.0), (1.0, 2.0), (3.0, 2.0), (4.0, 0.0), (6.0, 1.0)]
            .iter()
            .map(|(x, y)| at(&mut s, *x, *y))
            .collect();
        assert_eq!(s.add_spline_chain(&p).unwrap().len(), 2);
        let before = s.clone();
        assert!(s.add_spline_chain(&p[..3]).is_err());
        assert!(s.add_spline_chain(&[p[0], p[1], p[2], p[3], p[3]]).is_err());
        assert_eq!(s, before);
    }
}
