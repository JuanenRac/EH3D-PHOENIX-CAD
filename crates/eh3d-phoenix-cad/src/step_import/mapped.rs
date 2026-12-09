// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/mapped.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The places that mapped items give the solids of a STEP file.
//!
//! Some files repeat a part without a product structure: a `REPRESENTATION_MAP` names an origin
//! placement and the representation that holds the solid, and each `MAPPED_ITEM` of another
//! representation puts what it maps at its target placement. The part is moved so that the origin
//! falls on the target, and a representation that is itself mapped is followed up to the one that
//! no map uses.
//!
//! Only a target that is an `AXIS2_PLACEMENT_3D` is taken, so the motion is a turn and a shift. A
//! target of another kind (a `CARTESIAN_TRANSFORMATION_OPERATOR_3D`, which can scale or mirror), a
//! placement that cannot be read, a chain that turns round or goes deeper than [`MAX_DEPTH`] and a
//! solid with more than [`MAX_PATHS`] places give no motion, and nothing is guessed in their place.
//! These places are looked for only with `mesh.step_place_occurrences` on, and only for a solid
//! that no occurrence of a product places.
//!
//! A `MAPPED_ITEM` that a `STYLED_ITEM` paints gives its colour to the places it makes; on a path
//! of several mapped items the painted one that is highest wins. Faces with a colour of their own
//! keep it.

use std::collections::BTreeMap;

use super::names::{reference, text, MAX_DEPTH, MAX_PATHS};
use super::place::Affine;
use super::{Arg, Reader};

/// A path of mapped items from the top down, its motion and its colour.
type Path = (Vec<String>, Option<Affine>, Option<[u8; 3]>);

/// One place of a solid.
pub(super) struct Place {
    /// The path as it is told.
    pub path: String,
    /// The motion that carries the solid there.
    pub motion: Option<Affine>,
    /// The colour that the mapped items of the path give it.
    pub colour: Option<[u8; 3]>,
}

/// What the file says about representations and maps.
pub(super) struct Mapped<'a, 'm> {
    reader: &'a Reader<'m>,
    /// For each item, the representations that list it.
    holders: BTreeMap<usize, Vec<usize>>,
    /// For each representation, the maps of it.
    maps: BTreeMap<usize, Vec<usize>>,
    /// For each map, the mapped items that use it.
    uses: BTreeMap<usize, Vec<usize>>,
    /// The colour of each mapped item that has one.
    colours: BTreeMap<usize, [u8; 3]>,
}

impl<'a, 'm> Mapped<'a, 'm> {
    pub(super) fn new(reader: &'a Reader<'m>) -> Mapped<'a, 'm> {
        let mut out = Mapped {
            reader,
            holders: BTreeMap::new(),
            maps: BTreeMap::new(),
            uses: BTreeMap::new(),
            colours: super::style::item_colours(reader.map, &["MAPPED_ITEM"]),
        };
        for (id, e) in reader.map {
            let name = e.name.as_str();
            if name == "REPRESENTATION_MAP" {
                if let Some(representation) = reference(e.args.get(1)) {
                    out.maps.entry(representation).or_default().push(*id);
                }
            } else if name == "MAPPED_ITEM" {
                if let Some(map) = reference(e.args.get(1)) {
                    out.uses.entry(map).or_default().push(*id);
                }
            } else if name.ends_with("REPRESENTATION")
                && name != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
            {
                if let Some(Arg::List(items)) = e.args.get(1) {
                    for item in items {
                        if let Arg::Ref(item) = item {
                            out.holders.entry(*item).or_default().push(*id);
                        }
                    }
                }
            }
        }
        out
    }

    /// The motion of one mapped item: its map's origin carried onto its target.
    fn motion(&self, item: usize) -> Option<Affine> {
        let map = self.reader.map;
        let item = map.get(&item)?;
        let source = map.get(&reference(item.args.get(1))?)?;
        let origin = self.reader.frame(reference(source.args.first())?).ok()?;
        let target = self.reader.frame(reference(item.args.get(2))?).ok()?;
        Some(Affine::between(&origin, &target))
    }

