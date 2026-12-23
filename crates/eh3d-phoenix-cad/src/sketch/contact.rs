// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch/contact.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The point where an ellipse or a span of a spline touches a line, a circle or an arc.
//!
//! The point of contact is an unknown of the solver: for a span its parameter `t`, for an ellipse
//! the pair `(c, s)` of the cosine and the sine of its parameter, held on the unit circle by a row
//! of its own. So no function of the mathematical library is used, and the same sketch gives the
//! same bits on every computer. The other rows say that the point of the curve is on the line (or
//! at the radius of the circle) and that the tangent of the curve there is along the line (or
//! square to the radius). The solver starts from the best of a fixed set of samples of the curve.

use super::curve::{spline_weights, weighted, Pt};
use super::ElementId;

/// The two elements of a tangent with a curve.
pub(super) struct Contact {
    /// The ellipse or the span.
    pub curve: ElementId,
    /// The line, the circle or the arc.
    pub other: ElementId,
}

/// A curve with its figures.
pub(super) enum Curve {
    Ellipse { center: Pt, axis_end: Pt, b: f64 },
    Span([Pt; 4]),
}

/// What the curve touches.
pub(super) enum Other {
    Line(Pt, Pt),
    Circle(Pt, f64),
}

/// How many samples the start is chosen from (a whole ellipse, or a span).
const SAMPLES: i32 = 64;

fn length(v: Pt) -> f64 {
    (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-12)
}

impl Curve {
    /// The point and the direction of the curve at the parameter in `u`.
    fn at(&self, u: &[f64]) -> (Pt, Pt) {
        match *self {
            Curve::Ellipse {
                center,
                axis_end,
                b,
            } => {
                let d = (axis_end.0 - center.0, axis_end.1 - center.1);
                let a = length(d);
                let e = (d.0 / a, d.1 / a);
                let (c, s) = (u[0], u[1]);
                (
                    (
                        center.0 + a * c * e.0 - b * s * e.1,
                        center.1 + a * c * e.1 + b * s * e.0,
                    ),
                    (-a * s * e.0 - b * c * e.1, -a * s * e.1 + b * c * e.0),
                )
            }
            Curve::Span(ref control) => {
                let (w, d, _) = spline_weights(u[0]);
                (weighted(control, &w), weighted(control, &d))
            }
        }
    }
}

/// The rows of the contact with the parameter in `u`: two for a span, three for an ellipse.
pub(super) fn rows(curve: &Curve, other: &Other, u: &[f64], out: &mut Vec<f64>) {
    let (p, t) = curve.at(u);
    let tl = length(t);
    match *other {
        Other::Line(a, b) => {
            let d = (b.0 - a.0, b.1 - a.1);
            let dl = length(d);
            out.push((d.0 * (p.1 - a.1) - d.1 * (p.0 - a.0)) / dl);
            out.push((d.0 * t.1 - d.1 * t.0) / (dl * tl));
        }
        Other::Circle(c, r) => {
            let w = (p.0 - c.0, p.1 - c.1);
            let wl = length(w);
            out.push(wl - r);
            out.push((w.0 * t.0 + w.1 * t.1) / (wl * tl));
        }
    }
    if let Curve::Ellipse { .. } = curve {
        out.push(u[0] * u[0] + u[1] * u[1] - 1.0);
    }
}

/// The parameter the solver starts from: the sample of the curve that is nearest to touching.
pub(super) fn start(curve: &Curve, other: &Other) -> Vec<f64> {
    let mut samples: Vec<Vec<f64>> = Vec::new();
    match curve {
        Curve::Ellipse { .. } => {
            // the rational points of the unit circle: a half for each sign of the cosine
            for half in [1.0, -1.0] {
                for k in 0..=SAMPLES / 2 {
                    let w = f64::from(k - SAMPLES / 4) / f64::from(SAMPLES / 4);
                    let n = 1.0 + w * w;
                    samples.push(vec![half * (1.0 - w * w) / n, half * 2.0 * w / n]);
                }
            }
        }
        Curve::Span(_) => {
            for k in 0..=SAMPLES {
                samples.push(vec![f64::from(k) / f64::from(SAMPLES)]);
            }
        }
    }
    let score = |u: &[f64]| {
        let mut out = Vec::with_capacity(3);
        rows(curve, other, u, &mut out);
        out[0].abs() + out[1].abs()
    };
    let mut best = (f64::INFINITY, 0);
    for (i, u) in samples.iter().enumerate() {
        let s = score(u);
        if s < best.0 {
            best = (s, i);
        }
    }
    samples.swap_remove(best.1)
}

#[cfg(test)]
mod tests {
    use super::super::{Constraint, Dim, Sketch, SketchPlane};
    use crate::sketch::settings::SketchSettings;
    use crate::{Face, Length};

    fn mm(v: i64) -> Length {
        Length::new(v * 1_000_000).unwrap()
    }

    fn sketch() -> Sketch {
        Sketch::new("contact", SketchPlane::on_face(Face::Top)).unwrap()
    }

    fn solve(k: &mut Sketch) -> usize {
        k.solve(&SketchSettings::defaults())
            .unwrap()
            .into_result()
            .unwrap()
    }

