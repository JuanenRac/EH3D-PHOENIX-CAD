// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/names.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The names that a STEP file gives to its solids.
//!
//! A solid of a STEP file can have several names: its own (`MANIFOLD_SOLID_BREP`), that of the
//! shape representation that holds it, that and the identifier of its `PRODUCT`, the identifier
//! of its `PRODUCT_DEFINITION` and, in an assembly, the name of each `NEXT_ASSEMBLY_USAGE_OCCURRENCE`
//! that places the product (a screw used four times has four occurrences, each with its name, and
//! the name of the product above it in the chain). All of them are kept, as written (the escapes of
//! STEP for letters outside ASCII are read), and the name shown for the solid is made from them by
//! a fixed rule, so that a file gives the same names every time it is read:
//!
//! * a solid in an assembly is shown by the path of its first occurrence (`Rack / Left shelf`), with
//!   its own name after it in brackets when it has one that is not the end of the path;
//! * any other solid is shown by its own name, or else by the name of its product, the identifier
//!   of the product, the name of its representation, and `solid` when it has none of them;
//! * a name that is empty is replaced as said, a name that another solid already has gets ` (2)`,
//!   ` (3)` and so on after it in the order of the file, and a name of that form that is already
//!   taken goes on to the next number, so that every name shown is different and none is lost.
//!
//! Reading the names never fails the reading of the solids: a reference that leads nowhere or a
//! chain of occurrences that turns round is left where it stops. The chains are followed no more
//! than [`MAX_DEPTH`] levels up and no more than [`MAX_PATHS`] paths for a solid are kept.

use std::collections::{BTreeMap, BTreeSet};

use super::place::Affine;
use super::{Arg, Entity, Reader};

/// A name and a motion: of one occurrence while a chain of occurrences is walked, and of a whole
/// path once it is made. The motion is `None` when the file does not say it in a way that is read.
type Step = (String, Option<Affine>);

/// The most levels of an assembly that are followed from a part up to the top.
pub const MAX_DEPTH: usize = 32;

/// The most paths of occurrences that are kept for one solid.
pub const MAX_PATHS: usize = 64;

/// The most characters of a name.
const MAX_CHARS: usize = 200;

/// Every name that a STEP file gives to one solid, as written, and the name shown for it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StepNames {
    /// The name of the solid itself; empty when it has none.
    pub solid: String,
    /// The name of the shape representation that holds the solid; empty when there is none.
    pub representation: String,
    /// The name of the product of the solid; empty when there is none.
    pub product: String,
    /// The identifier of the product of the solid; empty when there is none.
    pub product_id: String,
    /// The identifier of the product definition of the solid; empty when there is none.
    pub definition: String,
    /// The paths of the occurrences that place the solid in assemblies, one for each, from the top
    /// product down (`Rack / Left shelf / Bolt`), in the order of the file; empty when the solid is
    /// not placed by any.
    pub occurrences: Vec<String>,
    /// For each path of `occurrences`, in the same order, the motion that carries the solid from
    /// its own frame to the frame of the top product, made of the `ITEM_DEFINED_TRANSFORMATION` of
    /// each occurrence on the path; `None` when an occurrence of the path has no transformation
    /// that this reader takes or the chain does not reach a top product (see the module `place`).
    pub placements: Vec<Option<Affine>>,
    /// For the places that mapped items make, the colour each one gives (see the module `mapped`);
    /// empty for the places of the occurrences of products.
    pub placement_colours: Vec<Option<[u8; 3]>>,
    /// The name shown for the solid, different from that of every other solid of the file.
    pub label: String,
    /// The colour the file gives the solid (red, green and blue from 0 to 255); `None` when it
    /// gives none that can be read (see the module `style`).
    pub colour: Option<[u8; 3]>,
    /// The layers of the file that the solid is on, in the order of the file.
    pub layers: Vec<String>,
    /// How many faces of the solid have a colour of their own.
    pub coloured_faces: usize,
    /// The triangles of the surface that belong to a face with a colour of its own.
    pub face_colours: Vec<FaceColour>,
    /// How many triangles the surface had when `face_colours` was made; a surface with another
    /// number is not the one the ranges speak of.
    pub triangles_read: usize,
}

