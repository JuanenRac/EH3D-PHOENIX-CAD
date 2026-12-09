// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_spline.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! B-spline curves and surfaces of a STEP file (ISO 10303-42): the evaluation and the cutting into
//! straight pieces and triangles.
//!
//! The curve `C(t)` and the surface `S(u, v)` are the rational B-splines of the mathematical
//! theory: the sum of the control points, each multiplied by its weight and by the basis functions
//! `N(i, p)` of the degree `p` over the vector of knots, divided by the same sum of the weights
//! alone. The basis functions come from the recurrence of Cox and de Boor; the span of a parameter
//! is found by a binary search over the knots. A curve or a surface with no weights has the weight
//! 1 everywhere.
//!
//! Everything about a curve or a surface of a file is checked before it is evaluated: the degree,
//! the number of control points and of knots against the limits of the settings, the knots (they
//! must increase, each with a multiplicity from 1 to the degree plus one that adds up to the number
//! of control points plus the degree plus one) and the weights (finite and above zero). A
//! refusal has the code `PHOENIX-CAD-072` and one that goes over a limit `PHOENIX-CAD-073`;
//! nothing here panics and every loop is bounded.
//!
//! A curve becomes straight pieces whose chord is nowhere farther from the curve than the
//! tolerance of the settings (`mesh.step_spline_tolerance_um`). A face on a surface is cut by the
//! outline that bounds it, taken to the plane of the parameters `(u, v)`: the region is cut into
//! triangles from its outline alone, and every edge inside it is then split (the two triangles
//! beside it are split with it, so no crack opens) while the surface bends away from a straight
//! piece by more than the tolerance. The outline is never changed, so that the face beside has the
//! same points on the same edge.

use std::collections::{BTreeMap, BTreeSet};

use crate::config::MeshSettings;
use crate::mesh::P3;
use crate::triangulate::{self, Pt};
use crate::CadError;

/// The highest degree that the settings can allow.
pub const DEGREE_CAP: u32 = 32;

/// The most rounds of splitting the edges of a face.
const ROUNDS: usize = 24;

/// How near two points are for a surface to close on itself or a place to be a pole, in
/// nanometres, whatever the settings allow a corner to be off its surface.
const CLOSE_NM: f64 = 1000.0;

/// The deepest splitting of the parameters of a curve.
const DEPTH: usize = 30;

/// The limits of the B-splines that are read, from the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplineLimits {
    /// The highest degree of a curve or a surface.
    pub max_degree: u32,
    /// The most control points of one curve or one surface.
    pub max_control: u32,
    /// The most knots (counted with their multiplicity) of a curve or of one direction of a surface.
    pub max_knots: u32,
    /// The most straight pieces of one curve, and the most sides of the grid that looks for the
    /// place of a point on a surface.
    pub max_pieces: u32,
    /// How far a chord may be from a curve or a surface, in micrometres.
    pub tolerance_um: u32,
    /// How far from its curve or surface a corner may be, in micrometres.
    pub on_um: u32,
}

impl SplineLimits {
    /// The limits that the settings give.
    pub fn from_settings(s: &MeshSettings) -> SplineLimits {
        SplineLimits {
            max_degree: s.step_spline_max_degree,
            max_control: s.step_spline_max_control,
            max_knots: s.step_spline_max_knots,
            max_pieces: s.step_spline_max_pieces,
            tolerance_um: s.step_spline_tolerance_um,
            on_um: s.step_spline_on_um,
        }
    }

    /// The tolerance of the chords in nanometres.
    pub(crate) fn tolerance_nm(&self) -> f64 {
        f64::from(self.tolerance_um) * 1000.0
    }

    /// How far from its curve or surface a corner may be, in nanometres.
    pub(crate) fn on_nm(&self) -> f64 {
        f64::from(self.on_um) * 1000.0
    }
}

/// The text of a refusal of a B-spline that is not valid, with its code.
pub(crate) fn refused(why: &str) -> String {
    let e = CadError::StepSpline(why.to_owned());
    format!("[{}] {e}", e.code())
}