    fn at(k: &Sketch, id: super::ElementId) -> (f64, f64) {
        let (x, y) = k.point(id).unwrap();
        (x.get() as f64 / 1e6, y.get() as f64 / 1e6)
    }

    /// An ellipse of 10 by 4 mm about the origin, held.
    fn held_ellipse(k: &mut Sketch) -> super::ElementId {
        let c = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(10), mm(0)).unwrap();
        let ellipse = k.add_ellipse(c, e, mm(4)).unwrap();
        k.fix_point(c).unwrap();
        k.fix_point(e).unwrap();
        k.add_constraint(Constraint::SemiAxis {
            ellipse,
            second: true,
            dim: Dim::fixed(mm(4)),
        })
        .unwrap();
        ellipse
    }

    #[test]
    fn a_horizontal_line_is_brought_to_the_top_of_an_ellipse() {
        let mut k = sketch();
        let ellipse = held_ellipse(&mut k);
        let a = k.add_point(mm(-5), mm(6)).unwrap();
        let b = k.add_point(mm(5), mm(6)).unwrap();
        let line = k.add_line(a, b).unwrap();
        k.add_constraint(Constraint::Horizontal(line)).unwrap();
        k.add_constraint(Constraint::Tangent(line, ellipse))
            .unwrap();
        // the line slides along itself: the two first coordinates are free
        assert_eq!(solve(&mut k), 2);
        assert!((at(&k, a).1 - 4.0).abs() < 1e-6, "{:?}", at(&k, a));
        assert!((at(&k, b).1 - 4.0).abs() < 1e-6);
    }

    #[test]
    fn a_circle_is_brought_to_touch_an_ellipse_from_outside() {
        let mut k = sketch();
        let ellipse = held_ellipse(&mut k);
        let c = k.add_point(mm(13), mm(0)).unwrap();
        let circle = k.add_circle(c, mm(2)).unwrap();
        let o = k.add_point(mm(0), mm(0)).unwrap();
        k.fix_point(o).unwrap();
        k.add_constraint(Constraint::HorizontalPoints(o, c))
            .unwrap();
        k.add_constraint(Constraint::Radius {
            round: circle,
            dim: Dim::fixed(mm(2)),
        })
        .unwrap();
        k.add_constraint(Constraint::Tangent(circle, ellipse))
            .unwrap();
        assert_eq!(solve(&mut k), 0);
        assert!((at(&k, c).0 - 12.0).abs() < 1e-6, "{:?}", at(&k, c));
    }

    #[test]
    fn a_line_is_brought_to_touch_a_span_of_a_spline() {
        let mut k = sketch();
        let controls = [
            k.add_point(mm(0), mm(0)).unwrap(),
            k.add_point(mm(6), mm(6)).unwrap(),
            k.add_point(mm(12), mm(6)).unwrap(),
            k.add_point(mm(18), mm(0)).unwrap(),
        ];
        for p in controls {
            k.fix_point(p).unwrap();
        }
        let span = k.add_spline(controls).unwrap();
        let a = k.add_point(mm(0), mm(8)).unwrap();
        let b = k.add_point(mm(18), mm(8)).unwrap();
        let line = k.add_line(a, b).unwrap();
        k.add_constraint(Constraint::Horizontal(line)).unwrap();
        k.add_constraint(Constraint::Tangent(line, span)).unwrap();
        assert_eq!(solve(&mut k), 2);
        // the top of the span is at t = 1/2: (P0 + 23 P1 + 23 P2 + P3) / 48
        assert!((at(&k, a).1 - 5.75).abs() < 1e-6, "{:?}", at(&k, a));
    }

    #[test]
    fn a_circle_is_brought_to_touch_a_span_of_a_spline() {
        let mut k = sketch();
        let controls = [
            k.add_point(mm(0), mm(0)).unwrap(),
            k.add_point(mm(6), mm(6)).unwrap(),
            k.add_point(mm(12), mm(6)).unwrap(),
            k.add_point(mm(18), mm(0)).unwrap(),
        ];
        for p in controls {
            k.fix_point(p).unwrap();
        }
        let span = k.add_spline(controls).unwrap();
        let c = k.add_point(mm(9), mm(9)).unwrap();
        let circle = k.add_circle(c, mm(1)).unwrap();
        let below = k.add_point(mm(9), mm(0)).unwrap();
        k.fix_point(below).unwrap();
        k.add_constraint(Constraint::VerticalPoints(below, c))
            .unwrap();
        k.add_constraint(Constraint::Radius {
            round: circle,
            dim: Dim::fixed(mm(1)),
        })
        .unwrap();
        k.add_constraint(Constraint::Tangent(circle, span)).unwrap();
        assert_eq!(solve(&mut k), 0);
        assert!((at(&k, c).1 - 6.75).abs() < 1e-6, "{:?}", at(&k, c));
    }

    #[test]
    fn two_ellipses_are_made_equal_and_concentric() {
        let mut k = sketch();
        let first = held_ellipse(&mut k);
        let c = k.add_point(mm(3), mm(2)).unwrap();
        let e = k.add_point(mm(3), mm(8)).unwrap();
        let second = k.add_ellipse(c, e, mm(1)).unwrap();
        k.add_constraint(Constraint::Equal(first, second)).unwrap();
        k.add_constraint(Constraint::Concentric(first, second))
            .unwrap();
        // the second may turn
        assert_eq!(solve(&mut k), 1);
        let (p, q) = (at(&k, c), at(&k, e));
        assert!(p.0.abs() < 1e-6 && p.1.abs() < 1e-6, "{p:?}");
        assert!((((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt() - 10.0).abs() < 1e-5);
        assert_eq!(
            k.measured(super::super::ConstraintId(3)).unwrap(),
            Constraint::SemiAxis {
                ellipse: first,
                second: true,
                dim: Dim::fixed(mm(4)),
            }
        );
    }

    #[test]
    fn the_constraints_of_curves_are_written_as_version_five_and_read_back() {
        use crate::sketch::file;
        let mut k = sketch();
        let ellipse = held_ellipse(&mut k);
        let text = file::to_text(&k);
        assert!(text.starts_with("phoenix-sketch 5\n"), "{text}");
        assert!(text.contains("semi_axis_2 "), "{text}");
        let back = file::from_text(&text).unwrap();
        assert_eq!(back, k);
        let old = text.replace("phoenix-sketch 5", "phoenix-sketch 4");
        let e = file::from_text(&old).unwrap_err().to_string();
        assert!(e.contains("needs a file of version 5"), "{e}");
        let mut m = sketch();
        let c = m.add_point(mm(0), mm(0)).unwrap();
        let p = m.add_point(mm(5), mm(0)).unwrap();
        let other = m.add_ellipse(c, p, mm(2)).unwrap();
        assert_eq!(file::version_of(&m), file::CURVES_VERSION);
        let q = m.add_point(mm(0), mm(9)).unwrap();
        let circle = m.add_circle(q, mm(1)).unwrap();
        m.add_constraint(Constraint::Tangent(other, circle))
            .unwrap();
        assert_eq!(file::version_of(&m), file::CURVE_KINDS_VERSION);
        assert!(k.element(ellipse).is_some());
    }

    #[test]
    fn a_line_and_an_arc_that_share_an_end_stay_tangent() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let p = k.add_point(mm(10), mm(0)).unwrap();
        let line = k.add_line(a, p).unwrap();
        let c = k.add_point(mm(11), mm(5)).unwrap();
        let q = k.add_point(mm(15), mm(5)).unwrap();
        let arc = k.add_arc(c, p, q).unwrap();
        k.fix_point(a).unwrap();
        k.add_constraint(Constraint::Horizontal(line)).unwrap();
        k.add_constraint(Constraint::Tangent(line, arc)).unwrap();
        solve(&mut k);
        // the centre is straight above the end they share
        assert!((at(&k, c).0 - at(&k, p).0).abs() < 1e-6, "{:?}", at(&k, c));
    }

    #[test]
    fn a_rounded_corner_stays_tangent_when_its_radius_changes() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let v = k.add_point(mm(20), mm(0)).unwrap();
        let b = k.add_point(mm(20), mm(20)).unwrap();
        let first = k.add_line(a, v).unwrap();
        let second = k.add_line(v, b).unwrap();
        k.add_constraint(Constraint::Horizontal(first)).unwrap();
        k.add_constraint(Constraint::Vertical(second)).unwrap();
        let rounded = k.round_corner(first, second, mm(3)).unwrap();
        solve(&mut k);
        k.set_length_dimension(rounded.radius, mm(6)).unwrap();
        solve(&mut k);
        let Some(super::super::Element::Arc { center, start, end }) =
            k.element(rounded.arc).copied()
        else {
            panic!("not an arc");
        };
        let c = at(&k, center);
        let (s, e) = (at(&k, start), at(&k, end));
        // one end is straight above or below the centre and the other beside it
        for p in [s, e] {
            assert!(
                (p.0 - c.0).abs() < 1e-5 || (p.1 - c.1).abs() < 1e-5,
                "{p:?} {c:?}"
            );
        }
    }

    #[test]
    fn a_mirrored_ellipse_keeps_the_second_semi_axis_of_its_original() {
        let mut k = sketch();
        let c = k.add_point(mm(5), mm(0)).unwrap();
        let e = k.add_point(mm(8), mm(0)).unwrap();
        let ellipse = k.add_ellipse(c, e, mm(2)).unwrap();
        let a = k.add_point(mm(0), mm(-9)).unwrap();
        let b = k.add_point(mm(0), mm(9)).unwrap();
        let axis = k.add_line(a, b).unwrap();
        let made = k.mirror(&[ellipse], axis, true).unwrap();
        k.add_constraint(Constraint::SemiAxis {
            ellipse,
            second: true,
            dim: Dim::fixed(mm(3)),
        })
        .unwrap();
        solve(&mut k);
        let Some(super::super::Element::Ellipse { semi_minor, .. }) = k.element(made[0]) else {
            panic!("not an ellipse");
        };
        assert_eq!(*semi_minor, mm(3));
    }
}
