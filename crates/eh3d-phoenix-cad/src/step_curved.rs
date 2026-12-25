// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_curved.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The curved parts of a STEP file that are read: arcs of circles as edges, and faces on a
//! cylinder or a cone (ISO 10303-42, `CIRCLE`, `CYLINDRICAL_SURFACE` and `CONICAL_SURFACE`).
//!
//! An arc becomes straight pieces, so many for each whole turn; the two faces that share an edge
//! get the same points, so the surface of triangles has no crack. A face on a cylinder or a cone is
//! cut into strips between its lower and its upper outline, laid flat by the angle about the axis
//! and the height along it. The shapes that are read are the whole wall between two circles, a part
//! of it between two arcs and two straight sides, and the point of a cone; anything else is refused
//! and nothing is guessed.

use std::f64::consts::{PI, TAU};

use crate::mesh::P3;

/// How far from its circle, cylinder or cone a corner may be, in nanometres (ten microns).
pub(crate) const ON_NM: f64 = 10_000.0;

/// Angles closer than this are one angle.
const SAME: f64 = 1.0e-7;

/// Corners of the two straight sides of a wall closer in angle than this are one side: the corners
/// of a side cut by two slanted ends are each rounded to a whole nanometre on their own.
const SIDE: f64 = 5.0e-6;

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: P3) -> Option<P3> {
    let length = dot(a, a).sqrt();
    (length > 1.0e-9).then(|| a.map(|v| v / length))
}

/// The place and the directions of a circle, a cylinder or a cone (`AXIS2_PLACEMENT_3D`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    origin: P3,
    x: P3,
    y: P3,
    z: P3,
}

impl Frame {
    /// A frame at `origin` (nanometres) with the axis `z` and the direction of the angle zero near
    /// `x`; `None` when the two directions are the same one.
    pub(crate) fn new(origin: P3, z: Option<P3>, x: Option<P3>) -> Option<Frame> {
        let z = unit(z.unwrap_or([0.0, 0.0, 1.0]))?;
        let across = x.unwrap_or(if z[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        });
        let along = dot(across, z);
        let x = unit([0, 1, 2].map(|k| across[k] - along * z[k]))?;
        Some(Frame {
            origin,
            x,
            y: cross(z, x),
            z,
        })
    }

    /// The unit direction of the axis.
    pub(crate) fn axis(&self) -> P3 {
        self.z
    }

    /// The place of the origin, in nanometres.
    pub(crate) fn origin(&self) -> P3 {
        self.origin
    }

    /// The unit directions of the angle zero and of the quarter turn after it, in the plane at
    /// right angles to the axis.
    pub(crate) fn plane_axes(&self) -> (P3, P3) {
        (self.x, self.y)
    }

    /// The angle of a point about the axis, its distance from the axis and its height along it.
    pub(crate) fn coordinates(&self, p: P3) -> (f64, f64, f64) {
        let d = sub(p, self.origin);
        let (x, y) = (dot(d, self.x), dot(d, self.y));
        (y.atan2(x), x.hypot(y), dot(d, self.z))
    }

    fn at(&self, angle: f64, radius: f64) -> P3 {
        let (sine, cosine) = angle.sin_cos();
        [0, 1, 2].map(|k| {
            (self.origin[k] + radius * (cosine * self.x[k] + sine * self.y[k])).round() + 0.0
        })
    }

    /// The point at an angle about the axis, a distance from it and a height along it, rounded to
    /// a whole nanometre.
    pub(crate) fn point(&self, angle: f64, radial: f64, height: f64) -> P3 {
        let (sine, cosine) = angle.sin_cos();
        [0, 1, 2].map(|k| {
            (self.origin[k] + radial * (cosine * self.x[k] + sine * self.y[k]) + height * self.z[k])
                .round()
                + 0.0
        })
    }
}

/// The corners of an arc from `a` to `b` on the circle of a frame: counter-clockwise about the
/// axis when `with_axis`, clockwise otherwise, and a whole turn when the two ends are one point.
/// The ends are the points given; the corners between them are `segments` for each whole turn.
pub(crate) fn arc_points(
    frame: &Frame,
    radius: f64,
    a: P3,
    b: P3,
    with_axis: bool,
    segments: u32,
) -> Result<Vec<P3>, String> {
    if !(radius.is_finite() && radius > ON_NM) {
        return Err("the circle has no radius".to_owned());
    }
    let angle_of = |p: P3| {
        let (angle, radial, height) = frame.coordinates(p);
        if (radial - radius).abs() > ON_NM || height.abs() > ON_NM {
            Err("an end of the edge is not on its circle".to_owned())
        } else {
            Ok(angle)
        }
    };
    let (from, to) = (angle_of(a)?, angle_of(b)?);
    let turned = if with_axis { to - from } else { from - to }.rem_euclid(TAU);
    let sweep = if a == b || turned < SAME || TAU - turned < SAME {
        TAU
    } else {
        turned
    };
    let segments = segments.max(3);
    let pieces = (sweep / TAU * f64::from(segments) - 1.0e-6).ceil().max(1.0) as u32;
    let sign = if with_axis { 1.0 } else { -1.0 };
    let mut out = Vec::with_capacity(pieces as usize + 1);
    out.push(a);
    for k in 1..pieces {
        let angle = from + sign * sweep * f64::from(k) / f64::from(pieces);
        out.push(frame.at(angle, radius));
    }
    out.push(b);
    Ok(out)
}

