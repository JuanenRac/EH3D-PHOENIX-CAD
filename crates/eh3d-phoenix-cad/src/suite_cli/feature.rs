// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/suite_cli/feature.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! `eh3d-feature`: the extrusions and pockets of a project of the suite from the command line.
//!
//! It puts a sketch file in the project, raises or cuts outlines of a sketch as a new step of the
//! history (at the tip, as the window does), removes such a step and lists them. The box is built
//! before anything is written: a step that would be refused, or a change that would make a step
//! that was built fail, leaves the file as it was.

use std::collections::BTreeMap;
use std::path::Path;

use super::{
    built, csv, line, parse, recipe, save_settings, say, settings, suite_file, All, Answer,
};
use crate::body::{Step, StepState};
use crate::eh3dfile::{self, BRANCH, PROJECT_ENTRY};
use crate::enclosure::{Enclosure, Id, Operation};
use crate::lang::{fill, Msg};
use crate::mechanical::Mechanical;
use crate::names::Element;
use crate::scad::mm_text;
use crate::sketch::{file as sketch_file, ElementId, SketchPlane};
use crate::tools_cli::Args;
use crate::units::{format_angle, parse_angle, parse_length, Angle};
use crate::Length;

/// What the step to add does with the outlines of its sketch.
#[derive(Debug, Clone, Copy)]
enum Wanted {
    Extrude(Length),
    Pocket(Option<Length>),
}

/// A length of an option: a bare number is in millimetres, as in `sketch-edit`.
fn amount(a: &Args, name: &str) -> Result<Length, String> {
    let text = a.value(name).unwrap_or_default().trim();
    let text = match text.parse::<f64>() {
        Ok(_) => format!("{text} mm"),
        Err(_) => text.to_owned(),
    };
    parse_length(&text).map_err(|e| format!("{name}: {}", say(a.lang)(e)))
}

