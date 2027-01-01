// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch/solver.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The solver of the sketch.
//!
//! Every constraint gives one or two residuals, numbers that are zero when it holds (a distance
//! minus its value, the cross product of two directions that must be parallel). The solver looks
//! for the coordinates that make all of them zero by damped least squares (Levenberg and
//! Marquardt): at each step it solves `(J'J + lambda I) d = -J'r` with the Jacobian `J` made by
//! central differences, keeps the step when the sum of squares goes down, and then asks for more
//! damping when it does not.
//!
//! * the unknowns are the coordinates of the points and the radii of the circles and the second
//!   semi-axes of the ellipses, in millimetres; the sketch is changed only when the answer is a solution, and then the values
//!   are rounded to the nanometre;
//! * the degrees of freedom left are the unknowns minus the rank of the Jacobian at the solution;
//! * a constraint whose rows of the Jacobian are a combination of the rows of the constraints
//!   before it adds nothing: when the system is solved it is **redundant**, when it is not it is
//!   in **conflict** with them; the report names the constraint and the earlier ones it depends
//!   on, in the order of their identifiers;
//! * a point on an ellipse is one row, the point taken into the axes of the ellipse and put in
//!   `x^2/a^2 + y^2/b^2 = 1` and scaled to a length (it is the distance to the ellipse for a
//!   circle); a point on a span of a spline is one row, the signed distance to the nearest point of
//!   the span, found from a few samples of the span and a few steps of Newton (both numbers are
//!   settings);
//! * no function of the mathematical library is used (only sums, products, quotients and
//!   square roots, which every platform computes the same way, and the integer table of sines
//!   of [`Angle`]), so the same sketch gives the same result bit for bit.
//!
//! A tangent between a line and a circle, or between two circles, keeps the side (or the outside
//! or inside) it has when the solver starts; an angle is a direction, so an angle and the same
//! angle plus a half turn are the same constraint, and the solver keeps the one it starts near.

use std::collections::BTreeMap;

use super::contact::{self, Contact};
use super::curve;
use super::settings::SketchSettings;
use super::{Constraint, ConstraintEntry, ConstraintId, Element, ElementId, Sketch};
use crate::units::Angle;
use crate::{CadError, Length};
use eh3d_phoenix_cad_solver::{
    self as engine, Problem, Settings as EngineSettings, SolverError, Verdict,
};

/// What the solver found.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The constraints hold, and the sketch has been moved to the solution.
    Solved {
        /// The degrees of freedom left: zero when the sketch is fully constrained.
        dof: usize,
        /// The steps taken.
        iterations: u32,
        /// The largest residual, in millimetres.
        residual: f64,
    },
    /// Some constraints add nothing to the ones before them. The sketch is not changed.
    OverConstrained {
        /// Constraints that repeat others but do not contradict them (the system has a
        /// solution); each one is listed with the earlier ones it depends on.
        redundant: Vec<ConstraintId>,
        /// Constraints that contradict others (there is no solution); each one is listed with the
        /// earlier ones it depends on.
        conflicting: Vec<ConstraintId>,
    },
    /// The solver ran out of steps or could not get nearer. The sketch is not changed.
    NotConverged {
        /// The steps taken.
        iterations: u32,
        /// The largest residual, in millimetres.
        residual: f64,
    },
}

impl Outcome {
    /// The degrees of freedom when the sketch was solved.
    pub fn dof(&self) -> Option<usize> {
        match self {
            Outcome::Solved { dof, .. } => Some(*dof),
            _ => None,
        }
    }

    /// Whether the sketch was solved and has no degrees of freedom left.
    pub fn is_fully_constrained(&self) -> bool {
        self.dof() == Some(0)
    }

    /// The outcome as a result: the degrees of freedom, or the error that says what is wrong
    /// (`PHOENIX-CAD-033` over-constrained, `PHOENIX-CAD-034` not converged).
    pub fn into_result(self) -> Result<usize, CadError> {
        match self {
            Outcome::Solved { dof, .. } => Ok(dof),
            Outcome::OverConstrained {
                redundant,
                conflicting,
            } => {
                let list = |v: &[ConstraintId]| {
                    v.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let mut parts = Vec::new();
                if !conflicting.is_empty() {
                    parts.push(format!("in conflict: {}", list(&conflicting)));
                }
                if !redundant.is_empty() {
                    parts.push(format!("redundant: {}", list(&redundant)));
                }
                Err(CadError::SketchOverConstrained(parts.join("; ")))
            }
            Outcome::NotConverged {
                iterations,
                residual,
            } => Err(CadError::SketchNoConvergence(format!(
                "{iterations} steps, residual {residual:e} mm"
            ))),
        }
    }
}

const NM_PER_MM: f64 = 1_000_000.0;
const MIN_LENGTH: f64 = 1e-12;

fn mm_of(l: Length) -> f64 {
    l.get() as f64 / NM_PER_MM
}

struct Model<'a> {
    sketch: &'a Sketch,
    pidx: BTreeMap<ElementId, usize>,
    ridx: BTreeMap<ElementId, usize>,
    n: usize,
    /// The samples of a span of a spline that the search for its nearest point starts from.
    spline_samples: usize,
    /// The steps of Newton that refine that search.
    spline_steps: usize,
    active: Vec<&'a ConstraintEntry>,
    /// The side of a tangent, chosen when the solver starts.
    branch: Vec<f64>,
    /// The constraint (an index of `active`) that owns each row, or none for the rows the
    /// elements bring (the end of an arc is as far from the centre as its start).
    owners: Vec<Option<usize>>,
    /// For a tangent with an ellipse or a span of a spline, where its own unknowns (the point of
    /// contact on the curve) start.
    contacts: Vec<Option<usize>>,
}

type Pt = (f64, f64);

/// The two rows that make `q` the mirror image of `p` across the line through `s` and `t`: the
/// middle of the two is on the line, and the way from one to the other is across it.
fn mirror_rows(p: Pt, q: Pt, s: Pt, t: Pt, out: &mut Vec<f64>) {
    let mid = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
    out.push(side(mid, s, t));
    let d = (t.0 - s.0, t.1 - s.1);
    out.push(((q.0 - p.0) * d.0 + (q.1 - p.1) * d.1) / norm(d));
}

impl<'a> Model<'a> {
    fn new(sketch: &'a Sketch, settings: &SketchSettings) -> (Model<'a>, Vec<f64>) {
        let mut pidx = BTreeMap::new();
        let mut ridx = BTreeMap::new();
        let mut x0 = Vec::new();
        for entry in sketch.elements() {
            match entry.element {
                Element::Point { x, y } => {
                    pidx.insert(entry.id, x0.len());
                    x0.push(mm_of(x));
                    x0.push(mm_of(y));
                }
                Element::Circle { radius, .. } => {
                    ridx.insert(entry.id, x0.len());
                    x0.push(mm_of(radius));
                }
                Element::Ellipse { semi_minor, .. } => {
                    ridx.insert(entry.id, x0.len());
                    x0.push(mm_of(semi_minor));
                }
                Element::Line { .. } | Element::Arc { .. } | Element::Spline { .. } => {}
            }
        }
        let active: Vec<&ConstraintEntry> =
            sketch.constraints().iter().filter(|c| c.drives()).collect();
        let mut model = Model {
            sketch,
            pidx,
            ridx,
            n: x0.len(),
            spline_samples: settings.spline_samples,
            spline_steps: settings.spline_steps,
            active,
            branch: Vec::new(),
            owners: Vec::new(),
            contacts: Vec::new(),
        };
        // a tangent with a curve looks for the point of contact too
        for k in 0..model.active.len() {
            let mut slot = None;
            if let Some(found) = model.contact_of(k) {
                slot = Some(x0.len());
                let start = model.contact_start(&found, &x0);
                x0.extend(start);
            }
            model.contacts.push(slot);
        }
        model.n = x0.len();
        // the side of every tangent, from where the sketch is now
        let mut branch = Vec::with_capacity(model.active.len());
        for c in &model.active {
            branch.push(model.branch_of(&c.constraint, &x0));
        }
        model.branch = branch;
        // who owns each row
        let mut owners = Vec::new();
        let mut scratch = Vec::new();
        model.element_rows(&x0, &mut scratch);
        owners.extend(scratch.iter().map(|_| None));
        for k in 0..model.active.len() {
            scratch.clear();
            model.constraint_rows(k, &x0, &mut scratch);
            owners.extend(scratch.iter().map(|_| Some(k)));
        }
        model.owners = owners;
        (model, x0)
    }

    fn pt(&self, x: &[f64], id: ElementId) -> Pt {
        let i = self.pidx.get(&id).copied().unwrap_or(0);
        (x[i], x[i + 1])
    }

    /// The curve and the other side of a tangent with an ellipse or a spline.
    fn contact_of(&self, k: usize) -> Option<Contact> {
        let Constraint::Tangent(a, b) = self.active[k].constraint else {
            return None;
        };
        let is_curve = |id| {
            matches!(
                self.sketch.element(id),
                Some(Element::Ellipse { .. } | Element::Spline { .. })
            )
        };
        if is_curve(a) {
            Some(Contact { curve: a, other: b })
        } else if is_curve(b) {
            Some(Contact { curve: b, other: a })
        } else {
            None
        }
    }

    /// The curve of a contact, from the positions in `x`, and the parameter in the unknowns.
    fn curve_of(&self, x: &[f64], id: ElementId) -> contact::Curve {
        match self.sketch.element(id) {
            Some(Element::Ellipse {
                center, axis_end, ..
            }) => contact::Curve::Ellipse {
                center: self.pt(x, *center),
                axis_end: self.pt(x, *axis_end),
                b: self.ridx.get(&id).map_or(0.0, |i| x[*i]),
            },
            Some(Element::Spline { controls }) => {
                contact::Curve::Span(controls.map(|c| self.pt(x, c)))
            }
            _ => contact::Curve::Span([(0.0, 0.0); 4]),
        }
    }

    fn other_of(&self, x: &[f64], id: ElementId) -> contact::Other {
        if self.is_line(id) {
            let (p, q) = self.line_ends(x, id);
            contact::Other::Line(p, q)
        } else {
            contact::Other::Circle(self.center(x, id), self.radius(x, id))
        }
    }

    fn contact_start(&self, found: &Contact, x: &[f64]) -> Vec<f64> {
        contact::start(
            &self.curve_of(x, found.curve),
            &self.other_of(x, found.other),
        )
    }

    /// The point a line or an arc and another arc share as an end of both, if they do.
    fn shared_end(&self, a: ElementId, b: ElementId) -> Option<ElementId> {
        let ends = |id| match self.sketch.element(id) {
            Some(Element::Line { a, b }) => Some([*a, *b]),
            Some(Element::Arc { start, end, .. }) => Some([*start, *end]),
            _ => None,
        };
        let (first, second) = (ends(a)?, ends(b)?);
        first.into_iter().find(|p| second.contains(p))
    }

    fn line_ends(&self, x: &[f64], id: ElementId) -> (Pt, Pt) {
        match self.sketch.element(id) {
            Some(Element::Line { a, b }) => (self.pt(x, *a), self.pt(x, *b)),
            _ => ((0.0, 0.0), (1.0, 0.0)),
        }
    }

    fn center(&self, x: &[f64], id: ElementId) -> Pt {
        match self.sketch.element(id) {
            Some(
                Element::Circle { center, .. }
                | Element::Arc { center, .. }
                | Element::Ellipse { center, .. },
            ) => self.pt(x, *center),
            _ => (0.0, 0.0),
        }
    }