/// The corners of an arc from `a` to `b` on the ellipse of a frame, whose semi axis `semi.0` lies
/// along the direction of the angle zero and `semi.1` a quarter turn after it. The ellipse is the
/// circle of the radius `semi.0` squeezed across that direction, so it is walked like one by
/// [`arc_points`]: `segments` pieces for each whole turn of that circle.
pub(crate) fn ellipse_points(
    frame: &Frame,
    semi: (f64, f64),
    a: P3,
    b: P3,
    with_axis: bool,
    segments: u32,
) -> Result<Vec<P3>, String> {
    let (first, second) = semi;
    let real = |r: f64| r.is_finite() && r > ON_NM;
    if !(real(first) && real(second)) {
        return Err("the ellipse has no semi axes".to_owned());
    }
    let squeezed = |p: P3, factor: f64| -> P3 {
        let across = dot(sub(p, frame.origin), frame.y);
        [0, 1, 2].map(|k| p[k] + (factor - 1.0) * across * frame.y[k])
    };
    let round = first / second;
    let mut out = arc_points(
        frame,
        first,
        squeezed(a, round),
        squeezed(b, round),
        with_axis,
        segments,
    )
    .map_err(|_| "an end of the edge is not on its ellipse".to_owned())?;
    for p in &mut out {
        *p = squeezed(*p, second / first).map(|v| v.round() + 0.0);
    }
    if let Some(start) = out.first_mut() {
        *start = a;
    }
    if let Some(end) = out.last_mut() {
        *end = b;
    }
    Ok(out)
}

/// A corner of a bound of a face on a cylinder or a cone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Corner {
    /// The number of its vertex in the surface.
    pub id: u32,
    /// Its angle about the axis; none for a corner on the axis (the point of a cone).
    pub angle: Option<f64>,
    /// Its height along the axis.
    pub height: f64,
}

/// A corner laid flat.
#[derive(Debug, Clone, Copy)]
struct Flat {
    id: u32,
    u: f64,
    v: f64,
}

const SHAPE: &str = "has a shape that is not read (the wall between two circles, a part of it \
                     between two arcs and two straight sides, or the point of a cone)";

fn shape() -> String {
    SHAPE.to_owned()
}

/// The turn from one angle to the next, the short way.
fn turn(from: f64, to: f64) -> f64 {
    let d = (to - from).rem_euclid(TAU);
    if d > PI {
        d - TAU
    } else {
        d
    }
}

/// The corners of a bound with their angles made continuous from one to the next.
fn unwrap(corners: &[Corner]) -> Result<Vec<Flat>, String> {
    let mut out: Vec<Flat> = Vec::with_capacity(corners.len());
    let mut last: Option<(f64, f64)> = None;
    for c in corners {
        let angle = c.angle.ok_or_else(shape)?;
        let u = match last {
            None => angle,
            Some((before, u)) => u + turn(before, angle),
        };
        last = Some((angle, u));
        out.push(Flat {
            id: c.id,
            u,
            v: c.height,
        });
    }
    Ok(out)
}

/// How many whole turns a closed bound makes about the axis: -1, 0 or 1.
fn turns(flat: &[Flat]) -> i32 {
    match (flat.first(), flat.last()) {
        (Some(first), Some(last)) => {
            let closing = turn(last.u.rem_euclid(TAU), first.u.rem_euclid(TAU));
            ((last.u + closing - first.u) / TAU).round() as i32
        }
        _ => 0,
    }
}

/// A bound that goes once round the axis, in the order of the angle, with its first corner
/// repeated one turn later.
fn ring(mut flat: Vec<Flat>) -> Result<Vec<Flat>, String> {
    match turns(&flat) {
        1 => {}
        -1 => flat.reverse(),
        _ => return Err(shape()),
    }
    let first = *flat.first().ok_or_else(shape)?;
    flat.push(Flat {
        u: first.u + TAU,
        ..first
    });
    Ok(flat)
}

/// Twice the area of a closed outline laid flat, positive when it goes counter-clockwise.
fn area2(points: &[Flat]) -> f64 {
    let mut sum = 0.0;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        sum += a.u * b.v - b.u * a.v;
    }
    sum
}

