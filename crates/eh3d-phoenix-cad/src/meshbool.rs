// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/meshbool.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The union, the difference and the intersection of two closed solids of triangles of any shape
//! (the boxes aligned with the axes have their own exact booleans in [`crate::prism`]).
//!
//! The method is written from the plain geometry of the problem and uses no outside library:
//!
//! 1. the second solid is moved by a fraction of a nanometre (the same fraction every time), so
//!    that two surfaces that lie in one plane, which is what a box put against another one gives,
//!    never touch exactly; the result is the true one to within that fraction. For a union of two
//!    solids that touch along a face the second one is moved into the first across that face, so
//!    that the two become one solid; solids that only touch along an edge or at a point stay two
//!    shells;
//! 2. every triangle is cut by the plane of each triangle of the other solid that crosses it, so
//!    that no piece is crossed by the other surface;
//! 3. every piece is inside or outside the other solid, told by rays from its centre along the
//!    three axes (the majority of the three answers);
//! 4. the pieces the operation keeps are put together (those of the second solid turned inside
//!    out for a difference), the points closer than a thousandth of a nanometre are one point and
//!    the sides that have another point on them are split there;
//! 5. the result is checked: every side used by exactly two triangles, one each way. A result
//!    that is not closed is returned and said so, never passed as a solid.
//!
//! The work is limited by the number of triangles of the result and of the pieces of one
//! triangle, so an operation that would not end is refused and nothing is built.

use std::collections::HashMap;

use crate::mesh::{Mesh, P3};

/// Two points closer than this, in nanometres, are one point.
pub const WELD_NM: f64 = 1.0e-3;

/// The distance, in nanometres, under which a point is said to lie in a plane.
const ON_PLANE_NM: f64 = 1.0e-5;

/// The fraction of a nanometre the second solid is moved by in every axis.
const SHIFT_NM: P3 = [0.152_3, 0.476_1, 0.830_7];

/// The most pieces one triangle may be cut into.
pub const MAX_PIECES: usize = 20_000;

/// The most triangles the result may have unless the caller says another number.
pub const DEFAULT_MAX_TRIANGLES: usize = 400_000;

/// How many times one triangle may be split before the splitting is taken to go round in a cycle.
const MAX_SPLITS_OF_ONE: u32 = 8;

/// Two points joined to break such a cycle are at most this far apart, in nanometres (the second
/// solid is moved by less than that).
const JOIN_NM: f64 = 1.0;

/// What the operation keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// What is in either solid.
    Union,
    /// What is in the first solid and not in the second.
    Difference,
    /// What is in both.
    Intersection,
}

impl Op {
    /// The operation named `union`, `difference` or `intersection`.
    pub fn parse(word: &str) -> Option<Op> {
        match word.to_ascii_lowercase().as_str() {
            "union" => Some(Op::Union),
            "difference" | "subtract" => Some(Op::Difference),
            "intersection" | "intersect" => Some(Op::Intersection),
            _ => None,
        }
    }
}

/// The result of an operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The surface of the result (empty when nothing is left).
    pub mesh: Mesh,
    /// Whether every side of the result is used by exactly two triangles, one each way.
    pub closed: bool,
    /// How many triangles of the first solid the result keeps pieces of.
    pub from_first: usize,
    /// How many triangles of the second solid the result keeps pieces of.
    pub from_second: usize,
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: P3, k: f64) -> P3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: P3) -> f64 {
    dot(a, a).sqrt()
}

/// The point of the side `p`-`q` where the signed distances to a plane are `dp` and `dq` (of
/// different signs). The ends are taken in a fixed order so that the two triangles that share the
/// side get the very same point.
fn edge_point(p: P3, q: P3, dp: f64, dq: f64) -> P3 {
    let (p, q, dp, dq) = if p.partial_cmp(&q) == Some(std::cmp::Ordering::Greater) {
        (q, p, dq, dp)
    } else {
        (p, q, dp, dq)
    };
    let t = dp / (dp - dq);
    add(p, scale(sub(q, p), t))
}

fn unit_normal(t: &[P3; 3]) -> Option<P3> {
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let l = length(n);
    if l.is_finite() && l > 1.0e-12 {
        Some(scale(n, 1.0 / l))
    } else {
        None
    }
}

