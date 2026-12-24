// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/spline.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The B-spline curves and surfaces of a STEP file: reading their entities, the corners of an edge
//! that lies on a curve and the triangles of a face that lies on a surface. The mathematics, the
//! limits and the cutting are in [`crate::step_spline`].
//!
//! The entities are the `B_SPLINE_CURVE_WITH_KNOTS` and the `B_SPLINE_SURFACE_WITH_KNOTS`, alone
//! or as the parts of an entity of several names that also holds the `RATIONAL_B_SPLINE_CURVE` or
//! `RATIONAL_B_SPLINE_SURFACE` with the weights (the way programs write a rational B-spline). A
//! B-spline written without its knots (`UNIFORM_`, `QUASI_UNIFORM_` or `BEZIER_` curve or surface)
//! has them made by [`sp::derived_knots`] from its form, as the standard defines them.
//!
//! A surface that closes on itself (a cylinder, a ball, a torus) is told so, and a face whose
//! outline crosses its seam has the parameters of its corners carried round to the side they came
//! from, so that the outline is one piece in the plane of the parameters.

use super::{Arg, Entity, Reader, StepLimits};
use crate::mesh::{Builder, P3};
use crate::step_spline::{self as sp, Corner, Curve, KnotKind, Surface};

const CURVES: [&str; 5] = [
    "B_SPLINE_CURVE_WITH_KNOTS",
    "B_SPLINE_CURVE",
    "BEZIER_CURVE",
    "QUASI_UNIFORM_CURVE",
    "UNIFORM_CURVE",
];

const SURFACES: [&str; 5] = [
    "B_SPLINE_SURFACE_WITH_KNOTS",
    "B_SPLINE_SURFACE",
    "BEZIER_SURFACE",
    "QUASI_UNIFORM_SURFACE",
    "UNIFORM_SURFACE",
];

/// The arguments of the part of an entity that has the name: the entity itself, or the part of an
/// entity of several names.
fn part<'a>(e: &'a Entity, name: &str) -> Option<&'a [Arg]> {
    if e.name == name {
        return Some(&e.args);
    }
    if e.name.is_empty() {
        for a in &e.args {
            if let Arg::Typed(n, v) = a {
                if n == name {
                    return Some(v.as_slice());
                }
            }
        }
    }
    None
}

/// The form of a B-spline written without knots, by the name of its entity or of one of its parts.
fn derived(e: &Entity, names: [&str; 3]) -> Option<KnotKind> {
    let kinds = [KnotKind::Uniform, KnotKind::QuasiUniform, KnotKind::Bezier];
    names
        .iter()
        .zip(kinds)
        .find(|(n, _)| part(e, n).is_some())
        .map(|(_, k)| k)
}

const CURVE_FORMS: [&str; 3] = ["UNIFORM_CURVE", "QUASI_UNIFORM_CURVE", "BEZIER_CURVE"];
const SURFACE_FORMS: [&str; 3] = ["UNIFORM_SURFACE", "QUASI_UNIFORM_SURFACE", "BEZIER_SURFACE"];

/// Where the knots of one direction come from: the multiplicities and the knots written in the
/// file, or the form of the B-spline that makes them.
#[derive(Clone, Copy)]
enum KnotSource<'a> {
    Written(Option<&'a Arg>, Option<&'a Arg>),
    Made(KnotKind),
}

/// Whether the entity is a B-spline curve (or a part of one that has no form to make its knots).
pub(super) fn is_curve(e: &Entity) -> bool {
    CURVES.iter().any(|n| part(e, n).is_some())
}

/// Whether the entity is a B-spline surface (or a part of one that has no form to make its knots).
pub(super) fn is_surface(e: &Entity) -> bool {
    SURFACES.iter().any(|n| part(e, n).is_some())
}

fn named(e: &Entity) -> &str {
    if e.name.is_empty() {
        "an entity of several names"
    } else {
        &e.name
    }
}

/// A whole number that is an argument.
fn whole(arg: Option<&Arg>, what: &str) -> Result<usize, String> {
    match arg {
        Some(Arg::Num(n)) if n.fract() == 0.0 && (0.0..=1.0e9).contains(n) => Ok(*n as usize),
        _ => Err(sp::refused(&format!("{what} is not a whole number"))),
    }
}

/// The items of a list argument, no more than `most`.
fn items<'a>(arg: Option<&'a Arg>, what: &str, most: usize) -> Result<&'a [Arg], String> {
    match arg {
        Some(Arg::List(v)) => {
            if v.len() > most {
                Err(sp::over_limit(&format!(
                    "{} {what}, and the settings allow {most}",
                    v.len()
                )))
            } else {
                Ok(v.as_slice())
            }
        }
        _ => Err(sp::refused(&format!("{what} is not a list"))),
    }
}

fn numbers(arg: Option<&Arg>, what: &str, most: usize) -> Result<Vec<f64>, String> {
    items(arg, what, most)?
        .iter()
        .map(|a| match a {
            Arg::Num(n) => Ok(*n),
            _ => Err(sp::refused(&format!(
                "{what} hold something that is not a number"
            ))),
        })
        .collect()
}

fn wholes(arg: Option<&Arg>, what: &str, most: usize) -> Result<Vec<usize>, String> {
    items(arg, what, most)?
        .iter()
        .map(|a| whole(Some(a), what))
        .collect()
}

/// The control points of a curve as the numbers of their entities.
fn point_refs(arg: Option<&Arg>, most: usize) -> Result<Vec<usize>, String> {
    items(arg, "control points", most)?
        .iter()
        .map(|a| match a {
            Arg::Ref(r) => Ok(*r),
            _ => Err(sp::refused("a control point is not a reference")),
        })
        .collect()
}

/// The net of control points of a surface as the numbers of their entities, row by row; every row
/// has as many points as the first, and the whole net is no more than `most` points.
fn net_refs(arg: Option<&Arg>, most: usize) -> Result<Vec<Vec<usize>>, String> {
    let rows = items(arg, "rows of control points", most)?;
    let mut out: Vec<Vec<usize>> = Vec::with_capacity(rows.len());
    let mut total = 0usize;
    for row in rows {
        let refs = point_refs(Some(row), most)?;
        total += refs.len();
        if total > most {
            return Err(sp::over_limit(&format!(
                "a net of more than {most} control points, and the settings allow {most}"
            )));
        }
        if let Some(first) = out.first() {
            if first.len() != refs.len() {
                return Err(sp::refused(
                    "the rows of the net of control points do not have the same number of points",
                ));
            }
        }
        out.push(refs);
    }
    if out.is_empty() || out[0].is_empty() {
        return Err(sp::refused("the net of control points is empty"));
    }
    Ok(out)
}

struct CurveParts<'a> {
    degree: Option<&'a Arg>,
    points: Option<&'a Arg>,
    knots: KnotSource<'a>,
    weights: Option<&'a Arg>,
}

fn curve_parts(e: &Entity) -> Result<CurveParts<'_>, String> {
    if e.name == "B_SPLINE_CURVE_WITH_KNOTS" {
        return Ok(CurveParts {
            degree: e.args.get(1),
            points: e.args.get(2),
            knots: KnotSource::Written(e.args.get(6), e.args.get(7)),
            weights: None,
        });
    }
    if let Some(kind) = derived(e, CURVE_FORMS).filter(|_| !e.name.is_empty()) {
        return Ok(CurveParts {
            degree: e.args.get(1),
            points: e.args.get(2),
            knots: KnotSource::Made(kind),
            weights: None,
        });
    }
    let base = part(e, "B_SPLINE_CURVE").filter(|_| e.name.is_empty());
    let Some(base) = base else {
        return Err(sp::refused(&format!(
            "{} has no knots and no form (uniform, quasi-uniform or Bezier) to make them",
            named(e)
        )));
    };
    let knots = match (
        part(e, "B_SPLINE_CURVE_WITH_KNOTS"),
        derived(e, CURVE_FORMS),
    ) {
        (Some(k), _) => KnotSource::Written(k.first(), k.get(1)),
        (None, Some(kind)) => KnotSource::Made(kind),
        (None, None) => {
            return Err(sp::refused(&format!(
                "{} has no knots and no form (uniform, quasi-uniform or Bezier) to make them",
                named(e)
            )))
        }
    };
    Ok(CurveParts {
        degree: base.first(),
        points: base.get(1),
        knots,
        weights: part(e, "RATIONAL_B_SPLINE_CURVE").and_then(|w| w.first()),
    })
}

struct SurfaceParts<'a> {
    degrees: (Option<&'a Arg>, Option<&'a Arg>),
    points: Option<&'a Arg>,
    knots: (KnotSource<'a>, KnotSource<'a>),
    weights: Option<&'a Arg>,
}

fn surface_parts(e: &Entity) -> Result<SurfaceParts<'_>, String> {
    if e.name == "B_SPLINE_SURFACE_WITH_KNOTS" {
        return Ok(SurfaceParts {
            degrees: (e.args.get(1), e.args.get(2)),
            points: e.args.get(3),
            knots: (
                KnotSource::Written(e.args.get(8), e.args.get(10)),
                KnotSource::Written(e.args.get(9), e.args.get(11)),
            ),
            weights: None,
        });
    }
    if let Some(kind) = derived(e, SURFACE_FORMS).filter(|_| !e.name.is_empty()) {
        return Ok(SurfaceParts {
            degrees: (e.args.get(1), e.args.get(2)),
            points: e.args.get(3),
            knots: (KnotSource::Made(kind), KnotSource::Made(kind)),
            weights: None,
        });
    }
    let base = part(e, "B_SPLINE_SURFACE").filter(|_| e.name.is_empty());
    let Some(base) = base else {
        return Err(sp::refused(&format!(
            "{} has no knots and no form (uniform, quasi-uniform or Bezier) to make them",
            named(e)
        )));
    };
    let knots = match (
        part(e, "B_SPLINE_SURFACE_WITH_KNOTS"),
        derived(e, SURFACE_FORMS),
    ) {
        (Some(k), _) => (
            KnotSource::Written(k.first(), k.get(2)),
            KnotSource::Written(k.get(1), k.get(3)),
        ),
        (None, Some(kind)) => (KnotSource::Made(kind), KnotSource::Made(kind)),
        (None, None) => {
            return Err(sp::refused(&format!(
                "{} has no knots and no form (uniform, quasi-uniform or Bezier) to make them",
                named(e)
            )))
        }
    };
    Ok(SurfaceParts {
        degrees: (base.first(), base.get(1)),
        points: base.get(2),
        knots,
        weights: part(e, "RATIONAL_B_SPLINE_SURFACE").and_then(|w| w.first()),
    })
}