/// The triangles between a lower and an upper outline, both in the order of the angle: the one
/// whose next corner comes first goes on. They go counter-clockwise seen with the angle to the
/// right and the height up.
fn zip(lower: &[Flat], upper: &[Flat], widest: f64) -> Result<Vec<[u32; 3]>, String> {
    let rising = |chain: &[Flat]| chain.windows(2).all(|w| w[1].u >= w[0].u - SIDE);
    if lower.is_empty() || upper.is_empty() || !rising(lower) || !rising(upper) {
        return Err(shape());
    }
    let outline: Vec<Flat> = lower.iter().chain(upper.iter().rev()).copied().collect();
    let whole = area2(&outline);
    // the area is told apart from nothing against the box of the outline
    let tallest = outline.iter().fold((f64::MAX, f64::MIN), |(low, high), p| {
        (low.min(p.v), high.max(p.v))
    });
    let tolerance = 1.0e-6 * (tallest.1 - tallest.0).abs().max(1.0);
    if whole <= tolerance {
        return Err(shape());
    }
    let (mut i, mut j) = (0, 0);
    let mut sum = 0.0;
    let mut out = Vec::with_capacity(lower.len() + upper.len());
    while i + 1 < lower.len() || j + 1 < upper.len() {
        let below = j + 1 >= upper.len()
            || (i + 1 < lower.len() && lower[i + 1].u <= upper[j + 1].u + SIDE);
        let triangle = if below {
            i += 1;
            [lower[i - 1], lower[i], upper[j]]
        } else {
            j += 1;
            [lower[i], upper[j], upper[j - 1]]
        };
        let area = area2(&triangle);
        let (low, high) = triangle
            .iter()
            .fold((f64::MAX, f64::MIN), |(low, high), p| {
                (low.min(p.u), high.max(p.u))
            });
        if area < -tolerance || high - low > widest {
            return Err(shape());
        }
        sum += area;
        let [a, b, c] = triangle.map(|p| p.id);
        if a != b && b != c && a != c {
            out.push([a, b, c]);
        }
    }
    if (sum - whole).abs() > 1.0e-6 * whole.abs() + tolerance {
        return Err(shape());
    }
    Ok(out)
}

/// The two sides of one bound that does not go round the axis: the lower and the upper outline.
fn sides(mut flat: Vec<Flat>) -> Result<(Vec<Flat>, Vec<Flat>), String> {
    if area2(&flat) < 0.0 {
        flat.reverse();
    }
    let count = flat.len();
    let (left, right) = flat.iter().fold((f64::MAX, f64::MIN), |(low, high), p| {
        (low.min(p.u), high.max(p.u))
    });
    // the lowest or the highest corner of a side
    let corner = |u: f64, highest: bool| {
        (0..count)
            .filter(|&i| (flat[i].u - u).abs() < SIDE)
            .reduce(|a, b| {
                if (flat[b].v > flat[a].v) == highest {
                    b
                } else {
                    a
                }
            })
            .ok_or_else(shape)
    };
    let (left_low, left_high) = (corner(left, false)?, corner(left, true)?);
    let (right_low, right_high) = (corner(right, false)?, corner(right, true)?);
    let steps = |from: usize, to: usize| (to + count - from) % count;
    // a side is one straight edge: a corner in its middle would be left out
    if steps(right_low, right_high) > 1 || steps(left_high, left_low) > 1 {
        return Err(shape());
    }
    let walk = |from: usize, to: usize| -> Vec<Flat> {
        (0..=steps(from, to))
            .map(|k| flat[(from + k) % count])
            .collect()
    };
    let lower = walk(left_low, right_low);
    let mut upper = walk(right_high, left_high);
    upper.reverse();
    Ok((lower, upper))
}

/// The triangles of a face on a cylinder or a cone given by its bounds, counter-clockwise seen
/// from away from the axis. No triangle spans more than `widest` radians about the axis.
pub(crate) fn band(bounds: &[Vec<Corner>], widest: f64) -> Result<Vec<[u32; 3]>, String> {
    if let [one] = bounds {
        if let Some(at) = one.iter().position(|c| c.angle.is_none()) {
            // the point of a cone: a fan from it to the rest of the bound
            let point = one[at];
            let rest: Vec<Corner> = (1..one.len()).map(|k| one[(at + k) % one.len()]).collect();
            let mut chain = unwrap(&rest)?;
            if chain
                .first()
                .zip(chain.last())
                .is_some_and(|(a, b)| b.u < a.u)
            {
                chain.reverse();
            }
            let (Some(first), Some(last)) = (chain.first().copied(), chain.last().copied()) else {
                return Err(shape());
            };
            let mean = chain.iter().map(|p| p.v).sum::<f64>() / chain.len() as f64;
            let tip = |u: f64| Flat {
                id: point.id,
                u,
                v: point.height,
            };
            let tips = [tip(first.u), tip(last.u)];
            // the point is one corner: it stands above or below every part of the chain
            let mut out = Vec::new();
            for w in chain.windows(2) {
                let (a, b) = (w[0], w[1]);
                if b.u < a.u - SAME || b.u - a.u > widest {
                    return Err(shape());
                }
                if a.id == b.id || a.id == point.id || b.id == point.id {
                    continue;
                }
                out.push(if tips[0].v > mean {
                    [a.id, b.id, point.id]
                } else {
                    [b.id, a.id, point.id]
                });
            }
            if out.is_empty() {
                return Err(shape());
            }
            return Ok(out);
        }
        let flat = unwrap(one)?;
        if turns(&flat) != 0 {
            return Err(shape());
        }
        let (lower, upper) = sides(flat)?;
        return zip(&lower, &upper, widest);
    }
    let [one, two] = bounds else {
        return Err(shape());
    };
    let (mut lower, mut upper) = (ring(unwrap(one)?)?, ring(unwrap(two)?)?);
    let mean = |c: &[Flat]| c.iter().map(|p| p.v).sum::<f64>() / c.len() as f64;
    if mean(&lower) > mean(&upper) {
        std::mem::swap(&mut lower, &mut upper);
    }
    // the upper ring starts at its corner nearest to where the lower one starts
    let start = lower[0].u;
    let count = upper.len() - 1;
    let from = (0..count)
        .min_by(|&i, &j| {
            turn(start, upper[i].u)
                .abs()
                .total_cmp(&turn(start, upper[j].u).abs())
        })
        .ok_or_else(shape)?;
    let mut turned: Vec<Flat> = Vec::with_capacity(count + 1);
    let mut u = start + turn(start, upper[from].u);
    for k in 0..=count {
        let at = (from + k) % count;
        if k > 0 {
            let before = (from + k - 1) % count;
            u += turn(upper[before].u, upper[at].u);
        }
        turned.push(Flat { u, ..upper[at] });
    }
    zip(&lower, &turned, widest)
}

