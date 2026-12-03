// SPDX-License-Identifier: GPL-3.0-or-later
//! The B-spline curves and surfaces of a STEP file: reading their entities, the corners of an edge
//! that lies on a curve and the triangles of a face that lies on a surface. The mathematics, the
//! limits and the cutting are in [`crate::step_spline`].
//!
//! The entities are the `B_SPLINE_CURVE_WITH_KNOTS` and the `B_SPLINE_SURFACE_WITH_KNOTS`, alone
//! or as the parts of an entity of several names that also holds the `RATIONAL_B_SPLINE_CURVE` or
//! `RATIONAL_B_SPLINE_SURFACE` with the weights (the way programs write a rational B-spline). A
//! B-spline written without its knots (uniform, quasi-uniform or Bezier) is refused by name.

use super::{Arg, Entity, Reader, StepLimits};
use crate::mesh::{Builder, P3};
use crate::step_spline::{self as sp, Corner, Curve, Surface};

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

/// Whether the entity is a B-spline curve (or one that is not read because it has no knots).
pub(super) fn is_curve(e: &Entity) -> bool {
    CURVES.iter().any(|n| part(e, n).is_some())
}

/// Whether the entity is a B-spline surface (or one that is not read because it has no knots).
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
    multiplicities: Option<&'a Arg>,
    knots: Option<&'a Arg>,
    weights: Option<&'a Arg>,
}

fn curve_parts(e: &Entity) -> Result<CurveParts<'_>, String> {
    if e.name == "B_SPLINE_CURVE_WITH_KNOTS" {
        return Ok(CurveParts {
            degree: e.args.get(1),
            points: e.args.get(2),
            multiplicities: e.args.get(6),
            knots: e.args.get(7),
            weights: None,
        });
    }
    let base = part(e, "B_SPLINE_CURVE").filter(|_| e.name.is_empty());
    let knots = part(e, "B_SPLINE_CURVE_WITH_KNOTS");
    let (Some(base), Some(knots)) = (base, knots) else {
        return Err(sp::refused(&format!(
            "{} has no knots, and only B_SPLINE_CURVE_WITH_KNOTS is read (a uniform, quasi-uniform or Bezier curve is not)",
            named(e)
        )));
    };
    Ok(CurveParts {
        degree: base.first(),
        points: base.get(1),
        multiplicities: knots.first(),
        knots: knots.get(1),
        weights: part(e, "RATIONAL_B_SPLINE_CURVE").and_then(|w| w.first()),
    })
}

struct SurfaceParts<'a> {
    degrees: (Option<&'a Arg>, Option<&'a Arg>),
    points: Option<&'a Arg>,
    multiplicities: (Option<&'a Arg>, Option<&'a Arg>),
    knots: (Option<&'a Arg>, Option<&'a Arg>),
    weights: Option<&'a Arg>,
}