fn distance(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Reader<'_> {
    /// The B-spline curve of an entity, checked against the limits of the settings.
    pub(super) fn spline_curve(&self, id: usize) -> Result<Curve, String> {
        let e = self.entity(id)?;
        let parts = curve_parts(e)?;
        let lim = &self.spline;
        let max_control = lim.max_control as usize;
        let degree = whole(parts.degree, "the degree of the curve")?;
        let refs = point_refs(parts.points, max_control)?;
        let weights = match parts.weights {
            Some(w) => Some(numbers(Some(w), "the weights", max_control)?),
            None => None,
        };
        let knots = self.knots_of(
            parts.knots,
            "of the curve",
            ("the multiplicities", "the knots"),
            degree,
            refs.len(),
        )?;
        let mut points = Vec::with_capacity(refs.len());
        for r in refs {
            points.push(self.point_nm(r)?);
        }
        let net = sp::homogeneous(&points, weights.as_deref())?;
        Ok(Curve::new(degree, knots, net))
    }

    /// The B-spline surface of an entity, checked against the limits of the settings.
    pub(super) fn spline_surface(&self, id: usize) -> Result<Surface, String> {
        let e = self.entity(id)?;
        let parts = surface_parts(e)?;
        let lim = &self.spline;
        let max_control = lim.max_control as usize;
        let du = whole(parts.degrees.0, "the degree of the surface along u")?;
        let dv = whole(parts.degrees.1, "the degree of the surface along v")?;
        let rows = net_refs(parts.points, max_control)?;
        let (nu, nv) = (rows.len(), rows[0].len());
        let weights = match parts.weights {
            Some(Arg::List(w_rows)) => {
                if w_rows.len() != nu {
                    return Err(sp::refused(&format!(
                        "{} rows of weights for {nu} rows of control points",
                        w_rows.len()
                    )));
                }
                let mut flat = Vec::with_capacity(nu * nv);
                for row in w_rows {
                    flat.extend(numbers(Some(row), "the weights", max_control)?);
                }
                Some(flat)
            }
            Some(_) => return Err(sp::refused("the weights are not a list of rows")),
            None => None,
        };
        let ku = self.knots_of(
            parts.knots.0,
            "along u",
            ("the multiplicities along u", "the knots along u"),
            du,
            nu,
        )?;
        let kv = self.knots_of(
            parts.knots.1,
            "along v",
            ("the multiplicities along v", "the knots along v"),
            dv,
            nv,
        )?;
        let mut points = Vec::with_capacity(nu * nv);
        for row in rows {
            for r in row {
                points.push(self.point_nm(r)?);
            }
        }
        let net = sp::homogeneous(&points, weights.as_deref())?;
        Ok(Surface::new((du, dv), (ku, kv), (nu, nv), net).with_closure(lim.on_nm()))
    }

    /// The curve that a surface of revolution or of linear extrusion sweeps: a B-spline curve, or a
    /// whole circle or ellipse (`CIRCLE`, `ELLIPSE`). A straight line has no ends to sweep from and
    /// is not read, nor is any other curve.
    fn swept_curve(&self, id: usize, surface: usize) -> Result<Curve, String> {
        let e = self.entity(id)?;
        if is_curve(e) {
            return self.spline_curve(id);
        }
        if e.name == "CIRCLE" {
            let placement = Self::reference(&e.args, 1, id, "CIRCLE")?;
            let radius = self.length(&e.args, 2, id)?;
            if !(radius.is_finite() && radius > 0.0) {
                return Err(sp::refused(&format!("#{id}: the circle has no radius")));
            }
            let frame = self.frame(placement)?;
            let (x, y) = frame.plane_axes();
            return Ok(Curve::circle(frame.origin(), x, y, radius));
        }
        if e.name == "ELLIPSE" {
            let placement = Self::reference(&e.args, 1, id, "ELLIPSE")?;
            let first = self.length(&e.args, 2, id)?;
            let second = self.length(&e.args, 3, id)?;
            let real = |r: f64| r.is_finite() && r > 0.0;
            if !(real(first) && real(second)) {
                return Err(sp::refused(&format!("#{id}: the ellipse has no semi axes")));
            }
            let frame = self.frame(placement)?;
            let (x, y) = frame.plane_axes();
            return Ok(Curve::ellipse(frame.origin(), x, y, (first, second)));
        }
        Err(sp::refused(&format!(
            "#{surface} sweeps {} (#{id}), and only a B-spline curve, a circle or an ellipse is read",
            if e.name.is_empty() {
                "a curve of several names"
            } else {
                e.name.as_str()
            }
        )))
    }

    /// The surface of a `SURFACE_OF_REVOLUTION` or of a `SURFACE_OF_LINEAR_EXTRUSION` as the exact
    /// rational B-spline surface of the sweep, checked against the limits of the settings. For an
    /// extrusion `u` runs along the curve and `v` along the vector of the file; for a revolution
    /// `u` is the angle about the axis and `v` runs along the curve (ISO 10303-42), so that the
    /// normal of the surface and the sense of a face are the ones the standard gives.
    pub(super) fn swept_surface(&self, id: usize) -> Result<Surface, String> {
        let e = self.entity(id)?;
        let curve_id = Self::reference(&e.args, 1, id, &e.name)?;
        let curve = self.swept_curve(curve_id, id)?;
        let revolution = e.name == "SURFACE_OF_REVOLUTION";
        let lim = &self.spline;
        let most = lim.max_control as usize;
        let net = curve.control_count() * if revolution { 9 } else { 2 };
        if net > most {
            return Err(sp::over_limit(&format!(
                "a swept surface of {net} control points, and the settings allow {most}"
            )));
        }
        let surface = if revolution {
            let place = Self::reference(&e.args, 2, id, &e.name)?;
            let axis = self.typed(place, &["AXIS1_PLACEMENT"])?;
            let origin =
                self.point_nm(Self::reference(&axis.args, 1, place, "AXIS1_PLACEMENT")?)?;
            let direction = match axis.args.get(2) {
                Some(Arg::Ref(r)) => self.direction(*r)?,
                _ => [0.0, 0.0, 1.0],
            };
            curve.revolved(origin, direction).ok_or_else(|| {
                sp::refused(&format!(
                    "#{place}: the axis of the revolution has no direction"
                ))
            })?
        } else {
            let place = Self::reference(&e.args, 2, id, &e.name)?;
            let vector = self.typed(place, &["VECTOR"])?;
            let direction = self.direction(Self::reference(&vector.args, 1, place, "VECTOR")?)?;
            let magnitude = self.length(&vector.args, 2, place)?;
            if !(magnitude.is_finite() && magnitude > 0.0) {
                return Err(sp::refused(&format!(
                    "#{place}: the vector of the extrusion has no length"
                )));
            }
            curve.extruded(direction.map(|d| d * magnitude))
        };
        Ok(surface.with_closure(lim.on_nm()))
    }

    /// The knots of one direction, written out with their repeats: those the file gives, or those
    /// that the form of the B-spline makes.
    fn knots_of(
        &self,
        source: KnotSource<'_>,
        what: &str,
        words: (&str, &str),
        degree: usize,
        count: usize,
    ) -> Result<Vec<f64>, String> {
        let lim = &self.spline;
        match source {
            KnotSource::Written(multiplicities, knots) => {
                let most = lim.max_knots as usize;
                let multiplicities = wholes(multiplicities, words.0, most)?;
                let knots = numbers(knots, words.1, most)?;
                sp::expand_knots(what, degree, count, &multiplicities, &knots, lim)
            }
            KnotSource::Made(kind) => sp::derived_knots(what, kind, degree, count, lim),
        }
    }

    /// The corners of an edge on a B-spline curve from its first vertex `a` to its second `b`: the
    /// ends are the vertices given, and the corners between them are the pieces whose chords are
    /// nowhere farther from the curve than the tolerance. The edge goes the way of the curve when
    /// `same_sense`, and against it otherwise.
    pub(super) fn spline_edge_points(
        &self,
        curve_id: usize,
        a: P3,
        b: P3,
        same_sense: bool,
    ) -> Result<Vec<P3>, String> {
        let curve = self.spline_curve(curve_id)?;
        let lim = &self.spline;
        let (lo, hi) = curve.domain();
        let on = lim.on_nm();
        let steps = lim.max_pieces as usize;
        let (ta, da) = curve.nearest(a, steps);
        let (tb, db) = curve.nearest(b, steps);
        if da > on || db > on {
            return Err(sp::refused(&format!(
                "a vertex of the edge is {:.0} nm from its curve, and the settings allow {on:.0}",
                da.max(db)
            )));
        }
        let (from, to) = if distance(a, b) <= 1.0 {
            // a whole closed curve: it must start and end at the vertex
            let start = curve.at(lo);
            if distance(start, curve.at(hi)) > on || distance(start, a) > on {
                return Err(sp::refused(
                    "an edge that starts and ends at one vertex lies on a curve that does not close at that vertex",
                ));
            }
            if same_sense {
                (lo, hi)
            } else {
                (hi, lo)
            }
        } else if same_sense {
            if ta >= tb {
                return Err(sp::refused(
                    "the edge runs against the parameters of its curve",
                ));
            }
            (ta, tb)
        } else {
            if tb >= ta {
                return Err(sp::refused(
                    "the edge runs along the parameters of its curve",
                ));
            }
            (ta, tb)
        };
        let parameters = curve.pieces(from, to, lim.tolerance_nm(), lim.max_pieces as usize)?;
        let mut points: Vec<P3> = parameters.iter().map(|t| curve.at(*t)).collect();
        if let Some(first) = points.first_mut() {
            *first = a;
        }
        if let Some(last) = points.last_mut() {
            *last = b;
        }
        Ok(points)
    }
}

/// The parameters `uv` carried round the closed directions of a surface (`periods`) to the place
/// nearest to `from`, so that a step along an outline that crosses a seam is a short one.
fn carried(from: [f64; 2], uv: [f64; 2], periods: (Option<f64>, Option<f64>)) -> [f64; 2] {
    let near = |x: f64, to: f64, period: Option<f64>| match period {
        Some(p) if p > 0.0 => x + ((to - x) / p).round() * p,
        _ => x,
    };
    [
        near(uv[0], from[0], periods.0),
        near(uv[1], from[1], periods.1),
    ]
}

/// Whether a point is inside a polygon in the plane of the parameters (the rule of crossings).
fn inside(polygon: &[Corner], at: [f64; 2]) -> bool {
    let mut crossings = false;
    let n = polygon.len();
    for k in 0..n {
        let (a, b) = (polygon[k].uv, polygon[(k + 1) % n].uv);
        if (a[1] > at[1]) != (b[1] > at[1])
            && at[0] < a[0] + (at[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            crossings = !crossings;
        }
    }
    crossings
}

/// Adds the triangles of a face on a B-spline surface: the outlines of its bounds are taken to the
/// parameters of the surface, the region between them is cut, and the sense of the face turns the
/// triangles with or against the normal of the surface. The points of the outlines are the points
/// of the edges, so the face beside has the same points on the same edge.
pub(super) fn add_spline_face(
    r: &Reader<'_>,
    b: &mut Builder,
    id: usize,
    surface: usize,
    bounds: &[usize],
    sense: bool,
    limits: &StepLimits,
) -> Result<(), String> {
    let surf = r.spline_surface(surface)?;
    add_surface_face(r, b, id, &surf, bounds, sense, limits, 0.0)
}

/// Adds the triangles of a face on a surface of revolution (`SURFACE_OF_REVOLUTION`) or of linear
/// extrusion (`SURFACE_OF_LINEAR_EXTRUSION`) of a B-spline curve, a circle or an ellipse: the surface is the
/// exact rational B-spline that the sweep makes (see [`Reader::swept_surface`]), cut like any other.
pub(super) fn add_swept_face(
    r: &Reader<'_>,
    b: &mut Builder,
    id: usize,
    surface: usize,
    bounds: &[usize],
    sense: bool,
    limits: &StepLimits,
) -> Result<(), String> {
    let surf = r.swept_surface(surface)?;
    add_surface_face(r, b, id, &surf, bounds, sense, limits, 0.0)
}

/// The farthest that the middle of a step of an outline is from the surface.
fn chord_sag(surf: &Surface, outer: &[Corner], holes: &[Vec<Corner>]) -> f64 {
    let mut sag = 0.0f64;
    for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        for (c, d) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let on = surf.at((c.uv[0] + d.uv[0]) / 2.0, (c.uv[1] + d.uv[1]) / 2.0);
            let (a, e) = (surf.at(c.uv[0], c.uv[1]), surf.at(d.uv[0], d.uv[1]));
            sag = sag.max(distance(on, [0, 1, 2].map(|k| (a[k] + e[k]) / 2.0)));
        }
    }
    sag
}