/// The text of a refusal of a B-spline that goes over a limit, with its code.
pub(crate) fn over_limit(why: &str) -> String {
    let e = CadError::StepSplineLimit(why.to_owned());
    format!("[{}] {e}", e.code())
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn distance(a: P3, b: P3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// The knots of one direction written out with their repeats, checked against the degree and the
/// number of control points. `what` names the direction in the messages.
pub(crate) fn expand_knots(
    what: &str,
    degree: usize,
    count: usize,
    multiplicities: &[usize],
    knots: &[f64],
    limits: &SplineLimits,
) -> Result<Vec<f64>, String> {
    if degree == 0 {
        return Err(refused(&format!("the degree {what} is 0")));
    }
    if degree > limits.max_degree as usize {
        return Err(over_limit(&format!(
            "the degree {what} is {degree}, and the settings allow {}",
            limits.max_degree
        )));
    }
    if count < degree + 1 {
        return Err(refused(&format!(
            "{count} control points {what} are too few for the degree {degree}"
        )));
    }
    if multiplicities.len() != knots.len() || knots.len() < 2 {
        return Err(refused(&format!(
            "the {} multiplicities {what} do not match the {} knots (two at least are needed)",
            multiplicities.len(),
            knots.len()
        )));
    }
    if knots.len() > limits.max_knots as usize {
        return Err(over_limit(&format!(
            "{} distinct knots {what}, and the settings allow {}",
            knots.len(),
            limits.max_knots
        )));
    }
    if knots.windows(2).any(|w| w[1] <= w[0]) || knots.iter().any(|k| !k.is_finite()) {
        return Err(refused(&format!("the knots {what} do not increase")));
    }
    let mut total = 0usize;
    for &m in multiplicities {
        if m == 0 || m > degree + 1 {
            return Err(refused(&format!(
                "a multiplicity {what} is {m}, and it must be from 1 to {} (the degree plus one)",
                degree + 1
            )));
        }
        total += m;
    }
    if total != count + degree + 1 {
        return Err(refused(&format!(
            "the multiplicities {what} add up to {total}, and {count} control points of the degree {degree} need {}",
            count + degree + 1
        )));
    }
    if total > limits.max_knots as usize {
        return Err(over_limit(&format!(
            "{total} knots {what}, and the settings allow {}",
            limits.max_knots
        )));
    }
    let mut out = Vec::with_capacity(total);
    for (k, &m) in knots.iter().zip(multiplicities) {
        for _ in 0..m {
            out.push(*k);
        }
    }
    if out[count] <= out[degree] {
        return Err(refused(&format!("the range of parameters {what} is empty")));
    }
    Ok(out)
}

/// How the knots of a B-spline that is written without them are made (ISO 10303-42): a uniform
/// one has knots at the whole numbers `0, 1, 2, ...` each once, a quasi-uniform one the same but
/// with the first and the last knot `degree + 1` times, and a Bezier one is a single piece (`0`
/// and `1`, each `degree + 1` times) and so has exactly `degree + 1` control points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KnotKind {
    /// `UNIFORM_CURVE` or `UNIFORM_SURFACE`.
    Uniform,
    /// `QUASI_UNIFORM_CURVE` or `QUASI_UNIFORM_SURFACE`.
    QuasiUniform,
    /// `BEZIER_CURVE` or `BEZIER_SURFACE`.
    Bezier,
}

/// The knots of one direction of a B-spline that has none written, made by the form it is of. The
/// degree and the sizes are checked against the limits before anything is made, so that a degree
/// of a billion makes nothing; the knots are then checked as written ones are.
pub(crate) fn derived_knots(
    what: &str,
    kind: KnotKind,
    degree: usize,
    count: usize,
    limits: &SplineLimits,
) -> Result<Vec<f64>, String> {
    if degree == 0 {
        return Err(refused(&format!("the degree {what} is 0")));
    }
    if degree > limits.max_degree as usize {
        return Err(over_limit(&format!(
            "the degree {what} is {degree}, and the settings allow {}",
            limits.max_degree
        )));
    }
    if count < degree + 1 {
        return Err(refused(&format!(
            "{count} control points {what} are too few for the degree {degree}"
        )));
    }
    let total = count + degree + 1;
    if total > limits.max_knots as usize {
        return Err(over_limit(&format!(
            "{total} knots {what}, and the settings allow {}",
            limits.max_knots
        )));
    }
    let (multiplicities, knots): (Vec<usize>, Vec<f64>) = match kind {
        KnotKind::Uniform => (vec![1; total], (0..total).map(|k| k as f64).collect()),
        KnotKind::QuasiUniform => {
            let spans = count - degree;
            let mut m = vec![1; spans + 1];
            m[0] = degree + 1;
            m[spans] = degree + 1;
            (m, (0..=spans).map(|k| k as f64).collect())
        }
        KnotKind::Bezier => {
            if count != degree + 1 {
                return Err(refused(&format!(
                    "a Bezier B-spline {what} has {count} control points, and one of the degree {degree} has {}",
                    degree + 1
                )));
            }
            (vec![degree + 1, degree + 1], vec![0.0, 1.0])
        }
    };
    expand_knots(what, degree, count, &multiplicities, &knots, limits)
}

/// The index of the span `[knots[i], knots[i + 1])` that holds `t`, at least `degree` and at most
/// `count - 1`: the last span holds the end of the range.
fn span(knots: &[f64], degree: usize, count: usize, t: f64) -> usize {
    let found = knots[degree..=count].partition_point(|k| *k <= t);
    (degree + found).saturating_sub(1).clamp(degree, count - 1)
}

/// The `degree + 1` basis functions that are not zero in the span `i` (the recurrence of Cox and
/// de Boor), in the first places of the array.
fn basis(knots: &[f64], degree: usize, i: usize, t: f64) -> [f64; DEGREE_CAP as usize + 1] {
    let mut n = [0.0; DEGREE_CAP as usize + 1];
    let mut left = [0.0; DEGREE_CAP as usize + 1];
    let mut right = [0.0; DEGREE_CAP as usize + 1];
    n[0] = 1.0;
    for j in 1..=degree {
        left[j] = t - knots[i + 1 - j];
        right[j] = knots[i + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let denominator = right[r + 1] + left[j - r];
            let ratio = if denominator == 0.0 {
                0.0
            } else {
                n[r] / denominator
            };
            n[r] = saved + right[r + 1] * ratio;
            saved = left[j - r] * ratio;
        }
        n[j] = saved;
    }
    n
}

/// A rational B-spline curve: its control points as `(w x, w y, w z, w)`.
#[derive(Debug, Clone)]
pub(crate) struct Curve {
    degree: usize,
    knots: Vec<f64>,
    points: Vec<[f64; 4]>,
}

/// Control points with their weights as the four numbers that the sums are made of.
pub(crate) fn homogeneous(points: &[P3], weights: Option<&[f64]>) -> Result<Vec<[f64; 4]>, String> {
    if let Some(w) = weights {
        if w.len() != points.len() {
            return Err(refused(&format!(
                "{} weights for {} control points",
                w.len(),
                points.len()
            )));
        }
    }
    let mut out = Vec::with_capacity(points.len());
    for (k, p) in points.iter().enumerate() {
        let w = weights.map_or(1.0, |w| w[k]);
        if !(w.is_finite() && w > 0.0) {
            return Err(refused(&format!(
                "the weight of the control point {} is not above zero",
                k + 1
            )));
        }
        out.push([p[0] * w, p[1] * w, p[2] * w, w]);
    }
    Ok(out)
}

impl Curve {
    /// A curve from checked parts: `knots` as `expand_knots` gives them.
    pub(crate) fn new(degree: usize, knots: Vec<f64>, points: Vec<[f64; 4]>) -> Curve {
        Curve {
            degree,
            knots,
            points,
        }
    }

    /// The first and the last parameter.
    pub(crate) fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.points.len()])
    }

    /// The point of the curve at a parameter (taken into the range), in nanometres.
    pub(crate) fn at(&self, t: f64) -> P3 {
        let (lo, hi) = self.domain();
        let t = t.clamp(lo, hi);
        let count = self.points.len();
        let i = span(&self.knots, self.degree, count, t);
        let n = basis(&self.knots, self.degree, i, t);
        let mut h = [0.0; 4];
        for (k, nk) in n.iter().enumerate().take(self.degree + 1) {
            let c = &self.points[i - self.degree + k];
            for (hm, cm) in h.iter_mut().zip(c.iter()) {
                *hm += nk * cm;
            }
        }
        [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
    }

    /// How far a point is from the segment between two others.
    fn off_chord(p: P3, a: P3, b: P3) -> f64 {
        let ab = sub(b, a);
        let length2 = dot(ab, ab);
        if length2 <= 0.0 {
            return distance(p, a);
        }
        let k = (dot(sub(p, a), ab) / length2).clamp(0.0, 1.0);
        let foot = [a[0] + k * ab[0], a[1] + k * ab[1], a[2] + k * ab[2]];
        distance(p, foot)
    }

    fn split(
        &self,
        a: f64,
        b: f64,
        depth: usize,
        tolerance: f64,
        max_pieces: usize,
        out: &mut Vec<f64>,
    ) -> Result<(), String> {
        let (pa, pb) = (self.at(a), self.at(b));
        let off = [0.25, 0.5, 0.75]
            .iter()
            .map(|f| Self::off_chord(self.at(a + (b - a) * f), pa, pb))
            .fold(0.0, f64::max);
        if off > tolerance && depth < DEPTH && b - a > f64::EPSILON * b.abs().max(1.0) * 4.0 {
            let m = a + (b - a) / 2.0;
            self.split(a, m, depth + 1, tolerance, max_pieces, out)?;
            self.split(m, b, depth + 1, tolerance, max_pieces, out)
        } else {
            if out.len() >= max_pieces {
                return Err(over_limit(&format!(
                    "a curve needs more than the {max_pieces} straight pieces that the settings allow"
                )));
            }
            out.push(b);
            Ok(())
        }
    }

    /// The parameters of the corners of the straight pieces from `from` to `to` (either may be the
    /// larger), the two ends included; no chord is farther from the curve than `tolerance_nm`.
    pub(crate) fn pieces(
        &self,
        from: f64,
        to: f64,
        tolerance_nm: f64,
        max_pieces: usize,
    ) -> Result<Vec<f64>, String> {
        let (lo, hi) = (from.min(to), from.max(to));
        let mut marks = vec![lo];
        for &k in &self.knots {
            if k > lo && k < hi && marks.last().is_some_and(|last| k > *last) {
                marks.push(k);
            }
        }
        marks.push(hi);
        let mut out = vec![lo];
        for w in marks.windows(2) {
            for j in 0..self.degree {
                let a = w[0] + (w[1] - w[0]) * j as f64 / self.degree as f64;
                let b = if j + 1 == self.degree {
                    w[1]
                } else {
                    w[0] + (w[1] - w[0]) * (j + 1) as f64 / self.degree as f64
                };
                self.split(a, b, 0, tolerance_nm, max_pieces, &mut out)?;
            }
        }
        if from > to {
            out.reverse();
        }
        Ok(out)
    }

    /// The parameter of the point of the curve nearest to `p` and how far it is, found over
    /// `steps` samples of the range and narrowed down from the best of them.
    pub(crate) fn nearest(&self, p: P3, steps: usize) -> (f64, f64) {
        let (lo, hi) = self.domain();
        let n = (self.points.len() * self.degree * 2).clamp(16, steps.max(16));
        let at = |i: usize| lo + (hi - lo) * i as f64 / n as f64;
        let mut best = (0usize, f64::INFINITY);
        for i in 0..=n {
            let d = distance(self.at(at(i)), p);
            if d < best.1 {
                best = (i, d);
            }
        }
        let (mut a, mut b) = (at(best.0.saturating_sub(1)), at((best.0 + 1).min(n)));
        for _ in 0..60 {
            let third = (b - a) / 3.0;
            let (m1, m2) = (a + third, b - third);
            if distance(self.at(m1), p) < distance(self.at(m2), p) {
                b = m2;
            } else {
                a = m1;
            }
        }
        let t = (a + b) / 2.0;
        let d = distance(self.at(t), p);
        if d <= best.1 {
            (t, d)
        } else {
            (at(best.0), best.1)
        }
    }
}

