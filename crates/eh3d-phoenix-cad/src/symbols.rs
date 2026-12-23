// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/symbols.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The symbols of a drawing sheet for the roughness of a surface and for a weld, drawn as lines,
//! circles and arcs on the layer of the outline with their text as notes, so that the DXF, SVG
//! and PDF files of a sheet carry them like any other part of it.
//!
//! The shapes are drawn from the geometry of the symbols alone (a V of two legs at sixty degrees
//! to the surface; a reference line with an arrow and the sign of the weld on one side of it):
//! the proportions are those of this program, scaled by the height of the text `h`, and the
//! tables of the standards (the values of Ra, the letters and positions of the other
//! indications) are not copied in: what a symbol says is the text the person gives it. Nothing
//! drawn here has been compared with the standard or opened in a drawing program.
//!
//! * a roughness symbol stands on the surface line, at the point of its V, with the text over
//!   the bar that runs from the long leg (`Ra 1.6`);
//! * the signs of a weld are fillet, square, V, U, bevel, J, spot, seam, plug and backing run;
//! * a weld symbol hangs from a reference line that starts at the end of an arrow line; the sign
//!   is on the side of the arrow (under the reference line) or on the other side (over it), with
//!   its size written beside it; a circle round the junction of the two lines means a weld all
//!   round, and a flag over it a weld made on the site.

use crate::drawing::{Drawing, Entity, Layer, Note};

/// The tangent of sixty degrees: the legs of the V are that steep to the surface.
const TAN60: f64 = 1.732_050_807_568_877_2;

/// What the surface needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machining {
    /// Any process: the V with a long and a short leg.
    Any,
    /// Material must be removed: the V closed by a bar into a triangle.
    Required,
    /// Material must not be removed: the V with a circle in it.
    Prohibited,
}

impl Machining {
    /// The word a sheet file writes for the kind.
    pub fn name(self) -> &'static str {
        match self {
            Machining::Any => "any",
            Machining::Required => "required",
            Machining::Prohibited => "prohibited",
        }
    }

    /// The kind named `any`, `required` or `prohibited`.
    pub fn parse(word: &str) -> Option<Machining> {
        match word.to_ascii_lowercase().as_str() {
            "any" => Some(Machining::Any),
            "required" | "removal" => Some(Machining::Required),
            "prohibited" | "none" => Some(Machining::Prohibited),
            _ => None,
        }
    }
}

/// The sign of a weld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weld {
    /// A fillet weld: a right triangle.
    Fillet,
    /// A square butt weld: two short parallel lines.
    Square,
    /// A V groove: a V with its ends on the reference line.
    V,
    /// A U groove: two short walls with a round bottom.
    U,
    /// A bevel groove: one face square and the other slanted.
    Bevel,
    /// A J groove: one face square and the other rounded.
    J,
    /// A spot weld: a circle.
    Spot,
    /// A seam weld: a circle crossed by two strokes.
    Seam,
    /// A plug or slot weld: an open rectangle.
    Plug,
    /// A backing run: a half circle.
    Back,
}

impl Weld {
    /// Every sign.
    pub const ALL: [Weld; 10] = [
        Weld::Fillet,
        Weld::Square,
        Weld::V,
        Weld::U,
        Weld::Bevel,
        Weld::J,
        Weld::Spot,
        Weld::Seam,
        Weld::Plug,
        Weld::Back,
    ];

    /// The word a sheet file writes for the sign.
    pub fn name(self) -> &'static str {
        match self {
            Weld::Fillet => "fillet",
            Weld::Square => "square",
            Weld::V => "v",
            Weld::U => "u",
            Weld::Bevel => "bevel",
            Weld::J => "j",
            Weld::Spot => "spot",
            Weld::Seam => "seam",
            Weld::Plug => "plug",
            Weld::Back => "back",
        }
    }

    /// The weld named by its word ([`Weld::name`]), in any case.
    pub fn parse(word: &str) -> Option<Weld> {
        let word = word.to_ascii_lowercase();
        Weld::ALL.into_iter().find(|w| w.name() == word)
    }
}