/// The triangles of one face that has a colour of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceColour {
    /// The first triangle of the face.
    pub start: usize,
    /// The triangle after the last one.
    pub end: usize,
    /// The colour as red, green and blue from 0 to 255.
    pub colour: [u8; 3],
}

/// The text of an argument, as written, with the escapes of STEP read, the control characters
/// taken out, trimmed and cut to [`MAX_CHARS`] characters.
pub(super) fn text(arg: Option<&Arg>) -> String {
    match arg {
        Some(Arg::Text(t)) => clean(&decode(t)),
        _ => String::new(),
    }
}

fn clean(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    spaced.trim().chars().take(MAX_CHARS).collect()
}

/// A text with its escapes read: `\X2\00E9\X0\` (letters of four hexadecimal digits), `\X4\0001F600\X0\`
/// (eight digits) and `\X\E9` (one letter of ISO 8859-1). What is not a well-formed escape stays as
/// it is.
fn decode(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(r) = tail.strip_prefix("\\X2\\") {
            if let Some(end) = r.find("\\X0\\") {
                let hex = &r[..end];
                if hex.len().is_multiple_of(4) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    let units: Vec<u16> = (0..hex.len() / 4)
                        .map(|k| u16::from_str_radix(&hex[4 * k..4 * k + 4], 16).unwrap_or(0xFFFD))
                        .collect();
                    out.push_str(&String::from_utf16_lossy(&units));
                    rest = &r[end + 4..];
                    continue;
                }
            }
        } else if let Some(r) = tail.strip_prefix("\\X4\\") {
            if let Some(end) = r.find("\\X0\\") {
                let hex = &r[..end];
                if hex.len().is_multiple_of(8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    for k in 0..hex.len() / 8 {
                        let code =
                            u32::from_str_radix(&hex[8 * k..8 * k + 8], 16).unwrap_or(0xFFFD);
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    rest = &r[end + 4..];
                    continue;
                }
            }
        } else if let Some(r) = tail.strip_prefix("\\X\\") {
            if let Some(hex) = r.get(..2) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(char::from(byte));
                    rest = &r[2..];
                    continue;
                }
            }
        }
        out.push('\\');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

pub(super) fn reference(arg: Option<&Arg>) -> Option<usize> {
    match arg {
        Some(Arg::Ref(r)) => Some(*r),
        _ => None,
    }
}

/// What the entities say about who holds what, found in one pass over them.
struct Index<'a, 'm> {
    map: &'m BTreeMap<usize, Entity>,
    /// The reader of the file, for the frames of the placements.
    reader: &'a Reader<'m>,
    /// For anything a `PRODUCT_DEFINITION_SHAPE` is of (a product definition or an occurrence),
    /// the shape definitions that say so.
    on_shape: BTreeMap<usize, Vec<usize>>,
    /// For a shape definition of an occurrence, the relationships that give its transformation.
    relations: BTreeMap<usize, Vec<usize>>,
    /// For a product definition, the representations that are its shape.
    reps_of: BTreeMap<usize, Vec<usize>>,
    /// For a solid, the representations that list it.
    holders: BTreeMap<usize, Vec<usize>>,
    /// For a representation, the shape definitions that use it.
    shapes: BTreeMap<usize, Vec<usize>>,
    /// For a shape definition, the product definition it is of.
    definitions: BTreeMap<usize, usize>,
    /// For a product definition, the occurrences that place it (their numbers, in order).
    placed: BTreeMap<usize, Vec<usize>>,
}