    fn radius(&self, x: &[f64], id: ElementId) -> f64 {
        match self.sketch.element(id) {
            Some(Element::Circle { .. }) => self.ridx.get(&id).map_or(0.0, |i| x[*i]),
            Some(Element::Arc { center, start, .. }) => {
                dist(self.pt(x, *center), self.pt(x, *start))
            }
            _ => 0.0,
        }
    }

    /// The two semi-axes of an ellipse: towards its point, and the other one.
    fn semi_axes(&self, x: &[f64], id: ElementId) -> (f64, f64) {
        match self.sketch.element(id) {
            Some(Element::Ellipse {
                center, axis_end, ..
            }) => (
                dist(self.pt(x, *center), self.pt(x, *axis_end)),
                self.ridx.get(&id).map_or(0.0, |i| x[*i]),
            ),
            _ => (0.0, 0.0),
        }
    }

    fn is_line(&self, id: ElementId) -> bool {
        matches!(self.sketch.element(id), Some(Element::Line { .. }))
    }

    /// The side of a tangent, from the positions in `x`: `+1`/`-1` for the side of a line, `2`
    /// for two circles that touch from outside and `+1`/`-1` (the sign of the difference of the
    /// radii) when one is inside the other.
    fn branch_of(&self, c: &Constraint, x: &[f64]) -> f64 {
        if let Constraint::PointLineDistance { point, line, .. } = c {
            // the side of the line the point is on, from where the sketch is now
            let (p, q) = self.line_ends(x, *line);
            return if side(self.pt(x, *point), p, q) < 0.0 {
                -1.0
            } else {
                1.0
            };
        }
        let Constraint::Tangent(a, b) = c else {
            return 1.0;
        };
        if [a, b].into_iter().any(|id| {
            matches!(
                self.sketch.element(*id),
                Some(Element::Ellipse { .. } | Element::Spline { .. })
            )
        }) {
            return 1.0;
        }
        if self.is_line(*a) || self.is_line(*b) {
            let (line, round) = if self.is_line(*a) { (*a, *b) } else { (*b, *a) };
            let (p, q) = self.line_ends(x, line);
            let s = side(self.center(x, round), p, q);
            if s < 0.0 {
                -1.0
            } else {
                1.0
            }
        } else {
            let d = dist(self.center(x, *a), self.center(x, *b));
            let (r1, r2) = (self.radius(x, *a), self.radius(x, *b));
            let outside = (d - (r1 + r2)).abs();
            let inside = (d - (r1 - r2).abs()).abs();
            if outside <= inside {
                2.0
            } else if r1 >= r2 {
                1.0
            } else {
                -1.0
            }
        }
    }

    fn element_rows(&self, x: &[f64], out: &mut Vec<f64>) {
        for entry in self.sketch.elements() {
            if let Element::Arc { center, start, end } = entry.element {
                let c = self.pt(x, center);
                out.push(dist(c, self.pt(x, end)) - dist(c, self.pt(x, start)));
            }
        }
    }

    fn constraint_rows(&self, k: usize, x: &[f64], out: &mut Vec<f64>) {
        let entry = self.active[k];
        match &entry.constraint {
            Constraint::Coincident(a, b) => {
                let (p, q) = (self.pt(x, *a), self.pt(x, *b));
                out.push(p.0 - q.0);
                out.push(p.1 - q.1);
            }
            Constraint::PointOnObject { point, object } => {
                let p = self.pt(x, *point);
                if self.is_line(*object) {
                    let (a, b) = self.line_ends(x, *object);
                    out.push(side(p, a, b));
                } else if let Some(Element::Ellipse {
                    center, axis_end, ..
                }) = self.sketch.element(*object)
                {
                    let b = self.ridx.get(object).map_or(0.0, |i| x[*i]);
                    out.push(curve::ellipse_row(
                        p,
                        self.pt(x, *center),
                        self.pt(x, *axis_end),
                        b,
                    ));
                } else if let Some(Element::Spline { controls }) = self.sketch.element(*object) {
                    let c = controls.map(|id| self.pt(x, id));
                    out.push(curve::spline_signed_distance(
                        p,
                        &c,
                        self.spline_samples,
                        self.spline_steps,
                    ));
                } else {
                    out.push(dist(p, self.center(x, *object)) - self.radius(x, *object));
                }
            }
            Constraint::Horizontal(l) => {
                let (a, b) = self.line_ends(x, *l);
                out.push(b.1 - a.1);
            }
            Constraint::Vertical(l) => {
                let (a, b) = self.line_ends(x, *l);
                out.push(b.0 - a.0);
            }
            Constraint::HorizontalPoints(a, b) => {
                out.push(self.pt(x, *b).1 - self.pt(x, *a).1);
            }
            Constraint::VerticalPoints(a, b) => {
                out.push(self.pt(x, *b).0 - self.pt(x, *a).0);
            }
            Constraint::Parallel(a, b) => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                out.push((d1.0 * d2.1 - d1.1 * d2.0) / norm(d2));
            }
            Constraint::Perpendicular(a, b) => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                out.push((d1.0 * d2.0 + d1.1 * d2.1) / norm(d2));
            }
            Constraint::Tangent(a, b) => {
                let branch = self.branch[k];
                if let (Some(found), Some(at)) = (self.contact_of(k), self.contacts[k]) {
                    contact::rows(
                        &self.curve_of(x, found.curve),
                        &self.other_of(x, found.other),
                        &x[at..],
                        out,
                    );
                } else if let Some(shared) = self.shared_end(*a, *b) {
                    // tangent at the point both end in: the radius there is square to the line,
                    // or the two centres and the point are on one line
                    let p = self.pt(x, shared);
                    if self.is_line(*a) || self.is_line(*b) {
                        let (line, round) = if self.is_line(*a) { (*a, *b) } else { (*b, *a) };
                        let (s, t) = self.line_ends(x, line);
                        let c = self.center(x, round);
                        let d = (t.0 - s.0, t.1 - s.1);
                        out.push(((c.0 - p.0) * d.0 + (c.1 - p.1) * d.1) / norm(d));
                    } else {
                        out.push(side(self.center(x, *b), p, self.center(x, *a)));
                    }
                } else if self.is_line(*a) || self.is_line(*b) {
                    let (line, round) = if self.is_line(*a) { (*a, *b) } else { (*b, *a) };
                    let (p, q) = self.line_ends(x, line);
                    out.push(side(self.center(x, round), p, q) - branch * self.radius(x, round));
                } else {
                    let d = dist(self.center(x, *a), self.center(x, *b));
                    let (r1, r2) = (self.radius(x, *a), self.radius(x, *b));
                    if branch > 1.5 {
                        out.push(d - (r1 + r2));
                    } else {
                        out.push(d - branch * (r1 - r2));
                    }
                }
            }
            Constraint::Equal(a, b) => {
                if let Some(Element::Ellipse { .. }) = self.sketch.element(*a) {
                    let (first, second) = (self.semi_axes(x, *a), self.semi_axes(x, *b));
                    out.push(first.0 - second.0);
                    out.push(first.1 - second.1);
                } else if self.is_line(*a) {
                    let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                    out.push(dist(p1, q1) - dist(p2, q2));
                } else {
                    out.push(self.radius(x, *a) - self.radius(x, *b));
                }
            }
            Constraint::SymmetricLine { a, b, axis } => {
                let (p, q) = (self.pt(x, *a), self.pt(x, *b));
                let (s, t) = self.line_ends(x, *axis);
                mirror_rows(p, q, s, t, out);
            }
            Constraint::SymmetricLines { a, b, axis } => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let (s, t) = self.line_ends(x, *axis);
                mirror_rows(p1, p2, s, t, out);
                mirror_rows(q1, q2, s, t, out);
            }
            Constraint::SymmetricCircles { a, b, axis } => {
                let (s, t) = self.line_ends(x, *axis);
                mirror_rows(self.center(x, *a), self.center(x, *b), s, t, out);
                if let (
                    Some(Element::Ellipse { axis_end: p, .. }),
                    Some(Element::Ellipse { axis_end: q, .. }),
                ) = (self.sketch.element(*a), self.sketch.element(*b))
                {
                    mirror_rows(self.pt(x, *p), self.pt(x, *q), s, t, out);
                    out.push(self.semi_axes(x, *a).1 - self.semi_axes(x, *b).1);
                } else {
                    out.push(self.radius(x, *a) - self.radius(x, *b));
                }
            }
            Constraint::EqualSemiAxis(a, b) => {
                out.push(self.semi_axes(x, *a).1 - self.semi_axes(x, *b).1);
            }
            Constraint::SemiAxis {
                ellipse,
                second,
                dim,
            } => {
                let axes = self.semi_axes(x, *ellipse);
                out.push(if *second { axes.1 } else { axes.0 } - mm_of(dim.value));
            }
            Constraint::SymmetricPoint { a, b, center } => {
                let (p, q, c) = (self.pt(x, *a), self.pt(x, *b), self.pt(x, *center));
                out.push(p.0 + q.0 - 2.0 * c.0);
                out.push(p.1 + q.1 - 2.0 * c.1);
            }
            Constraint::Midpoint { point, line } => {
                let p = self.pt(x, *point);
                let (a, b) = self.line_ends(x, *line);
                out.push(p.0 - (a.0 + b.0) / 2.0);
                out.push(p.1 - (a.1 + b.1) / 2.0);
            }
            Constraint::Fixed {
                point,
                x: fx,
                y: fy,
            } => {
                let p = self.pt(x, *point);
                out.push(p.0 - mm_of(*fx));
                out.push(p.1 - mm_of(*fy));
            }
            Constraint::Distance { a, b, dim } => {
                out.push(dist(self.pt(x, *a), self.pt(x, *b)) - mm_of(dim.value));
            }
            Constraint::DistanceX { a, b, dim } => {
                out.push(self.pt(x, *b).0 - self.pt(x, *a).0 - mm_of(dim.value));
            }
            Constraint::DistanceY { a, b, dim } => {
                out.push(self.pt(x, *b).1 - self.pt(x, *a).1 - mm_of(dim.value));
            }
            Constraint::LineLength { line, dim } => {
                let (a, b) = self.line_ends(x, *line);
                out.push(dist(a, b) - mm_of(dim.value));
            }
            Constraint::Radius { round, dim } => {
                out.push(self.radius(x, *round) - mm_of(dim.value));
            }
            Constraint::Diameter { round, dim } => {
                out.push(2.0 * self.radius(x, *round) - mm_of(dim.value));
            }
            Constraint::AngleBetween { a, b, dim } => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                let cross = d1.0 * d2.1 - d1.1 * d2.0;
                let dot = d1.0 * d2.0 + d1.1 * d2.1;
                let cos = dim.value.cos() as f64 / 1e9;
                let sin = dim.value.sin() as f64 / 1e9;
                out.push((cross * cos - dot * sin) / norm(d2));
            }
            Constraint::CollinearPoints(a, b, c) => {
                out.push(side(self.pt(x, *c), self.pt(x, *a), self.pt(x, *b)));
            }
            Constraint::EqualDistance { a, b, c, d } => {
                out.push(
                    dist(self.pt(x, *a), self.pt(x, *b)) - dist(self.pt(x, *c), self.pt(x, *d)),
                );
            }
            Constraint::Proportional { a, b, num, den } => {
                let ratio = f64::from(*num) / f64::from(*den);
                if self.is_line(*a) {
                    let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                    out.push(dist(p1, q1) - ratio * dist(p2, q2));
                } else {
                    out.push(self.radius(x, *a) - ratio * self.radius(x, *b));
                }
            }
            Constraint::Bisector { bisector, a, b } => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *bisector));
                let ((p3, q3), (p4, q4)) = (self.line_ends(x, *bisector), self.line_ends(x, *b));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                let (d3, d4) = ((q3.0 - p3.0, q3.1 - p3.1), (q4.0 - p4.0, q4.1 - p4.1));
                let (cross1, dot1) = (d1.0 * d2.1 - d1.1 * d2.0, d1.0 * d2.0 + d1.1 * d2.1);
                let (cross2, dot2) = (d3.0 * d4.1 - d3.1 * d4.0, d3.0 * d4.0 + d3.1 * d4.1);
                // the sine of the difference of the two angles, times the mean length of the
                // lines that end each angle, so that the row is a length like the others
                let sine =
                    (cross1 * dot2 - dot1 * cross2) / (norm(d1) * norm(d2) * norm(d3) * norm(d4));
                out.push(sine * (norm(d2) + norm(d4)) / 2.0);
            }
            Constraint::Equidistant { point, a, b } => {
                let p = self.pt(x, *point);
                out.push(dist(p, self.pt(x, *a)) - dist(p, self.pt(x, *b)));
            }
            Constraint::EqualAngle { a, b, c, d } => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let ((p3, q3), (p4, q4)) = (self.line_ends(x, *c), self.line_ends(x, *d));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                let (d3, d4) = ((q3.0 - p3.0, q3.1 - p3.1), (q4.0 - p4.0, q4.1 - p4.1));
                let (cross1, dot1) = (d1.0 * d2.1 - d1.1 * d2.0, d1.0 * d2.0 + d1.1 * d2.1);
                let (cross2, dot2) = (d3.0 * d4.1 - d3.1 * d4.0, d3.0 * d4.0 + d3.1 * d4.1);
                // the sine of the difference of the two angles, times the mean length of the
                // second lines of the pairs so that the row is a length like the others
                let sine =
                    (cross1 * dot2 - dot1 * cross2) / (norm(d1) * norm(d2) * norm(d3) * norm(d4));
                out.push(sine * (norm(d2) + norm(d4)) / 2.0);
            }
            Constraint::Concentric(a, b) => {
                let (p, q) = (self.center(x, *a), self.center(x, *b));
                out.push(p.0 - q.0);
                out.push(p.1 - q.1);
            }
            Constraint::Collinear(a, b) => {
                let ((p1, q1), (p2, q2)) = (self.line_ends(x, *a), self.line_ends(x, *b));
                let (d1, d2) = ((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1));
                out.push((d1.0 * d2.1 - d1.1 * d2.0) / norm(d2));
                out.push(side(p2, p1, q1));
            }
            Constraint::PointLineDistance { point, line, dim } => {
                let (p, q) = self.line_ends(x, *line);
                out.push(self.branch[k] * side(self.pt(x, *point), p, q) - mm_of(dim.value));
            }
            Constraint::LineAngle { line, dim } => {
                let (p, q) = self.line_ends(x, *line);
                let d = (q.0 - p.0, q.1 - p.1);
                let cos = dim.value.cos() as f64 / 1e9;
                let sin = dim.value.sin() as f64 / 1e9;
                // the first axis is (1, 0): its cross product with d is d.1 and its dot product d.0
                out.push((d.1 * cos - d.0 * sin) / norm(d));
            }
        }
    }

    fn residuals(&self, x: &[f64]) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.owners.len());
        self.element_rows(x, &mut out);
        for k in 0..self.active.len() {
            self.constraint_rows(k, x, &mut out);
        }
        out
    }
}

