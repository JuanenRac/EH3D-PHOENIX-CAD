// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/tests/settings_export_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Every report reads the whole settings file, and `export --fabrication` writes the model with
//! the hole compensation of the printer.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_eh3d-phoenix-cad");
const BOX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/box.phoenixproj");
const FRAME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/frame.phoenixproj");

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN)
        .args(args)
        .output()
        .expect("the program runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "phoenix-cad-settings-export-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn file(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_reports_and_the_export_refuse_a_history_setting_that_check_refuses() {
    let dir = Scratch::new("history");
    let config = dir.file("bad.cfg");
    fs::write(&config, "[history]\nmax_nodes = lots\n").unwrap();
    let out = dir.file("box.stl");
    for args in [
        vec!["bill", FRAME, "--config", &config],
        vec!["cutplan", FRAME, "--config", &config],
        vec![
            "export", BOX, "--format", "stl", "--out", &out, "--config", &config,
        ],
    ] {
        let (code, _, err) = run(&args);
        assert_ne!(code, 0, "{args:?}");
        assert!(err.contains("bad.cfg"), "{args:?}: {err}");
    }
}

#[test]
fn the_model_for_fabrication_can_be_exported_and_is_not_the_default() {
    let dir = Scratch::new("fabrication");
    let (plain, wide) = (dir.file("plain.stl"), dir.file("wide.stl"));
    let (code, _, err) = run(&[
        "export", BOX, "--format", "stl", "--ascii", "--out", &plain, "--lang", "en",
    ]);
    assert_eq!(code, 0, "{err}");
    let (code, said, err) = run(&[
        "export",
        BOX,
        "--format",
        "stl",
        "--ascii",
        "--fabrication",
        "--out",
        &wide,
        "--lang",
        "en",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(said.contains("fabrication"), "{said}");
    assert_ne!(fs::read(&plain).unwrap(), fs::read(&wide).unwrap());
    // a drawing keeps the sizes of the design
    let drawing = dir.file("box.dxf");
    let (code, _, err) = run(&[
        "export",
        BOX,
        "--format",
        "dxf",
        "--fabrication",
        "--out",
        &drawing,
    ]);
    assert_ne!(code, 0);
    assert!(err.contains("--fabrication"), "{err}");
}