/// The contour that a finished weld has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contour {
    /// Finished flat.
    Flush,
    /// Bulging.
    Convex,
    /// Hollow.
    Concave,
}

impl Contour {
    /// Every contour.
    pub const ALL: [Contour; 3] = [Contour::Flush, Contour::Convex, Contour::Concave];

    /// The word a sheet file writes for it.
    pub fn name(self) -> &'static str {
        match self {
            Contour::Flush => "flush",
            Contour::Convex => "convex",
            Contour::Concave => "concave",
        }
    }

    /// The contour named by its word, in any case.
    pub fn parse(word: &str) -> Option<Contour> {
        let word = word.to_ascii_lowercase();
        Contour::ALL.into_iter().find(|c| c.name() == word)
    }
}

/// The direction of the marks that a process leaves on a surface (the lay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lay {
    /// Along the view: two strokes.
    Parallel,
    /// Across the view: an upright on a stroke.
    Perpendicular,
    /// In two slanted directions: a cross.
    Crossed,
    /// In many directions: the letter M.
    Multi,
    /// In circles: the letter C.
    Circular,
    /// From a centre: the letter R.
    Radial,
    /// Without a direction: the letter P.
    Particulate,
}

impl Lay {
    /// Every lay.
    pub const ALL: [Lay; 7] = [
        Lay::Parallel,
        Lay::Perpendicular,
        Lay::Crossed,
        Lay::Multi,
        Lay::Circular,
        Lay::Radial,
        Lay::Particulate,
    ];

    /// The word a sheet file writes for it.
    pub fn name(self) -> &'static str {
        match self {
            Lay::Parallel => "parallel",
            Lay::Perpendicular => "perpendicular",
            Lay::Crossed => "crossed",
            Lay::Multi => "multi",
            Lay::Circular => "circular",
            Lay::Radial => "radial",
            Lay::Particulate => "particulate",
        }
    }

    /// The lay named by its word, in any case.
    pub fn parse(word: &str) -> Option<Lay> {
        let word = word.to_ascii_lowercase();
        Lay::ALL.into_iter().find(|l| l.name() == word)
    }
}

/// What a symbol can carry besides its sign and its text. The first three are of a weld, the
/// last three of a roughness.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    /// The sign is on both sides of the reference line.
    pub both: bool,
    /// The contour of the finished weld.
    pub contour: Option<Contour>,
    /// The text in the tail of the reference line (a process, a specification).
    pub tail: String,
    /// The lay of the surface.
    pub lay: Option<Lay>,
    /// Every surface round the outline has the roughness.
    pub around: bool,
    /// The machining allowance, written before the V.
    pub allowance: String,
}

impl Marks {
    /// Whether any mark of a weld is there.
    pub fn of_weld(&self) -> bool {
        self.both || self.contour.is_some() || !self.tail.is_empty()
    }

    /// Whether any mark of a roughness is there.
    pub fn of_roughness(&self) -> bool {
        self.lay.is_some() || self.around || !self.allowance.is_empty()
    }
}

/// The least and the most height of the text of a symbol, in millimetres.
pub const HEIGHTS: std::ops::RangeInclusive<f64> = 0.5..=50.0;

fn line(a: (f64, f64), b: (f64, f64)) -> (Layer, Entity) {
    (Layer::Outline, Entity::Line(a, b))
}

fn valid(h: f64, points: &[(f64, f64)]) -> Result<(), String> {
    if !HEIGHTS.contains(&h) {
        return Err(format!(
            "the height of a symbol is from {} to {} mm",
            HEIGHTS.start(),
            HEIGHTS.end()
        ));
    }
    if points
        .iter()
        .any(|p| !p.0.is_finite() || !p.1.is_finite() || p.0.abs() > 1.0e6 || p.1.abs() > 1.0e6)
    {
        return Err("a place of the symbol is not valid".to_owned());
    }
    Ok(())
}

/// The width of a text of `chars` letters set `h` high, in millimetres, as the sheets estimate it.
fn text_width(chars: usize, h: f64) -> f64 {
    chars as f64 * 0.7 * h
}

