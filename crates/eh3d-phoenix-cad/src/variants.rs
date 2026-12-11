// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/variants.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The variants of a project: named sets of values of its variables (a small, a medium and a large
//! box of the same recipe), kept in the project file in the optional domain [`VARIANTS_DOMAIN`].
//!
//! A variant holds a value for some of the variables of the project; the variables it does not name
//! keep the value they have. It can also switch steps of the recipe off or on (a small box without
//! the fins, say), by the keys of [`crate::mechanical::step_keys`]; the steps it does not name
//! stay as they are. Applying a variant writes its values into the sheet of variables, so
//! every parameter, step and dimension that follows a variable follows the variant. A variant that
//! names a variable the project no longer has is kept and is refused with `PHOENIX-CAD-014` when it
//! is applied.
//!
//! The text is one canonical form: the header `PHOENIX-CAD-VARIANTS 1` and then, for each variant in
//! the order of the names, a line `variant NAME` followed by one line `set VARIABLE NANOMETRES` for
//! each value, in the order of the variables. When a variant switches a step, the header is
//! `PHOENIX-CAD-VARIANTS 2` and its lines `off KEY` and `on KEY` follow its values, in the order of
//! the keys; without any, version 1 is written, which older programs read.
//!
//! A variant can also give a value to a variable that holds a number or an angle. Those values are
//! **not** in the domain above: version 3 of its text, which the first versions that held numbers
//! wrote, is refused by every program that does not know it, and the project is then read-only
//! there. They are in a second optional domain, [`SCALARS_DOMAIN`], whose text is the header
//! `PHOENIX-CAD-VARIANT-SCALARS 1` and then, for each variant that holds one, in the order of the
//! names, the line `variant NAME ANCHOR` and its lines `number VARIABLE BILLIONTHS` and
//! `angle VARIABLE NANODEGREES` in the order of the variables. The domain [`VARIANTS_DOMAIN`] keeps
//! its lengths and its steps in versions 1 and 2, as an older program writes them, so an older
//! program edits them and keeps the other domain as it found it. The anchor is `-` for a variant
//! that holds nothing but numbers and angles (such a variant has no text in the first domain,
//! which does not allow a variant with nothing in it), or else sixteen lower-case hexadecimal
//! digits: a fingerprint of the text of the variant in the first domain (the lines of its lengths
//! and its steps) as this program writes it. It is how a change made by an older program is told:
//! the entry of a variant whose fingerprint is not the one of its text now is still applied, but
//! the variant is reported as edited by an older program; the entry of a variant that has no text
//! any more (an older program took it away) is dropped and reported, and it is gone the next time
//! the variants are written. A value must be of the kind the variable holds, or applying the
//! variant is refused with `PHOENIX-CAD-024`. A domain that is not well formed, repeats a name,
//! has a variant with nothing in it or is over the limits of the settings (`[variants]`) is
//! refused with `PHOENIX-CAD-018`. A program that does not know a domain keeps it as it is.
//!
//! Version 3 of the first domain is still read, because the files of the versions that wrote it
//! exist. When the second domain is there too (an older program saved version 3 over a project
//! that had it), both are read and the value of the first wins for a variable that is in both;
//! the next write puts everything in the two domains above.

use std::collections::BTreeMap;

use crate::project::Document;
use crate::vars::{check_name, VarValue, Variables};
use crate::{CadError, Length};

/// The name of the domain that holds the variants of a project.
pub const VARIANTS_DOMAIN: &str = "variants";

/// The name of the optional domain that holds the numbers and angles that variants give to
/// variables, apart from [`VARIANTS_DOMAIN`] so that older programs keep reading and editing that
/// one.
pub const SCALARS_DOMAIN: &str = "variants-scalars";

const HEADER: &str = "PHOENIX-CAD-VARIANTS 1";
const HEADER_STEPS: &str = "PHOENIX-CAD-VARIANTS 2";
/// Version 3 is only read (the files of the versions that wrote it), never written.
const HEADER_SCALARS: &str = "PHOENIX-CAD-VARIANTS 3";
const SCALARS_HEADER: &str = "PHOENIX-CAD-VARIANT-SCALARS 1";
const MAX_KEY_LEN: usize = 128;
/// The longest line of the domain of the scalars (a name is at most 64 bytes and a number 20).
const MAX_SCALARS_LINE: usize = 512;

/// The fingerprint of the text of a variant: FNV-1a of 64 bits in sixteen lower-case digits. It
/// tells a change, it does not keep anything secret.
fn anchor_of(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn is_anchor(word: &str) -> bool {
    word.len() == 16
        && word
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// What reading the variants found that the person should look at: the changes that a program
/// that does not know the second domain can make to a project that has it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VariantNotes {
    /// The variants whose lengths or steps were changed by an older program since the numbers and
    /// angles were written. They are applied as they are read; look at them.
    pub edited: Vec<String>,
    /// The variants whose numbers and angles were left without a variant because an older program
    /// took it away. They are not read, and the next write takes them out of the file.
    pub dropped: Vec<String>,
}

impl VariantNotes {
    /// Whether there is nothing to look at.
    pub fn is_empty(&self) -> bool {
        self.edited.is_empty() && self.dropped.is_empty()
    }
}

fn check_key(key: &str) -> Result<(), CadError> {
    let ok = !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '@'));
    if ok {
        Ok(())
    } else {
        Err(CadError::InvalidName(key.to_string()))
    }
}

/// The limits of the variants (`[variants]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantLimits {
    /// The most variants of a project.
    pub max_count: usize,
    /// The most values of one variant, and the most steps one switches.
    pub max_values: usize,
}

impl VariantLimits {
    /// The most that either limit can be set to.
    pub const CAP: u32 = 10_000;

    /// Limits checked against the cap: each one is from 1 to [`VariantLimits::CAP`].
    pub fn new(max_count: u32, max_values: u32) -> Result<VariantLimits, CadError> {
        let check = |key: &str, value: u32| {
            if value == 0 || value > Self::CAP {
                Err(CadError::Config(format!(
                    "variants.{key} must be from 1 to {}",
                    Self::CAP
                )))
            } else {
                Ok(value as usize)
            }
        };
        Ok(VariantLimits {
            max_count: check("max_count", max_count)?,
            max_values: check("max_values", max_values)?,
        })
    }
}