/// The knots of one whole turn of a circle as a rational quadratic B-spline (four arcs of a
/// quarter turn, each between two corners of a square), as the parameters go from 0 to 1.
const TURN_KNOTS: [f64; 12] = [
    0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
];

/// The nine control points of a whole turn of a circle, as the offsets along the two axes of its
/// plane (in units of the radius) and the weight of each: the corners of the square that holds the
/// circle have the weight of a half of the square root of two, the middles of its sides one.
const TURN_NET: [(f64, f64, f64); 9] = [
    (1.0, 0.0, 1.0),
    (1.0, 1.0, std::f64::consts::FRAC_1_SQRT_2),
    (0.0, 1.0, 1.0),
    (-1.0, 1.0, std::f64::consts::FRAC_1_SQRT_2),
    (-1.0, 0.0, 1.0),
    (-1.0, -1.0, std::f64::consts::FRAC_1_SQRT_2),
    (0.0, -1.0, 1.0),
    (1.0, -1.0, std::f64::consts::FRAC_1_SQRT_2),
    (1.0, 0.0, 1.0),
];

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Curve {
    /// How many control points the curve has.
    pub(crate) fn control_count(&self) -> usize {
        self.points.len()
    }

    /// A whole circle of the radius `radius` about `centre`, in the plane of the directions `x`
    /// and `y` (unit, at right angles): an exact rational curve that starts at the point of `x`
    /// and goes round towards `y`, its parameter going from 0 to 1.
    pub(crate) fn circle(centre: P3, x: P3, y: P3, radius: f64) -> Curve {
        Curve::ellipse(centre, x, y, (radius, radius))
    }

    /// A whole ellipse with the semi axis `semi.0` along `x` and `semi.1` along `y`, written like
    /// [`Curve::circle`] (an ellipse is a circle stretched, and so is its exact rational curve).
    pub(crate) fn ellipse(centre: P3, x: P3, y: P3, semi: (f64, f64)) -> Curve {
        let points = TURN_NET
            .iter()
            .map(|&(cx, cy, w)| {
                let p: P3 = [0, 1, 2].map(|k| centre[k] + semi.0 * cx * x[k] + semi.1 * cy * y[k]);
                [p[0] * w, p[1] * w, p[2] * w, w]
            })
            .collect();
        Curve::new(2, TURN_KNOTS.to_vec(), points)
    }

    /// The surface of linear extrusion of the curve along `by` (in nanometres): `u` runs along the
    /// curve and `v` from 0 to 1 along `by`, so that every point of the surface is a point of the
    /// curve moved by `v * by`. It is exact, and rational when the curve is.
    pub(crate) fn extruded(&self, by: P3) -> Surface {
        let mut points = Vec::with_capacity(self.points.len() * 2);
        for h in &self.points {
            points.push(*h);
            points.push([
                h[0] + h[3] * by[0],
                h[1] + h[3] * by[1],
                h[2] + h[3] * by[2],
                h[3],
            ]);
        }
        Surface::new(
            (self.degree, 1),
            (self.knots.clone(), vec![0.0, 0.0, 1.0, 1.0]),
            (self.points.len(), 2),
            points,
        )
    }

    /// The surface of revolution of the curve about the line through `origin` along `axis`: `u`
    /// is the angle, from 0 to 1 for one whole turn counter-clockwise about the axis (the curve is
    /// where `u` is 0), and `v` runs along the curve. It is exact: the circle that each control
    /// point draws is the rational curve of a whole turn. `None` when the axis has no direction.
    pub(crate) fn revolved(&self, origin: P3, axis: P3) -> Option<Surface> {
        let length = dot(axis, axis).sqrt();
        if !(length.is_finite() && length > 0.0) {
            return None;
        }
        let a = axis.map(|v| v / length);
        let mut points = Vec::with_capacity(TURN_NET.len() * self.points.len());
        for &(cx, cy, f) in &TURN_NET {
            for h in &self.points {
                let w = h[3];
                let q: P3 = [h[0] / w, h[1] / w, h[2] / w];
                let along = dot(sub(q, origin), a);
                let foot: P3 = [0, 1, 2].map(|k| origin[k] + along * a[k]);
                let r = sub(q, foot);
                let s = cross(a, r);
                let p: P3 = [0, 1, 2].map(|k| foot[k] + cx * r[k] + cy * s[k]);
                let wf = w * f;
                points.push([p[0] * wf, p[1] * wf, p[2] * wf, wf]);
            }
        }
        Some(Surface::new(
            (2, self.degree),
            (TURN_KNOTS.to_vec(), self.knots.clone()),
            (TURN_NET.len(), self.points.len()),
            points,
        ))
    }
}

