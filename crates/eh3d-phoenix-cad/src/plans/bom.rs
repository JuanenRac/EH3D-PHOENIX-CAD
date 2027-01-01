// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/plans/bom.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The bill of materials derived from the history of features, and the numbering of its items.
//!
//! The parts are the boxes of the history that end up in the result: the walk starts at the tip
//! (or at every feature no other one takes), goes through a move to its input, through a union to
//! both inputs and through a difference to the first input only (what is cut away is a tool, not a
//! part); an array of `n` copies multiplies the quantity of what is below it by `n`; an
//! intersection is one part of its own, because the common volume is not any of its inputs. A
//! suppressed feature gives what its first input gave. Each part is a node, so it keeps its item
//! number when the history is edited: a number is given the first time a part is seen, in the
//! order the walk finds it, and is never taken back or given to another part.

use std::collections::BTreeMap;

use super::model::Plan;
use super::settings::SheetSettings;
use crate::config::Settings;
use crate::enclosure::Id;
use crate::expr::Value;
use crate::featuredag::{FeatureDag, Kind, Op};
use crate::CadError;

/// One line of the bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BomLine {
    /// The node of the history that is the part.
    pub node: Id,
    /// The number of its item.
    pub number: u32,
    /// How many there are.
    pub quantity: u64,
    /// What it is called.
    pub description: String,
    /// What it is made of.
    pub material: String,
    /// The values of the attributes that the settings show as columns, in the order of
    /// `sheet.bom.attr_columns` (empty when the part has none of that key).
    pub attrs: Vec<String>,
}

/// The nodes that are parts, with their quantity, in the order the walk finds them.
pub fn part_nodes(
    dag: &FeatureDag,
    cfg: &Settings,
    max_parts: usize,
) -> Result<Vec<(Id, u64)>, CadError> {
    let used: std::collections::BTreeSet<Id> = dag
        .nodes()
        .values()
        .flat_map(|n| match &n.kind {
            Kind::Feature { inputs, .. } => inputs.clone(),
            Kind::Parameter { .. } => Vec::new(),
        })
        .collect();
    let roots: Vec<Id> = match dag.tip() {
        Some(t) => vec![t],
        None => dag
            .nodes()
            .values()
            .filter(|n| matches!(n.kind, Kind::Feature { .. }) && !used.contains(&n.id))
            .map(|n| n.id)
            .collect(),
    };
    // every node is visited once, however many times it is used: what it is made of with how
    // many times, and whether it is a part of its own
    let mut uses: BTreeMap<Id, Vec<(Id, u64)>> = BTreeMap::new();
    let mut found: Vec<(Id, bool)> = Vec::new();
    let mut stack: Vec<Id> = roots.iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        if uses.contains_key(&id) {
            continue;
        }
        let Some(node) = dag.node(id) else { continue };
        let Kind::Feature {
            op,
            inputs,
            suppressed,
            ..
        } = &node.kind
        else {
            continue;
        };
        let mut made_of: Vec<(Id, u64)> = Vec::new();
        let mut part = false;
        let first = inputs.first().copied();
        match op {
            _ if *suppressed => made_of.extend(first.map(|i| (i, 1))),
            Op::Box | Op::Thread | Op::Intersection => part = true,
            Op::Move
            | Op::Difference
            | Op::Rotate
            | Op::Turn
            | Op::ThreadHole
            | Op::Grow
            | Op::Shrink
            | Op::Shell => made_of.extend(first.map(|i| (i, 1))),
            Op::Array => {
                let n = match dag.eval_param(id, "count", cfg)? {
                    Value::Number(r) if r.is_integer() && r.numer() >= 1 => {
                        u64::try_from(r.numer()).unwrap_or(u64::MAX)
                    }
                    _ => 1,
                };
                made_of.extend(first.map(|i| (i, n)));
            }
            Op::Mirror => made_of.extend(first.map(|i| (i, 2))),
            Op::Union => made_of.extend(inputs.iter().map(|i| (*i, 1))),
        }
        stack.extend(made_of.iter().rev().map(|(i, _)| *i));
        found.push((id, part));
        uses.insert(id, made_of);
    }
    // the quantities go down from what uses to what is used, each node after all that use it
    let mut waiting: BTreeMap<Id, usize> = BTreeMap::new();
    for (child, _) in uses.values().flatten() {
        *waiting.entry(*child).or_default() += 1;
    }
    let mut quantity: BTreeMap<Id, u64> = BTreeMap::new();
    for root in &roots {
        quantity.insert(*root, 1);
    }
    let mut ready: Vec<Id> = uses
        .keys()
        .copied()
        .filter(|id| !waiting.contains_key(id))
        .collect();
    let mut done = 0usize;
    while let Some(id) = ready.pop() {
        done += 1;
        let times = quantity.get(&id).copied().unwrap_or(0);
        for (child, factor) in uses.get(&id).into_iter().flatten() {
            let sum = quantity.entry(*child).or_default();
            *sum = sum.saturating_add(times.saturating_mul(*factor));
            if let Some(left) = waiting.get_mut(child) {
                *left -= 1;
                if *left == 0 && uses.contains_key(child) {
                    ready.push(*child);
                }
            }
        }
    }
    if done != uses.len() {
        return Err(CadError::Plan("the walk of the bill does not end".into()));
    }
    let out: Vec<(Id, u64)> = found
        .into_iter()
        .filter(|(_, part)| *part)
        .map(|(id, _)| (id, quantity.get(&id).copied().unwrap_or(0)))
        .collect();
    if out.len() > max_parts {
        return Err(CadError::Plan(format!(
            "more than {max_parts} parts in the bill"
        )));
    }
    Ok(out)
}