fn surface_parts(e: &Entity) -> Result<SurfaceParts<'_>, String> {
    if e.name == "B_SPLINE_SURFACE_WITH_KNOTS" {
        return Ok(SurfaceParts {
            degrees: (e.args.get(1), e.args.get(2)),
            points: e.args.get(3),
            multiplicities: (e.args.get(8), e.args.get(9)),
            knots: (e.args.get(10), e.args.get(11)),
            weights: None,
        });
    }
    let base = part(e, "B_SPLINE_SURFACE").filter(|_| e.name.is_empty());
    let knots = part(e, "B_SPLINE_SURFACE_WITH_KNOTS");
    let (Some(base), Some(knots)) = (base, knots) else {
        return Err(sp::refused(&format!(
            "{} has no knots, and only B_SPLINE_SURFACE_WITH_KNOTS is read (a uniform, quasi-uniform or Bezier surface is not)",
            named(e)
        )));
    };
    Ok(SurfaceParts {
        degrees: (base.first(), base.get(1)),
        points: base.get(2),
        multiplicities: (knots.first(), knots.get(1)),
        knots: (knots.get(2), knots.get(3)),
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
        let (max_control, max_knots) = (lim.max_control as usize, lim.max_knots as usize);
        let degree = whole(parts.degree, "the degree of the curve")?;
        let refs = point_refs(parts.points, max_control)?;
        let multiplicities = wholes(parts.multiplicities, "the multiplicities", max_knots)?;
        let knots = numbers(parts.knots, "the knots", max_knots)?;
        let weights = match parts.weights {
            Some(w) => Some(numbers(Some(w), "the weights", max_control)?),
            None => None,
        };
        let knots = sp::expand_knots(
            "of the curve",
            degree,
            refs.len(),
            &multiplicities,
            &knots,
            lim,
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
        let (max_control, max_knots) = (lim.max_control as usize, lim.max_knots as usize);
        let du = whole(parts.degrees.0, "the degree of the surface along u")?;
        let dv = whole(parts.degrees.1, "the degree of the surface along v")?;
        let rows = net_refs(parts.points, max_control)?;
        let (nu, nv) = (rows.len(), rows[0].len());
        let umult = wholes(
            parts.multiplicities.0,
            "the multiplicities along u",
            max_knots,
        )?;
        let vmult = wholes(
            parts.multiplicities.1,
            "the multiplicities along v",
            max_knots,
        )?;
        let uknots = numbers(parts.knots.0, "the knots along u", max_knots)?;
        let vknots = numbers(parts.knots.1, "the knots along v", max_knots)?;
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
        let ku = sp::expand_knots("along u", du, nu, &umult, &uknots, lim)?;
        let kv = sp::expand_knots("along v", dv, nv, &vmult, &vknots, lim)?;
        let mut points = Vec::with_capacity(nu * nv);
        for row in rows {
            for r in row {
                points.push(self.point_nm(r)?);
            }
        }
        let net = sp::homogeneous(&points, weights.as_deref())?;
        Ok(Surface::new((du, dv), (ku, kv), (nu, nv), net))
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
    let lim = &r.spline;
    let grid = surf.grid(48);
    let on = lim.on_nm();
    let (ru, rv) = surf.domain();
    let (lu, lv) = surf.lengths();
    let (scale_u, scale_v) = (lu / (ru[1] - ru[0]), lv / (rv[1] - rv[0]));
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
        for p in &points {
            let found = surf.find(&grid, *p, previous);
            if found.off_nm > on {
                return Err(sp::refused(&format!(
                    "#{id}: a corner of the face is {:.0} nm from the surface, and the settings allow {on:.0}",
                    found.off_nm
                )));
            }
            corners.push(Corner {
                uv: found.uv,
                id: b.vertex(*p),
            });
            previous = Some(found.uv);
        }
        // a step along the outline that is much longer in the parameters than in space has
        // crossed the seam of a closed surface
        let n = corners.len();
        for k in 0..n {
            let (c, d) = (corners[k], corners[(k + 1) % n]);
            let jump = ((d.uv[0] - c.uv[0]) * scale_u).hypot((d.uv[1] - c.uv[1]) * scale_v);
            let chord = distance(points[k], points[(k + 1) % n]);
            if jump > 4.0 * chord + 10.0 * lim.tolerance_nm() {
                return Err(sp::refused(&format!(
                    "#{id}: the outline of the face runs across the seam of a closed surface, which is not read"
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
    let outer = outlines[outer_at].2.clone();
    let holes: Vec<Vec<Corner>> = outlines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != outer_at)
        .map(|(_, o)| o.2.clone())
        .collect();
    let triangles = sp::cut_face(
        &surf,
        &outer,
        &holes,
        lim.tolerance_nm(),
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
    use super::super::{read_step, StepLimits};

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
        assert_eq!(bodies[0].0, "block");
        let mesh = &bodies[0].1;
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
        assert_eq!(bodies[0].0, "quarter");
        let mesh = &bodies[0].1;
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
        assert!(finer[0].1.triangles.len() > mesh.triangles.len());
        assert!(finer[0].1.check_closed().is_ok());
        let better = finer[0].1.volume_nm3() / 1.0e18;
        assert!((better - exact).abs() < (volume - exact).abs());
    }

    #[test]
    fn weights_that_are_not_above_zero_a_curve_with_no_knots_and_the_limit_of_pieces_are_refused() {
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
        // the arc written with no knots (a uniform curve) is refused by its edge
        let uniform = changed(
            &text,
            "B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)",
            "UNIFORM_CURVE()",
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
}
