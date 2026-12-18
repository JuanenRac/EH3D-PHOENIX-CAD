// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/cjkfont.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The Japanese and Chinese font of the PDF sheets, cut down to the characters of each sheet.
//!
//! The program carries two small TrueType fonts (a subset of Noto Sans CJK under the SIL Open Font
//! License 1.1, made by `tools/make_cjk_subset.py`; the licence is in `docs/THIRD_PARTY_NOTICES`).
//! This module reads one of them (the table directory, the character map of format 12, the
//! advance widths and the outlines by glyph) and writes a smaller font that holds the outlines of
//! the glyphs a sheet uses and nothing else, with the same numbers for the glyphs (so the text of
//! the page can name a glyph by its number and the widths stay as they were). It is written with
//! no outside library: a font that is not what the reader expects (a table out of the file, a
//! glyph out of the table of outlines) is refused, not read past its end.

use std::collections::BTreeSet;

/// The two fonts the program carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    /// The Japanese forms of the characters.
    Jp,
    /// The simplified Chinese forms of the characters.
    Sc,
}

static JP: &[u8] = include_bytes!("../fonts/NotoSansCJKjp-subset.ttf");
static SC: &[u8] = include_bytes!("../fonts/NotoSansCJKsc-subset.ttf");

impl Face {
    /// The face for the sheet of a language, none for the languages the standard fonts write.
    pub fn of(lang: crate::lang::Lang) -> Option<Face> {
        match lang {
            crate::lang::Lang::Ja => Some(Face::Jp),
            crate::lang::Lang::Zh => Some(Face::Sc),
            _ => None,
        }
    }

    /// The name of the font as the PDF names it.
    pub fn base_name(self) -> &'static str {
        match self {
            Face::Jp => "NotoSansCJKjp-Regular",
            Face::Sc => "NotoSansCJKsc-Regular",
        }
    }

    /// The font of the face, read.
    pub fn font(self) -> Font<'static> {
        Font::parse(match self {
            Face::Jp => JP,
            Face::Sc => SC,
        })
        .expect("the font that ships with the program is well formed")
    }
}

/// A font read from its bytes.
#[derive(Debug, Clone)]
pub struct Font<'a> {
    data: &'a [u8],
    glyphs: usize,
    units: u16,
    long_loca: bool,
    h_metrics: usize,
    hmtx: (usize, usize),
    loca: (usize, usize),
    glyf: (usize, usize),
    head: (usize, usize),
    hhea: (usize, usize),
    maxp: (usize, usize),
    groups: Vec<(u32, u32, u32)>,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        d.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        d.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// The sum of the 32-bit words of a table padded with zeros: the checksum of the font file format.
fn checksum(d: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in d.chunks(4) {
        let mut w = [0u8; 4];
        w[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(w));
    }
    sum
}