impl Problem for Model<'_> {
    fn unknowns(&self) -> usize {
        self.n
    }

    fn residuals(&self, x: &[f64]) -> Vec<f64> {
        Model::residuals(self, x)
    }

    fn owners(&self) -> &[Option<usize>] {
        &self.owners
    }
}

fn norm(d: Pt) -> f64 {
    let len: f64 = (d.0 * d.0 + d.1 * d.1).sqrt();
    len.max(MIN_LENGTH)
}

fn dist(p: Pt, q: Pt) -> f64 {
    ((p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)).sqrt()
}

/// The signed distance from a point to the line through `a` and `b` (positive on the left).
fn side(p: Pt, a: Pt, b: Pt) -> f64 {
    let d = (b.0 - a.0, b.1 - a.1);
    (d.0 * (p.1 - a.1) - d.1 * (p.0 - a.0)) / norm(d)
}

/// The settings of the engine that the settings of the sketch stand for. The limits of the engine
/// follow the limits of the sketch (an element brings at most two unknowns, a constraint at most
/// four rows), so the sketch is refused for its own size before the engine ever is.
fn engine_settings(s: &SketchSettings) -> EngineSettings {
    EngineSettings {
        tolerance: s.tolerance,
        max_iterations: s.max_iterations,
        max_step: s.max_step,
        fd_step: s.fd_step,
        rank_tolerance: s.rank_tolerance,
        damping_start: s.damping_start,
        damping_factor: s.damping_factor,
        damping_max: s.damping_max,
        stall_tolerance: s.stall_tolerance,
        time_limit_ms: s.time_limit_ms,
        max_unknowns: 2 * s.max_elements + 2 * s.max_constraints + 2,
        // the symmetry of two ellipses gives five equations, the most of any constraint
        max_rows: 5 * s.max_constraints + s.max_elements + 4,
    }
}

fn engine_error(e: SolverError) -> CadError {
    match e {
        SolverError::TooLarge(_) => CadError::ValueOutOfRange("size of the sketch"),
        other => CadError::Config(other.to_string()),
    }
}

fn to_length(v: f64) -> Option<Length> {
    if !v.is_finite() {
        return None;
    }
    let nm = (v * NM_PER_MM).round();
    if nm.abs() >= 1.0e12 {
        return None;
    }
    Length::new(nm as i64).ok()
}

impl Sketch {
    fn check_size(&self, s: &SketchSettings) -> Result<(), CadError> {
        if self.elements().len() > s.max_elements || self.constraints().len() > s.max_constraints {
            return Err(CadError::ValueOutOfRange("size of the sketch"));
        }
        Ok(())
    }

    /// Solves the sketch. When the constraints hold the points and radii are moved to the
    /// solution (rounded to the nanometre) and the degrees of freedom left are reported; in any
    /// other case the sketch is left exactly as it was. The same sketch and settings give the
    /// same outcome every time.
    pub fn solve(&mut self, s: &SketchSettings) -> Result<Outcome, CadError> {
        self.check_size(s)?;
        let (model, x0) = Model::new(self, s);
        let solution = engine::solve(&model, &x0, &engine_settings(s)).map_err(engine_error)?;
        let x = solution.x;
        let (iterations, residual, dof) = match solution.verdict {
            Verdict::OverConstrained {
                redundant,
                conflicting,
            } => {
                let ids = |v: Vec<usize>| {
                    let mut ids: Vec<ConstraintId> =
                        v.into_iter().map(|k| model.active[k].id).collect();
                    ids.sort();
                    ids.dedup();
                    ids
                };
                return Ok(Outcome::OverConstrained {
                    redundant: ids(redundant),
                    conflicting: ids(conflicting),
                });
            }
            Verdict::NotConverged {
                iterations,
                residual,
            } => {
                return Ok(Outcome::NotConverged {
                    iterations,
                    residual,
                })
            }
            Verdict::Solved {
                dof,
                iterations,
                residual,
            } => (iterations, residual, dof),
        };
        // a solution: round it, and keep it only if it is a sketch
        // a point of contact beyond the ends of its span is not on the curve
        for (k, at) in model.contacts.iter().enumerate() {
            let Some(at) = *at else { continue };
            let span = model.contact_of(k).is_some_and(|f| {
                matches!(model.sketch.element(f.curve), Some(Element::Spline { .. }))
            });
            if span && !(-1e-9..=1.0 + 1e-9).contains(&x[at]) {
                return Ok(Outcome::NotConverged {
                    iterations,
                    residual,
                });
            }
        }
        let mut points: Vec<(ElementId, Length, Length)> = Vec::new();
        let mut radii: Vec<(ElementId, Length)> = Vec::new();
        for (id, i) in &model.pidx {
            match (to_length(x[*i]), to_length(x[*i + 1])) {
                (Some(px), Some(py)) => points.push((*id, px, py)),
                _ => {
                    return Ok(Outcome::NotConverged {
                        iterations,
                        residual,
                    })
                }
            }
        }
        for (id, i) in &model.ridx {
            match to_length(x[*i]) {
                Some(r) if r > Length::ZERO => radii.push((*id, r)),
                _ => {
                    return Ok(Outcome::NotConverged {
                        iterations,
                        residual,
                    })
                }
            }
        }
        // a line, an arc or an ellipse that the solution would leave with no size is no sketch
        let after = |id: ElementId| points.iter().find(|p| p.0 == id).map(|p| (p.1, p.2));
        let collapses = self.elements().iter().any(|e| {
            let (p, q) = match e.element {
                Element::Line { a, b } => (a, b),
                Element::Arc { center, start, .. } => (center, start),
                Element::Ellipse {
                    center, axis_end, ..
                } => (center, axis_end),
                _ => return false,
            };
            let had = self.point(p).ok() != self.point(q).ok();
            had && after(p).is_some() && after(p) == after(q)
        });
        if collapses {
            return Ok(Outcome::NotConverged {
                iterations,
                residual,
            });
        }
        for (id, px, py) in points {
            self.set_point_exact(id, px, py);
        }
        for (id, r) in radii {
            self.set_radius_exact(id, r);
        }
        Ok(Outcome::Solved {
            dof,
            iterations,
            residual,
        })
    }

    /// The degrees of freedom of the sketch where it is now, without moving anything: the
    /// unknowns minus the rank of the constraints. It is only meaningful when the constraints
    /// hold; call [`Sketch::solve`] first.
    pub fn degrees_of_freedom(&self, s: &SketchSettings) -> Result<usize, CadError> {
        self.check_size(s)?;
        let (model, x) = Model::new(self, s);
        engine::degrees_of_freedom(&model, &x, &engine_settings(s)).map_err(engine_error)
    }

    /// The angle between two lines as they are drawn now: from the direction of the first to the
    /// direction of the second, counter-clockwise, in the half-open range of minus a half turn
    /// (excluded) to a half turn. It is found by halving an interval with the integer table of
    /// sines of [`Angle`], so it is the same on every platform; it serves the drawing (the value
    /// to show beside an angle), the solver does not use it.
    pub fn measured_angle(&self, a: ElementId, b: ElementId) -> Result<Angle, CadError> {
        let (model, x) = Model::new(self, &SketchSettings::defaults());
        if !model.is_line(a) || !model.is_line(b) {
            return Err(CadError::SketchConstraint(
                "an angle is between two lines".into(),
            ));
        }
        let ((p1, q1), (p2, q2)) = (model.line_ends(&x, a), model.line_ends(&x, b));
        vector_angle((q1.0 - p1.0, q1.1 - p1.1), (q2.0 - p2.0, q2.1 - p2.1))
    }

    /// The angle from the first axis to the direction of a line, found as
    /// [`Sketch::measured_angle`] finds the angle between two lines.
    pub fn measured_line_angle(&self, line: ElementId) -> Result<Angle, CadError> {
        let (model, x) = Model::new(self, &SketchSettings::defaults());
        if !model.is_line(line) {
            return Err(CadError::SketchConstraint(
                "an angle to the axis is of a line".into(),
            ));
        }
        let (p, q) = model.line_ends(&x, line);
        vector_angle((1.0, 0.0), (q.0 - p.0, q.1 - p.1))
    }
}

