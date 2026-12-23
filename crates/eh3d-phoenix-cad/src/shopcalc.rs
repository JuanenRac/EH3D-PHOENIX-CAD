// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/shopcalc.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Small calculations of the workshop: the flat length of a bent strip, the mass of stock
//! material, the stiffness of a helical compression spring, the deflection of a beam and the
//! drill before a metric thread. They are the textbook formulas, with no safety factor.
//! Lengths are in millimetres, forces in newtons, moduli in gigapascals.

use std::f64::consts::PI;

fn positive(v: f64, what: &str) -> Result<f64, String> {
    if v.is_finite() && v > 0.0 && v <= 1.0e9 {
        Ok(v)
    } else {
        Err(format!("{what} must be more than 0"))
    }
}

/// A bent strip laid flat.
#[derive(Debug, Clone, PartialEq)]
pub struct Flat {
    /// The length of the flat strip.
    pub length: f64,
    /// The bend allowance of each bend (the arc along the neutral line).
    pub allowances: Vec<f64>,
    /// The bend deduction of each bend (what is taken off the sum of the outside legs).
    pub deductions: Vec<f64>,
}

/// The flat length of a strip whose `legs` are measured on the outside up to the corner where
/// the faces would meet, with one bend angle (the turn from flat, more than 0 and under 180
/// degrees) between each pair, an inner radius and a K factor (where the neutral line is, as a
/// part of the thickness from the inside).
pub fn flat_length(
    legs: &[f64],
    angles: &[f64],
    thickness: f64,
    radius: f64,
    k: f64,
) -> Result<Flat, String> {
    if legs.len() < 2 || angles.len() + 1 != legs.len() || legs.len() > 100 {
        return Err("give two or more legs with one angle between each pair".to_owned());
    }
    positive(thickness, "the thickness")?;
    if !(radius.is_finite() && radius >= 0.0) {
        return Err("the inner radius must not be negative".to_owned());
    }
    if !(k.is_finite() && (0.0..=0.5).contains(&k)) {
        return Err("the K factor must be from 0 to 0.5".to_owned());
    }
    let mut length = 0.0;
    for leg in legs {
        length += positive(*leg, "a leg")?;
    }
    let mut allowances = Vec::new();
    let mut deductions = Vec::new();
    for &a in angles {
        if !(a.is_finite() && a > 0.0 && a < 180.0) {
            return Err("a bend angle is more than 0 and less than 180 degrees".to_owned());
        }
        let turn = a.to_radians();
        let allowance = turn * (radius + k * thickness);
        let deduction = 2.0 * (turn / 2.0).tan() * (radius + thickness) - allowance;
        length -= deduction;
        allowances.push(allowance);
        deductions.push(deduction);
    }
    // the straight part of each leg is the leg less the setback of the bends at its ends
    for (i, leg) in legs.iter().enumerate() {
        let setback = |a: Option<&f64>| {
            a.map_or(0.0, |a| (a.to_radians() / 2.0).tan() * (radius + thickness))
        };
        let before = i.checked_sub(1).and_then(|j| angles.get(j));
        if *leg < setback(before) + setback(angles.get(i)) {
            return Err(format!("the leg {} is too short for its bends", i + 1));
        }
    }
    Ok(Flat {
        length,
        allowances,
        deductions,
    })
}

/// The cross-section of stock material, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Section {
    /// A round bar of a diameter.
    Round(f64),
    /// A round tube: outside diameter and wall.
    Tube(f64, f64),
    /// A rectangle: width and height (a square bar or a plate of a width).
    Rect(f64, f64),
    /// A rectangular tube: width, height and wall.
    RectTube(f64, f64, f64),
}

impl Section {
    /// Checks the sizes.
    pub fn check(self) -> Result<Section, String> {
        match self {
            Section::Round(d) => positive(d, "the diameter").map(|_| self),
            Section::Tube(d, t) => {
                positive(d, "the diameter")?;
                positive(t, "the wall")?;
                if 2.0 * t >= d {
                    return Err("the wall of a tube is less than half its diameter".to_owned());
                }
                Ok(self)
            }
            Section::Rect(w, h) => {
                positive(w, "the width")?;
                positive(h, "the height").map(|_| self)
            }
            Section::RectTube(w, h, t) => {
                positive(w, "the width")?;
                positive(h, "the height")?;
                positive(t, "the wall")?;
                if 2.0 * t >= w.min(h) {
                    return Err("the wall of a tube is less than half its smaller side".to_owned());
                }
                Ok(self)
            }
        }
    }