impl<'a, 'm> Index<'a, 'm> {
    fn new(reader: &'a Reader<'m>) -> Index<'a, 'm> {
        let map = reader.map;
        let mut index = Index {
            map,
            reader,
            on_shape: BTreeMap::new(),
            relations: BTreeMap::new(),
            reps_of: BTreeMap::new(),
            holders: BTreeMap::new(),
            shapes: BTreeMap::new(),
            definitions: BTreeMap::new(),
            placed: BTreeMap::new(),
        };
        // pairs of representations that a plain relationship ties together
        let mut related: Vec<(usize, usize)> = Vec::new();
        for (id, e) in map {
            let name = e.name.as_str();
            if name == "SHAPE_REPRESENTATION_RELATIONSHIP" {
                if let (Some(first), Some(second)) =
                    (reference(e.args.get(2)), reference(e.args.get(3)))
                {
                    related.push((first, second));
                }
            } else if name.ends_with("SHAPE_REPRESENTATION")
                && name != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
            {
                if let Some(Arg::List(items)) = e.args.get(1) {
                    for item in items {
                        if let Arg::Ref(solid) = item {
                            index.holders.entry(*solid).or_default().push(*id);
                        }
                    }
                }
            } else if name == "SHAPE_DEFINITION_REPRESENTATION" {
                if let (Some(shape), Some(representation)) =
                    (reference(e.args.first()), reference(e.args.get(1)))
                {
                    index.shapes.entry(representation).or_default().push(shape);
                }
            } else if name == "PRODUCT_DEFINITION_SHAPE" {
                if let Some(definition) = reference(e.args.get(2)) {
                    index.definitions.insert(*id, definition);
                    index.on_shape.entry(definition).or_default().push(*id);
                }
            } else if name == "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" {
                if let (Some(relation), Some(shape)) =
                    (reference(e.args.first()), reference(e.args.get(1)))
                {
                    index.relations.entry(shape).or_default().push(relation);
                }
            } else if matches!(
                name,
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
                    | "SPECIFIED_HIGHER_USAGE_OCCURRENCE"
                    | "PROMISSORY_USAGE_OCCURRENCE"
            ) {
                if let Some(child) = reference(e.args.get(4)) {
                    index.placed.entry(child).or_default().push(*id);
                }
            }
        }
        // a representation that no product names takes the product of the one it is tied to
        let named = index.shapes.clone();
        for (first, second) in related {
            for (from, to) in [(first, second), (second, first)] {
                if let Some(shapes) = named.get(&from) {
                    if !named.contains_key(&to) {
                        index.shapes.entry(to).or_default().extend(shapes);
                    }
                }
            }
        }
        let mut reps_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (representation, shapes) in &index.shapes {
            for shape in shapes {
                if let Some(definition) = index.definitions.get(shape) {
                    reps_of
                        .entry(*definition)
                        .or_default()
                        .push(*representation);
                }
            }
        }
        index.reps_of = reps_of;
        index
    }

    /// The product definition, with the product above it, that a representation is the shape of.
    fn definition_of(&self, representation: usize) -> Option<usize> {
        self.shapes.get(&representation)?.iter().find_map(|shape| {
            let definition = *self.definitions.get(shape)?;
            (self.map.get(&definition)?.name == "PRODUCT_DEFINITION").then_some(definition)
        })
    }

    /// The name and the identifier of the product of a product definition.
    fn product_of(&self, definition: usize) -> (String, String) {
        let product = self
            .map
            .get(&definition)
            .and_then(|d| reference(d.args.get(2)))
            .and_then(|f| self.map.get(&f))
            .and_then(|f| reference(f.args.get(2)))
            .and_then(|p| self.map.get(&p))
            .filter(|p| p.name == "PRODUCT");
        match product {
            Some(p) => (text(p.args.get(1)), text(p.args.first())),
            None => (String::new(), String::new()),
        }
    }

    /// The name of an occurrence: its name, or else its identifier.
    fn occurrence_name(&self, occurrence: usize) -> String {
        let Some(e) = self.map.get(&occurrence) else {
            return String::new();
        };
        let name = text(e.args.get(1));
        if name.is_empty() {
            text(e.args.first())
        } else {
            name
        }
    }

    /// The motion that the file gives one occurrence: from the frame of the part it places to the
    /// frame of the assembly that holds it. The `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION` of the
    /// shape definition of the occurrence names a relationship between two representations with an
    /// `ITEM_DEFINED_TRANSFORMATION` of two placements; each placement belongs to the
    /// representation that comes at its own place in the relationship, and the one whose
    /// representation is the shape of the part (the related product definition of the occurrence)
    /// is the frame of the part, the other the frame in the assembly. When the representations are
    /// not those of the part and of the assembly, or the transformation is of another kind, the
    /// file does not say it in a way that is read and there is no motion.
    fn occurrence_transform(&self, occurrence: usize) -> Option<Affine> {
        let o = self.map.get(&occurrence)?;
        let parent = reference(o.args.get(3))?;
        let child = reference(o.args.get(4))?;
        let child_reps = self.reps_of.get(&child)?;
        let parent_reps = self.reps_of.get(&parent)?;
        self.on_shape
            .get(&occurrence)?
            .iter()
            .flat_map(|shape| self.relations.get(shape).into_iter().flatten())
            .find_map(|relation| self.relation_transform(*relation, child_reps, parent_reps))
    }

