// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/idf_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The commands `idf-import` and `idf-export` (see [`crate::idf`]).

use std::fs;
use std::path::{Path, PathBuf};

use crate::boardart;
use crate::boardfit;
use crate::export::{check_target, write_bytes};
use crate::idf::{self, Holes};
use crate::lang::{fill, Lang, Msg};
use crate::project::Document;
use crate::sketch::settings::SketchSettings;
use crate::store;
use crate::tools_cli::{load_settings, Args};
use crate::uiconfig::UiSettings;
use crate::window::error_text;
use crate::CadError;

/// The commands of this module, for the program to know which words are theirs.
pub const COMMANDS: [&str; 2] = ["idf-import", "idf-export"];

/// Runs one of the commands of [`COMMANDS`] and returns what it prints and whether all was in order.
pub fn run(command: &str, args: &[String]) -> Result<(String, bool), String> {
    match command {
        "idf-import" => import(args),
        "idf-export" => export(args),
        other => Err(format!("{other}: unknown command")),
    }
}

/// The text of a file that is not larger than the limit.
fn text_of(path: &str, most: usize) -> Result<String, String> {
    let size = fs::metadata(path)
        .map_err(|e| format!("{path}: {e}"))?
        .len();
    if size > most as u64 {
        return Err(format!("{path}: the file is larger than the limit"));
    }
    let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    // the format is of seven bits; a name with another byte is kept as far as it can be
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn written(out: &mut String, path: &Path, lang: Lang) {
    out.push_str(&fill(
        Msg::IdfWrote.tr(lang),
        &[&path.display().to_string()],
    ));
    out.push('\n');
}

/// Refuses every output that exists before anything is written.
fn check_all(paths: &[&Path], overwrite: bool, lang: Lang) -> Result<(), String> {
    for path in paths {
        check_target(path, overwrite, None).map_err(|e| error_text(&e, lang))?;
    }
    Ok(())
}

fn save(
    path: &Path,
    bytes: &[u8],
    a: &Args,
    ui: &UiSettings,
    out: &mut String,
) -> Result<(), String> {
    write_bytes(path, bytes, a.has("--overwrite"), None, ui.export.max_kib)
        .map_err(|e| error_text(&e, a.lang))?;
    written(out, path, a.lang);
    Ok(())
}

/// `idf-import BOARD.emn OUT.json [--library LIB.emp] [--holes mtg|npth|all] [--project OUT]
/// [--drawing OUT.dxf]`.
fn import(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(
        args,
        &["--config", "--library", "--holes", "--project", "--drawing"],
        &["--overwrite"],
    )?;
    let [input, output] = a.words.as_slice() else {
        return Err("idf-import needs the board file and the file to write".to_owned());
    };
    let holes = match a.value("--holes") {
        None => Holes::Mounting,
        Some(word) => {
            Holes::from_word(word).ok_or_else(|| format!("{word}: --holes is mtg, npth or all"))?
        }
    };
    let (settings, ui) = load_settings(a.value("--config"))?;
    let mut sketch = SketchSettings::defaults();
    if let Some(path) = a.value("--config") {
        let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        sketch = SketchSettings::with_user_config(&text).map_err(|e| format!("{path}: {e}"))?;
    }
    let chord_nm = (sketch.profile_chord * 1e6).round() as i64;
    let limits = &settings.mechanical;
    let board = text_of(input, limits.max_bytes)?;
    let library = a
        .value("--library")
        .map(|p| text_of(p, limits.max_bytes))
        .transpose()?;
    let got = idf::read(&board, library.as_deref(), holes, chord_nm, limits)
        .map_err(|e| format!("{input}: {}", error_text(&e, a.lang)))?;
    let json = boardart::to_bytes(&got.artifact).map_err(|e| error_text(&e, a.lang))?;
    // the box is made before anything is written, so a board that gets none writes nothing
    let project = match a.value("--project") {
        None => None,
        Some(path) => {
            let request = crate::suite_cli::board_request(&ui);
            let mech = boardfit::box_for_board(&settings, &got.artifact, &request)
                .map_err(|e| error_text(&e, a.lang))?;
            let mut document = Document::new();
            document
                .set_mechanical(&mech, limits)
                .map_err(|e| error_text(&e, a.lang))?;
            Some((PathBuf::from(path), document.to_bytes()))
        }
    };
    let target = PathBuf::from(output);
    let drawing = a.value("--drawing").map(PathBuf::from);
    let mut targets = vec![target.as_path()];
    targets.extend(drawing.as_deref());
    check_all(&targets, a.has("--overwrite"), a.lang)?;
    // the project is written last: its folder is looked at before anything else is written
    if let Some((path, _)) = &project {
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        if folder.is_some_and(|p| !p.is_dir()) || path.is_dir() {
            return Err(format!(
                "{}: the folder does not exist or the name is a folder (nothing was written)",
                path.display()
            ));
        }
    }
    if let Some((path, _)) = &project {
        if path.exists() && !a.has("--overwrite") {
            let name = path.display().to_string();
            return Err(error_text(&CadError::ExportExists(name), a.lang));
        }
    }
    let mut out = fill(
        Msg::IdfRead.tr(a.lang),
        &[
            &got.artifact.board.outline.len().to_string(),
            &got.artifact.board.holes.len().to_string(),
            &got.artifact.parts.len().to_string(),
        ],
    );
    out.push('\n');
    let left = [got.holes_left_out, got.unplaced, got.without_shape];
    if left.iter().any(|n| *n > 0) {
        let left = left.map(|n| n.to_string());
        out.push_str(&fill(
            Msg::IdfLeftOut.tr(a.lang),
            &[&left[0], &left[1], &left[2]],
        ));
        out.push('\n');
    }
    if got.library_loops_left + got.library_repeats > 0 {
        out.push_str(&fill(
            Msg::IdfLibraryLeft.tr(a.lang),
            &[
                &got.library_loops_left.to_string(),
                &got.library_repeats.to_string(),
            ],
        ));
        out.push('\n');
    }
    if got.cutouts + got.keepouts > 0 {
        out.push_str(&fill(
            Msg::IdfShapes.tr(a.lang),
            &[&got.cutouts.to_string(), &got.keepouts.to_string()],
        ));
        out.push('\n');
    }
    if got.other_outlines + got.unreadable > 0 {
        out.push_str(&fill(
            Msg::IdfNotCarried.tr(a.lang),
            &[&got.other_outlines.to_string(), &got.unreadable.to_string()],
        ));
        out.push('\n');
    }
    save(&target, &json, &a, &ui, &mut out)?;
    if let Some(path) = &drawing {
        save(
            path,
            idf::drawing(&got.regions).as_bytes(),
            &a,
            &ui,
            &mut out,
        )?;
    }
    if let Some((path, bytes)) = &project {
        store::save_atomic(path, bytes, settings.backups).map_err(|e| error_text(&e, a.lang))?;
        written(&mut out, path, a.lang);
    }
    Ok((out, true))
}

/// `idf-export BOARD.json OUT.emn [--library OUT.emp] [--name NAME]`.
fn export(args: &[String]) -> Result<(String, bool), String> {
    let a = Args::parse(args, &["--config", "--library", "--name"], &["--overwrite"])?;
    let [input, output] = a.words.as_slice() else {
        return Err("idf-export needs the board of the suite and the file to write".to_owned());
    };
    let (settings, ui) = load_settings(a.value("--config"))?;
    let text = text_of(input, settings.mechanical.max_bytes)?;
    let artifact = boardart::parse(text.as_bytes(), &settings.mechanical)
        .map_err(|e| format!("{input}: {}", error_text(&e, a.lang)))?;
    let target = PathBuf::from(output);
    let library = a.value("--library").map(PathBuf::from);
    let name = a.value("--name").map_or_else(
        || {
            target
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        },
        str::to_owned,
    );
    let (emn, emp) = idf::write(&artifact, &name);
    let mut all = vec![target.as_path()];
    all.extend(library.as_deref());
    check_all(&all, a.has("--overwrite"), a.lang)?;
    let mut out = String::new();
    save(&target, emn.as_bytes(), &a, &ui, &mut out)?;
    if let Some(path) = &library {
        save(path, emp.as_bytes(), &a, &ui, &mut out)?;
    }
    if !artifact.connectors.is_empty() {
        out.push_str(&fill(
            Msg::IdfNoConnectors.tr(a.lang),
            &[&artifact.connectors.len().to_string()],
        ));
        out.push('\n');
    }
    Ok((out, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    const BOARD: &str = r#"{"artifact":"outline2d","version":1,"units":"nm",
"outline":[[0,0],[80000000,0],[80000000,50000000],[0,50000000]],"thickness":1600000,
"holes":[{"name":"H1","x":4000000,"y":4000000,"diameter":3200000},
{"name":"H2","x":76000000,"y":46000000,"diameter":3200000}],
"parts":[{"name":"C1","x":20000000,"y":20000000,"width":10000000,"depth":10000000,"height":12000000}],
"connectors":[{"name":"J1","edge":"front","at":40000000,"width":10000000,"height":5000000}]}"#;

    #[test]
    fn a_board_goes_to_idf_and_back_and_gets_a_box() {
        let dir = std::env::temp_dir().join(format!("phoenix-cad-idf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| dir.join(n).display().to_string();
        fs::write(at("in.json"), BOARD).unwrap();
        let (text, ok) = run(
            "idf-export",
            &args(&[&at("in.json"), &at("b.emn"), "--library", &at("b.emp")]),
        )
        .unwrap();
        assert!(ok && text.contains("b.emp"), "{text}");
        assert!(text.contains("1 connectors"), "{text}");
        let (text, ok) = run(
            "idf-import",
            &args(&[
                &at("b.emn"),
                &at("out.json"),
                "--library",
                &at("b.emp"),
                "--project",
                &at("box.phoenixproj"),
                "--lang",
                "es",
            ]),
        )
        .unwrap();
        assert!(ok, "{text}");
        assert!(text.contains("2 taladros"), "{text}");
        let limits = load_settings(None).unwrap().0.mechanical;
        let read = |n: &str| boardart::parse(&fs::read(at(n)).unwrap(), &limits).unwrap();
        let (first, again) = (read("in.json"), read("out.json"));
        assert_eq!(again.board.outline, first.board.outline);
        assert_eq!(again.board.thickness, first.board.thickness);
        assert_eq!(again.parts, first.parts);
        assert!(fs::metadata(at("box.phoenixproj")).unwrap().len() > 0);
        // nothing is written over
        for again in [
            vec![at("b.emn"), at("out.json")],
            vec![
                at("b.emn"),
                at("new.json"),
                "--project".to_owned(),
                at("box.phoenixproj"),
            ],
        ] {
            assert!(run("idf-import", &again).is_err());
        }
        assert!(!dir.join("new.json").exists());
        assert!(run("idf-export", &args(&[&at("in.json"), &at("b.emn")])).is_err());
        assert!(run("idf-import", &args(&[&at("b.emn")])).is_err());
        assert!(run(
            "idf-import",
            &args(&[&at("b.emn"), &at("x.json"), "--holes", "none"])
        )
        .is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_with_a_folder_that_does_not_exist_writes_nothing() {
        let dir = crate::testfolder::TestFolder::new("idfnofolder");
        let at = |n: &str| dir.join(n).display().to_string();
        fs::write(at("in.json"), BOARD).unwrap();
        run("idf-export", &args(&[&at("in.json"), &at("b.emn")])).unwrap();
        assert!(run(
            "idf-import",
            &args(&[
                &at("b.emn"),
                &at("out.json"),
                "--project",
                &at("missing/box.phoenixproj"),
            ]),
        )
        .is_err());
        assert!(!dir.join("out.json").exists());
    }
}
