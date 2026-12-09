// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/mass.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Volume and mass of an enclosure, in integers.
//!
//! Volumes are whole cubic nanometres, masses whole micrograms. The only irrational number is pi,
//! used as the ratio [`PI_NUM`] / [`PI_DEN`] (12 decimals, a relative error below 10^-12), so the
//! same model gives the same figure on every platform. A calculation that does not fit in 128
//! bits is refused instead of wrapping.

use crate::enclosure::{Enclosure, Face, Hole, HoleStyle, Treatment};
use crate::units::div_round_half_away;
use crate::{CadError, Length};

/// The numerator of the ratio used for pi.
pub const PI_NUM: i128 = 3_141_592_653_590;

/// The denominator of the ratio used for pi.
pub const PI_DEN: i128 = 1_000_000_000_000;

/// A volume with the statement of how far it can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// Cubic nanometres.
    pub nm3: i128,
    /// True when every hole lies entirely in the thin part of its face, so that the figure is the
    /// whole volume of the holes; false when some hole reaches a corner or a thicker part, and the
    /// figure of the holes is then a lower bound (the box material is an upper bound).
    pub exact: bool,
}

/// The volume of a round cylinder in cubic nanometres, rounded half away from zero.
pub fn cylinder_volume_nm3(diameter: Length, height: Length) -> Result<i128, CadError> {
    let d = i128::from(diameter.get());
    let h = i128::from(height.get());
    let n = d
        .checked_mul(d)
        .and_then(|x| x.checked_mul(h))
        .and_then(|x| x.checked_mul(PI_NUM))
        .ok_or(CadError::Overflow("volume"))?;
    div_round_half_away(n, 4 * PI_DEN)
}

/// The volume of a hole of the given diameter and style that crosses material of the given
/// thickness, in cubic nanometres: the straight part plus the countersink or the counterbore, or
/// the rectangle or the slot.
pub fn hole_volume_nm3(
    diameter: Length,
    style: HoleStyle,
    thickness: Length,
) -> Result<i128, CadError> {
    let overflow = || CadError::Overflow("volume");
    let (d, t) = (i128::from(diameter.get()), i128::from(thickness.get()));
    match style {
        HoleStyle::Plain => cylinder_volume_nm3(diameter, thickness),
        // the cone of 90 degrees over the cylinder: pi (D - d)^2 (D + 2 d) / 24
        HoleStyle::Countersunk { head_diameter } => {
            let h = i128::from(head_diameter.get());
            let n = (h - d)
                .checked_mul(h - d)
                .and_then(|x| x.checked_mul(h + 2 * d))
                .and_then(|x| x.checked_mul(PI_NUM))
                .ok_or_else(overflow)?;
            cylinder_volume_nm3(diameter, thickness)?
                .checked_add(div_round_half_away(n, 24 * PI_DEN)?)
                .ok_or_else(overflow)
        }
        // the ring between the two circles over the depth: pi (D^2 - d^2) k / 4
        HoleStyle::Counterbored {
            head_diameter,
            depth,
        } => {
            let h = i128::from(head_diameter.get());
            let n = (h * h - d * d)
                .checked_mul(i128::from(depth.get()))
                .and_then(|x| x.checked_mul(PI_NUM))
                .ok_or_else(overflow)?;
            cylinder_volume_nm3(diameter, thickness)?
                .checked_add(div_round_half_away(n, 4 * PI_DEN)?)
                .ok_or_else(overflow)
        }
        HoleStyle::Rectangular { height } => d
            .checked_mul(i128::from(height.get()))
            .and_then(|x| x.checked_mul(t))
            .ok_or_else(overflow),
        // a rectangle between the two half circles plus the circle they make together
        HoleStyle::Oval { length, .. } => {
            let straight = (i128::from(length.get()) - d)
                .checked_mul(d)
                .and_then(|x| x.checked_mul(t))
                .ok_or_else(overflow)?;
            straight
                .checked_add(cylinder_volume_nm3(diameter, thickness)?)
                .ok_or_else(overflow)
        }
    }
}

/// The mass in whole micrograms of a volume of a material of the given density (kilograms per
/// cubic metre), rounded half away from zero. One cubic millimetre of water weighs 1000 micrograms.
pub fn mass_micrograms(volume_nm3: i128, density_kg_m3: u32) -> Result<i128, CadError> {
    let n = volume_nm3
        .checked_mul(i128::from(density_kg_m3))
        .ok_or(CadError::Overflow("mass"))?;
    div_round_half_away(n, 1_000_000_000_000_000_000)
}

/// The volume taken from the four vertical edges by a treatment, for a box `z` high.
fn vertical_edges_volume(t: Treatment, z: i128) -> Result<i128, CadError> {
    let overflow = CadError::Overflow("volume");
    match t {
        Treatment::Sharp => Ok(0),
        // four triangles of s^2 / 2 along the height
        Treatment::Chamfer(s) => {
            let s = i128::from(s.get());
            s.checked_mul(s)
                .and_then(|x| x.checked_mul(z))
                .and_then(|x| x.checked_mul(2))
                .ok_or(overflow)
        }
        // four corners of s^2 (1 - pi / 4) along the height
        Treatment::Round(s) => {
            let s = i128::from(s.get());
            let n = s
                .checked_mul(s)
                .and_then(|x| x.checked_mul(z))
                .and_then(|x| x.checked_mul(4 * PI_DEN - PI_NUM))
                .ok_or(overflow)?;
            div_round_half_away(n, PI_DEN)
        }
    }
}

/// The volume taken from the four edges around the lid (or the floor) by a treatment, for a box
/// whose length and width add up to `xy`. The strips meet at the corners in a mitre.
fn rim_edges_volume(t: Treatment, xy: i128) -> Result<i128, CadError> {
    let overflow = CadError::Overflow("volume");
    match t {
        Treatment::Sharp => Ok(0),
        // c^2 (X + Y) - 4 c^3 / 3
        Treatment::Chamfer(c) => {
            let c = i128::from(c.get());
            let first = c
                .checked_mul(c)
                .and_then(|x| x.checked_mul(xy))
                .and_then(|x| x.checked_mul(3))
                .ok_or(CadError::Overflow("volume"))?;
            let second = c
                .checked_mul(c)
                .and_then(|x| x.checked_mul(c))
                .and_then(|x| x.checked_mul(4))
                .ok_or(overflow)?;
            div_round_half_away(first - second, 3)
        }
        // (X + Y) r^2 (4 - pi) / 2 - 20 r^3 / 3 + 2 pi r^3
        Treatment::Round(r) => {
            let r = i128::from(r.get());
            let r2 = r.checked_mul(r).ok_or(CadError::Overflow("volume"))?;
            let r3 = r2.checked_mul(r).ok_or(CadError::Overflow("volume"))?;
            let first = r2
                .checked_mul(xy)
                .and_then(|x| x.checked_mul(3 * (4 * PI_DEN - PI_NUM)))
                .ok_or(CadError::Overflow("volume"))?;
            let second = r3.checked_mul(12 * PI_NUM - 40 * PI_DEN).ok_or(overflow)?;
            div_round_half_away(first + second, 6 * PI_DEN)
        }
    }
}

impl Enclosure {
    /// The volume of the outer box, without removing the inner space or the holes.
    pub fn outer_volume_nm3(&self) -> i128 {
        let (x, y, z) = self.params().outer();
        i128::from(x.get()) * i128::from(y.get()) * i128::from(z.get())
    }

    /// The thickness of the material that a hole of this face crosses where the face is thin: the
    /// wall for the four sides, the lid for the top and the floor for the bottom.
    fn thin_depth(&self, face: Face) -> Length {
        match face {
            Face::Front | Face::Back | Face::Left | Face::Right => self.params().wall,
            Face::Top => self.params().lid,
            Face::Bottom => self.params().floor,
        }
    }

    /// Whether the circle of a hole lies in the thin part of its face, away from the corners
    /// where the walls meet and from the floor and the lid.
    fn hole_in_thin_part(&self, hole: &Hole) -> bool {
        let p = self.params();
        let (x, y, _) = p.outer();
        let (wall, floor) = (i128::from(p.wall.get()), i128::from(p.floor.get()));
        let inner_h = i128::from(p.inner_height.get());
        let (su, sv) = hole.style.footprint(hole.diameter);
        let (u, v) = (i128::from(hole.u.get()), i128::from(hole.v.get()));
        // 2 * centre -/+ size against 2 * bounds, so a half nanometre never matters
        let within =
            |c: i128, lo: i128, hi: i128, e: i128| 2 * c - e >= 2 * lo && 2 * c + e <= 2 * hi;
        let (x, y) = (i128::from(x.get()), i128::from(y.get()));
        match hole.face {
            Face::Front | Face::Back => {
                within(u, wall, x - wall, su) && within(v, floor, floor + inner_h, sv)
            }
            Face::Left | Face::Right => {
                within(u, wall, y - wall, su) && within(v, floor, floor + inner_h, sv)
            }
            Face::Top | Face::Bottom => {
                within(u, wall, x - wall, su) && within(v, wall, y - wall, sv)
            }
        }
    }

    /// The volume of the holes: each is as long as the thin part of its face is thick, with its
    /// countersink or counterbore when it has one.
    pub fn holes_volume(&self) -> Result<Volume, CadError> {
        let mut total: i128 = 0;
        let mut exact = true;
        for hole in self.holes().values() {
            let v = hole_volume_nm3(hole.diameter, hole.style, self.thin_depth(hole.face))?;
            total = total.checked_add(v).ok_or(CadError::Overflow("volume"))?;
            exact &= self.hole_in_thin_part(hole);
        }
        Ok(Volume { nm3: total, exact })
    }