    /// The area in square millimetres.
    pub fn area(self) -> f64 {
        match self {
            Section::Round(d) => PI / 4.0 * d * d,
            Section::Tube(d, t) => PI / 4.0 * (d * d - (d - 2.0 * t).powi(2)),
            Section::Rect(w, h) => w * h,
            Section::RectTube(w, h, t) => w * h - (w - 2.0 * t) * (h - 2.0 * t),
        }
    }

    /// The second moment of area about the horizontal axis through the centre, in mm^4 (the
    /// load bends the height).
    pub fn inertia(self) -> f64 {
        match self {
            Section::Round(d) => PI / 64.0 * d.powi(4),
            Section::Tube(d, t) => PI / 64.0 * (d.powi(4) - (d - 2.0 * t).powi(4)),
            Section::Rect(w, h) => w * h.powi(3) / 12.0,
            Section::RectTube(w, h, t) => {
                (w * h.powi(3) - (w - 2.0 * t) * (h - 2.0 * t).powi(3)) / 12.0
            }
        }
    }

    /// The distance from the neutral axis to the farthest fibre.
    pub fn outer_fibre(self) -> f64 {
        match self {
            Section::Round(d) | Section::Tube(d, _) => d / 2.0,
            Section::Rect(_, h) | Section::RectTube(_, h, _) => h / 2.0,
        }
    }
}

/// The mass in grams of a length of stock of a density in kilograms per cubic metre.
pub fn stock_mass(section: Section, length: f64, density: f64) -> Result<f64, String> {
    let section = section.check()?;
    positive(length, "the length")?;
    positive(density, "the density")?;
    Ok(section.area() * length * density * 1.0e-6)
}

/// A helical compression spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// The stiffness in newtons per millimetre.
    pub rate: f64,
    /// The spring index (mean diameter over wire diameter); 4 to 12 is usual.
    pub index: f64,
    /// The length with all coils touching, for squared and ground ends.
    pub solid_length: f64,
}

/// The spring of a wire diameter, an outside diameter, a number of active coils and a shear
/// modulus in gigapascals: `k = G d^4 / (8 D^3 n)` with `D` the mean diameter.
pub fn spring(wire: f64, outside: f64, coils: f64, modulus_gpa: f64) -> Result<Spring, String> {
    positive(wire, "the wire diameter")?;
    positive(outside, "the outside diameter")?;
    positive(coils, "the number of coils")?;
    positive(modulus_gpa, "the shear modulus")?;
    let mean = outside - wire;
    if mean <= wire {
        return Err("the outside diameter must be more than twice the wire".to_owned());
    }
    Ok(Spring {
        rate: modulus_gpa * 1000.0 * wire.powi(4) / (8.0 * mean.powi(3) * coils),
        index: mean / wire,
        solid_length: wire * (coils + 2.0),
    })
}

/// How a beam is held and loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// Fixed at one end, the load at the other.
    Cantilever,
    /// Resting on both ends, the load in the middle.
    Simple,
}

/// The largest deflection (millimetres) and bending stress (megapascals) of a beam of a section
/// under one load, with the modulus of elasticity in gigapascals. Its own weight is left out.
pub fn beam(
    support: Support,
    section: Section,
    length: f64,
    load_n: f64,
    modulus_gpa: f64,
) -> Result<(f64, f64), String> {
    let section = section.check()?;
    positive(length, "the length")?;
    positive(load_n, "the load")?;
    positive(modulus_gpa, "the modulus")?;
    let (stiffness, moment) = match support {
        Support::Cantilever => (3.0, load_n * length),
        Support::Simple => (48.0, load_n * length / 4.0),
    };
    let inertia = section.inertia();
    let deflection = load_n * length.powi(3) / (stiffness * modulus_gpa * 1000.0 * inertia);
    let stress = moment * section.outer_fibre() / inertia;
    Ok((deflection, stress))
}

/// The drill before a metric thread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tap {
    /// The drill: the one given, or the diameter less the pitch.
    pub drill: f64,
    /// The minor diameter of the internal thread of the basic profile.
    pub minor: f64,
    /// The part of the basic thread height that the drilled hole leaves, in percent.
    pub engagement: f64,
}

