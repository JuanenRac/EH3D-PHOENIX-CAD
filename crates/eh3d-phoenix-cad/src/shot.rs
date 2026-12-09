// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/shot.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The picture mode of the window (`--shot FILE.png`): what is asked for, read and checked without a screen. The window opens at the size asked, shows the project given with `--open`,
//! waits a number of frames so that the drawing is complete, saves what it drew as a PNG file and closes by itself. In this mode the window keeps no settings, so a run leaves
//! nothing of the person's changed.

use crate::browse::matches_extension;
use crate::lang::Lang;
use crate::sketch::file::EXTENSION as SKETCH_EXTENSION;
use std::path::{Path, PathBuf};

/// The smallest side of the window of a picture, in pixels.
pub const SIZE_MIN: u32 = 320;
/// The largest side of the window of a picture, in pixels.
pub const SIZE_MAX: u32 = 8192;
/// The size of the window of a picture when `--size` is not given.
pub const DEFAULT_SIZE: (u32, u32) = (1180, 760);
/// The frames drawn before the picture is taken when `--wait` is not given.
pub const DEFAULT_WAIT: u32 = 6;
/// The most frames `--wait` may ask for.
pub const WAIT_MAX: u32 = 3600;
/// The frames after the one asked for in which the picture may still come back; after them the run fails.
pub const PATIENCE_FRAMES: u32 = 600;

/// The look of the window in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShotTheme {
    /// Amber on charcoal, the look the window starts with.
    #[default]
    Forge,
    /// The dark look of egui.
    Dark,
    /// The light look of egui.
    Light,
}

impl ShotTheme {
    /// The word that names the theme on the command line.
    pub fn name(self) -> &'static str {
        match self {
            ShotTheme::Forge => "forge",
            ShotTheme::Dark => "dark",
            ShotTheme::Light => "light",
        }
    }

    /// The theme a word names, in any case.
    pub fn parse(text: &str) -> Option<ShotTheme> {
        let word = text.trim().to_ascii_lowercase();
        [ShotTheme::Forge, ShotTheme::Dark, ShotTheme::Light]
            .into_iter()
            .find(|t| t.name() == word)
    }
}

/// The part of the window that shows first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartView {
    /// The model of the box: the tree, the properties and the views.
    #[default]
    Model,
    /// The 2D sketch.
    Sketch,
}

impl StartView {
    /// The word that names the part on the command line.
    pub fn name(self) -> &'static str {
        match self {
            StartView::Model => "model",
            StartView::Sketch => "sketch",
        }
    }

    /// The part a word names, in any case.
    pub fn parse(text: &str) -> Option<StartView> {
        let word = text.trim().to_ascii_lowercase();
        [StartView::Model, StartView::Sketch]
            .into_iter()
            .find(|v| v.name() == word)
    }
}

/// Whether a file is a sketch file (by its extension) and not a project.
pub fn is_sketch_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| matches_extension(&name.to_string_lossy(), &[SKETCH_EXTENSION]))
}

/// What the picture mode was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShotRequest {
    /// The PNG file to write.
    pub output: PathBuf,
    /// True when a file that exists may be replaced; otherwise it is an error.
    pub replace: bool,
    /// The size of the window in pixels, width and height.
    pub size: (u32, u32),
    /// The look of the window.
    pub theme: ShotTheme,
    /// The frames drawn before the picture is taken.
    pub wait: u32,
}

/// What the window was asked for on the command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowArgs {
    /// The files to open at once (bare arguments and `--open FILE`).
    pub files: Vec<PathBuf>,
    /// A settings file to read over the defaults (`--config FILE`).
    pub config: Option<PathBuf>,
    /// The language of the window; none takes the one of the system.
    pub lang: Option<Lang>,
    /// The part of the window that shows first (`--view model` or `--view sketch`); none shows the
    /// sketch when a sketch file is given and the model otherwise.
    pub view: Option<StartView>,
    /// The workspace of the frame the window opens in (`--window model|review|compact`); none
    /// takes the one of the settings file.
    pub window: Option<&'static str>,
    /// A file of another program to look at as soon as the window opens (`--viewer FILE`).
    pub viewer: Option<PathBuf>,
    /// The axis (0 for x, 1 for y, 2 for z) along which that file is cut at its middle as it
    /// opens (`--viewer-cut x|y|z`).
    pub viewer_cut: Option<usize>,
    /// How the plane of that cut leans from the axis, in whole degrees (`--viewer-cut z:30,15`).
    pub viewer_tilt: [i8; 2],
    /// The window that signs the project of the suite is opened at once (`--sign-window`).
    pub sign_window: bool,
    /// What a picture shows unfolded (`--show constraints|dimensions|export|constraint-list|tools:ID|settings:SECTION|notyet`).
    pub show: Option<String>,
    /// The picture mode: the window opens, saves a PNG file and closes by itself.
    pub shot: Option<ShotRequest>,
}

