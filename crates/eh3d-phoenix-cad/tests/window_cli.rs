// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/tests/window_cli.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The program is a command line first: without the `gui` feature it never opens a window, and the `gui` word explains why. (With the feature, no arguments open the window, so these
//! tests are for the build the CI makes.)
#![cfg(not(feature = "gui"))]

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_eh3d-phoenix-cad");

#[test]
fn no_arguments_print_the_help_when_the_build_has_no_window() {
    let out = Command::new(BIN).output().expect("the program runs");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("parametric enclosures"));
    assert!(text.contains("[gui]"));
}

#[test]
fn the_gui_word_says_that_this_build_has_no_window() {
    let out = Command::new(BIN)
        .arg("gui")
        .output()
        .expect("the program runs");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("--features gui"), "{text}");
}

#[test]
fn a_single_project_without_a_command_is_an_unknown_command_in_this_build() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/box.phoenixproj");
    let out = Command::new(BIN)
        .arg(project)
        .output()
        .expect("the program runs");
    assert!(!out.status.success());
}

#[test]
fn the_shot_option_says_that_this_build_has_no_window() {
    let out = Command::new(BIN)
        .args(["--shot", "picture.png"])
        .output()
        .expect("the program runs");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("--features gui"), "{text}");
    assert!(!std::path::Path::new("picture.png").exists());
}