/// The tap drill of a metric thread of a nominal diameter and a pitch, or what a given drill
/// leaves: the basic profile of 60 degrees has `D1 = D - 1.082532 P`, and the engagement is
/// `(D - drill) / (1.299038 P)`.
pub fn tap(diameter: f64, pitch: f64, drill: Option<f64>) -> Result<Tap, String> {
    positive(diameter, "the diameter")?;
    positive(pitch, "the pitch")?;
    if pitch * 2.0 >= diameter {
        return Err("the pitch is less than half the diameter".to_owned());
    }
    let drill = drill.unwrap_or(diameter - pitch);
    positive(drill, "the drill")?;
    if drill >= diameter {
        return Err("the drill must be smaller than the thread".to_owned());
    }
    Ok(Tap {
        drill,
        minor: diameter - 1.082_532 * pitch,
        engagement: 100.0 * (diameter - drill) / (1.299_038 * pitch),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() < by
    }

    #[test]
    fn a_right_angle_has_the_allowance_of_its_arc() {
        let f = flat_length(&[50.0, 30.0], &[90.0], 2.0, 2.0, 0.44).unwrap();
        assert!(near(f.allowances[0], PI / 2.0 * 2.88, 1.0e-9));
        assert!(near(f.deductions[0], 8.0 - PI / 2.0 * 2.88, 1.0e-9));
        assert!(near(f.length, 80.0 - 8.0 + PI / 2.0 * 2.88, 1.0e-9));
        // two bends take twice as much
        let u = flat_length(&[20.0, 40.0, 20.0], &[90.0, 90.0], 2.0, 2.0, 0.44).unwrap();
        assert!(near(u.length, 80.0 - 2.0 * f.deductions[0], 1.0e-9));
    }

    #[test]
    fn a_strip_that_cannot_be_bent_is_refused() {
        assert!(flat_length(&[50.0], &[], 1.0, 1.0, 0.4).is_err());
        assert!(flat_length(&[50.0, 30.0], &[180.0], 1.0, 1.0, 0.4).is_err());
        assert!(flat_length(&[50.0, 2.0], &[90.0], 2.0, 2.0, 0.4).is_err());
        assert!(flat_length(&[50.0, 30.0], &[90.0], 1.0, 1.0, 0.7).is_err());
        assert!(flat_length(&[50.0, 30.0], &[90.0], 0.0, 1.0, 0.4).is_err());
    }

    #[test]
    fn stock_has_the_mass_of_its_volume() {
        // one metre of a 10 mm round bar of 7850 kg/m3 weighs 616.5 g
        let g = stock_mass(Section::Round(10.0), 1000.0, 7850.0).unwrap();
        assert!(near(g, 616.5, 0.1), "{g}");
        let plate = stock_mass(Section::Rect(100.0, 3.0), 200.0, 2700.0).unwrap();
        assert!(near(plate, 162.0, 1.0e-9));
        let tube = Section::RectTube(20.0, 10.0, 1.0);
        assert!(near(tube.area(), 200.0 - 144.0, 1.0e-9));
        assert!(stock_mass(Section::Tube(10.0, 5.0), 1.0, 1.0).is_err());
        assert!(stock_mass(Section::Round(1.0), 0.0, 1.0).is_err());
    }

    #[test]
    fn a_spring_follows_the_formula_of_the_coil() {
        let s = spring(1.0, 11.0, 10.0, 80.0).unwrap();
        assert!(near(s.rate, 80_000.0 / (8.0 * 1000.0 * 10.0), 1.0e-12));
        assert_eq!(s.index, 10.0);
        assert_eq!(s.solid_length, 12.0);
        assert!(spring(2.0, 3.0, 5.0, 80.0).is_err());
    }

    #[test]
    fn a_beam_deflects_as_the_textbook_says() {
        let section = Section::Rect(20.0, 10.0);
        let (d, s) = beam(Support::Cantilever, section, 100.0, 50.0, 200.0).unwrap();
        let inertia = 20.0 * 1000.0 / 12.0;
        assert!(near(d, 50.0 * 1.0e6 / (3.0 * 200_000.0 * inertia), 1.0e-12));
        assert!(near(s, 50.0 * 100.0 * 5.0 / inertia, 1.0e-9));
        let (held, _) = beam(Support::Simple, section, 100.0, 50.0, 200.0).unwrap();
        assert!(near(d / held, 16.0, 1.0e-9));
        assert!(beam(Support::Simple, section, 100.0, 0.0, 200.0).is_err());
    }

    #[test]
    fn a_tap_drill_is_the_diameter_less_the_pitch() {
        let m6 = tap(6.0, 1.0, None).unwrap();
        assert_eq!(m6.drill, 5.0);
        assert!(near(m6.minor, 4.917, 0.001));
        assert!(near(m6.engagement, 76.98, 0.01));
        let other = tap(6.0, 1.0, Some(5.2)).unwrap();
        assert!(other.engagement < m6.engagement);
        assert!(tap(6.0, 4.0, None).is_err());
        assert!(tap(6.0, 1.0, Some(6.5)).is_err());
    }
}