impl Drawing {
    /// Draws the symbol of the roughness of a surface with its point at `at`, standing on a
    /// surface line that runs along the x axis of the drawing with the material below it, and
    /// `text` (for example `Ra 1.6`) over the bar. `h` is the height of the text in millimetres.
    /// Refused when `h` or a place is not valid.
    pub fn add_roughness_symbol(
        &mut self,
        at: (f64, f64),
        machining: Machining,
        text: &str,
        h: f64,
    ) -> Result<(), String> {
        self.add_roughness_symbol_with(at, machining, text, &Marks::default(), h)
    }

    /// [`Drawing::add_roughness_symbol`] with the lay, the all-round circle and the machining
    /// allowance of `marks`. Marks of a weld are refused.
    pub fn add_roughness_symbol_with(
        &mut self,
        at: (f64, f64),
        machining: Machining,
        text: &str,
        marks: &Marks,
        h: f64,
    ) -> Result<(), String> {
        valid(h, &[at])?;
        if marks.of_weld() {
            return Err("both sides, a contour and a tail are marks of a weld".to_owned());
        }
        let (x, y) = at;
        let mut lines = Vec::new();
        // the right end of the bar the text stands on, and its height
        let (bar_from, bar_y);
        match machining {
            Machining::Required => {
                let rise = 2.0 * h;
                let half = rise / TAN60;
                let (l, r) = ((x - half, y + rise), (x + half, y + rise));
                lines.push(line(at, l));
                lines.push(line(at, r));
                lines.push(line(l, r));
                bar_from = r;
                bar_y = y + rise;
            }
            Machining::Any | Machining::Prohibited => {
                let (short, long) = (1.4 * h, 2.8 * h);
                let l = (x - short / TAN60, y + short);
                let r = (x + long / TAN60, y + long);
                lines.push(line(at, l));
                lines.push(line(at, r));
                bar_from = r;
                bar_y = y + long;
                if machining == Machining::Prohibited {
                    self.entities
                        .push((Layer::Outline, Entity::Circle((x, y + 1.2 * h), 0.5 * h)));
                }
            }
        }
        if marks.around {
            lines.push((Layer::Outline, Entity::Circle(bar_from, 0.4 * h)));
        }
        if let Some(lay) = marks.lay {
            // beside the long leg, over the surface
            let (cx, cy, r) = (x + 2.2 * h, y + 0.6 * h, 0.4 * h);
            match lay {
                Lay::Parallel => {
                    for k in [-0.4, 0.4] {
                        lines.push(line((cx - r, cy + k * r), (cx + r, cy + k * r)));
                    }
                }
                Lay::Perpendicular => {
                    lines.push(line((cx - r, cy - r), (cx + r, cy - r)));
                    lines.push(line((cx, cy - r), (cx, cy + r)));
                }
                Lay::Crossed => {
                    lines.push(line((cx - r, cy - r), (cx + r, cy + r)));
                    lines.push(line((cx - r, cy + r), (cx + r, cy - r)));
                }
                Lay::Multi | Lay::Circular | Lay::Radial | Lay::Particulate => {
                    let letter = match lay {
                        Lay::Multi => "M",
                        Lay::Circular => "C",
                        Lay::Radial => "R",
                        _ => "P",
                    };
                    self.notes.push(Note {
                        at: (cx - 0.35 * h, cy - r),
                        text: letter.to_owned(),
                        measures: None,
                        level: 0,
                    });
                }
            }
        }
        if !marks.allowance.is_empty() {
            let width = text_width(marks.allowance.chars().count(), h);
            self.notes.push(Note {
                at: (x - 1.2 * h - width, y + 0.5 * h),
                text: marks.allowance.clone(),
                measures: None,
                level: 0,
            });
        }
        let bar_len = text_width(text.chars().count(), h) + 0.5 * h;
        let (from, to) = (bar_from, (bar_from.0 + bar_len, bar_y));
        lines.push(line(from, to));
        self.entities.extend(lines);
        if !text.is_empty() {
            self.notes.push(Note {
                at: (from.0.max(x) + 0.3 * h, bar_y + 0.3 * h),
                text: text.to_owned(),
                measures: None,
                level: 0,
            });
        }
        Ok(())
    }

