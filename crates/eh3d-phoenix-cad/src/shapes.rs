// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/shapes.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Flat shapes a person draws often, as the points and circles of a drawing that `sketch-import`
//! reads: the outline of a spur gear with involute flanks, a regular polygon, a slot with round
//! ends and a grid of holes. Lengths are in millimetres.

use std::fmt::Write as _;

/// A point of the plane, in millimetres.
pub type Pt = (f64, f64);

/// The most teeth of a gear.
pub const MAX_TEETH: u32 = 400;

/// The most holes of a grid.
pub const MAX_GRID_HOLES: u32 = 10_000;

/// The measures of a spur gear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gear {
    /// The diameter of the pitch circle.
    pub pitch: f64,
    /// The diameter of the base circle of the involute.
    pub base: f64,
    /// The diameter over the tips of the teeth.
    pub tip: f64,
    /// The diameter at the bottom of the spaces.
    pub root: f64,
    /// Whether a generating tool would cut into the flanks near the root (fewer teeth than
    /// `2 / sin^2(pressure angle)`), which the outline does not show.
    pub undercut: bool,
}

/// The involute function of an angle in radians.
fn inv(a: f64) -> f64 {
    a.tan() - a
}

fn polar(r: f64, a: f64) -> Pt {
    (r * a.cos(), r * a.sin())
}

/// The outline of a spur gear of a module (millimetres) and a number of teeth about the origin,
/// counter-clockwise, with full-depth teeth (addendum one module, dedendum 1.25 modules) and
/// no backlash; `steps` points are put along each flank.
pub fn spur_gear(
    module: f64,
    teeth: u32,
    pressure_degrees: f64,
    steps: usize,
) -> Result<(Gear, Vec<Pt>), String> {
    if !(module.is_finite() && module > 0.0 && module <= 1000.0) {
        return Err("the module must be more than 0 and at most 1000 mm".to_owned());
    }
    if !(5..=MAX_TEETH).contains(&teeth) {
        return Err(format!("a gear has from 5 to {MAX_TEETH} teeth"));
    }
    if !(pressure_degrees.is_finite() && (10.0..=35.0).contains(&pressure_degrees)) {
        return Err("the pressure angle must be from 10 to 35 degrees".to_owned());
    }
    let alpha = pressure_degrees.to_radians();
    let z = f64::from(teeth);
    let pitch = module * z / 2.0;
    let base = pitch * alpha.cos();
    let tip = pitch + module;
    let root = pitch - 1.25 * module;
    // half the angle of a tooth at the pitch circle, then at the radius r of the involute
    let half_pitch = std::f64::consts::PI / (2.0 * z);
    let start = base.max(root);
    let half_at = |r: f64| half_pitch + inv(alpha) - inv((base / r).min(1.0).acos());
    let tip_half = half_at(tip);
    if tip_half <= 0.0 {
        return Err(
            "the teeth would end in a point before the tip circle: use more teeth".to_owned(),
        );
    }
    let steps = steps.clamp(3, 64);
    let flank: Vec<(f64, f64)> = (0..=steps)
        .map(|k| {
            let r = start + (tip - start) * k as f64 / steps as f64;
            (r, half_at(r))
        })
        .collect();
    let mut points = Vec::new();
    for i in 0..teeth {
        let centre = std::f64::consts::TAU * f64::from(i) / z;
        let first_half = flank.first().map_or(half_pitch, |f| f.1);
        // the root below the base circle is a radial line
        if root < start {
            points.push(polar(root, centre - first_half));
        }
        for &(r, half) in &flank {
            points.push(polar(r, centre - half));
        }
        points.push(polar(tip, centre));
        for &(r, half) in flank.iter().rev() {
            points.push(polar(r, centre + half));
        }
        if root < start {
            points.push(polar(root, centre + first_half));
        }
        // the middle of the space up to the next tooth
        points.push(polar(root, centre + std::f64::consts::PI / z));
    }
    let gear = Gear {
        pitch: 2.0 * pitch,
        base: 2.0 * base,
        tip: 2.0 * tip,
        root: 2.0 * root,
        undercut: z < 2.0 / alpha.sin().powi(2),
    };
    Ok((gear, points))
}