impl<'a> Font<'a> {
    /// Reads the font. `None` when it is not a TrueType font with the tables a sheet needs.
    pub fn parse(data: &'a [u8]) -> Option<Font<'a>> {
        if u32_at(data, 0)? != 0x0001_0000 {
            return None;
        }
        let count = usize::from(u16_at(data, 4)?);
        let mut found: Vec<([u8; 4], usize, usize)> = Vec::new();
        for i in 0..count {
            let r = 12 + 16 * i;
            let tag: [u8; 4] = data.get(r..r + 4)?.try_into().ok()?;
            let off = u32_at(data, r + 8)? as usize;
            let len = u32_at(data, r + 12)? as usize;
            data.get(off..off.checked_add(len)?)?;
            found.push((tag, off, len));
        }
        let table = |tag: &[u8; 4]| found.iter().find(|t| &t.0 == tag).map(|t| (t.1, t.2));
        let (head, hhea, maxp) = (table(b"head")?, table(b"hhea")?, table(b"maxp")?);
        let (hmtx, loca, glyf, cmap) = (
            table(b"hmtx")?,
            table(b"loca")?,
            table(b"glyf")?,
            table(b"cmap")?,
        );
        if head.1 < 54 || hhea.1 < 36 || maxp.1 < 6 {
            return None;
        }
        let units = u16_at(data, head.0 + 18)?;
        let long_loca = u16_at(data, head.0 + 50)? != 0;
        let glyphs = usize::from(u16_at(data, maxp.0 + 4)?);
        let h_metrics = usize::from(u16_at(data, hhea.0 + 34)?);
        if units == 0 || glyphs == 0 || h_metrics == 0 || h_metrics > glyphs {
            return None;
        }
        if hmtx.1 < h_metrics * 4 + (glyphs - h_metrics) * 2 {
            return None;
        }
        if loca.1 < (glyphs + 1) * if long_loca { 4 } else { 2 } {
            return None;
        }
        // the character map of format 12
        let tables = usize::from(u16_at(data, cmap.0 + 2)?);
        let mut groups = Vec::new();
        for i in 0..tables {
            let r = cmap.0 + 4 + 8 * i;
            let sub = cmap.0 + u32_at(data, r + 4)? as usize;
            if u16_at(data, sub)? != 12 {
                continue;
            }
            let n = u32_at(data, sub + 12)? as usize;
            if n > 1 << 20 {
                return None;
            }
            for g in 0..n {
                let at = sub + 16 + 12 * g;
                groups.push((
                    u32_at(data, at)?,
                    u32_at(data, at + 4)?,
                    u32_at(data, at + 8)?,
                ));
            }
            break;
        }
        if groups.is_empty() {
            return None;
        }
        let font = Font {
            data,
            glyphs,
            units,
            long_loca,
            h_metrics,
            hmtx,
            loca,
            glyf,
            head,
            hhea,
            maxp,
            groups,
        };
        // every glyph lies inside the table of outlines, in order
        let mut last = 0;
        for g in 0..=glyphs {
            let o = font.loca_at(g)?;
            if o < last || o > glyf.1 {
                return None;
            }
            last = o;
        }
        Some(font)
    }

    fn loca_at(&self, g: usize) -> Option<usize> {
        if self.long_loca {
            Some(u32_at(self.data, self.loca.0 + 4 * g)? as usize)
        } else {
            Some(usize::from(u16_at(self.data, self.loca.0 + 2 * g)?) * 2)
        }
    }

    /// The number of glyphs.
    pub fn glyphs(&self) -> usize {
        self.glyphs
    }

    /// The glyph of a character, `None` when the font has none.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let code = c as u32;
        let i = self.groups.partition_point(|g| g.1 < code);
        let (lo, hi, first) = *self.groups.get(i)?;
        if code < lo || code > hi {
            return None;
        }
        let g = first.checked_add(code - lo)?;
        (usize::try_from(g).ok()? < self.glyphs && g != 0).then_some(g as u16)
    }

    /// The advance of a glyph in thousandths of the size of the text.
    pub fn advance_milli(&self, glyph: u16) -> u32 {
        let g = usize::from(glyph).min(self.glyphs - 1);
        let m = g.min(self.h_metrics - 1);
        let units = u16_at(self.data, self.hmtx.0 + 4 * m).unwrap_or(0);
        (u32::from(units) * 1000 + u32::from(self.units) / 2) / u32::from(self.units)
    }

