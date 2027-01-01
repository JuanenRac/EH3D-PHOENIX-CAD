// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/curves.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The ellipse and the spline as outlines of straight segments, written as a DXF drawing that
//! `sketch-import` reads back into a sketch.
//!
//! The sketch solver holds points, lines, circles and arcs, and neither of these two curves is
//! one of them, so the way to use them in a sketch is as a polyline of short chords: every chord
//! is cut so that it sags from the true curve by no more than the `tolerance` (the same
//! `sketch.profile_chord` that the readers of DXF and SVG use). The outline made has no
//! constraints of its own: the points of the chords are free to move like those of any imported
//! drawing.
//!
//! * the ellipse is given by its centre, its two semi axes and the angle of the first one;
//! * the spline passes through its points (a Catmull-Rom spline with the points as its knots,
//!   made of cubic Bezier spans), open or closed. The tangent at a point is a sixth of the
//!   distance between its neighbours, so very uneven spacing makes a curve that overshoots; add
//!   a point where it does.

use std::fmt::Write as _;

/// A point of a drawing, in millimetres.
pub type Pt = (f64, f64);

/// The most chords of a curve.
pub const MAX_CHORDS: usize = 100_000;

/// The least and the most points that a spline is given.
pub const SPLINE_POINTS: std::ops::RangeInclusive<usize> = 2..=10_000;

fn finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite() && v.abs() < 1.0e7)
}