/// The sides of a patch of a sphere between two meridians: the corners of the meridian where the
/// angle starts and of the one where it ends, both from the lowest to the highest, and the corners
/// of the parallel at the bottom and at the top, in any order. A side that is a pole has no
/// parallel.
pub(crate) struct Patch {
    pub first: Vec<Corner>,
    pub last: Vec<Corner>,
    pub bottom: Vec<Corner>,
    pub top: Vec<Corner>,
}

/// The triangles of the patch of a sphere between two meridians and two parallels (or poles),
/// counter-clockwise seen from outside the sphere: one row for each corner of the meridians, the
/// rows between the parallels cut into pieces of the angle as the arcs of the file are, `segments`
/// for each whole turn. The corners that are not on the bounds are made by `vertex`.
pub(crate) fn sphere_patch(
    frame: &Frame,
    radius: f64,
    patch: &Patch,
    segments: u32,
    vertex: &mut dyn FnMut(P3) -> u32,
) -> Result<Vec<[u32; 3]>, String> {
    let refused = || {
        "[PHOENIX-CAD-071] has a patch of a sphere whose two meridians or parallels do not match"
            .to_owned()
    };
    let rows = patch.first.len();
    if rows < 2 || patch.last.len() != rows {
        return Err(refused());
    }
    for (a, b) in patch.first.iter().zip(&patch.last) {
        if (a.height - b.height).abs() > ON_NM {
            return Err(refused());
        }
    }
    let angle_of = |side: &[Corner]| side.iter().find_map(|c| c.angle).ok_or_else(refused);
    let start = angle_of(&patch.first)?;
    let sweep = (angle_of(&patch.last)? - start).rem_euclid(TAU);
    if sweep < SIDE || TAU - sweep < SIDE {
        return Err(refused());
    }
    let pieces = (sweep / TAU * f64::from(segments.max(3)) - 1.0e-6)
        .ceil()
        .max(1.0) as u32;
    let mut chains: Vec<Vec<Flat>> = Vec::with_capacity(rows);
    for (i, (a, b)) in patch.first.iter().zip(&patch.last).enumerate() {
        let parallel: &[Corner] = if i == 0 {
            &patch.bottom
        } else if i == rows - 1 {
            &patch.top
        } else {
            &[]
        };
        let height = a.height;
        // a pole is one corner for the whole row
        if a.angle.is_none() {
            if (i != 0 && i != rows - 1) || !parallel.is_empty() {
                return Err(refused());
            }
            chains.push(vec![Flat {
                id: a.id,
                u: start,
                v: height,
            }]);
            continue;
        }
        let mut chain = vec![Flat {
            id: a.id,
            u: start,
            v: height,
        }];
        if i == 0 || i == rows - 1 {
            if parallel.is_empty() {
                return Err(refused());
            }
            let mut inner = Vec::new();
            for c in parallel {
                let angle = c.angle.ok_or_else(refused)?;
                if (c.height - height).abs() > ON_NM {
                    return Err(refused());
                }
                let mut turned = (angle - start).rem_euclid(TAU);
                if turned > TAU - 1.0e-3 {
                    turned -= TAU;
                }
                if turned > sweep + SIDE {
                    return Err(refused());
                }
                if c.id != a.id && c.id != b.id {
                    inner.push(Flat {
                        id: c.id,
                        u: start + turned,
                        v: height,
                    });
                }
            }
            inner.sort_by(|x, y| x.u.total_cmp(&y.u));
            inner.dedup_by_key(|c| c.id);
            chain.extend(inner);
        } else {
            let radial = (radius * radius - height * height).max(0.0).sqrt();
            for k in 1..pieces {
                let angle = start + sweep * f64::from(k) / f64::from(pieces);
                chain.push(Flat {
                    id: vertex(frame.point(angle, radial, height)),
                    u: angle,
                    v: height,
                });
            }
        }
        chain.push(Flat {
            id: b.id,
            u: start + sweep,
            v: height,
        });
        chains.push(chain);
    }
    let widest = 2.5 * TAU / f64::from(segments.max(3));
    let mut out = Vec::new();
    for pair in chains.windows(2) {
        let (lower, upper) = (&pair[0], &pair[1]);
        match (lower.len(), upper.len()) {
            (1, 1) => return Err(refused()),
            (1, _) => {
                let tip = lower[0].id;
                out.extend(upper.windows(2).map(|w| [w[1].id, w[0].id, tip]));
            }
            (_, 1) => {
                let tip = upper[0].id;
                out.extend(lower.windows(2).map(|w| [w[0].id, w[1].id, tip]));
            }
            _ => out.extend(zip(lower, upper, widest)?),
        }
    }
    out.retain(|[a, b, c]| a != b && b != c && a != c);
    if out.is_empty() {
        return Err(refused());
    }
    Ok(out)
}