/// Reads a size written `WIDTHxHEIGHT` (`1280x720`, also with a capital X), each side between [`SIZE_MIN`] and [`SIZE_MAX`].
pub fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.trim().split_once(['x', 'X'])?;
    let width: u32 = width.trim().parse().ok()?;
    let height: u32 = height.trim().parse().ok()?;
    let ok = |side: u32| (SIZE_MIN..=SIZE_MAX).contains(&side);
    (ok(width) && ok(height)).then_some((width, height))
}

/// Whether the arguments ask for the picture mode.
pub fn wants_picture(args: &[String]) -> bool {
    args.iter().any(|a| a == "--shot")
}

/// The options of the picture as they are read, before they are checked together.
#[derive(Default)]
struct PictureOptions {
    size: Option<(u32, u32)>,
    theme: Option<ShotTheme>,
    wait: Option<u32>,
    replace: bool,
}

/// Reads the arguments of the window (after an optional leading `gui`): `--shot FILE.png`, `--size WxH`, `--theme`, `--wait N`, `--replace`, `--lang CODE`, `--view model|sketch`, `--window model|review|compact`, `--config FILE`, `--open FILE`, `--viewer FILE`, `--viewer-cut x|y|z[:DEG[,DEG]]`, `--sign-window` and bare
/// file names, of which at most `max_files` are accepted. The answer for a mistake is the reason.
pub fn parse_window_args(args: &[String], max_files: usize) -> Result<WindowArgs, String> {
    let args = if args.first().is_some_and(|a| a == "gui") {
        &args[1..]
    } else {
        args
    };
    let mut parsed = WindowArgs::default();
    let mut output: Option<PathBuf> = None;
    let mut picture = PictureOptions::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--shot" => {
                let path = iter.next().ok_or("--shot needs a file to write")?;
                if !path.to_ascii_lowercase().ends_with(".png") {
                    return Err("--shot writes a PNG file: the name must end in .png".to_owned());
                }
                output = Some(PathBuf::from(path));
            }
            "--size" => {
                let text = iter.next().ok_or("--size needs WIDTHxHEIGHT")?;
                picture.size = Some(parse_size(text).ok_or(
                    "--size is WIDTHxHEIGHT in pixels, each side from 320 to 8192, as 1280x720",
                )?);
            }
            "--theme" => {
                let text = iter.next().ok_or("--theme needs forge, dark or light")?;
                picture.theme =
                    Some(ShotTheme::parse(text).ok_or("--theme is forge, dark or light")?);
            }
            "--wait" => {
                let text = iter.next().ok_or("--wait needs a number of frames")?;
                picture.wait = Some(
                    text.parse::<u32>()
                        .ok()
                        .filter(|n| *n <= WAIT_MAX)
                        .ok_or("--wait is a number of frames from 0 to 3600")?,
                );
            }
            "--lang" => {
                let tag = iter.next().ok_or("--lang needs a language code")?;
                parsed.lang = Some(Lang::from_code(tag).ok_or("unknown language code")?);
            }
            "--view" => {
                let text = iter.next().ok_or("--view needs model or sketch")?;
                parsed.view = Some(StartView::parse(text).ok_or("--view is model or sketch")?);
            }
            "--window" => {
                let text = iter
                    .next()
                    .ok_or("--window needs model, review or compact")?;
                parsed.window = Some(
                    crate::dockui::workspace_of_word(text)
                        .ok_or("--window is model, review or compact")?,
                );
            }
            "--replace" => picture.replace = true,
            "--config" => {
                let path = iter.next().ok_or("--config needs a settings file")?;
                parsed.config = Some(PathBuf::from(path));
            }
            "--viewer" => {
                let path = iter
                    .next()
                    .ok_or("--viewer needs a 3D file or a DXF drawing")?;
                parsed.viewer = Some(PathBuf::from(path));
            }
            "--viewer-cut" => {
                let text = iter.next().ok_or("--viewer-cut needs x, y or z")?;
                let (axis, tilt) = parse_cut(text).ok_or(
                    "--viewer-cut is x, y or z, and after a colon one or two leans from -80 to 80 degrees, as z:30,-15",
                )?;
                parsed.viewer_cut = Some(axis);
                parsed.viewer_tilt = tilt;
            }
            "--sign-window" => parsed.sign_window = true,
            "--show" => {
                let what = iter.next().ok_or("--show needs what to show")?;
                parsed.show = Some(what.to_owned());
            }
            "--open" => {
                let path = iter.next().ok_or("--open needs a file")?;
                add_file(&mut parsed, path, max_files)?;
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => add_file(&mut parsed, other, max_files)?,
        }
    }
    if parsed.viewer_cut.is_some() && parsed.viewer.is_none() {
        return Err("--viewer-cut needs --viewer".to_owned());
    }
    parsed.shot = match output {
        Some(output) => Some(ShotRequest {
            output,
            replace: picture.replace,
            size: picture.size.unwrap_or(DEFAULT_SIZE),
            theme: picture.theme.unwrap_or_default(),
            wait: picture.wait.unwrap_or(DEFAULT_WAIT),
        }),
        None => {
            if parsed.show.is_some()
                || picture.size.is_some()
                || picture.theme.is_some()
                || picture.wait.is_some()
                || picture.replace
            {
                return Err("--size, --theme, --wait and --replace need --shot".to_owned());
            }
            None
        }
    };
    Ok(parsed)
}