/// The variants of a project, by name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VariantSet {
    list: BTreeMap<String, BTreeMap<String, VarValue>>,
    /// The steps that variants switch: by variant and then by key, true for off. A variant that
    /// switches none has no entry.
    steps: BTreeMap<String, BTreeMap<String, bool>>,
}

impl VariantSet {
    /// Whether there is no variant.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// How many variants there are.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// The names of the variants in order.
    pub fn names(&self) -> Vec<&str> {
        self.list.keys().map(String::as_str).collect()
    }

    /// The values of a variant, by variable. An unknown name is refused with `PHOENIX-CAD-014`.
    pub fn values(&self, name: &str) -> Result<&BTreeMap<String, VarValue>, CadError> {
        self.list
            .get(name)
            .ok_or_else(|| CadError::UnknownName(name.to_string()))
    }

    /// Keeps a variant under a name, replacing the one of that name. The name and the names of the
    /// variables are plain words, a number is in its range, there is at least one value, and the
    /// limits hold; otherwise nothing changes.
    pub fn put(
        &mut self,
        name: &str,
        values: BTreeMap<String, VarValue>,
        limits: &VariantLimits,
    ) -> Result<(), CadError> {
        check_name(name)?;
        for (variable, value) in &values {
            check_name(variable)?;
            if let VarValue::Number(n) = value {
                VarValue::number(*n)?;
            }
        }
        if (values.is_empty() && !self.steps.contains_key(name)) || values.len() > limits.max_values
        {
            return Err(CadError::ValueOutOfRange("values of the variant"));
        }
        if !self.list.contains_key(name) && self.list.len() >= limits.max_count {
            return Err(CadError::ValueOutOfRange("variants"));
        }
        self.list.insert(name.to_string(), values);
        Ok(())
    }

    /// The steps that a variant switches, by key: true for off, false for on.
    pub fn steps_of(&self, name: &str) -> impl Iterator<Item = (&String, &bool)> {
        self.steps.get(name).into_iter().flatten()
    }

    /// Says what a variant does with the step `key`: off, on or (`None`) nothing. A variant that
    /// does not exist is made when it is given something to hold. A change that would leave a
    /// variant with nothing in it, or go over the limits, is refused and nothing changes.
    pub fn set_step(
        &mut self,
        name: &str,
        key: &str,
        off: Option<bool>,
        limits: &VariantLimits,
    ) -> Result<(), CadError> {
        check_name(name)?;
        check_key(key)?;
        let known = self.list.contains_key(name);
        let mut steps = self.steps.get(name).cloned().unwrap_or_default();
        match off {
            Some(off) => {
                steps.insert(key.to_string(), off);
            }
            None => {
                if steps.remove(key).is_none() {
                    return Err(CadError::UnknownName(key.to_string()));
                }
            }
        }
        if steps.len() > limits.max_values {
            return Err(CadError::ValueOutOfRange("steps of the variant"));
        }
        if !known && self.list.len() >= limits.max_count {
            return Err(CadError::ValueOutOfRange("variants"));
        }
        if steps.is_empty() && self.list.get(name).is_none_or(BTreeMap::is_empty) {
            return Err(CadError::ValueOutOfRange("values of the variant"));
        }
        self.list.entry(name.to_string()).or_default();
        if steps.is_empty() {
            self.steps.remove(name);
        } else {
            self.steps.insert(name.to_string(), steps);
        }
        Ok(())
    }

    /// Takes a variant away. An unknown name is refused with `PHOENIX-CAD-014`.
    pub fn remove(&mut self, name: &str) -> Result<(), CadError> {
        self.list
            .remove(name)
            .map(|_| {
                self.steps.remove(name);
            })
            .ok_or_else(|| CadError::UnknownName(name.to_string()))
    }

    /// The variables of the project with the values of a variant written over them. A variable that
    /// the project does not have is refused with `PHOENIX-CAD-014`, and a value of another kind
    /// than the variable holds (an angle for a length, say) with `PHOENIX-CAD-024`.
    pub fn variables_for(&self, name: &str, base: &Variables) -> Result<Variables, CadError> {
        let mut out = base.clone();
        for (variable, value) in self.values(name)? {
            let held = base.require_value(variable)?;
            if held.kind() != value.kind() {
                return Err(CadError::ExprEval {
                    pos: 0,
                    why: format!(
                        "the variable {variable} holds a {} and the variant gives it a {}",
                        held.kind().name(),
                        value.kind().name()
                    ),
                });
            }
            out.set_value(variable, *value)?;
        }
        Ok(out)
    }

    /// Whether some variant gives a value to a variable that holds a number or an angle.
    pub fn has_scalars(&self) -> bool {
        self.list
            .values()
            .flat_map(BTreeMap::values)
            .any(|v| !matches!(v, VarValue::Length(_)))
    }

    /// The text of one variant in the domain of the lengths and the steps: its line, its lengths
    /// and its steps. Nothing when it holds neither a length nor a step (a variant of numbers and
    /// angles only), which that domain does not allow.
    fn block(&self, name: &str) -> Option<String> {
        let values = self.list.get(name)?;
        let mut lines = String::new();
        for (variable, value) in values {
            if let VarValue::Length(length) = value {
                lines.push_str(&format!("set {variable} {}\n", length.get()));
            }
        }
        for (key, off) in self.steps_of(name) {
            let word = if *off { "off" } else { "on" };
            lines.push_str(&format!("{word} {key}\n"));
        }
        if lines.is_empty() {
            None
        } else {
            Some(format!("variant {name}\n{lines}"))
        }
    }

    /// The text of the domain [`VARIANTS_DOMAIN`]: the lengths and the steps, in version 1 or 2
    /// (never 3), which older programs read and write. Nothing when no variant holds either.
    pub fn lengths_bytes(&self) -> Option<Vec<u8>> {
        let blocks: Vec<String> = self.list.keys().filter_map(|n| self.block(n)).collect();
        if blocks.is_empty() {
            return None;
        }
        let header = if self.steps.is_empty() {
            HEADER
        } else {
            HEADER_STEPS
        };
        let mut out = format!("{header}\n");
        for block in &blocks {
            out.push_str(block);
        }
        Some(out.into_bytes())
    }