    /// Draws a weld symbol: an arrow line from `tip` (on the joint) to `start`, a reference line
    /// that runs to the right from `start`, the sign of the weld on it and `size` beside the
    /// sign. The sign is under the reference line (the side of the arrow) or over it
    /// (`other_side`). `all_around` draws a circle round `start` and `field` a flag over it.
    #[allow(clippy::too_many_arguments)]
    pub fn add_weld_symbol(
        &mut self,
        tip: (f64, f64),
        start: (f64, f64),
        kind: Weld,
        other_side: bool,
        size: &str,
        all_around: bool,
        field: bool,
        h: f64,
    ) -> Result<(), String> {
        let marks = Marks::default();
        self.add_weld_symbol_with(
            tip, start, kind, other_side, size, all_around, field, &marks, h,
        )
    }

    /// [`Drawing::add_weld_symbol`] with the sign on both sides, the contour and the tail of
    /// `marks`. Marks of a roughness are refused.
    #[allow(clippy::too_many_arguments)]
    pub fn add_weld_symbol_with(
        &mut self,
        tip: (f64, f64),
        start: (f64, f64),
        kind: Weld,
        other_side: bool,
        size: &str,
        all_around: bool,
        field: bool,
        marks: &Marks,
        h: f64,
    ) -> Result<(), String> {
        valid(h, &[tip, start])?;
        if marks.of_roughness() {
            return Err("a lay, all round and an allowance are marks of a roughness".to_owned());
        }
        if (tip.0 - start.0).hypot(tip.1 - start.1) < h {
            return Err("the arrow of a weld is shorter than the height of the text".to_owned());
        }
        let (x, y) = start;
        let length = 10.0 * h;
        let s = h;
        let mut parts = vec![line(tip, start), line(start, (x + length, y))];
        // the head of the arrow: two short strokes, a quarter turn either side of the line
        let (dx, dy) = (start.0 - tip.0, start.1 - tip.1);
        let n = dx.hypot(dy);
        let (ux, uy) = (dx / n, dy / n);
        for k in [-1.0, 1.0] {
            let back = (
                tip.0 + ux * 0.8 * h - uy * k * 0.3 * h,
                tip.1 + uy * 0.8 * h + ux * k * 0.3 * h,
            );
            parts.push(line(tip, back));
        }
        let x0 = x + length / 2.0;
        let sides: &[f64] = if marks.both {
            &[-1.0, 1.0]
        } else if other_side {
            &[1.0]
        } else {
            &[-1.0]
        };
        for &side in sides {
            sign(&mut parts, kind, x0, y, side, s);
            if let Some(contour) = marks.contour {
                contour_of(&mut parts, contour, x0, y, side, s);
            }
        }
        if !marks.tail.is_empty() {
            let end = x + length;
            parts.push(line((end, y), (end + h, y + h)));
            parts.push(line((end, y), (end + h, y - h)));
            self.notes.push(Note {
                at: (end + 1.2 * h, y - 0.35 * h),
                text: marks.tail.clone(),
                measures: None,
                level: 0,
            });
        }
        if all_around {
            parts.push((Layer::Outline, Entity::Circle(start, 0.5 * h)));
        }
        if field {
            // a pole up from the junction with a small triangle on it
            let top = (x, y + 2.0 * h);
            parts.push(line(start, top));
            parts.push(line(top, (x + 1.2 * h, y + 1.7 * h)));
            parts.push(line((x + 1.2 * h, y + 1.7 * h), (x, y + 1.4 * h)));
        }
        self.entities.extend(parts);
        if !size.is_empty() {
            for &side in sides {
                self.notes.push(Note {
                    at: (
                        x0 - 0.8 * s - text_width(size.chars().count(), h),
                        y + side * s - 0.3 * h,
                    ),
                    text: size.to_owned(),
                    measures: None,
                    level: 0,
                });
            }
        }
        Ok(())
    }
}