fn bounds(t: &[P3; 3]) -> ([f64; 3], [f64; 3]) {
    let mut lo = t[0];
    let mut hi = t[0];
    for p in &t[1..] {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// The corners of the triangles of a mesh.
fn corners(m: &Mesh) -> Vec<[P3; 3]> {
    m.triangles.iter().map(|t| m.corners(t)).collect()
}

// ---------------------------------------------------------------------------------------------
// Points that are one point
// ---------------------------------------------------------------------------------------------

/// Gives one number to every point and the same number to the points that are closer than
/// [`WELD_NM`].
struct Welder {
    cells: HashMap<(i64, i64, i64), Vec<u32>>,
    points: Vec<P3>,
}

impl Welder {
    fn new() -> Welder {
        Welder {
            cells: HashMap::new(),
            points: Vec::new(),
        }
    }

    fn cell(p: P3) -> (i64, i64, i64) {
        (
            (p[0] / WELD_NM).floor() as i64,
            (p[1] / WELD_NM).floor() as i64,
            (p[2] / WELD_NM).floor() as i64,
        )
    }

    fn add(&mut self, p: P3) -> u32 {
        let (cx, cy, cz) = Welder::cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = self.cells.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &i in list {
                            if length(sub(self.points[i as usize], p)) <= WELD_NM {
                                return i;
                            }
                        }
                    }
                }
            }
        }
        let id = self.points.len() as u32;
        self.points.push(p);
        self.cells.entry((cx, cy, cz)).or_default().push(id);
        id
    }
}

/// Whether every side is used by exactly two triangles, once each way, and no triangle has two
/// equal corners.
pub fn is_closed(triangles: &[[u32; 3]]) -> bool {
    open_sides(triangles).is_empty()
}