/// The angle from the direction `d1` to the direction `d2`, counter-clockwise, from 0 to a half
/// turn (excluded) or, when it is a half turn exactly, the half turn.
fn vector_angle(d1: Pt, d2: Pt) -> Result<Angle, CadError> {
    let cross = d1.0 * d2.1 - d1.1 * d2.0;
    let dot_product = d1.0 * d2.0 + d1.1 * d2.1;
    let half: i64 = 180_000_000_000;
    if cross == 0.0 {
        return Angle::new(if dot_product >= 0.0 { 0 } else { half });
    }
    // the first direction turned by theta, crossed with the second, is positive before the
    // angle and negative after it, inside the half turn on the side the cross product gives
    let turned = |theta: i64| -> Result<f64, CadError> {
        let t = Angle::new(theta)?;
        let c = t.cos() as f64 / 1e9;
        let s = t.sin() as f64 / 1e9;
        let v = (d1.0 * c - d1.1 * s, d1.0 * s + d1.1 * c);
        Ok(v.0 * d2.1 - v.1 * d2.0)
    };
    let (mut lo, mut hi) = if cross > 0.0 { (0, half) } else { (-half, 0) };
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if turned(mid)? > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Angle::new(hi)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{mm, sketch};
    use super::super::Dim;
    use super::*;
    use crate::enclosure::Face;
    use crate::sketch::SketchPlane;

    fn s() -> SketchSettings {
        SketchSettings::defaults()
    }

    fn um(v: i64) -> Length {
        Length::from_um(v).unwrap()
    }

    fn nm(v: i64) -> Length {
        Length::new(v).unwrap()
    }

    fn solved(sketch: &mut Sketch) -> usize {
        match sketch.solve(&s()).unwrap() {
            Outcome::Solved { dof, residual, .. } => {
                assert!(residual <= 1e-8);
                dof
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_rectangle_of_40_by_25_with_a_fixed_centre_lands_on_exact_coordinates() {
        let mut k = sketch();
        // drawn crooked and too small on purpose
        let r = k
            .add_rectangle((mm(-18), mm(-11)), (mm(22), mm(14)))
            .unwrap();
        let [p0, p1, p2, _p3] = r.points;
        let diagonal = k.add_line(p0, p2).unwrap();
        k.set_construction(diagonal, true).unwrap();
        let centre = k.add_point(mm(1), mm(1)).unwrap();
        k.add_constraint(Constraint::Midpoint {
            point: centre,
            line: diagonal,
        })
        .unwrap();
        k.add_constraint(Constraint::Fixed {
            point: centre,
            x: mm(0),
            y: mm(0),
        })
        .unwrap();
        // 8 + 2 unknowns and 4 + 2 + 2 constraints: two dimensions are missing
        assert_eq!(solved(&mut k), 2);
        k.add_constraint(Constraint::DistanceX {
            a: p0,
            b: p1,
            dim: Dim::fixed(mm(40)),
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceY {
            a: p1,
            b: p2,
            dim: Dim::fixed(mm(25)),
        })
        .unwrap();
        let outcome = k.solve(&s()).unwrap();
        assert!(outcome.is_fully_constrained(), "{outcome:?}");
        assert_eq!(k.point(r.points[0]).unwrap(), (mm(-20), nm(-12_500_000)));
        assert_eq!(k.point(r.points[1]).unwrap(), (mm(20), nm(-12_500_000)));
        assert_eq!(k.point(r.points[2]).unwrap(), (mm(20), nm(12_500_000)));
        assert_eq!(k.point(r.points[3]).unwrap(), (mm(-20), nm(12_500_000)));
        assert_eq!(k.point(centre).unwrap(), (mm(0), mm(0)));
    }

    #[test]
    fn a_solution_that_leaves_a_line_with_no_length_is_not_taken() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(4)).unwrap();
        k.add_line(a, b).unwrap();
        k.add_constraint(Constraint::Coincident(a, b)).unwrap();
        let outcome = k.solve(&s()).unwrap();
        assert!(
            matches!(outcome, Outcome::NotConverged { .. }),
            "{outcome:?}"
        );
        // and the drawing stays as it was
        assert_eq!(k.point(b).unwrap(), (mm(10), mm(4)));
    }

    #[test]
    fn a_circle_tangent_to_two_lines_has_its_centre_at_the_radius_from_both() {
        let mut k = sketch();
        let o = k.add_point(mm(0), mm(0)).unwrap();
        let ex = k.add_point(mm(100), mm(0)).unwrap();
        let ey = k.add_point(mm(0), mm(100)).unwrap();
        let lx = k.add_line(o, ex).unwrap();
        let ly = k.add_line(o, ey).unwrap();
        for p in [o, ex, ey] {
            k.fix_point(p).unwrap();
        }
        let c = k.add_point(mm(12), mm(9)).unwrap();
        let circle = k.add_circle(c, mm(7)).unwrap();
        k.add_constraint(Constraint::Tangent(lx, circle)).unwrap();
        k.add_constraint(Constraint::Tangent(circle, ly)).unwrap();
        // the radius is free: one degree of freedom (the circle grows along the diagonal)
        assert_eq!(solved(&mut k), 1);
        let radius_dimension = k
            .add_constraint(Constraint::Radius {
                round: circle,
                dim: Dim::fixed(mm(10)),
            })
            .unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(c).unwrap(), (mm(10), mm(10)));
        assert_eq!(
            k.element(circle),
            Some(&Element::Circle {
                center: c,
                radius: mm(10)
            })
        );
        // a diameter of 30 instead: the centre moves to 15, 15
        k.remove_constraint(radius_dimension).unwrap();
        k.add_constraint(Constraint::Diameter {
            round: circle,
            dim: Dim::fixed(mm(30)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(c).unwrap(), (mm(15), mm(15)));
    }

    #[test]
    fn two_circles_touch_from_outside_or_from_inside_as_they_start() {
        let mut k = sketch();
        let c1 = k.add_point(mm(0), mm(0)).unwrap();
        let c2 = k.add_point(mm(17), mm(0)).unwrap();
        let a = k.add_circle(c1, mm(10)).unwrap();
        let b = k.add_circle(c2, mm(5)).unwrap();
        k.fix_point(c1).unwrap();
        k.add_constraint(Constraint::HorizontalPoints(c1, c2))
            .unwrap();
        k.add_constraint(Constraint::Radius {
            round: a,
            dim: Dim::fixed(mm(10)),
        })
        .unwrap();
        k.add_constraint(Constraint::Radius {
            round: b,
            dim: Dim::fixed(mm(5)),
        })
        .unwrap();
        let t = k.add_constraint(Constraint::Tangent(a, b)).unwrap();
        // 17 is nearer to 10 + 5 = 15 than to 10 - 5 = 5: outside
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(c2).unwrap(), (mm(15), mm(0)));
        // started inside, it stays inside: the small circle at 6 touches the big one at 5
        k.remove_constraint(t).unwrap();
        k.move_point(c2, mm(6), mm(0)).unwrap();
        k.add_constraint(Constraint::Tangent(a, b)).unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(c2).unwrap(), (mm(5), mm(0)));
    }

    #[test]
    fn an_angle_a_length_and_a_perpendicular_give_exact_points() {
        let mut k = sketch();
        let o = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(10), mm(0)).unwrap();
        let b = k.add_point(mm(9), mm(4)).unwrap();
        let l0 = k.add_line(o, e).unwrap();
        let l1 = k.add_line(o, b).unwrap();
        k.fix_point(o).unwrap();
        k.fix_point(e).unwrap();
        k.add_constraint(Constraint::LineLength {
            line: l1,
            dim: Dim::fixed(mm(10)),
        })
        .unwrap();
        k.add_constraint(Constraint::AngleBetween {
            a: l0,
            b: l1,
            dim: Dim::fixed(Angle::from_deg(30).unwrap()),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        // 10 cos 30 = 8.660254037844386, 10 sin 30 = 5
        assert_eq!(k.point(b).unwrap(), (nm(8_660_254), mm(5)));
        // the measured angle goes back to 30 degrees, within a thousandth of a degree
        let measured = k.measured_angle(l0, l1).unwrap();
        assert!(
            (measured.get() - 30_000_000_000).abs() < 1_000_000,
            "{measured:?}"
        );

        // perpendicular: the second line stands on the first
        let mut p = sketch();
        let o = p.add_point(mm(0), mm(0)).unwrap();
        let e = p.add_point(mm(10), mm(0)).unwrap();
        let c = p.add_point(mm(1), mm(6)).unwrap();
        let l0 = p.add_line(o, e).unwrap();
        let l1 = p.add_line(o, c).unwrap();
        p.fix_point(o).unwrap();
        p.fix_point(e).unwrap();
        p.add_constraint(Constraint::Perpendicular(l0, l1)).unwrap();
        p.add_constraint(Constraint::LineLength {
            line: l1,
            dim: Dim::fixed(mm(7)),
        })
        .unwrap();
        assert_eq!(solved(&mut p), 0);
        assert_eq!(p.point(c).unwrap(), (mm(0), mm(7)));
    }

    #[test]
    fn parallel_equal_and_symmetry_hold() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(2)).unwrap();
        let c = k.add_point(mm(0), mm(5)).unwrap();
        let d = k.add_point(mm(7), mm(9)).unwrap();
        let l1 = k.add_line(a, b).unwrap();
        let l2 = k.add_line(c, d).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.fix_point(c).unwrap();
        k.add_constraint(Constraint::Parallel(l1, l2)).unwrap();
        k.add_constraint(Constraint::Equal(l1, l2)).unwrap();
        // the second line is as long as the first (sqrt(104)) and parallel: d = c + (10, 2)
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(d).unwrap(), (mm(10), mm(7)));

        // symmetry through a point and across a line
        let mut m = sketch();
        let p = m.add_point(mm(4), mm(3)).unwrap();
        let q = m.add_point(mm(15), mm(2)).unwrap();
        let o = m.add_point(mm(10), mm(0)).unwrap();
        let top = m.add_point(mm(10), mm(20)).unwrap();
        let axis = m.add_line(o, top).unwrap();
        m.fix_point(p).unwrap();
        m.fix_point(o).unwrap();
        m.fix_point(top).unwrap();
        m.add_constraint(Constraint::SymmetricLine { a: p, b: q, axis })
            .unwrap();
        assert_eq!(solved(&mut m), 0);
        assert_eq!(m.point(q).unwrap(), (mm(16), mm(3)));

        let mut n = sketch();
        let p = n.add_point(mm(1), mm(2)).unwrap();
        let q = n.add_point(mm(0), mm(0)).unwrap();
        let c = n.add_point(mm(5), mm(5)).unwrap();
        n.fix_point(p).unwrap();
        n.fix_point(c).unwrap();
        n.add_constraint(Constraint::SymmetricPoint {
            a: p,
            b: q,
            center: c,
        })
        .unwrap();
        assert_eq!(solved(&mut n), 0);
        assert_eq!(n.point(q).unwrap(), (mm(9), mm(8)));
    }

    #[test]
    fn two_lines_and_two_circles_are_mirror_images_across_a_line() {
        // the axis is the vertical line at x = 10 mm
        let mut k = sketch();
        let o = k.add_point(mm(10), mm(0)).unwrap();
        let top = k.add_point(mm(10), mm(20)).unwrap();
        let axis = k.add_line(o, top).unwrap();
        k.fix_point(o).unwrap();
        k.fix_point(top).unwrap();
        let p1 = k.add_point(mm(4), mm(3)).unwrap();
        let p2 = k.add_point(mm(6), mm(8)).unwrap();
        let q1 = k.add_point(mm(15), mm(2)).unwrap();
        let q2 = k.add_point(mm(13), mm(9)).unwrap();
        let first = k.add_line(p1, p2).unwrap();
        let second = k.add_line(q1, q2).unwrap();
        k.fix_point(p1).unwrap();
        k.fix_point(p2).unwrap();
        k.add_constraint(Constraint::SymmetricLines {
            a: first,
            b: second,
            axis,
        })
        .unwrap();
        // the start goes to the start and the end to the end: 4 -> 16, 6 -> 14
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(q1).unwrap(), (mm(16), mm(3)));
        assert_eq!(k.point(q2).unwrap(), (mm(14), mm(8)));

        // two circles: the centre is the mirror image and the radius is the same
        let mut m = sketch();
        let o = m.add_point(mm(10), mm(0)).unwrap();
        let top = m.add_point(mm(10), mm(20)).unwrap();
        let axis = m.add_line(o, top).unwrap();
        m.fix_point(o).unwrap();
        m.fix_point(top).unwrap();
        let c1 = m.add_point(mm(4), mm(3)).unwrap();
        let c2 = m.add_point(mm(15), mm(2)).unwrap();
        let r1 = m.add_circle(c1, mm(2)).unwrap();
        let r2 = m.add_circle(c2, mm(7)).unwrap();
        m.fix_point(c1).unwrap();
        m.add_constraint(Constraint::Radius {
            round: r1,
            dim: Dim::fixed(mm(2)),
        })
        .unwrap();
        m.add_constraint(Constraint::SymmetricCircles { a: r1, b: r2, axis })
            .unwrap();
        assert_eq!(solved(&mut m), 0);
        assert_eq!(m.point(c2).unwrap(), (mm(16), mm(3)));
        let near = |a: Length, b: Length| (a.get() - b.get()).abs() < 1_000;
        match m.element(r2) {
            Some(Element::Circle { radius, .. }) => assert!(near(*radius, mm(2))),
            other => panic!("{other:?}"),
        }

        // an arc is a circle for the symmetry, and a tilted axis works too: across y = x the
        // centre (2, 5) goes to (5, 2)
        let mut n = sketch();
        let a0 = n.add_point(mm(0), mm(0)).unwrap();
        let a1 = n.add_point(mm(10), mm(10)).unwrap();
        let diagonal = n.add_line(a0, a1).unwrap();
        n.fix_point(a0).unwrap();
        n.fix_point(a1).unwrap();
        let c = n.add_point(mm(2), mm(5)).unwrap();
        let circle = n.add_circle(c, mm(1)).unwrap();
        n.fix_point(c).unwrap();
        let e = n.add_point(mm(9), mm(1)).unwrap();
        let s = n.add_point(mm(6), mm(2)).unwrap();
        let f = n.add_point(mm(5), mm(3)).unwrap();
        let arc = n.add_arc(e, s, f).unwrap();
        n.add_constraint(Constraint::SymmetricCircles {
            a: circle,
            b: arc,
            axis: diagonal,
        })
        .unwrap();
        solved(&mut n);
        let (x, y) = n.point(e).unwrap();
        assert!((x.get() - 5_000_000).abs() < 1_000 && (y.get() - 2_000_000).abs() < 1_000);

        // the same pair twice is redundant, and the wrong kinds are refused
        let mut r = sketch();
        let o = r.add_point(mm(0), mm(0)).unwrap();
        let t = r.add_point(mm(0), mm(5)).unwrap();
        let axis = r.add_line(o, t).unwrap();
        let c = r.add_point(mm(5), mm(5)).unwrap();
        let circle = r.add_circle(c, mm(1)).unwrap();
        let l = r.add_line(o, c).unwrap();
        for bad in [
            Constraint::SymmetricLines { a: l, b: l, axis },
            Constraint::SymmetricLines {
                a: l,
                b: axis,
                axis,
            },
            Constraint::SymmetricLines {
                a: l,
                b: circle,
                axis,
            },
            Constraint::SymmetricCircles {
                a: circle,
                b: l,
                axis,
            },
            Constraint::SymmetricCircles {
                a: circle,
                b: circle,
                axis,
            },
            Constraint::SymmetricCircles {
                a: circle,
                b: circle,
                axis: c,
            },
        ] {
            assert_eq!(r.add_constraint(bad).unwrap_err().code(), "PHOENIX-CAD-032");
        }
    }

    #[test]
    fn a_point_on_a_line_a_circle_and_the_circle_of_an_arc() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(10)).unwrap();
        let line = k.add_line(a, b).unwrap();
        let p = k.add_point(mm(3), mm(4)).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.add_constraint(Constraint::PointOnObject {
            point: p,
            object: line,
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceX {
            a,
            b: p,
            dim: Dim::fixed(mm(6)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(p).unwrap(), (mm(6), mm(6)));

        // an arc around the origin from (5, 0): its end is kept 5 from the centre
        let mut m = sketch();
        let c = m.add_point(mm(0), mm(0)).unwrap();
        let st = m.add_point(mm(5), mm(0)).unwrap();
        let en = m.add_point(mm(1), mm(4)).unwrap();
        let arc = m.add_arc(c, st, en).unwrap();
        m.fix_point(c).unwrap();
        m.fix_point(st).unwrap();
        // free end: only its distance is set, so it can turn (one degree of freedom)
        assert_eq!(solved(&mut m), 1);
        m.add_constraint(Constraint::DistanceY {
            a: c,
            b: en,
            dim: Dim::fixed(mm(3)),
        })
        .unwrap();
        assert_eq!(solved(&mut m), 0);
        assert_eq!(m.point(en).unwrap(), (mm(4), mm(3)));
        let q = m.add_point(mm(0), mm(4)).unwrap();
        m.add_constraint(Constraint::PointOnObject {
            point: q,
            object: arc,
        })
        .unwrap();
        m.add_constraint(Constraint::VerticalPoints(c, q)).unwrap();
        assert_eq!(solved(&mut m), 0);
        assert_eq!(m.point(q).unwrap(), (mm(0), mm(5)));
    }

    #[test]
    fn three_points_are_put_on_one_line() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(5)).unwrap();
        let c = k.add_point(mm(20), mm(3)).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.add_constraint(Constraint::CollinearPoints(a, b, c))
            .unwrap();
        // the third point is free along the line and off it: one row, so one degree less
        assert_eq!(solved(&mut k), 1);
        let (cx, cy) = k.point(c).unwrap();
        // it lies on the line y = x / 2 through the other two, within a nanometre
        let off = (cy.get() * 2 - cx.get()).abs();
        assert!(off <= 4, "{off}");
        // a point that already is on the line stays where it is
        let mut m = sketch();
        let p = m.add_point(mm(0), mm(0)).unwrap();
        let q = m.add_point(mm(4), mm(4)).unwrap();
        let r = m.add_point(mm(9), mm(9)).unwrap();
        m.add_constraint(Constraint::CollinearPoints(p, q, r))
            .unwrap();
        solved(&mut m);
        assert_eq!(m.point(r).unwrap(), (mm(9), mm(9)));
    }

    #[test]
    fn two_pairs_of_points_are_the_same_distance_apart() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(3), mm(4)).unwrap();
        let c = k.add_point(mm(10), mm(0)).unwrap();
        let d = k.add_point(mm(10), mm(2)).unwrap();
        for p in [a, b, c] {
            k.fix_point(p).unwrap();
        }
        k.add_constraint(Constraint::EqualDistance { a, b, c, d })
            .unwrap();
        assert_eq!(solved(&mut k), 1);
        let (dx, dy) = k.point(d).unwrap();
        let (cx, cy) = k.point(c).unwrap();
        let (ex, ey) = ((dx.get() - cx.get()) as f64, (dy.get() - cy.get()) as f64);
        let span = (ex * ex + ey * ey).sqrt();
        assert!((span - 5e6).abs() < 50.0, "{span}");
        // with a dimension on the second pair the first one follows it
        let mut m = sketch();
        let a = m.add_point(mm(0), mm(0)).unwrap();
        let b = m.add_point(mm(7), mm(0)).unwrap();
        let c = m.add_point(mm(0), mm(5)).unwrap();
        let d = m.add_point(mm(3), mm(5)).unwrap();
        m.fix_point(a).unwrap();
        m.fix_point(c).unwrap();
        m.add_constraint(Constraint::HorizontalPoints(a, b))
            .unwrap();
        m.add_constraint(Constraint::HorizontalPoints(c, d))
            .unwrap();
        m.add_constraint(Constraint::Distance {
            a: c,
            b: d,
            dim: Dim::fixed(mm(4)),
        })
        .unwrap();
        m.add_constraint(Constraint::EqualDistance { a, b, c, d })
            .unwrap();
        assert_eq!(solved(&mut m), 0);
        assert_eq!(m.point(b).unwrap(), (mm(4), mm(0)));
    }

    #[test]
    fn a_point_is_put_as_far_from_two_points_as_from_the_other() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(0)).unwrap();
        let p = k.add_point(mm(3), mm(4)).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.add_constraint(Constraint::Equidistant { point: p, a, b })
            .unwrap();
        // the point may slide along the perpendicular bisector: one degree of freedom left
        assert_eq!(solved(&mut k), 1);
        let (px, _) = k.point(p).unwrap();
        assert!((px.get() - 5_000_000).abs() <= 4, "{}", px.get());
        // with a height given it is the apex of an isosceles triangle
        let mut m = sketch();
        let a = m.add_point(mm(0), mm(0)).unwrap();
        let b = m.add_point(mm(8), mm(0)).unwrap();
        let p = m.add_point(mm(3), mm(2)).unwrap();
        m.fix_point(a).unwrap();
        m.fix_point(b).unwrap();
        m.add_constraint(Constraint::Equidistant { point: p, a, b })
            .unwrap();
        m.add_constraint(Constraint::Distance {
            a: p,
            b: a,
            dim: Dim::fixed(mm(5)),
        })
        .unwrap();
        assert_eq!(solved(&mut m), 0);
        let (px, py) = m.point(p).unwrap();
        assert!((px.get() - 4_000_000).abs() <= 4, "{}", px.get());
        assert!((py.get() - 3_000_000).abs() <= 4, "{}", py.get());
    }

    #[test]
    fn two_pairs_of_lines_make_the_same_angle() {
        let mut k = sketch();
        let p0 = k.add_point(mm(0), mm(0)).unwrap();
        let p1 = k.add_point(mm(10), mm(0)).unwrap();
        let p2 = k.add_point(mm(10), mm(10)).unwrap();
        let p3 = k.add_point(mm(0), mm(20)).unwrap();
        let p4 = k.add_point(mm(10), mm(20)).unwrap();
        let p5 = k.add_point(mm(12), mm(29)).unwrap();
        for p in [p0, p1, p2, p3, p4] {
            k.fix_point(p).unwrap();
        }
        let l1 = k.add_line(p0, p1).unwrap();
        let l2 = k.add_line(p0, p2).unwrap();
        let l3 = k.add_line(p3, p4).unwrap();
        let l4 = k.add_line(p3, p5).unwrap();
        k.add_constraint(Constraint::EqualAngle {
            a: l1,
            b: l2,
            c: l3,
            d: l4,
        })
        .unwrap();
        // the end of the last line slides along a ray at 45 degrees: one degree of freedom
        assert_eq!(solved(&mut k), 1);
        let (x, y) = k.point(p5).unwrap();
        let off = (y.get() - 20_000_000 - x.get()).abs();
        assert!(off <= 20, "{off}");
        assert!(x.get() > 0);
        // a pair of equal angles that already are equal changes nothing
        let mut m = sketch();
        let a = m.add_point(mm(0), mm(0)).unwrap();
        let b = m.add_point(mm(4), mm(0)).unwrap();
        let c = m.add_point(mm(0), mm(3)).unwrap();
        let e = m.add_point(mm(10), mm(0)).unwrap();
        let f = m.add_point(mm(14), mm(0)).unwrap();
        let g = m.add_point(mm(10), mm(3)).unwrap();
        let (la, lb) = (m.add_line(a, b).unwrap(), m.add_line(a, c).unwrap());
        let (lc, ld) = (m.add_line(e, f).unwrap(), m.add_line(e, g).unwrap());
        m.add_constraint(Constraint::EqualAngle {
            a: la,
            b: lb,
            c: lc,
            d: ld,
        })
        .unwrap();
        solved(&mut m);
        assert_eq!(m.point(g).unwrap(), (mm(10), mm(3)));
        assert_eq!(m.point(c).unwrap(), (mm(0), mm(3)));
    }

    /// The next number of a fixed sequence (xorshift), so that a failure can be repeated.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    /// A whole number of millimetres from `-range` to `range`.
    fn pick(state: &mut u64, range: i64) -> i64 {
        (next(state) % (2 * range as u64 + 1)) as i64 - range
    }

    fn distance(k: &Sketch, a: ElementId, b: ElementId) -> f64 {
        let (ax, ay) = k.point(a).unwrap();
        let (bx, by) = k.point(b).unwrap();
        let (dx, dy) = ((ax.get() - bx.get()) as f64, (ay.get() - by.get()) as f64);
        (dx * dx + dy * dy).sqrt()
    }

    #[test]
    fn a_point_is_equidistant_from_two_others_for_random_positions_with_a_fixed_seed() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let (mut tried, mut held) = (0, 0);
        while tried < 300 {
            let (ax, ay) = (pick(&mut state, 60), pick(&mut state, 60));
            let (bx, by) = (pick(&mut state, 60), pick(&mut state, 60));
            let (px, py) = (pick(&mut state, 60), pick(&mut state, 60));
            // two ends that are at least 4 mm apart and a point that is on neither
            if (ax - bx).abs() + (ay - by).abs() < 4
                || (px - ax).abs() + (py - ay).abs() < 2
                || (px - bx).abs() + (py - by).abs() < 2
            {
                continue;
            }
            tried += 1;
            let mut k = sketch();
            let a = k.add_point(mm(ax), mm(ay)).unwrap();
            let b = k.add_point(mm(bx), mm(by)).unwrap();
            let p = k.add_point(mm(px), mm(py)).unwrap();
            k.fix_point(a).unwrap();
            k.fix_point(b).unwrap();
            k.add_constraint(Constraint::Equidistant { point: p, a, b })
                .unwrap();
            if let Outcome::Solved { residual, .. } = k.solve(&s()).unwrap() {
                if residual <= 1e-8 {
                    held += 1;
                    let gap = (distance(&k, p, a) - distance(&k, p, b)).abs();
                    assert!(gap <= 50.0, "case {tried}: {gap} nm apart");
                }
            }
        }
        // every case the solver gives a solution for is checked, and it gives one for them all
        assert_eq!(held, tried);
    }

    #[test]
    fn two_pairs_of_lines_make_the_same_angle_for_random_positions_with_a_fixed_seed() {
        let mut state = 0xD1B5_4A32_D192_ED03u64;
        let (mut tried, mut checked) = (0, 0);
        while tried < 200 {
            // the first pair: two lines from one point to two others, not on one line; the second
            // pair from another point to a fourth and to a free end
            let q: Vec<(i64, i64)> = (0..5)
                .map(|_| (pick(&mut state, 40), pick(&mut state, 40)))
                .collect();
            let free = (pick(&mut state, 40), pick(&mut state, 40));
            let long = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() >= 8;
            let cross = |o: (i64, i64), a: (i64, i64), b: (i64, i64)| {
                (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
            };
            if !(long(q[0], q[1]) && long(q[0], q[2]) && long(q[3], q[4]) && long(q[3], free))
                || cross(q[0], q[1], q[2]).abs() < 200
                || cross(q[3], q[4], free).abs() < 200
            {
                continue;
            }
            tried += 1;
            let mut k = sketch();
            let ids: Vec<_> = q
                .iter()
                .map(|(x, y)| k.add_point(mm(*x), mm(*y)).unwrap())
                .collect();
            let end = k.add_point(mm(free.0), mm(free.1)).unwrap();
            for id in &ids {
                k.fix_point(*id).unwrap();
            }
            let l1 = k.add_line(ids[0], ids[1]).unwrap();
            let l2 = k.add_line(ids[0], ids[2]).unwrap();
            let l3 = k.add_line(ids[3], ids[4]).unwrap();
            let l4 = k.add_line(ids[3], end).unwrap();
            k.add_constraint(Constraint::EqualAngle {
                a: l1,
                b: l2,
                c: l3,
                d: l4,
            })
            .unwrap();
            let Outcome::Solved { residual, .. } = k.solve(&s()).unwrap() else {
                continue;
            };
            if residual > 1e-8 || distance(&k, ids[3], end) < 1000.0 {
                continue;
            }
            checked += 1;
            // the direction of a line, from its first to its second point
            let angle = |from: ElementId, to: ElementId| {
                let (fx, fy) = k.point(from).unwrap();
                let (tx, ty) = k.point(to).unwrap();
                ((ty.get() - fy.get()) as f64).atan2((tx.get() - fx.get()) as f64)
            };
            let first = angle(ids[0], ids[2]) - angle(ids[0], ids[1]);
            let second = angle(ids[3], end) - angle(ids[3], ids[4]);
            // the same angle, up to half turns (a line has no direction)
            let turns = (first - second) / std::f64::consts::PI;
            assert!(
                (turns - turns.round()).abs() < 1e-6,
                "case {tried}: {first} against {second}"
            );
        }
        // the solver finds a solution for nearly all of them (a line that collapses to a point is
        // not an angle and is not counted)
        assert!(checked >= 150, "{checked} of {tried}");
    }

    #[test]
    fn two_lines_are_put_in_a_ratio_and_so_are_two_circles() {
        let mut k = sketch();
        let p0 = k.add_point(mm(0), mm(0)).unwrap();
        let p1 = k.add_point(mm(12), mm(0)).unwrap();
        let p2 = k.add_point(mm(0), mm(5)).unwrap();
        let p3 = k.add_point(mm(5), mm(5)).unwrap();
        for p in [p0, p1, p2] {
            k.fix_point(p).unwrap();
        }
        let l1 = k.add_line(p0, p1).unwrap();
        let l2 = k.add_line(p2, p3).unwrap();
        k.add_constraint(Constraint::Horizontal(l2)).unwrap();
        k.add_constraint(Constraint::Proportional {
            a: l1,
            b: l2,
            num: 3,
            den: 2,
        })
        .unwrap();
        // 12 = 3/2 of the second line, which is therefore 8 mm
        assert_eq!(solved(&mut k), 0);
        let (x, y) = k.point(p3).unwrap();
        assert!((x.get() - 8_000_000).abs() <= 4, "{}", x.get());
        assert_eq!(y, mm(5));
        let mut m = sketch();
        let c0 = m.add_point(mm(0), mm(0)).unwrap();
        let c1 = m.add_point(mm(30), mm(0)).unwrap();
        let o1 = m.add_circle(c0, mm(9)).unwrap();
        let o2 = m.add_circle(c1, mm(2)).unwrap();
        m.fix_point(c0).unwrap();
        m.fix_point(c1).unwrap();
        m.add_constraint(Constraint::Radius {
            round: o1,
            dim: Dim::fixed(mm(9)),
        })
        .unwrap();
        m.add_constraint(Constraint::Proportional {
            a: o1,
            b: o2,
            num: 3,
            den: 1,
        })
        .unwrap();
        assert_eq!(solved(&mut m), 0);
        let radius = |m: &Sketch, id: ElementId| match m.element(id) {
            Some(Element::Circle { radius, .. }) => radius.get(),
            other => panic!("{other:?}"),
        };
        assert!(
            (radius(&m, o2) - 3_000_000).abs() <= 4,
            "{}",
            radius(&m, o2)
        );
    }

    #[test]
    fn a_line_halves_the_angle_between_two_others() {
        let mut k = sketch();
        let p0 = k.add_point(mm(0), mm(0)).unwrap();
        let p1 = k.add_point(mm(10), mm(0)).unwrap();
        let p2 = k.add_point(mm(0), mm(10)).unwrap();
        let p3 = k.add_point(mm(7), mm(3)).unwrap();
        for p in [p0, p1, p2] {
            k.fix_point(p).unwrap();
        }
        let a = k.add_line(p0, p1).unwrap();
        let b = k.add_line(p0, p2).unwrap();
        let bis = k.add_line(p0, p3).unwrap();
        k.add_constraint(Constraint::Bisector {
            bisector: bis,
            a,
            b,
        })
        .unwrap();
        // the end of the bisector slides along the diagonal: one degree of freedom
        assert_eq!(solved(&mut k), 1);
        let (x, y) = k.point(p3).unwrap();
        assert!((y.get() - x.get()).abs() <= 20, "{} {}", x.get(), y.get());
        assert!(x.get() > 0);
        // once the length is given it is the diagonal of the square of 5 mm
        k.add_constraint(Constraint::LineLength {
            line: bis,
            dim: Dim::fixed(um(7071)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        let (x, y) = k.point(p3).unwrap();
        assert!((x.get() - 5_000_000).abs() <= 2_000, "{}", x.get());
        assert!((y.get() - 5_000_000).abs() <= 2_000, "{}", y.get());
    }

    #[test]
    fn random_ratios_of_two_lines_hold_with_a_fixed_seed() {
        let mut state = 0x9A71_0016_0B15_EC70u64;
        let mut next = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        for round in 0..60 {
            let (num, den) = (1 + next(4) as u32, 1 + next(4) as u32);
            let first = 10 + next(20) as i64;
            let mut k = sketch();
            let p0 = k.add_point(mm(0), mm(0)).unwrap();
            let p1 = k.add_point(mm(first), mm(0)).unwrap();
            let p2 = k.add_point(mm(0), mm(7)).unwrap();
            let p3 = k.add_point(mm(3), mm(7)).unwrap();
            for p in [p0, p1, p2] {
                k.fix_point(p).unwrap();
            }
            let l1 = k.add_line(p0, p1).unwrap();
            let l2 = k.add_line(p2, p3).unwrap();
            k.add_constraint(Constraint::Horizontal(l2)).unwrap();
            k.add_constraint(Constraint::Proportional {
                a: l1,
                b: l2,
                num,
                den,
            })
            .unwrap();
            assert_eq!(solved(&mut k), 0, "round {round}");
            // first : second = num : den
            let second = k.point(p3).unwrap().0.get() as f64;
            let want = first as f64 * 1e6 * f64::from(den) / f64::from(num);
            assert!(
                (second - want).abs() <= 20.0,
                "round {round}: {second} {want}"
            );
        }
    }

    #[test]
    fn the_midpoint_and_the_diameter_are_exact() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(7), mm(3)).unwrap();
        let line = k.add_line(a, b).unwrap();
        let m = k.add_point(mm(1), mm(1)).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.add_constraint(Constraint::Midpoint { point: m, line })
            .unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(m).unwrap(), (nm(3_500_000), nm(1_500_000)));
    }

    #[test]
    fn degrees_of_freedom_are_counted() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(5), mm(1)).unwrap();
        let line = k.add_line(a, b).unwrap();
        assert_eq!(solved(&mut k), 4);
        k.add_constraint(Constraint::Horizontal(line)).unwrap();
        assert_eq!(solved(&mut k), 3);
        k.fix_point(a).unwrap();
        assert_eq!(solved(&mut k), 1);
        k.add_constraint(Constraint::LineLength {
            line,
            dim: Dim::fixed(mm(5)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        // making the line horizontal moved both ends to the same height and the first end was
        // held there; the length then puts the second end 5 mm to its right
        let (ax, ay) = k.point(a).unwrap();
        assert_eq!(k.point(b).unwrap(), (ax.checked_add(mm(5)).unwrap(), ay));
        assert_eq!(k.degrees_of_freedom(&s()).unwrap(), 0);
        // a rectangle alone: four
        let mut r = sketch();
        r.add_rectangle((mm(0), mm(0)), (mm(3), mm(2))).unwrap();
        assert_eq!(solved(&mut r), 4);
        assert_eq!(r.degrees_of_freedom(&s()).unwrap(), 4);
        // a circle alone: three
        let mut c = sketch();
        let p = c.add_point(mm(0), mm(0)).unwrap();
        c.add_circle(p, mm(1)).unwrap();
        assert_eq!(solved(&mut c), 3);
    }

    #[test]
    fn disabled_constraints_are_ignored_and_a_constraint_can_come_back() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(5), mm(1)).unwrap();
        let line = k.add_line(a, b).unwrap();
        let h = k.add_constraint(Constraint::Horizontal(line)).unwrap();
        k.set_enabled(h, false).unwrap();
        assert_eq!(solved(&mut k), 4);
        assert_eq!(k.point(b).unwrap(), (mm(5), mm(1)));
        k.set_enabled(h, true).unwrap();
        assert_eq!(solved(&mut k), 3);
        assert_eq!(k.point(b).unwrap().1, k.point(a).unwrap().1);
    }

    #[test]
    fn a_repeated_constraint_is_redundant_and_names_the_ones_it_repeats() {
        let mut k = sketch();
        let r = k.add_rectangle((mm(0), mm(0)), (mm(40), mm(25))).unwrap();
        // the top and the bottom are already horizontal: parallel adds nothing
        let extra = k
            .add_constraint(Constraint::Parallel(r.lines[0], r.lines[2]))
            .unwrap();
        let before = k.clone();
        match k.solve(&s()).unwrap() {
            Outcome::OverConstrained {
                redundant,
                conflicting,
            } => {
                assert!(conflicting.is_empty());
                assert!(redundant.contains(&extra), "{redundant:?}");
                // the two horizontals it depends on are named with it (c1 and c3)
                assert_eq!(
                    redundant,
                    vec![ConstraintId(1), ConstraintId(3), extra],
                    "{redundant:?}"
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(k, before);
        let err = k.solve(&s()).unwrap().into_result().unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-033");
        assert!(err.to_string().contains("redundant: c1 c3 c5"), "{err}");
    }

    #[test]
    fn two_lengths_for_one_line_are_in_conflict_and_nothing_moves() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(30), mm(0)).unwrap();
        let line = k.add_line(a, b).unwrap();
        k.fix_point(a).unwrap();
        k.add_constraint(Constraint::Horizontal(line)).unwrap();
        let c1 = k
            .add_constraint(Constraint::DistanceX {
                a,
                b,
                dim: Dim::fixed(mm(40)),
            })
            .unwrap();
        let c2 = k
            .add_constraint(Constraint::LineLength {
                line,
                dim: Dim::fixed(mm(41)),
            })
            .unwrap();
        let before = k.clone();
        match k.solve(&s()).unwrap() {
            Outcome::OverConstrained {
                redundant,
                conflicting,
            } => {
                assert!(redundant.is_empty());
                assert_eq!(conflicting, vec![c1, c2]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(k, before);
        let err = k.solve(&s()).unwrap().into_result().unwrap_err();
        assert!(err.to_string().contains("in conflict: c3 c4"), "{err}");
    }

    #[test]
    fn a_triangle_that_cannot_close_does_not_converge_or_is_in_conflict_but_never_changes() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(0)).unwrap();
        let c = k.add_point(mm(5), mm(5)).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        // 3 + 4 < 10: no point is at 3 from one end and 4 from the other
        for (p, d) in [(a, 3), (b, 4)] {
            k.add_constraint(Constraint::Distance {
                a: p,
                b: c,
                dim: Dim::fixed(mm(d)),
            })
            .unwrap();
        }
        let before = k.clone();
        let outcome = k.solve(&s()).unwrap();
        assert!(
            matches!(
                outcome,
                Outcome::NotConverged { .. } | Outcome::OverConstrained { .. }
            ),
            "{outcome:?}"
        );
        assert_eq!(k, before);
    }

    #[test]
    fn running_out_of_steps_is_reported_with_the_settings_that_ask_for_few() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(1), mm(1)).unwrap();
        k.fix_point(a).unwrap();
        k.add_constraint(Constraint::Distance {
            a,
            b,
            dim: Dim::fixed(mm(30)),
        })
        .unwrap();
        // a step is at most a thousandth of a millimetre and only one step is allowed
        let tight =
            SketchSettings::with_user_config("[sketch]\nmax_iterations = 1\nmax_step = 0.001\n")
                .unwrap();
        let before = k.clone();
        match k.solve(&tight).unwrap() {
            Outcome::NotConverged { iterations, .. } => assert_eq!(iterations, 1),
            other => panic!("{other:?}"),
        }
        assert_eq!(k, before);
        let err = k.solve(&tight).unwrap().into_result().unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-034");
        // with the shipped settings it is solved
        assert_eq!(solved(&mut k), 1);
    }

    #[test]
    fn the_same_sketch_is_solved_to_the_same_bits_every_time() {
        let build = || {
            let mut k = sketch();
            let r = k
                .add_rectangle((mm(-18), mm(-11)), (mm(22), mm(14)))
                .unwrap();
            let [p0, p1, p2, _] = r.points;
            let o = k.add_point(mm(3), mm(3)).unwrap();
            let circle = k.add_circle(o, um(4_321)).unwrap();
            k.add_constraint(Constraint::Tangent(r.lines[0], circle))
                .unwrap();
            k.add_constraint(Constraint::Tangent(r.lines[3], circle))
                .unwrap();
            k.add_constraint(Constraint::Diameter {
                round: circle,
                dim: Dim::fixed(um(7_777)),
            })
            .unwrap();
            k.fix_point(p0).unwrap();
            k.add_constraint(Constraint::Distance {
                a: p0,
                b: p2,
                dim: Dim::fixed(um(50_000)),
            })
            .unwrap();
            k.add_constraint(Constraint::DistanceX {
                a: p0,
                b: p1,
                dim: Dim::fixed(um(31_415)),
            })
            .unwrap();
            k
        };
        let mut a = build();
        let mut b = build();
        let oa = a.solve(&s()).unwrap();
        let ob = b.solve(&s()).unwrap();
        assert_eq!(oa, ob);
        assert_eq!(a, b);
        match oa {
            Outcome::Solved {
                residual,
                iterations,
                ..
            } => {
                // the bits of the residual are the same too
                match ob {
                    Outcome::Solved {
                        residual: r2,
                        iterations: i2,
                        ..
                    } => {
                        assert_eq!(residual.to_bits(), r2.to_bits());
                        assert_eq!(iterations, i2);
                    }
                    other => panic!("{other:?}"),
                }
            }
            other => panic!("{other:?}"),
        }
        // solving a solved sketch changes nothing
        let again = a.clone();
        a.solve(&s()).unwrap();
        assert_eq!(a, again);
    }

    #[test]
    fn a_sketch_beyond_the_limits_of_the_settings_is_refused() {
        let mut k = Sketch::new("big", SketchPlane::on_face(Face::Front)).unwrap();
        for i in 0..3 {
            k.add_point(mm(i), mm(0)).unwrap();
        }
        let small = SketchSettings::with_user_config("[sketch]\nmax_elements = 2\n").unwrap();
        let err = k.solve(&small).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-007");
        assert!(k.degrees_of_freedom(&small).is_err());
    }

    #[test]
    fn an_empty_sketch_is_solved_with_nothing_free() {
        let mut k = sketch();
        assert_eq!(solved(&mut k), 0);
    }

    #[test]
    fn two_collinear_lines_end_on_one_line() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(0)).unwrap();
        let c = k.add_point(mm(20), mm(3)).unwrap();
        let d = k.add_point(mm(35), mm(2)).unwrap();
        let la = k.add_line(a, b).unwrap();
        let lb = k.add_line(c, d).unwrap();
        k.fix_point(a).unwrap();
        k.fix_point(b).unwrap();
        k.add_constraint(Constraint::Collinear(la, lb)).unwrap();
        k.add_constraint(Constraint::DistanceX {
            a,
            b: c,
            dim: Dim::fixed(mm(20)),
        })
        .unwrap();
        // the second line still slides along the first: 8 unknowns, 4 + 2 + 1 conditions
        assert_eq!(solved(&mut k), 1);
        k.add_constraint(Constraint::DistanceX {
            a: c,
            b: d,
            dim: Dim::fixed(mm(15)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(c).unwrap(), (mm(20), mm(0)));
        assert_eq!(k.point(d).unwrap(), (mm(35), mm(0)));
    }

    #[test]
    fn a_point_keeps_its_side_of_the_line_at_the_distance_given() {
        for (start, end) in [(-3, -5), (3, 5)] {
            let mut k = sketch();
            let a = k.add_point(mm(0), mm(0)).unwrap();
            let b = k.add_point(mm(10), mm(0)).unwrap();
            let line = k.add_line(a, b).unwrap();
            k.fix_point(a).unwrap();
            k.fix_point(b).unwrap();
            let p = k.add_point(mm(4), mm(start)).unwrap();
            k.add_constraint(Constraint::PointLineDistance {
                point: p,
                line,
                dim: Dim::fixed(mm(5)),
            })
            .unwrap();
            // the point can still slide along a parallel to the line
            assert_eq!(solved(&mut k), 1);
            k.add_constraint(Constraint::DistanceX {
                a,
                b: p,
                dim: Dim::fixed(mm(4)),
            })
            .unwrap();
            assert_eq!(solved(&mut k), 0);
            assert_eq!(k.point(p).unwrap(), (mm(4), mm(end)));
        }
    }

    #[test]
    fn a_line_takes_the_angle_to_the_first_axis() {
        let mut k = sketch();
        let o = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(10), mm(1)).unwrap();
        let line = k.add_line(o, e).unwrap();
        k.fix_point(o).unwrap();
        k.add_constraint(Constraint::LineLength {
            line,
            dim: Dim::fixed(mm(10)),
        })
        .unwrap();
        let angle = k
            .add_constraint(Constraint::LineAngle {
                line,
                dim: Dim::fixed(Angle::from_deg(30).unwrap()),
            })
            .unwrap();
        assert_eq!(solved(&mut k), 0);
        // 10 cos 30 = 8.660254037844386, 10 sin 30 = 5
        assert_eq!(k.point(e).unwrap(), (nm(8_660_254), mm(5)));
        let measured = k.measured_line_angle(line).unwrap();
        assert!(
            (measured.get() - 30_000_000_000).abs() < 1_000_000,
            "{measured:?}"
        );
        // 120 degrees: up and to the left
        k.remove_constraint(angle).unwrap();
        k.add_constraint(Constraint::LineAngle {
            line,
            dim: Dim::fixed(Angle::from_deg(120).unwrap()),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        let (x, y) = k.point(e).unwrap();
        assert!((x.get() + 5_000_000).abs() < 2, "{x:?}");
        assert!((y.get() - 8_660_254).abs() < 2, "{y:?}");
        // only lines have an angle to the axis
        assert!(k.measured_line_angle(o).is_err());
    }

    #[test]
    fn collinear_lines_that_already_are_add_nothing_when_repeated() {
        let mut k = sketch();
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(10), mm(0)).unwrap();
        let c = k.add_point(mm(20), mm(0)).unwrap();
        let d = k.add_point(mm(30), mm(0)).unwrap();
        let la = k.add_line(a, b).unwrap();
        let lb = k.add_line(c, d).unwrap();
        k.add_constraint(Constraint::Collinear(la, lb)).unwrap();
        k.add_constraint(Constraint::Parallel(la, lb)).unwrap();
        match k.solve(&s()).unwrap() {
            Outcome::OverConstrained { redundant, .. } => {
                // the second constraint is the repeated one, listed with the first
                assert!(redundant.contains(&ConstraintId(2)), "{redundant:?}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_circle_and_an_arc_with_one_centre_share_it() {
        let mut k = sketch();
        let c1 = k.add_point(mm(5), mm(5)).unwrap();
        let c2 = k.add_point(mm(9), mm(1)).unwrap();
        let circle = k.add_circle(c1, mm(3)).unwrap();
        let start = k.add_point(mm(12), mm(1)).unwrap();
        let end = k.add_point(mm(9), mm(4)).unwrap();
        let arc = k.add_arc(c2, start, end).unwrap();
        k.fix_point(c1).unwrap();
        k.add_constraint(Constraint::Concentric(circle, arc))
            .unwrap();
        solved(&mut k);
        assert_eq!(k.point(c2).unwrap(), (mm(5), mm(5)));
        // the circle keeps its radius and the arc keeps its own: only a line cannot have a centre
        assert_eq!(
            k.add_constraint(Constraint::Concentric(circle, circle))
                .unwrap_err()
                .code(),
            "PHOENIX-CAD-032"
        );
        let a = k.add_point(mm(0), mm(0)).unwrap();
        let b = k.add_point(mm(1), mm(0)).unwrap();
        let line = k.add_line(a, b).unwrap();
        assert_eq!(
            k.add_constraint(Constraint::Concentric(circle, line))
                .unwrap_err()
                .code(),
            "PHOENIX-CAD-032"
        );
    }

    #[test]
    fn a_point_on_an_ellipse_lands_on_it_and_the_second_semi_axis_follows_a_point() {
        let mut k = sketch();
        let c = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(5), mm(0)).unwrap();
        let ellipse = k.add_ellipse(c, e, um(2500)).unwrap();
        let p = k.add_point(mm(3), mm(2)).unwrap();
        k.fix_point(c).unwrap();
        k.fix_point(e).unwrap();
        k.add_constraint(Constraint::PointOnObject {
            point: p,
            object: ellipse,
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceX {
            a: c,
            b: p,
            dim: Dim::fixed(mm(4)),
        })
        .unwrap();
        // the point on the ellipse at x = 4 is free to move up or down with the semi-axis: one degree
        assert_eq!(solved(&mut k), 1);
        k.add_constraint(Constraint::DistanceY {
            a: c,
            b: p,
            dim: Dim::fixed(um(1800)),
        })
        .unwrap();
        // x = 4 and y = 1.8 on an ellipse of semi-axis 5 give the other one as 3: 16/25 + 3.24/9 = 1
        assert_eq!(solved(&mut k), 0);
        assert_eq!(k.point(p).unwrap(), (mm(4), um(1800)));
        match k.element(ellipse) {
            Some(Element::Ellipse { semi_minor, .. }) => {
                assert!(
                    (semi_minor.get() - mm(3).get()).abs() <= 2,
                    "{semi_minor:?}"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_ellipse_turns_with_the_end_of_its_first_semi_axis() {
        // the first semi-axis is held to 45 degrees by the end point; the point on the ellipse is
        // on x^2/a^2 + y^2/b^2 = 1 in the axes of the ellipse, with the second semi-axis the
        // solver left (it is free)
        let mut k = sketch();
        let c = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(4), mm(4)).unwrap();
        let ellipse = k.add_ellipse(c, e, mm(2)).unwrap();
        let p = k.add_point(mm(-1), mm(2)).unwrap();
        k.fix_point(c).unwrap();
        k.fix_point(e).unwrap();
        k.add_constraint(Constraint::PointOnObject {
            point: p,
            object: ellipse,
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceX {
            a: c,
            b: p,
            dim: Dim::fixed(um(-1414)),
        })
        .unwrap();
        solved(&mut k);
        let (x, y) = k.point(p).unwrap();
        // the same point taken into the axes of the ellipse is on x^2/a^2 + y^2/b^2 = 1
        let (x, y) = (x.get() as f64 / 1e6, y.get() as f64 / 1e6);
        let b = match k.element(ellipse) {
            Some(Element::Ellipse { semi_minor, .. }) => semi_minor.get() as f64 / 1e6,
            other => panic!("{other:?}"),
        };
        let a = 32.0f64.sqrt();
        let (u, v) = ((x + y) / 2.0f64.sqrt(), (y - x) / 2.0f64.sqrt());
        assert!(
            (u * u / (a * a) + v * v / (b * b) - 1.0).abs() < 1e-6,
            "{u} {v}"
        );
    }

    #[test]
    fn a_point_on_a_span_of_a_spline_lands_on_it() {
        let mut k = sketch();
        let controls = [
            k.add_point(mm(0), mm(0)).unwrap(),
            k.add_point(mm(10), mm(10)).unwrap(),
            k.add_point(mm(20), mm(-10)).unwrap(),
            k.add_point(mm(30), mm(0)).unwrap(),
        ];
        let spline = k.add_spline(controls).unwrap();
        for c in controls {
            k.fix_point(c).unwrap();
        }
        let q = k.add_point(mm(12), mm(2)).unwrap();
        k.add_constraint(Constraint::PointOnObject {
            point: q,
            object: spline,
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceX {
            a: controls[0],
            b: q,
            dim: Dim::fixed(mm(12)),
        })
        .unwrap();
        assert_eq!(solved(&mut k), 0);
        // at t = 0.2 the span is at (12, 3.48)
        let (x, y) = k.point(q).unwrap();
        assert_eq!(x, mm(12));
        assert!((y.get() - um(3480).get()).abs() <= 2, "{y:?}");
    }

    #[test]
    fn the_control_points_of_a_spline_move_to_put_a_point_on_it() {
        // a free control point is moved so that the curve passes through a fixed point
        let mut k = sketch();
        let controls = [
            k.add_point(mm(0), mm(0)).unwrap(),
            k.add_point(mm(10), mm(0)).unwrap(),
            k.add_point(mm(20), mm(0)).unwrap(),
            k.add_point(mm(30), mm(0)).unwrap(),
        ];
        let spline = k.add_spline(controls).unwrap();
        let q = k.add_point(mm(15), mm(2)).unwrap();
        for id in [controls[0], controls[2], controls[3], q] {
            k.fix_point(id).unwrap();
        }
        k.add_constraint(Constraint::PointOnObject {
            point: q,
            object: spline,
        })
        .unwrap();
        k.add_constraint(Constraint::DistanceX {
            a: controls[0],
            b: controls[1],
            dim: Dim::fixed(mm(10)),
        })
        .unwrap();
        match k.solve(&s()).unwrap() {
            Outcome::Solved { residual, .. } => assert!(residual <= 1e-8),
            other => panic!("{other:?}"),
        }
        // the curve passes through the point: its signed distance is zero
        let c = controls.map(|id| {
            let (x, y) = k.point(id).unwrap();
            (x.get() as f64 / 1e6, y.get() as f64 / 1e6)
        });
        let d = crate::sketch::curve::spline_signed_distance((15.0, 2.0), &c, 64, 12);
        assert!(d.abs() < 1e-6, "{d}");
        // the free control point went up to lift the curve
        assert!(c[1].1 > 0.0);
    }

    #[test]
    fn an_ellipse_and_a_spline_are_solved_to_the_same_bits_every_time() {
        let build = || {
            let mut k = sketch();
            let c = k.add_point(mm(0), mm(0)).unwrap();
            let e = k.add_point(mm(6), mm(1)).unwrap();
            let ellipse = k.add_ellipse(c, e, mm(2)).unwrap();
            let p = k.add_point(mm(1), mm(3)).unwrap();
            let controls = [
                k.add_point(mm(0), mm(0)).unwrap(),
                k.add_point(mm(8), mm(9)).unwrap(),
                k.add_point(mm(16), mm(-9)).unwrap(),
                k.add_point(mm(24), mm(0)).unwrap(),
            ];
            let spline = k.add_spline(controls).unwrap();
            k.fix_point(c).unwrap();
            k.fix_point(e).unwrap();
            k.add_constraint(Constraint::PointOnObject {
                point: p,
                object: ellipse,
            })
            .unwrap();
            k.add_constraint(Constraint::PointOnObject {
                point: p,
                object: spline,
            })
            .unwrap();
            k
        };
        let (mut a, mut b) = (build(), build());
        let (ra, rb) = (a.solve(&s()).unwrap(), b.solve(&s()).unwrap());
        assert_eq!(ra, rb);
        assert_eq!(a, b);
    }

    #[test]
    fn the_constraints_that_do_not_fit_an_ellipse_or_a_spline_are_refused() {
        let mut k = sketch();
        let c = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(5), mm(0)).unwrap();
        let ellipse = k.add_ellipse(c, e, mm(2)).unwrap();
        let circle = k.add_circle(c, mm(1)).unwrap();
        let controls = [
            k.add_point(mm(0), mm(1)).unwrap(),
            k.add_point(mm(1), mm(2)).unwrap(),
            k.add_point(mm(2), mm(1)).unwrap(),
            k.add_point(mm(3), mm(2)).unwrap(),
        ];
        let spline = k.add_spline(controls).unwrap();
        for bad in [
            Constraint::Tangent(ellipse, spline),
            Constraint::Equal(ellipse, circle),
            Constraint::Equal(spline, ellipse),
            Constraint::Concentric(spline, circle),
        ] {
            assert_eq!(k.add_constraint(bad).unwrap_err().code(), "PHOENIX-CAD-032");
        }
        // a point on a point is not a point on an object
        assert_eq!(
            k.add_constraint(Constraint::PointOnObject {
                point: c,
                object: e
            })
            .unwrap_err()
            .code(),
            "PHOENIX-CAD-032"
        );
    }

    #[test]
    fn the_degrees_of_freedom_of_an_ellipse_and_of_a_span_are_counted() {
        let mut k = sketch();
        let c = k.add_point(mm(0), mm(0)).unwrap();
        let e = k.add_point(mm(5), mm(0)).unwrap();
        k.add_ellipse(c, e, mm(2)).unwrap();
        // two points and the second semi-axis
        assert_eq!(solved(&mut k), 5);
        let mut m = sketch();
        let controls = [
            m.add_point(mm(0), mm(0)).unwrap(),
            m.add_point(mm(1), mm(0)).unwrap(),
            m.add_point(mm(2), mm(0)).unwrap(),
            m.add_point(mm(3), mm(0)).unwrap(),
        ];
        m.add_spline(controls).unwrap();
        assert_eq!(solved(&mut m), 8);
    }
}