    /// The motion of one relationship written as an entity of several names
    /// (`REPRESENTATION_RELATIONSHIP` with `REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION`).
    fn relation_transform(
        &self,
        relation: usize,
        child_reps: &[usize],
        parent_reps: &[usize],
    ) -> Option<Affine> {
        let e = self.map.get(&relation)?;
        let (mut ends, mut transformation) = (None, None);
        for part in &e.args {
            if let Arg::Typed(name, args) = part {
                match name.as_str() {
                    "REPRESENTATION_RELATIONSHIP" => {
                        ends = Some((reference(args.get(2))?, reference(args.get(3))?));
                    }
                    "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION" => {
                        transformation = reference(args.first());
                    }
                    _ => {}
                }
            }
        }
        let ((first, second), transformation) = (ends?, self.map.get(&transformation?)?);
        if transformation.name != "ITEM_DEFINED_TRANSFORMATION" {
            return None;
        }
        let item_1 = self
            .reader
            .frame(reference(transformation.args.get(2))?)
            .ok()?;
        let item_2 = self
            .reader
            .frame(reference(transformation.args.get(3))?)
            .ok()?;
        let first_is_child = child_reps.contains(&first) && parent_reps.contains(&second);
        let second_is_child = child_reps.contains(&second) && parent_reps.contains(&first);
        match (first_is_child, second_is_child) {
            (true, false) => Some(Affine::between(&item_1, &item_2)),
            (false, true) => Some(Affine::between(&item_2, &item_1)),
            _ => None,
        }
    }

    /// Keeps a path: the name of the product at the top (when there is one) and the names of the
    /// occurrences, the last one placed first in `trail`, with the motion of the whole chain when
    /// it is `complete` (it reaches a top product) and every occurrence of it has one.
    fn emit(&self, top: Option<usize>, trail: &[Step], complete: bool, out: &mut Vec<Step>) {
        if out.len() > MAX_PATHS {
            return;
        }
        let top_name = top.map_or_else(String::new, |d| self.product_of(d).0);
        let mut parts: Vec<&str> = Vec::new();
        if !top_name.is_empty() {
            parts.push(top_name.as_str());
        }
        parts.extend(
            trail
                .iter()
                .rev()
                .map(|(name, _)| name.as_str())
                .filter(|s| !s.is_empty()),
        );
        // a path without a single name is counted all the same, or nothing stops the walk
        let motion = if complete {
            trail
                .iter()
                .try_fold(Affine::IDENTITY, |motion, (_, step)| {
                    (*step).map(|step| motion.then(&step))
                })
        } else {
            None
        };
        out.push((parts.join(" / "), motion));
    }

    /// The paths of the occurrences from the top down to a product definition: the name of the top
    /// product, then the name of each occurrence on the way. A chain that turns round, that goes
    /// beyond [`MAX_DEPTH`] levels or that reaches an occurrence with nothing above it ends where it
    /// stands and still gives its path.
    fn paths(
        &self,
        definition: usize,
        trail: &mut Vec<Step>,
        seen: &mut Vec<usize>,
        out: &mut Vec<Step>,
    ) {
        if out.len() > MAX_PATHS {
            return;
        }
        let above: &[usize] = self.placed.get(&definition).map_or(&[][..], Vec::as_slice);
        if above.is_empty() || seen.len() >= MAX_DEPTH {
            if !trail.is_empty() {
                self.emit(Some(definition), trail, above.is_empty(), out);
            }
            return;
        }
        for &occurrence in above {
            let parent = self
                .map
                .get(&occurrence)
                .and_then(|o| reference(o.args.get(3)));
            trail.push((
                self.occurrence_name(occurrence),
                self.occurrence_transform(occurrence),
            ));
            match parent {
                None => self.emit(None, trail, false, out),
                Some(p) if seen.contains(&p) => self.emit(Some(definition), trail, false, out),
                Some(p) => {
                    seen.push(p);
                    self.paths(p, trail, seen, out);
                    seen.pop();
                }
            }
            trail.pop();
        }
    }
}