    /// The volume that rounded and chamfered edges take from the outer box. It is exact when the
    /// vertical edges are left sharp or when the edges of the lid and of the floor are; when both
    /// kinds are treated the strips overlap at the corners, the overlap is counted twice and the
    /// figure says it is not exact.
    pub fn edging_volume(&self) -> Result<Volume, CadError> {
        let edging = self.edging();
        let (x, y, z) = self.params().outer();
        let xy = i128::from(x.get()) + i128::from(y.get());
        let vertical = vertical_edges_volume(edging.vertical, i128::from(z.get()))?;
        let top = rim_edges_volume(edging.top, xy)?;
        let bottom = rim_edges_volume(edging.bottom, xy)?;
        let total = vertical
            .checked_add(top)
            .and_then(|v| v.checked_add(bottom))
            .ok_or(CadError::Overflow("volume"))?;
        let overlap =
            !edging.vertical.is_sharp() && (!edging.top.is_sharp() || !edging.bottom.is_sharp());
        Ok(Volume {
            nm3: total,
            exact: !overlap,
        })
    }

    /// The volume that the posts, the centring lip and the holes of the lid fixing add to the box
    /// or take from it: what is added, what is taken away, and whether the figure is exact. A foot
    /// of a post is a cone cut off whose volume is exact. A hole of the lid that is not wholly in
    /// the lid is as long as the lid is thick and the figure says it is not exact.
    fn mounting_volume(&self) -> Result<(i128, i128, bool), CadError> {
        let overflow = || CadError::Overflow("volume");
        let (mut added, mut removed, mut exact) = (0i128, 0i128, true);
        for post in self.posts().values() {
            let pillar = match post.base {
                Some(base) => {
                    let rest = Length::new(post.height.get() - base.height.get())?;
                    frustum_volume_nm3(base.diameter, post.outer_diameter, base.height)?
                        .checked_add(cylinder_volume_nm3(post.outer_diameter, rest)?)
                        .ok_or_else(overflow)?
                }
                None => cylinder_volume_nm3(post.outer_diameter, post.height)?,
            };
            added = added.checked_add(pillar).ok_or_else(overflow)?;
            let bore = cylinder_volume_nm3(post.bore_diameter, post.bore_depth)?;
            removed = removed.checked_add(bore).ok_or_else(overflow)?;
        }
        if let Some(rings) = self.lip_rings() {
            let (outer, inner, depth) = rings?;
            let ring = (outer.0 * outer.1 - inner.0 * inner.1)
                .checked_mul(depth)
                .ok_or_else(overflow)?;
            added = added.checked_add(ring).ok_or_else(overflow)?;
        }
        for hole in self.derived_lid_holes()? {
            let v = hole_volume_nm3(hole.diameter, hole.style, self.params().lid)?;
            removed = removed.checked_add(v).ok_or_else(overflow)?;
            exact &= self.hole_in_thin_part(&hole);
        }
        Ok((added, removed, exact))
    }

    /// The rectangles of the centring lip, when there is one: the outer size, the inner size (both
    /// along X and along Y, in nanometres) and how far the ring hangs below the lid.
    #[allow(clippy::type_complexity)]
    fn lip_rings(&self) -> Option<Result<((i128, i128), (i128, i128), i128), CadError>> {
        let lid = self.lid()?;
        let lip = lid.lip.as_ref()?;
        let p = self.params();
        let c = i128::from(lid.clearance.get());
        let t = i128::from(lip.thickness.get());
        let outer = (
            i128::from(p.inner_length.get()) - 2 * c,
            i128::from(p.inner_width.get()) - 2 * c,
        );
        let inner = (outer.0 - 2 * t, outer.1 - 2 * t);
        if inner.0 <= 0 || inner.1 <= 0 {
            return Some(Err(CadError::LidFixing(
                "the lip is as thick as the opening is wide".into(),
            )));
        }
        Some(Ok((outer, inner, i128::from(lip.depth.get()))))
    }

    /// The volume of material: the outer box, minus the inner space, minus the treatment of the
    /// edges, minus the holes (those of the lid fixing among them), plus the posts with their
    /// bores and the centring lip, plus the extrusions and minus the pockets. A model with an
    /// extrusion or a pocket is not exact: its volume comes from the area of an outline that may
    /// have arcs (a rounded figure).
    pub fn material_volume_with_holes(&self) -> Result<Volume, CadError> {
        let holes = self.holes_volume()?;
        let edges = self.edging_volume()?;
        let (added, removed) = self.features_volume_nm3();
        let (mount_added, mount_removed, mount_exact) = self.mounting_volume()?;
        Ok(Volume {
            nm3: self.material_volume_nm3() - edges.nm3 - holes.nm3 + added - removed + mount_added
                - mount_removed,
            exact: holes.exact && edges.exact && mount_exact && self.features().is_empty(),
        })
    }
}

/// The volume of a cone cut off, from a diameter at the floor to a smaller one, in cubic
/// nanometres: pi h (D^2 + D d + d^2) / 12.
fn frustum_volume_nm3(wide: Length, narrow: Length, height: Length) -> Result<i128, CadError> {
    let (w, n, h) = (
        i128::from(wide.get()),
        i128::from(narrow.get()),
        i128::from(height.get()),
    );
    let sum = w * w + w * n + n * n;
    let num = sum
        .checked_mul(h)
        .and_then(|x| x.checked_mul(PI_NUM))
        .ok_or(CadError::Overflow("volume"))?;
    div_round_half_away(num, 12 * PI_DEN)
}

// ---------------------------------------------------------------------------------------------
// Centre of mass and moments of inertia
// ---------------------------------------------------------------------------------------------

/// An unsigned 256-bit integer (four 64-bit limbs, least significant first). The moments of a box
/// of a hundred millimetres already need more than 128 bits when written in nanometres, and a
/// moment must not be rounded before the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct U256([u64; 4]);

impl U256 {
    const ZERO: U256 = U256([0; 4]);

    fn from_u128(v: u128) -> U256 {
        U256([v as u64, (v >> 64) as u64, 0, 0])
    }

    fn to_u128(self) -> Option<u128> {
        if self.0[2] != 0 || self.0[3] != 0 {
            None
        } else {
            Some(u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
        }
    }

    fn add(&self, other: &U256) -> Option<U256> {
        let mut out = [0u64; 4];
        let mut carry = false;
        for ((r, a), b) in out.iter_mut().zip(self.0.iter()).zip(other.0.iter()) {
            let (s1, c1) = a.overflowing_add(*b);
            let (s2, c2) = s1.overflowing_add(u64::from(carry));
            *r = s2;
            carry = c1 || c2;
        }
        if carry {
            None
        } else {
            Some(U256(out))
        }
    }

    /// The difference, or `None` when `other` is larger.
    fn sub(&self, other: &U256) -> Option<U256> {
        let mut out = [0u64; 4];
        let mut borrow = false;
        for ((r, a), b) in out.iter_mut().zip(self.0.iter()).zip(other.0.iter()) {
            let (s1, c1) = a.overflowing_sub(*b);
            let (s2, c2) = s1.overflowing_sub(u64::from(borrow));
            *r = s2;
            borrow = c1 || c2;
        }
        if borrow {
            None
        } else {
            Some(U256(out))
        }
    }

    fn mul_u64(&self, m: u64) -> Option<U256> {
        let mut out = [0u64; 4];
        let mut carry: u128 = 0;
        for (r, a) in out.iter_mut().zip(self.0.iter()) {
            let t = u128::from(*a) * u128::from(m) + carry;
            *r = t as u64;
            carry = t >> 64;
        }
        if carry != 0 {
            None
        } else {
            Some(U256(out))
        }
    }

    fn mul_u128(&self, m: u128) -> Option<U256> {
        let low = self.mul_u64(m as u64)?;
        let high_factor = (m >> 64) as u64;
        if high_factor == 0 {
            return Some(low);
        }
        let high = self.mul_u64(high_factor)?;
        if high.0[3] != 0 {
            return None;
        }
        let shifted = U256([0, high.0[0], high.0[1], high.0[2]]);
        low.add(&shifted)
    }

    fn bit(&self, i: usize) -> bool {
        (self.0[i / 64] >> (i % 64)) & 1 == 1
    }

    /// The quotient and the remainder of a division by a number below 2^126.
    fn div_rem_u128(&self, d: u128) -> Option<(U256, u128)> {
        if d == 0 || d >= 1 << 126 {
            return None;
        }
        let mut quotient = [0u64; 4];
        let mut rem: u128 = 0;
        for i in (0..256).rev() {
            rem = (rem << 1) | u128::from(self.bit(i));
            if rem >= d {
                rem -= d;
                quotient[i / 64] |= 1u64 << (i % 64);
            }
        }
        Some((U256(quotient), rem))
    }

    /// `self / d` rounded half up.
    fn round_div(&self, d: u128) -> Option<U256> {
        let doubled = self.mul_u128(2)?.add(&U256::from_u128(d))?;
        Some(doubled.div_rem_u128(d.checked_mul(2)?)?.0)
    }
}

/// A sum of terms of both signs, kept as the sum of the positive ones and the sum of the negative
/// ones so that nothing is subtracted before the end.
#[derive(Debug, Clone, Copy)]
struct Signed {
    pos: U256,
    neg: U256,
}

impl Signed {
    const ZERO: Signed = Signed {
        pos: U256::ZERO,
        neg: U256::ZERO,
    };

    fn add(&mut self, negative: bool, magnitude: U256) -> Option<()> {
        if negative {
            self.neg = self.neg.add(&magnitude)?;
        } else {
            self.pos = self.pos.add(&magnitude)?;
        }
        Some(())
    }

    /// Adds another sum, or takes it away when `negative`.
    fn merge(&mut self, other: &Signed, negative: bool) -> Option<()> {
        self.add(negative, other.pos)?;
        self.add(!negative, other.neg)
    }

    /// Whether the value is negative, and its size.
    fn value(&self) -> (bool, U256) {
        match self.pos.sub(&self.neg) {
            Some(d) => (false, d),
            None => (true, self.neg.sub(&self.pos).unwrap_or(U256::ZERO)),
        }
    }
}

/// One part of the solid: a box or a cylinder, added or taken away. Lengths are in half
/// nanometres so that the centre of every part is a whole number.
#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Whether the part is taken away from the solid.
    remove: bool,
    /// The volume in cubic nanometres.
    volume: i128,
    /// The centre in half nanometres.
    centre: [i128; 3],
    /// 48 times the variance of the part along each axis, in square half nanometres.
    spread: [i128; 3],
}