/// The strokes of the sign of a weld on the reference line at height `y`, centred on `x0`, under
/// it (`side` -1) or over it (`side` 1), `s` high.
fn sign(parts: &mut Vec<(Layer, Entity)>, kind: Weld, x0: f64, y: f64, side: f64, s: f64) {
    let above = side > 0.0;
    // the half turn that bulges away from the reference line
    let half_turn = if above { (0.0, 180.0) } else { (180.0, 360.0) };
    match kind {
        Weld::Fillet => {
            parts.push(line((x0, y), (x0, y + side * s)));
            parts.push(line((x0, y + side * s), (x0 + s, y)));
        }
        Weld::Square => {
            parts.push(line((x0 - 0.15 * s, y), (x0 - 0.15 * s, y + side * s)));
            parts.push(line((x0 + 0.15 * s, y), (x0 + 0.15 * s, y + side * s)));
        }
        Weld::V => {
            parts.push(line((x0 - 0.5 * s, y), (x0, y + side * s)));
            parts.push(line((x0, y + side * s), (x0 + 0.5 * s, y)));
        }
        Weld::U => {
            // two walls and a half circle between their lower ends
            let r = 0.35 * s;
            let floor = y + side * 0.6 * s;
            parts.push(line((x0 - r, y), (x0 - r, floor)));
            parts.push(line((x0 + r, y), (x0 + r, floor)));
            parts.push((
                Layer::Outline,
                Entity::Arc((x0, floor), r, half_turn.0, half_turn.1),
            ));
        }
        Weld::Bevel => {
            parts.push(line((x0 - 0.3 * s, y), (x0 - 0.3 * s, y + side * s)));
            parts.push(line((x0 - 0.3 * s, y), (x0 + 0.6 * s, y + side * s)));
        }
        Weld::J => {
            // the square face and a quarter circle that leaves it
            parts.push(line((x0 - 0.3 * s, y), (x0 - 0.3 * s, y + side * s)));
            let (a0, a1) = if above { (270.0, 360.0) } else { (0.0, 90.0) };
            parts.push((
                Layer::Outline,
                Entity::Arc((x0 - 0.3 * s, y + side * s), 0.7 * s, a0, a1),
            ));
        }
        Weld::Spot => {
            parts.push((
                Layer::Outline,
                Entity::Circle((x0, y + side * 0.45 * s), 0.45 * s),
            ));
        }
        Weld::Seam => {
            parts.push((
                Layer::Outline,
                Entity::Circle((x0, y + side * 0.45 * s), 0.45 * s),
            ));
            for k in [0.3, 0.6] {
                let at = y + side * k * s;
                parts.push(line((x0 - 0.7 * s, at), (x0 + 0.7 * s, at)));
            }
        }
        Weld::Plug => {
            let top = y + side * 0.6 * s;
            parts.push(line((x0 - 0.5 * s, y), (x0 - 0.5 * s, top)));
            parts.push(line((x0 - 0.5 * s, top), (x0 + 0.5 * s, top)));
            parts.push(line((x0 + 0.5 * s, top), (x0 + 0.5 * s, y)));
        }
        Weld::Back => {
            parts.push((
                Layer::Outline,
                Entity::Arc((x0, y), 0.5 * s, half_turn.0, half_turn.1),
            ));
        }
    }
}

/// The mark of the contour past the sign of a weld, on the side `side` of the reference line.
fn contour_of(
    parts: &mut Vec<(Layer, Entity)>,
    contour: Contour,
    x0: f64,
    y: f64,
    side: f64,
    s: f64,
) {
    let base = y + side * 1.3 * s;
    // a circle of this radius spans the width of the sign with a rise of a quarter of it
    let (r, half) = (0.625 * s, 53.130_102_354_155_98);
    let (up, down) = ((90.0 - half, 90.0 + half), (270.0 - half, 270.0 + half));
    match contour {
        Contour::Flush => parts.push(line((x0 - 0.5 * s, base), (x0 + 0.5 * s, base))),
        Contour::Convex | Contour::Concave => {
            let bulge_out = contour == Contour::Convex;
            let crest = base + side * 0.25 * s;
            let (centre, angles) = if bulge_out {
                (crest - side * r, if side > 0.0 { up } else { down })
            } else {
                (base + side * r, if side > 0.0 { down } else { up })
            };
            parts.push((
                Layer::Outline,
                Entity::Arc((x0, centre), r, angles.0, angles.1),
            ));
        }
    }
}