const SPHERE_SHAPE: &str = "[PHOENIX-CAD-071] has a shape that is not read (a cap bounded by \
                            one circle about the axis of the sphere, the zone between two such circles, \
                            or a whole sphere with only its seam or one vertex)";

fn sphere_shape() -> String {
    SPHERE_SHAPE.to_owned()
}

/// The height of a bound whose corners all lie on one circle about the axis of a sphere.
fn level(bound: &[Corner]) -> Result<f64, String> {
    let first = bound.first().ok_or_else(sphere_shape)?;
    for c in bound {
        if c.angle.is_none() || (c.height - first.height).abs() > ON_NM {
            return Err(sphere_shape());
        }
    }
    Ok(bound.iter().map(|c| c.height).sum::<f64>() / bound.len() as f64)
}

/// A ring of new corners on a sphere at the polar angle `theta` (from the axis), one for each
/// piece of a whole turn, the first at the angle `start`.
fn sphere_ring(
    frame: &Frame,
    radius: f64,
    (start, theta): (f64, f64),
    pieces: u32,
    vertex: &mut dyn FnMut(P3) -> u32,
) -> Vec<Corner> {
    let (radial, height) = (radius * theta.sin(), radius * theta.cos());
    (0..pieces)
        .map(|i| {
            let angle = start + TAU * f64::from(i) / f64::from(pieces);
            Corner {
                id: vertex(frame.point(angle, radial, height)),
                angle: Some(angle),
                height,
            }
        })
        .collect()
}

/// Whether the bounds of a face on a sphere are the seam of a whole sphere and nothing else: every
/// corner lies on one meridian (a half circle from pole to pole, walked there and back) or at a
/// pole, and both poles are there. Returns the angle of that meridian.
pub(crate) fn whole_sphere(bounds: &[Vec<Corner>], radius: f64) -> Option<f64> {
    let mut meridian: Option<f64> = None;
    let (mut north, mut south) = (false, false);
    for c in bounds.iter().flatten() {
        match c.angle {
            None => {
                if (c.height - radius).abs() <= ON_NM {
                    north = true;
                } else if (c.height + radius).abs() <= ON_NM {
                    south = true;
                } else {
                    return None;
                }
            }
            Some(angle) => match meridian {
                None => meridian = Some(angle),
                Some(first) => {
                    let apart = (angle - first).rem_euclid(TAU);
                    let apart = apart.min(TAU - apart);
                    let across = (radius * radius - c.height * c.height).max(0.0).sqrt();
                    if apart * across > ON_NM {
                        return None;
                    }
                }
            },
        }
    }
    (north && south).then_some(meridian.unwrap_or(0.0))
}

/// The triangles of a whole sphere, counter-clockwise seen from outside: rings of latitude, a
/// new one for each piece of a whole turn, the first corner of each at the angle `start`, closed
/// by a fan at each pole. The corners are made by `vertex`.
pub(crate) fn sphere_whole(
    frame: &Frame,
    radius: f64,
    start: f64,
    segments: u32,
    vertex: &mut dyn FnMut(P3) -> u32,
) -> Vec<[u32; 3]> {
    let pieces = segments.max(3);
    let rows = pieces.div_ceil(2).max(2);
    let rings: Vec<Vec<Corner>> = (1..rows)
        .map(|i| {
            let theta = PI * f64::from(i) / f64::from(rows);
            sphere_ring(frame, radius, (start, theta), pieces, vertex)
        })
        .collect();
    let north = vertex(frame.point(0.0, 0.0, radius));
    let south = vertex(frame.point(0.0, 0.0, -radius));
    let n = pieces as usize;
    let mut out = Vec::new();
    for j in 0..n {
        let k = (j + 1) % n;
        if let Some(first) = rings.first() {
            out.push([first[j].id, first[k].id, north]);
        }
        if let Some(last) = rings.last() {
            out.push([last[k].id, last[j].id, south]);
        }
    }
    for pair in rings.windows(2) {
        let (upper, lower) = (&pair[0], &pair[1]);
        for j in 0..n {
            let k = (j + 1) % n;
            out.push([lower[j].id, lower[k].id, upper[k].id]);
            out.push([lower[j].id, upper[k].id, upper[j].id]);
        }
    }
    out
}