/// A rational B-spline surface: a net of control points, `points[i * nv + j]` for the row `i`
/// along `u` and the column `j` along `v`.
#[derive(Debug, Clone)]
pub(crate) struct Surface {
    du: usize,
    dv: usize,
    ku: Vec<f64>,
    kv: Vec<f64>,
    nu: usize,
    nv: usize,
    points: Vec<[f64; 4]>,
    /// Whether the surface closes on itself along `u` and along `v` (its two ends are one line).
    closed: (bool, bool),
}

/// The place of a point in the parameters of a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Found {
    /// The parameters `(u, v)`.
    pub uv: [f64; 2],
    /// How far the surface is from the point, in nanometres.
    pub off_nm: f64,
}

impl Surface {
    /// A surface from checked parts.
    pub(crate) fn new(
        degrees: (usize, usize),
        knots: (Vec<f64>, Vec<f64>),
        net: (usize, usize),
        points: Vec<[f64; 4]>,
    ) -> Surface {
        Surface {
            du: degrees.0,
            dv: degrees.1,
            ku: knots.0,
            kv: knots.1,
            nu: net.0,
            nv: net.1,
            points,
            closed: (false, false),
        }
    }

    /// The same surface told whether it closes on itself: along `u` when the points at both ends
    /// of the range of `u` are the same along the whole of `v` (to within `on_nm`), and likewise
    /// along `v`. A parameter outside the range of a closed direction then goes round it.
    pub(crate) fn with_closure(mut self, on_nm: f64) -> Surface {
        let on_nm = on_nm.min(CLOSE_NM);
        let (ru, rv) = self.domain();
        let (mut closed_u, mut closed_v) = (true, true);
        for k in 0..=8u8 {
            let f = f64::from(k) / 8.0;
            let v = rv[0] + (rv[1] - rv[0]) * f;
            let u = ru[0] + (ru[1] - ru[0]) * f;
            if distance(self.at(ru[0], v), self.at(ru[1], v)) > on_nm {
                closed_u = false;
            }
            if distance(self.at(u, rv[0]), self.at(u, rv[1])) > on_nm {
                closed_v = false;
            }
        }
        self.closed = (closed_u, closed_v);
        self
    }

    /// The length of the range of `u` and of `v` when the surface closes on itself along it.
    pub(crate) fn periods(&self) -> (Option<f64>, Option<f64>) {
        let (ru, rv) = self.domain();
        (
            self.closed.0.then_some(ru[1] - ru[0]),
            self.closed.1.then_some(rv[1] - rv[0]),
        )
    }

    /// Whether the parameters are at a pole of a closed surface: a place where the whole of one
    /// parameter is the same point, so that the other parameter says nothing.
    pub(crate) fn is_pole(&self, uv: [f64; 2], on_nm: f64) -> bool {
        let on_nm = on_nm.min(CLOSE_NM);
        let (ru, rv) = self.domain();
        let mut pole = false;
        if self.closed.0 {
            let a = self.at(ru[0], uv[1]);
            pole |= (1..4u8).all(|k| {
                let u = ru[0] + (ru[1] - ru[0]) * f64::from(k) / 4.0;
                distance(a, self.at(u, uv[1])) <= on_nm
            });
        }
        if self.closed.1 {
            let a = self.at(uv[0], rv[0]);
            pole |= (1..4u8).all(|k| {
                let v = rv[0] + (rv[1] - rv[0]) * f64::from(k) / 4.0;
                distance(a, self.at(uv[0], v)) <= on_nm
            });
        }
        pole
    }

    /// The range of `u` and the range of `v`.
    pub(crate) fn domain(&self) -> ([f64; 2], [f64; 2]) {
        (
            [self.ku[self.du], self.ku[self.nu]],
            [self.kv[self.dv], self.kv[self.nv]],
        )
    }