impl Plan {
    /// The table of numbers as it would be after the parts were seen: the numbers already given,
    /// and the next ones for the parts that have none.
    pub fn numbering(&self, parts: &[(Id, u64)]) -> (BTreeMap<Id, u32>, u32) {
        let mut numbers = self.numbers.clone();
        let mut next = self.next_item;
        for (id, _) in parts {
            if !numbers.contains_key(id) {
                numbers.insert(*id, next);
                next = next.saturating_add(1);
            }
        }
        (numbers, next)
    }

    /// Gives a number to every part that has none (the numbers given are kept), and says whether
    /// anything changed.
    pub fn assign_numbers(&mut self, parts: &[(Id, u64)]) -> bool {
        let (numbers, next) = self.numbering(parts);
        let changed = numbers != self.numbers;
        self.numbers = numbers;
        self.next_item = next;
        changed
    }

    /// The bill: one line per part, by number.
    pub fn bom(
        &self,
        dag: &FeatureDag,
        cfg: &Settings,
        s: &SheetSettings,
    ) -> Result<Vec<BomLine>, CadError> {
        let parts = part_nodes(dag, cfg, s.max_parts)?;
        let (numbers, _) = self.numbering(&parts);
        let mut lines: Vec<BomLine> = parts
            .iter()
            .map(|(id, qty)| {
                let info = self.parts.get(id);
                BomLine {
                    node: *id,
                    number: numbers.get(id).copied().unwrap_or(0),
                    quantity: *qty,
                    description: info
                        .and_then(|p| p.description.clone())
                        .or_else(|| dag.node(*id).map(|n| n.name.clone()))
                        .unwrap_or_default(),
                    material: info
                        .and_then(|p| p.material.clone())
                        .unwrap_or_else(|| s.default_material.clone()),
                    attrs: s
                        .bom_attr_columns
                        .iter()
                        .map(|k| {
                            // the history is where the attributes live; the drawing still holds
                            // the ones of a project that was saved before they moved
                            dag.attr(*id, k)
                                .or_else(|| self.attr(*id, k))
                                .unwrap_or_default()
                                .to_string()
                        })
                        .collect(),
                }
            })
            .collect();
        lines.sort_by_key(|l| l.number);
        Ok(lines)
    }
}

/// A text as one field of comma separated values: quoted when it has a comma, a quote or a
/// line break, and kept from being read as a formula by a spreadsheet.
pub(crate) fn csv_field(t: &str) -> String {
    let t = if t.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{t}")
    } else {
        t.to_string()
    };
    if t.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

/// The bill as comma separated values, safe to open in a spreadsheet: a text that starts with
/// `=`, `+`, `-`, `@` or a tab gets a quote in front, and a field with a comma or a quote is
/// quoted.
pub fn to_csv(lines: &[BomLine]) -> String {
    to_csv_cols(lines, &[])
}

/// The bill as comma separated values with a column for each key of `columns` after the material
/// (the values are those of [`BomLine::attrs`], so the keys are those of `sheet.bom.attr_columns`).
pub fn to_csv_cols(lines: &[BomLine], columns: &[String]) -> String {
    let mut out = String::from("item,quantity,description,material");
    for k in columns {
        out.push(',');
        out.push_str(&csv_field(k));
    }
    out.push('\n');
    for l in lines {
        out.push_str(&format!(
            "{},{},{},{}",
            l.number,
            l.quantity,
            csv_field(&l.description),
            csv_field(&l.material)
        ));
        for k in 0..columns.len() {
            out.push(',');
            out.push_str(&csv_field(l.attrs.get(k).map_or("", String::as_str)));
        }
        out.push('\n');
    }
    out
}