/// Where a hole enters the box.
struct Place {
    /// The axis the hole runs along: 0 for X, 1 for Y, 2 for Z.
    axis: usize,
    /// Whether the way into the material goes towards larger values of the axis.
    inward_is_up: bool,
    /// The position of the face along the axis, in nanometres.
    face_at: i128,
    /// The two other axes with the position of the centre of the hole on each, in nanometres:
    /// first the direction of `u` of the face, then the direction of `v`.
    across: [(usize, i128); 2],
}

/// The sums over all the parts.
struct Sums {
    volume: i128,
    m1: [Signed; 3],
    second: [Signed; 3],
    products: [Signed; 3],
}

/// The pairs of axes of the three products.
const AXIS_PAIRS: [(usize, usize); 3] = [(0, 1), (0, 2), (1, 2)];

impl Sums {
    fn add_piece(&mut self, p: &Piece) -> Option<()> {
        let volume_h = p.volume.checked_mul(8)?;
        self.volume = if p.remove {
            self.volume.checked_sub(volume_h)?
        } else {
            self.volume.checked_add(volume_h)?
        };
        let v = U256::from_u128(u128::try_from(volume_h).ok()?);
        let centre = p.centre.map(|c| u128::try_from(c).ok());
        let spread = p.spread.map(|s| u128::try_from(s).ok());
        for (((m1, second), c), s) in self
            .m1
            .iter_mut()
            .zip(self.second.iter_mut())
            .zip(centre.iter())
            .zip(spread.iter())
        {
            let (c, s) = ((*c)?, (*s)?);
            m1.add(p.remove, v.mul_u128(c)?)?;
            let around_origin = 48u128.checked_mul(c.checked_mul(c)?)?.checked_add(s)?;
            second.add(p.remove, v.mul_u128(around_origin)?)?;
        }
        for ((a, b), product) in AXIS_PAIRS.iter().zip(self.products.iter_mut()) {
            let (ca, cb) = (centre[*a]?, centre[*b]?);
            let both = 48u128.checked_mul(ca.checked_mul(cb)?)?;
            product.add(p.remove, v.mul_u128(both)?)?;
        }
        Some(())
    }
}

/// The result of the sums: the centre in nanometres and the moments about the axes through it,
/// 48 times too large and in half nanometres to the fifth power.
struct Raw {
    volume_h: u128,
    centre_nm: [i64; 3],
    diagonal: [U256; 3],
    products: [(bool, U256); 3],
}

fn raw_moments(s: &Sums) -> Option<Raw> {
    let volume_h = u128::try_from(s.volume).ok()?;
    if volume_h == 0 {
        return None;
    }
    let v = U256::from_u128(volume_h);
    let mut m1 = [U256::ZERO; 3];
    let mut centre_nm = [0i64; 3];
    for ((mag, c), sum) in m1.iter_mut().zip(centre_nm.iter_mut()).zip(s.m1.iter()) {
        let (negative, magnitude) = sum.value();
        if negative {
            return None;
        }
        *mag = magnitude;
        // the centre in nanometres: moment / (2 * volume), rounded to a whole nanometre
        let q = magnitude.round_div(volume_h.checked_mul(2)?)?;
        *c = i64::try_from(q.to_u128()?).ok()?;
    }
    // the centre as used for the moments, in half nanometres
    let centre_h = centre_nm.map(|c| 2 * u128::try_from(c).unwrap_or(0));
    let mut diagonal = [U256::ZERO; 3];
    for (((out, second), m), c) in diagonal
        .iter_mut()
        .zip(s.second.iter())
        .zip(m1.iter())
        .zip(centre_h.iter())
    {
        let mut acc = Signed::ZERO;
        acc.merge(second, false)?;
        acc.add(true, m.mul_u128(96u128.checked_mul(*c)?)?)?;
        acc.add(false, v.mul_u128(48u128.checked_mul(c.checked_mul(*c)?)?)?)?;
        let (negative, magnitude) = acc.value();
        if negative {
            return None;
        }
        *out = magnitude;
    }
    let mut products = [(false, U256::ZERO); 3];
    for (i, (a, b)) in AXIS_PAIRS.iter().enumerate() {
        let (a, b) = (*a, *b);
        let mut acc = Signed::ZERO;
        acc.merge(&s.products[i], false)?;
        acc.add(true, m1[b].mul_u128(48u128.checked_mul(centre_h[a])?)?)?;
        acc.add(true, m1[a].mul_u128(48u128.checked_mul(centre_h[b])?)?)?;
        let both = 48u128.checked_mul(centre_h[a].checked_mul(centre_h[b])?)?;
        acc.add(false, v.mul_u128(both)?)?;
        products[i] = acc.value();
    }
    Some(Raw {
        volume_h,
        centre_nm,
        diagonal,
        products,
    })
}

/// A moment in micrograms times square millimetres: the size `mag` of a moment 48 times too large
/// in half nanometres to the fifth power, for a density in kilograms per cubic metre.
fn moment_ug_mm2(mag: &U256, density_kg_m3: u32) -> Option<i128> {
    // 48 for the factor, 32 for the half nanometres, 10^18 for the volume and 10^12 for the
    // square millimetres
    const DENOMINATOR: u128 = 48 * 32 * 1_000_000_000_000_000_000_000_000_000_000;
    let n = mag.mul_u128(u128::from(density_kg_m3))?;
    i128::try_from(n.round_div(DENOMINATOR)?.to_u128()?).ok()
}

/// The moments of inertia of the solid, in micrograms times square millimetres, about the axes
/// through the centre of mass that are parallel to X, Y and Z. They are the components of the
/// inertia tensor: the products of inertia have the sign of the usual tensor (the opposite of the
/// integral of the product of the coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inertia {
    /// About the axis parallel to X.
    pub xx: i128,
    /// About the axis parallel to Y.
    pub yy: i128,
    /// About the axis parallel to Z.
    pub zz: i128,
    /// The product of inertia of X and Y.
    pub xy: i128,
    /// The product of inertia of X and Z.
    pub xz: i128,
    /// The product of inertia of Y and Z.
    pub yz: i128,
}

/// The mass properties of the enclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MassProperties {
    /// The volume of the solid in cubic nanometres.
    pub volume_nm3: i128,
    /// The mass in micrograms.
    pub mass_micrograms: i128,
    /// The centre of mass in nanometres from the corner of the outer box with the smallest X, Y
    /// and Z (the left, front and bottom sides), rounded to a nanometre.
    pub centre: (Length, Length, Length),
    /// The moments of inertia about the axes through that centre.
    pub inertia: Inertia,
    /// True when the figures describe the model as it is; false when something was left out or
    /// approximated (see [`Enclosure::mass_properties`]).
    pub exact: bool,
}

fn box_piece(remove: bool, lo: [i128; 3], size: [i128; 3]) -> Result<Piece, CadError> {
    let volume = size[0]
        .checked_mul(size[1])
        .and_then(|x| x.checked_mul(size[2]))
        .ok_or(CadError::Overflow("volume"))?;
    Ok(Piece {
        remove,
        volume,
        centre: [0, 1, 2].map(|k| 2 * lo[k] + size[k]),
        spread: size.map(|s| 16 * s * s),
    })
}

impl Enclosure {
    /// Where a hole enters the box, in nanometres.
    fn hole_place(&self, hole: &Hole) -> Place {
        let (x, y, z) = self.params().outer();
        let (x, y, z) = (
            i128::from(x.get()),
            i128::from(y.get()),
            i128::from(z.get()),
        );
        let (u, v) = (i128::from(hole.u.get()), i128::from(hole.v.get()));
        let (axis, inward_is_up, face_at, across) = match hole.face {
            Face::Front => (1, true, 0, [(0, u), (2, v)]),
            Face::Back => (1, false, y, [(0, x - u), (2, v)]),
            Face::Left => (0, true, 0, [(1, y - u), (2, v)]),
            Face::Right => (0, false, x, [(1, u), (2, v)]),
            Face::Top => (2, false, z, [(0, u), (1, v)]),
            Face::Bottom => (2, true, 0, [(0, u), (1, y - v)]),
        };
        Place {
            axis,
            inward_is_up,
            face_at,
            across,
        }
    }

    /// A part of a hole: a prism that starts on the face and goes `depth` into the material, with
    /// the given volume and the given size across along `u` and along `v`.
    fn hole_piece(
        place: &Place,
        remove: bool,
        depth: i128,
        volume: i128,
        sizes: (i128, i128),
        round: bool,
    ) -> Piece {
        let low = if place.inward_is_up {
            place.face_at
        } else {
            place.face_at - depth
        };
        let mut centre = [0i128; 3];
        let mut spread = [0i128; 3];
        centre[place.axis] = 2 * low + depth;
        spread[place.axis] = 16 * depth * depth;
        for ((axis, at), size) in place.across.iter().zip([sizes.0, sizes.1]) {
            centre[*axis] = 2 * at;
            // a circle has a variance of a sixteenth of the square of its diameter, a rectangle
            // of a twelfth of the square of its side
            spread[*axis] = if round {
                12 * size * size
            } else {
                16 * size * size
            };
        }
        Piece {
            remove,
            volume,
            centre,
            spread,
        }
    }