    /// The point of the surface at `(u, v)`, in nanometres: a parameter outside its range is taken
    /// to the end of the range, or round to the other side when the surface closes along it.
    pub(crate) fn at(&self, u: f64, v: f64) -> P3 {
        let (ru, rv) = self.domain();
        let fold = |x: f64, r: [f64; 2], closed: bool| {
            if closed && !(r[0]..=r[1]).contains(&x) {
                r[0] + (x - r[0]).rem_euclid(r[1] - r[0])
            } else {
                x.clamp(r[0], r[1])
            }
        };
        let (u, v) = (fold(u, ru, self.closed.0), fold(v, rv, self.closed.1));
        let iu = span(&self.ku, self.du, self.nu, u);
        let iv = span(&self.kv, self.dv, self.nv, v);
        let bu = basis(&self.ku, self.du, iu, u);
        let bv = basis(&self.kv, self.dv, iv, v);
        let mut h = [0.0; 4];
        for (a, nu) in bu.iter().enumerate().take(self.du + 1) {
            for (b, nv) in bv.iter().enumerate().take(self.dv + 1) {
                let c = &self.points[(iu - self.du + a) * self.nv + (iv - self.dv + b)];
                let weight = nu * nv;
                for (hm, cm) in h.iter_mut().zip(c.iter()) {
                    *hm += weight * cm;
                }
            }
        }
        [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
    }

    /// The two derivatives of the surface at `(u, v)`, by differences about the point.
    fn slopes(&self, uv: [f64; 2]) -> (P3, P3) {
        let (ru, rv) = self.domain();
        let (hu, hv) = ((ru[1] - ru[0]) * 1.0e-6, (rv[1] - rv[0]) * 1.0e-6);
        let along = |lo: [f64; 2], hi: [f64; 2], step: f64| {
            let (a, b) = (self.at(lo[0], lo[1]), self.at(hi[0], hi[1]));
            let spread = step.max(f64::MIN_POSITIVE);
            [
                (b[0] - a[0]) / spread,
                (b[1] - a[1]) / spread,
                (b[2] - a[2]) / spread,
            ]
        };
        let clamp_u = |u: f64| u.clamp(ru[0], ru[1]);
        let clamp_v = |v: f64| v.clamp(rv[0], rv[1]);
        let (u0, u1) = (clamp_u(uv[0] - hu), clamp_u(uv[0] + hu));
        let (v0, v1) = (clamp_v(uv[1] - hv), clamp_v(uv[1] + hv));
        (
            along([u0, uv[1]], [u1, uv[1]], u1 - u0),
            along([uv[0], v0], [uv[0], v1], v1 - v0),
        )
    }

    /// A grid of points of the surface, `sides` pieces of each parameter.
    pub(crate) fn grid(&self, sides: usize) -> Vec<([f64; 2], P3)> {
        let (ru, rv) = self.domain();
        let sides = sides.clamp(2, 128);
        let mut out = Vec::with_capacity((sides + 1) * (sides + 1));
        for i in 0..=sides {
            for j in 0..=sides {
                let u = ru[0] + (ru[1] - ru[0]) * i as f64 / sides as f64;
                let v = rv[0] + (rv[1] - rv[0]) * j as f64 / sides as f64;
                out.push(([u, v], self.at(u, v)));
            }
        }
        out
    }

    /// The `(u, v)` that bring the surface nearest to `p`, from the nearest point of the grid and,
    /// when given, from `hint` (the place of the corner before), by steps of Gauss and Newton
    /// that never go out of the ranges.
    pub(crate) fn find(&self, grid: &[([f64; 2], P3)], p: P3, hint: Option<[f64; 2]>) -> Found {
        let mut starts: Vec<[f64; 2]> = Vec::with_capacity(2);
        if let Some(h) = hint {
            starts.push(h);
        }
        let nearest = grid.iter().map(|(uv, q)| (*uv, distance(*q, p))).fold(
            None::<([f64; 2], f64)>,
            |best, c| match best {
                Some(b) if b.1 <= c.1 => Some(b),
                _ => Some(c),
            },
        );
        if let Some((uv, _)) = nearest {
            starts.push(uv);
        }
        let mut best: Option<Found> = None;
        for start in starts {
            let found = self.refine(p, start);
            if best.is_none_or(|b| found.off_nm < b.off_nm) {
                best = Some(found);
            }
        }
        let (ru, rv) = self.domain();
        let mut found = best.unwrap_or(Found {
            uv: [ru[0], rv[0]],
            off_nm: f64::INFINITY,
        });
        // a parameter within a hair of the end of its range is that end, so that the corners of a
        // side of the range lie on one straight line in the plane of the parameters
        let snap = |value: f64, range: [f64; 2]| {
            let hair = (range[1] - range[0]) * 1.0e-9;
            if (value - range[0]).abs() <= hair {
                range[0]
            } else if (range[1] - value).abs() <= hair {
                range[1]
            } else {
                value
            }
        };
        found.uv = [snap(found.uv[0], ru), snap(found.uv[1], rv)];
        found
    }

    fn refine(&self, p: P3, start: [f64; 2]) -> Found {
        let (ru, rv) = self.domain();
        let mut uv = start;
        let mut current = distance(self.at(uv[0], uv[1]), p);
        for _ in 0..40 {
            let s = self.at(uv[0], uv[1]);
            let r = sub(s, p);
            let (su, sv) = self.slopes(uv);
            let (a, b, c) = (dot(su, su), dot(su, sv), dot(sv, sv));
            let (gu, gv) = (dot(su, r), dot(sv, r));
            let det = a * c - b * b;
            if det.abs() <= 1.0e-24 * (a * c).abs().max(f64::MIN_POSITIVE) || !det.is_finite() {
                break;
            }
            let (du, dv) = (-(c * gu - b * gv) / det, -(a * gv - b * gu) / det);
            let mut step = 1.0;
            let mut improved = false;
            for _ in 0..8 {
                let candidate = [
                    (uv[0] + step * du).clamp(ru[0], ru[1]),
                    (uv[1] + step * dv).clamp(rv[0], rv[1]),
                ];
                let d = distance(self.at(candidate[0], candidate[1]), p);
                if d < current {
                    uv = candidate;
                    current = d;
                    improved = true;
                    break;
                }
                step /= 2.0;
            }
            if !improved
                || ((step * du).abs() < (ru[1] - ru[0]) * 1.0e-12
                    && (step * dv).abs() < (rv[1] - rv[0]) * 1.0e-12)
            {
                break;
            }
        }
        Found {
            uv,
            off_nm: current,
        }
    }

    /// The length of the surface along `u` and along `v`, in nanometres (the mean of three lines
    /// of each), at least one each.
    pub(crate) fn lengths(&self) -> (f64, f64) {
        let (ru, rv) = self.domain();
        let steps = 16;
        let mut along_u = 0.0;
        let mut along_v = 0.0;
        for fixed in [0.0, 0.5, 1.0] {
            let v = rv[0] + (rv[1] - rv[0]) * fixed;
            let u = ru[0] + (ru[1] - ru[0]) * fixed;
            let mut previous_u = self.at(ru[0], v);
            let mut previous_v = self.at(u, rv[0]);
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                let a = self.at(ru[0] + (ru[1] - ru[0]) * t, v);
                along_u += distance(a, previous_u) / 3.0;
                previous_u = a;
                let b = self.at(u, rv[0] + (rv[1] - rv[0]) * t);
                along_v += distance(b, previous_v) / 3.0;
                previous_v = b;
            }
        }
        (along_u.max(1.0), along_v.max(1.0))
    }
}

/// A corner of the outline of a face: its place in the parameters and the vertex of the mesh.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Corner {
    /// The parameters `(u, v)`.
    pub uv: [f64; 2],
    /// The vertex of the mesh.
    pub id: u32,
}

/// A point of the cut face.
#[derive(Debug, Clone, Copy)]
struct Node {
    uv: [f64; 2],
    /// The point of the surface at `uv`, to measure how much the surface bends.
    on_surface: P3,
    id: u32,
}