    /// The text of the domain [`SCALARS_DOMAIN`]: the numbers and the angles, each variant with
    /// the fingerprint of its text in the other domain. Nothing when no variant holds one.
    pub fn scalars_bytes(&self) -> Option<Vec<u8>> {
        let mut out = format!("{SCALARS_HEADER}\n");
        let mut any = false;
        for (name, values) in &self.list {
            let lines: String = values
                .iter()
                .filter_map(|(variable, value)| match value {
                    VarValue::Length(_) => None,
                    VarValue::Number(n) => Some(format!("number {variable} {n}\n")),
                    VarValue::Angle(angle) => Some(format!("angle {variable} {}\n", angle.get())),
                })
                .collect();
            if lines.is_empty() {
                continue;
            }
            let anchor = self
                .block(name)
                .map_or_else(|| "-".to_string(), |text| anchor_of(&text));
            out.push_str(&format!("variant {name} {anchor}\n{lines}"));
            any = true;
        }
        any.then(|| out.into_bytes())
    }

    /// Adds to the variants read from [`VARIANTS_DOMAIN`] the numbers and angles of the text of
    /// [`SCALARS_DOMAIN`], under the limits, and says what an older program changed meanwhile.
    pub fn with_scalars(
        mut self,
        bytes: &[u8],
        limits: &VariantLimits,
    ) -> Result<(VariantSet, VariantNotes), CadError> {
        let bad = |why: &str| CadError::Format(format!("variant scalars: {why}"));
        let text = std::str::from_utf8(bytes).map_err(|_| bad("not text"))?;
        let mut lines = text.lines();
        if lines.next() != Some(SCALARS_HEADER) {
            return Err(bad("no header of this version"));
        }
        type Found = (String, String, BTreeMap<String, VarValue>);
        let mut entries: Vec<Found> = Vec::new();
        for line in lines {
            if line.len() > MAX_SCALARS_LINE {
                return Err(bad("a line is too long"));
            }
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["variant", name, anchor] => {
                    check_name(name).map_err(|_| bad("the name of a variant is not valid"))?;
                    if *anchor != "-" && !is_anchor(anchor) {
                        return Err(bad("the anchor of a variant is not valid"));
                    }
                    if entries
                        .last()
                        .is_some_and(|(last, _, _)| last.as_str() >= *name)
                    {
                        return Err(bad("the variants are not in the order of their names"));
                    }
                    if entries.len() >= limits.max_count {
                        return Err(bad("too many variants"));
                    }
                    entries.push(((*name).to_string(), (*anchor).to_string(), BTreeMap::new()));
                }
                [word @ ("number" | "angle"), variable, value] => {
                    let Some((_, _, values)) = entries.last_mut() else {
                        return Err(bad("a value has no variant"));
                    };
                    check_name(variable).map_err(|_| bad("the name of a variable is not valid"))?;
                    // one spelling only: no plus sign, no leading zero, no minus zero
                    let raw = value
                        .parse::<i64>()
                        .ok()
                        .filter(|n| n.to_string() == **value);
                    let value = if *word == "number" {
                        raw.and_then(|n| VarValue::number(n).ok())
                            .ok_or_else(|| bad("a number is not in billionths in its range"))?
                    } else {
                        raw.and_then(|n| VarValue::angle(n).ok())
                            .ok_or_else(|| bad("an angle is not in nano-degrees in its range"))?
                    };
                    if values.len() >= limits.max_values {
                        return Err(bad("a variant has too many values"));
                    }
                    if values
                        .last_key_value()
                        .is_some_and(|(last, _)| last.as_str() >= *variable)
                    {
                        return Err(bad("the values are repeated or not in order"));
                    }
                    values.insert((*variable).to_string(), value);
                }
                _ => return Err(bad("a line is not understood")),
            }
        }
        let mut notes = VariantNotes::default();
        for (name, anchor, scalars) in entries {
            if scalars.is_empty() {
                return Err(bad("a variant has nothing in it"));
            }
            match self.block(&name) {
                Some(text) => {
                    if anchor != anchor_of(&text) {
                        notes.edited.push(name.clone());
                    }
                }
                None if self.list.contains_key(&name) => notes.edited.push(name.clone()),
                None if anchor != "-" => {
                    notes.dropped.push(name);
                    continue;
                }
                None => {}
            }
            if !self.list.contains_key(&name) && self.list.len() >= limits.max_count {
                return Err(bad("too many variants"));
            }
            let held = self.list.entry(name.clone()).or_default();
            let mut clash = false;
            for (variable, value) in scalars {
                // a value that the first domain holds already (an older program saved version 3
                // over the project) is the later one
                if let std::collections::btree_map::Entry::Vacant(slot) = held.entry(variable) {
                    slot.insert(value);
                } else {
                    clash = true;
                }
            }
            if held.len() > limits.max_values {
                return Err(bad("a variant has too many values"));
            }
            if clash && !notes.edited.contains(&name) {
                notes.edited.push(name);
            }
        }
        Ok((self, notes))
    }

    /// Reads the text of the domain under the limits.
    pub fn from_bytes(bytes: &[u8], limits: &VariantLimits) -> Result<VariantSet, CadError> {
        let bad = |why: &str| CadError::Format(format!("variants: {why}"));
        let text = std::str::from_utf8(bytes).map_err(|_| bad("not text"))?;
        let mut lines = text.lines();
        let (with_steps, with_scalars) = match lines.next() {
            Some(HEADER) => (false, false),
            Some(HEADER_STEPS) => (true, false),
            Some(HEADER_SCALARS) => (true, true),
            _ => return Err(bad("no header of this version")),
        };
        let mut set = VariantSet::default();
        type Open = (String, BTreeMap<String, VarValue>, BTreeMap<String, bool>);
        let mut open: Option<Open> = None;
        let keep = |set: &mut VariantSet, open: Option<Open>| {
            let Some((name, values, steps)) = open else {
                return Ok(());
            };
            if set.list.contains_key(&name) {
                return Err(bad("a variant is repeated"));
            }
            if !steps.is_empty() {
                set.steps.insert(name.clone(), steps);
            }
            set.put(&name, values, limits)
                .map_err(|e| bad(&format!("variant {name}: {e}")))
        };
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["variant", name] => {
                    keep(&mut set, open.take())?;
                    open = Some(((*name).to_string(), BTreeMap::new(), BTreeMap::new()));
                }
                [word @ ("set" | "number" | "angle"), variable, value]
                    if *word == "set" || with_scalars =>
                {
                    let Some((_, values, _)) = open.as_mut() else {
                        return Err(bad("a value has no variant"));
                    };
                    let raw = value.parse::<i64>().ok();
                    let value = match *word {
                        "set" => raw
                            .and_then(|nm| Length::new(nm).ok())
                            .map(VarValue::Length)
                            .ok_or_else(|| bad("a value is not a length in nanometres"))?,
                        "number" => raw
                            .and_then(|n| VarValue::number(n).ok())
                            .ok_or_else(|| bad("a number is not in billionths in its range"))?,
                        _ => raw
                            .and_then(|n| VarValue::angle(n).ok())
                            .ok_or_else(|| bad("an angle is not in nano-degrees in its range"))?,
                    };
                    if values.len() >= limits.max_values {
                        return Err(bad("a variant has too many values"));
                    }
                    if values.insert((*variable).to_string(), value).is_some() {
                        return Err(bad("a value is repeated"));
                    }
                }
                [word @ ("off" | "on"), key] if with_steps => {
                    let Some((_, _, steps)) = open.as_mut() else {
                        return Err(bad("a step has no variant"));
                    };
                    check_key(key).map_err(|_| bad("the key of a step is not valid"))?;
                    if steps.len() >= limits.max_values {
                        return Err(bad("a variant has too many steps"));
                    }
                    if steps.insert((*key).to_string(), *word == "off").is_some() {
                        return Err(bad("a step is repeated"));
                    }
                }
                _ => return Err(bad("a line is not understood")),
            }
        }
        keep(&mut set, open)?;
        Ok(set)
    }
}