/// The sides (as the two points, in the way a triangle goes along them) that are not used once
/// each way, and the triangles with two equal corners as the side `(point, point)`.
pub fn open_sides(triangles: &[[u32; 3]]) -> Vec<(u32, u32)> {
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    let mut open = Vec::new();
    for t in triangles {
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            open.push((t[0], t[0]));
            continue;
        }
        for k in 0..3 {
            *count.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    open.extend(
        count
            .iter()
            .filter(|(&(a, b), &n)| n != 1 || count.get(&(b, a)) != Some(&1))
            .map(|(&side, _)| side),
    );
    open.sort_unstable();
    open
}

/// The mesh with its points welded, and whether it is closed.
fn welded(m: &Mesh) -> (Vec<P3>, Vec<[u32; 3]>) {
    let mut w = Welder::new();
    let ids: Vec<u32> = m.vertices.iter().map(|&v| w.add(v)).collect();
    let triangles = m
        .triangles
        .iter()
        .map(|t| [ids[t[0] as usize], ids[t[1] as usize], ids[t[2] as usize]])
        .collect();
    (w.points, triangles)
}

fn check_input(m: &Mesh, which: &str) -> Result<(), String> {
    if m.triangles.is_empty() {
        return Err(format!("the {which} solid has no triangles"));
    }
    if m.vertices
        .iter()
        .any(|v| v.iter().any(|c| !c.is_finite() || c.abs() > 1.0e15))
    {
        return Err(format!("the {which} solid has a place that is not valid"));
    }
    if m.triangles
        .iter()
        .any(|t| t.iter().any(|&i| i as usize >= m.vertices.len()))
    {
        return Err(format!("the {which} solid has a triangle with no corner"));
    }
    let (_, tri) = welded(m);
    if !is_closed(&tri) {
        return Err(format!("the {which} solid is not a closed surface"));
    }
    if m.volume_nm3() <= 0.0 {
        return Err(format!(
            "the {which} solid is turned inside out or holds no volume"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Which triangles cross which
// ---------------------------------------------------------------------------------------------

/// The interval, along `dir`, of the part of a triangle that lies in a plane, given the signed
/// distances of its corners to that plane.
fn interval_in_plane(tri: &[P3], dist: &[f64], dir: P3) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for i in 0..tri.len() {
        let j = (i + 1) % tri.len();
        if dist[i].abs() <= ON_PLANE_NM {
            let t = dot(dir, tri[i]);
            lo = lo.min(t);
            hi = hi.max(t);
        }
        if (dist[i] > ON_PLANE_NM && dist[j] < -ON_PLANE_NM)
            || (dist[i] < -ON_PLANE_NM && dist[j] > ON_PLANE_NM)
        {
            let t = dot(dir, edge_point(tri[i], tri[j], dist[i], dist[j]));
            lo = lo.min(t);
            hi = hi.max(t);
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// The segment along which the surfaces of two triangles cross, as the direction of the line
/// they share and the interval of it that both triangles hold; `None` when they do not cross
/// along a segment of some length.
fn crossing_segment(ta: &[P3; 3], na: P3, tb: &[P3; 3], nb: P3) -> Option<(P3, f64, f64)> {
    let db = [0, 1, 2].map(|i| dot(na, sub(tb[i], ta[0])));
    if db.iter().all(|&d| d > ON_PLANE_NM) || db.iter().all(|&d| d < -ON_PLANE_NM) {
        return None;
    }
    let da = [0, 1, 2].map(|i| dot(nb, sub(ta[i], tb[0])));
    if da.iter().all(|&d| d > ON_PLANE_NM) || da.iter().all(|&d| d < -ON_PLANE_NM) {
        return None;
    }
    let dir = cross(na, nb);
    let l = length(dir);
    if l < 1.0e-9 {
        return None;
    }
    let dir = scale(dir, 1.0 / l);
    let ia = interval_in_plane(ta, &da, dir)?;
    let ib = interval_in_plane(tb, &db, dir)?;
    let (lo, hi) = (ia.0.max(ib.0), ia.1.min(ib.1));
    (hi - lo > 1.0e-6).then_some((dir, lo, hi))
}

/// A grid of the boxes of the triangles of one solid, to find the ones near a box.
struct BoxGrid {
    low: P3,
    cell: P3,
    n: [usize; 3],
    cells: HashMap<usize, Vec<u32>>,
    boxes: Vec<(P3, P3)>,
}

impl BoxGrid {
    fn new(tris: &[[P3; 3]]) -> BoxGrid {
        let boxes: Vec<(P3, P3)> = tris.iter().map(bounds).collect();
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        let mut mean = [0.0f64; 3];
        for (lo, hi) in &boxes {
            for k in 0..3 {
                low[k] = low[k].min(lo[k]);
                high[k] = high[k].max(hi[k]);
                mean[k] += hi[k] - lo[k];
            }
        }
        let count = boxes.len().max(1) as f64;
        let mut n = [1usize; 3];
        let mut cell = [1.0f64; 3];
        for k in 0..3 {
            let extent = (high[k] - low[k]).max(1.0);
            let wanted = (2.0 * mean[k] / count).max(extent / 64.0);
            n[k] = ((extent / wanted).ceil() as usize).clamp(1, 64);
            cell[k] = extent / n[k] as f64;
        }
        let mut grid = BoxGrid {
            low,
            cell,
            n,
            cells: HashMap::new(),
            boxes,
        };
        for i in 0..grid.boxes.len() {
            let (lo, hi) = grid.boxes[i];
            let (a, b) = grid.range(lo, hi);
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        let key = grid.key(x, y, z);
                        grid.cells.entry(key).or_default().push(i as u32);
                    }
                }
            }
        }
        grid
    }

    fn key(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.n[1] + y) * self.n[2] + z
    }

    fn range(&self, lo: P3, hi: P3) -> ([usize; 3], [usize; 3]) {
        let mut a = [0usize; 3];
        let mut b = [0usize; 3];
        for k in 0..3 {
            let top = self.n[k] as f64 - 1.0;
            a[k] = (((lo[k] - self.low[k]) / self.cell[k]).floor()).clamp(0.0, top) as usize;
            b[k] = (((hi[k] - self.low[k]) / self.cell[k]).floor()).clamp(0.0, top) as usize;
        }
        (a, b)
    }

    /// The triangles whose box meets the box `lo`..`hi`.
    fn near(&self, lo: P3, hi: P3) -> Vec<u32> {
        let (a, b) = self.range(lo, hi);
        let mut found = Vec::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(list) = self.cells.get(&self.key(x, y, z)) {
                        found.extend_from_slice(list);
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found.retain(|&i| {
            let (l, h) = self.boxes[i as usize];
            (0..3).all(|k| l[k] <= hi[k] + ON_PLANE_NM && h[k] >= lo[k] - ON_PLANE_NM)
        });
        found
    }
}

/// For each triangle of `a`, the triangles of `b` whose surface crosses it along a segment, and
/// the same the other way round.
fn crossings(a: &[[P3; 3]], b: &[[P3; 3]]) -> (Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let grid = BoxGrid::new(b);
    let normals_a: Vec<Option<P3>> = a.iter().map(unit_normal).collect();
    let normals_b: Vec<Option<P3>> = b.iter().map(unit_normal).collect();
    let mut of_a = vec![Vec::new(); a.len()];
    let mut of_b = vec![Vec::new(); b.len()];
    for (i, ta) in a.iter().enumerate() {
        let Some(na) = normals_a[i] else { continue };
        let (lo, hi) = bounds(ta);
        for j in grid.near(lo, hi) {
            let Some(nb) = normals_b[j as usize] else {
                continue;
            };
            if crossing_segment(ta, na, &b[j as usize], nb).is_some() {
                of_a[i].push(j);
                of_b[j as usize].push(i as u32);
            }
        }
    }
    (of_a, of_b)
}

// ---------------------------------------------------------------------------------------------
// Cutting a triangle into pieces
// ---------------------------------------------------------------------------------------------

/// Cuts a convex polygon by a plane when the plane goes through its inside; `None` when it does
/// not.
fn split_polygon(poly: &[P3], normal: P3, through: P3) -> Option<(Vec<P3>, Vec<P3>)> {
    let d: Vec<f64> = poly.iter().map(|&p| dot(normal, sub(p, through))).collect();
    if !(d.iter().any(|&x| x > ON_PLANE_NM) && d.iter().any(|&x| x < -ON_PLANE_NM)) {
        return None;
    }
    let mut front = Vec::new();
    let mut back = Vec::new();
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        if d[i] >= -ON_PLANE_NM {
            front.push(poly[i]);
        }
        if d[i] <= ON_PLANE_NM {
            back.push(poly[i]);
        }
        if (d[i] > ON_PLANE_NM && d[j] < -ON_PLANE_NM)
            || (d[i] < -ON_PLANE_NM && d[j] > ON_PLANE_NM)
        {
            let p = edge_point(poly[i], poly[j], d[i], d[j]);
            front.push(p);
            back.push(p);
        }
    }
    (front.len() >= 3 && back.len() >= 3).then_some((front, back))
}

/// The pieces a triangle is cut into by the planes of the triangles that cross it. A plane cuts
/// only the pieces that the segment where the two surfaces cross runs through, so the number of
/// pieces grows with the length of that line and not with the square of the number of planes.
fn pieces_of(tri: &[P3; 3], cutters: &[[P3; 3]]) -> Result<Vec<Vec<P3>>, String> {
    let mut pieces: Vec<Vec<P3>> = vec![tri.to_vec()];
    let Some(nt) = unit_normal(tri) else {
        return Ok(pieces);
    };
    for c in cutters {
        let Some(n) = unit_normal(c) else { continue };
        let Some((dir, lo, hi)) = crossing_segment(tri, nt, c, n) else {
            continue;
        };
        let mut next = Vec::with_capacity(pieces.len());
        for p in pieces {
            let d: Vec<f64> = p.iter().map(|&q| dot(n, sub(q, c[0]))).collect();
            let runs =
                interval_in_plane(&p, &d, dir).is_some_and(|(a, b)| b.min(hi) - a.max(lo) > 1.0e-6);
            match runs.then(|| split_polygon(&p, n, c[0])).flatten() {
                Some((f, b)) => {
                    next.push(f);
                    next.push(b);
                }
                None => next.push(p),
            }
        }
        if next.len() > MAX_PIECES {
            return Err(format!(
                "a triangle would be cut into more than {MAX_PIECES} pieces"
            ));
        }
        pieces = next;
    }
    Ok(pieces)
}

// ---------------------------------------------------------------------------------------------
// Inside or outside
// ---------------------------------------------------------------------------------------------

/// The triangles of a solid seen along one axis, to count how many a ray along it goes through.
struct RayGrid {
    along: usize,
    across: (usize, usize),
    low: [f64; 2],
    cell: [f64; 2],
    n: [usize; 2],
    cells: Vec<Vec<u32>>,
    tris: Vec<[P3; 3]>,
}

impl RayGrid {
    fn new(tris: &[[P3; 3]], along: usize) -> RayGrid {
        let across = match along {
            0 => (1, 2),
            1 => (2, 0),
            _ => (0, 1),
        };
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for t in tris {
            for p in t {
                low[0] = low[0].min(p[across.0]);
                high[0] = high[0].max(p[across.0]);
                low[1] = low[1].min(p[across.1]);
                high[1] = high[1].max(p[across.1]);
            }
        }
        let side = ((tris.len() as f64).sqrt().ceil() as usize).clamp(1, 256);
        let n = [side, side];
        let cell = [
            ((high[0] - low[0]) / side as f64).max(1.0e-9),
            ((high[1] - low[1]) / side as f64).max(1.0e-9),
        ];
        let mut grid = RayGrid {
            along,
            across,
            low,
            cell,
            n,
            cells: vec![Vec::new(); side * side],
            tris: tris.to_vec(),
        };
        for (i, t) in tris.iter().enumerate() {
            let (lo, hi) = bounds(t);
            let (a0, b0) = grid.span(0, lo[across.0], hi[across.0]);
            let (a1, b1) = grid.span(1, lo[across.1], hi[across.1]);
            for x in a0..=b0 {
                for y in a1..=b1 {
                    grid.cells[x * side + y].push(i as u32);
                }
            }
        }
        grid
    }

    fn span(&self, k: usize, lo: f64, hi: f64) -> (usize, usize) {
        let top = self.n[k] as f64 - 1.0;
        let a = ((lo - self.low[k]) / self.cell[k]).floor().clamp(0.0, top) as usize;
        let b = ((hi - self.low[k]) / self.cell[k]).floor().clamp(0.0, top) as usize;
        (a, b)
    }

    /// Whether the point is inside; `None` when the ray goes through an edge or a corner so that
    /// the count is not to be trusted.
    fn inside(&self, p: P3) -> Option<bool> {
        let (u, v) = self.across;
        let k = self.along;
        let side = self.n[0];
        let x = ((p[u] - self.low[0]) / self.cell[0]).floor();
        let y = ((p[v] - self.low[1]) / self.cell[1]).floor();
        if x < 0.0 || y < 0.0 || x >= self.n[0] as f64 || y >= self.n[1] as f64 {
            return Some(false);
        }
        let mut hits = 0u32;
        for &i in &self.cells[x as usize * side + y as usize] {
            let t = &self.tris[i as usize];
            let e = |a: P3, b: P3| (b[u] - a[u]) * (p[v] - a[v]) - (b[v] - a[v]) * (p[u] - a[u]);
            let (e0, e1, e2) = (e(t[0], t[1]), e(t[1], t[2]), e(t[2], t[0]));
            // twice the area of the triangle as seen along the ray
            let twice = (t[1][u] - t[0][u]) * (t[2][v] - t[0][v])
                - (t[1][v] - t[0][v]) * (t[2][u] - t[0][u]);
            if twice.abs() < 1.0e-9 {
                continue;
            }
            let scale = twice.abs();
            let edge = 1.0e-9 * scale;
            if e0.abs() <= edge || e1.abs() <= edge || e2.abs() <= edge {
                // on the line of an edge: only an issue when it is also inside the span
                let near_inside = (e0 * twice.signum() >= -edge)
                    && (e1 * twice.signum() >= -edge)
                    && (e2 * twice.signum() >= -edge);
                if near_inside {
                    return None;
                }
                continue;
            }
            let s = twice.signum();
            if e0 * s < 0.0 || e1 * s < 0.0 || e2 * s < 0.0 {
                continue;
            }
            let w = [e1 / twice, e2 / twice, e0 / twice];
            let at = w[0] * t[0][k] + w[1] * t[1][k] + w[2] * t[2][k];
            if at > p[k] {
                hits += 1;
            }
        }
        Some(hits % 2 == 1)
    }
}

/// Tells whether points are inside a solid, by the majority of the rays along the three axes.
struct Inside {
    grids: [RayGrid; 3],
}

impl Inside {
    fn new(tris: &[[P3; 3]]) -> Inside {
        Inside {
            grids: [0, 1, 2].map(|k| RayGrid::new(tris, k)),
        }
    }

    fn of(&self, p: P3) -> bool {
        let votes: Vec<bool> = self.grids.iter().filter_map(|g| g.inside(p)).collect();
        let yes = votes.iter().filter(|&&v| v).count();
        match votes.len() {
            0 => false,
            n => yes * 2 > n || (yes * 2 == n && votes[0]),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Putting the pieces together
// ---------------------------------------------------------------------------------------------

fn centre(poly: &[P3]) -> P3 {
    let mut c = [0.0; 3];
    for p in poly {
        c = add(c, *p);
    }
    scale(c, 1.0 / poly.len() as f64)
}

/// The triangles of the pieces of a solid that the operation keeps.
fn keep(
    tris: &[[P3; 3]],
    cutters: &[Vec<u32>],
    other: &[[P3; 3]],
    inside_other: &Inside,
    keep_inside: bool,
    flip: bool,
    out: &mut Vec<[P3; 3]>,
) -> Result<usize, String> {
    let mut used = 0;
    for (i, t) in tris.iter().enumerate() {
        let list: Vec<[P3; 3]> = cutters[i].iter().map(|&j| other[j as usize]).collect();
        let mut kept_any = false;
        for piece in pieces_of(t, &list)? {
            if inside_other.of(centre(&piece)) != keep_inside {
                continue;
            }
            kept_any = true;
            for k in 1..piece.len() - 1 {
                let tri = if flip {
                    [piece[0], piece[k + 1], piece[k]]
                } else {
                    [piece[0], piece[k], piece[k + 1]]
                };
                out.push(tri);
            }
        }
        if kept_any {
            used += 1;
        }
    }
    Ok(used)
}

/// Splits the sides that have another point of the surface on them, so that the triangles that
/// meet along a side share its points.
///
/// Two points a fraction of a nanometre apart can each lie on a side that ends in the other, and
/// splitting would then give the same triangles for ever. Such a pair is made one point and the
/// splitting starts again; every time there is one point less, so it ends.
fn split_sides(points: &[P3], mut triangles: Vec<[u32; 3]>) -> Result<Vec<[u32; 3]>, String> {
    loop {
        match split_pass(points, &triangles)? {
            Split::Done(done) => return Ok(done),
            Split::Cycle { gone, kept } => {
                for t in &mut triangles {
                    for i in t.iter_mut() {
                        if *i == gone {
                            *i = kept;
                        }
                    }
                }
                triangles.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
            }
        }
    }
}

/// What one pass of [`split_sides`] gave.
enum Split {
    /// Every side was split at the points on it.
    Done(Vec<[u32; 3]>),
    /// The splitting went round: the point `gone` has to become the point `kept`.
    Cycle { gone: u32, kept: u32 },
}

fn split_pass(points: &[P3], triangles: &[[u32; 3]]) -> Result<Split, String> {
    let mut used: Vec<u32> = triangles.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let mut by_x: Vec<(f64, u32)> = used.iter().map(|&i| (points[i as usize][0], i)).collect();
    by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
    let tol = 2.0 * WELD_NM;

    let on_side = |a: u32, b: u32| -> Vec<(f64, u32)> {
        let (p, q) = (points[a as usize], points[b as usize]);
        let d = sub(q, p);
        let l2 = dot(d, d);
        let mut found = Vec::new();
        if l2 <= 0.0 {
            return found;
        }
        let lo = p[0].min(q[0]) - tol;
        let hi = p[0].max(q[0]) + tol;
        let start = by_x.partition_point(|e| e.0 < lo);
        for &(x, id) in &by_x[start..] {
            if x > hi {
                break;
            }
            if id == a || id == b {
                continue;
            }
            let v = points[id as usize];
            if v[1] < p[1].min(q[1]) - tol
                || v[1] > p[1].max(q[1]) + tol
                || v[2] < p[2].min(q[2]) - tol
                || v[2] > p[2].max(q[2]) + tol
            {
                continue;
            }
            let t = dot(sub(v, p), d) / l2;
            let at = add(p, scale(d, t));
            let len = l2.sqrt();
            if t * len > 1.5 * WELD_NM
                && (1.0 - t) * len > 1.5 * WELD_NM
                && length(sub(v, at)) <= tol
            {
                found.push((t, id));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found
    };

    let mut done = Vec::with_capacity(triangles.len());
    let mut stack = triangles.to_vec();
    let mut splits: HashMap<[u32; 3], u32> = HashMap::new();
    let mut steps = 0usize;
    while let Some(t) = stack.pop() {
        steps += 1;
        if steps > 50_000_000 {
            return Err("the sides of the result could not be put in order".to_owned());
        }
        // a triangle that has gone thin (its corners on one line to within the reach of the
        // search below) has no area: the sides next to it hold its points
        if thin(&t.map(|i| points[i as usize]), 2.0 * tol) {
            continue;
        }
        let mut split = false;
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let on = on_side(a, b);
            if on.is_empty() {
                continue;
            }
            // the same triangle, whichever corner it starts at
            let turned = [t, [t[1], t[2], t[0]], [t[2], t[0], t[1]]];
            let count = splits
                .entry(turned.into_iter().min().unwrap_or(t))
                .or_insert(0);
            *count += 1;
            if *count > MAX_SPLITS_OF_ONE {
                let gap = |i: u32, j: u32| length(sub(points[i as usize], points[j as usize]));
                let near = on
                    .iter()
                    .flat_map(|&(_, p)| [(p, a), (p, b)])
                    .min_by(|x, y| gap(x.0, x.1).total_cmp(&gap(y.0, y.1)));
                return match near {
                    Some((gone, kept)) if gap(gone, kept) <= JOIN_NM => {
                        Ok(Split::Cycle { gone, kept })
                    }
                    _ => Err("the sides of the result could not be put in order".to_owned()),
                };
            }
            let mut chain = vec![a];
            chain.extend(on.iter().map(|e| e.1));
            chain.push(b);
            for w in chain.windows(2) {
                stack.push([w[0], w[1], c]);
            }
            split = true;
            break;
        }
        if !split {
            done.push(t);
        }
    }
    Ok(Split::Done(done))
}

/// Whether two triangles of one plane share some area: no side of either one has the other
/// wholly beyond it.
fn overlap_in_plane(a: &[P3; 3], b: &[P3; 3], normal: P3) -> bool {
    for (t, other) in [(a, b), (b, a)] {
        for k in 0..3 {
            let side = cross(normal, sub(t[(k + 1) % 3], t[k]));
            let len = length(side);
            if len <= 0.0 {
                return false;
            }
            let reach = |p: &P3| dot(sub(*p, t[k]), side) / len;
            let span = |tri: &[P3; 3]| {
                tri.iter()
                    .map(reach)
                    .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
            };
            let ((a_lo, a_hi), (b_lo, b_hi)) = (span(t), span(other));
            if b_hi <= a_lo + WELD_NM || a_hi <= b_lo + WELD_NM {
                return false;
            }
        }
    }
    true
}

/// The move of the second solid of a union: along every axis across a face where the two solids
/// touch it goes the way that face looks, into the first one, so that they share a sliver and become one.
fn union_shift(a: &[[P3; 3]], b: &[[P3; 3]]) -> P3 {
    let mut shift = SHIFT_NM;
    if a.is_empty() || b.is_empty() {
        return shift;
    }
    let grid = BoxGrid::new(b);
    for ta in a {
        let Some(na) = unit_normal(ta) else { continue };
        let (lo, hi) = bounds(ta);
        for j in grid.near(lo, hi) {
            let tb = &b[j as usize];
            let Some(nb) = unit_normal(tb) else { continue };
            if dot(na, nb) > -1.0 + 1.0e-9
                || dot(sub(tb[0], ta[0]), na).abs() > WELD_NM
                || !overlap_in_plane(ta, tb, na)
            {
                continue;
            }
            for k in 0..3 {
                if nb[k].abs() > 1.0e-6 {
                    shift[k] = SHIFT_NM[k] * nb[k].signum();
                }
            }
        }
    }
    shift
}

/// The move of the second solid of a difference. A corner of it on a face that lies flush with a
/// face of the first one, both looking the same way, goes out along that way: it reaches past the
/// first solid and no skin is left over the opening.
fn difference_move(a: &[[P3; 3]], b: &[[P3; 3]]) -> Vec<[P3; 3]> {
    let bits = |p: P3| p.map(f64::to_bits);
    let mut ways: std::collections::HashMap<[u64; 3], P3> = std::collections::HashMap::new();
    if !a.is_empty() && !b.is_empty() {
        let grid = BoxGrid::new(b);
        for ta in a {
            let Some(na) = unit_normal(ta) else { continue };
            let (lo, hi) = bounds(ta);
            for j in grid.near(lo, hi) {
                let tb = &b[j as usize];
                let Some(nb) = unit_normal(tb) else { continue };
                if dot(na, nb) < 1.0 - 1.0e-9
                    || dot(sub(tb[0], ta[0]), na).abs() > WELD_NM
                    || !overlap_in_plane(ta, tb, na)
                {
                    continue;
                }
                for p in tb {
                    let way = ways.entry(bits(*p)).or_insert([0.0; 3]);
                    for k in 0..3 {
                        if nb[k].abs() > 1.0e-6 {
                            way[k] = nb[k].signum();
                        }
                    }
                }
            }
        }
    }
    b.iter()
        .map(|t| {
            t.map(|p| {
                let mut shift = SHIFT_NM;
                if let Some(way) = ways.get(&bits(p)) {
                    for k in 0..3 {
                        if way[k] != 0.0 {
                            shift[k] = SHIFT_NM[k] * way[k];
                        }
                    }
                }
                add(p, shift)
            })
        })
        .collect()
}

/// The union, the difference or the intersection of two closed solids of triangles.
///
/// Both surfaces must be closed and turned outwards. The result has at most `max_triangles`
/// triangles. `closed` of the outcome says whether the result is a closed surface.
pub fn boolean(a: &Mesh, b: &Mesh, op: Op, max_triangles: usize) -> Result<Outcome, String> {
    check_input(a, "first")?;
    check_input(b, "second")?;
    let ta = corners(a);
    let unmoved = corners(b);
    let tb: Vec<[P3; 3]> = if op == Op::Difference {
        difference_move(&ta, &unmoved)
    } else {
        let shift = if op == Op::Union {
            union_shift(&ta, &unmoved)
        } else {
            SHIFT_NM
        };
        unmoved
            .into_iter()
            .map(|t| t.map(|p| add(p, shift)))
            .collect()
    };
    let (of_a, of_b) = crossings(&ta, &tb);
    let in_b = Inside::new(&tb);
    let in_a = Inside::new(&ta);

    let mut kept: Vec<[P3; 3]> = Vec::new();
    let (a_inside, b_inside, b_flip) = match op {
        Op::Union => (false, false, false),
        Op::Difference => (false, true, true),
        Op::Intersection => (true, true, false),
    };
    let from_first = keep(&ta, &of_a, &tb, &in_b, a_inside, false, &mut kept)?;
    if kept.len() > max_triangles {
        return Err(format!(
            "the result has more than {max_triangles} triangles"
        ));
    }
    let from_second = keep(&tb, &of_b, &ta, &in_a, b_inside, b_flip, &mut kept)?;
    if kept.len() > max_triangles {
        return Err(format!(
            "the result has more than {max_triangles} triangles"
        ));
    }

    let mut w = Welder::new();
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(kept.len());
    for t in &kept {
        // a triangle whose corners lie on one line has no area: the fan of a piece with corners
        // along one of its sides makes them, and the sides next to it hold the same points
        if thin(t, WELD_NM) {
            continue;
        }
        let ids = t.map(|p| w.add(p));
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
            triangles.push(ids);
        }
    }
    let triangles = split_sides(&w.points, triangles)?;
    if triangles.len() > max_triangles {
        return Err(format!(
            "the result has more than {max_triangles} triangles"
        ));
    }
    let closed = !triangles.is_empty() && is_closed(&triangles);
    let mesh = compact(&w.points, &triangles);
    Ok(Outcome {
        mesh,
        closed: closed || triangles.is_empty(),
        from_first,
        from_second,
    })
}

/// Whether the three corners lie on one line to within `limit`: the smallest height of the
/// triangle is the double of its area over its longest side.
fn thin(t: &[P3; 3], limit: f64) -> bool {
    let twice = length(cross(sub(t[1], t[0]), sub(t[2], t[0])));
    let longest = (0..3)
        .map(|k| length(sub(t[(k + 1) % 3], t[k])))
        .fold(0.0f64, f64::max);
    longest <= limit || twice / longest <= limit
}

/// Whether each of the points lies inside the closed solid (a point on its surface may be said
/// either way). The surface is not checked: ask a surface that is closed.
pub fn contains_each(mesh: &Mesh, points: &[P3]) -> Vec<bool> {
    if mesh.triangles.is_empty() {
        return vec![false; points.len()];
    }
    let inside = Inside::new(&corners(mesh));
    points.iter().map(|&p| inside.of(p)).collect()
}

/// The mesh of the triangles with only the points they use.
fn compact(points: &[P3], triangles: &[[u32; 3]]) -> Mesh {
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut vertices = Vec::new();
    let mut out = Vec::with_capacity(triangles.len());
    for t in triangles {
        let mut row = [0u32; 3];
        for k in 0..3 {
            row[k] = *map.entry(t[k]).or_insert_with(|| {
                vertices.push(points[t[k] as usize]);
                (vertices.len() - 1) as u32
            });
        }
        out.push(row);
    }
    Mesh {
        vertices,
        triangles: out,
    }
}

#[cfg(test)]
mod tests;