/// An empty sheet to draw symbols on.
pub fn blank() -> Drawing {
    Drawing {
        view: crate::drawing::View::Top,
        entities: Vec::new(),
        notes: Vec::new(),
        extent: (0.0, 0.0),
        dxf_dimensions: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(d: &Drawing) -> Vec<((f64, f64), (f64, f64))> {
        d.entities
            .iter()
            .filter_map(|(_, e)| match e {
                Entity::Line(a, b) => Some((*a, *b)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_sign_of_a_weld_stays_on_its_side_and_has_its_word() {
        for (k, kind) in Weld::ALL.into_iter().enumerate() {
            assert_eq!(Weld::parse(kind.name()), Some(kind), "{k}");
            for other in [false, true] {
                let mut parts = Vec::new();
                sign(
                    &mut parts,
                    kind,
                    0.0,
                    0.0,
                    if other { 1.0 } else { -1.0 },
                    1.0,
                );
                assert!(!parts.is_empty(), "{}", kind.name());
                for (_, e) in &parts {
                    let ys: Vec<f64> = match *e {
                        Entity::Line(a, b) => vec![a.1, b.1],
                        Entity::Circle(c, r) => vec![c.1 - r, c.1 + r],
                        Entity::Arc(c, r, a0, a1) => [a0, (a0 + a1) / 2.0, a1]
                            .iter()
                            .map(|a| c.1 + r * a.to_radians().sin())
                            .collect(),
                    };
                    for y in ys {
                        let y = if other { y } else { -y };
                        assert!((-1.0e-9..=1.0 + 1.0e-9).contains(&y), "{} {y}", kind.name());
                    }
                }
            }
        }
        assert_eq!(Weld::parse("J"), Some(Weld::J));
        assert_eq!(Weld::parse("x"), None);
    }

    #[test]
    fn a_contour_sits_past_the_sign_and_bulges_the_way_it_is_named() {
        for side in [-1.0, 1.0] {
            for contour in Contour::ALL {
                assert_eq!(Contour::parse(contour.name()), Some(contour));
                let mut parts = Vec::new();
                contour_of(&mut parts, contour, 0.0, 0.0, side, 1.0);
                let ys: Vec<f64> = match parts[0].1 {
                    Entity::Line(a, b) => vec![a.1, (a.1 + b.1) / 2.0, b.1],
                    Entity::Arc(c, r, a0, a1) => [a0, (a0 + a1) / 2.0, a1]
                        .iter()
                        .map(|a| c.1 + r * a.to_radians().sin())
                        .collect(),
                    _ => panic!("a line or an arc"),
                };
                let ys: Vec<f64> = ys.iter().map(|y| y * side).collect();
                let (ends, middle) = ((ys[0] + ys[2]) / 2.0, ys[1]);
                assert!((ys[0] - ys[2]).abs() < 1.0e-9 && ys.iter().all(|y| *y > 1.0));
                match contour {
                    Contour::Flush => assert!((middle - ends).abs() < 1.0e-9),
                    Contour::Convex => assert!((middle - ends - 0.25).abs() < 1.0e-9),
                    Contour::Concave => assert!((ends - middle - 0.25).abs() < 1.0e-9),
                }
            }
        }
    }

    #[test]
    fn both_sides_and_a_tail_and_the_marks_of_a_roughness() {
        let weld = |marks: &Marks| {
            let mut d = blank();
            d.add_weld_symbol_with(
                (0.0, 0.0),
                (10.0, 8.0),
                Weld::V,
                false,
                "4",
                false,
                false,
                marks,
                2.5,
            )
            .unwrap();
            d
        };
        let one = weld(&Marks::default());
        let both = weld(&Marks {
            both: true,
            ..Marks::default()
        });
        assert_eq!(both.entities.len(), one.entities.len() + 2);
        assert_eq!(both.notes.len(), 2);
        let tail = weld(&Marks {
            tail: "111".into(),
            ..Marks::default()
        });
        assert_eq!(tail.entities.len(), one.entities.len() + 2);
        assert!(tail.notes.iter().any(|n| n.text == "111"));
        for lay in Lay::ALL {
            assert_eq!(Lay::parse(lay.name()), Some(lay));
            let mut d = blank();
            let marks = Marks {
                lay: Some(lay),
                around: true,
                allowance: "0.5".into(),
                ..Marks::default()
            };
            d.add_roughness_symbol_with((0.0, 0.0), Machining::Any, "Ra 1.6", &marks, 2.5)
                .unwrap();
            // the V and the bar, the circle, and two strokes or a letter
            let letters = matches!(
                lay,
                Lay::Multi | Lay::Circular | Lay::Radial | Lay::Particulate
            );
            assert_eq!(
                d.entities.len(),
                if letters { 4 } else { 6 },
                "{}",
                lay.name()
            );
            assert_eq!(d.notes.len(), if letters { 3 } else { 2 });
        }
        // the marks of one kind of symbol are refused on the other
        let weld_mark = Marks {
            both: true,
            ..Marks::default()
        };
        assert!(blank()
            .add_roughness_symbol_with((0.0, 0.0), Machining::Any, "", &weld_mark, 2.5)
            .is_err());
        let rough_mark = Marks {
            around: true,
            ..Marks::default()
        };
        assert!(blank()
            .add_weld_symbol_with(
                (0.0, 0.0),
                (10.0, 8.0),
                Weld::V,
                false,
                "",
                false,
                false,
                &rough_mark,
                2.5
            )
            .is_err());
    }

    fn angle(a: (f64, f64), b: (f64, f64)) -> f64 {
        (b.1 - a.1).atan2(b.0 - a.0).to_degrees()
    }

    #[test]
    fn the_basic_symbol_is_a_v_of_sixty_degrees_with_a_bar_and_its_text() {
        let mut d = blank();
        d.add_roughness_symbol((10.0, 5.0), Machining::Any, "Ra 1.6", 2.5)
            .unwrap();
        let l = lines(&d);
        assert_eq!(l.len(), 3);
        // the two legs leave the point of the V at 120 and 60 degrees: sixty between them
        let (a, b) = (angle(l[0].0, l[0].1), angle(l[1].0, l[1].1));
        assert!(
            (a - 120.0).abs() < 1.0e-9 && (b - 60.0).abs() < 1.0e-9,
            "{a} {b}"
        );
        // the long leg is twice the short one
        let len = |s: ((f64, f64), (f64, f64))| (s.1 .0 - s.0 .0).hypot(s.1 .1 - s.0 .1);
        assert!((len(l[1]) / len(l[0]) - 2.0).abs() < 1.0e-9);
        // the bar runs to the right from the end of the long leg and the text stands over it
        assert_eq!(l[2].0, l[1].1);
        assert!(l[2].1 .0 > l[2].0 .0 && l[2].1 .1 == l[2].0 .1);
        assert_eq!(d.notes.len(), 1);
        assert_eq!(d.notes[0].text, "Ra 1.6");
        assert!(d.notes[0].at.1 > l[2].0 .1);
    }

    #[test]
    fn the_symbol_that_asks_for_removal_is_a_closed_triangle_and_the_other_has_a_circle() {
        let mut d = blank();
        d.add_roughness_symbol((0.0, 0.0), Machining::Required, "Ra 3.2", 2.5)
            .unwrap();
        let l = lines(&d);
        assert_eq!(l.len(), 4);
        // the triangle: both legs rise by the same height and the bar joins them
        assert!((l[0].1 .1 - l[1].1 .1).abs() < 1.0e-12);
        assert_eq!(l[2].0, l[0].1);
        assert_eq!(l[2].1, l[1].1);
        let mut c = blank();
        c.add_roughness_symbol((0.0, 0.0), Machining::Prohibited, "", 2.5)
            .unwrap();
        assert!(c
            .entities
            .iter()
            .any(|(_, e)| matches!(e, Entity::Circle(..))));
        assert!(c.notes.is_empty());
    }

    #[test]
    fn a_weld_has_an_arrow_a_reference_line_a_sign_and_its_size() {
        for (kind, extra) in [
            (Weld::Fillet, 2),
            (Weld::Square, 2),
            (Weld::V, 2),
            (Weld::U, 3),
        ] {
            let mut d = blank();
            d.add_weld_symbol((0.0, 0.0), (10.0, 8.0), kind, false, "5", false, false, 2.5)
                .unwrap();
            // arrow line, reference line, two strokes of the head and the sign
            assert_eq!(d.entities.len(), 2 + 2 + extra, "{kind:?}");
            assert_eq!(d.notes.len(), 1);
        }
        // the sign is under the line on the side of the arrow and over it on the other side
        let mut under = blank();
        under
            .add_weld_symbol(
                (0.0, 0.0),
                (10.0, 8.0),
                Weld::Fillet,
                false,
                "",
                false,
                false,
                2.5,
            )
            .unwrap();
        let mut over = blank();
        over.add_weld_symbol(
            (0.0, 0.0),
            (10.0, 8.0),
            Weld::Fillet,
            true,
            "",
            false,
            false,
            2.5,
        )
        .unwrap();
        // the lines of the reference line and the sign (the arrow line is to the left of x = 10)
        let ys = |d: &Drawing| -> Vec<f64> {
            lines(d)
                .iter()
                .filter(|l| l.0 .0 >= 10.0 - 1.0e-9 && l.1 .0 >= 10.0 - 1.0e-9)
                .flat_map(|l| [l.0 .1, l.1 .1])
                .collect()
        };
        let (u, o) = (ys(&under), ys(&over));
        assert!(u.iter().cloned().fold(f64::MAX, f64::min) < 8.0 - 2.0);
        assert!(u.iter().cloned().fold(f64::MIN, f64::max) <= 8.0 + 1.0e-12);
        assert!(o.iter().cloned().fold(f64::MIN, f64::max) > 8.0 + 2.0);
        assert!(o.iter().cloned().fold(f64::MAX, f64::min) >= 8.0 - 1.0e-12);
    }

    #[test]
    fn a_weld_all_round_and_on_the_site_has_a_circle_and_a_flag() {
        let mut d = blank();
        d.add_weld_symbol(
            (0.0, 0.0),
            (10.0, 8.0),
            Weld::V,
            false,
            "3",
            true,
            true,
            2.5,
        )
        .unwrap();
        assert_eq!(
            d.entities
                .iter()
                .filter(|(_, e)| matches!(e, Entity::Circle(..)))
                .count(),
            1
        );
        assert_eq!(lines(&d).len(), 4 + 2 + 3);
    }

    #[test]
    fn what_is_not_valid_is_refused_and_leaves_the_drawing_as_it_was() {
        let mut d = blank();
        assert!(d
            .add_roughness_symbol((0.0, 0.0), Machining::Any, "", 0.0)
            .is_err());
        assert!(d
            .add_roughness_symbol((f64::NAN, 0.0), Machining::Any, "", 2.5)
            .is_err());
        assert!(d
            .add_weld_symbol(
                (0.0, 0.0),
                (0.5, 0.0),
                Weld::V,
                false,
                "",
                false,
                false,
                2.5
            )
            .is_err());
        assert!(d
            .add_weld_symbol(
                (0.0, 0.0),
                (10.0, 0.0),
                Weld::V,
                false,
                "",
                false,
                false,
                100.0
            )
            .is_err());
        assert!(d.entities.is_empty() && d.notes.is_empty());
        assert_eq!(Machining::parse("Required"), Some(Machining::Required));
        assert_eq!(Machining::parse("x"), None);
        assert_eq!(Weld::parse("U"), Some(Weld::U));
        assert_eq!(Weld::parse("w"), None);
    }

    #[test]
    fn the_symbols_are_written_in_the_dxf_file() {
        let mut d = blank();
        d.add_roughness_symbol((0.0, 0.0), Machining::Any, "Ra 1.6", 2.5)
            .unwrap();
        let dxf = d.to_dxf();
        assert!(dxf.contains("LINE") && dxf.contains("CONTORNO"));
    }
}
