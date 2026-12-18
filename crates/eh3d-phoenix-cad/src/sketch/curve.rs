// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch/curve.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The geometry of the two curves of a sketch that are neither a line nor a circle: the ellipse
//! and a span of a uniform cubic B-spline.
//!
//! * an ellipse is the point `c + a cos(t) e1 + b sin(t) e2`, where `e1` is the unit vector from
//!   the centre to the end of the first semi-axis (`a` is its length), `e2` is `e1` turned a
//!   quarter turn counter-clockwise and `b` is the second semi-axis;
//! * a span of a B-spline with the control points `P0..P3` is
//!   `C(t) = b0(t) P0 + b1(t) P1 + b2(t) P2 + b3(t) P3` for `t` from 0 to 1, with the weights of
//!   [`spline_weights`]; it starts at `(P0 + 4 P1 + P2) / 6` and ends at `(P1 + 4 P2 + P3) / 6`,
//!   so a chain of spans that share three control points with the next one is smooth (the second
//!   derivative is continuous).
//!
//! The functions work on pairs of numbers in any one unit and know no unit. The polylines that
//! stand for the curves are cut so that no chord sags from the true curve by more than a
//! tolerance given by the caller (in the unit of the points), by doubling the number of chords
//! until it holds; the number of chords is bounded.

use super::{Element, ElementId, Sketch};

/// A point.
pub type Pt = (f64, f64);

impl Sketch {
    /// The polyline that stands for an ellipse (its corners, counter-clockwise, the first not
    /// repeated) or for a span of a spline (from its start to its end), in nanometres, with no
    /// chord sagging from the curve by more than `tolerance_nm`; `None` for any other element.
    pub fn curve_polyline_nm(&self, id: ElementId, tolerance_nm: f64) -> Option<Vec<Pt>> {
        let at = |p: ElementId| {
            self.point(p)
                .ok()
                .map(|(x, y)| (x.get() as f64, y.get() as f64))
        };
        match *self.element(id)? {
            Element::Ellipse {
                center,
                axis_end,
                semi_minor,
            } => Some(ellipse_flat(
                at(center)?,
                at(axis_end)?,
                semi_minor.get() as f64,
                tolerance_nm,
            )),
            Element::Spline { controls } => {
                let c = [
                    at(controls[0])?,
                    at(controls[1])?,
                    at(controls[2])?,
                    at(controls[3])?,
                ];
                Some(spline_flat(&c, tolerance_nm))
            }
            _ => None,
        }
    }
}

/// The most chords that stand for a whole ellipse or for a span of a spline.
pub const MAX_CHORDS: usize = 4096;

/// The chords a curve starts from before the sag is looked at: an ellipse, and a span.
const START_ELLIPSE: usize = 32;
const START_SPAN: usize = 8;

/// The point of an ellipse at the parameter `t` (an angle, in radians).
pub fn ellipse_at(c: Pt, axis_end: Pt, b: f64, t: f64) -> Pt {
    let d = (axis_end.0 - c.0, axis_end.1 - c.1);
    let a = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-300);
    let e1 = (d.0 / a, d.1 / a);
    let (sin, cos) = t.sin_cos();
    (
        c.0 + a * cos * e1.0 - b * sin * e1.1,
        c.1 + a * cos * e1.1 + b * sin * e1.0,
    )
}

/// `n` points round an ellipse, from the end of the first semi-axis counter-clockwise; the first
/// is not repeated at the end.
pub fn ellipse_points(c: Pt, axis_end: Pt, b: f64, n: usize) -> Vec<Pt> {
    let n = n.max(3);
    (0..n)
        .map(|k| ellipse_at(c, axis_end, b, std::f64::consts::TAU * k as f64 / n as f64))
        .collect()
}