/// How far apart (in nanometres along the surface) two corners may be in one parameter and
/// still be on one line of it.
const SAME_LINE_NM: f64 = 100.0;

/// Gives the corners whose parameter differs by no more than `close` the same parameter.
fn line_up(outer: &mut [Corner], holes: &mut [Vec<Corner>], close: [f64; 2]) {
    for (k, close) in close.into_iter().enumerate() {
        let mut all: Vec<&mut f64> = outer
            .iter_mut()
            .chain(holes.iter_mut().flatten())
            .map(|c| &mut c.uv[k])
            .collect();
        all.sort_by(|a, b| a.total_cmp(b));
        let mut base = f64::NEG_INFINITY;
        for value in all {
            if *value - base <= close {
                *value = base;
            } else {
                base = *value;
            }
        }
    }
}

/// The face on a surface of the file, cut into triangles (see [`add_spline_face`]). The chords
/// keep to the tolerance of the settings, or to `outline_factor` times what the chords of the
/// outline leave the surface by when that is larger: a face cannot be followed closer than its
/// outline, which is not cut further. Zero keeps to the settings.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_surface_face(
    r: &Reader<'_>,
    b: &mut Builder,
    id: usize,
    surf: &Surface,
    bounds: &[usize],
    sense: bool,
    limits: &StepLimits,
    outline_factor: f64,
) -> Result<(), String> {
    let lim = &r.spline;
    let grid = surf.grid(48);
    let on = lim.on_nm();
    let (ru, rv) = surf.domain();
    let (lu, lv) = surf.lengths();
    let (scale_u, scale_v) = (lu / (ru[1] - ru[0]), lv / (rv[1] - rv[0]));
    let periods = surf.periods();
    let mut outlines: Vec<(bool, f64, Vec<Corner>)> = Vec::new();
    for &bound in bounds {
        let be = r.typed(bound, &["FACE_OUTER_BOUND", "FACE_BOUND"])?;
        let outer = be.name == "FACE_OUTER_BOUND";
        let l = Reader::reference(&be.args, 1, bound, &be.name)?;
        let mut points = r.loop_points(l)?;
        if !Reader::flag(&be.args, 2) {
            points.reverse();
        }
        // a corner repeated, and the corner that closes the loop, are the same corner
        points.dedup();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() < 3 {
            return Err(sp::refused(&format!(
                "#{id}: a bound of the face has fewer than three corners"
            )));
        }
        let mut corners: Vec<Corner> = Vec::with_capacity(points.len());
        let mut previous: Option<[f64; 2]> = None;
        let mut last: Option<[f64; 2]> = None;
        for p in &points {
            let found = surf.find(&grid, *p, previous);
            if found.off_nm > on {
                return Err(sp::refused(&format!(
                    "#{id}: a corner of the face is {:.0} nm from the surface, and the settings allow {on:.0}",
                    found.off_nm
                )));
            }
            if surf.is_pole(found.uv, on) {
                return Err(sp::refused(&format!(
                    "#{id}: the outline of the face goes through a pole of a closed surface (a point where one parameter says nothing), which is not read"
                )));
            }
            // across the seam of a closed surface the corner is taken to the side it came from
            let uv = match last {
                Some(l) => carried(l, found.uv, periods),
                None => found.uv,
            };
            corners.push(Corner {
                uv,
                id: b.vertex(*p),
            });
            previous = Some(found.uv);
            last = Some(uv);
        }
        // an outline that comes back to its first corner on another side of the surface goes
        // round it (a wall bounded by two circles and no seam edge)
        if let (Some(l), Some(first)) = (last, corners.first().map(|c| c.uv)) {
            if carried(l, first, periods) != first {
                return Err(sp::refused(&format!(
                    "#{id}: a bound of the face goes round a closed surface with no seam edge, which is not read"
                )));
            }
        }
        // a step along the outline that is much longer in the parameters than in space has
        // jumped across the surface
        let n = corners.len();
        for k in 0..n {
            let (c, d) = (corners[k], corners[(k + 1) % n]);
            let jump = ((d.uv[0] - c.uv[0]) * scale_u).hypot((d.uv[1] - c.uv[1]) * scale_v);
            let chord = distance(points[k], points[(k + 1) % n]);
            if jump > 4.0 * chord + 10.0 * lim.tolerance_nm() {
                return Err(sp::refused(&format!(
                    "#{id}: a step of the outline of the face is much longer in the parameters of the surface than in space, so it jumps across the surface and is not read"
                )));
            }
        }
        let mut area = 0.0;
        for k in 0..n {
            let (c, d) = (corners[k], corners[(k + 1) % n]);
            area += (c.uv[0] * scale_u) * (d.uv[1] * scale_v)
                - (d.uv[0] * scale_u) * (c.uv[1] * scale_v);
        }
        outlines.push((outer, area.abs(), corners));
    }
    if outlines.is_empty() {
        return Err(sp::refused(&format!("#{id}: the face has no bounds")));
    }
    // the outer bound is the one that says so, or else the one with the most area
    let outer_at = outlines.iter().position(|o| o.0).unwrap_or_else(|| {
        (0..outlines.len())
            .max_by(|&i, &j| outlines[i].1.total_cmp(&outlines[j].1))
            .unwrap_or(0)
    });
    let mut outer = outlines[outer_at].2.clone();
    let mut holes: Vec<Vec<Corner>> = outlines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != outer_at)
        .map(|(_, o)| o.2.clone())
        .collect();
    // a hole of a closed surface is carried round to the side of the outer bound that holds it
    if periods.0.is_some() || periods.1.is_some() {
        for hole in &mut holes {
            let count = hole.len() as f64;
            let centre = [
                hole.iter().map(|c| c.uv[0]).sum::<f64>() / count,
                hole.iter().map(|c| c.uv[1]).sum::<f64>() / count,
            ];
            let steps = |period: Option<f64>| -> Vec<f64> {
                match period {
                    Some(p) => vec![0.0, -p, p],
                    None => vec![0.0],
                }
            };
            let mut shift: Option<[f64; 2]> = None;
            'search: for du in steps(periods.0) {
                for dv in steps(periods.1) {
                    if inside(&outer, [centre[0] + du, centre[1] + dv]) {
                        shift = Some([du, dv]);
                        break 'search;
                    }
                }
            }
            let Some(by) = shift else {
                return Err(sp::refused(&format!(
                    "#{id}: a hole of the face is not inside its outer bound in the parameters of the closed surface"
                )));
            };
            for c in hole.iter_mut() {
                c.uv = [c.uv[0] + by[0], c.uv[1] + by[1]];
            }
        }
    }
    // corners that the rounding of the file left a hair apart in one parameter are on one line of
    // the surface: a sliver between them would fold the mesh over itself
    line_up(
        &mut outer,
        &mut holes,
        [SAME_LINE_NM / scale_u, SAME_LINE_NM / scale_v],
    );
    let coarsest_nm = outline_factor * chord_sag(surf, &outer, &holes);
    let triangles = sp::cut_face(
        surf,
        &outer,
        &holes,
        lim.tolerance_nm().max(coarsest_nm),
        limits.max_triangles,
        &mut |p| b.vertex(p),
    )
    .map_err(|e| format!("#{id}: {e}"))?;
    for t in triangles {
        // the triangles go the way the normal of the surface does; a face of the other sense
        // faces the other way
        let result = if sense {
            b.triangle(t[0], t[1], t[2])
        } else {
            b.triangle(t[0], t[2], t[1])
        };
        result.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{read_step, read_step_noted, StepLimits};

    fn limits() -> StepLimits {
        StepLimits::from_settings(&crate::config::Settings::defaults().mesh)
    }

    fn file(data: &[String]) -> String {
        let mut s = String::from(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nENDSEC;\nDATA;\n#900=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n",
        );
        for line in data {
            s.push_str(line);
            s.push('\n');
        }
        s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        s
    }

    /// The entities of a block of 20 by 20 by 10 millimetres whose top is the entity `#300` (given
    /// by the caller, with the entities it needs). The corners are numbered x + 2 y + 4 z.
    fn block(top: &[String]) -> Vec<String> {
        let mut d: Vec<String> = Vec::new();
        for i in 0..8usize {
            let (x, y, z) = (
                (i & 1) as f64 * 20.0,
                ((i >> 1) & 1) as f64 * 20.0,
                ((i >> 2) & 1) as f64 * 10.0,
            );
            d.push(format!(
                "#{}=CARTESIAN_POINT('',({x:?},{y:?},{z:?}));",
                10 + i
            ));
            d.push(format!("#{}=VERTEX_POINT('',#{});", 20 + i, 10 + i));
        }
        d.push("#40=DIRECTION('',(0.,0.,1.));".to_owned());
        d.push("#41=VECTOR('',#40,1.);".to_owned());
        let edges: [(usize, usize); 12] = [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        for (k, (a, b)) in edges.iter().enumerate() {
            d.push(format!("#{}=LINE('',#{},#41);", 50 + k, 10 + a));
            d.push(format!(
                "#{}=EDGE_CURVE('',#{},#{},#{},.T.);",
                70 + k,
                20 + a,
                20 + b,
                50 + k
            ));
        }
        // the faces in the order floor, roof, front, back, left, right, each counter-clockwise
        // seen from outside, with the direction of the normal of the plane
        let cycles: [[usize; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let normals = [
            "(0.,0.,-1.)",
            "(0.,0.,1.)",
            "(0.,-1.,0.)",
            "(0.,1.,0.)",
            "(-1.,0.,0.)",
            "(1.,0.,0.)",
        ];
        for (f, cycle) in cycles.iter().enumerate() {
            let mut oriented = Vec::new();
            for s in 0..4 {
                let (a, b) = (cycle[s], cycle[(s + 1) % 4]);
                let (k, forward) = match edges.iter().position(|e| *e == (a, b)) {
                    Some(k) => (k, true),
                    None => (edges.iter().position(|e| *e == (b, a)).unwrap(), false),
                };
                let id = 100 + f * 10 + s;
                d.push(format!(
                    "#{id}=ORIENTED_EDGE('',*,*,#{},{});",
                    70 + k,
                    if forward { ".T." } else { ".F." }
                ));
                oriented.push(format!("#{id}"));
            }
            d.push(format!(
                "#{}=EDGE_LOOP('',({}));",
                170 + f,
                oriented.join(",")
            ));
            d.push(format!(
                "#{}=FACE_OUTER_BOUND('',#{},.T.);",
                180 + f,
                170 + f
            ));
            let surface = if f == 1 {
                300
            } else {
                d.push(format!("#{}=DIRECTION('',{});", 210 + f, normals[f]));
                d.push(format!(
                    "#{}=AXIS2_PLACEMENT_3D('',#10,#{},$);",
                    220 + f,
                    210 + f
                ));
                d.push(format!("#{}=PLANE('',#{});", 230 + f, 220 + f));
                230 + f
            };
            d.push(format!(
                "#{}=ADVANCED_FACE('',(#{}),#{surface},.T.);",
                190 + f,
                180 + f
            ));
        }
        d.push("#400=CLOSED_SHELL('',(#190,#191,#192,#193,#194,#195));".to_owned());
        d.push("#401=MANIFOLD_SOLID_BREP('block',#400);".to_owned());
        d.extend(top.iter().cloned());
        d
    }

    /// A bicubic surface over the roof of the block, `z` high, as a net of 4 by 4 points.
    fn flat_top(z: f64) -> Vec<String> {
        let mut t = Vec::new();
        let mut rows = Vec::new();
        for i in 0..4 {
            let mut row = Vec::new();
            for j in 0..4 {
                let id = 310 + i * 4 + j;
                t.push(format!(
                    "#{id}=CARTESIAN_POINT('',({:?},{:?},{z:?}));",
                    20.0 * i as f64 / 3.0,
                    20.0 * j as f64 / 3.0
                ));
                row.push(format!("#{id}"));
            }
            rows.push(format!("({})", row.join(",")));
        }
        t.push(format!(
            "#300=B_SPLINE_SURFACE_WITH_KNOTS('top',3,3,({}),.UNSPECIFIED.,.F.,.F.,.F.,(4,4),(4,4),(0.,1.),(0.,1.),.UNSPECIFIED.);",
            rows.join(",")
        ));
        t
    }

    #[test]
    fn a_roof_that_is_a_flat_bicubic_surface_gives_the_exact_closed_solid() {
        let text = file(&block(&flat_top(10.0)));
        let bodies = read_step(&text, &limits()).unwrap();
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].name, "block");
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        assert!((mesh.volume_nm3() / 4.0e21 - 1.0).abs() < 1.0e-9);
        // five flat faces of two triangles and a roof that is flat and needs no more
        assert_eq!(mesh.triangles.len(), 12);
        // the same file gives the same solid every time
        assert_eq!(read_step(&text, &limits()).unwrap(), bodies);
    }

    /// Replaces one piece of text, and checks that it was there.
    fn changed(text: &str, from: &str, to: &str) -> String {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    }

    fn refused(text: &str, limits: &StepLimits) -> String {
        read_step(text, limits).unwrap_err()
    }

    #[test]
    fn a_surface_that_is_not_valid_is_refused_with_its_code_and_the_face_and_the_entity() {
        let text = file(&block(&flat_top(10.0)));
        let l = limits();
        let cases = [
            ("3,3,((", "0,3,((", "degree"),
            (
                "(0.,1.),(0.,1.),.UNSPECIFIED.",
                "(1.,0.),(0.,1.),.UNSPECIFIED.",
                "do not increase",
            ),
            ("(4,4),(4,4)", "(4,3),(4,4)", "add up"),
            ("(4,4),(4,4)", "(4,5),(4,4)", "multiplicity"),
            ("(0.,1.),(0.,1.)", "(0.),(0.,1.)", "do not match"),
            ("(#310,#311,#312,#313)", "(#310,#311,#312)", "same number"),
            ("3,3,((", "3.5,3,((", "whole number"),
        ];
        for (from, to, word) in cases {
            let why = refused(&changed(&text, from, to), &l);
            assert!(
                why.contains("[PHOENIX-CAD-072]")
                    && why.contains("#191")
                    && why.contains("B_SPLINE_SURFACE_WITH_KNOTS")
                    && why.contains(word),
                "{from}: {why}"
            );
        }
        // a control point that is not there
        let why = refused(
            &changed(&text, "(#310,#311,#312,#313)", "(#310,#311,#312,#9999)"),
            &l,
        );
        assert!(why.contains("#9999"), "{why}");
        // a control point that is not a point of the surface: the corners are off it
        let high = file(&block(&flat_top(11.0)));
        let why = refused(&high, &l);
        assert!(
            why.contains("[PHOENIX-CAD-072]") && why.contains("from the surface"),
            "{why}"
        );
        // the same roof is read when the corners are allowed to be that far from it
        let mut far = limits();
        far.spline.on_um = 2_000_000;
        assert!(read_step(&high, &far).is_ok());
    }

    #[test]
    fn a_surface_over_a_limit_of_the_settings_is_refused_with_the_code_of_the_limits() {
        let text = file(&block(&flat_top(10.0)));
        let mut l = limits();
        l.spline.max_degree = 2;
        let why = refused(&text, &l);
        assert!(
            why.contains("[PHOENIX-CAD-073]") && why.contains("degree"),
            "{why}"
        );
        let mut l = limits();
        l.spline.max_control = 8;
        let why = refused(&text, &l);
        assert!(
            why.contains("[PHOENIX-CAD-073]") && why.contains("control points"),
            "{why}"
        );
        let mut l = limits();
        l.spline.max_knots = 3;
        let why = refused(&text, &l);
        assert!(why.contains("[PHOENIX-CAD-073]"), "{why}");
        // the triangles of the whole file are limited as before
        let mut l = limits();
        l.max_triangles = 5;
        let why = refused(&text, &l);
        assert!(why.contains("triangles"), "{why}");
    }

    #[test]
    fn a_file_cut_short_inside_a_surface_is_refused_and_does_not_panic() {
        let text = file(&block(&flat_top(10.0)));
        let start = text.find("#300=B_SPLINE").unwrap();
        let end = text.find("ENDSEC;\nEND").unwrap();
        for at in (start..end).step_by(7) {
            let mut cut = at;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            // with the section closed by hand after the cut, and without it
            let closed = format!("{}\nENDSEC;\nEND-ISO-10303-21;\n", &text[..cut]);
            let _ = read_step(&closed, &limits());
            let _ = read_step(&text[..cut], &limits());
        }
    }

    const W: &str = "0.7071067811865476";

    /// A quarter of a cylinder of radius 10 and height 20 about the z axis, the first quadrant,
    /// whose wall is a rational B-spline surface of degrees 2 and 1 and whose two arcs are rational
    /// B-spline curves; the floor, the roof and the two flat sides are planes.
    fn quarter_block(weight: &str) -> Vec<String> {
        let mut d: Vec<String> = [
            "#10=CARTESIAN_POINT('',(0.,0.,0.));",
            "#11=CARTESIAN_POINT('',(10.,0.,0.));",
            "#12=CARTESIAN_POINT('',(0.,10.,0.));",
            "#13=CARTESIAN_POINT('',(0.,0.,20.));",
            "#14=CARTESIAN_POINT('',(10.,0.,20.));",
            "#15=CARTESIAN_POINT('',(0.,10.,20.));",
            "#16=CARTESIAN_POINT('',(10.,10.,0.));",
            "#17=CARTESIAN_POINT('',(10.,10.,20.));",
            "#20=VERTEX_POINT('',#10);",
            "#21=VERTEX_POINT('',#11);",
            "#22=VERTEX_POINT('',#12);",
            "#23=VERTEX_POINT('',#13);",
            "#24=VERTEX_POINT('',#14);",
            "#25=VERTEX_POINT('',#15);",
            "#40=DIRECTION('',(0.,0.,1.));",
            "#41=VECTOR('',#40,1.);",
            "#32=LINE('',#10,#41);",
            "#50=EDGE_CURVE('',#21,#22,#30,.T.);",
            "#51=EDGE_CURVE('',#24,#25,#31,.T.);",
            "#52=EDGE_CURVE('',#20,#21,#32,.T.);",
            "#53=EDGE_CURVE('',#20,#22,#32,.T.);",
            "#54=EDGE_CURVE('',#23,#24,#32,.T.);",
            "#55=EDGE_CURVE('',#23,#25,#32,.T.);",
            "#56=EDGE_CURVE('',#20,#23,#32,.T.);",
            "#57=EDGE_CURVE('',#21,#24,#32,.T.);",
            "#58=EDGE_CURVE('',#22,#25,#32,.T.);",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        for (id, a, b, c) in [(30, 11, 16, 12), (31, 14, 17, 15)] {
            d.push(format!(
                "#{id}=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#{a},#{b},#{c}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,{W},1.))REPRESENTATION_ITEM(''));"
            ));
        }
        d.push(format!(
            "#60=(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,1,((#11,#14),(#16,#17),(#12,#15)),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,3),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(((1.,1.),({weight},{weight}),(1.,1.)))REPRESENTATION_ITEM('')SURFACE());"
        ));
        // the planes: floor, roof, the side on y = 0 and the side on x = 0
        for (id, normal) in [
            (70, "(0.,0.,-1.)"),
            (71, "(0.,0.,1.)"),
            (72, "(0.,-1.,0.)"),
            (73, "(-1.,0.,0.)"),
        ] {
            d.push(format!("#{id}=DIRECTION('',{normal});"));
            d.push(format!("#{}=AXIS2_PLACEMENT_3D('',#10,#{id},$);", id + 10));
            d.push(format!("#{}=PLANE('',#{});", id + 20, id + 10));
        }
        let faces: [(&[(usize, bool)], usize); 5] = [
            (&[(53, true), (50, false), (52, false)], 90),
            (&[(54, true), (51, true), (55, false)], 91),
            (&[(52, true), (57, true), (54, false), (56, false)], 92),
            (&[(53, false), (56, true), (55, true), (58, false)], 93),
            (&[(50, true), (58, true), (51, false), (57, false)], 60),
        ];
        let mut ids = Vec::new();
        for (f, (edges, surface)) in faces.iter().enumerate() {
            let mut oriented = Vec::new();
            for (s, (edge, forward)) in edges.iter().enumerate() {
                let id = 200 + f * 10 + s;
                d.push(format!(
                    "#{id}=ORIENTED_EDGE('',*,*,#{edge},{});",
                    if *forward { ".T." } else { ".F." }
                ));
                oriented.push(format!("#{id}"));
            }
            d.push(format!(
                "#{}=EDGE_LOOP('',({}));",
                300 + f,
                oriented.join(",")
            ));
            d.push(format!(
                "#{}=FACE_OUTER_BOUND('',#{},.T.);",
                310 + f,
                300 + f
            ));
            d.push(format!(
                "#{}=ADVANCED_FACE('',(#{}),#{surface},.T.);",
                320 + f,
                310 + f
            ));
            ids.push(format!("#{}", 320 + f));
        }
        d.push(format!("#400=CLOSED_SHELL('',({}));", ids.join(",")));
        d.push("#401=MANIFOLD_SOLID_BREP('quarter',#400);".to_owned());
        d
    }

    #[test]
    fn a_quarter_of_a_cylinder_with_a_rational_wall_and_rational_arcs_is_a_closed_solid_of_its_volume(
    ) {
        let text = file(&quarter_block(W));
        let bodies = read_step(&text, &limits()).unwrap();
        assert_eq!(bodies[0].name, "quarter");
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let exact = std::f64::consts::PI * 100.0 / 4.0 * 20.0;
        let volume = mesh.volume_nm3() / 1.0e18;
        assert!(
            volume > 0.0 && (volume - exact).abs() / exact < 0.005,
            "{volume} {exact}"
        );
        // every corner of the surface is on the cylinder or on a plane of the block
        for v in &mesh.vertices {
            let (x, y) = (v[0] / 1.0e6, v[1] / 1.0e6);
            let radius = (x * x + y * y).sqrt();
            assert!(
                (radius - 10.0).abs() < 0.02 || x.abs() < 1.0e-6 || y.abs() < 1.0e-6,
                "{x} {y}"
            );
        }
        // a finer tolerance cuts the arcs finer and comes nearer to the volume
        let mut fine = limits();
        fine.spline.tolerance_um = 1;
        let finer = read_step(&text, &fine).unwrap();
        assert!(finer[0].mesh.triangles.len() > mesh.triangles.len());
        assert!(finer[0].mesh.check_closed().is_ok());
        let better = finer[0].mesh.volume_nm3() / 1.0e18;
        assert!((better - exact).abs() < (volume - exact).abs());
    }

    #[test]
    fn weights_that_are_not_above_zero_a_curve_with_no_form_and_the_limit_of_pieces_are_refused() {
        let text = file(&quarter_block(W));
        let l = limits();
        let flat = file(&quarter_block("0."));
        let why = refused(&flat, &l);
        assert!(
            why.contains("[PHOENIX-CAD-072]") && why.contains("weight") && why.contains("#324"),
            "{why}"
        );
        let negative = file(&quarter_block("-1."));
        assert!(refused(&negative, &l).contains("[PHOENIX-CAD-072]"));
        // the arc written with no knots and no form to make them is refused by its edge
        let uniform = changed(
            &text,
            "B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)",
            "",
        );
        let why = refused(&uniform, &l);
        assert!(
            why.contains("[PHOENIX-CAD-072]")
                && why.contains("has no knots")
                && why.contains("#50"),
            "{why}"
        );
        // too few weights, and weights that are not numbers
        let few = changed(
            &text,
            "(1.,0.7071067811865476,1.))",
            "(1.,0.7071067811865476))",
        );
        assert!(refused(&few, &l).contains("[PHOENIX-CAD-072]"));
        let words = changed(&text, "(1.,0.7071067811865476,1.))", "(1.,'a',1.))");
        assert!(refused(&words, &l).contains("[PHOENIX-CAD-072]"));
        // the straight pieces of an arc are limited
        let mut few_pieces = limits();
        few_pieces.spline.max_pieces = 4;
        let why = refused(&text, &few_pieces);
        assert!(
            why.contains("[PHOENIX-CAD-073]") && why.contains("pieces"),
            "{why}"
        );
        // an edge that runs the wrong way along its curve is refused, and one whose vertex is off it
        let wrong = changed(
            &text,
            "#50=EDGE_CURVE('',#21,#22,#30,.T.);",
            "#50=EDGE_CURVE('',#21,#22,#30,.F.);",
        );
        assert!(refused(&wrong, &l).contains("against") || refused(&wrong, &l).contains("along"));
        // the first vertex of an arc that is another point of the file is not on its curve
        let off = changed(
            &text,
            "#21=VERTEX_POINT('',#11);",
            "#21=VERTEX_POINT('',#12);",
        );
        assert!(read_step(&off, &l).is_err());
    }

    /// The roof of the block as a surface that is written with no knots, of the given form (such
    /// as `UNIFORM_SURFACE`), with a net of as many points along each side as `xs` has, put at
    /// those places and flat at `z`.
    fn made_top(form: &str, degree: usize, xs: &[f64], z: f64) -> Vec<String> {
        let mut t = Vec::new();
        let mut rows = Vec::new();
        for (i, x) in xs.iter().enumerate() {
            let mut row = Vec::new();
            for (j, y) in xs.iter().enumerate() {
                let id = 310 + i * xs.len() + j;
                t.push(format!("#{id}=CARTESIAN_POINT('',({x:?},{y:?},{z:?}));"));
                row.push(format!("#{id}"));
            }
            rows.push(format!("({})", row.join(",")));
        }
        t.push(format!(
            "#300={form}('top',{degree},{degree},({}),.UNSPECIFIED.,.F.,.F.,.F.);",
            rows.join(",")
        ));
        t
    }

    fn thirds() -> Vec<f64> {
        (0..4u8).map(|i| 20.0 * f64::from(i) / 3.0).collect()
    }

    #[test]
    fn a_surface_written_with_no_knots_has_the_knots_of_its_form() {
        let l = limits();
        let known = read_step(&file(&block(&flat_top(10.0))), &l).unwrap();
        // four points of the degree three: a Bezier and a quasi-uniform surface are the one piece
        for form in ["BEZIER_SURFACE", "QUASI_UNIFORM_SURFACE"] {
            let text = file(&block(&made_top(form, 3, &thirds(), 10.0)));
            assert_eq!(read_step(&text, &l).unwrap(), known, "{form}");
        }
        // a uniform surface has knots at the whole numbers, its range is from the 3rd to the 4th
        // and its points are the ones whose weights put the roof where the block has it
        let uniform = file(&block(&made_top(
            "UNIFORM_SURFACE",
            3,
            &[-20.0, 0.0, 20.0, 40.0],
            10.0,
        )));
        let bodies = read_step(&uniform, &l).unwrap();
        assert!(bodies[0].mesh.check_closed().is_ok());
        assert!((bodies[0].mesh.volume_nm3() / 4.0e21 - 1.0).abs() < 1.0e-9);
        assert_eq!(bodies[0].mesh.triangles.len(), 12);
        // five points of the degree three have an inner knot, at the places of their abscissae
        let five = [0.0, 10.0 / 3.0, 10.0, 50.0 / 3.0, 20.0];
        let quasi = file(&block(&made_top("QUASI_UNIFORM_SURFACE", 3, &five, 10.0)));
        let bodies = read_step(&quasi, &l).unwrap();
        assert!(bodies[0].mesh.check_closed().is_ok());
        assert!((bodies[0].mesh.volume_nm3() / 4.0e21 - 1.0).abs() < 1.0e-9);
        // a degree of 1 is a plane made of pieces and is read as well
        let planar = file(&block(&made_top("UNIFORM_SURFACE", 1, &[0.0, 20.0], 10.0)));
        assert!(read_step(&planar, &l).is_ok());
    }

    #[test]
    fn a_curve_and_a_wall_written_with_no_knots_are_the_ones_with_the_same_knots() {
        let l = limits();
        let text = file(&quarter_block(W));
        let known = read_step(&text, &l).unwrap();
        let curve = "B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)";
        let wall = "B_SPLINE_SURFACE_WITH_KNOTS((3,3),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)";
        for curves in ["QUASI_UNIFORM_CURVE()", "BEZIER_CURVE()"] {
            let one = text.replace(curve, curves);
            assert_eq!(read_step(&one, &l).unwrap(), known, "{curves}");
        }
        let one = text.replace(wall, "QUASI_UNIFORM_SURFACE()");
        assert_eq!(read_step(&one, &l).unwrap(), known);
        // with the curves and the wall both
        let both = text
            .replace(curve, "BEZIER_CURVE()")
            .replace(wall, "QUASI_UNIFORM_SURFACE()");
        assert_eq!(read_step(&both, &l).unwrap(), known);
        // a wall with no knots and no form is refused by name
        let none = text.replace(wall, "");
        let why = refused(&none, &l);
        assert!(
            why.contains("[PHOENIX-CAD-072]")
                && why.contains("has no knots")
                && why.contains("#324"),
            "{why}"
        );
    }

    #[test]
    fn a_form_that_does_not_fit_its_points_and_the_limits_of_the_knots_are_refused() {
        let l = limits();
        // a Bezier surface has one point more than its degree
        let five = [0.0, 5.0, 10.0, 15.0, 20.0];
        let why = refused(
            &file(&block(&made_top("BEZIER_SURFACE", 3, &five, 10.0))),
            &l,
        );
        assert!(
            why.contains("[PHOENIX-CAD-072]") && why.contains("Bezier"),
            "{why}"
        );
        let four = thirds();
        let base = |degree: usize| file(&block(&made_top("UNIFORM_SURFACE", degree, &four, 10.0)));
        // a degree of 0, and a degree that the points are too few for
        for degree in [0usize, 4, 9] {
            let why = refused(&base(degree), &l);
            assert!(
                why.contains("[PHOENIX-CAD-072]") && why.contains("#191"),
                "{degree}: {why}"
            );
        }
        // a degree of a billion makes no knots and does not wait
        let why = refused(&base(1_000_000_000), &l);
        assert!(why.contains("[PHOENIX-CAD-073]"), "{why}");
        // the limits of the degree and of the knots hold for the knots that a form makes
        let mut small = limits();
        small.spline.max_degree = 2;
        assert!(refused(&base(3), &small).contains("[PHOENIX-CAD-073]"));
        let mut few = limits();
        few.spline.max_knots = 5;
        assert!(refused(&base(3), &few).contains("[PHOENIX-CAD-073]"));
        // a standalone form that stops short is cut short and refused, never a panic
        let text = base(3);
        let start = text.find("#300=UNIFORM_SURFACE").unwrap();
        let end = text.find("ENDSEC;\nEND").unwrap();
        for at in (start..end).step_by(5) {
            let mut cut = at;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            let _ = read_step(&text[..cut], &l);
        }
    }

    /// The wall of a cylinder of radius 10 about the z axis from `z = 0` to `z = 20`, as the
    /// entity `#id` and the nine by two points of its net: a rational surface of the degrees 2 and
    /// 1 that closes on itself, the circle being the usual nine points with the weights of the
    /// diagonals at the square root of a half.
    fn round_wall(id: usize) -> Vec<String> {
        let ring = [
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (-1.0, 1.0),
            (-1.0, 0.0),
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
            (1.0, 0.0),
        ];
        let mut d = Vec::new();
        let mut rows = Vec::new();
        let mut weights = Vec::new();
        for (k, (x, y)) in ring.iter().enumerate() {
            for (z, at) in [(0.0, 500 + 2 * k), (20.0, 501 + 2 * k)] {
                d.push(format!(
                    "#{at}=CARTESIAN_POINT('',({:?},{:?},{z:?}));",
                    x * 10.0,
                    y * 10.0
                ));
            }
            rows.push(format!("(#{},#{})", 500 + 2 * k, 501 + 2 * k));
            let w = if k % 2 == 1 { W } else { "1." };
            weights.push(format!("({w},{w})"));
        }
        d.push(format!(
            "#{id}=(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,1,({}),.UNSPECIFIED.,.T.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,2,2,2,3),(2,2),(0.,0.25,0.5,0.75,1.),(0.,1.),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE());",
            rows.join(","),
            weights.join(",")
        ));
        d
    }

    /// A cylinder of radius 10 and height 20 whose wall is the closed B-spline surface, with a seam
    /// edge or, when `seamless`, as two bounds that are the two circles.
    fn cylinder(seamless: bool) -> Vec<String> {
        let mut d: Vec<String> = [
            "#1=CARTESIAN_POINT('',(0.,0.,0.));",
            "#2=CARTESIAN_POINT('',(0.,0.,20.));",
            "#3=DIRECTION('',(0.,0.,1.));",
            "#4=DIRECTION('',(1.,0.,0.));",
            "#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);",
            "#6=AXIS2_PLACEMENT_3D('',#2,#3,#4);",
            "#7=CIRCLE('',#5,10.);",
            "#10=CARTESIAN_POINT('',(10.,0.,0.));",
            "#11=VERTEX_POINT('',#10);",
            "#12=EDGE_CURVE('',#11,#11,#7,.T.);",
            "#13=PLANE('',#5);",
            "#20=ORIENTED_EDGE('',*,*,#12,.F.);",
            "#21=EDGE_LOOP('',(#20));",
            "#22=FACE_OUTER_BOUND('',#21,.T.);",
            "#23=ADVANCED_FACE('',(#22),#13,.F.);",
            "#30=LINE('',#10,#31);",
            "#31=VECTOR('',#3,1.);",
            "#40=CARTESIAN_POINT('',(10.,0.,20.));",
            "#41=VERTEX_POINT('',#40);",
            "#42=CIRCLE('',#6,10.);",
            "#43=EDGE_CURVE('',#41,#41,#42,.T.);",
            "#44=EDGE_CURVE('',#11,#41,#30,.T.);",
            "#45=PLANE('',#6);",
            "#46=ORIENTED_EDGE('',*,*,#43,.T.);",
            "#47=EDGE_LOOP('',(#46));",
            "#48=FACE_OUTER_BOUND('',#47,.T.);",
            "#49=ADVANCED_FACE('',(#48),#45,.T.);",
            "#50=ORIENTED_EDGE('',*,*,#12,.T.);",
            "#51=ORIENTED_EDGE('',*,*,#44,.T.);",
            "#52=ORIENTED_EDGE('',*,*,#43,.F.);",
            "#53=ORIENTED_EDGE('',*,*,#44,.F.);",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        d.extend(round_wall(55));
        if seamless {
            d.push("#54=EDGE_LOOP('',(#50));".to_owned());
            d.push("#56=FACE_OUTER_BOUND('',#54,.T.);".to_owned());
            d.push("#58=EDGE_LOOP('',(#52));".to_owned());
            d.push("#59=FACE_BOUND('',#58,.T.);".to_owned());
            d.push("#57=ADVANCED_FACE('',(#56,#59),#55,.T.);".to_owned());
        } else {
            d.push("#54=EDGE_LOOP('',(#50,#51,#52,#53));".to_owned());
            d.push("#56=FACE_OUTER_BOUND('',#54,.T.);".to_owned());
            d.push("#57=ADVANCED_FACE('',(#56),#55,.T.);".to_owned());
        }
        d.push("#60=CLOSED_SHELL('',(#23,#49,#57));".to_owned());
        d.push("#61=MANIFOLD_SOLID_BREP('round',#60);".to_owned());
        d
    }

    /// A sector of 90 degrees of the same cylinder, from minus 45 to plus 45 degrees, so that its
    /// wall crosses the seam of the surface (at 0 degrees); the sides and the lids are flat.
    fn wedge() -> Vec<String> {
        let a = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let mut d: Vec<String> = vec![
            "#10=CARTESIAN_POINT('',(0.,0.,0.));".to_owned(),
            format!("#11=CARTESIAN_POINT('',({a:?},{:?},0.));", -a),
            format!("#12=CARTESIAN_POINT('',({a:?},{a:?},0.));"),
            "#13=CARTESIAN_POINT('',(0.,0.,20.));".to_owned(),
            format!("#14=CARTESIAN_POINT('',({a:?},{:?},20.));", -a),
            format!("#15=CARTESIAN_POINT('',({a:?},{a:?},20.));"),
        ];
        for k in 0..6 {
            d.push(format!("#{}=VERTEX_POINT('',#{});", 20 + k, 10 + k));
        }
        for line in [
            "#40=DIRECTION('',(0.,0.,1.));",
            "#41=VECTOR('',#40,1.);",
            "#43=DIRECTION('',(1.,0.,0.));",
            "#44=AXIS2_PLACEMENT_3D('',#10,#40,#43);",
            "#45=AXIS2_PLACEMENT_3D('',#13,#40,#43);",
            "#30=CIRCLE('',#44,10.);",
            "#31=CIRCLE('',#45,10.);",
            "#32=LINE('',#10,#41);",
            "#50=EDGE_CURVE('',#21,#22,#30,.T.);",
            "#51=EDGE_CURVE('',#24,#25,#31,.T.);",
            "#52=EDGE_CURVE('',#20,#21,#32,.T.);",
            "#53=EDGE_CURVE('',#20,#22,#32,.T.);",
            "#54=EDGE_CURVE('',#23,#24,#32,.T.);",
            "#55=EDGE_CURVE('',#23,#25,#32,.T.);",
            "#56=EDGE_CURVE('',#20,#23,#32,.T.);",
            "#57=EDGE_CURVE('',#21,#24,#32,.T.);",
            "#58=EDGE_CURVE('',#22,#25,#32,.T.);",
        ] {
            d.push(line.to_owned());
        }
        d.extend(round_wall(60));
        for (id, normal) in [
            (70, "(0.,0.,-1.)".to_owned()),
            (71, "(0.,0.,1.)".to_owned()),
            (72, format!("({:?},{:?},0.)", -s, -s)),
            (73, format!("({:?},{s:?},0.)", -s)),
        ] {
            d.push(format!("#{id}=DIRECTION('',{normal});"));
            d.push(format!("#{}=AXIS2_PLACEMENT_3D('',#10,#{id},$);", id + 10));
            d.push(format!("#{}=PLANE('',#{});", id + 20, id + 10));
        }
        let faces: [(&[(usize, bool)], usize); 5] = [
            (&[(53, true), (50, false), (52, false)], 90),
            (&[(54, true), (51, true), (55, false)], 91),
            (&[(52, true), (57, true), (54, false), (56, false)], 92),
            (&[(53, false), (56, true), (55, true), (58, false)], 93),
            (&[(50, true), (58, true), (51, false), (57, false)], 60),
        ];
        let mut ids = Vec::new();
        for (f, (edges, surface)) in faces.iter().enumerate() {
            let mut oriented = Vec::new();
            for (n, (edge, forward)) in edges.iter().enumerate() {
                let id = 200 + f * 10 + n;
                d.push(format!(
                    "#{id}=ORIENTED_EDGE('',*,*,#{edge},{});",
                    if *forward { ".T." } else { ".F." }
                ));
                oriented.push(format!("#{id}"));
            }
            d.push(format!(
                "#{}=EDGE_LOOP('',({}));",
                300 + f,
                oriented.join(",")
            ));
            d.push(format!(
                "#{}=FACE_OUTER_BOUND('',#{},.T.);",
                310 + f,
                300 + f
            ));
            d.push(format!(
                "#{}=ADVANCED_FACE('',(#{}),#{surface},.T.);",
                320 + f,
                310 + f
            ));
            ids.push(format!("#{}", 320 + f));
        }
        d.push(format!("#400=CLOSED_SHELL('',({}));", ids.join(",")));
        d.push("#401=MANIFOLD_SOLID_BREP('wedge',#400);".to_owned());
        d
    }

    #[test]
    fn a_wall_that_closes_on_itself_is_read_across_its_seam_and_the_solid_is_closed() {
        let l = limits();
        let exact = std::f64::consts::PI * 100.0 * 20.0;
        // the whole wall, with its seam edge walked there and back
        let text = file(&cylinder(false));
        let bodies = read_step(&text, &l).unwrap();
        assert_eq!(bodies[0].name, "round");
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let volume = mesh.volume_nm3() / 1.0e18;
        assert!((volume - exact).abs() / exact < 0.01, "{volume} {exact}");
        // every corner of the wall is on the cylinder or on a lid
        for v in &mesh.vertices {
            let (x, y, z) = (v[0] / 1.0e6, v[1] / 1.0e6, v[2] / 1.0e6);
            let radius = x.hypot(y);
            assert!(
                radius <= 10.02 && (radius >= 9.9 || z.abs() < 1.0e-6 || (z - 20.0).abs() < 1.0e-6),
                "{x} {y} {z}"
            );
        }
        // the same file gives the same solid every time
        assert_eq!(read_step(&text, &l).unwrap(), bodies);
        // a sector whose wall crosses the seam
        let sector = file(&wedge());
        let bodies = read_step(&sector, &l).unwrap();
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let volume = mesh.volume_nm3() / 1.0e18;
        assert!(
            (volume - exact / 4.0).abs() / (exact / 4.0) < 0.01,
            "{volume}"
        );
        // a finer tolerance cuts it finer and the solid stays closed
        let mut fine = limits();
        fine.spline.tolerance_um = 1;
        let finer = read_step(&sector, &fine).unwrap();
        assert!(finer[0].mesh.triangles.len() > mesh.triangles.len());
        assert!(finer[0].mesh.check_closed().is_ok());
        // a limit on the triangles holds across the seam
        let mut few = limits();
        few.max_triangles = 40;
        assert!(refused(&sector, &few).contains("triangles"));
    }

    #[test]
    fn a_wall_with_two_circles_and_no_seam_edge_is_refused_by_name_and_code() {
        let why = refused(&file(&cylinder(true)), &limits());
        assert!(
            why.contains("[PHOENIX-CAD-072]") && why.contains("#57") && why.contains("goes round"),
            "{why}"
        );
    }

    #[test]
    fn a_file_cut_short_inside_a_closed_wall_is_refused_and_does_not_panic() {
        let text = file(&wedge());
        let start = text.find("#500=").unwrap();
        let end = text.find("ENDSEC;\nEND").unwrap();
        for at in (start..end).step_by(11) {
            let mut cut = at;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            let _ = read_step(&text[..cut], &limits());
        }
    }

    /// The entities of a solid with the one of `id` (the wall) taken out and `entities` put in.
    fn with_wall(solid: Vec<String>, id: usize, entities: &[&str]) -> Vec<String> {
        let prefix = format!("#{id}=");
        let mut out: Vec<String> = solid
            .into_iter()
            .filter(|l| !l.starts_with(&prefix))
            .collect();
        out.extend(entities.iter().map(|s| (*s).to_owned()));
        out
    }

    /// The wall of the cylinder as the surface of linear extrusion of its lower circle.
    fn extruded_wall(solid: Vec<String>, id: usize, circle: usize, up: usize) -> Vec<String> {
        let vector = "#62=VECTOR('',#UP,20.);".replace("UP", &up.to_string());
        let wall = format!("#{id}=SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#62);");
        with_wall(solid, id, &[vector.as_str(), wall.as_str()])
    }

    /// The wall of the cylinder as the surface of revolution of a straight B-spline curve between
    /// the points `ends` about the axis whose point and direction are `axis`.
    fn revolved_wall(
        solid: Vec<String>,
        id: usize,
        ends: (usize, usize),
        axis: (usize, usize),
    ) -> Vec<String> {
        let curve = format!(
            "#62=B_SPLINE_CURVE_WITH_KNOTS('',1,(#{},#{}),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.);",
            ends.0, ends.1
        );
        let place = format!("#63=AXIS1_PLACEMENT('',#{},#{});", axis.0, axis.1);
        let wall = format!("#{id}=SURFACE_OF_REVOLUTION('',#62,#63);");
        with_wall(solid, id, &[curve.as_str(), place.as_str(), wall.as_str()])
    }

    #[test]
    fn a_roof_that_is_the_extrusion_of_a_straight_b_spline_gives_the_exact_closed_solid() {
        // a quadratic curve along the front edge of the roof, moved 20 mm towards the back
        let top = [
            "#500=CARTESIAN_POINT('',(0.,0.,10.));",
            "#501=CARTESIAN_POINT('',(10.,0.,10.));",
            "#502=CARTESIAN_POINT('',(20.,0.,10.));",
            "#503=B_SPLINE_CURVE_WITH_KNOTS('',2,(#500,#501,#502),.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.);",
            "#504=DIRECTION('',(0.,1.,0.));",
            "#505=VECTOR('',#504,20.);",
            "#300=SURFACE_OF_LINEAR_EXTRUSION('top',#503,#505);",
        ]
        .map(str::to_owned);
        let text = file(&block(&top));
        let bodies = read_step(&text, &limits()).unwrap();
        assert_eq!(bodies.len(), 1);
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        assert!((mesh.volume_nm3() / 4.0e21 - 1.0).abs() < 1.0e-9);
        assert_eq!(read_step(&text, &limits()).unwrap(), bodies);
        // moved the other way the roof is not where its outline is, and the file is refused
        let down = text.replace(
            "#504=DIRECTION('',(0.,1.,0.));",
            "#504=DIRECTION('',(0.,-1.,0.));",
        );
        assert!(read_step(&down, &limits()).is_err());
    }

    #[test]
    fn a_wall_that_is_swept_is_the_same_wall_as_the_b_spline_surface_of_its_net() {
        let l = limits();
        let exact = std::f64::consts::PI * 100.0 * 20.0;
        let net = read_step(&file(&cylinder(false)), &l).unwrap();
        // the lower circle of the cylinder (#7) moved 20 mm along its axis (#3)
        let extruded = file(&extruded_wall(cylinder(false), 55, 7, 3));
        // the straight curve from (10, 0, 0) to (10, 0, 20) turned about the axis through the origin
        let revolved = file(&revolved_wall(cylinder(false), 55, (10, 40), (1, 3)));
        for text in [extruded, revolved] {
            let bodies = read_step(&text, &l).unwrap();
            let mesh = &bodies[0].mesh;
            assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
            let volume = mesh.volume_nm3() / 1.0e18;
            assert!((volume - exact).abs() / exact < 0.01, "{volume} {exact}");
            // the net is the same, so the cutting is the same
            assert_eq!(mesh.triangles.len(), net[0].mesh.triangles.len());
            assert!((mesh.volume_nm3() / net[0].mesh.volume_nm3() - 1.0).abs() < 1.0e-9);
            assert_eq!(read_step(&text, &l).unwrap(), bodies);
        }
    }

    #[test]
    fn a_swept_wall_that_crosses_the_seam_is_read_and_a_finer_tolerance_cuts_it_finer() {
        let l = limits();
        let exact = std::f64::consts::PI * 100.0 * 20.0 / 4.0;
        let mut fine = limits();
        fine.spline.tolerance_um = 1;
        let extruded = file(&extruded_wall(wedge(), 60, 30, 40));
        let mut revolved_solid = wedge();
        revolved_solid.push("#66=CARTESIAN_POINT('',(10.,0.,0.));".to_owned());
        revolved_solid.push("#67=CARTESIAN_POINT('',(10.,0.,20.));".to_owned());
        let revolved = file(&revolved_wall(revolved_solid, 60, (66, 67), (10, 40)));
        for text in [extruded, revolved] {
            let bodies = read_step(&text, &l).unwrap();
            let mesh = &bodies[0].mesh;
            assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
            let volume = mesh.volume_nm3() / 1.0e18;
            assert!((volume - exact).abs() / exact < 0.01, "{volume}");
            let finer = read_step(&text, &fine).unwrap();
            assert!(finer[0].mesh.triangles.len() > mesh.triangles.len());
            assert!(finer[0].mesh.check_closed().is_ok());
        }
    }

    #[test]
    fn a_sweep_that_is_not_valid_or_is_over_a_limit_is_refused_with_its_code_and_the_entity() {
        let l = limits();
        // a straight line has no ends to sweep
        let line = with_wall(
            cylinder(false),
            55,
            &[
                "#62=VECTOR('',#3,20.);",
                "#55=SURFACE_OF_LINEAR_EXTRUSION('',#30,#62);",
            ],
        );
        let why = refused(&file(&line), &l);
        assert!(
            why.contains("[PHOENIX-CAD-072]") && why.contains("#55") && why.contains("LINE"),
            "{why}"
        );
        // a vector with no length
        let flat = with_wall(
            cylinder(false),
            55,
            &[
                "#62=VECTOR('',#3,0.);",
                "#55=SURFACE_OF_LINEAR_EXTRUSION('',#7,#62);",
            ],
        );
        assert!(refused(&file(&flat), &l).contains("[PHOENIX-CAD-072]"));
        // a revolution about something that is not an axis
        let bad = with_wall(
            cylinder(false),
            55,
            &[
                "#62=B_SPLINE_CURVE_WITH_KNOTS('',1,(#10,#40),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.);",
                "#55=SURFACE_OF_REVOLUTION('',#62,#3);",
            ],
        );
        assert!(refused(&file(&bad), &l).contains("#55"));
        // a net over the limit of control points of the settings
        let swept = file(&extruded_wall(cylinder(false), 55, 7, 3));
        let mut few = limits();
        few.spline.max_control = 17;
        assert!(refused(&swept, &few).contains("[PHOENIX-CAD-073]"));
        // a limit on the triangles holds for a swept wall too
        let mut small = limits();
        small.max_triangles = 40;
        assert!(refused(&swept, &small).contains("triangles"));
    }

    #[test]
    fn a_file_cut_short_inside_a_swept_wall_is_refused_and_does_not_panic() {
        for text in [
            file(&extruded_wall(cylinder(false), 55, 7, 3)),
            file(&revolved_wall(cylinder(false), 55, (10, 40), (1, 3))),
        ] {
            let start = text.find("#62=").unwrap();
            let end = text.find("ENDSEC;\nEND").unwrap();
            for at in (start..end).step_by(7) {
                let mut cut = at;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                let _ = read_step(&text[..cut], &limits());
            }
        }
    }

    /// The nine corners of the square that holds a circle, as the offsets along the two axes and the
    /// weight of each, in the order of a rational circle that goes once round.
    fn turn() -> [(f64, f64, f64); 9] {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        [
            (1.0, 0.0, 1.0),
            (1.0, 1.0, s),
            (0.0, 1.0, 1.0),
            (-1.0, 1.0, s),
            (-1.0, 0.0, 1.0),
            (-1.0, -1.0, s),
            (0.0, -1.0, 1.0),
            (1.0, -1.0, s),
            (1.0, 0.0, 1.0),
        ]
    }

    /// A closed rational B-spline surface as the entity `#id`: for each ring `i` of the nine of
    /// `u` (counter-clockwise about the z axis from the x axis) the points `j` of `v` given as
    /// `(distance from the axis, height, weight)`, the knots of `v` being `knots` with the
    /// multiplicities `mults`. The points are numbered from 600.
    fn rational_patch(
        id: usize,
        line: &[(f64, f64, f64)],
        mults: &str,
        knots: &str,
    ) -> Vec<String> {
        let mut d = Vec::new();
        let mut rows = Vec::new();
        let mut weights = Vec::new();
        for (i, (cx, cy, f)) in turn().iter().enumerate() {
            let mut row = Vec::new();
            let mut row_weights = Vec::new();
            for (j, (rho, z, g)) in line.iter().enumerate() {
                let at = 600 + i * line.len() + j;
                d.push(format!(
                    "#{at}=CARTESIAN_POINT('',({:?},{:?},{:?}));",
                    rho * cx + 0.0,
                    rho * cy + 0.0,
                    z + 0.0
                ));
                row.push(format!("#{at}"));
                row_weights.push(format!("{:?}", f * g));
            }
            rows.push(format!("({})", row.join(",")));
            weights.push(format!("({})", row_weights.join(",")));
        }
        d.push(format!(
            "#{id}=(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,2,({}),.UNSPECIFIED.,.T.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,2,2,2,3),({mults}),(0.,0.25,0.5,0.75,1.),({knots}),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE());",
            rows.join(","),
            weights.join(",")
        ));
        d
    }

    /// The sphere of radius 10 about the origin as the entity `#55`, from the south pole to the
    /// north pole along `v`, and the meridian at the angle zero as the rational curve `#30` of its
    /// five points.
    fn sphere_patch() -> Vec<String> {
        let (r, s) = (10.0, std::f64::consts::FRAC_1_SQRT_2);
        let meridian = [
            (0.0, -r, 1.0),
            (r, -r, s),
            (r, 0.0, 1.0),
            (r, r, s),
            (0.0, r, 1.0),
        ];
        let mut d = rational_patch(55, &meridian, "3,2,3", "0.,0.5,1.");
        let points: Vec<String> = (0..5).map(|j| format!("#{}", 600 + j)).collect();
        let weights: Vec<String> = meridian.iter().map(|m| format!("{:?}", m.2)).collect();
        d.push(format!(
            "#30=(BOUNDED_CURVE()B_SPLINE_CURVE(2,({}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,0.5,1.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''));",
            points.join(","),
            weights.join(",")
        ));
        d
    }

    /// The belt of the sphere of radius 10 between the heights minus 6 and 6, closed by two flat
    /// lids: the wall is the rational patch of the whole sphere, bounded by the two circles of
    /// radius 8 and the meridian walked there and back, so that no pole is on its outline.
    fn sphere_belt() -> Vec<String> {
        let mut d: Vec<String> = [
            "#1=CARTESIAN_POINT('',(0.,0.,-6.));",
            "#2=CARTESIAN_POINT('',(0.,0.,6.));",
            "#3=DIRECTION('',(0.,0.,1.));",
            "#4=DIRECTION('',(1.,0.,0.));",
            "#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);",
            "#6=AXIS2_PLACEMENT_3D('',#2,#3,#4);",
            "#7=CIRCLE('',#5,8.);",
            "#10=CARTESIAN_POINT('',(8.,0.,-6.));",
            "#11=VERTEX_POINT('',#10);",
            "#12=EDGE_CURVE('',#11,#11,#7,.T.);",
            "#13=PLANE('',#5);",
            "#20=ORIENTED_EDGE('',*,*,#12,.F.);",
            "#21=EDGE_LOOP('',(#20));",
            "#22=FACE_OUTER_BOUND('',#21,.T.);",
            "#23=ADVANCED_FACE('',(#22),#13,.F.);",
            "#40=CARTESIAN_POINT('',(8.,0.,6.));",
            "#41=VERTEX_POINT('',#40);",
            "#42=CIRCLE('',#6,8.);",
            "#43=EDGE_CURVE('',#41,#41,#42,.T.);",
            "#44=EDGE_CURVE('',#11,#41,#30,.T.);",
            "#45=PLANE('',#6);",
            "#46=ORIENTED_EDGE('',*,*,#43,.T.);",
            "#47=EDGE_LOOP('',(#46));",
            "#48=FACE_OUTER_BOUND('',#47,.T.);",
            "#49=ADVANCED_FACE('',(#48),#45,.T.);",
            "#50=ORIENTED_EDGE('',*,*,#12,.T.);",
            "#51=ORIENTED_EDGE('',*,*,#44,.T.);",
            "#52=ORIENTED_EDGE('',*,*,#43,.F.);",
            "#53=ORIENTED_EDGE('',*,*,#44,.F.);",
            "#54=EDGE_LOOP('',(#50,#51,#52,#53));",
            "#56=FACE_OUTER_BOUND('',#54,.T.);",
            "#57=ADVANCED_FACE('',(#56),#55,.T.);",
            "#60=CLOSED_SHELL('',(#23,#49,#57));",
            "#61=MANIFOLD_SOLID_BREP('belt',#60);",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        d.extend(sphere_patch());
        d
    }

    /// The tube of a ring: a circle of radius 5 about the point `(20, 0, 0)` in the plane of the x
    /// and z axes, as nine points `(distance from the axis, height, weight)` of `v`.
    fn tube() -> Vec<(f64, f64, f64)> {
        turn()
            .iter()
            .map(|(tx, tz, g)| (20.0 + 5.0 * tx, 5.0 * tz, *g))
            .collect()
    }

    /// A ring (a torus of radius 20 and tube of radius 5 about the z axis) of one face with no
    /// pole: the face is bounded by the circle of the tube and the circle of the outer equator,
    /// each walked there and back, and its surface is the entity `#30`, given by the caller.
    fn ring(surface: Vec<String>) -> Vec<String> {
        let mut d: Vec<String> = [
            "#1=CARTESIAN_POINT('',(0.,0.,0.));",
            "#2=CARTESIAN_POINT('',(20.,0.,0.));",
            "#3=DIRECTION('',(0.,0.,1.));",
            "#4=DIRECTION('',(1.,0.,0.));",
            "#5=DIRECTION('',(0.,-1.,0.));",
            "#6=AXIS2_PLACEMENT_3D('',#1,#3,#4);",
            "#7=AXIS2_PLACEMENT_3D('',#2,#5,#4);",
            "#8=CIRCLE('',#6,25.);",
            "#9=CIRCLE('',#7,5.);",
            "#10=CARTESIAN_POINT('',(25.,0.,0.));",
            "#11=VERTEX_POINT('',#10);",
            "#12=EDGE_CURVE('',#11,#11,#8,.T.);",
            "#13=EDGE_CURVE('',#11,#11,#9,.T.);",
            "#20=ORIENTED_EDGE('',*,*,#12,.T.);",
            "#21=ORIENTED_EDGE('',*,*,#13,.T.);",
            "#22=ORIENTED_EDGE('',*,*,#12,.F.);",
            "#23=ORIENTED_EDGE('',*,*,#13,.F.);",
            "#24=EDGE_LOOP('',(#20,#21,#22,#23));",
            "#25=FACE_OUTER_BOUND('',#24,.T.);",
            "#26=ADVANCED_FACE('',(#25),#30,.T.);",
            "#27=CLOSED_SHELL('',(#26));",
            "#28=MANIFOLD_SOLID_BREP('ring',#27);",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        d.extend(surface);
        d
    }

    /// The volume of a ring of radius 20 and tube of radius 5.
    const RING_MM3: f64 = 2.0 * std::f64::consts::PI * std::f64::consts::PI * 20.0 * 25.0;

    #[test]
    fn a_belt_of_a_rational_sphere_with_no_pole_on_its_outline_is_a_closed_solid_of_its_volume() {
        let l = limits();
        // between the heights of minus 6 and 6 the sphere of radius 10 holds the volume of a belt
        let exact = 2.0 * std::f64::consts::PI * (10.0 * 10.0 * 6.0 - 6.0f64.powi(3) / 3.0);
        let text = file(&sphere_belt());
        let bodies = read_step(&text, &l).unwrap();
        assert_eq!(bodies[0].name, "belt");
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let volume = mesh.volume_nm3() / 1.0e18;
        assert!((volume - exact).abs() / exact < 0.01, "{volume} {exact}");
        // every corner of the wall is on the sphere, on a lid or on a circle of a lid
        for v in &mesh.vertices {
            let (x, y, z) = (v[0] / 1.0e6, v[1] / 1.0e6, v[2] / 1.0e6);
            let radius = (x * x + y * y + z * z).sqrt();
            assert!(
                (radius - 10.0).abs() < 0.02 || z.abs() > 5.999,
                "{x} {y} {z}"
            );
        }
        assert_eq!(read_step(&text, &l).unwrap(), bodies);
        // a finer tolerance cuts it finer and the solid stays closed
        let mut fine = limits();
        fine.spline.tolerance_um = 4;
        fine.max_triangles *= 10;
        let finer = read_step(&text, &fine).unwrap();
        assert!(finer[0].mesh.triangles.len() > mesh.triangles.len());
        assert!(finer[0].mesh.check_closed().is_ok());
        // a limit on the triangles holds
        let mut few = limits();
        few.max_triangles = 40;
        assert!(refused(&text, &few).contains("triangles"));
        // the same tolerance with the limit of the settings is refused by its code, never cut short
        let mut tight = limits();
        tight.spline.tolerance_um = 1;
        if let Err(why) = read_step(&text, &tight) {
            assert!(why.contains("[PHOENIX-CAD-073]"), "{why}");
        }
    }

    #[test]
    fn a_ring_that_is_a_closed_rational_patch_with_no_pole_is_one_closed_face_of_its_volume() {
        let l = limits();
        let patch = rational_patch(30, &tube(), "3,2,2,2,3", "0.,0.25,0.5,0.75,1.");
        let text = file(&ring(patch));
        let bodies = read_step(&text, &l).unwrap();
        assert_eq!(bodies[0].name, "ring");
        let mesh = &bodies[0].mesh;
        assert!(mesh.check_closed().is_ok(), "{:?}", mesh.check_closed());
        let volume = mesh.volume_nm3() / 1.0e18;
        assert!(
            (volume - RING_MM3).abs() / RING_MM3 < 0.02,
            "{volume} {RING_MM3}"
        );
        // the corners are on the ring: 5 mm from the circle of radius 20 in the middle of the tube
        for v in &mesh.vertices {
            let (x, y, z) = (v[0] / 1.0e6, v[1] / 1.0e6, v[2] / 1.0e6);
            let off = ((x.hypot(y) - 20.0).powi(2) + z * z).sqrt();
            assert!((off - 5.0).abs() < 0.05, "{x} {y} {z}");
        }
        assert_eq!(read_step(&text, &l).unwrap(), bodies);
        // the same ring as the surface of revolution of the circle of its tube is the same solid
        let swept = vec![
            "#30=SURFACE_OF_REVOLUTION('',#9,#31);".to_owned(),
            "#31=AXIS1_PLACEMENT('',#1,#3);".to_owned(),
        ];
        let again = read_step(&file(&ring(swept)), &l).unwrap();
        assert_eq!(again[0].mesh.triangles.len(), mesh.triangles.len());
        assert!((again[0].mesh.volume_nm3() / mesh.volume_nm3() - 1.0).abs() < 1.0e-9);
        assert!(again[0].mesh.check_closed().is_ok());
    }

    /// The warnings that the reader of interchange files gives for a STEP file.
    fn warned(text: &str) -> Vec<crate::stlread::ReadWarning> {
        let bytes = text.as_bytes();
        let limits = crate::interchange::ReadLimits::shipped();
        crate::interchange::read_file_checked("part.step", bytes, &limits)
            .unwrap()
            .warnings
    }

    #[test]
    fn a_face_on_a_surface_of_revolution_or_of_extrusion_is_read_with_one_stable_warning() {
        use crate::stlread::ReadWarning::UnverifiedSweptSurface;
        let swept = vec![
            "#30=SURFACE_OF_REVOLUTION('',#9,#31);".to_owned(),
            "#31=AXIS1_PLACEMENT('',#1,#3);".to_owned(),
        ];
        let revolved = file(&ring(swept));
        assert!(read_step_noted(&revolved, &limits()).unwrap().1);
        assert_eq!(warned(&revolved), vec![UnverifiedSweptSurface]);
        assert_eq!(warned(&revolved)[0].name(), "unverified_swept_surface");
        // the mesh is the one that the reader gave before the warning existed
        assert_eq!(
            read_step_noted(&revolved, &limits()).unwrap().0,
            read_step(&revolved, &limits()).unwrap()
        );
        let top = [
            "#500=CARTESIAN_POINT('',(0.,0.,10.));",
            "#501=CARTESIAN_POINT('',(10.,0.,10.));",
            "#502=CARTESIAN_POINT('',(20.,0.,10.));",
            "#503=B_SPLINE_CURVE_WITH_KNOTS('',2,(#500,#501,#502),.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.);",
            "#504=DIRECTION('',(0.,1.,0.));",
            "#505=VECTOR('',#504,20.);",
            "#300=SURFACE_OF_LINEAR_EXTRUSION('top',#503,#505);",
        ]
        .map(str::to_owned);
        assert_eq!(warned(&file(&block(&top))), vec![UnverifiedSweptSurface]);
    }

    #[test]
    fn a_step_file_with_no_swept_face_has_no_such_warning() {
        let flat = file(&block(&flat_top(10.0)));
        assert!(!read_step_noted(&flat, &limits()).unwrap().1);
        assert!(warned(&flat).is_empty());
        let patch = rational_patch(30, &tube(), "3,2,2,2,3", "0.,0.25,0.5,0.75,1.");
        assert!(warned(&file(&ring(patch))).is_empty());
        assert!(warned(&file(&sphere_belt())).is_empty());
    }

    #[test]
    fn the_warning_about_a_swept_face_is_told_in_all_eight_languages() {
        use crate::lang::Lang;
        let w = crate::stlread::ReadWarning::UnverifiedSweptSurface;
        let mut seen = std::collections::BTreeSet::new();
        for lang in Lang::ALL {
            let text = crate::mesh_cli::warning_text(&w, lang);
            assert!(text.contains("STEP"), "{text}");
            assert!(seen.insert(text), "{lang:?} repeats another language");
        }
        assert_eq!(seen.len(), 8);
    }

    #[test]
    fn a_file_cut_short_inside_a_closed_rational_patch_is_refused_and_does_not_panic() {
        for text in [
            file(&sphere_belt()),
            file(&ring(rational_patch(
                30,
                &tube(),
                "3,2,2,2,3",
                "0.,0.25,0.5,0.75,1.",
            ))),
        ] {
            let start = text.find("#600=").unwrap();
            let end = text.find("ENDSEC;\nEND").unwrap();
            for at in (start..end).step_by(97) {
                let mut cut = at;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                let _ = read_step(&text[..cut], &limits());
            }
        }
    }

    /// A short hash of a file's bytes (FNV-1a), to tell a file apart without naming it.
    fn short_hash(bytes: &[u8]) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{:08x}", h >> 32)
    }

    /// The STEP files under a folder, to a depth of eight folders, in a fixed order.
    fn step_files(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<std::path::PathBuf> =
            read.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                if depth < 8 {
                    step_files(&path, depth + 1, out);
                }
            } else if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("step") || x.eq_ignore_ascii_case("stp"))
            {
                out.push(path);
            }
        }
    }

    /// Reads every STEP file under the folder named by `EH3D_CORPUS` and tells how many are read
    /// whole, how many are read but not closed, and how many are refused, by code. It names no file:
    /// a refused file is told by its code and a short hash of its bytes.
    #[test]
    #[ignore = "needs EH3D_CORPUS"]
    fn the_step_files_of_a_private_corpus_are_counted_by_how_they_are_read() {
        let Some(folder) = std::env::var_os("EH3D_CORPUS") else {
            // the workflow of the private samples sets EH3D_CORPUS_REQUIRED: there a missing folder is a failure
            assert!(
                std::env::var_os("EH3D_CORPUS_REQUIRED").is_none(),
                "EH3D_CORPUS is not set and EH3D_CORPUS_REQUIRED is"
            );
            println!("SKIPPED: EH3D_CORPUS is not set");
            return;
        };
        let mut files = Vec::new();
        step_files(std::path::Path::new(&folder), 0, &mut files);
        let l = limits();
        let (mut whole, mut open, mut unreadable) = (0usize, 0usize, 0usize);
        let mut swept = 0usize;
        let mut refused_by_code: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for path in &files {
            let Ok(bytes) = std::fs::read(path) else {
                unreadable += 1;
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            match read_step_noted(&text, &l) {
                Ok((bodies, has_swept)) => {
                    if has_swept {
                        swept += 1;
                        println!("SWEPT {}", short_hash(&bytes));
                    }
                    if bodies.iter().all(|b| b.mesh.check_closed().is_ok()) {
                        whole += 1;
                    } else {
                        open += 1;
                        println!("WARNING {}: a solid is not closed", short_hash(&bytes));
                    }
                }
                Err(why) => {
                    let code = why
                        .find("[PHOENIX-CAD-")
                        .and_then(|at| why.get(at + 1..at + 1 + "PHOENIX-CAD-000".len()))
                        .unwrap_or("NO-CODE")
                        .to_owned();
                    println!("REFUSED {code} {}", short_hash(&bytes));
                    *refused_by_code.entry(code).or_insert(0) += 1;
                }
            }
        }
        println!(
            "CORPUS files={} whole={whole} open={open} unreadable={unreadable} swept_warning={swept} refused={:?}",
            files.len(),
            refused_by_code
        );
        println!(
            "CORPUS-COUNT the_step_files_of_a_private_corpus_are_counted_by_how_they_are_read read={} unreadable={unreadable}",
            files.len() - unreadable
        );
        // a folder with no STEP file in it, or one that cannot be read, proves nothing: the test fails
        assert_eq!(
            unreadable, 0,
            "{unreadable} files of the private folder could not be read"
        );
        assert!(
            !files.is_empty(),
            "no STEP file was read, the private folder holds none"
        );
    }
}