/// The names of the solids given, in the same order, with the labels shown made different.
pub(super) fn solid_names(reader: &Reader<'_>, solids: &[usize]) -> Vec<StepNames> {
    let map = reader.map;
    let index = Index::new(reader);
    let styles = super::style::solid_styles(map, solids);
    let mut out: Vec<StepNames> = Vec::with_capacity(solids.len());
    for (solid, style) in solids.iter().zip(styles) {
        let mut names = StepNames {
            solid: map
                .get(solid)
                .map_or_else(String::new, |e| text(e.args.first())),
            colour: style.colour,
            layers: style.layers,
            coloured_faces: style.coloured_faces,
            ..StepNames::default()
        };
        let held = index.holders.get(solid).map_or(&[][..], Vec::as_slice);
        let found = held
            .iter()
            .find_map(|r| index.definition_of(*r).map(|d| (*r, d)));
        let (representation, definition) = match found {
            Some((r, d)) => (Some(r), Some(d)),
            None => (held.first().copied(), None),
        };
        if let Some(r) = representation {
            names.representation = map
                .get(&r)
                .map_or_else(String::new, |e| text(e.args.first()));
        }
        if let Some(d) = definition {
            names.definition = map
                .get(&d)
                .map_or_else(String::new, |e| text(e.args.first()));
            let (product, product_id) = index.product_of(d);
            names.product = product;
            names.product_id = product_id;
            let mut found: Vec<Step> = Vec::new();
            index.paths(d, &mut Vec::new(), &mut vec![d], &mut found);
            (names.occurrences, names.placements) = found.into_iter().unzip();
        }
        names.label = shown(&names);
        out.push(names);
    }
    make_different(&mut out);
    out
}

/// The name shown for a solid, before the repeats are told apart.
pub(super) fn shown(n: &StepNames) -> String {
    // an occurrence without a single name places the solid all the same; it does not name it
    if let Some(path) = n.occurrences.first().filter(|path| !path.is_empty()) {
        let ends_with_own = path
            .rsplit(" / ")
            .next()
            .is_some_and(|last| last == n.solid);
        return if n.solid.is_empty() || ends_with_own {
            path.clone()
        } else {
            format!("{path} ({})", n.solid)
        };
    }
    [&n.solid, &n.product, &n.product_id, &n.representation]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or_else(|| "solid".to_owned(), Clone::clone)
}