/// The corners of a regular polygon, counter-clockwise, given the diameter of the circle through
/// its corners; `turn` in degrees turns it, and with no turn a side is at the bottom.
pub fn polygon(sides: u32, centre: Pt, across_corners: f64, turn: f64) -> Result<Vec<Pt>, String> {
    if !(3..=360).contains(&sides) {
        return Err("a polygon has from 3 to 360 sides".to_owned());
    }
    if !(across_corners.is_finite() && across_corners > 0.0 && turn.is_finite()) {
        return Err("the size must be more than 0".to_owned());
    }
    let n = f64::from(sides);
    let radius = across_corners / 2.0;
    let first = -std::f64::consts::FRAC_PI_2 - std::f64::consts::PI / n + turn.to_radians();
    Ok((0..sides)
        .map(|i| {
            let (x, y) = polar(radius, first + std::f64::consts::TAU * f64::from(i) / n);
            (centre.0 + x, centre.1 + y)
        })
        .collect())
}

/// The diameter across the corners of a polygon of `sides` whose distance across the flats
/// (twice the radius of the circle that touches the sides) is `flats`.
pub fn corners_of_flats(sides: u32, flats: f64) -> f64 {
    flats / (std::f64::consts::PI / f64::from(sides.max(3))).cos()
}

/// The closed outline of a slot with round ends: `length` overall, `width` across, turned by
/// `turn` degrees about its centre; `steps` chords to each end.
pub fn slot(
    centre: Pt,
    length: f64,
    width: f64,
    turn: f64,
    steps: usize,
) -> Result<Vec<Pt>, String> {
    if !(length.is_finite() && width.is_finite() && turn.is_finite() && width > 0.0) {
        return Err("the width of a slot must be more than 0".to_owned());
    }
    if length < width {
        return Err("the length of a slot cannot be less than its width".to_owned());
    }
    let radius = width / 2.0;
    let half = (length - width) / 2.0;
    let steps = steps.clamp(4, 512);
    let (s, c) = turn.to_radians().sin_cos();
    let mut out = Vec::new();
    for (end, from) in [(half, -90.0f64), (-half, 90.0)] {
        for k in 0..=steps {
            let a = (from + 180.0 * k as f64 / steps as f64).to_radians();
            let (x, y) = (end + radius * a.cos(), radius * a.sin());
            let p = (centre.0 + x * c - y * s, centre.1 + x * s + y * c);
            // a slot as long as it is wide is a circle: its two ends share their points
            if out
                .last()
                .is_none_or(|q: &Pt| (q.0 - p.0).hypot(q.1 - p.1) > 1.0e-9)
            {
                out.push(p);
            }
        }
    }
    if length == width {
        out.pop();
    }
    Ok(out)
}

/// The centres of a grid of `columns` by `rows` holes from `first`, row by row.
pub fn grid(columns: u32, rows: u32, first: Pt, step: Pt) -> Result<Vec<Pt>, String> {
    if columns == 0 || rows == 0 || u64::from(columns) * u64::from(rows) > u64::from(MAX_GRID_HOLES)
    {
        return Err(format!("a grid has from 1 to {MAX_GRID_HOLES} holes"));
    }
    if !(step.0.is_finite() && step.1.is_finite() && step.0 >= 0.0 && step.1 >= 0.0) {
        return Err("the steps of a grid are not negative".to_owned());
    }
    if (columns > 1 && step.0 == 0.0) || (rows > 1 && step.1 == 0.0) {
        return Err("a grid with several holes in a direction needs a step along it".to_owned());
    }
    Ok((0..rows)
        .flat_map(|r| {
            (0..columns).map(move |c| {
                (
                    first.0 + step.0 * f64::from(c),
                    first.1 + step.1 * f64::from(r),
                )
            })
        })
        .collect())
}