impl Document {
    /// The variants of the project (none when the file has no such domain): the lengths and the
    /// steps of [`VARIANTS_DOMAIN`] and the numbers and angles of [`SCALARS_DOMAIN`].
    pub fn variants(&self, limits: &VariantLimits) -> Result<VariantSet, CadError> {
        self.variants_noted(limits).map(|(set, _)| set)
    }

    /// The variants of the project and what an older program changed in them meanwhile (see
    /// [`VariantNotes`]).
    pub fn variants_noted(
        &self,
        limits: &VariantLimits,
    ) -> Result<(VariantSet, VariantNotes), CadError> {
        let set = match self.get(VARIANTS_DOMAIN) {
            Some(domain) => VariantSet::from_bytes(&domain.data, limits)?,
            None => VariantSet::default(),
        };
        match self.get(SCALARS_DOMAIN) {
            Some(domain) => set.with_scalars(&domain.data, limits),
            None => Ok((set, VariantNotes::default())),
        }
    }

    /// Writes the variants in the optional domains [`VARIANTS_DOMAIN`] (lengths and steps, version
    /// 1 or 2) and [`SCALARS_DOMAIN`] (numbers and angles), or takes a domain away when it has
    /// nothing to hold. A domain that cannot be read (damaged, of a newer version or over the
    /// limits) is not written over: both are kept as they are, and the call is refused when there
    /// are variants to write. Either both domains are written or none.
    pub fn set_variants(
        &mut self,
        variants: &VariantSet,
        limits: &VariantLimits,
    ) -> Result<(), CadError> {
        if let Err(e) = self.variants(limits) {
            return if variants.is_empty() { Ok(()) } else { Err(e) };
        }
        let mut next = self.clone();
        let texts = [
            (VARIANTS_DOMAIN, variants.lengths_bytes()),
            (SCALARS_DOMAIN, variants.scalars_bytes()),
        ];
        for (name, bytes) in texts {
            match bytes {
                Some(data) => next.set(name, false, data)?,
                None => {
                    if next.get(name).is_some() {
                        next.remove(name)?;
                    }
                }
            }
        }
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn limits() -> VariantLimits {
        VariantLimits::new(3, 2).unwrap()
    }

    fn values(list: &[(&str, i64)]) -> BTreeMap<String, VarValue> {
        list.iter()
            .map(|(n, v)| ((*n).to_string(), VarValue::Length(mm(*v))))
            .collect()
    }

    fn scalars(set: &mut VariantSet, name: &str) {
        let mut held = BTreeMap::new();
        held.insert(
            "slope".to_string(),
            VarValue::angle(30_000_000_000).unwrap(),
        );
        held.insert(
            "turns".to_string(),
            VarValue::number(2_500_000_000).unwrap(),
        );
        held.insert("width".to_string(), VarValue::Length(mm(70)));
        set.put(name, held, &VariantLimits::new(5, 3).unwrap())
            .unwrap();
    }

    fn sample() -> VariantSet {
        let mut set = VariantSet::default();
        set.put("small", values(&[("width", 40)]), &limits())
            .unwrap();
        set.put(
            "large",
            values(&[("width", 90), ("length", 150)]),
            &limits(),
        )
        .unwrap();
        set
    }

    #[test]
    fn the_text_is_canonical_and_read_back_equal() {
        let set = sample();
        let text = String::from_utf8(set.lengths_bytes().unwrap()).unwrap();
        assert!(set.scalars_bytes().is_none());
        assert_eq!(
            text,
            "PHOENIX-CAD-VARIANTS 1\nvariant large\nset length 150000000\nset width 90000000\n\
             variant small\nset width 40000000\n"
        );
        assert_eq!(
            VariantSet::from_bytes(text.as_bytes(), &limits()).unwrap(),
            set
        );
    }

    #[test]
    fn a_variant_writes_its_values_over_the_variables_that_exist() {
        let set = sample();
        let mut base = Variables::new();
        base.set("width", mm(60)).unwrap();
        base.set("other", mm(1)).unwrap();
        let small = set.variables_for("small", &base).unwrap();
        assert_eq!(small.get("width"), Some(mm(40)));
        assert_eq!(small.get("other"), Some(mm(1)));
        // `large` names a variable that the project does not have
        let e = set.variables_for("large", &base).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-014");
        assert_eq!(
            set.variables_for("none", &base).unwrap_err().code(),
            "PHOENIX-CAD-014"
        );
    }

    #[test]
    fn names_and_limits_are_checked_and_a_refusal_changes_nothing() {
        let mut set = sample();
        let before = set.clone();
        for (name, list) in [
            ("1st", values(&[("width", 1)])),
            ("mm", values(&[("width", 1)])),
            ("ok", values(&[])),
            ("ok", values(&[("a", 1), ("b", 2), ("c", 3)])),
            ("ok", values(&[("bad name", 1)])),
        ] {
            assert!(set.put(name, list, &limits()).is_err(), "{name}");
        }
        assert_eq!(set, before);
        set.put("middle", values(&[("width", 60)]), &limits())
            .unwrap();
        let e = set
            .put("huge", values(&[("width", 200)]), &limits())
            .unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-007");
        // replacing one that exists is still allowed at the limit
        set.put("small", values(&[("width", 41)]), &limits())
            .unwrap();
        set.remove("small").unwrap();
        assert_eq!(set.remove("small").unwrap_err().code(), "PHOENIX-CAD-014");
        assert!(VariantLimits::new(0, 1).is_err());
        assert!(VariantLimits::new(1, VariantLimits::CAP + 1).is_err());
    }

    #[test]
    fn a_domain_that_is_not_well_formed_is_refused() {
        for text in [
            "",
            "PHOENIX-CAD-VARIANTS 4\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\noff set-lid\n",
            "PHOENIX-CAD-VARIANTS 2\noff set-lid\n",
            "PHOENIX-CAD-VARIANTS 2\nvariant a\noff set-lid\non set-lid\n",
            "PHOENIX-CAD-VARIANTS 2\nvariant a\noff set_lid\n",
            "PHOENIX-CAD-VARIANTS 2\nvariant a\non a\non b\non c\n",
            "PHOENIX-CAD-VARIANTS 1\nset a 1\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nset w 1\nset w 2\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nset w 1\nvariant a\nset w 2\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nset w x\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nset w 99999999999999999\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a b\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nset u 1\nset v 1\nset w 1\n",
        ] {
            let e = VariantSet::from_bytes(text.as_bytes(), &limits()).unwrap_err();
            assert_eq!(e.code(), "PHOENIX-CAD-018", "{text:?}");
        }
    }

    #[test]
    fn steps_are_switched_by_variants_in_version_two() {
        let mut set = sample();
        set.set_step("small", "add-fins:a1", Some(true), &limits())
            .unwrap();
        set.set_step("bare", "set-lid", Some(false), &limits())
            .unwrap();
        let text = String::from_utf8(set.lengths_bytes().unwrap()).unwrap();
        assert_eq!(
            text,
            "PHOENIX-CAD-VARIANTS 2\nvariant bare\non set-lid\nvariant large\n\
             set length 150000000\nset width 90000000\nvariant small\nset width 40000000\n\
             off add-fins:a1\n"
        );
        assert_eq!(
            VariantSet::from_bytes(text.as_bytes(), &limits()).unwrap(),
            set
        );
        // the last thing of a variant cannot be taken out, and an unknown key neither
        let before = set.clone();
        for (name, key) in [("bare", "set-lid"), ("small", "set-lid"), ("none", "a")] {
            assert!(set.set_step(name, key, None, &limits()).is_err(), "{name}");
        }
        assert!(set
            .set_step("small", "bad key", Some(true), &limits())
            .is_err());
        assert!(set
            .set_step("fourth", "set-lid", Some(true), &limits())
            .is_err());
        assert_eq!(set, before);
        // new values keep the steps, and a removed variant takes them with it
        set.put("small", values(&[("width", 41)]), &limits())
            .unwrap();
        assert_eq!(set.steps_of("small").count(), 1);
        set.set_step("small", "add-fins:a1", None, &limits())
            .unwrap();
        set.remove("bare").unwrap();
        assert!(set
            .lengths_bytes()
            .unwrap()
            .starts_with(b"PHOENIX-CAD-VARIANTS 1\n"));
    }

    fn wide() -> VariantLimits {
        VariantLimits::new(5, 3).unwrap()
    }

    /// A variant that holds nothing but an angle (it has no text in the domain of the lengths).
    fn pure(set: &mut VariantSet) {
        let mut held = BTreeMap::new();
        held.insert(
            "slope".to_string(),
            VarValue::angle(10_000_000_000).unwrap(),
        );
        set.put("pure", held, &wide()).unwrap();
    }

    /// What a program that knows only versions 1 and 2 of the domain of the lengths accepts.
    fn older_accepts(bytes: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return false;
        };
        let mut lines = text.lines();
        let steps = match lines.next() {
            Some(HEADER) => false,
            Some(HEADER_STEPS) => true,
            _ => return false,
        };
        let mut open = false;
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["variant", _] => open = true,
                ["set", _, _] if open => {}
                ["off" | "on", _] if open && steps => {}
                _ => return false,
            }
        }
        true
    }

    const V1_TILTED: &str = "PHOENIX-CAD-VARIANTS 1\nvariant large\nset length 150000000\n\
        set width 90000000\nvariant small\nset width 40000000\nvariant tilted\n\
        set width 70000000\n";
    const SCALARS_TEXT: &str = "PHOENIX-CAD-VARIANT-SCALARS 1\nvariant pure -\n\
        angle slope 10000000000\nvariant tilted b80713ad9b9acc95\nangle slope 30000000000\n\
        number turns 2500000000\n";

    fn tilted_set() -> VariantSet {
        let mut set = sample();
        scalars(&mut set, "tilted");
        pure(&mut set);
        set
    }

    fn tilted_document() -> Document {
        let mut doc = Document::new();
        doc.set_variants(&tilted_set(), &wide()).unwrap();
        doc
    }

    #[test]
    fn numbers_and_angles_go_to_a_domain_of_their_own_with_golden_texts() {
        let mut set = sample();
        assert!(!set.has_scalars());
        scalars(&mut set, "tilted");
        pure(&mut set);
        assert!(set.has_scalars());
        let lengths = set.lengths_bytes().unwrap();
        assert_eq!(String::from_utf8(lengths.clone()).unwrap(), V1_TILTED);
        assert!(older_accepts(&lengths));
        let text = set.scalars_bytes().unwrap();
        assert_eq!(String::from_utf8(text.clone()).unwrap(), SCALARS_TEXT);
        let (read, notes) = VariantSet::from_bytes(&lengths, &wide())
            .unwrap()
            .with_scalars(&text, &wide())
            .unwrap();
        assert_eq!(read, set);
        assert!(notes.is_empty());
        // steps stay in the first domain, in version 2, and the numbers are not touched by them
        set.set_step("small", "add-fins:a1", Some(true), &wide())
            .unwrap();
        let lengths = set.lengths_bytes().unwrap();
        assert!(lengths.starts_with(b"PHOENIX-CAD-VARIANTS 2\n"));
        assert!(older_accepts(&lengths));
        assert_eq!(set.scalars_bytes().unwrap(), text);
        // a step of the variant that holds numbers changes its fingerprint
        set.set_step("tilted", "set-lid", Some(false), &wide())
            .unwrap();
        let moved = String::from_utf8(set.scalars_bytes().unwrap()).unwrap();
        let anchor = anchor_of("variant tilted\nset width 70000000\non set-lid\n");
        assert!(
            moved.contains(&format!("variant tilted {anchor}\n")),
            "{moved}"
        );
        let (read, notes) = VariantSet::from_bytes(&set.lengths_bytes().unwrap(), &wide())
            .unwrap()
            .with_scalars(moved.as_bytes(), &wide())
            .unwrap();
        assert_eq!(read, set);
        assert!(notes.is_empty());
        // a variant that holds lengths only writes no second domain, and one that holds nothing
        // else writes no first one
        let mut lengths_only = sample();
        assert!(lengths_only.scalars_bytes().is_none());
        lengths_only.remove("large").unwrap();
        lengths_only.remove("small").unwrap();
        assert!(lengths_only.lengths_bytes().is_none());
        let mut alone = VariantSet::default();
        pure(&mut alone);
        assert!(alone.lengths_bytes().is_none());
        assert!(alone.scalars_bytes().is_some());
    }

    #[test]
    fn the_two_domains_are_written_together_in_exact_bytes_and_read_back() {
        let mut set = VariantSet::default();
        set.put("small", values(&[("width", 40)]), &limits())
            .unwrap();
        pure(&mut set);
        let mut doc = Document::new();
        doc.set_variants(&set, &wide()).unwrap();
        let golden = "PHOENIX-CAD-PROJECT 1\ndomain variants optional 56\nPHOENIX-CAD-VARIANTS 1\n\
            variant small\nset width 40000000\n\ndomain variants-scalars optional 69\n\
            PHOENIX-CAD-VARIANT-SCALARS 1\nvariant pure -\nangle slope 10000000000\n\n";
        assert_eq!(doc.to_bytes(), golden.as_bytes());
        assert!(!doc.get(VARIANTS_DOMAIN).unwrap().critical);
        assert!(!doc.get(SCALARS_DOMAIN).unwrap().critical);
        let again = Document::from_bytes(golden.as_bytes(), 1 << 20).unwrap();
        let (read, notes) = again.variants_noted(&wide()).unwrap();
        assert_eq!(read, set);
        assert!(notes.is_empty());
        assert_eq!(again.to_bytes(), golden.as_bytes());
        // taking one kind of value away takes its domain away, and the other stays
        let mut only_small = VariantSet::default();
        only_small
            .put("small", values(&[("width", 40)]), &limits())
            .unwrap();
        doc.set_variants(&only_small, &wide()).unwrap();
        assert!(doc.get(SCALARS_DOMAIN).is_none() && doc.get(VARIANTS_DOMAIN).is_some());
        let mut only_pure = VariantSet::default();
        pure(&mut only_pure);
        doc.set_variants(&only_pure, &wide()).unwrap();
        assert!(doc.get(VARIANTS_DOMAIN).is_none() && doc.get(SCALARS_DOMAIN).is_some());
        assert_eq!(doc.variants(&wide()).unwrap(), only_pure);
        doc.set_variants(&VariantSet::default(), &wide()).unwrap();
        assert!(doc.names().is_empty());
    }

    #[test]
    fn an_older_program_edits_the_lengths_and_the_numbers_and_angles_stay_as_they_were() {
        let mut doc = tilted_document();
        let kept = doc.get(SCALARS_DOMAIN).unwrap().data.clone();
        assert_eq!(kept, SCALARS_TEXT.as_bytes());
        // the older program changes the width of `tilted` and writes its own text over the first
        // domain; the second one is not its business and stays byte for byte
        let edited = V1_TILTED.replace("set width 70000000", "set width 71000000");
        assert!(older_accepts(edited.as_bytes()));
        doc.set(VARIANTS_DOMAIN, false, edited.into_bytes())
            .unwrap();
        assert_eq!(doc.get(SCALARS_DOMAIN).unwrap().data, kept);
        let (read, notes) = doc.variants_noted(&wide()).unwrap();
        assert_eq!(notes.edited, vec!["tilted".to_string()]);
        assert!(notes.dropped.is_empty());
        let tilted = read.values("tilted").unwrap();
        assert_eq!(tilted["width"], VarValue::Length(mm(71)));
        assert_eq!(tilted["turns"], VarValue::number(2_500_000_000).unwrap());
        assert_eq!(tilted["slope"], VarValue::angle(30_000_000_000).unwrap());
        // saving again gives the fingerprint of what is there now, and nothing is left to look at
        doc.set_variants(&read, &wide()).unwrap();
        let (again, notes) = doc.variants_noted(&wide()).unwrap();
        assert_eq!(again, read);
        assert!(notes.is_empty());
        assert_ne!(doc.get(SCALARS_DOMAIN).unwrap().data, kept);
    }

    #[test]
    fn a_variant_that_an_older_program_took_away_is_dropped_and_one_it_added_is_told() {
        let mut doc = tilted_document();
        // `tilted` is taken away
        let without = "PHOENIX-CAD-VARIANTS 1\nvariant large\nset length 150000000\n\
            set width 90000000\nvariant small\nset width 40000000\n";
        doc.set(VARIANTS_DOMAIN, false, without.as_bytes().to_vec())
            .unwrap();
        let (read, notes) = doc.variants_noted(&wide()).unwrap();
        assert_eq!(notes.dropped, vec!["tilted".to_string()]);
        assert!(notes.edited.is_empty());
        assert!(read.values("tilted").is_err());
        // the one that holds an angle only is not the older program's to see, and stays
        assert!(read.values("pure").is_ok());
        doc.set_variants(&read, &wide()).unwrap();
        let text = String::from_utf8(doc.get(SCALARS_DOMAIN).unwrap().data.clone()).unwrap();
        assert!(!text.contains("tilted") && text.contains("variant pure -\n"));
        // a variant added under the name of one that holds an angle only is told
        let mut doc = tilted_document();
        let added = "PHOENIX-CAD-VARIANTS 1\nvariant large\nset length 150000000\n\
            set width 90000000\nvariant pure\nset width 1000000\nvariant small\n\
            set width 40000000\nvariant tilted\nset width 70000000\n";
        doc.set(VARIANTS_DOMAIN, false, added.as_bytes().to_vec())
            .unwrap();
        let (read, notes) = doc.variants_noted(&wide()).unwrap();
        assert_eq!(notes.edited, vec!["pure".to_string()]);
        let pure = read.values("pure").unwrap();
        assert_eq!(pure.len(), 2);
        assert_eq!(pure["width"], VarValue::Length(mm(1)));
    }

    #[test]
    fn files_written_with_version_three_are_read_and_moved_to_the_two_domains() {
        let v3 = "PHOENIX-CAD-VARIANTS 3\nvariant large\nset length 150000000\n\
            set width 90000000\nvariant small\nset width 40000000\nvariant tilted\n\
            angle slope 30000000000\nnumber turns 2500000000\nset width 70000000\n";
        let mut doc = Document::new();
        doc.set(VARIANTS_DOMAIN, false, v3.as_bytes().to_vec())
            .unwrap();
        let (read, notes) = doc.variants_noted(&wide()).unwrap();
        assert!(notes.is_empty() && read.has_scalars());
        // writing moves the numbers out of the text that older programs refuse
        doc.set_variants(&read, &wide()).unwrap();
        assert_eq!(
            doc.get(VARIANTS_DOMAIN).unwrap().data,
            V1_TILTED.as_bytes().to_vec()
        );
        assert!(older_accepts(&doc.get(VARIANTS_DOMAIN).unwrap().data));
        assert_eq!(doc.variants(&wide()).unwrap(), read);
        // an older program saved version 3 over a project that has the second domain: both are
        // read, the first wins for a variable that is in both, and the clash is told
        let mut both = tilted_document();
        let newer = "PHOENIX-CAD-VARIANTS 3\nvariant large\nset length 150000000\n\
            set width 90000000\nvariant small\nset width 40000000\nvariant tilted\n\
            angle slope 60000000000\nset width 70000000\n";
        both.set(VARIANTS_DOMAIN, false, newer.as_bytes().to_vec())
            .unwrap();
        let (read, notes) = both.variants_noted(&wide()).unwrap();
        assert_eq!(notes.edited, vec!["tilted".to_string()]);
        let tilted = read.values("tilted").unwrap();
        assert_eq!(tilted["slope"], VarValue::angle(60_000_000_000).unwrap());
        assert_eq!(tilted["turns"], VarValue::number(2_500_000_000).unwrap());
        assert!(read.values("pure").is_ok());
        // too many values after the two are put together is refused, and nothing is lost
        let narrow = VariantLimits::new(5, 2).unwrap();
        assert_eq!(
            both.variants(&narrow).unwrap_err().code(),
            "PHOENIX-CAD-018"
        );
    }

    #[test]
    fn a_domain_of_scalars_that_is_not_well_formed_is_refused_with_its_code() {
        let head = "PHOENIX-CAD-VARIANT-SCALARS 1\n";
        let mut texts: Vec<String> = [
            "",
            "PHOENIX-CAD-VARIANT-SCALARS 2\n",
            "PHOENIX-CAD-VARIANT-SCALARS 10\n",
            "PHOENIX-CAD-VARIANTS 1\nvariant a -\nangle t 1\n",
            "angle t 1\n",
        ]
        .iter()
        .map(|t| (*t).to_string())
        .collect();
        for tail in [
            "angle t 1\n",
            "variant a -\n",
            "variant a\nangle t 1\n",
            "variant a - -\nangle t 1\n",
            "variant a -\nangle t 1\nvariant a -\nangle t 1\n",
            "variant b -\nangle t 1\nvariant a -\nangle t 1\n",
            "variant a -\nangle u 1\nangle t 1\n",
            "variant a -\nangle t 1\nangle t 2\n",
            "variant a -\nangle t 1\nnumber t 2\n",
            "variant a ABCDEF0123456789\nangle t 1\n",
            "variant a 0123456789abcde\nangle t 1\n",
            "variant a 0123456789abcdeg\nangle t 1\n",
            "variant a 0123456789abcdef0\nangle t 1\n",
            "variant a -\nset t 1\n",
            "variant a -\nangle t 1.5\n",
            "variant a -\nangle t +1\n",
            "variant a -\nangle t 01\n",
            "variant a -\nangle t -0\n",
            "variant a -\nangle t x\n",
            "variant a -\nnumber t 1000000000000000\n",
            "variant a -\nangle t 9223372036854775807\n",
            "variant a -\nangle t 99999999999999999999\n",
            "variant 1a -\nangle t 1\n",
            "variant mm -\nangle t 1\n",
            "variant a -\nangle bad-name 1\n",
            "variant a -\nangle t 1 extra\n",
            "variant a -\nangle t 1\n\n",
            "variant a -\n\nangle t 1\n",
            "variant a -\ntext t 1\n",
        ] {
            texts.push(format!("{head}{tail}"));
        }
        // a line far too long
        texts.push(format!("{head}variant a -\nangle {} 1\n", "x".repeat(600)));
        for text in &texts {
            let e = VariantSet::default()
                .with_scalars(text.as_bytes(), &wide())
                .unwrap_err();
            assert_eq!(e.code(), "PHOENIX-CAD-018", "{text:?}");
        }
        // bytes that are not text
        let not_text: [&[u8]; 2] = [
            &[0xff, 0xfe],
            b"PHOENIX-CAD-VARIANT-SCALARS 1\nvariant \xff -\n",
        ];
        for bytes in not_text {
            let e = VariantSet::default()
                .with_scalars(bytes, &wide())
                .unwrap_err();
            assert_eq!(e.code(), "PHOENIX-CAD-018");
        }
        // the header alone is a domain with nothing in it, and is read as such
        let (set, notes) = VariantSet::default()
            .with_scalars(head.as_bytes(), &wide())
            .unwrap();
        assert!(set.is_empty() && notes.is_empty());
    }

    #[test]
    fn the_limits_hold_for_the_scalars_and_a_hostile_domain_is_stopped_early() {
        let head = "PHOENIX-CAD-VARIANT-SCALARS 1\n";
        // more variants than the limit: refused at the one that goes over, whatever follows
        let mut many = head.to_string();
        for i in 0..5000 {
            many.push_str(&format!("variant v{i:04} -\nangle t 1\n"));
        }
        let e = VariantSet::default()
            .with_scalars(many.as_bytes(), &limits())
            .unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-018");
        // more values than the limit in one variant
        let values = format!("{head}variant a -\nangle t 1\nangle u 1\nnumber v 1\n");
        let e = VariantSet::default()
            .with_scalars(values.as_bytes(), &limits())
            .unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-018");
        // a variant of the first domain with its two lengths and one more value is over the limit
        let large = VariantSet::from_bytes(V1_TILTED.as_bytes(), &wide()).unwrap();
        let text = format!("{head}variant large 719d0ed314bb74bc\nnumber t 1\n");
        let e = large
            .clone()
            .with_scalars(text.as_bytes(), &limits())
            .unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-018");
        // and with room for it, the fingerprint of `large` is the one this program writes
        let (read, notes) = large.with_scalars(text.as_bytes(), &wide()).unwrap();
        assert!(notes.is_empty());
        assert_eq!(read.values("large").unwrap().len(), 3);
        // a number at the end of its range is read
        let edge = format!("{head}variant a -\nnumber t 999999999999999\nangle u -1\n");
        let (read, _) = VariantSet::default()
            .with_scalars(edge.as_bytes(), &wide())
            .unwrap();
        assert_eq!(read.values("a").unwrap().len(), 2);
    }

    #[test]
    fn domains_that_this_program_does_not_know_stay_byte_for_byte_and_a_newer_one_is_not_written_over(
    ) {
        let mut doc = tilted_document();
        let other = b"anything at all\n\x00\xff\n".to_vec();
        doc.set("future-notes", false, other.clone()).unwrap();
        doc.set("future-rules", true, b"rules 9\n".to_vec())
            .unwrap();
        // writing the variants again leaves them as they are, through a whole file too
        doc.set_variants(&tilted_set(), &wide()).unwrap();
        let file = doc.to_bytes();
        let back = Document::from_bytes(&file, 1 << 20).unwrap();
        assert_eq!(back.get("future-notes").unwrap().data, other);
        assert!(back.get("future-rules").unwrap().critical);
        assert_eq!(back.to_bytes(), file);
        // a second domain of a newer version cannot be read: the project says so, writing is
        // refused with the code of a domain that is not valid, and neither domain changes
        doc.set(
            SCALARS_DOMAIN,
            false,
            b"PHOENIX-CAD-VARIANT-SCALARS 9\nvariant a -\nsomething new\n".to_vec(),
        )
        .unwrap();
        let before = doc.clone();
        assert_eq!(doc.variants(&wide()).unwrap_err().code(), "PHOENIX-CAD-018");
        assert_eq!(
            doc.variants_noted(&wide()).unwrap_err().code(),
            "PHOENIX-CAD-018"
        );
        assert_eq!(
            doc.set_variants(&tilted_set(), &wide()).unwrap_err().code(),
            "PHOENIX-CAD-018"
        );
        doc.set_variants(&VariantSet::default(), &wide()).unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn a_number_or_an_angle_that_is_not_well_formed_is_refused() {
        let wide = VariantLimits::new(5, 3).unwrap();
        for text in [
            // the words of version 3 are not in versions 1 and 2
            "PHOENIX-CAD-VARIANTS 1\nvariant a\nnumber t 1\n",
            "PHOENIX-CAD-VARIANTS 2\nvariant a\nangle t 1\n",
            "PHOENIX-CAD-VARIANTS 3\nnumber t 1\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nnumber t x\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nangle t 1.5\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nnumber t 1000000000000000\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nangle t 9223372036854775807\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nnumber t 1\nangle t 2\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nnumber t 1\nset t 2\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\nnumber t 1\nnumber u 1\nangle v 1\nset w 1\n",
            "PHOENIX-CAD-VARIANTS 3\nvariant a\ntext t 1\n",
        ] {
            let e = VariantSet::from_bytes(text.as_bytes(), &wide).unwrap_err();
            assert_eq!(e.code(), "PHOENIX-CAD-018", "{text:?}");
        }
        // a number out of its range is not kept
        let mut set = VariantSet::default();
        let mut held = BTreeMap::new();
        held.insert("t".to_string(), VarValue::Number(2_000_000_000_000_000));
        assert!(set.put("a", held, &wide).is_err());
        assert!(set.is_empty());
    }

    #[test]
    fn a_variant_gives_a_number_and_an_angle_only_to_variables_of_that_kind() {
        let mut set = sample();
        scalars(&mut set, "tilted");
        let mut base = Variables::new();
        base.set("width", mm(60)).unwrap();
        base.set_value("turns", VarValue::number(1_000_000_000).unwrap())
            .unwrap();
        base.set_value("slope", VarValue::angle(10_000_000_000).unwrap())
            .unwrap();
        let tilted = set.variables_for("tilted", &base).unwrap();
        assert_eq!(tilted.get("width"), Some(mm(70)));
        assert_eq!(
            tilted.get_value("turns"),
            Some(VarValue::number(2_500_000_000).unwrap())
        );
        assert_eq!(
            tilted.get_value("slope"),
            Some(VarValue::angle(30_000_000_000).unwrap())
        );
        // a variable that holds another kind refuses the value, with the code of a result of
        // another kind, and a variable that is not there with the code of an unknown name
        let mut other = base.clone();
        other.set("turns", mm(1)).unwrap();
        let e = set.variables_for("tilted", &other).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-024", "{e}");
        let mut missing = base.clone();
        missing.remove("slope").unwrap();
        let e = set.variables_for("tilted", &missing).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-014");
        // a length variable may not be given an angle either
        let mut crossed = BTreeMap::new();
        crossed.insert("width".to_string(), VarValue::angle(1).unwrap());
        set.put("crossed", crossed, &VariantLimits::new(5, 3).unwrap())
            .unwrap();
        let e = set.variables_for("crossed", &base).unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-024");
    }

    #[test]
    fn the_domain_is_optional_and_goes_when_there_is_no_variant() {
        let mut doc = Document::new();
        assert_eq!(doc.variants(&limits()).unwrap(), VariantSet::default());
        doc.set_variants(&sample(), &limits()).unwrap();
        assert!(!doc.get(VARIANTS_DOMAIN).unwrap().critical);
        assert_eq!(doc.variants(&limits()).unwrap(), sample());
        let none = VariantSet::default();
        doc.set_variants(&none, &limits()).unwrap();
        assert!(doc.get(VARIANTS_DOMAIN).is_none());
        doc.set_variants(&none, &limits()).unwrap();
        // a domain that cannot be read is not written over and not taken away
        let future = b"PHOENIX-CAD-VARIANTS 9".to_vec();
        doc.set(VARIANTS_DOMAIN, false, future.clone()).unwrap();
        doc.set_variants(&none, &limits()).unwrap();
        assert!(doc.set_variants(&sample(), &limits()).is_err());
        assert_eq!(doc.get(VARIANTS_DOMAIN).unwrap().data, future);
    }
}