    /// The spread (see [`Piece`]) of a slot of the given length and width along its length and
    /// across it. The slot is a rectangle of sides `2a` and `2r` (`2r` the width, `2a` the length
    /// less the width) with a half circle of radius `r` at each end, so about its centre the sum
    /// of `x^2` over the area is `4/3 r a^3 + pi r^4 / 4 + 8/3 a r^3 + pi a^2 r^2` along the
    /// length and `4/3 a r^3 + pi r^4 / 4` across it, and the area is `4 a r + pi r^2`; the
    /// spread is 192 times the quotient. It is worked out in floating point (only sums, products
    /// and one quotient, the same on every machine) and rounded to the unit of the square of a half
    /// nanometre, which is far under what a figure of the moments can show. `None` when the slot is
    /// shorter than it is wide, has no width or the numbers are too large for the sums.
    fn slot_spreads(length: i128, width: i128) -> Option<(i128, i128)> {
        if width <= 0 || length < width || length > 1 << 60 {
            return None;
        }
        let r = width as f64 / 2.0;
        let a = (length - width) as f64 / 2.0;
        let (r2, a2) = (r * r, a * a);
        let area = 4.0 * a * r + std::f64::consts::PI * r2;
        let along = 4.0 / 3.0 * r * a2 * a
            + std::f64::consts::PI * r2 * r2 / 4.0
            + 8.0 / 3.0 * a * r2 * r
            + std::f64::consts::PI * a2 * r2;
        let across = 4.0 / 3.0 * a * r2 * r + std::f64::consts::PI * r2 * r2 / 4.0;
        let (along, across) = (192.0 * along / area, 192.0 * across / area);
        let limit = 1e36;
        if !(along.is_finite() && across.is_finite() && along < limit && across < limit) {
            return None;
        }
        Some((along.round() as i128, across.round() as i128))
    }

    /// A cone cut off that starts on the face of `place` with the diameter `wide` and narrows to
    /// `narrow` after `depth` nanometres into the material, with its own centre and its exact
    /// variances: along the axis the centre lies `depth (w^2 + 2 w n + 3 n^2) / (4 (w^2 + w n +
    /// n^2))` from the wide end, the variance along the axis is `depth^2 (8 (w^2 + 3 w n + 6 n^2)
    /// S - 5 (w^2 + 2 w n + 3 n^2)^2) / (80 S^2)` and the variance across it is `3 (w^4 + w^3 n +
    /// w^2 n^2 + w n^3 + n^4) / (80 S)`, where `S = w^2 + w n + n^2`. Everything is rounded to a
    /// half nanometre or to the unit of the square of it, which is far under what a figure of the
    /// moments can show. `None` when a number does not fit, and then the caller falls back to a
    /// cylinder of the mean diameter and says the figure is not exact.
    fn frustum_piece(
        place: &Place,
        remove: bool,
        volume: i128,
        wide: i128,
        narrow: i128,
        depth: i128,
    ) -> Option<Piece> {
        if wide < 0 || narrow < 0 || depth <= 0 {
            return None;
        }
        let (w, n) = (wide, narrow);
        let (w2, n2, wn) = (w.checked_mul(w)?, n.checked_mul(n)?, w.checked_mul(n)?);
        let s = w2.checked_add(wn)?.checked_add(n2)?;
        if s == 0 {
            return None;
        }
        let fourth = w2
            .checked_mul(w2)?
            .checked_add(w2.checked_mul(wn)?)?
            .checked_add(w2.checked_mul(n2)?)?
            .checked_add(wn.checked_mul(n2)?)?
            .checked_add(n2.checked_mul(n2)?)?;
        // w^2 + 2 w n + 3 n^2
        let p = w2
            .checked_add(wn.checked_mul(2)?)?
            .checked_add(n2.checked_mul(3)?)?;
        // 8 (w^2 + 3 w n + 6 n^2) S - 5 p^2
        let q = w2
            .checked_add(wn.checked_mul(3)?)?
            .checked_add(n2.checked_mul(6)?)?
            .checked_mul(s)?
            .checked_mul(8)?
            .checked_sub(p.checked_mul(p)?.checked_mul(5)?)?;
        let s_u = u128::try_from(s).ok()?;
        let across = U256::from_u128(u128::try_from(fourth).ok()?)
            .mul_u128(36)?
            .round_div(s_u.checked_mul(5)?)?
            .to_u128()?;
        let along = U256::from_u128(u128::try_from(q).ok()?)
            .mul_u128(12u128.checked_mul(u128::try_from(depth.checked_mul(depth)?).ok()?)?)?
            .round_div(s_u.checked_mul(s_u)?.checked_mul(5)?)?
            .to_u128()?;
        let shift = U256::from_u128(u128::try_from(p).ok()?)
            .mul_u128(u128::try_from(depth).ok()?)?
            .round_div(s_u.checked_mul(2)?)?
            .to_u128()?;
        let (across, along, shift) = (
            i128::try_from(across).ok()?,
            i128::try_from(along).ok()?,
            i128::try_from(shift).ok()?,
        );
        let mut centre = [0i128; 3];
        let mut spread = [0i128; 3];
        centre[place.axis] = if place.inward_is_up {
            place.face_at.checked_mul(2)?.checked_add(shift)?
        } else {
            place.face_at.checked_mul(2)?.checked_sub(shift)?
        };
        spread[place.axis] = along;
        for (axis, at) in &place.across {
            centre[*axis] = at.checked_mul(2)?;
            spread[*axis] = across;
        }
        Some(Piece {
            remove,
            volume,
            centre,
            spread,
        })
    }

    /// The parts that make the solid, and whether the figures describe it exactly.
    fn mass_pieces(&self) -> Result<(Vec<Piece>, bool), CadError> {
        let p = self.params();
        let (x, y, z) = p.outer();
        let n = |l: Length| i128::from(l.get());
        let mut exact = self.edging().is_sharp();
        let mut pieces = vec![
            box_piece(false, [0, 0, 0], [n(x), n(y), n(z)])?,
            box_piece(
                true,
                [n(p.wall), n(p.wall), n(p.floor)],
                [n(p.inner_length), n(p.inner_width), n(p.inner_height)],
            )?,
        ];
        let lid_holes = self.derived_lid_holes()?;
        for hole in self.holes().values().chain(lid_holes.iter()) {
            let place = self.hole_place(hole);
            let t = self.thin_depth(hole.face);
            let d = n(hole.diameter);
            let straight = cylinder_volume_nm3(hole.diameter, t)?;
            let whole = hole_volume_nm3(hole.diameter, hole.style, t)?;
            exact &= self.hole_in_thin_part(hole);
            match hole.style {
                HoleStyle::Plain => {
                    pieces.push(Self::hole_piece(&place, true, n(t), straight, (d, d), true));
                }
                HoleStyle::Counterbored {
                    head_diameter,
                    depth,
                } => {
                    let (head, k) = (n(head_diameter), n(depth));
                    pieces.push(Self::hole_piece(&place, true, n(t), straight, (d, d), true));
                    // the recess is wider than the hole: take away the wide cylinder and put back
                    // the part of it that the hole had already taken away
                    let wide = cylinder_volume_nm3(head_diameter, depth)?;
                    let narrow = cylinder_volume_nm3(hole.diameter, depth)?;
                    pieces.push(Self::hole_piece(&place, true, k, wide, (head, head), true));
                    pieces.push(Self::hole_piece(&place, false, k, narrow, (d, d), true));
                }
                HoleStyle::Countersunk { head_diameter } => {
                    let head = n(head_diameter);
                    pieces.push(Self::hole_piece(&place, true, n(t), straight, (d, d), true));
                    let depth = (head - d + 1) / 2;
                    let cone = whole - straight;
                    // the cone cut off with its own moments; if a number does not fit it is taken
                    // as a cylinder of the mean diameter and the figure says it is not exact
                    if let Some(piece) = Self::frustum_piece(&place, true, cone, head, d, depth) {
                        pieces.push(piece);
                    } else {
                        let mean = (head + d) / 2;
                        pieces.push(Self::hole_piece(
                            &place,
                            true,
                            depth,
                            cone,
                            (mean, mean),
                            true,
                        ));
                        exact = false;
                    }
                }
                HoleStyle::Rectangular { .. } => {
                    let (su, sv) = hole.style.footprint(hole.diameter);
                    pieces.push(Self::hole_piece(&place, true, n(t), whole, (su, sv), false));
                }
                HoleStyle::Oval { length, vertical } => {
                    // a slot is a rectangle between two half circles: its own variances along and
                    // across it; if they cannot be worked out it is taken as the rectangle that
                    // holds it and the figure says it is not exact
                    let (su, sv) = hole.style.footprint(hole.diameter);
                    let mut piece = Self::hole_piece(&place, true, n(t), whole, (su, sv), false);
                    if let Some((along, across)) = Self::slot_spreads(n(length), d) {
                        let (spread_u, spread_v) = if vertical {
                            (across, along)
                        } else {
                            (along, across)
                        };
                        piece.spread[place.across[0].0] = spread_u;
                        piece.spread[place.across[1].0] = spread_v;
                    } else {
                        exact = false;
                    }
                    pieces.push(piece);
                }
            }
        }
        exact &= self.post_pieces(&mut pieces)?;
        self.lip_pieces(&mut pieces)?;
        Ok((pieces, exact))
    }

    /// The posts: a cylinder each with its bore taken out and, when there is a foot, a cone cut
    /// off under it with its own moments. Returns whether every post is exact.
    fn post_pieces(&self, pieces: &mut Vec<Piece>) -> Result<bool, CadError> {
        let n = |l: Length| i128::from(l.get());
        let mut exact = true;
        let wall = n(self.params().wall);
        let floor = n(self.params().floor);
        for post in self.posts().values() {
            let at = |z: i128| Place {
                axis: 2,
                inward_is_up: true,
                face_at: z,
                across: [(0, wall + n(post.x)), (1, wall + n(post.y))],
            };
            let (d, h) = (n(post.outer_diameter), n(post.height));
            match post.base {
                Some(base) => {
                    let (bd, bh) = (n(base.diameter), n(base.height));
                    let foot = frustum_volume_nm3(base.diameter, post.outer_diameter, base.height)?;
                    if let Some(piece) = Self::frustum_piece(&at(floor), false, foot, bd, d, bh) {
                        pieces.push(piece);
                    } else {
                        let mean = (bd + d) / 2;
                        pieces.push(Self::hole_piece(
                            &at(floor),
                            false,
                            bh,
                            foot,
                            (mean, mean),
                            true,
                        ));
                        exact = false;
                    }
                    let rest = Length::new(post.height.get() - base.height.get())?;
                    let volume = cylinder_volume_nm3(post.outer_diameter, rest)?;
                    pieces.push(Self::hole_piece(
                        &at(floor + bh),
                        false,
                        h - bh,
                        volume,
                        (d, d),
                        true,
                    ));
                }
                None => {
                    let volume = cylinder_volume_nm3(post.outer_diameter, post.height)?;
                    pieces.push(Self::hole_piece(&at(floor), false, h, volume, (d, d), true));
                }
            }
            let (b, depth) = (n(post.bore_diameter), n(post.bore_depth));
            let volume = cylinder_volume_nm3(post.bore_diameter, post.bore_depth)?;
            pieces.push(Self::hole_piece(
                &at(floor + h - depth),
                true,
                depth,
                volume,
                (b, b),
                true,
            ));
        }
        Ok(exact)
    }

