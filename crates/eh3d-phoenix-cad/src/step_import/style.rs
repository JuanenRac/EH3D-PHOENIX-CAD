// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/style.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The colours and the layers that a STEP file gives its solids.
//!
//! A STEP file paints a solid with a `STYLED_ITEM` (or an `OVER_RIDING_STYLED_ITEM`) whose item is
//! the solid and whose styles go down a fixed chain: the `PRESENTATION_STYLE_ASSIGNMENT`, a
//! `SURFACE_STYLE_USAGE`, a `SURFACE_SIDE_STYLE` and then either a `SURFACE_STYLE_FILL_AREA` (with
//! its `FILL_AREA_STYLE` and `FILL_AREA_STYLE_COLOUR`) or a `SURFACE_STYLE_RENDERING`, which end in
//! a `COLOUR_RGB` (three numbers from 0 to 1) or a `DRAUGHTING_PRE_DEFINED_COLOUR` (one of eight
//! names). A `PRESENTATION_LAYER_ASSIGNMENT` names a layer and lists the items that are on it.
//!
//! The rules are fixed, so that a file gives the same answer every time it is read:
//!
//! * the colour of a solid is the first one (in the order of the entities) of the styled items whose
//!   item is the solid; a colour that cannot be read (a number outside 0 to 1, a name that is not
//!   one of the eight, a link that leads nowhere) is not guessed and counts as no colour;
//! * a face that has a colour of its own is counted, never mixed into the colour of the solid;
//! * the layers of a solid are those that list the solid itself or one of its styled items, in the
//!   order of the file, each once, and no more than [`MAX_LAYERS`] of them;
//! * the colour of a styled `MAPPED_ITEM` is that of the places it makes, read only when the
//!   placements are (`mesh.step_place_occurrences`); see the module `mapped`.
//!
//! Reading the styles never fails the reading of the solids.

use std::collections::BTreeMap;

use super::names::{reference, text};
use super::{Arg, Entity};

/// The most layers that are kept for one solid.
pub const MAX_LAYERS: usize = 16;

/// The most styles or elements that are followed from one entity.
const MAX_LINKS: usize = 64;

/// What a file says about the colour and the layers of one solid.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Style {
    /// The colour of the solid, as red, green and blue from 0 to 255.
    pub colour: Option<[u8; 3]>,
    /// The layers the solid is on.
    pub layers: Vec<String>,
    /// How many of its faces have a colour of their own.
    pub coloured_faces: usize,
}

/// The references of a list argument, no more than [`MAX_LINKS`].
fn links(arg: Option<&Arg>) -> impl Iterator<Item = usize> + '_ {
    let items: &[Arg] = match arg {
        Some(Arg::List(v)) => v,
        _ => &[],
    };
    items
        .iter()
        .filter_map(|a| match a {
            Arg::Ref(r) => Some(*r),
            _ => None,
        })
        .take(MAX_LINKS)
}