    /// Adds to `out` the paths by which a representation is mapped; `below` are the names and the
    /// motion from the solid up to it. Nothing is added for a representation that no item maps.
    fn walk(
        &self,
        representation: usize,
        below: &Path,
        seen: &mut Vec<usize>,
        out: &mut Vec<Path>,
    ) {
        for map in self.maps.get(&representation).into_iter().flatten() {
            for item in self.uses.get(map).into_iter().flatten() {
                for parent in self.holders.get(item).into_iter().flatten() {
                    // one more than the most, so that too many places are seen and refused
                    if out.len() > MAX_PATHS {
                        return;
                    }
                    let own = self
                        .reader
                        .map
                        .get(item)
                        .map_or_else(String::new, |e| text(e.args.first()));
                    let mut names = below.0.clone();
                    names.insert(
                        0,
                        if own.is_empty() {
                            "item".to_owned()
                        } else {
                            own
                        },
                    );
                    let motion = below.1.and_then(|a| self.motion(*item).map(|b| a.then(&b)));
                    // the walk goes up, so a higher item's colour replaces the one below
                    let colour = self.colours.get(item).copied().or(below.2);
                    let path = (names, motion, colour);
                    if seen.contains(parent) || seen.len() >= MAX_DEPTH {
                        out.push((path.0, None, path.2));
                        continue;
                    }
                    let before = out.len();
                    seen.push(*parent);
                    self.walk(*parent, &path, seen, out);
                    seen.pop();
                    if out.len() == before {
                        out.push(path);
                    }
                }
            }
        }
    }