    /// The centring lip under the lid: the ring is a box less the box inside it, both exact.
    fn lip_pieces(&self, pieces: &mut Vec<Piece>) -> Result<(), CadError> {
        let Some(rings) = self.lip_rings() else {
            return Ok(());
        };
        let (outer, inner, depth) = rings?;
        let p = self.params();
        let n = |l: Length| i128::from(l.get());
        let c = n(self.lid().map_or(Length::ZERO, |l| l.clearance));
        let thickness = n(self
            .lid()
            .and_then(|l| l.lip)
            .map_or(Length::ZERO, |l| l.thickness));
        let (_, _, z) = p.outer();
        let low = n(z) - n(p.lid) - depth;
        let start = n(p.wall) + c;
        pieces.push(box_piece(
            false,
            [start, start, low],
            [outer.0, outer.1, depth],
        )?);
        pieces.push(box_piece(
            true,
            [start + thickness, start + thickness, low],
            [inner.0, inner.1, depth],
        )?);
        Ok(())
    }

    /// The volume, the mass, the centre of mass and the moments of inertia of the enclosure for a
    /// material of the given density (kilograms per cubic metre), in integers.
    ///
    /// The solid is the outer box, minus the inner space, minus each hole (a cylinder or a box,
    /// with the recess of a counterbore), so that every part is a box, a cylinder or a cone cut
    /// off whose moments are exact. Some things are left out or approximated, and then `exact` is
    /// false: the treatment of the edges is not taken from the solid (the volume is the one
    /// without it), and a hole that is not wholly in the thin part of its face is as long as that
    /// part. The countersinks (a cone cut off), the slots (a rectangle between two half
    /// circles, with the variances worked out for the whole shape), the posts (a cylinder with its
    /// bore and a foot that is a cone cut off), the centring lip (a box less a box) and the holes
    /// of the lid fixing are part of the solid and exact. The
    /// extrusions and pockets of the sketches and the cooling fins are not part of the solid, so a
    /// model that has any of them is never exact.
    pub fn mass_properties(&self, density_kg_m3: u32) -> Result<MassProperties, CadError> {
        let fail = || CadError::Overflow("mass properties");
        let (pieces, exact) = self.mass_pieces()?;
        let mut sums = Sums {
            volume: 0,
            m1: [Signed::ZERO; 3],
            second: [Signed::ZERO; 3],
            products: [Signed::ZERO; 3],
        };
        for piece in &pieces {
            sums.add_piece(piece).ok_or_else(fail)?;
        }
        let raw = raw_moments(&sums).ok_or_else(fail)?;
        let scale = |mag: &U256| moment_ug_mm2(mag, density_kg_m3).ok_or_else(fail);
        let signed = |(negative, mag): &(bool, U256)| -> Result<i128, CadError> {
            // the product of inertia is the opposite of the integral of the product
            let v = scale(mag)?;
            Ok(if *negative { v } else { -v })
        };
        let [dx, dy, dz] = raw.diagonal;
        let sum = |a: &U256, b: &U256| a.add(b).ok_or_else(fail);
        let volume_nm3 = i128::try_from(raw.volume_h / 8).map_err(|_| fail())?;
        let [cx, cy, cz] = raw.centre_nm;
        Ok(MassProperties {
            volume_nm3,
            mass_micrograms: mass_micrograms(volume_nm3, density_kg_m3)?,
            centre: (Length::new(cx)?, Length::new(cy)?, Length::new(cz)?),
            inertia: Inertia {
                xx: scale(&sum(&dy, &dz)?)?,
                yy: scale(&sum(&dx, &dz)?)?,
                zz: scale(&sum(&dx, &dy)?)?,
                xy: signed(&raw.products[0])?,
                xz: signed(&raw.products[1])?,
                yz: signed(&raw.products[2])?,
            },
            exact: exact && self.features().is_empty() && self.fins().is_empty(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enclosure::{Edging, EnclosureParams, Operation, Treatment};
    use eh3d_container::ObjectId;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn params(margin: i64) -> EnclosureParams {
        EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(margin),
            min_web: mm(2),
        }
    }

    fn with_hole(margin: i64, face: Face, u: i64, v: i64, d: i64) -> Enclosure {
        let mut e = Enclosure::new(params(margin)).unwrap();
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole: Hole {
                name: "h".into(),
                face,
                u: mm(u),
                v: mm(v),
                diameter: mm(d),
                style: crate::enclosure::HoleStyle::Plain,
            },
        })
        .unwrap();
        e
    }

    #[test]
    fn a_cylinder_has_the_volume_of_pi_r_squared_h() {
        // pi * 5^2 * 2 = 157.0796... cubic millimetres
        assert_eq!(
            cylinder_volume_nm3(mm(10), mm(2)).unwrap(),
            157_079_632_679_500_000_000
        );
        assert_eq!(cylinder_volume_nm3(mm(10), Length::ZERO).unwrap(), 0);
    }

    #[test]
    fn a_cylinder_too_large_for_the_integers_is_refused() {
        let big = Length::new((1 << 40) - 1).unwrap();
        assert_eq!(
            cylinder_volume_nm3(big, big).unwrap_err(),
            CadError::Overflow("volume")
        );
    }

    #[test]
    fn mass_follows_from_the_volume_and_the_density() {
        // 1 cubic millimetre of water is 1 mg = 1000 micrograms
        assert_eq!(
            mass_micrograms(1_000_000_000_000_000_000, 1000).unwrap(),
            1000
        );
        // 1 cubic centimetre of a plastic of 1240 kg/m3 is 1.24 g
        assert_eq!(
            mass_micrograms(1_000_000_000_000_000_000_000, 1240).unwrap(),
            1_240_000
        );
        assert_eq!(mass_micrograms(0, 1240).unwrap(), 0);
        assert_eq!(
            mass_micrograms(i128::MAX, 2).unwrap_err(),
            CadError::Overflow("mass")
        );
    }

    #[test]
    fn the_empty_box_has_the_outer_volume_minus_the_inner_space() {
        let e = Enclosure::new(params(3)).unwrap();
        let outer = 104i128 * 64 * 35;
        assert_eq!(e.outer_volume_nm3(), outer * 1_000_000_000_000_000_000);
        let v = e.material_volume_with_holes().unwrap();
        assert_eq!(v.nm3, e.material_volume_nm3());
        assert!(v.exact);
    }

    #[test]
    fn a_hole_in_a_side_removes_a_cylinder_as_long_as_the_wall_is_thick() {
        let e = with_hole(3, Face::Front, 50, 17, 10);
        let holes = e.holes_volume().unwrap();
        assert_eq!(holes.nm3, cylinder_volume_nm3(mm(10), mm(2)).unwrap());
        assert!(holes.exact);
        let material = e.material_volume_with_holes().unwrap();
        assert_eq!(material.nm3, e.material_volume_nm3() - holes.nm3);
    }

    #[test]
    fn holes_of_the_lid_and_the_floor_use_their_own_thickness() {
        let top = with_hole(3, Face::Top, 52, 32, 10);
        assert_eq!(
            top.holes_volume().unwrap().nm3,
            cylinder_volume_nm3(mm(10), mm(3)).unwrap()
        );
        let bottom = with_hole(3, Face::Bottom, 52, 32, 10);
        assert_eq!(
            bottom.holes_volume().unwrap().nm3,
            cylinder_volume_nm3(mm(10), mm(2)).unwrap()
        );
        assert!(top.holes_volume().unwrap().exact);
    }

    fn edged(edging: Edging) -> Enclosure {
        let mut e = Enclosure::new(params(3)).unwrap();
        e.apply(Operation::SetEdging(edging)).unwrap();
        e
    }

    const MM3: i128 = 1_000_000_000_000_000_000;

    #[test]
    fn chamfered_and_rounded_vertical_edges_take_the_volume_of_their_corners() {
        let chamfer = edged(Edging {
            vertical: Treatment::Chamfer(mm(3)),
            ..Edging::default()
        });
        // four triangles of 4.5 square millimetres along 35 millimetres
        let v = chamfer.edging_volume().unwrap();
        assert_eq!((v.nm3, v.exact), (630 * MM3, true));
        let round = edged(Edging {
            vertical: Treatment::Round(mm(5)),
            ..Edging::default()
        });
        // four times 25 (1 - pi / 4) square millimetres along 35 millimetres
        assert_eq!(
            round.edging_volume().unwrap().nm3,
            751_106_428_108_750_000_000
        );
        let plain = Enclosure::new(params(3)).unwrap();
        assert_eq!(plain.edging_volume().unwrap().nm3, 0);
        assert_eq!(
            round.material_volume_with_holes().unwrap().nm3,
            round.material_volume_nm3() - 751_106_428_108_750_000_000
        );
    }

    #[test]
    fn the_edges_of_the_lid_are_mitred_at_the_corners() {
        let chamfer = edged(Edging {
            top: Treatment::Chamfer(mm(2)),
            ..Edging::default()
        });
        assert_eq!(
            chamfer.edging_volume().unwrap().nm3,
            661_333_333_333_333_333_333
        );
        let round = edged(Edging {
            top: Treatment::Round(mm(2)),
            bottom: Treatment::Sharp,
            ..Edging::default()
        });
        assert_eq!(
            round.edging_volume().unwrap().nm3,
            285_357_017_517_866_666_667
        );
        // the floor has the same rim, so treating both takes twice as much
        let both = edged(Edging {
            top: Treatment::Round(mm(2)),
            bottom: Treatment::Round(mm(2)),
            ..Edging::default()
        });
        assert_eq!(
            both.edging_volume().unwrap().nm3,
            2 * 285_357_017_517_866_666_667
        );
    }

    #[test]
    fn treating_vertical_edges_and_the_rim_together_is_marked_as_not_exact() {
        let both = edged(Edging {
            vertical: Treatment::Round(mm(5)),
            top: Treatment::Chamfer(mm(2)),
            bottom: Treatment::Sharp,
        });
        let v = both.edging_volume().unwrap();
        assert!(!v.exact);
        assert_eq!(
            v.nm3,
            751_106_428_108_750_000_000 + 661_333_333_333_333_333_333
        );
        assert!(!both.material_volume_with_holes().unwrap().exact);
    }

    fn styled(style: HoleStyle, diameter: i64, face: Face) -> Enclosure {
        let mut e = Enclosure::new(params(3)).unwrap();
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole: Hole {
                name: "s".into(),
                face,
                u: mm(50),
                v: mm(17),
                diameter: Length::new(diameter).unwrap(),
                style,
            },
        })
        .unwrap();
        e
    }

    #[test]
    fn a_countersink_adds_its_cone_to_the_cylinder() {
        let e = styled(
            HoleStyle::Countersunk {
                head_diameter: Length::new(6_300_000).unwrap(),
            },
            3_400_000,
            Face::Front,
        );
        let v = e.holes_volume().unwrap();
        assert_eq!(v.nm3, 32_579_755_714_361_195_417);
        assert!(v.exact);
    }

    #[test]
    fn a_counterbore_adds_its_ring_to_the_cylinder() {
        let e = styled(
            HoleStyle::Counterbored {
                head_diameter: mm(6),
                depth: mm(1),
            },
            3_400_000,
            Face::Front,
        );
        assert_eq!(e.holes_volume().unwrap().nm3, 37_353_536_651_185_100_000);
    }

    #[test]
    fn a_rectangular_hole_and_a_slot_have_their_own_volume() {
        let rect = styled(
            HoleStyle::Rectangular { height: mm(4) },
            10_000_000,
            Face::Front,
        );
        assert_eq!(rect.holes_volume().unwrap().nm3, 80 * MM3);
        let slot = styled(
            HoleStyle::Oval {
                length: mm(10),
                vertical: false,
            },
            4_000_000,
            Face::Front,
        );
        assert_eq!(slot.holes_volume().unwrap().nm3, 73_132_741_228_720_000_000);
        // the slot may run along v as well, with the same volume
        let upright = styled(
            HoleStyle::Oval {
                length: mm(10),
                vertical: true,
            },
            4_000_000,
            Face::Front,
        );
        assert_eq!(
            upright.holes_volume().unwrap(),
            slot.holes_volume().unwrap()
        );
    }

    #[test]
    fn a_wide_head_that_reaches_the_floor_is_marked_as_not_exact() {
        // the countersink is 6.5 mm wide and 4 mm above the bottom, so the opening reaches the floor
        let mut e = Enclosure::new(params(0)).unwrap();
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole: Hole {
                name: "s".into(),
                face: Face::Front,
                u: mm(50),
                v: mm(4),
                diameter: mm(3),
                style: HoleStyle::Countersunk {
                    head_diameter: Length::new(6_500_000).unwrap(),
                },
            },
        })
        .unwrap();
        assert!(!e.holes_volume().unwrap().exact);
    }

    #[test]
    fn a_hole_that_reaches_the_floor_or_a_corner_is_marked_as_not_exact() {
        // no margin: a 6 mm hole centred 3 mm above the bottom reaches the floor
        let low = with_hole(0, Face::Front, 50, 3, 6);
        assert!(!low.holes_volume().unwrap().exact);
        // a hole of the front face that reaches the corner where the left wall is
        let corner = with_hole(0, Face::Front, 4, 17, 6);
        assert!(!corner.holes_volume().unwrap().exact);
        // a hole of the top that reaches the wall column
        let edge = with_hole(0, Face::Top, 4, 32, 6);
        assert!(!edge.holes_volume().unwrap().exact);
    }

    #[test]
    fn wide_integers_multiply_divide_and_refuse_to_overflow() {
        let x = U256::from_u128((1 << 100) + 12_345);
        let y: u128 = (1 << 120) + 999;
        let p = x.mul_u128(y).unwrap();
        assert_eq!(p.div_rem_u128(y).unwrap(), (x, 0));
        let more = p.add(&U256::from_u128(5)).unwrap();
        assert_eq!(more.div_rem_u128(y).unwrap(), (x, 5));
        assert_eq!(more.sub(&p).unwrap().to_u128(), Some(5));
        assert!(U256([u64::MAX; 4]).mul_u128(2).is_none());
        assert!(U256([u64::MAX; 4]).add(&U256::from_u128(1)).is_none());
        assert!(U256::from_u128(3).sub(&U256::from_u128(4)).is_none());
        assert!(U256::from_u128(3).div_rem_u128(0).is_none());
        // rounded half up
        assert_eq!(U256::from_u128(7).round_div(2).unwrap().to_u128(), Some(4));
        assert_eq!(U256::from_u128(5).round_div(2).unwrap().to_u128(), Some(3));
        assert_eq!(U256::from_u128(4).round_div(3).unwrap().to_u128(), Some(1));
        let mut s = Signed::ZERO;
        s.add(false, U256::from_u128(3)).unwrap();
        s.add(true, U256::from_u128(5)).unwrap();
        assert_eq!(s.value(), (true, U256::from_u128(2)));
    }

    fn props(e: &Enclosure) -> MassProperties {
        e.mass_properties(1240).unwrap()
    }

    fn tensor(m: &MassProperties) -> [i128; 6] {
        let i = m.inertia;
        [i.xx, i.yy, i.zz, i.xy, i.xz, i.yz]
    }

    fn nm(c: (Length, Length, Length)) -> [i64; 3] {
        [c.0.get(), c.1.get(), c.2.get()]
    }

    #[test]
    fn the_empty_box_has_its_centre_and_its_moments_of_inertia() {
        let m = props(&Enclosure::new(params(3)).unwrap());
        // 52960 cubic millimetres of a material of 1240 kg/m3
        assert_eq!(m.volume_nm3, 52_960 * MM3);
        assert_eq!(m.mass_micrograms, 65_670_400);
        // the box is symmetric in X and Y; the floor and the lid are not alike in Z
        assert_eq!(nm(m.centre), [52_000_000, 32_000_000, 19_199_396]);
        assert_eq!(
            tensor(&m),
            [44_144_497_299, 86_871_921_299, 106_009_617_067, 0, 0, 0]
        );
        assert!(m.exact);
    }

    #[test]
    fn a_hole_moves_the_centre_and_gives_products_of_inertia() {
        let m = props(&with_hole(3, Face::Front, 50, 17, 10));
        assert_eq!(m.volume_nm3, 52_802_920_367_320_500_000_000);
        assert_eq!(nm(m.centre), [52_005_950, 32_092_220, 19_205_939]);
        assert_eq!(
            tensor(&m),
            [
                43_954_530_782,
                86_867_760_117,
                105_819_814_132,
                12_112_207,
                859_340,
                13_319_768
            ]
        );
        assert!(m.exact);
        // the volume is the one of the holes of the other figures, to the nanometre
        let by_holes = props(&with_hole(3, Face::Front, 50, 17, 10))
            .volume_nm3
            .abs_diff(
                with_hole(3, Face::Front, 50, 17, 10)
                    .material_volume_with_holes()
                    .unwrap()
                    .nm3,
            );
        assert!(by_holes <= 1, "{by_holes}");
    }

    #[test]
    fn holes_on_other_faces_are_placed_where_the_script_places_them() {
        let mut e = with_hole(3, Face::Front, 50, 17, 10);
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 2, 2).unwrap(),
            hole: Hole {
                name: "back".into(),
                face: Face::Back,
                u: mm(30),
                v: mm(20),
                diameter: mm(8),
                style: HoleStyle::Plain,
            },
        })
        .unwrap();
        let m = props(&e);
        assert_eq!(m.volume_nm3, 52_702_389_402_405_620_000_000);
        assert_eq!(nm(m.centre), [51_963_996, 32_033_262, 19_204_424]);
        assert_eq!(
            tensor(&m),
            [
                43_834_599_657,
                86_806_267_037,
                105_639_544_696,
                97_015_045,
                3_040_605,
                16_385_055
            ]
        );
    }

    #[test]
    fn a_rectangular_hole_and_a_counterbore_are_boxes_and_cylinders_too() {
        let rect = styled(
            HoleStyle::Rectangular { height: mm(4) },
            10_000_000,
            Face::Left,
        );
        // the helper puts the centre at (50, 17), but the left face is 64 mm wide: use u = 20
        let mut e = Enclosure::new(params(3)).unwrap();
        let mut hole = rect.holes().values().next().unwrap().clone();
        hole.u = mm(20);
        e.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole,
        })
        .unwrap();
        let m = props(&e);
        assert_eq!(m.volume_nm3, 52_880 * MM3);
        assert_eq!(nm(m.centre), [52_077_156, 31_981_846, 19_202_723]);
        assert_eq!(
            tensor(&m),
            [
                44_128_751_364,
                86_612_865_828,
                105_736_041_376,
                -60_802_246,
                11_144_017,
                -2_622_122
            ]
        );
        assert!(m.exact);
        let mut top = Enclosure::new(params(3)).unwrap();
        top.apply(Operation::AddHole {
            id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
            hole: Hole {
                name: "bore".into(),
                face: Face::Top,
                u: mm(52),
                v: mm(32),
                diameter: Length::new(3_400_000).unwrap(),
                style: HoleStyle::Counterbored {
                    head_diameter: mm(6),
                    depth: mm(1),
                },
            },
        })
        .unwrap();
        let m = props(&top);
        assert_eq!(m.volume_nm3, 52_913_567_260_579_939_800_000);
        assert_eq!(nm(m.centre), [52_000_000, 32_000_000, 19_186_484]);
        assert_eq!(
            tensor(&m),
            [44_131_884_492, 86_859_308_492, 106_009_426_760, 0, 0, 0]
        );
        assert!(m.exact);
    }

    #[test]
    fn what_is_left_out_or_approximated_is_said_by_the_exact_flag() {
        let rounded = edged(Edging {
            vertical: Treatment::Round(mm(5)),
            ..Edging::default()
        });
        assert!(!props(&rounded).exact);
        let sunk = styled(
            HoleStyle::Countersunk {
                head_diameter: Length::new(6_300_000).unwrap(),
            },
            3_400_000,
            Face::Front,
        );
        // a countersink is a cone cut off with exact moments
        assert!(props(&sunk).exact);
        let slot = styled(
            HoleStyle::Oval {
                length: mm(10),
                vertical: false,
            },
            4_000_000,
            Face::Front,
        );
        // a slot is a rectangle between two half circles with its own moments
        let m = props(&slot);
        assert!(m.exact);
        // the volume is still the one of the slot
        assert_eq!(m.volume_nm3, slot.material_volume_with_holes().unwrap().nm3);
        // a hole that reaches the floor is as long as the thin part, and the figure says so
        assert!(!props(&with_hole(0, Face::Front, 50, 3, 6)).exact);
    }

    /// The spread of a slot by summing small squares: `(along, across)`, 192 times the variance.
    fn slot_by_squares(length: f64, width: f64) -> (f64, f64) {
        let (r, a) = (width / 2.0, (length - width) / 2.0);
        let (nx, ny) = (2000, 800);
        let (mut area, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for i in 0..nx {
            let x = (f64::from(i) + 0.5) / f64::from(nx) * length - length / 2.0;
            for j in 0..ny {
                let y = (f64::from(j) + 0.5) / f64::from(ny) * width - width / 2.0;
                let beyond = (x.abs() - a).max(0.0);
                if beyond * beyond + y * y <= r * r {
                    area += 1.0;
                    sx += x * x;
                    sy += y * y;
                }
            }
        }
        (192.0 * sx / area, 192.0 * sy / area)
    }

    #[test]
    fn the_spread_of_a_slot_is_the_one_of_its_shape() {
        for (length, width) in [
            (10_000_000i64, 4_000_000i64),
            (4_000_000, 4_000_000),
            (25_000_000, 3_000_000),
            (6_000_000, 5_000_000),
        ] {
            let (along, across) =
                Enclosure::slot_spreads(i128::from(length), i128::from(width)).unwrap();
            let (want_along, want_across) = slot_by_squares(length as f64, width as f64);
            for (got, want) in [(along, want_along), (across, want_across)] {
                let got = got as f64;
                assert!(
                    (got - want).abs() / want < 0.01,
                    "{length} x {width}: {got} against {want}"
                );
            }
            // the slot is longer than it is wide, so it spreads more along its length
            assert!(along >= across);
        }
        // as long as it is wide it is a circle, whose spread is 12 times the square of its
        // diameter in both directions
        let (along, across) = Enclosure::slot_spreads(4_000_000, 4_000_000).unwrap();
        assert_eq!((along, across), (192_000_000_000_000, 192_000_000_000_000));
        // no width, shorter than wide, or numbers too large to sum
        for (length, width) in [(5i128, 0i128), (3, 4), (-1, -2), (i128::MAX, 4)] {
            assert_eq!(Enclosure::slot_spreads(length, width), None);
        }
    }

    #[test]
    fn a_slot_as_long_as_it_is_wide_has_the_moments_of_a_round_hole_and_a_long_one_does_not() {
        let round = props(&styled(HoleStyle::Plain, 4_000_000, Face::Front));
        for vertical in [false, true] {
            let short = props(&styled(
                HoleStyle::Oval {
                    length: Length::new(4_000_000).unwrap(),
                    vertical,
                },
                4_000_000,
                Face::Front,
            ));
            assert!(short.exact);
            assert_eq!(short.volume_nm3, round.volume_nm3);
            assert_eq!(short.centre, round.centre);
            assert_eq!(tensor(&short), tensor(&round));
        }
        // a long slot is exact too, and the box is lighter by the slot, so it is not the same
        // figure as the box with the round hole; along u (X on the front face) and along v (Z)
        // it is the same slot turned, so the moments swap between the axes
        let along_u = props(&styled(
            HoleStyle::Oval {
                length: mm(10),
                vertical: false,
            },
            4_000_000,
            Face::Front,
        ));
        let along_v = props(&styled(
            HoleStyle::Oval {
                length: mm(10),
                vertical: true,
            },
            4_000_000,
            Face::Front,
        ));
        assert!(along_u.exact);
        assert_eq!(along_u.volume_nm3, along_v.volume_nm3);
        assert_ne!(tensor(&along_u), tensor(&along_v));
        assert!(along_u.volume_nm3 < round.volume_nm3);
    }

    #[test]
    fn the_volume_of_the_mass_is_the_volume_of_the_solid_of_triangles_with_everything_on_it() {
        use crate::mount::{Base, BoreKind, Lid, LidFixing, Lip, Post};
        let um = |v: i64| Length::new(v * 1000).unwrap();
        let post = |name: &str, x: i64, y: i64, base: Option<Base>| Post {
            name: name.into(),
            board_hole: None,
            x: mm(x),
            y: mm(y),
            outer_diameter: mm(8),
            height: mm(6),
            kind: BoreKind::Insert,
            bore_diameter: um(4_200),
            bore_depth: mm(5),
            base,
        };
        let foot = Some(Base {
            diameter: mm(12),
            height: mm(2),
        });
        let lid = |fixing: LidFixing, style: HoleStyle, lip: Option<Lip>| Lid {
            fixing,
            screw: "M3".into(),
            hole_diameter: um(3_400),
            style,
            clearance: um(200),
            lip,
        };
        let ring = Some(Lip {
            thickness: um(1_200),
            depth: mm(4),
        });
        let sunk = HoleStyle::Countersunk {
            head_diameter: um(6_300),
        };
        let cases: [(Vec<Post>, Option<Lid>); 5] = [
            (vec![post("a", 12, 12, None)], None),
            (vec![post("a", 12, 12, foot), post("b", 80, 40, None)], None),
            (
                vec![post("a", 12, 12, None), post("b", 80, 40, foot)],
                Some(lid(LidFixing::Posts, HoleStyle::Plain, None)),
            ),
            (
                Vec::new(),
                Some(lid(LidFixing::Corners { inset: mm(7) }, sunk, ring)),
            ),
            (
                vec![post("a", 20, 20, None)],
                Some(lid(LidFixing::Auto { inset: mm(6) }, sunk, ring)),
            ),
        ];
        for (n, (posts, fixing)) in cases.into_iter().enumerate() {
            let mut e = Enclosure::new(params(3)).unwrap();
            for (k, p) in posts.into_iter().enumerate() {
                e.apply(Operation::AddPost {
                    id: ObjectId::from_parts(1_700_000_000_000, 1 + k as u16, 1 + k as u64)
                        .unwrap(),
                    post: p,
                })
                .unwrap();
            }
            if let Some(l) = fixing {
                e.apply(Operation::SetLid(Some(l))).unwrap();
            }
            let by_mass = e.mass_properties(1240).unwrap().volume_nm3 as f64;
            let by_solid = crate::solid::enclosure_volume_nm3(&e).unwrap();
            let relative = (by_mass - by_solid).abs() / by_solid;
            assert!(relative < 1.0e-9, "case {n}: {by_mass} against {by_solid}");
            // the volume of material is the same figure
            let by_volume = e.material_volume_with_holes().unwrap().nm3 as f64;
            assert!((by_volume - by_mass).abs() <= 1.0, "case {n}");
        }
    }

    #[test]
    fn a_cone_cut_off_with_equal_ends_is_a_cylinder_and_a_wider_foot_holds_more() {
        for (d, h) in [(8, 6), (3, 1), (25, 40)] {
            assert_eq!(
                frustum_volume_nm3(mm(d), mm(d), mm(h)).unwrap(),
                cylinder_volume_nm3(mm(d), mm(h)).unwrap()
            );
        }
        let narrow = frustum_volume_nm3(mm(9), mm(8), mm(2)).unwrap();
        let wide = frustum_volume_nm3(mm(12), mm(8), mm(2)).unwrap();
        assert!(narrow > cylinder_volume_nm3(mm(8), mm(2)).unwrap());
        assert!(wide > narrow);
        // pi * 2 * (144 + 96 + 64) / 12 = 159.17 cubic millimetres
        assert_eq!(wide / (MM3 / 100), 15_917);
    }

    fn upward(face_at: i128, inward_is_up: bool) -> Place {
        Place {
            axis: 2,
            inward_is_up,
            face_at,
            across: [(0, 0), (1, 0)],
        }
    }

    #[test]
    fn a_cone_cut_off_with_equal_ends_has_the_moments_of_a_cylinder() {
        for (d, h) in [(8_000_000i128, 6_000_000i128), (3_000_000, 1_000_000)] {
            let place = upward(1_000_000, true);
            let volume = cylinder_volume_nm3(
                Length::new(d as i64).unwrap(),
                Length::new(h as i64).unwrap(),
            )
            .unwrap();
            let cone = Enclosure::frustum_piece(&place, false, volume, d, d, h).unwrap();
            let cylinder = Enclosure::hole_piece(&place, false, h, volume, (d, d), true);
            assert_eq!(cone.centre, cylinder.centre);
            assert_eq!(cone.spread, cylinder.spread);
            assert_eq!(cone.volume, cylinder.volume);
        }
    }

    #[test]
    fn a_cone_has_the_centre_and_the_variances_of_a_cone() {
        // a cone 10 mm wide at the base and 5 mm high: the centre is a quarter of the height from
        // the base, and the variances are 3 h^2 / 80 along the axis and 3 r^2 / 20 across it,
        // 192 times as large in square half nanometres
        let (a, h) = (10_000_000i128, 5_000_000i128);
        let up = Enclosure::frustum_piece(&upward(0, true), false, 1, a, 0, h).unwrap();
        assert_eq!(up.centre, [0, 0, 2_500_000]);
        assert_eq!(
            up.spread,
            [
                720_000_000_000_000,
                720_000_000_000_000,
                180_000_000_000_000
            ]
        );
        // the same cone hanging from a face at 100 mm, wide end up there: the centre is below it
        let down = Enclosure::frustum_piece(&upward(100_000_000, false), true, 1, a, 0, h).unwrap();
        assert_eq!(down.centre, [0, 0, 200_000_000 - 2_500_000]);
        assert_eq!(down.spread, up.spread);
        assert!(down.remove && !up.remove);
        // the cone upside down (a point at the face): the centre is three quarters of the height
        let point = Enclosure::frustum_piece(&upward(0, true), false, 1, 0, a, h).unwrap();
        assert_eq!(point.centre, [0, 0, 7_500_000]);
        assert_eq!(point.spread, up.spread);
        // nothing to work out without a size
        assert!(Enclosure::frustum_piece(&upward(0, true), false, 1, 0, 0, h).is_none());
        assert!(Enclosure::frustum_piece(&upward(0, true), false, 1, a, a, 0).is_none());
        assert!(Enclosure::frustum_piece(&upward(0, true), false, 1, -1, a, h).is_none());
    }

    fn as_float(u: &U256) -> f64 {
        u.0.iter()
            .enumerate()
            .map(|(i, limb)| *limb as f64 * 2f64.powi(64 * i as i32))
            .sum()
    }

    #[test]
    fn a_cone_cut_off_agrees_with_a_stack_of_thin_discs() {
        // 12 mm wide at the origin, 8 mm wide after 2 mm, against 100 discs of the width at the
        // middle of each: the sums about the origin agree to a thousandth (the spread across the
        // axis is all of the second moment about the two other axes, and the spread along it is a
        // large part of the one about the axis itself)
        let (wide, narrow, height) = (12_000_000i128, 8_000_000i128, 2_000_000i128);
        let layers = 100i128;
        let step = height / layers;
        let place = upward(0, true);
        let empty = || Sums {
            volume: 0,
            m1: [Signed::ZERO; 3],
            second: [Signed::ZERO; 3],
            products: [Signed::ZERO; 3],
        };
        let mut stack = empty();
        for i in 0..layers {
            let d = wide - (wide - narrow) * (2 * i + 1) / (2 * layers);
            let volume = cylinder_volume_nm3(
                Length::new(d as i64).unwrap(),
                Length::new(step as i64).unwrap(),
            )
            .unwrap();
            let at = upward(i * step, true);
            let disc = Enclosure::hole_piece(&at, false, step, volume, (d, d), true);
            stack.add_piece(&disc).unwrap();
        }
        let volume = frustum_volume_nm3(
            Length::new(wide as i64).unwrap(),
            Length::new(narrow as i64).unwrap(),
            Length::new(height as i64).unwrap(),
        )
        .unwrap();
        let cone = Enclosure::frustum_piece(&place, false, volume, wide, narrow, height).unwrap();
        let mut whole = empty();
        whole.add_piece(&cone).unwrap();
        let close = |a: f64, b: f64| {
            if b == 0.0 {
                a == 0.0
            } else {
                ((a - b) / b).abs() < 1e-3
            }
        };
        assert!(close(whole.volume as f64, stack.volume as f64));
        for axis in 0..3 {
            let (_, a) = whole.m1[axis].value();
            let (_, b) = stack.m1[axis].value();
            assert!(close(as_float(&a), as_float(&b)), "first moment {axis}");
            let (_, a) = whole.second[axis].value();
            let (_, b) = stack.second[axis].value();
            assert!(close(as_float(&a), as_float(&b)), "second moment {axis}");
        }
    }

    #[test]
    fn the_mass_follows_the_density_and_the_moments_follow_the_mass() {
        let e = Enclosure::new(params(3)).unwrap();
        let light = e.mass_properties(1000).unwrap();
        let heavy = e.mass_properties(2000).unwrap();
        assert_eq!(heavy.mass_micrograms, 2 * light.mass_micrograms);
        assert!(heavy.inertia.zz.abs_diff(2 * light.inertia.zz) <= 1);
        assert_eq!(heavy.centre, light.centre);
        assert_eq!(
            light.mass_micrograms,
            mass_micrograms(light.volume_nm3, 1000).unwrap()
        );
    }

    #[test]
    fn posts_and_the_lid_fixing_are_in_the_figures_and_a_foot_is_exact() {
        use crate::mount::{Base, BoreKind, Lid, LidFixing, Lip, Post};
        let plain = Enclosure::new(params(3)).unwrap();
        assert!(plain.material_volume_with_holes().unwrap().exact);
        assert!(plain.mass_properties(1240).unwrap().exact);
        let um = |v: i64| Length::new(v * 1000).unwrap();
        let post = Post {
            name: "p".into(),
            board_hole: None,
            x: mm(25),
            y: mm(15),
            outer_diameter: mm(8),
            height: mm(6),
            kind: BoreKind::Insert,
            bore_diameter: um(4_200),
            bore_depth: mm(5),
            base: None,
        };
        let mut with_post = plain.clone();
        with_post
            .apply(Operation::AddPost {
                id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
                post: post.clone(),
            })
            .unwrap();
        // the post adds a pillar and loses its bore
        let pillar = cylinder_volume_nm3(mm(8), mm(6)).unwrap();
        let bore = cylinder_volume_nm3(um(4_200), mm(5)).unwrap();
        let v = with_post.material_volume_with_holes().unwrap();
        assert_eq!(v.nm3, plain.material_volume_nm3() + pillar - bore);
        assert!(v.exact);
        let m = props(&with_post);
        assert!(m.exact);
        assert_eq!(m.volume_nm3, v.nm3);
        // the pillar stands at 27 mm from the left and 17 mm from the front, so the centre moves
        // towards the front left corner and down towards the floor
        let empty = props(&plain);
        assert!(m.centre.0 < empty.centre.0 && m.centre.1 < empty.centre.1);
        assert!(m.inertia.xy != 0);
        // the same post with a foot: the volume and the moments of the cone are exact
        let mut footed = plain.clone();
        footed
            .apply(Operation::AddPost {
                id: ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap(),
                post: Post {
                    base: Some(Base {
                        diameter: mm(12),
                        height: mm(2),
                    }),
                    ..post
                },
            })
            .unwrap();
        let f = footed.material_volume_with_holes().unwrap();
        assert!(f.exact && f.nm3 > v.nm3);
        let fm = props(&footed);
        assert!(fm.exact);
        assert_eq!(fm.volume_nm3, f.nm3);
        // the foot is material low in the box: the centre goes down
        assert!(fm.centre.2 < m.centre.2);
        // the lid fixing: four plain holes of 3.4 mm through the lid, at the corners
        let fixing = |lip: Option<Lip>| Lid {
            fixing: LidFixing::Corners { inset: mm(6) },
            screw: "M3".into(),
            hole_diameter: um(3_400),
            style: HoleStyle::Plain,
            clearance: um(200),
            lip,
        };
        let mut with_lid = plain.clone();
        with_lid
            .apply(Operation::SetLid(Some(fixing(None))))
            .unwrap();
        let screws = 4 * cylinder_volume_nm3(um(3_400), mm(3)).unwrap();
        let l = with_lid.material_volume_with_holes().unwrap();
        assert_eq!(l.nm3, plain.material_volume_nm3() - screws);
        assert!(l.exact);
        let lm = props(&with_lid);
        assert!(lm.exact);
        assert_eq!(lm.volume_nm3, l.nm3);
        // four equal holes at the corners keep the centre in X and Y and lower it in Z
        assert_eq!(lm.centre.0, empty.centre.0);
        assert_eq!(lm.centre.1, empty.centre.1);
        assert!(lm.centre.2 < empty.centre.2);
        // a countersunk head is a cone cut off, with exact moments
        let mut sunk = plain.clone();
        let mut countersunk = fixing(None);
        countersunk.style = HoleStyle::Countersunk {
            head_diameter: um(6_300),
        };
        sunk.apply(Operation::SetLid(Some(countersunk))).unwrap();
        assert!(props(&sunk).exact);
        // the lip: a ring 1.2 mm thick and 3 mm deep, 0.2 mm inside the walls
        let mut with_lip = plain.clone();
        with_lip
            .apply(Operation::SetLid(Some(fixing(Some(Lip {
                thickness: um(1_200),
                depth: mm(3),
            })))))
            .unwrap();
        // 99.6 x 59.6 outside and 97.2 x 57.2 inside, 3 mm deep: 1128.96 cubic millimetres
        let ring = 112_896 * MM3 / 100;
        let w = with_lip.material_volume_with_holes().unwrap();
        assert_eq!(w.nm3, plain.material_volume_nm3() - screws + ring);
        assert!(w.exact);
        let wm = props(&with_lip);
        assert!(wm.exact);
        assert_eq!(wm.volume_nm3, w.nm3);
        assert_eq!(wm.centre.0, empty.centre.0);
        assert_eq!(wm.centre.1, empty.centre.1);
        // the ring hangs inside the box, high above the middle of the material: the centre rises
        // against the box with the screw holes only
        assert!(wm.centre.2 > lm.centre.2);
        // taking the fixing away makes the figures those of the box again
        with_lid.apply(Operation::SetLid(None)).unwrap();
        assert_eq!(props(&with_lid), empty);
    }
}