fn key(a: usize, b: usize) -> (usize, usize) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// The triangles of a face on a surface: its outer outline and the outlines of its holes, as
/// corners with their parameters. The triangles come back as numbers of vertices of the mesh, going
/// counter-clockwise in the plane of the parameters, which is the side that the normal of the
/// surface (`dS/du x dS/dv`) turns to. `new_vertex` makes the vertex of a point that the cutting
/// adds inside the face.
pub(crate) fn cut_face(
    surface: &Surface,
    outer: &[Corner],
    holes: &[Vec<Corner>],
    tolerance_nm: f64,
    max_triangles: usize,
    new_vertex: &mut dyn FnMut(P3) -> u32,
) -> Result<Vec<[u32; 3]>, String> {
    let (ru, rv) = surface.domain();
    let (lu, lv) = surface.lengths();
    let (scale_u, scale_v) = (lu / (ru[1] - ru[0]) / 1.0e6, lv / (rv[1] - rv[0]) / 1.0e6);
    let mut nodes: Vec<Node> = Vec::new();
    let mut ring = |corners: &[Corner]| -> Vec<Pt> {
        corners
            .iter()
            .map(|c| {
                let index = nodes.len() as u32;
                nodes.push(Node {
                    uv: c.uv,
                    on_surface: surface.at(c.uv[0], c.uv[1]),
                    id: c.id,
                });
                (
                    index,
                    (c.uv[0] - ru[0]) * scale_u,
                    (c.uv[1] - rv[0]) * scale_v,
                )
            })
            .collect()
    };
    let outer_ring = ring(outer);
    let hole_rings: Vec<Vec<Pt>> = holes.iter().map(|h| ring(h.as_slice())).collect();
    let cut = triangulate::triangulate(&outer_ring, &hole_rings).ok_or_else(|| {
        refused(
            "the outlines of the face cross or touch in the plane of the parameters of the surface (or they go round a closed surface with no seam edge, which is not read)",
        )
    })?;
    let mut triangles: Vec<[usize; 3]> = cut
        .iter()
        .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
        .collect();
    if triangles.len() > max_triangles {
        return Err(over_limit(
            "the face needs more triangles than the settings allow",
        ));
    }
    for _ in 0..ROUNDS {
        let mut count: BTreeMap<(usize, usize), u32> = BTreeMap::new();
        for t in &triangles {
            for e in 0..3 {
                *count.entry(key(t[e], t[(e + 1) % 3])).or_insert(0) += 1;
            }
        }
        let mut marked: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (&(a, b), &n) in &count {
            if n < 2 {
                continue;
            }
            let (na, nb) = (nodes[a], nodes[b]);
            let m = surface.at((na.uv[0] + nb.uv[0]) / 2.0, (na.uv[1] + nb.uv[1]) / 2.0);
            let flat = [
                (na.on_surface[0] + nb.on_surface[0]) / 2.0,
                (na.on_surface[1] + nb.on_surface[1]) / 2.0,
                (na.on_surface[2] + nb.on_surface[2]) / 2.0,
            ];
            if distance(m, flat) > tolerance_nm {
                marked.insert((a, b));
            }
        }
        for t in &triangles {
            let [a, b, c] = [nodes[t[0]], nodes[t[1]], nodes[t[2]]];
            let centre = surface.at(
                (a.uv[0] + b.uv[0] + c.uv[0]) / 3.0,
                (a.uv[1] + b.uv[1] + c.uv[1]) / 3.0,
            );
            let flat = [
                (a.on_surface[0] + b.on_surface[0] + c.on_surface[0]) / 3.0,
                (a.on_surface[1] + b.on_surface[1] + c.on_surface[1]) / 3.0,
                (a.on_surface[2] + b.on_surface[2] + c.on_surface[2]) / 3.0,
            ];
            if distance(centre, flat) <= tolerance_nm {
                continue;
            }
            let mut longest: Option<((usize, usize), f64)> = None;
            let mut already = false;
            for e in 0..3 {
                let k = key(t[e], t[(e + 1) % 3]);
                if count.get(&k).copied().unwrap_or(0) < 2 {
                    continue;
                }
                if marked.contains(&k) {
                    already = true;
                }
                let length = distance(nodes[k.0].on_surface, nodes[k.1].on_surface);
                if longest.is_none_or(|(_, l)| length > l) {
                    longest = Some((k, length));
                }
            }
            if !already {
                if let Some((k, _)) = longest {
                    marked.insert(k);
                }
            }
        }
        if marked.is_empty() {
            break;
        }
        if triangles.len() + 2 * marked.len() > max_triangles {
            return Err(over_limit(
                "the face needs more triangles than the settings allow",
            ));
        }
        let mut middle: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for &(a, b) in &marked {
            let (na, nb) = (nodes[a], nodes[b]);
            let uv = [(na.uv[0] + nb.uv[0]) / 2.0, (na.uv[1] + nb.uv[1]) / 2.0];
            let on_surface = surface.at(uv[0], uv[1]);
            nodes.push(Node {
                uv,
                on_surface,
                id: new_vertex(on_surface),
            });
            middle.insert((a, b), nodes.len() - 1);
        }
        let mut next: Vec<[usize; 3]> = Vec::with_capacity(triangles.len() * 2);
        for t in &triangles {
            let [a, b, c] = *t;
            let ab = middle.get(&key(a, b)).copied();
            let bc = middle.get(&key(b, c)).copied();
            let ca = middle.get(&key(c, a)).copied();
            match (ab, bc, ca) {
                (None, None, None) => next.push([a, b, c]),
                (Some(m), None, None) => {
                    next.push([a, m, c]);
                    next.push([m, b, c]);
                }
                (None, Some(m), None) => {
                    next.push([a, b, m]);
                    next.push([a, m, c]);
                }
                (None, None, Some(m)) => {
                    next.push([a, b, m]);
                    next.push([m, b, c]);
                }
                (Some(x), Some(y), None) => {
                    next.push([x, b, y]);
                    next.push([a, x, y]);
                    next.push([a, y, c]);
                }
                (None, Some(y), Some(z)) => {
                    next.push([y, c, z]);
                    next.push([a, b, y]);
                    next.push([a, y, z]);
                }
                (Some(x), None, Some(z)) => {
                    next.push([a, x, z]);
                    next.push([x, b, c]);
                    next.push([x, c, z]);
                }
                (Some(x), Some(y), Some(z)) => {
                    next.push([a, x, z]);
                    next.push([x, b, y]);
                    next.push([z, y, c]);
                    next.push([x, y, z]);
                }
            }
        }
        triangles = next;
        if triangles.len() > max_triangles {
            return Err(over_limit(
                "the face needs more triangles than the settings allow",
            ));
        }
    }
    // a triangle with two of its corners at one vertex is a piece of nothing: drop it
    Ok(triangles
        .iter()
        .map(|t| [nodes[t[0]].id, nodes[t[1]].id, nodes[t[2]].id])
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> SplineLimits {
        SplineLimits::from_settings(&crate::config::Settings::defaults().mesh)
    }

    /// A quadratic rational arc of a quarter circle of radius `r` about the z axis, in the plane
    /// z = 0, from (r, 0) to (0, r).
    fn quarter(r: f64) -> Curve {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let points = homogeneous(
            &[[r, 0.0, 0.0], [r, r, 0.0], [0.0, r, 0.0]],
            Some(&[1.0, w, 1.0]),
        )
        .unwrap();
        let knots = expand_knots("t", 2, 3, &[3, 3], &[0.0, 1.0], &limits()).unwrap();
        Curve::new(2, knots, points)
    }

    #[test]
    fn the_basis_functions_add_up_to_one_and_are_not_negative() {
        let knots =
            expand_knots("u", 3, 6, &[4, 1, 1, 4], &[0.0, 1.0, 2.0, 3.0], &limits()).unwrap();
        assert_eq!(knots.len(), 10);
        for k in 0..=60 {
            let t = 3.0 * f64::from(k) / 60.0;
            let i = span(&knots, 3, 6, t);
            assert!((3..=5).contains(&i));
            let n = basis(&knots, 3, i, t);
            let sum: f64 = n.iter().take(4).sum();
            assert!((sum - 1.0).abs() < 1.0e-12, "{t}: {sum}");
            assert!(n.iter().take(4).all(|v| *v >= -1.0e-15), "{t}");
        }
    }

    #[test]
    fn a_curve_of_degree_one_is_its_polygon() {
        let points = homogeneous(
            &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
            None,
        )
        .unwrap();
        let knots = expand_knots("t", 1, 3, &[2, 1, 2], &[0.0, 1.0, 2.0], &limits()).unwrap();
        let c = Curve::new(1, knots, points);
        assert_eq!(c.domain(), (0.0, 2.0));
        assert_eq!(c.at(0.0), [0.0, 0.0, 0.0]);
        assert_eq!(c.at(0.5), [5.0, 0.0, 0.0]);
        assert_eq!(c.at(1.5), [10.0, 5.0, 0.0]);
        assert_eq!(c.at(2.0), [10.0, 10.0, 0.0]);
        // out of the range is the end
        assert_eq!(c.at(-3.0), [0.0, 0.0, 0.0]);
        assert_eq!(c.at(9.0), [10.0, 10.0, 0.0]);
        let corners = c.pieces(0.0, 2.0, 1.0, 100).unwrap();
        assert_eq!(corners, vec![0.0, 1.0, 2.0]);
        let back = c.pieces(2.0, 0.0, 1.0, 100).unwrap();
        assert_eq!(back, vec![2.0, 1.0, 0.0]);
    }

    #[test]
    fn a_rational_quarter_circle_lies_on_its_circle() {
        let c = quarter(10.0e6);
        for k in 0..=100 {
            let p = c.at(f64::from(k) / 100.0);
            let radius = (p[0] * p[0] + p[1] * p[1]).sqrt();
            assert!((radius - 10.0e6).abs() < 1.0e-3, "{k}: {radius}");
            assert!(p[2].abs() < 1.0e-9);
        }
        assert_eq!(c.at(0.0), [10.0e6, 0.0, 0.0]);
        let end = c.at(1.0);
        assert!(end[0].abs() < 1.0e-6 && (end[1] - 10.0e6).abs() < 1.0e-6);
        let mid = c.at(0.5);
        assert!((mid[0] - mid[1]).abs() < 1.0e-6);
    }

    #[test]
    fn the_pieces_of_a_curve_keep_to_the_tolerance_and_to_the_limit() {
        let c = quarter(10.0e6);
        let tolerance = 10_000.0;
        let t = c.pieces(0.0, 1.0, tolerance, 4000).unwrap();
        assert!(t.len() > 8);
        assert_eq!((t[0], t[t.len() - 1]), (0.0, 1.0));
        assert!(t.windows(2).all(|w| w[1] > w[0]));
        for w in t.windows(2) {
            let (a, b) = (c.at(w[0]), c.at(w[1]));
            for f in [0.1, 0.3, 0.5, 0.7, 0.9] {
                let p = c.at(w[0] + (w[1] - w[0]) * f);
                assert!(Curve::off_chord(p, a, b) <= tolerance * 1.1);
            }
        }
        // a finer tolerance gives more pieces; too few allowed is a refusal with its code
        let finer = c.pieces(0.0, 1.0, tolerance / 10.0, 4000).unwrap();
        assert!(finer.len() > t.len());
        let why = c.pieces(0.0, 1.0, tolerance, 4).unwrap_err();
        assert!(why.starts_with("[PHOENIX-CAD-073] "), "{why}");
    }

    #[test]
    fn the_nearest_point_of_a_curve_is_found() {
        let c = quarter(10.0e6);
        let r = 10.0e6 * std::f64::consts::FRAC_1_SQRT_2;
        let (t, d) = c.nearest([r * 1.2, r * 1.2, 0.0], 400);
        assert!((t - 0.5).abs() < 1.0e-6, "{t}");
        assert!((d - (r * 1.2 * 2.0f64.sqrt() - 10.0e6)).abs() < 1.0, "{d}");
        let (t0, d0) = c.nearest([10.0e6, 0.0, 0.0], 400);
        assert!(t0.abs() < 1.0e-6 && d0 < 1.0);
    }

    #[test]
    fn invalid_degrees_knots_multiplicities_and_weights_are_refused_with_their_code() {
        let l = limits();
        let invalid = |r: Result<Vec<f64>, String>| {
            let why = r.unwrap_err();
            assert!(why.starts_with("[PHOENIX-CAD-072] "), "{why}");
            why
        };
        // degree 0, too few control points for the degree
        invalid(expand_knots("t", 0, 3, &[3], &[0.0], &l));
        invalid(expand_knots("t", 3, 3, &[4, 3], &[0.0, 1.0], &l));
        // knots that do not increase, or repeat, or are not as many as the multiplicities
        invalid(expand_knots("t", 2, 3, &[3, 3], &[1.0, 0.0], &l));
        invalid(expand_knots("t", 2, 3, &[3, 3], &[1.0, 1.0], &l));
        invalid(expand_knots("t", 2, 3, &[3, 3], &[0.0, 1.0, 2.0], &l));
        invalid(expand_knots("t", 2, 3, &[6], &[0.0], &l));
        // multiplicities of 0 or above the degree plus one, and a sum that is not the count
        invalid(expand_knots("t", 2, 3, &[0, 6], &[0.0, 1.0], &l));
        invalid(expand_knots("t", 2, 3, &[4, 2], &[0.0, 1.0], &l));
        invalid(expand_knots("t", 2, 3, &[3, 2], &[0.0, 1.0], &l));
        let why = invalid(expand_knots("t", 2, 3, &[3, 4], &[0.0, 1.0], &l));
        assert!(why.contains("multiplicity"), "{why}");
        // weights: none at or below zero, one for each point
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        assert!(homogeneous(&p, Some(&[1.0, 0.0]))
            .unwrap_err()
            .contains("PHOENIX-CAD-072"));
        assert!(homogeneous(&p, Some(&[1.0, -2.0])).is_err());
        assert!(homogeneous(&p, Some(&[1.0, f64::NAN])).is_err());
        assert!(homogeneous(&p, Some(&[1.0])).is_err());
        assert_eq!(homogeneous(&p, None).unwrap()[1], [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_degree_or_a_knot_count_over_the_limits_is_refused_with_the_limit_code() {
        let mut l = limits();
        l.max_degree = 3;
        let why = expand_knots("t", 4, 5, &[5, 5], &[0.0, 1.0], &l).unwrap_err();
        assert!(why.starts_with("[PHOENIX-CAD-073] "), "{why}");
        l.max_knots = 5;
        let why = expand_knots("t", 3, 6, &[4, 1, 1, 4], &[0.0, 1.0, 2.0, 3.0], &l).unwrap_err();
        assert!(why.starts_with("[PHOENIX-CAD-073] "), "{why}");
        assert!(expand_knots("t", 1, 2, &[2, 2], &[0.0, 1.0], &l).is_ok());
    }

    /// A bicubic surface over a flat net of 4 by 4 points spaced `step` apart, with the height
    /// `z(i, j)`.
    fn bicubic(step: f64, z: impl Fn(usize, usize) -> f64) -> Surface {
        let mut points = Vec::new();
        for i in 0..4 {
            for j in 0..4 {
                points.push([step * i as f64, step * j as f64, z(i, j)]);
            }
        }
        let net = homogeneous(&points, None).unwrap();
        let k = expand_knots("u", 3, 4, &[4, 4], &[0.0, 1.0], &limits()).unwrap();
        Surface::new((3, 3), (k.clone(), k), (4, 4), net)
    }

    #[test]
    fn a_flat_bicubic_surface_is_the_plane_it_is_made_of_and_reproduces_a_slope() {
        let s = bicubic(1.0e6, |_, _| 5.0e6);
        for (u, v) in [(0.0, 0.0), (0.3, 0.9), (0.5, 0.5), (1.0, 1.0)] {
            let p = s.at(u, v);
            assert!((p[2] - 5.0e6).abs() < 1.0e-6);
            // the net is a uniform grid and the surface of a uniform grid is the linear map
            assert!((p[0] - 3.0e6 * u).abs() < 1.0e-6, "{u}: {}", p[0]);
            assert!((p[1] - 3.0e6 * v).abs() < 1.0e-6);
        }
        // a net that rises along x by a straight line gives a straight rise (the cubic
        // reproduces any polynomial of degree 3 or less)
        let ramp = bicubic(1.0e6, |i, _| 2.0e6 * i as f64);
        let p = ramp.at(0.5, 0.25);
        assert!((p[2] - 2.0e6 * 3.0 * 0.5).abs() < 1.0e-6, "{}", p[2]);
        let (lu, lv) = s.lengths();
        assert!(
            (lu - 3.0e6).abs() < 1.0 && (lv - 3.0e6).abs() < 1.0,
            "{lu} {lv}"
        );
    }

    #[test]
    fn the_place_of_a_point_on_a_surface_is_found_from_the_grid_and_from_a_hint() {
        let s = bicubic(1.0e6, |i, j| ((i + j) % 2) as f64 * 0.4e6);
        let grid = s.grid(16);
        assert_eq!(grid.len(), 17 * 17);
        for (u, v) in [
            (0.0, 0.0),
            (0.21, 0.77),
            (0.5, 0.5),
            (1.0, 0.0),
            (0.9, 0.95),
        ] {
            let p = s.at(u, v);
            let f = s.find(&grid, p, None);
            assert!(f.off_nm < 1.0, "{u} {v}: {}", f.off_nm);
            let g = s.find(&grid, p, Some([0.5, 0.5]));
            assert!(g.off_nm < 1.0);
            let back = s.at(f.uv[0], f.uv[1]);
            assert!(distance(back, p) < 1.0);
        }
        // a point off the surface is told how far it is
        let far = s.find(&grid, [1.5e6, 1.5e6, 7.0e6], None);
        assert!(far.off_nm > 5.0e6);
    }

    /// The corners of the whole range of a surface (the vertices 0 to 3) and the place of each
    /// vertex.
    fn whole(s: &Surface) -> (Vec<Corner>, BTreeMap<u32, P3>) {
        let (ru, rv) = s.domain();
        let mut corners = Vec::new();
        let mut places = BTreeMap::new();
        for (id, uv) in [
            [ru[0], rv[0]],
            [ru[1], rv[0]],
            [ru[1], rv[1]],
            [ru[0], rv[1]],
        ]
        .into_iter()
        .enumerate()
        {
            corners.push(Corner { uv, id: id as u32 });
            places.insert(id as u32, s.at(uv[0], uv[1]));
        }
        (corners, places)
    }

    /// The triangles of a cut face and the place of every vertex they use.
    type Cut = (Vec<[u32; 3]>, BTreeMap<u32, P3>);

    /// The triangles of the whole range of a surface and the place of every vertex.
    fn cut(s: &Surface, tolerance: f64, max: usize) -> Result<Cut, String> {
        let (outer, mut places) = whole(s);
        let mut next = 1000u32;
        let triangles = {
            let mut made = |p: P3| {
                next += 1;
                places.insert(next, p);
                next
            };
            cut_face(s, &outer, &[], tolerance, max, &mut made)?
        };
        Ok((triangles, places))
    }

    fn normal_of(t: &[u32; 3], places: &BTreeMap<u32, P3>) -> P3 {
        let (a, b, c) = (places[&t[0]], places[&t[1]], places[&t[2]]);
        let (u, v) = (sub(b, a), sub(c, a));
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    }

    #[test]
    fn a_flat_face_is_two_triangles_that_face_the_normal_of_the_surface() {
        let flat = bicubic(1.0e6, |_, _| 0.0);
        let (triangles, places) = cut(&flat, 10_000.0, 1000).unwrap();
        assert_eq!(triangles.len(), 2);
        assert_eq!(places.len(), 4);
        let mut area = 0.0;
        for t in &triangles {
            let n = normal_of(t, &places);
            assert!(n[2] > 0.0, "{n:?}");
            area += n[2] / 2.0;
        }
        assert!((area - 9.0e12).abs() < 1.0e3, "{area}");
    }

    #[test]
    fn a_bent_face_is_cut_finer_for_a_finer_tolerance_and_with_no_crack() {
        let bulge = bicubic(1.0e6, |i, j| {
            if (1..=2).contains(&i) && (1..=2).contains(&j) {
                2.0e6
            } else {
                0.0
            }
        });
        let count = |tolerance: f64| cut(&bulge, tolerance, 200_000).unwrap().0.len();
        let coarse = count(200_000.0);
        let fine = count(20_000.0);
        assert!(coarse >= 2 && fine > coarse, "{coarse} {fine}");
        let (triangles, places) = cut(&bulge, 20_000.0, 200_000).unwrap();
        // every edge is shared by two triangles, except the four sides of the range, which are
        // never split and belong to one
        let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for t in &triangles {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
            assert!(normal_of(t, &places)[2] > 0.0);
        }
        assert!(edges.values().all(|n| *n <= 2));
        let sides = edges.iter().filter(|(_, n)| **n == 1).count();
        assert_eq!(sides, 4);
    }

    #[test]
    fn the_triangles_of_a_face_over_the_limit_are_refused_with_the_limit_code() {
        let bulge = bicubic(1.0e6, |i, j| {
            if (i + j).is_multiple_of(2) {
                2.0e6
            } else {
                0.0
            }
        });
        let why = cut(&bulge, 1.0, 5).unwrap_err();
        assert!(why.starts_with("[PHOENIX-CAD-073] "), "{why}");
        let why = cut(&bulge, 1.0, 400).unwrap_err();
        assert!(why.starts_with("[PHOENIX-CAD-073] "), "{why}");
    }
}