    /// The places that mapped items give a solid.
    pub(super) fn places(&self, solid: usize) -> Vec<Place> {
        let mut out = Vec::new();
        for representation in self.holders.get(&solid).into_iter().flatten() {
            let below = (Vec::new(), Some(Affine::IDENTITY), None);
            self.walk(
                *representation,
                &below,
                &mut vec![*representation],
                &mut out,
            );
        }
        let too_many = out.len() > MAX_PATHS;
        out.truncate(MAX_PATHS);
        out.into_iter()
            .map(|(names, motion, colour)| Place {
                path: names.join(" / "),
                motion: motion.filter(|_| !too_many),
                colour,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::names::tests::{file, limits, tetra};
    use super::super::{read_step, read_step_names, StepLimits};
    use crate::interchange::Body;

    fn placed() -> StepLimits {
        StepLimits {
            place: true,
            ..limits()
        }
    }

    /// The tetrahedron `plate` in the representation `#2000`, mapped from the placement `#2001`.
    fn part() -> Vec<Vec<String>> {
        vec![
            tetra(1000, "plate"),
            vec![
                "#2000=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1100,#2001),$);".to_owned(),
                "#2001=AXIS2_PLACEMENT_3D('',#2002,$,$);".to_owned(),
                "#2002=CARTESIAN_POINT('',(0.0,0.0,0.0));".to_owned(),
                "#2003=REPRESENTATION_MAP(#2001,#2000);".to_owned(),
            ],
        ]
    }

    /// A mapped item numbered `base` of the map `#2003`, at `(x, 0, 0)` millimetres.
    fn item(base: usize, name: &str, x: f64) -> Vec<String> {
        vec![
            format!("#{base}=MAPPED_ITEM('{name}',#2003,#{});", base + 1),
            format!("#{}=AXIS2_PLACEMENT_3D('',#{},$,$);", base + 1, base + 2),
            format!("#{}=CARTESIAN_POINT('',({x:?},0.0,0.0));", base + 2),
        ]
    }

    fn low_x(body: &Body) -> i64 {
        body.mesh
            .vertices
            .iter()
            .map(|v| (v[0] / 1.0e6).round() as i64)
            .min()
            .unwrap()
    }

    #[test]
    fn each_mapped_item_is_one_solid_at_its_target_and_only_with_the_placements_on() {
        let mut parts = part();
        parts.push(item(3000, "left", 100.0));
        parts.push(item(3010, "right", 200.0));
        parts.push(vec![
            "#3100=SHAPE_REPRESENTATION('top',(#3000,#3010),$);".to_owned()
        ]);
        let text = file(&parts);
        let own = read_step(&text, &limits()).unwrap();
        assert_eq!(
            (own.len(), own[0].name.as_str(), low_x(&own[0])),
            (1, "plate", 0)
        );
        assert!(read_step_names(&text, &limits()).unwrap()[0]
            .occurrences
            .is_empty());
        let bodies = read_step(&text, &placed()).unwrap();
        let told: Vec<(&str, i64)> = bodies.iter().map(|b| (b.name.as_str(), low_x(b))).collect();
        assert_eq!(told, [("left (plate)", 100), ("right (plate)", 200)]);
        assert!(bodies.iter().all(|b| b.mesh.check_closed().is_ok()));
    }

    #[test]
    fn a_map_of_a_mapped_representation_adds_the_two_motions() {
        let mut parts = part();
        parts.push(item(3000, "bolt", 10.0));
        parts.push(vec![
            "#3100=SHAPE_REPRESENTATION('shelf',(#3000),$);".to_owned(),
            "#3101=REPRESENTATION_MAP(#2001,#3100);".to_owned(),
            "#3102=MAPPED_ITEM('shelf',#3101,#3103);".to_owned(),
            "#3103=AXIS2_PLACEMENT_3D('',#3104,$,$);".to_owned(),
            "#3104=CARTESIAN_POINT('',(100.0,0.0,0.0));".to_owned(),
            "#3105=SHAPE_REPRESENTATION('rack',(#3102),$);".to_owned(),
        ]);
        let bodies = read_step(&file(&parts), &placed()).unwrap();
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].name, "shelf / bolt (plate)");
        assert_eq!(low_x(&bodies[0]), 110);
    }

    #[test]
    fn a_scale_a_mirror_or_a_map_that_turns_round_is_refused_and_never_guessed() {
        let mut scaled = part();
        scaled.push(vec![
            "#3000=MAPPED_ITEM('big',#2003,#3001);".to_owned(),
            "#3001=CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,$,#2002,2.0,$);".to_owned(),
            "#3100=SHAPE_REPRESENTATION('top',(#3000),$);".to_owned(),
        ]);
        let mut looped = part();
        looped.push(item(3000, "bolt", 10.0));
        looped.push(vec![
            "#3100=SHAPE_REPRESENTATION('a',(#3000,#3102),$);".to_owned(),
            "#3101=REPRESENTATION_MAP(#2001,#3100);".to_owned(),
            "#3102=MAPPED_ITEM('self',#3101,#2001);".to_owned(),
        ]);
        for parts in [scaled, looped] {
            let text = file(&parts);
            assert_eq!(read_step(&text, &limits()).unwrap().len(), 1);
            let why = read_step(&text, &placed()).unwrap_err();
            assert!(why.contains("does not say"), "{why}");
        }
    }

    /// A style that paints the item `item` with the colour `rgb`, numbered from `base`.
    fn paint(base: usize, rgb: &str, item: usize) -> Vec<String> {
        vec![
            format!("#{base}=COLOUR_RGB('',{rgb});"),
            format!("#{}=FILL_AREA_STYLE_COLOUR('',#{base});", base + 1),
            format!("#{}=FILL_AREA_STYLE('',(#{}));", base + 2, base + 1),
            format!("#{}=SURFACE_STYLE_FILL_AREA(#{});", base + 3, base + 2),
            format!("#{}=SURFACE_SIDE_STYLE('',(#{}));", base + 4, base + 3),
            format!("#{}=SURFACE_STYLE_USAGE(.BOTH.,#{});", base + 5, base + 4),
            format!(
                "#{}=PRESENTATION_STYLE_ASSIGNMENT((#{}));",
                base + 6,
                base + 5
            ),
            format!("#{}=STYLED_ITEM('',(#{}),#{item});", base + 7, base + 6),
        ]
    }

    #[test]
    fn a_painted_mapped_item_colours_its_place_and_the_higher_one_wins() {
        let mut parts = part();
        parts.push(item(3000, "left", 100.0));
        parts.push(item(3010, "right", 200.0));
        parts.push(vec![
            "#3100=SHAPE_REPRESENTATION('top',(#3000,#3010),$);".to_owned()
        ]);
        parts.push(paint(4000, "1.0,0.0,0.0", 3000));
        let text = file(&parts);
        let colours = |text: &str, limits: &StepLimits| -> Vec<Option<[u8; 3]>> {
            read_step_names(text, limits)
                .unwrap()
                .iter()
                .map(|n| n.colour)
                .collect()
        };
        assert_eq!(colours(&text, &limits()), [None]);
        assert_eq!(colours(&text, &placed()), [Some([255, 0, 0]), None]);
        // a shelf painted blue that holds the red bolt: the shelf is higher
        let mut nested = part();
        nested.push(item(3000, "bolt", 10.0));
        nested.push(vec![
            "#3100=SHAPE_REPRESENTATION('shelf',(#3000),$);".to_owned(),
            "#3101=REPRESENTATION_MAP(#2001,#3100);".to_owned(),
            "#3102=MAPPED_ITEM('shelf',#3101,#2001);".to_owned(),
            "#3105=SHAPE_REPRESENTATION('rack',(#3102),$);".to_owned(),
        ]);
        nested.push(paint(4000, "1.0,0.0,0.0", 3000));
        assert_eq!(colours(&file(&nested), &placed()), [Some([255, 0, 0])]);
        nested.push(paint(4100, "0.0,0.0,1.0", 3102));
        assert_eq!(colours(&file(&nested), &placed()), [Some([0, 0, 255])]);
    }

    #[test]
    fn more_places_than_the_most_are_refused() {
        let mut parts = part();
        let mut list = Vec::new();
        for k in 0..=super::MAX_PATHS {
            parts.push(item(3000 + 10 * k, "x", k as f64));
            list.push(format!("#{}", 3000 + 10 * k));
        }
        parts.push(vec![format!(
            "#8000=SHAPE_REPRESENTATION('top',({}),$);",
            list.join(",")
        )]);
        assert!(read_step(&file(&parts), &placed()).is_err());
    }
}