fn number(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A DXF drawing in millimetres with circles (`centre`, `radius`) and, when given, one closed
/// outline, all on the layer `0`.
pub fn dxf(outline: &[Pt], circles: &[(Pt, f64)]) -> String {
    let mut out = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    if !outline.is_empty() {
        // the entities of the version the header declares
        out.push_str("0\nPOLYLINE\n8\n0\n66\n1\n70\n1\n");
        for p in outline {
            let _ = write!(
                out,
                "0\nVERTEX\n8\n0\n10\n{}\n20\n{}\n",
                number(p.0),
                number(p.1)
            );
        }
        out.push_str("0\nSEQEND\n8\n0\n");
    }
    for (c, r) in circles {
        let _ = write!(
            out,
            "0\nCIRCLE\n8\n0\n10\n{}\n20\n{}\n40\n{}\n",
            number(c.0),
            number(c.1),
            number(*r)
        );
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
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
    fn a_gear_has_the_circles_of_its_module_and_teeth() {
        let (g, p) = spur_gear(2.0, 20, 20.0, 8).unwrap();
        assert_eq!(g.pitch, 40.0);
        assert_eq!(g.tip, 44.0);
        assert_eq!(g.root, 35.0);
        assert!((g.base - 40.0 * 20f64.to_radians().cos()).abs() < 1.0e-9);
        assert!(!g.undercut);
        let far = p.iter().map(|q| q.0.hypot(q.1)).fold(0.0, f64::max);
        let near = p.iter().map(|q| q.0.hypot(q.1)).fold(f64::MAX, f64::min);
        assert!((far - 22.0).abs() < 1.0e-9 && (near - 17.5).abs() < 1.0e-9);
        // counter-clockwise, and the area lies between the root and the tip circles
        let a = area(&p);
        assert!(a > std::f64::consts::PI * 17.5 * 17.5 && a < std::f64::consts::PI * 22.0 * 22.0);
        // the thickness at the pitch circle is half the circular pitch: the flank crosses it at
        // a quarter of the pitch angle from the middle of the tooth
        let at_pitch = p
            .iter()
            .take_while(|q| q.0.hypot(q.1) <= 20.0)
            .last()
            .map(|q| q.1.atan2(q.0))
            .unwrap();
        assert!(
            (at_pitch + std::f64::consts::PI / 40.0).abs() < 0.02,
            "{at_pitch}"
        );
    }

    #[test]
    fn a_gear_of_few_teeth_says_undercut_and_bad_values_are_refused() {
        assert!(spur_gear(1.0, 10, 20.0, 8).unwrap().0.undercut);
        assert!(spur_gear(0.0, 20, 20.0, 8).is_err());
        assert!(spur_gear(1.0, 4, 20.0, 8).is_err());
        assert!(spur_gear(1.0, MAX_TEETH + 1, 20.0, 8).is_err());
        assert!(spur_gear(1.0, 20, 45.0, 8).is_err());
    }

    #[test]
    fn a_polygon_has_its_size_across_corners_and_flats() {
        let hex = polygon(6, (1.0, 2.0), corners_of_flats(6, 10.0), 0.0).unwrap();
        assert_eq!(hex.len(), 6);
        let low = hex.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let high = hex.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        assert!((high - low - 10.0).abs() < 1.0e-9);
        assert!((area(&hex) - 3.0f64.sqrt() / 2.0 * 100.0).abs() < 1.0e-9);
        assert!(polygon(2, (0.0, 0.0), 1.0, 0.0).is_err());
        assert!(polygon(5, (0.0, 0.0), 0.0, 0.0).is_err());
    }

    #[test]
    fn a_slot_has_the_area_of_a_rectangle_and_a_circle() {
        let p = slot((0.0, 0.0), 30.0, 10.0, 0.0, 256).unwrap();
        let want = 20.0 * 10.0 + std::f64::consts::PI * 25.0;
        assert!((area(&p) - want).abs() < 0.01, "{}", area(&p));
        let turned = slot((5.0, 5.0), 30.0, 10.0, 90.0, 256).unwrap();
        let top = turned.iter().map(|q| q.1).fold(f64::MIN, f64::max);
        assert!((top - 20.0).abs() < 1.0e-9);
        let round = slot((0.0, 0.0), 10.0, 10.0, 0.0, 64).unwrap();
        assert_eq!(round.len(), 128);
        assert!(slot((0.0, 0.0), 5.0, 10.0, 0.0, 8).is_err());
    }

    #[test]
    fn a_grid_goes_row_by_row() {
        let g = grid(3, 2, (1.0, 1.0), (10.0, 5.0)).unwrap();
        assert_eq!(g.len(), 6);
        assert_eq!(g[2], (21.0, 1.0));
        assert_eq!(g[3], (1.0, 6.0));
        assert!(grid(0, 1, (0.0, 0.0), (1.0, 1.0)).is_err());
        assert!(grid(2, 1, (0.0, 0.0), (0.0, 0.0)).is_err());
        assert!(grid(1000, 1000, (0.0, 0.0), (1.0, 1.0)).is_err());
    }

    #[test]
    fn the_drawings_are_read_back_by_the_importer() {
        use crate::dxf_import::from_dxf;
        use crate::enclosure::Face;
        use crate::sketch::SketchPlane;
        let outline = slot((0.0, 0.0), 30.0, 10.0, 0.0, 4).unwrap();
        let text = dxf(&outline, &[((50.0, 0.0), 2.5), ((60.0, 0.0), 2.5)]);
        let got = from_dxf(
            &text,
            "shapes",
            SketchPlane::on_face(Face::Front),
            1_000_000,
            1_000,
            100_000,
        )
        .unwrap();
        assert_eq!(got.lines, outline.len());
        assert_eq!(got.circles, 2);
    }
}