/// The elements of `--only e1,e4`, in rising order and each once, the one form a step keeps.
fn outlines(text: &str) -> Result<Vec<ElementId>, String> {
    let mut ids = text
        .split(',')
        .map(|word| {
            word.trim()
                .strip_prefix('e')
                .and_then(|n| n.parse::<u32>().ok())
                .map(ElementId)
                .ok_or_else(|| format!("--only: {word} is not an element (they are like e5)"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn wanted(a: &Args) -> Result<Option<Wanted>, String> {
    match (a.value("--extrude"), a.value("--pocket")) {
        (Some(_), Some(_)) => Err("choose --extrude or --pocket, not both".to_owned()),
        (Some(_), None) => Ok(Some(Wanted::Extrude(amount(a, "--extrude")?))),
        (None, Some("through")) => Ok(Some(Wanted::Pocket(None))),
        (None, Some(_)) => Ok(Some(Wanted::Pocket(Some(amount(a, "--pocket")?)))),
        (None, None) => Ok(None),
    }
}

/// An id that no step of the recipe holds: the steps are written with their ids as words.
fn fresh_id(mech: &Mechanical, s: &All, a: &Args) -> Result<Id, String> {
    let bytes = mech.to_bytes(&s.lib.mechanical).map_err(say(a.lang))?;
    let text = String::from_utf8_lossy(&bytes);
    let start = 0x1000 + mech.steps.len() as u64;
    (start..start + 0x1000)
        .filter_map(|n| Id::from_parts(1_700_000_000_000, (n & 0x0fff) as u16, n).ok())
        .find(|id| !text.contains(&id.to_string()))
        .ok_or_else(|| "no id is free for the step".to_owned())
}

/// Refuses the change when a step that was built before, or the one added, fails after it.
fn still_builds(
    after: &Mechanical,
    added: Option<usize>,
    before: &[StepState],
    s: &All,
    a: &Args,
) -> Result<(), String> {
    let states = built(after, s).map_err(say(a.lang))?.states;
    let mut old = before.iter();
    for (index, state) in states.iter().enumerate() {
        let was = match added {
            Some(at) if at == index => None,
            _ => old.next(),
        };
        if let StepState::Failed(e) = state {
            if !matches!(was, Some(StepState::Failed(_))) {
                return Err(say(a.lang)(e.clone()));
            }
        }
    }
    Ok(())
}

/// The extrusions and pockets as comma separated values; the words do not change with the
/// language.
fn list(mech: &Mechanical, states: &[StepState], box_: &Enclosure) -> String {
    let mut out = String::from("step,kind,sketch,millimetres,only,state,name,face,draft\n");
    for (index, step) in mech.steps.iter().enumerate() {
        let (id, kind, sketch, value, only, taper) = match &step.op {
            Operation::Extrude {
                id,
                sketch,
                height,
                outlines,
                taper,
            } => (
                id,
                "extrude",
                sketch,
                mm_text(height.get()),
                outlines,
                taper,
            ),
            Operation::Pocket {
                id,
                sketch,
                depth,
                outlines,
                taper,
            } => (
                id,
                "pocket",
                sketch,
                depth.map_or_else(|| "through".to_owned(), |d| mm_text(d.get())),
                outlines,
                taper,
            ),
            _ => continue,
        };
        let only: Vec<String> = only.iter().map(ElementId::to_string).collect();
        let state = match states.get(index) {
            Some(StepState::Valid) => "built",
            Some(StepState::Suppressed) => "suppressed",
            Some(StepState::Failed(_)) => "failed",
            _ => "after-tip",
        };
        // the name of the end, where another sketch can be put with --on
        let face = box_
            .cap_plane(id)
            .map_or_else(|_| String::new(), |_| Element::FeatureCap(*id).name());
        out.push_str(&format!(
            "{},{kind},{},{value},{},{state},{},{face},{}\n",
            index + 1,
            csv(sketch),
            csv(&only.join(" ")),
            csv(&step.name),
            format_angle(*taper)
        ));
    }
    out
}

pub(super) fn feature(args: &[String]) -> Answer {
    let a = parse(
        args,
        &[
            "--sketch-file",
            "--sketch",
            "--extrude",
            "--pocket",
            "--only",
            "--taper",
            "--name",
            "--remove",
            "--on",
        ],
        &["--list", "--backup"],
    )?;
    let file: &Path = suite_file(&a)?;
    let s = settings(a.value("--config"))?;
    let wanted = wanted(&a)?;
    let imported = a.value("--sketch-file");
    let remove = a.value("--remove");
    if remove.is_some() && (wanted.is_some() || imported.is_some()) {
        return Err("--remove is not combined with another change".to_owned());
    }
    if wanted.is_none()
        && (a.value("--only").is_some()
            || a.value("--name").is_some()
            || a.value("--taper").is_some())
    {
        return Err("--only, --taper and --name go with --extrude or --pocket".to_owned());
    }
    let on = a.value("--on");
    if on.is_some() && imported.is_none() {
        return Err("--on goes with --sketch-file".to_owned());
    }
    let changes = wanted.is_some() || imported.is_some() || remove.is_some();
    if changes == a.has("--list") {
        return Err(
            "give --list, or a change: --sketch-file, --extrude, --pocket or --remove".to_owned(),
        );
    }

    let (mut document, mut mech) = recipe(file, &s).map_err(say(a.lang))?;
    let before = built(&mech, &s).map_err(say(a.lang))?;
    let states = before.states;
    if a.has("--list") {
        return Ok((list(&mech, &states, &before.enclosure), true));
    }
    let mut out = String::new();

    let mut new_sketch = None;
    if let Some(path) = imported {
        let mut sketch = sketch_file::read_file(Path::new(path), &s.sketch).map_err(say(a.lang))?;
        if let Some(name) = on {
            // the sketch keeps its own origin and coordinates: only its plane moves
            let Element::FeatureCap(id) = before.enclosure.resolve(name).map_err(say(a.lang))?
            else {
                return Err(format!(
                    "--on: {name} is not the end of an extrusion or a pocket (see --list)"
                ));
            };
            let end = before.enclosure.cap_plane(&id).map_err(say(a.lang))?;
            let plane = SketchPlane {
                face: end.face,
                offset: end.offset,
                ..*sketch.plane()
            };
            sketch.set_plane(plane);
        }
        let name = sketch.name().to_owned();
        if mech.sketch(&name).is_some() {
            return Err(format!("the project already has a sketch named {name}"));
        }
        if mech.sketches.len() >= s.sketch.max_sketches {
            return Err("the project has the most sketches it can hold".to_owned());
        }
        mech.put_sketch(sketch);
        line(&mut out, Msg::SketchKept, a.lang, &[&name]);
        new_sketch = Some(name);
    }

    if let Some(wanted) = wanted {
        let sketch = match a.value("--sketch").map(str::to_owned).or(new_sketch) {
            Some(name) => name,
            None => match mech.sketches.as_slice() {
                [only] => only.name().to_owned(),
                _ => return Err("name the sketch with --sketch".to_owned()),
            },
        };
        let only = a
            .value("--only")
            .map(outlines)
            .transpose()?
            .unwrap_or_default();
        let taper = a
            .value("--taper")
            .map_or(Ok(Angle::ZERO), parse_angle)
            .map_err(say(a.lang))?;
        let id = fresh_id(&mech, &s, &a)?;
        let (op, message) = match wanted {
            Wanted::Extrude(height) => (
                Operation::Extrude {
                    id,
                    sketch,
                    height,
                    outlines: only,
                    taper,
                },
                Msg::NameExtrude,
            ),
            Wanted::Pocket(depth) => (
                Operation::Pocket {
                    id,
                    sketch,
                    depth,
                    outlines: only,
                    taper,
                },
                Msg::NamePocket,
            ),
        };
        let count = mech
            .steps
            .iter()
            .filter(|step| {
                matches!(
                    step.op,
                    Operation::Extrude { .. } | Operation::Pocket { .. }
                )
            })
            .count();
        let name = a.value("--name").map_or_else(
            || fill(message.tr(a.lang), &[&(count + 1).to_string()]),
            str::to_owned,
        );
        let at = mech.tip.min(mech.steps.len());
        mech.steps.insert(
            at,
            Step {
                name: name.clone(),
                op,
                suppressed: false,
            },
        );
        mech.tip = at + 1;
        still_builds(&mech, Some(at), &states, &s, &a)?;
        line(&mut out, Msg::StepAdded, a.lang, &[&name]);
    }

    if let Some(number) = remove {
        let index = number
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .filter(|i| {
                matches!(
                    mech.steps.get(*i).map(|step| &step.op),
                    Some(Operation::Extrude { .. } | Operation::Pocket { .. })
                )
            })
            .ok_or_else(|| {
                format!(
                    "--remove: {number} is not the step of an extrusion or a pocket (see --list)"
                )
            })?;
        let gone = mech.steps.remove(index);
        if index < mech.tip {
            mech.tip -= 1;
        }
        let mut before = states.clone();
        if index < before.len() {
            before.remove(index);
        }
        still_builds(&mech, None, &before, &s, &a)?;
        line(&mut out, Msg::StepRemoved, a.lang, &[&gone.name]);
    }

    document
        .set_mechanical(&mech, &s.lib.mechanical)
        .map_err(say(a.lang))?;
    if imported.is_some() {
        document
            .set_sketches(&mech.sketches, &s.sketch)
            .map_err(say(a.lang))?;
    }
    let entries = BTreeMap::from([(PROJECT_ENTRY.to_owned(), Some(document.to_bytes()))]);
    eh3dfile::write_branch(file, BRANCH, entries, None, &save_settings(&a)).map_err(say(a.lang))?;
    Ok((out, true))
}

#[cfg(test)]
mod tests {
    use crate::eh3dfile::tests::Scratch;
    use crate::eh3dfile::{self, SaveSettings};
    use crate::sketch::{Sketch, SketchPlane};
    use crate::step::export_step;
    use crate::{Face, Length};

    use super::super::{built, recipe, run, settings, Answer};

    fn call(words: &[&str]) -> Answer {
        let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        run("eh3d-feature", &args)
    }

    /// A sketch of two squares of 4 mm on the top face; the names of their lines.
    fn two_squares() -> (Sketch, String, String) {
        let mm = |v: i64| Length::from_mm(v).unwrap();
        let mut s = Sketch::new("squares", SketchPlane::on_face(Face::Top)).unwrap();
        let mut first = Vec::new();
        for x0 in [10, 30] {
            let corners: Vec<_> = [(x0, 10), (x0 + 4, 10), (x0 + 4, 14), (x0, 14)]
                .iter()
                .map(|p| s.add_point(mm(p.0), mm(p.1)).unwrap())
                .collect();
            for i in 0..4 {
                let line = s.add_line(corners[i], corners[(i + 1) % 4]).unwrap();
                if i == 0 {
                    first.push(line.to_string());
                }
            }
        }
        (s, first[0].clone(), first[1].clone())
    }

    #[test]
    fn a_sketch_is_put_in_raised_cut_listed_and_removed_and_the_files_hold_it() {
        let dir = Scratch::new("feature");
        let file = dir.path("box.eh3d");
        let s = settings(None).unwrap();
        let template = crate::templates::find("box").unwrap();
        eh3dfile::save_cad_project(&file, template.bytes, &SaveSettings::default()).unwrap();
        let (sketch, first, second) = two_squares();
        let drawing = dir.path("squares.phoenixsketch");
        crate::sketch::file::write_file(&drawing, &sketch, 0).unwrap();
        let file_text = file.to_string_lossy().into_owned();
        let drawing = drawing.to_string_lossy().into_owned();
        let volume = || {
            let (_, mech) = recipe(&file, &s).unwrap();
            let box_ = built(&mech, &s).unwrap().enclosure;
            (box_.features_volume_nm3(), export_step(&box_).unwrap())
        };
        let plain = volume();

        let (out, ok) = call(&[
            &file_text,
            "--sketch-file",
            &drawing,
            "--extrude",
            "3",
            "--only",
            "--taper",
            &first,
        ])
        .unwrap();
        assert!(ok && out.contains("squares"), "{out}");
        let raised = volume();
        let mm3 = 1_000_000_000_000_000_000_i128;
        assert_eq!(raised.0 .0 - plain.0 .0, 48 * mm3);
        assert_ne!(raised.1, plain.1);

        call(&[&file_text, "--pocket", "through", "--only", &second]).unwrap();
        assert!(volume().0 .1 > plain.0 .1);
        let (listed, _) = call(&[&file_text, "--list"]).unwrap();
        assert!(listed.contains(",extrude,squares,3,"), "{listed}");
        assert!(listed.contains(",pocket,squares,through,"), "{listed}");

        // refused changes leave the file byte for byte
        let before = std::fs::read(&file).unwrap();
        for words in [
            vec!["--sketch-file", drawing.as_str()],
            vec!["--pocket", "500"],
            vec!["--extrude", "0"],
            vec!["--extrude", "2", "--sketch", "missing"],
            vec!["--extrude", "2", "--only", "e999"],
            vec!["--extrude", "2", "--pocket", "1"],
            vec!["--remove", "99"],
            vec!["--list", "--extrude", "2"],
            vec![],
        ] {
            let mut all = vec![file_text.as_str()];
            all.extend(words.iter().copied());
            assert!(call(&all).is_err(), "{words:?}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);

        let number = listed
            .lines()
            .nth(1)
            .and_then(|l| l.split(',').next())
            .unwrap()
            .to_owned();
        call(&[&file_text, "--remove", &number]).unwrap();
        assert_eq!(volume().0 .0, plain.0 .0);
    }

    #[test]
    fn a_sketch_is_drawn_on_the_end_of_an_extrusion_named_by_the_list() {
        let dir = Scratch::new("feature-on");
        let file = dir.path("box.eh3d");
        let s = settings(None).unwrap();
        let template = crate::templates::find("box").unwrap();
        eh3dfile::save_cad_project(&file, template.bytes, &SaveSettings::default()).unwrap();
        let mm = |v: i64| Length::from_mm(v).unwrap();
        let (squares, first, _) = two_squares();
        let mut small = Sketch::new("small", SketchPlane::on_face(Face::Top)).unwrap();
        small
            .add_rectangle((mm(11), mm(11)), (mm(13), mm(13)))
            .unwrap();
        let file_text = file.to_string_lossy().into_owned();
        let write = |sketch: &Sketch, name: &str| {
            let path = dir.path(name);
            crate::sketch::file::write_file(&path, sketch, 0).unwrap();
            path.to_string_lossy().into_owned()
        };
        let under = write(&squares, "under.phoenixsketch");
        let over = write(&small, "over.phoenixsketch");
        call(&[
            &file_text,
            "--sketch-file",
            &under,
            "--extrude",
            "3",
            "--only",
            "--taper",
            &first,
        ])
        .unwrap();
        let (listed, _) = call(&[&file_text, "--list"]).unwrap();
        let face = listed
            .lines()
            .nth(1)
            .and_then(|l| l.rsplit(',').next())
            .unwrap()
            .to_owned();
        assert!(
            face.starts_with("feature:") && face.ends_with(":cap"),
            "{listed}"
        );
        // a name that is no end of a feature, or --on without a sketch file, writes nothing
        let before = std::fs::read(&file).unwrap();
        let wrong = [&file_text, "--sketch-file", &over, "--on", "box:face:top"];
        assert!(call(&wrong).is_err());
        assert!(call(&[&file_text, "--extrude", "1", "--on", &face]).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before);
        call(&[
            &file_text,
            "--sketch-file",
            &over,
            "--on",
            &face,
            "--extrude",
            "1",
        ])
        .unwrap();
        let (_, mech) = recipe(&file, &s).unwrap();
        let box_ = built(&mech, &s).unwrap().enclosure;
        let mm3 = 1_000_000_000_000_000_000_i128;
        assert_eq!(box_.features_volume_nm3().0, (48 + 4) * mm3);
        export_step(&box_).unwrap();
    }
}