/// An axis, and after a colon how the cut leans from it: one or two whole degrees.
fn parse_cut(text: &str) -> Option<(usize, [i8; 2])> {
    let (axis, leans) = match text.split_once(':') {
        Some((axis, leans)) => (axis, Some(leans)),
        None => (text, None),
    };
    let axis = match axis {
        "x" | "X" => 0,
        "y" | "Y" => 1,
        "z" | "Z" => 2,
        _ => return None,
    };
    let mut tilt = [0i8; 2];
    if let Some(leans) = leans {
        let mut parts = leans.split(',');
        for (k, part) in parts.by_ref().take(2).enumerate() {
            tilt[k] = part
                .trim()
                .parse::<i8>()
                .ok()
                .filter(|d| (-80..=80).contains(d))?;
        }
        if parts.next().is_some() {
            return None;
        }
    }
    Some((axis, tilt))
}

fn add_file(parsed: &mut WindowArgs, path: &str, max_files: usize) -> Result<(), String> {
    if parsed.files.len() >= max_files {
        return Err(if max_files == 1 {
            "only one file can be opened".to_owned()
        } else {
            format!("at most {max_files} files can be opened")
        });
    }
    parsed.files.push(PathBuf::from(path));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_file_to_look_at_is_asked_for_with_viewer() {
        let parsed = parse_window_args(&args(&["--viewer", "part.step"]), 1).unwrap();
        assert_eq!(parsed.viewer, Some(PathBuf::from("part.step")));
        // it is not one of the files that are opened as the project
        assert!(parsed.files.is_empty());
        let said = parse_window_args(&args(&["--viewer"]), 1).unwrap_err();
        assert!(said.contains("--viewer needs"), "{said}");
    }

    #[test]
    fn a_cut_of_the_view_and_the_window_that_signs_are_asked_for() {
        let parsed =
            parse_window_args(&args(&["--viewer", "a.stl", "--viewer-cut", "Y"]), 1).unwrap();
        assert_eq!((parsed.viewer_cut, parsed.sign_window), (Some(1), false));
        assert_eq!(parsed.viewer_tilt, [0, 0]);
        for (text, tilt) in [("z:30", [30, 0]), ("x:-15,80", [-15, 80])] {
            let parsed =
                parse_window_args(&args(&["--viewer", "a.stl", "--viewer-cut", text]), 1).unwrap();
            assert_eq!(parsed.viewer_tilt, tilt, "{text}");
        }
        for text in ["z:", "z:81", "z:1,2,3", "z:ten", ":5"] {
            let line = ["--viewer", "a.stl", "--viewer-cut", text];
            assert!(parse_window_args(&args(&line), 1).is_err(), "{text}");
        }
        assert!(
            parse_window_args(&args(&["--sign-window"]), 1)
                .unwrap()
                .sign_window
        );
        for bad in [
            &["--viewer-cut", "x"][..],
            &["--viewer", "a.stl", "--viewer-cut"],
            &["--viewer", "a.stl", "--viewer-cut", "w"],
        ] {
            assert!(parse_window_args(&args(bad), 1).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_workspace_of_the_frame_is_asked_for_with_window() {
        let parsed = parse_window_args(&args(&["--window", "review"]), 1).unwrap();
        assert_eq!(parsed.window, Some("Review"));
        let parsed =
            parse_window_args(&args(&["--window", "COMPACT", "--view", "sketch"]), 1).unwrap();
        assert_eq!(
            (parsed.window, parsed.view),
            (Some("Compact"), Some(StartView::Sketch))
        );
        assert_eq!(parse_window_args(&args(&[]), 1).unwrap().window, None);
        for bad in [
            &["--window"][..],
            &["--window", "sketch"],
            &["--window", ""],
        ] {
            assert!(parse_window_args(&args(bad), 1).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_size_is_two_sides_inside_the_limits() {
        assert_eq!(parse_size("1280x720"), Some((1280, 720)));
        assert_eq!(parse_size(" 800 X 600 "), Some((800, 600)));
        assert_eq!(parse_size("320x8192"), Some((320, 8192)));
        for bad in [
            "", "1280", "x720", "1280x", "319x600", "800x8193", "-1x600", "1e3x600", "10x20x30",
            "800*600",
        ] {
            assert_eq!(parse_size(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_theme_is_read_in_any_case_and_names_read_back() {
        for theme in [ShotTheme::Forge, ShotTheme::Dark, ShotTheme::Light] {
            assert_eq!(ShotTheme::parse(theme.name()), Some(theme));
        }
        assert_eq!(ShotTheme::parse(" Light "), Some(ShotTheme::Light));
        assert_eq!(ShotTheme::parse("blue"), None);
        assert_eq!(ShotTheme::default(), ShotTheme::Forge);
    }

    #[test]
    fn only_the_shot_option_asks_for_the_picture() {
        assert!(wants_picture(&args(&["--shot", "a.png"])));
        assert!(wants_picture(&args(&[
            "gui",
            "x.phoenixproj",
            "--shot",
            "a.png"
        ])));
        assert!(!wants_picture(&args(&["gui", "x.phoenixproj"])));
        assert!(!wants_picture(&[]));
    }

    #[test]
    fn no_arguments_open_the_window_alone() {
        assert_eq!(parse_window_args(&[], 1), Ok(WindowArgs::default()));
        assert_eq!(
            parse_window_args(&args(&["gui"]), 1),
            Ok(WindowArgs::default())
        );
    }

    #[test]
    fn files_and_a_language_are_read_in_any_order() {
        let parsed = parse_window_args(
            &args(&[
                "gui",
                "--lang",
                "pt",
                "a.phoenixproj",
                "--open",
                "b.phoenixproj",
            ]),
            3,
        )
        .unwrap();
        assert_eq!(
            parsed.files,
            [
                PathBuf::from("a.phoenixproj"),
                PathBuf::from("b.phoenixproj")
            ]
        );
        assert_eq!(parsed.lang, Some(Lang::Pt));
        assert_eq!(parsed.shot, None);
    }

    #[test]
    fn the_picture_mode_has_its_defaults() {
        let parsed = parse_window_args(&args(&["--shot", "start.png"]), 1).unwrap();
        assert_eq!(
            parsed.shot,
            Some(ShotRequest {
                output: PathBuf::from("start.png"),
                replace: false,
                size: DEFAULT_SIZE,
                theme: ShotTheme::Forge,
                wait: DEFAULT_WAIT,
            })
        );
        let upper = parse_window_args(&args(&["--shot", "B.PNG", "x.phoenixproj"]), 1).unwrap();
        assert_eq!(upper.shot.unwrap().output, PathBuf::from("B.PNG"));
    }

    #[test]
    fn every_option_of_the_picture_is_read() {
        let parsed = parse_window_args(
            &args(&[
                "--shot",
                "a.png",
                "--size",
                "1280x720",
                "--theme",
                "Light",
                "--wait",
                "12",
                "--replace",
                "--open",
                "x.phoenixproj",
                "--lang",
                "de",
            ]),
            1,
        )
        .unwrap();
        assert_eq!(parsed.lang, Some(Lang::De));
        assert_eq!(parsed.files, [PathBuf::from("x.phoenixproj")]);
        assert_eq!(
            parsed.shot,
            Some(ShotRequest {
                output: PathBuf::from("a.png"),
                replace: true,
                size: (1280, 720),
                theme: ShotTheme::Light,
                wait: 12,
            })
        );
    }

    #[test]
    fn a_wait_of_zero_and_of_the_limit_are_allowed() {
        for (text, wait) in [("0", 0), ("3600", 3600)] {
            let parsed = parse_window_args(&args(&["--shot", "a.png", "--wait", text]), 1);
            assert_eq!(parsed.unwrap().shot.unwrap().wait, wait);
        }
    }

    #[test]
    fn a_mistake_gives_its_reason() {
        for (list, reason) in [
            (vec!["--shot"], "needs a file to write"),
            (vec!["--shot", "a.jpg"], "must end in .png"),
            (vec!["--shot", "a.png", "--size"], "needs WIDTHxHEIGHT"),
            (
                vec!["--shot", "a.png", "--size", "10x10"],
                "from 320 to 8192",
            ),
            (
                vec!["--shot", "a.png", "--theme", "blue"],
                "forge, dark or light",
            ),
            (vec!["--shot", "a.png", "--wait", "-1"], "from 0 to 3600"),
            (vec!["--shot", "a.png", "--wait", "3601"], "from 0 to 3600"),
            (vec!["--size", "800x600"], "need --shot"),
            (vec!["--replace"], "need --shot"),
            (vec!["--lang"], "needs a language code"),
            (vec!["--lang", "xx"], "unknown language code"),
            (vec!["--open"], "needs a file"),
            (vec!["--config"], "needs a settings file"),
            (vec!["--nonsense"], "unknown option --nonsense"),
            (vec!["a.phoenixproj", "b.phoenixproj"], "only one file"),
        ] {
            let error = parse_window_args(&args(&list), 1).unwrap_err();
            assert!(error.contains(reason), "{list:?}: {error}");
        }
        let error = parse_window_args(&args(&["a", "b", "c"]), 2).unwrap_err();
        assert!(error.contains("at most 2 files"), "{error}");
    }

    #[test]
    fn the_part_that_shows_first_is_read_and_a_sketch_file_is_told_from_a_project() {
        for view in [StartView::Model, StartView::Sketch] {
            assert_eq!(StartView::parse(view.name()), Some(view));
        }
        assert_eq!(StartView::parse(" Sketch "), Some(StartView::Sketch));
        assert_eq!(StartView::parse("plan"), None);
        assert_eq!(StartView::default(), StartView::Model);
        assert!(is_sketch_file(Path::new("caja.phoenixsketch")));
        assert!(is_sketch_file(Path::new("dir/CAJA.PHOENIXSKETCH")));
        assert!(!is_sketch_file(Path::new("caja.phoenixproj")));
        assert!(!is_sketch_file(Path::new(".phoenixsketch")));
        let parsed = parse_window_args(
            &args(&[
                "--view",
                "sketch",
                "--open",
                "caja.phoenixsketch",
                "--shot",
                "a.png",
            ]),
            1,
        )
        .unwrap();
        assert_eq!(parsed.view, Some(StartView::Sketch));
        assert_eq!(parsed.files, [PathBuf::from("caja.phoenixsketch")]);
        assert_eq!(parse_window_args(&args(&["a.png"]), 1).unwrap().view, None);
        for (list, reason) in [
            (vec!["--view"], "needs model or sketch"),
            (vec!["--view", "plan"], "model or sketch"),
        ] {
            let error = parse_window_args(&args(&list), 1).unwrap_err();
            assert!(error.contains(reason), "{list:?}: {error}");
        }
    }
}