/// Gives each label that repeats an earlier one a number after it, ` (2)`, ` (3)`..., going on
/// when that name is taken too.
pub(super) fn make_different(names: &mut [StepNames]) {
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut next: BTreeMap<String, usize> = BTreeMap::new();
    for n in names.iter_mut() {
        if used.insert(n.label.clone()) {
            continue;
        }
        let base = n.label.clone();
        let counter = next.entry(base.clone()).or_insert(1);
        loop {
            *counter += 1;
            let candidate = format!("{base} ({counter})");
            if used.insert(candidate.clone()) {
                n.label = candidate;
                break;
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{read_step, read_step_names, StepLimits};
    use super::*;

    pub(in crate::step_import) fn limits() -> StepLimits {
        StepLimits::from_settings(&crate::config::Settings::defaults().mesh)
    }

    /// A tetrahedron as a `FACETED_BREP` named `name`, with its entities numbered from `base`;
    /// the number of the solid is `base + 100`.
    pub(in crate::step_import) fn tetra(base: usize, name: &str) -> Vec<String> {
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ];
        let faces: [[usize; 3]; 4] = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        let mut out = Vec::new();
        for (i, p) in points.iter().enumerate() {
            out.push(format!(
                "#{}=CARTESIAN_POINT('',({:?},{:?},{:?}));",
                base + i,
                p[0],
                p[1],
                p[2]
            ));
        }
        let mut list = Vec::new();
        for (k, f) in faces.iter().enumerate() {
            let refs: Vec<String> = f.iter().map(|i| format!("#{}", base + i)).collect();
            out.push(format!(
                "#{}=POLY_LOOP('',({}));",
                base + 10 + k,
                refs.join(",")
            ));
            out.push(format!(
                "#{}=FACE_OUTER_BOUND('',#{},.T.);",
                base + 20 + k,
                base + 10 + k
            ));
            out.push(format!("#{}=FACE('',(#{}));", base + 30 + k, base + 20 + k));
            list.push(format!("#{}", base + 30 + k));
        }
        out.push(format!(
            "#{}=CLOSED_SHELL('',({}));",
            base + 90,
            list.join(",")
        ));
        out.push(format!(
            "#{}=FACETED_BREP('{name}',#{});",
            base + 100,
            base + 90
        ));
        out
    }

    /// The product chain of a part: product, formation, definition, shape definition and the
    /// representation that lists the solid `solid`, numbered from `base`.
    pub(in crate::step_import) fn product(
        base: usize,
        id: &str,
        name: &str,
        solid: usize,
    ) -> Vec<String> {
        vec![
            format!("#{base}=PRODUCT('{id}','{name}','',());"),
            format!("#{}=PRODUCT_DEFINITION_FORMATION('','',#{base});", base + 1),
            format!(
                "#{}=PRODUCT_DEFINITION('design','',#{},$);",
                base + 2,
                base + 1
            ),
            format!(
                "#{}=PRODUCT_DEFINITION_SHAPE('','',#{});",
                base + 3,
                base + 2
            ),
            format!(
                "#{}=ADVANCED_BREP_SHAPE_REPRESENTATION('{name} shape',(#{solid}),$);",
                base + 4
            ),
            format!(
                "#{}=SHAPE_DEFINITION_REPRESENTATION(#{},#{});",
                base + 5,
                base + 3,
                base + 4
            ),
        ]
    }

    pub(in crate::step_import) fn file(parts: &[Vec<String>]) -> String {
        let mut s =
            String::from("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nENDSEC;\nDATA;\n");
        s.push_str("#9000=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n");
        for part in parts {
            for line in part {
                s.push_str(line);
                s.push('\n');
            }
        }
        s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        s
    }

    #[test]
    fn a_solid_keeps_its_names_and_is_shown_by_its_own() {
        let text = file(&[tetra(1000, "plate"), product(1300, "B-1", "Bracket", 1100)]);
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names.len(), 1);
        let n = &names[0];
        assert_eq!(n.solid, "plate");
        assert_eq!(n.representation, "Bracket shape");
        assert_eq!(n.product, "Bracket");
        assert_eq!(n.product_id, "B-1");
        assert_eq!(n.definition, "design");
        assert!(n.occurrences.is_empty());
        assert_eq!(n.label, "plate");
        let bodies = read_step(&text, &limits()).unwrap();
        assert_eq!(bodies[0].name, "plate");
    }

    #[test]
    fn a_solid_with_no_name_is_shown_by_its_product_then_its_identifier_then_as_solid() {
        let by_product = file(&[tetra(1000, ""), product(1300, "B-1", "Bracket", 1100)]);
        assert_eq!(
            read_step_names(&by_product, &limits()).unwrap()[0].label,
            "Bracket"
        );
        let by_id = file(&[tetra(1000, "  "), product(1300, "B-1", "", 1100)]);
        assert_eq!(read_step_names(&by_id, &limits()).unwrap()[0].label, "B-1");
        let by_shape = file(&[
            tetra(1000, ""),
            vec!["#1300=ADVANCED_BREP_SHAPE_REPRESENTATION('only shape',(#1100),$);".to_owned()],
        ]);
        assert_eq!(
            read_step_names(&by_shape, &limits()).unwrap()[0].label,
            "only shape"
        );
        let nothing = file(&[tetra(1000, "")]);
        let names = read_step_names(&nothing, &limits()).unwrap();
        assert_eq!(names[0].label, "solid");
        assert_eq!(read_step(&nothing, &limits()).unwrap()[0].name, "solid");
    }

    #[test]
    fn names_that_repeat_get_a_number_in_the_order_of_the_file_and_none_is_taken_twice() {
        let text = file(&[
            tetra(1000, "x"),
            tetra(2000, "x"),
            tetra(3000, "x (2)"),
            tetra(4000, ""),
        ]);
        let labels: Vec<String> = read_step_names(&text, &limits())
            .unwrap()
            .into_iter()
            .map(|n| n.label)
            .collect();
        assert_eq!(labels, ["x", "x (2)", "x (2) (2)", "solid"]);
        // the names of the bodies are the labels, and a second reading gives the same
        let bodies: Vec<String> = read_step(&text, &limits())
            .unwrap()
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(bodies, labels);
        let again = read_step_names(&text, &limits()).unwrap();
        assert_eq!(
            again.iter().map(|n| n.label.clone()).collect::<Vec<_>>(),
            labels
        );
        // the name that was given is kept as written
        assert_eq!(again[1].solid, "x");
        let many = file(&[tetra(1000, ""), tetra(2000, ""), tetra(3000, "")]);
        let labels: Vec<String> = read_step_names(&many, &limits())
            .unwrap()
            .into_iter()
            .map(|n| n.label)
            .collect();
        assert_eq!(labels, ["solid", "solid (2)", "solid (3)"]);
    }

    #[test]
    fn an_assembly_shows_the_path_of_its_first_occurrence_and_keeps_every_one() {
        let rack = vec![
            "#1500=PRODUCT('R','Rack','',());".to_owned(),
            "#1501=PRODUCT_DEFINITION_FORMATION('','',#1500);".to_owned(),
            "#1502=PRODUCT_DEFINITION('design','',#1501,$);".to_owned(),
            "#1510=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','Left shelf','',#1502,#1302,$);".to_owned(),
            "#1511=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#1502,#1302,$);".to_owned(),
        ];
        let text = file(&[
            tetra(1000, "plate"),
            product(1300, "B-1", "Shelf", 1100),
            rack,
        ]);
        let n = &read_step_names(&text, &limits()).unwrap()[0];
        // the second occurrence has no name: its identifier is the name
        assert_eq!(n.occurrences, ["Rack / Left shelf", "Rack / 2"]);
        assert_eq!(n.label, "Rack / Left shelf (plate)");
        // a solid named as the end of the path is not named twice
        let same = file(&[
            tetra(1000, "Left shelf"),
            product(1300, "B-1", "Shelf", 1100),
            vec![
                "#1500=PRODUCT('R','Rack','',());".to_owned(),
                "#1501=PRODUCT_DEFINITION_FORMATION('','',#1500);".to_owned(),
                "#1502=PRODUCT_DEFINITION('design','',#1501,$);".to_owned(),
                "#1510=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','Left shelf','',#1502,#1302,$);"
                    .to_owned(),
            ],
        ]);
        assert_eq!(
            read_step_names(&same, &limits()).unwrap()[0].label,
            "Rack / Left shelf"
        );
        // an assembly of two levels
        let deep = file(&[
            tetra(1000, ""),
            product(1300, "B-1", "Bolt", 1100),
            vec![
                "#1400=PRODUCT('S','Shelf','',());".to_owned(),
                "#1401=PRODUCT_DEFINITION_FORMATION('','',#1400);".to_owned(),
                "#1402=PRODUCT_DEFINITION('design','',#1401,$);".to_owned(),
                "#1410=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','Bolt 1','',#1402,#1302,$);".to_owned(),
                "#1500=PRODUCT('R','Rack','',());".to_owned(),
                "#1501=PRODUCT_DEFINITION_FORMATION('','',#1500);".to_owned(),
                "#1502=PRODUCT_DEFINITION('design','',#1501,$);".to_owned(),
                "#1510=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','Shelf A','',#1502,#1402,$);".to_owned(),
            ],
        ]);
        let n = &read_step_names(&deep, &limits()).unwrap()[0];
        assert_eq!(n.occurrences, ["Rack / Shelf A / Bolt 1"]);
        assert_eq!(n.label, "Rack / Shelf A / Bolt 1");
    }

    #[test]
    fn a_chain_of_occurrences_that_turns_round_or_leads_nowhere_ends_and_does_not_fail_the_reading()
    {
        let looped = vec![
            "#1400=PRODUCT('S','Shelf','',());".to_owned(),
            "#1401=PRODUCT_DEFINITION_FORMATION('','',#1400);".to_owned(),
            "#1402=PRODUCT_DEFINITION('design','',#1401,$);".to_owned(),
            "#1410=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','a','',#1402,#1302,$);".to_owned(),
            "#1411=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','b','',#1302,#1402,$);".to_owned(),
            "#1412=NEXT_ASSEMBLY_USAGE_OCCURRENCE('3','c','',#7777,#1302,$);".to_owned(),
            "#1413=NEXT_ASSEMBLY_USAGE_OCCURRENCE('4','d','',$,#1302,$);".to_owned(),
        ];
        let text = file(&[
            tetra(1000, "plate"),
            product(1300, "B-1", "Part", 1100),
            looped,
        ]);
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names.len(), 1);
        assert!(names[0].occurrences.len() <= MAX_PATHS);
        assert!(!names[0].label.is_empty());
        assert_eq!(read_step(&text, &limits()).unwrap().len(), 1);
        // a representation or a shape definition that points at things that are not there
        let broken = file(&[
            tetra(1000, "plate"),
            vec![
                "#1300=ADVANCED_BREP_SHAPE_REPRESENTATION('s',(#1100,#8888,'text',$),$);"
                    .to_owned(),
                "#1301=SHAPE_DEFINITION_REPRESENTATION(#9999,#1300);".to_owned(),
                "#1302=SHAPE_DEFINITION_REPRESENTATION($,*);".to_owned(),
                "#1303=PRODUCT_DEFINITION_SHAPE('','',#7);".to_owned(),
            ],
        ]);
        assert_eq!(
            read_step_names(&broken, &limits()).unwrap()[0].label,
            "plate"
        );
    }

    #[test]
    fn the_escapes_of_step_are_read_and_the_names_are_cleaned_and_cut() {
        assert_eq!(decode(r"Bo\X2\00E9\X0\ite"), "Bo\u{e9}ite");
        assert_eq!(decode(r"\X2\00E900E8\X0\"), "\u{e9}\u{e8}");
        assert_eq!(decode(r"\X4\0001F600\X0\!"), "\u{1F600}!");
        assert_eq!(decode(r"caf\X\E9"), "caf\u{e9}");
        // what is not a well-formed escape stays as it is
        assert_eq!(decode(r"a\b"), r"a\b");
        assert_eq!(decode(r"\X2\00E\X0\"), r"\X2\00E\X0\");
        assert_eq!(decode(r"\X2\00E9"), r"\X2\00E9");
        assert_eq!(decode(r"\X\Z9"), r"\X\Z9");
        assert_eq!(decode(r"\X\"), r"\X\");
        assert_eq!(decode("end\\"), "end\\");
        assert_eq!(clean(" a\tb\n "), "a b");
        assert_eq!(clean(&"x".repeat(500)).chars().count(), MAX_CHARS);
        let text = file(&[
            tetra(1000, r"Bo\X2\00E9\X0\ite"),
            tetra(2000, "Bo\u{e9}ite"),
        ]);
        let labels: Vec<String> = read_step_names(&text, &limits())
            .unwrap()
            .into_iter()
            .map(|n| n.label)
            .collect();
        assert_eq!(labels, ["Bo\u{e9}ite", "Bo\u{e9}ite (2)"]);
    }

    #[test]
    fn a_file_that_is_cut_short_is_refused_by_the_reading_and_not_by_a_panic() {
        let text = file(&[tetra(1000, "plate"), product(1300, "B-1", "Bracket", 1100)]);
        for cut in [0, 20, 200, 500, text.len() / 2, text.len() - 30] {
            let mut end = cut;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            // either a refusal or a reading: never a panic
            let _ = read_step_names(&text[..end], &limits());
            let _ = read_step(&text[..end], &limits());
        }
        assert!(read_step_names("ISO-10303-21;\nDATA;\n#1=PRODUCT('a'", &limits()).is_err());
    }

    #[test]
    fn an_assembly_without_names_is_not_walked_for_ever() {
        // thirty levels, each placed twice in the one above, and not one name: 2^30 paths
        let mut levels = Vec::new();
        let mut child = 1302;
        for k in 0..30 {
            let base = 5000 + 10 * k;
            levels.push(format!("#{base}=PRODUCT('','','',());"));
            levels.push(format!(
                "#{}=PRODUCT_DEFINITION_FORMATION('','',#{base});",
                base + 1
            ));
            levels.push(format!(
                "#{}=PRODUCT_DEFINITION('design','',#{},$);",
                base + 2,
                base + 1
            ));
            for n in 3..5 {
                levels.push(format!(
                    "#{}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#{},#{child},$);",
                    base + n,
                    base + 2
                ));
            }
            child = base + 2;
        }
        let text = file(&[tetra(1000, "plate"), product(1300, "", "", 1100), levels]);
        let names = read_step_names(&text, &limits()).unwrap();
        // the places are kept although they have no name, and no more than the most
        assert!(!names[0].occurrences.is_empty());
        assert!(names[0].occurrences.len() <= MAX_PATHS + 1);
        assert_eq!(names[0].label, "plate");
    }
}