/// The triangles of a face on a sphere given by its bounds, counter-clockwise seen from outside
/// the sphere. The face is a cap bounded by one circle about the axis of the sphere (the side of
/// the circle that it takes is the one on its left when it is walked with the face outward, or
/// on its right when the face is `sense == false`) or the zone between two such circles. The
/// face is cut into rings, a new one for each piece of a whole turn of latitude, whose corners
/// `vertex` makes; the corners that are not on a circle of the bounds lie on the sphere.
pub(crate) fn sphere_band(
    frame: &Frame,
    radius: f64,
    bounds: &[Vec<Corner>],
    sense: bool,
    segments: u32,
    widest: f64,
    vertex: &mut dyn FnMut(P3) -> u32,
) -> Result<Vec<[u32; 3]>, String> {
    let pieces = segments.max(3);
    let polar = |height: f64| (height / radius).clamp(-1.0, 1.0).acos();
    // how many rings to make between two polar angles
    let rings_between = |from: f64, to: f64| -> u32 {
        ((to - from).abs() / (TAU / f64::from(pieces)) - 1.0e-6)
            .ceil()
            .max(1.0) as u32
    };
    let start = bounds
        .first()
        .and_then(|b| b.first())
        .and_then(|c| c.angle)
        .ok_or_else(sphere_shape)?;
    let mut rings: Vec<Vec<Corner>> = Vec::new();
    // the point where a cap ends, with whether it lies above the rings
    let mut pole: Option<(u32, bool)> = None;
    match bounds {
        [one, two] => {
            let (a, b) = (level(one)?, level(two)?);
            if (a - b).abs() <= ON_NM {
                return Err(sphere_shape());
            }
            let (low, high) = if a < b { (one, two) } else { (two, one) };
            let (from, to) = (polar(a.max(b)), polar(a.min(b)));
            let count = rings_between(from, to);
            rings.push(low.clone());
            for i in 1..count {
                let theta = to - (to - from) * f64::from(i) / f64::from(count);
                rings.push(sphere_ring(frame, radius, (start, theta), pieces, vertex));
            }
            rings.push(high.clone());
        }
        [one] => {
            let height = level(one)?;
            if height.abs() >= radius - ON_NM {
                return Err(sphere_shape());
            }
            let counter_clockwise = match turns(&unwrap(one)?) {
                1 => true,
                -1 => false,
                _ => return Err(sphere_shape()),
            };
            let north = counter_clockwise == sense;
            let (from, to) = (polar(height), if north { 0.0 } else { PI });
            let count = rings_between(from, to);
            rings.push(one.clone());
            for i in 1..count {
                let theta = from + (to - from) * f64::from(i) / f64::from(count);
                rings.push(sphere_ring(frame, radius, (start, theta), pieces, vertex));
            }
            let at = frame.point(0.0, 0.0, if north { radius } else { -radius });
            pole = Some((vertex(at), north));
        }
        _ => return Err(sphere_shape()),
    }
    let mut out = Vec::new();
    for pair in rings.windows(2) {
        out.extend(band(pair, widest)?);
    }
    if let (Some((tip, above)), Some(last)) = (pole, rings.last()) {
        let chain = ring(unwrap(last)?)?;
        for w in chain.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b.u < a.u - SAME || b.u - a.u > widest {
                return Err(sphere_shape());
            }
            if a.id == b.id {
                continue;
            }
            out.push(if above {
                [a.id, b.id, tip]
            } else {
                [b.id, a.id, tip]
            });
        }
    }
    if out.is_empty() {
        return Err(sphere_shape());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corners_of_an_arc_of_an_ellipse_lie_on_it_and_keep_the_ends() {
        let frame = Frame::new([0.0; 3], None, None).unwrap();
        let semi = (5.0e6, 3.0e6);
        let (a, b) = ([5.0e6, 0.0, 0.0], [0.0, 3.0e6, 0.0]);
        let quarter = ellipse_points(&frame, semi, a, b, true, 72).unwrap();
        assert_eq!(quarter.len(), 19);
        assert_eq!((quarter[0], quarter[18]), (a, b));
        let whole = ellipse_points(&frame, semi, a, a, true, 72).unwrap();
        assert_eq!(whole.len(), 73);
        for p in quarter.iter().chain(&whole) {
            let on = (p[0] / semi.0).powi(2) + (p[1] / semi.1).powi(2);
            assert!((on - 1.0).abs() < 1.0e-5 && p[2] == 0.0, "{p:?} {on}");
        }
        // the other way round is the three quarters that are left
        let rest = ellipse_points(&frame, semi, a, b, false, 72).unwrap();
        assert_eq!(rest.len(), 55);
        assert!(rest[1][1] < 0.0);
        // a point of the circle that is not on the ellipse, and an ellipse with no width
        let off = [0.0, 5.0e6, 0.0];
        let why = ellipse_points(&frame, semi, a, off, true, 72).unwrap_err();
        assert!(why.contains("ellipse"), "{why}");
        assert!(ellipse_points(&frame, (5.0e6, 0.0), a, a, true, 72).is_err());
    }

    fn frame() -> Frame {
        Frame::new([0.0, 0.0, 0.0], None, None).unwrap()
    }

    #[test]
    fn an_arc_goes_the_way_it_says_and_ends_on_the_corners_given() {
        let f = frame();
        let r = 10.0e6;
        let (a, b) = ([r, 0.0, 0.0], [0.0, r, 0.0]);
        let short = arc_points(&f, r, a, b, true, 8).unwrap();
        assert_eq!(short.len(), 3);
        assert_eq!((short[0], short[2]), (a, b));
        assert!(short[1][0] > 0.0 && short[1][1] > 0.0);
        // the other way round is three quarters of the circle
        let long = arc_points(&f, r, a, b, false, 8).unwrap();
        assert_eq!(long.len(), 7);
        assert!(long[1][1] < 0.0);
        let whole = arc_points(&f, r, a, a, true, 8).unwrap();
        assert_eq!(whole.len(), 9);
        assert!(arc_points(&f, r, [r + 1.0e6, 0.0, 0.0], b, true, 8)
            .unwrap_err()
            .contains("not on its circle"));
        assert!(arc_points(&f, 0.0, a, b, true, 8).is_err());
    }

    #[test]
    fn a_frame_needs_two_directions_that_differ() {
        assert!(Frame::new([0.0; 3], Some([0.0, 0.0, 1.0]), Some([0.0, 0.0, 2.0])).is_none());
        let f = Frame::new([0.0; 3], Some([1.0, 0.0, 0.0]), None).unwrap();
        let (angle, radial, height) = f.coordinates([5.0, 3.0, 4.0]);
        assert!((radial - 5.0).abs() < 1e-12 && (height - 5.0).abs() < 1e-12);
        assert!(angle.is_finite());
    }

    fn at(id: u32, degrees: f64, height: f64) -> Corner {
        Corner {
            id,
            angle: Some(degrees.to_radians()),
            height,
        }
    }

    #[test]
    fn the_wall_between_two_rings_is_closed_whatever_way_they_are_listed() {
        let low: Vec<Corner> = (0..8).map(|k| at(k, 45.0 * f64::from(k), 0.0)).collect();
        let mut high: Vec<Corner> = (0..8)
            .map(|k| at(8 + k, 45.0 * f64::from(k) + 90.0, 5.0))
            .collect();
        high.reverse();
        let widest = 100f64.to_radians();
        for bounds in [[low.clone(), high.clone()], [high, low]] {
            let triangles = band(&bounds, widest).unwrap();
            assert_eq!(triangles.len(), 16);
            // every side between the two rings is used by two triangles
            let mut sides = std::collections::BTreeMap::new();
            for t in &triangles {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    *sides.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            assert_eq!(sides.values().filter(|&&n| n == 1).count(), 16);
            assert!(sides.values().all(|&n| n <= 2));
        }
    }

    #[test]
    fn only_a_seam_from_pole_to_pole_is_a_whole_sphere() {
        let radius = 5.0e6;
        let pole = |height: f64| Corner {
            id: 0,
            angle: None,
            height,
        };
        let on = |degrees: f64, height: f64| at(0, degrees, height);
        // there and back along the meridian at 30 degrees
        let seam = vec![
            pole(radius),
            on(30.0, 3.0e6),
            on(30.0, 0.0),
            on(30.0, -3.0e6),
            pole(-radius),
            on(30.0, -3.0e6),
            on(30.0, 0.0),
            on(30.0, 3.0e6),
        ];
        let start = whole_sphere(std::slice::from_ref(&seam), radius).unwrap();
        assert!((start - 30f64.to_radians()).abs() < 1e-9);
        // one pole is not enough
        assert!(whole_sphere(&[seam[..4].to_vec()], radius).is_none());
        // a corner on another meridian, or at a pole that is not one, is a circle or something
        // else
        let mut bent = seam.clone();
        bent[2] = on(90.0, 0.0);
        assert!(whole_sphere(&[bent], radius).is_none());
        let mut high = seam.clone();
        high[0] = pole(radius / 2.0);
        assert!(whole_sphere(&[high], radius).is_none());
        // a circle about the axis has corners at every angle
        let circle: Vec<Corner> = (0..8).map(|k| at(k, 45.0 * f64::from(k), 3.0e6)).collect();
        assert!(whole_sphere(&[circle], radius).is_none());
        assert!(whole_sphere(&[], radius).is_none());
    }

    #[test]
    fn a_whole_sphere_is_rings_and_two_fans_that_close_with_every_side_used_twice() {
        let f = frame();
        let radius = 5.0e6;
        let mut made: Vec<P3> = Vec::new();
        let mut vertex = |p: P3| {
            if let Some(i) = made.iter().position(|q| *q == p) {
                return i as u32;
            }
            made.push(p);
            (made.len() - 1) as u32
        };
        let triangles = sphere_whole(&f, radius, 0.0, 8, &mut vertex);
        // 3 rings of 8 between the poles: 2 fans of 8 and 2 bands of 16 triangles
        assert_eq!(triangles.len(), 2 * 8 + 2 * 16);
        let mut sides = std::collections::BTreeMap::new();
        for t in &triangles {
            for k in 0..3 {
                *sides.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        // every side is walked once one way and once the other
        assert!(sides.values().all(|&n| n == 1));
        assert!(sides.keys().all(|&(a, b)| sides.contains_key(&(b, a))));
        // every corner is on the sphere and every triangle faces away from the centre
        for p in &made {
            assert!((dot(*p, *p).sqrt() - radius).abs() < 1.0);
        }
        for t in &triangles {
            let (a, b, c) = (
                made[t[0] as usize],
                made[t[1] as usize],
                made[t[2] as usize],
            );
            let normal = cross(sub(b, a), sub(c, a));
            let middle = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]];
            assert!(dot(normal, middle) > 0.0, "{t:?}");
        }
    }

    #[test]
    fn a_cap_of_a_sphere_is_rings_and_a_fan_and_other_shapes_are_refused() {
        let f = frame();
        let radius = 5.0e6;
        let ring: Vec<Corner> = (0..8).map(|k| at(k, 45.0 * f64::from(k), 3.0e6)).collect();
        let widest = 2.5 * TAU / 8.0;
        let mut made: Vec<P3> = Vec::new();
        let mut vertex = |p: P3| {
            made.push(p);
            99 + made.len() as u32
        };
        // counter-clockwise about the axis with the face outward: the cap is the one above
        let cap = std::slice::from_ref(&ring);
        let out = sphere_band(&f, radius, cap, true, 8, widest, &mut vertex).unwrap();
        // 53 degrees of latitude in steps of 45: one ring of 8 between the circle and the pole,
        // so a band of 16 triangles and a fan of 8
        assert_eq!(out.len(), 16 + 8);
        assert_eq!(made.len(), 9);
        assert_eq!(made[8], [0.0, 0.0, radius]);
        assert!(made[..8].iter().all(|p| p[2] > 3.0e6 && p[2] < radius));
        // the other sense takes the cap below
        let mut below: Vec<P3> = Vec::new();
        let mut vertex = |p: P3| {
            below.push(p);
            99 + below.len() as u32
        };
        sphere_band(&f, radius, cap, false, 8, widest, &mut vertex).unwrap();
        assert_eq!(below[below.len() - 1], [0.0, 0.0, -radius]);
        // no bound, three bounds, two circles at one height and a circle at the pole
        let mut none = |_: P3| 0u32;
        assert!(sphere_band(&f, radius, &[], true, 8, widest, &mut none).is_err());
        let three = [ring.clone(), ring.clone(), ring.clone()];
        assert!(sphere_band(&f, radius, &three, true, 8, widest, &mut none).is_err());
        let same = [ring.clone(), ring.clone()];
        assert!(sphere_band(&f, radius, &same, true, 8, widest, &mut none).is_err());
        let polar: Vec<Corner> = ring
            .iter()
            .map(|c| Corner {
                height: 5.0e6,
                ..*c
            })
            .collect();
        assert!(sphere_band(&f, radius, &[polar], true, 8, widest, &mut none).is_err());
    }

    #[test]
    fn a_shape_that_is_not_a_band_is_refused() {
        let widest = 100f64.to_radians();
        // a single ring bounds no wall
        let ring: Vec<Corner> = (0..8).map(|k| at(k, 45.0 * f64::from(k), 0.0)).collect();
        assert!(band(std::slice::from_ref(&ring), widest).is_err());
        assert!(band(&[], widest).is_err());
        // a part of a wall with a corner in the middle of a straight side
        let notched = vec![
            at(0, 0.0, 0.0),
            at(1, 45.0, 0.0),
            at(2, 45.0, 2.0),
            at(3, 45.0, 5.0),
            at(4, 0.0, 5.0),
        ];
        assert!(band(&[notched], widest).unwrap_err().contains("not read"));
        // pieces too wide to stand for a curve
        let wide = vec![
            at(0, 0.0, 0.0),
            at(1, 170.0, 0.0),
            at(2, 170.0, 5.0),
            at(3, 0.0, 5.0),
        ];
        assert!(band(&[wide], widest).is_err());
    }
}