fn number(arg: Option<&Arg>) -> Option<f64> {
    match arg {
        Some(Arg::Num(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

/// The colour that a `COLOUR_RGB` or a `DRAUGHTING_PRE_DEFINED_COLOUR` says.
fn colour(map: &BTreeMap<usize, Entity>, id: usize) -> Option<[u8; 3]> {
    let e = map.get(&id)?;
    match e.name.as_str() {
        "COLOUR_RGB" => {
            let mut out = [0u8; 3];
            for (k, slot) in out.iter_mut().enumerate() {
                let v = number(e.args.get(k + 1))?;
                if !(0.0..=1.0).contains(&v) {
                    return None;
                }
                *slot = (v * 255.0).round() as u8;
            }
            Some(out)
        }
        "DRAUGHTING_PRE_DEFINED_COLOUR" => match text(e.args.first()).to_lowercase().as_str() {
            "red" => Some([255, 0, 0]),
            "green" => Some([0, 255, 0]),
            "blue" => Some([0, 0, 255]),
            "yellow" => Some([255, 255, 0]),
            "cyan" => Some([0, 255, 255]),
            "magenta" => Some([255, 0, 255]),
            "black" => Some([0, 0, 0]),
            "white" => Some([255, 255, 255]),
            _ => None,
        },
        _ => None,
    }
}

/// The colour of one element of a `SURFACE_SIDE_STYLE`.
fn element_colour(map: &BTreeMap<usize, Entity>, id: usize) -> Option<[u8; 3]> {
    let e = map.get(&id)?;
    match e.name.as_str() {
        "SURFACE_STYLE_FILL_AREA" => {
            let fill = map.get(&reference(e.args.first())?)?;
            if fill.name != "FILL_AREA_STYLE" {
                return None;
            }
            links(fill.args.get(1)).find_map(|r| {
                let c = map.get(&r)?;
                (c.name == "FILL_AREA_STYLE_COLOUR")
                    .then(|| colour(map, reference(c.args.get(1))?))
                    .flatten()
            })
        }
        "SURFACE_STYLE_RENDERING" | "SURFACE_STYLE_RENDERING_WITH_PROPERTIES" => {
            colour(map, reference(e.args.get(1))?)
        }
        _ => None,
    }
}

/// The colour that one presentation style says.
fn style_colour(map: &BTreeMap<usize, Entity>, id: usize) -> Option<[u8; 3]> {
    let e = map.get(&id)?;
    if !matches!(
        e.name.as_str(),
        "PRESENTATION_STYLE_ASSIGNMENT" | "PRESENTATION_STYLE_BY_CONTEXT"
    ) {
        return None;
    }
    links(e.args.first()).find_map(|usage| {
        let u = map.get(&usage)?;
        if u.name != "SURFACE_STYLE_USAGE" {
            return None;
        }
        let side = map.get(&reference(u.args.get(1))?)?;
        if side.name != "SURFACE_SIDE_STYLE" {
            return None;
        }
        links(side.args.get(1)).find_map(|element| element_colour(map, element))
    })
}

/// The colour of a styled item, from the first of its styles that has one.
fn styled_colour(map: &BTreeMap<usize, Entity>, styled: &Entity) -> Option<[u8; 3]> {
    links(styled.args.get(1)).find_map(|style| style_colour(map, style))
}

/// The faces of a solid: those of its outer shell and of its voids.
fn faces_of(map: &BTreeMap<usize, Entity>, solid: &Entity) -> Vec<usize> {
    let mut shells: Vec<usize> = reference(solid.args.get(1)).into_iter().collect();
    if solid.name == "BREP_WITH_VOIDS" {
        shells.extend(links(solid.args.get(2)));
    }
    let mut faces = Vec::new();
    for shell in shells {
        let Some(mut e) = map.get(&shell) else {
            continue;
        };
        if e.name == "ORIENTED_CLOSED_SHELL" {
            match reference(e.args.get(2)).and_then(|r| map.get(&r)) {
                Some(inner) => e = inner,
                None => continue,
            }
        }
        if e.name == "CLOSED_SHELL" {
            if let Some(Arg::List(items)) = e.args.get(1) {
                faces.extend(items.iter().filter_map(|a| match a {
                    Arg::Ref(r) => Some(*r),
                    _ => None,
                }));
            }
        }
    }
    faces
}

/// The colour of every face that has one of its own: the first (in the order of the entities)
/// styled item of the face whose colour can be read.
pub(super) fn face_colours(map: &BTreeMap<usize, Entity>) -> BTreeMap<usize, [u8; 3]> {
    item_colours(map, &["ADVANCED_FACE", "FACE_SURFACE", "FACE"])
}

/// The colour of every item of one of the `kinds` that has one of its own.
pub(super) fn item_colours(
    map: &BTreeMap<usize, Entity>,
    kinds: &[&str],
) -> BTreeMap<usize, [u8; 3]> {
    let mut out = BTreeMap::new();
    for e in map.values() {
        if !matches!(e.name.as_str(), "STYLED_ITEM" | "OVER_RIDING_STYLED_ITEM") {
            continue;
        }
        let Some(item) = reference(e.args.get(2)) else {
            continue;
        };
        let wanted = map
            .get(&item)
            .is_some_and(|f| kinds.contains(&f.name.as_str()));
        if !wanted || out.contains_key(&item) {
            continue;
        }
        if let Some(c) = styled_colour(map, e) {
            out.insert(item, c);
        }
    }
    out
}

/// The colour and the layers of the solids given, in the same order.
pub(super) fn solid_styles(map: &BTreeMap<usize, Entity>, solids: &[usize]) -> Vec<Style> {
    // the styled items of each item, and the layers each item is on, in the order of the file
    let mut styled: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut layers: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (id, e) in map {
        match e.name.as_str() {
            "STYLED_ITEM" | "OVER_RIDING_STYLED_ITEM" => {
                if let Some(item) = reference(e.args.get(2)) {
                    styled.entry(item).or_default().push(*id);
                }
            }
            "PRESENTATION_LAYER_ASSIGNMENT" => {
                let name = text(e.args.first());
                if name.is_empty() {
                    continue;
                }
                if let Some(Arg::List(items)) = e.args.get(2) {
                    for item in items {
                        if let Arg::Ref(r) = item {
                            layers.entry(*r).or_default().push(name.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let own_colour = |item: usize| -> Option<[u8; 3]> {
        styled
            .get(&item)?
            .iter()
            .find_map(|s| styled_colour(map, map.get(s)?))
    };
    solids
        .iter()
        .map(|solid| {
            let mut out = Style {
                colour: own_colour(*solid),
                ..Style::default()
            };
            if let Some(e) = map.get(solid) {
                out.coloured_faces = faces_of(map, e)
                    .into_iter()
                    .filter(|f| own_colour(*f).is_some())
                    .count();
            }
            let mut on: Vec<usize> = vec![*solid];
            on.extend(styled.get(solid).into_iter().flatten().copied());
            for item in on {
                for name in layers.get(&item).into_iter().flatten() {
                    if out.layers.len() < MAX_LAYERS && !out.layers.contains(name) {
                        out.layers.push(name.clone());
                    }
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::names::tests::{file, limits, product, tetra};
    use super::super::{read_step, read_step_names};

    /// The chain of a colour from a `COLOUR_RGB` (`colour`) up to the style assignment, numbered
    /// from `base`; the assignment is `base + 6`.
    fn chain(base: usize, colour: &str) -> Vec<String> {
        vec![
            format!("#{base}={colour};"),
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
        ]
    }

    fn styled(id: usize, assignment: usize, item: usize) -> String {
        format!("#{id}=STYLED_ITEM('',(#{assignment}),#{item});")
    }

    #[test]
    fn a_solid_has_the_colour_its_styled_item_says_and_a_file_with_none_has_no_colour() {
        let mut parts = vec![tetra(1000, "plate")];
        let mut paint = chain(1400, "COLOUR_RGB('',1.0,0.0,0.5)");
        paint.push(styled(1407, 1406, 1100));
        parts.push(paint);
        let n = &read_step_names(&file(&parts), &limits()).unwrap()[0];
        assert_eq!(n.colour, Some([255, 0, 128]));
        assert!(n.layers.is_empty());
        assert_eq!(n.coloured_faces, 0);
        // the colour reaches the bodies the readers give
        let body = &read_step(&file(&parts), &limits()).unwrap()[0];
        assert_eq!(body.names.as_ref().unwrap().colour, Some([255, 0, 128]));
        // no styled item: no colour
        let plain = file(&[tetra(1000, "plate")]);
        let n = &read_step_names(&plain, &limits()).unwrap()[0];
        assert_eq!((n.colour, n.layers.len(), n.coloured_faces), (None, 0, 0));
    }

    #[test]
    fn the_eight_named_colours_are_read_and_another_name_is_not_guessed() {
        let expected = [
            ("red", [255, 0, 0]),
            ("green", [0, 255, 0]),
            ("blue", [0, 0, 255]),
            ("yellow", [255, 255, 0]),
            ("cyan", [0, 255, 255]),
            ("magenta", [255, 0, 255]),
            ("black", [0, 0, 0]),
            ("WHITE", [255, 255, 255]),
        ];
        for (name, rgb) in expected {
            let mut paint = chain(1400, &format!("DRAUGHTING_PRE_DEFINED_COLOUR('{name}')"));
            paint.push(styled(1407, 1406, 1100));
            let text = file(&[tetra(1000, "plate"), paint]);
            let n = &read_step_names(&text, &limits()).unwrap()[0];
            assert_eq!(n.colour, Some(rgb), "{name}");
        }
        let mut paint = chain(1400, "DRAUGHTING_PRE_DEFINED_COLOUR('orange')");
        paint.push(styled(1407, 1406, 1100));
        let text = file(&[tetra(1000, "plate"), paint]);
        assert_eq!(read_step_names(&text, &limits()).unwrap()[0].colour, None);
    }

    #[test]
    fn a_colour_outside_zero_to_one_or_a_broken_chain_is_no_colour_and_never_a_failure() {
        for bad in [
            "COLOUR_RGB('',1.5,0.0,0.0)",
            "COLOUR_RGB('',-0.1,0.0,0.0)",
            "COLOUR_RGB('',0.5,0.5)",
            "COLOUR_RGB('','a',0.5,0.5)",
            "COLOUR_RGB('',$,0.5,0.5)",
        ] {
            let mut paint = chain(1400, bad);
            paint.push(styled(1407, 1406, 1100));
            let text = file(&[tetra(1000, "plate"), paint]);
            let n = &read_step_names(&text, &limits()).unwrap()[0];
            assert_eq!(n.colour, None, "{bad}");
        }
        let broken = vec![
            "#1400=STYLED_ITEM('',(#9999,$,'x',#1401),#1100);".to_owned(),
            "#1401=PRESENTATION_STYLE_ASSIGNMENT((#1402,#1401));".to_owned(),
            "#1402=SURFACE_STYLE_USAGE(.BOTH.,#1402);".to_owned(),
            "#1403=STYLED_ITEM('',$,#1100);".to_owned(),
            "#1404=STYLED_ITEM('',(#1401));".to_owned(),
            "#1405=PRESENTATION_LAYER_ASSIGNMENT($,$,$);".to_owned(),
        ];
        let text = file(&[tetra(1000, "plate"), broken]);
        let n = &read_step_names(&text, &limits()).unwrap()[0];
        assert_eq!((n.colour, n.layers.len()), (None, 0));
    }

    #[test]
    fn a_rendering_style_gives_a_colour_and_the_first_styled_item_with_a_colour_wins() {
        let rendering = vec![
            "#1400=COLOUR_RGB('',0.0,1.0,0.0);".to_owned(),
            "#1401=SURFACE_STYLE_RENDERING_WITH_PROPERTIES(.NORMAL_SHADING.,#1400,(),$);"
                .to_owned(),
            "#1402=SURFACE_SIDE_STYLE('',(#1401));".to_owned(),
            "#1403=SURFACE_STYLE_USAGE(.BOTH.,#1402);".to_owned(),
            "#1404=PRESENTATION_STYLE_ASSIGNMENT((#1403));".to_owned(),
            // a styled item with no colour comes first and does not hide the next one
            "#1405=STYLED_ITEM('',(#1404),#9999);".to_owned(),
            "#1406=STYLED_ITEM('',(),#1100);".to_owned(),
            "#1407=OVER_RIDING_STYLED_ITEM('',(#1404),#1100,#1406);".to_owned(),
        ];
        let mut red = chain(1500, "COLOUR_RGB('',1.0,0.0,0.0)");
        red.push(styled(1507, 1506, 1100));
        let text = file(&[tetra(1000, "plate"), rendering, red]);
        let n = &read_step_names(&text, &limits()).unwrap()[0];
        // the over-riding item (#1407) comes before the styled item of the red chain (#1507)
        assert_eq!(n.colour, Some([0, 255, 0]));
    }

    #[test]
    fn two_solids_have_each_their_colour_and_their_layers_once_in_the_order_of_the_file() {
        let mut red = chain(1400, "COLOUR_RGB('',1.0,0.0,0.0)");
        red.push(styled(1407, 1406, 1100));
        let mut blue = chain(1500, "COLOUR_RGB('',0.0,0.0,1.0)");
        blue.push(styled(1507, 1506, 3100));
        let layers = vec![
            "#1600=PRESENTATION_LAYER_ASSIGNMENT('Body','',(#1100,#3100));".to_owned(),
            "#1601=PRESENTATION_LAYER_ASSIGNMENT('Hidden','',(#1407));".to_owned(),
            "#1602=PRESENTATION_LAYER_ASSIGNMENT('Body','',(#1100));".to_owned(),
            "#1603=PRESENTATION_LAYER_ASSIGNMENT('','',(#1100));".to_owned(),
            "#1604=PRESENTATION_LAYER_ASSIGNMENT('Caf\\X\\E9','',(#3100,#5555,$));".to_owned(),
        ];
        let text = file(&[tetra(1000, "a"), tetra(3000, "b"), red, blue, layers]);
        let names = read_step_names(&text, &limits()).unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0].colour, Some([255, 0, 0]));
        assert_eq!(names[0].layers, ["Body", "Hidden"]);
        assert_eq!(names[1].colour, Some([0, 0, 255]));
        assert_eq!(names[1].layers, ["Body", "Caf\u{e9}"]);
    }

    #[test]
    fn the_layers_of_a_solid_are_cut_to_the_most_and_a_face_with_its_own_colour_is_counted() {
        let mut parts = vec![tetra(1000, "plate"), product(1300, "B-1", "Bracket", 1100)];
        let names: Vec<String> = (0..40)
            .map(|k| {
                format!(
                    "#{}=PRESENTATION_LAYER_ASSIGNMENT('L{k}','',(#1100));",
                    2000 + k
                )
            })
            .collect();
        parts.push(names);
        // two of the four faces (#1030 .. #1033) have a colour of their own
        let mut paint = chain(1400, "COLOUR_RGB('',0.2,0.4,0.6)");
        paint.push(styled(1407, 1406, 1030));
        paint.push(styled(1408, 1406, 1032));
        parts.push(paint);
        let n = &read_step_names(&file(&parts), &limits()).unwrap()[0];
        assert_eq!(n.layers.len(), super::MAX_LAYERS);
        assert_eq!(n.layers[0], "L0");
        assert_eq!(n.coloured_faces, 2);
        // the colours of the faces are not the colour of the solid
        assert_eq!(n.colour, None);
    }

    /// A tetrahedron painted blue with one face painted red.
    fn painted() -> String {
        let mut blue = chain(1400, "COLOUR_RGB('',0.0,0.0,1.0)");
        blue.push(styled(1407, 1406, 1100));
        let mut red = chain(1500, "COLOUR_RGB('',1.0,0.0,0.0)");
        red.push(styled(1507, 1506, 1031));
        file(&[tetra(1000, "plate"), blue, red])
    }

    #[test]
    fn each_triangle_has_the_colour_of_its_face_or_else_of_its_solid() {
        use crate::interchange::triangle_colours;
        let body = read_step(&painted(), &limits()).unwrap().remove(0);
        let colours = triangle_colours(&body).unwrap();
        assert_eq!(colours.len(), 4);
        let of = |c: [u8; 3]| colours.iter().filter(|x| **x == Some(c)).count();
        assert_eq!((of([255, 0, 0]), of([0, 0, 255])), (1, 3));
        // a surface with another number of triangles is not the one the faces speak of
        let mut other = body.clone();
        other.mesh.triangles.pop();
        assert_eq!(triangle_colours(&other).unwrap(), [Some([0, 0, 255]); 3]);
        let plain = read_step(&file(&[tetra(1000, "plate")]), &limits()).unwrap();
        assert_eq!(triangle_colours(&plain[0]), None);
    }

    #[test]
    fn the_3mf_and_obj_files_keep_the_colours_and_read_back_to_the_same_solid() {
        use crate::interchange::{
            obj_file_colours, read_obj, read_stored_zip, read_three_mf, three_mf_file_colours,
        };
        let bodies = read_step(&painted(), &limits()).unwrap();
        let package = three_mf_file_colours(&bodies);
        let entries = read_stored_zip(&package).unwrap();
        let model = String::from_utf8(entries[2].1.clone()).unwrap();
        assert!(model.contains("<base name=\"#0000FF\" displaycolor=\"#0000FF\"/>"));
        assert!(model.contains("<base name=\"#FF0000\" displaycolor=\"#FF0000\"/>"));
        assert!(model.contains("type=\"model\" pid=\"2\" pindex=\"0\">"));
        assert_eq!(model.matches("pid=\"2\" p1=\"1\"/>").count(), 1);
        assert_eq!(model.matches("p1=").count(), 1);
        let back = read_three_mf(&package).unwrap();
        assert_eq!(back[0].mesh.triangles.len(), 4);
        use crate::interchange::triangle_colours;
        assert_eq!(triangle_colours(&back[0]), triangle_colours(&bodies[0]));
        let text = obj_file_colours(&bodies);
        assert_eq!(text.matches(" 0.000 0.000 1.000\n").count(), 4);
        assert_eq!(read_obj(&text).unwrap()[0].mesh.triangles.len(), 4);
        // a solid with no colour has none in the package and is grey in the OBJ file
        let plain = read_step(&file(&[tetra(1000, "plate")]), &limits()).unwrap();
        let entries = read_stored_zip(&three_mf_file_colours(&plain)).unwrap();
        let model = String::from_utf8(entries[2].1.clone()).unwrap();
        assert!(!model.contains("basematerials") && !model.contains("pid="));
        assert_eq!(
            obj_file_colours(&plain)
                .matches(" 0.745 0.745 0.745\n")
                .count(),
            4
        );
    }

    #[test]
    fn the_command_keeps_the_colours_only_when_asked_and_only_where_they_fit() {
        let dir = std::env::temp_dir().join(format!("pcad-colours-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |n: &str| dir.join(n).to_string_lossy().into_owned();
        let input = path("painted.step");
        std::fs::write(&input, painted()).unwrap();
        let run = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
            crate::mesh_cli::run("mesh-convert", &words)
        };
        let (plain, with) = (path("plain.obj"), path("with.obj"));
        run(&[&input, &plain]).unwrap();
        run(&[&input, &with, "--colors"]).unwrap();
        let read = |p: &str| std::fs::read_to_string(p).unwrap();
        assert!(!read(&plain).contains("0.000 0.000 1.000"));
        assert!(read(&with).contains("0.000 0.000 1.000"));
        let why = run(&[&input, &path("no.stl"), "--colors"]).unwrap_err();
        assert!(why.contains(".3mf or .obj"), "{why}");
        assert!(!dir.join("no.stl").exists());
        // the colours of a coloured OBJ or 3MF file are read and kept again
        let again = path("again.3mf");
        run(&[&with, &again, "--colors"]).unwrap();
        let bytes = std::fs::read(&again).unwrap();
        let back = crate::interchange::read_three_mf(&bytes).unwrap();
        assert_eq!(back[0].paint.as_ref().unwrap().colour, Some([0, 0, 255]));
        // a transform and a pattern keep them too, only when asked
        for (command, option, value, count) in [
            ("mesh-transform", "--move", "1:0:0", 4),
            ("mesh-pattern", "--linear", "3", 12),
        ] {
            let out = path(&format!("{command}.3mf"));
            let mut words = vec![input.as_str(), out.as_str(), option, value, "--colors"];
            if command == "mesh-pattern" {
                words.extend(["--step", "20:0:0"]);
            }
            let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
            crate::mesh_cli::run(command, &words).unwrap();
            let bytes = std::fs::read(&out).unwrap();
            let back = crate::interchange::read_three_mf(&bytes).unwrap();
            let colours = crate::interchange::triangle_colours(&back[0]).unwrap();
            assert_eq!(colours.len(), count, "{command}");
            let red = colours.iter().filter(|c| **c == Some([255, 0, 0])).count();
            assert_eq!(red, count / 4, "{command}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