/// How far the middle of a chord is from the curve it stands for, the largest of them.
fn sag(points: &[Pt], at: &dyn Fn(f64) -> Pt, params: &[f64]) -> f64 {
    let mut worst = 0.0f64;
    for (w, t) in points.windows(2).zip(params.windows(2)) {
        let mid = at((t[0] + t[1]) / 2.0);
        let (p, q) = (w[0], w[1]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l2 = dx * dx + dy * dy;
        let s = if l2 > 0.0 {
            (((mid.0 - p.0) * dx + (mid.1 - p.1) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let foot = (p.0 + s * dx, p.1 + s * dy);
        worst = worst.max((mid.0 - foot.0).hypot(mid.1 - foot.1));
    }
    worst
}

/// The points of a curve `at(t)` for `t` from `t0` to `t1`, with at least `n0` chords, doubled
/// until none sags more than `tolerance`.
fn chords(
    at: &dyn Fn(f64) -> Pt,
    t0: f64,
    t1: f64,
    n0: usize,
    tolerance: f64,
) -> Result<(Vec<Pt>, Vec<f64>), String> {
    let mut n = n0.max(4);
    loop {
        let params: Vec<f64> = (0..=n)
            .map(|i| t0 + (t1 - t0) * i as f64 / n as f64)
            .collect();
        let points: Vec<Pt> = params.iter().map(|&t| at(t)).collect();
        if sag(&points, at, &params) <= tolerance {
            return Ok((points, params));
        }
        n *= 2;
        if n > MAX_CHORDS {
            return Err(format!(
                "the curve needs more than {MAX_CHORDS} chords for the tolerance asked"
            ));
        }
    }
}

/// The outline of an ellipse, closed (the last point is not the first again), counter-clockwise.
///
/// `turn_deg` turns the first semi axis from the x axis. Refused when a semi axis is not above
/// zero or the numbers are not valid.
pub fn ellipse(
    centre: Pt,
    semi_a: f64,
    semi_b: f64,
    turn_deg: f64,
    tolerance: f64,
) -> Result<Vec<Pt>, String> {
    if !finite(&[centre.0, centre.1, semi_a, semi_b, turn_deg, tolerance]) {
        return Err("the ellipse has a number that is not valid".to_owned());
    }
    if semi_a <= 0.0 || semi_b <= 0.0 {
        return Err("both semi axes of an ellipse must be above zero".to_owned());
    }
    if tolerance <= 0.0 {
        return Err("the tolerance must be above zero".to_owned());
    }
    let (s, c) = turn_deg.to_radians().sin_cos();
    let at = move |t: f64| -> Pt {
        let (x, y) = (semi_a * t.cos(), semi_b * t.sin());
        (centre.0 + x * c - y * s, centre.1 + x * s + y * c)
    };
    let (mut points, _) = chords(&at, 0.0, std::f64::consts::TAU, 16, tolerance)?;
    points.pop();
    Ok(points)
}

fn bezier(p: [Pt; 4], t: f64) -> Pt {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    (
        w[0] * p[0].0 + w[1] * p[1].0 + w[2] * p[2].0 + w[3] * p[3].0,
        w[0] * p[0].1 + w[1] * p[1].1 + w[2] * p[2].1 + w[3] * p[3].1,
    )
}

/// The outline of the spline through the points (when `closed`, the last point is not the first
/// again, and the spline goes back from the last to the first). The knots are among the points
/// of the result.
pub fn spline(through: &[Pt], closed: bool, tolerance: f64) -> Result<Vec<Pt>, String> {
    if !SPLINE_POINTS.contains(&through.len()) {
        return Err(format!(
            "a spline goes through {} to {} points",
            SPLINE_POINTS.start(),
            SPLINE_POINTS.end()
        ));
    }
    if !finite(&[tolerance]) || tolerance <= 0.0 {
        return Err("the tolerance must be above zero".to_owned());
    }
    if through.iter().any(|p| !finite(&[p.0, p.1])) {
        return Err("a point of the spline is not valid".to_owned());
    }
    if closed && through.len() < 3 {
        return Err("a closed spline goes through at least 3 points".to_owned());
    }
    let n = through.len();
    let at = |i: isize| -> Pt {
        if closed {
            through[i.rem_euclid(n as isize) as usize]
        } else if i < 0 {
            let (a, b) = (through[0], through[1]);
            (2.0 * a.0 - b.0, 2.0 * a.1 - b.1)
        } else if i as usize >= n {
            let (a, b) = (through[n - 1], through[n - 2]);
            (2.0 * a.0 - b.0, 2.0 * a.1 - b.1)
        } else {
            through[i as usize]
        }
    };
    let spans = if closed { n } else { n - 1 };
    let mut out: Vec<Pt> = Vec::new();
    for k in 0..spans {
        let i = k as isize;
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let b = [
            p1,
            (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0),
            (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0),
            p2,
        ];
        let curve = move |t: f64| bezier(b, t);
        let (mut points, _) = chords(&curve, 0.0, 1.0, 4, tolerance)?;
        points.pop();
        out.extend(points);
        if out.len() > MAX_CHORDS {
            return Err(format!(
                "the curve needs more than {MAX_CHORDS} chords for the tolerance asked"
            ));
        }
    }
    if !closed {
        out.push(through[n - 1]);
    }
    Ok(out)
}

/// A DXF drawing (in millimetres, `$INSUNITS` 4) with one polyline on the layer `0`.
pub fn polyline_dxf(points: &[Pt], closed: bool) -> String {
    let mut out = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    let _ = write!(out, "0\nPOLYLINE\n8\n0\n66\n1\n70\n{}\n", u8::from(closed));
    for p in points {
        let _ = write!(
            out,
            "0\nVERTEX\n8\n0\n10\n{}\n20\n{}\n",
            number(p.0),
            number(p.1)
        );
    }
    out.push_str("0\nSEQEND\n8\n0\n0\nENDSEC\n0\nEOF\n");
    out
}

/// A number the way the files of the program write them: at most six decimals, no exponent.
fn number(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[Pt]) -> f64 {
        let mut twice = 0.0;
        for (i, a) in p.iter().enumerate() {
            let b = p[(i + 1) % p.len()];
            twice += a.0 * b.1 - b.0 * a.1;
        }
        twice / 2.0
    }

    #[test]
    fn an_ellipse_has_the_area_of_pi_a_b_and_its_chords_stay_in_tolerance() {
        let p = ellipse((10.0, -5.0), 30.0, 12.0, 0.0, 0.01).unwrap();
        let want = std::f64::consts::PI * 30.0 * 12.0;
        assert!(area(&p) > 0.0, "counter-clockwise");
        assert!((area(&p) - want).abs() < 0.01 * want, "{} {want}", area(&p));
        // every point lies on the curve
        for q in &p {
            let (x, y) = (q.0 - 10.0, q.1 + 5.0);
            assert!(((x / 30.0).powi(2) + (y / 12.0).powi(2) - 1.0).abs() < 1.0e-9);
        }
        // a tighter tolerance gives more chords
        let finer = ellipse((10.0, -5.0), 30.0, 12.0, 0.0, 0.001).unwrap();
        assert!(finer.len() > p.len());
    }

    #[test]
    fn a_turned_ellipse_has_the_same_area_and_a_circle_is_a_special_case() {
        let a = ellipse((0.0, 0.0), 20.0, 8.0, 0.0, 0.01).unwrap();
        let b = ellipse((0.0, 0.0), 20.0, 8.0, 37.0, 0.01).unwrap();
        assert!((area(&a) - area(&b)).abs() < 0.5);
        let top = b.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        assert!(top > 8.0 && top < 20.0);
        let circle = ellipse((0.0, 0.0), 5.0, 5.0, 0.0, 0.001).unwrap();
        for p in &circle {
            assert!((p.0.hypot(p.1) - 5.0).abs() < 1.0e-9);
        }
    }

    #[test]
    fn an_ellipse_that_cannot_be_made_is_refused() {
        assert!(ellipse((0.0, 0.0), 0.0, 1.0, 0.0, 0.01).is_err());
        assert!(ellipse((0.0, 0.0), 1.0, -1.0, 0.0, 0.01).is_err());
        assert!(ellipse((0.0, 0.0), 1.0, 1.0, 0.0, 0.0).is_err());
        assert!(ellipse((f64::NAN, 0.0), 1.0, 1.0, 0.0, 0.01).is_err());
        assert!(ellipse((0.0, 0.0), 1000.0, 1.0, 0.0, 1.0e-9).is_err());
    }

    #[test]
    fn a_spline_goes_through_its_points_and_a_straight_row_stays_straight() {
        let through = [
            (0.0, 0.0),
            (10.0, 5.0),
            (20.0, 0.0),
            (30.0, -5.0),
            (40.0, 0.0),
        ];
        let p = spline(&through, false, 0.01).unwrap();
        for k in through {
            assert!(
                p.iter()
                    .any(|q| (q.0 - k.0).abs() < 1.0e-9 && (q.1 - k.1).abs() < 1.0e-9),
                "{k:?}"
            );
        }
        assert_eq!(p.first(), Some(&through[0]));
        assert_eq!(p.last(), Some(&through[4]));
        let line = spline(&[(0.0, 0.0), (5.0, 5.0), (10.0, 10.0)], false, 0.01).unwrap();
        for q in &line {
            assert!((q.0 - q.1).abs() < 1.0e-9);
        }
    }

    #[test]
    fn a_closed_spline_round_four_points_is_a_smooth_closed_outline() {
        let through = [(10.0, 0.0), (0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)];
        let p = spline(&through, true, 0.005).unwrap();
        assert!(area(&p) > 0.0);
        // near a circle of radius 10: the Catmull-Rom curve bulges a little, never by much
        for q in &p {
            let r = q.0.hypot(q.1);
            assert!(r > 8.5 && r < 11.0, "{r}");
        }
        assert!(spline(&through[..2], true, 0.01).is_err());
    }

    #[test]
    fn a_spline_that_cannot_be_made_is_refused() {
        assert!(spline(&[(0.0, 0.0)], false, 0.01).is_err());
        assert!(spline(&[(0.0, 0.0), (1.0, f64::NAN)], false, 0.01).is_err());
        assert!(spline(&[(0.0, 0.0), (1.0, 1.0)], false, -1.0).is_err());
    }

    #[test]
    fn the_drawing_is_read_back_by_the_importer() {
        use crate::dxf_import::{from_dxf, header_unit};
        use crate::enclosure::Face;
        use crate::sketch::SketchPlane;
        let p = ellipse((50.0, 40.0), 30.0, 12.0, 15.0, 0.05).unwrap();
        let text = polyline_dxf(&p, true);
        assert_eq!(header_unit(&text).unwrap(), Some("mm"));
        let got = from_dxf(
            &text,
            "ellipse",
            SketchPlane::on_face(Face::Front),
            1_000_000,
            1_000,
            100_000,
        )
        .unwrap();
        assert_eq!(got.lines, p.len());
        let open = polyline_dxf(&p, false);
        let got = from_dxf(
            &open,
            "open",
            SketchPlane::on_face(Face::Front),
            1_000_000,
            1_000,
            100_000,
        )
        .unwrap();
        assert_eq!(got.lines, p.len() - 1);
    }

    #[test]
    fn the_numbers_have_no_exponent_and_no_negative_zero() {
        assert_eq!(number(1.5), "1.5");
        assert_eq!(number(-0.0000001), "0");
        assert_eq!(number(12.0), "12");
        assert_eq!(number(1.0e-3), "0.001");
    }

    #[test]
    fn a_polyline_is_written_with_the_entities_of_the_version_the_file_declares() {
        let text = polyline_dxf(&[(0.0, 0.0), (1.0, 0.0), (1.0, 2.0)], true);
        assert!(text.contains("AC1009") && !text.contains("LWPOLYLINE"));
        assert!(text.contains("0\nPOLYLINE\n8\n0\n66\n1\n70\n1\n"), "{text}");
        assert_eq!(text.matches("0\nVERTEX\n").count(), 3);
        assert!(text.contains("0\nSEQEND\n"));
    }
}