/// The weights of the four control points of a span of a uniform cubic B-spline at `t`, those of
/// its first derivative and those of its second.
pub fn spline_weights(t: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let (t2, t3) = (t * t, t * t * t);
    let s = 1.0 - t;
    (
        [
            s * s * s / 6.0,
            (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
            (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
            t3 / 6.0,
        ],
        [
            -s * s / 2.0,
            (3.0 * t2 - 4.0 * t) / 2.0,
            (-3.0 * t2 + 2.0 * t + 1.0) / 2.0,
            t2 / 2.0,
        ],
        [s, 3.0 * t - 2.0, -3.0 * t + 1.0, t],
    )
}

/// The control points weighted by `w`.
pub fn weighted(c: &[Pt; 4], w: &[f64; 4]) -> Pt {
    (
        c[0].0 * w[0] + c[1].0 * w[1] + c[2].0 * w[2] + c[3].0 * w[3],
        c[0].1 * w[0] + c[1].1 * w[1] + c[2].1 * w[2] + c[3].1 * w[3],
    )
}

/// The point of a span of a spline at `t` (from 0 to 1).
pub fn spline_at(c: &[Pt; 4], t: f64) -> Pt {
    weighted(c, &spline_weights(t).0)
}

/// `n + 1` points along a span, from its start to its end.
pub fn spline_points(c: &[Pt; 4], n: usize) -> Vec<Pt> {
    let n = n.max(1);
    (0..=n).map(|k| spline_at(c, k as f64 / n as f64)).collect()
}

/// The largest sag of the chords of `n` equal steps of the parameter from `t0` to `t1`: the
/// distance from the middle of each chord to the curve at the middle of its step.
fn worst_sag(at: &dyn Fn(f64) -> Pt, t0: f64, t1: f64, n: usize) -> f64 {
    let step = (t1 - t0) / n as f64;
    let mut worst = 0.0f64;
    let mut prev = at(t0);
    for k in 0..n {
        let next = at(t0 + step * (k + 1) as f64);
        let mid = at(t0 + step * (k as f64 + 0.5));
        let chord_mid = ((prev.0 + next.0) / 2.0, (prev.1 + next.1) / 2.0);
        let d = ((mid.0 - chord_mid.0).powi(2) + (mid.1 - chord_mid.1).powi(2)).sqrt();
        worst = worst.max(d);
        prev = next;
    }
    worst
}

/// The number of chords, a power of two times `start`, with which no chord of the curve sags by
/// more than `tolerance` (or the most there are).
fn chords_for(at: &dyn Fn(f64) -> Pt, t0: f64, t1: f64, start: usize, tolerance: f64) -> usize {
    let mut n = start;
    while n < MAX_CHORDS && worst_sag(at, t0, t1, n) > tolerance {
        n *= 2;
    }
    n.min(MAX_CHORDS)
}

/// The corners of the polygon that stands for an ellipse, from the end of its first semi-axis,
/// counter-clockwise, the first not repeated: no chord sags more than `tolerance`.
pub fn ellipse_flat(c: Pt, axis_end: Pt, b: f64, tolerance: f64) -> Vec<Pt> {
    let at = |t: f64| ellipse_at(c, axis_end, b, t);
    let n = chords_for(&at, 0.0, std::f64::consts::TAU, START_ELLIPSE, tolerance);
    ellipse_points(c, axis_end, b, n)
}

/// The points of the polyline that stands for a span of a spline, from its start to its end: no
/// chord sags more than `tolerance`.
pub fn spline_flat(c: &[Pt; 4], tolerance: f64) -> Vec<Pt> {
    let at = |t: f64| spline_at(c, t);
    let n = chords_for(&at, 0.0, 1.0, START_SPAN, tolerance);
    spline_points(c, n)
}

/// The signed distance from `p` to the span (the sign says on which side of the curve it is, by
/// the cross product of the tangent and the way to the point): the nearest point is the best of
/// `samples + 1` samples refined by `steps` steps of Newton on the squared distance, kept inside
/// the span.
pub fn spline_signed_distance(p: Pt, c: &[Pt; 4], samples: usize, steps: usize) -> f64 {
    let n = samples.max(1);
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let q = spline_at(c, t);
        let d2 = (q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1);
        if d2 < best.0 {
            best = (d2, t);
        }
    }
    let mut t = best.1;
    for _ in 0..steps {
        let (w0, w1, w2) = spline_weights(t);
        let (q, d1, d2) = (weighted(c, &w0), weighted(c, &w1), weighted(c, &w2));
        let r = (q.0 - p.0, q.1 - p.1);
        let num = r.0 * d1.0 + r.1 * d1.1;
        let den = d1.0 * d1.0 + d1.1 * d1.1 + r.0 * d2.0 + r.1 * d2.1;
        if den <= 1e-12 {
            break;
        }
        t = (t - num / den).clamp(0.0, 1.0);
    }
    let (w0, w1, _) = spline_weights(t);
    let (q, tangent) = (weighted(c, &w0), weighted(c, &w1));
    let r = (p.0 - q.0, p.1 - q.1);
    let cross = tangent.0 * r.1 - tangent.1 * r.0;
    let d = (r.0 * r.0 + r.1 * r.1).sqrt();
    if cross < 0.0 {
        -d
    } else {
        d
    }
}

/// The row of a point on an ellipse: the point taken into the axes of the ellipse and put in
/// `x^2/a^2 + y^2/b^2 - 1`, times `a b / (a + b)` so that it is a length (for a circle, the first
/// order of the distance from the circle). It is smooth everywhere, also at the centre.
pub fn ellipse_row(p: Pt, c: Pt, axis_end: Pt, b: f64) -> f64 {
    let d = (axis_end.0 - c.0, axis_end.1 - c.1);
    let a = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-12);
    let e1 = (d.0 / a, d.1 / a);
    let w = (p.0 - c.0, p.1 - c.1);
    let u = w.0 * e1.0 + w.1 * e1.1;
    let v = w.1 * e1.0 - w.0 * e1.1;
    let b = b.max(1e-12);
    (u * u / (a * a) + v * v / (b * b) - 1.0) * (a * b) / (a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn an_ellipse_starts_at_the_end_of_its_first_semi_axis_and_turns_with_it() {
        let p = ellipse_at((1.0, 2.0), (4.0, 2.0), 2.0, 0.0);
        assert!(near(p.0, 4.0) && near(p.1, 2.0));
        let q = ellipse_at((1.0, 2.0), (4.0, 2.0), 2.0, std::f64::consts::FRAC_PI_2);
        assert!(near(q.0, 1.0) && near(q.1, 4.0));
        // turned by a quarter: the first semi-axis points up
        let r = ellipse_at((0.0, 0.0), (0.0, 3.0), 1.0, std::f64::consts::FRAC_PI_2);
        assert!(near(r.0, -1.0) && near(r.1, 0.0));
    }

    #[test]
    fn every_point_of_an_ellipse_is_a_zero_of_its_row() {
        for k in 0..16 {
            let t = k as f64 * 0.4;
            let p = ellipse_at((3.0, -1.0), (3.0 + 2.0, -1.0 + 3.0), 1.5, t);
            assert!(ellipse_row(p, (3.0, -1.0), (5.0, 2.0), 1.5).abs() < 1e-9);
        }
        assert!(ellipse_row((10.0, 10.0), (3.0, -1.0), (5.0, 2.0), 1.5) > 1.0);
        assert!(ellipse_row((3.0, -1.0), (3.0, -1.0), (5.0, 2.0), 1.5) < 0.0);
    }

    #[test]
    fn the_row_of_a_circle_is_the_distance_to_it_to_the_first_order() {
        let r = ellipse_row((10.5, 0.0), (0.0, 0.0), (10.0, 0.0), 10.0);
        assert!((r - 0.5).abs() < 0.02, "{r}");
        let inside = ellipse_row((9.5, 0.0), (0.0, 0.0), (10.0, 0.0), 10.0);
        assert!((inside + 0.5).abs() < 0.02, "{inside}");
    }

    #[test]
    fn a_span_of_a_spline_runs_between_the_thirds_of_its_polygon() {
        let c = [(0.0, 0.0), (3.0, 0.0), (6.0, 3.0), (9.0, 3.0)];
        let s = spline_at(&c, 0.0);
        assert!(near(s.0, (0.0 + 12.0 + 6.0) / 6.0) && near(s.1, (0.0 + 0.0 + 3.0) / 6.0));
        let e = spline_at(&c, 1.0);
        assert!(near(e.0, (3.0 + 24.0 + 9.0) / 6.0) && near(e.1, (0.0 + 12.0 + 3.0) / 6.0));
        // the weights add up to one and the derivatives to zero
        for k in 0..=10 {
            let (w, d1, d2) = spline_weights(k as f64 / 10.0);
            assert!(near(w.iter().sum::<f64>(), 1.0));
            assert!(near(d1.iter().sum::<f64>(), 0.0));
            assert!(near(d2.iter().sum::<f64>(), 0.0));
        }
    }

    #[test]
    fn two_spans_that_share_three_points_meet_with_the_same_tangent() {
        let a = [(0.0, 0.0), (3.0, 1.0), (6.0, -1.0), (9.0, 2.0)];
        let b = [(3.0, 1.0), (6.0, -1.0), (9.0, 2.0), (12.0, 0.0)];
        let (end_a, start_b) = (spline_at(&a, 1.0), spline_at(&b, 0.0));
        assert!(near(end_a.0, start_b.0) && near(end_a.1, start_b.1));
        let (wa, wb) = (spline_weights(1.0).1, spline_weights(0.0).1);
        let (ta, tb) = (weighted(&a, &wa), weighted(&b, &wb));
        assert!(near(ta.0, tb.0) && near(ta.1, tb.1));
    }

    #[test]
    fn the_chords_keep_inside_the_tolerance_and_the_number_is_bounded() {
        let c = (0.0, 0.0);
        let coarse = ellipse_flat(c, (50.0, 0.0), 30.0, 0.5);
        let fine = ellipse_flat(c, (50.0, 0.0), 30.0, 0.001);
        assert!(fine.len() > coarse.len() && fine.len() <= MAX_CHORDS);
        // every corner is on the curve and the middle of every chord is within the tolerance
        for w in 0..fine.len() {
            let (p, q) = (fine[w], fine[(w + 1) % fine.len()]);
            let m = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
            let row = ellipse_row(m, c, (50.0, 0.0), 30.0);
            assert!(row.abs() < 0.005, "{row}");
        }
        let huge = ellipse_flat(c, (1.0e6, 0.0), 1.0e6, 1e-9);
        assert_eq!(huge.len(), MAX_CHORDS);
        let span = [(0.0, 0.0), (10.0, 20.0), (20.0, -20.0), (30.0, 0.0)];
        assert!(spline_flat(&span, 0.001).len() > spline_flat(&span, 1.0).len());
    }

    #[test]
    fn the_signed_distance_to_a_span_changes_sign_across_it_and_is_zero_on_it() {
        let c = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (30.0, 0.0)];
        // a straight span along x, from 10 to 20
        let on = spline_signed_distance((15.0, 0.0), &c, 16, 8);
        assert!(on.abs() < 1e-9, "{on}");
        let above = spline_signed_distance((15.0, 2.0), &c, 16, 8);
        let below = spline_signed_distance((15.0, -2.0), &c, 16, 8);
        assert!(near(above, 2.0) && near(below, -2.0), "{above} {below}");
        let curved = [(0.0, 0.0), (10.0, 10.0), (20.0, -10.0), (30.0, 0.0)];
        for k in 0..=10 {
            let p = spline_at(&curved, k as f64 / 10.0);
            assert!(spline_signed_distance(p, &curved, 16, 8).abs() < 1e-6);
        }
    }
}