    /// A font with the outlines of `keep` (and of glyph 0) only; the numbers of the glyphs, the
    /// widths and the units are the ones of this font. `None` when a glyph is composed of others
    /// (the fonts of the program have none) or a number is out of the font.
    pub fn subset(&self, keep: &BTreeSet<u16>) -> Option<Vec<u8>> {
        let mut wanted: BTreeSet<usize> = keep.iter().map(|g| usize::from(*g)).collect();
        wanted.insert(0);
        let mut glyf = Vec::new();
        let mut loca: Vec<u8> = Vec::with_capacity((self.glyphs + 1) * 4);
        for g in 0..self.glyphs {
            loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
            if wanted.contains(&g) {
                let (a, b) = (self.loca_at(g)?, self.loca_at(g + 1)?);
                let outline = self.data.get(self.glyf.0 + a..self.glyf.0 + b)?;
                if outline.len() >= 2 && i16::from_be_bytes([outline[0], outline[1]]) < 0 {
                    return None;
                }
                glyf.extend_from_slice(outline);
                while !glyf.len().is_multiple_of(4) {
                    glyf.push(0);
                }
            }
        }
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        let slice = |t: (usize, usize)| self.data.get(t.0..t.0 + t.1).map(<[u8]>::to_vec);
        let mut head = slice(self.head)?;
        head[8..12].copy_from_slice(&[0; 4]);
        head[50..52].copy_from_slice(&1u16.to_be_bytes());
        let tables: Vec<([u8; 4], Vec<u8>)> = vec![
            (*b"glyf", glyf),
            (*b"head", head),
            (*b"hhea", slice(self.hhea)?),
            (*b"hmtx", slice(self.hmtx)?),
            (*b"loca", loca),
            (*b"maxp", slice(self.maxp)?),
        ];
        let n = tables.len();
        let mut out = vec![0, 1, 0, 0];
        out.extend_from_slice(&(n as u16).to_be_bytes());
        let mut pow = 1usize;
        let mut log = 0u16;
        while pow * 2 <= n {
            pow *= 2;
            log += 1;
        }
        out.extend_from_slice(&((pow * 16) as u16).to_be_bytes());
        out.extend_from_slice(&log.to_be_bytes());
        out.extend_from_slice(&((n * 16 - pow * 16) as u16).to_be_bytes());
        let mut offset = 12 + 16 * n;
        let mut body: Vec<u8> = Vec::new();
        let mut head_at = 0;
        for (tag, data) in &tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&checksum(data).to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            if tag == b"head" {
                head_at = offset;
            }
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
            offset = 12 + 16 * n + body.len();
        }
        out.extend_from_slice(&body);
        let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_fonts_are_read_and_map_the_characters_of_their_language() {
        for face in [Face::Jp, Face::Sc] {
            let f = face.font();
            assert!(f.glyphs() > 1000, "{face:?}");
            for c in ['A', 'z', '0', ' ', '日', '本', '图', '寸'] {
                assert!(f.glyph(c).is_some(), "{face:?} {c}");
            }
            assert!(f.glyph('\u{1F600}').is_none());
            // the full-width characters are as wide as they are tall, the Latin ones narrower
            let wide = f.advance_milli(f.glyph('日').unwrap());
            let narrow = f.advance_milli(f.glyph('i').unwrap());
            assert!((950..=1050).contains(&wide), "{wide}");
            assert!(narrow < 400, "{narrow}");
        }
        assert!(Face::Jp.font().glyph('あ').is_some());
        assert!(Face::Jp.font().glyph('ア').is_some());
    }

    #[test]
    fn a_subset_keeps_the_numbers_and_the_widths_and_drops_the_other_outlines() {
        let f = Face::Jp.font();
        let keep: BTreeSet<u16> = "日本語寸法".chars().filter_map(|c| f.glyph(c)).collect();
        assert_eq!(keep.len(), 5);
        let small = f.subset(&keep).unwrap();
        assert!(small.len() < 40_000, "{}", small.len());
        // the file is a font again, with the same glyphs and the same widths
        assert_eq!(checksum(&small), 0xB1B0_AFBA);
        // the glyph and loca tables are consistent: the kept glyphs have an outline, the others none
        let table_of = |tag: &[u8; 4]| -> (usize, usize) {
            let n = usize::from(u16_at(&small, 4).unwrap());
            (0..n)
                .map(|i| 12 + 16 * i)
                .find(|r| &small[*r..*r + 4] == tag)
                .map(|r| {
                    (
                        u32_at(&small, r + 8).unwrap() as usize,
                        u32_at(&small, r + 12).unwrap() as usize,
                    )
                })
                .unwrap()
        };
        let loca = table_of(b"loca");
        let size = |g: usize| {
            u32_at(&small, loca.0 + 4 * (g + 1)).unwrap() - u32_at(&small, loca.0 + 4 * g).unwrap()
        };
        for g in &keep {
            assert!(size(usize::from(*g)) > 0);
        }
        let other = (1..f.glyphs() as u16).find(|g| !keep.contains(g)).unwrap();
        assert_eq!(size(usize::from(other)), 0);
        // a font that is cut off is refused and does not panic
        for cut in [0, 5, 12, 100, small.len() / 2] {
            let _ = Font::parse(&small[..cut]);
        }
        assert!(Font::parse(&JP[..JP.len() / 2]).is_none());
    }
}
