// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch/settings.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The settings of the sketch: the solver (tolerance, iterations, step, damping), the limits of a
//! sketch, of its file and of the sketches of a project, and the limits of the profiles that are
//! raised or cut (the join of two ends, the least area, the sag of a curve).
//!
//! They live in `phoenix-cad-sketch.default.cfg`, the same form as the other settings files; the
//! code holds none of the values. A user file only needs the keys it changes.

use crate::config::Config;
use crate::CadError;

/// The shipped settings of the sketch, as text.
pub const DEFAULT_SKETCH_CONFIG: &str = include_str!("../../phoenix-cad-sketch.default.cfg");

/// The settings of the sketch with their types.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchSettings {
    /// The largest residual, in millimetres, of a solution.
    pub tolerance: f64,
    /// The most steps of the solver.
    pub max_iterations: u32,
    /// The largest move of a coordinate in one step, in millimetres.
    pub max_step: f64,
    /// The step of the central differences, in millimetres.
    pub fd_step: f64,
    /// The relative size under which a row of the Jacobian adds nothing.
    pub rank_tolerance: f64,
    /// The first damping.
    pub damping_start: f64,
    /// The factor by which the damping grows or shrinks.
    pub damping_factor: f64,
    /// The damping beyond which the solver stops.
    pub damping_max: f64,
    /// The gradient under which the solver is at a minimum.
    pub stall_tolerance: f64,
    /// The most milliseconds that the search for a solution takes, or 0 for no limit.
    pub time_limit_ms: u64,
    /// The samples of a span of a spline from which the search for its nearest point starts.
    pub spline_samples: usize,
    /// The steps of Newton that refine that search.
    pub spline_steps: usize,
    /// The most elements of a sketch.
    pub max_elements: usize,
    /// The most constraints of a sketch.
    pub max_constraints: usize,
    /// The largest file read.
    pub max_file_bytes: u64,
    /// The most sketches a project keeps in its file.
    pub max_sketches: usize,
    /// Two ends of lines and arcs this near, in millimetres on each axis, are the same corner of
    /// an outline.
    pub profile_join: f64,
    /// The least area, in square millimetres, of an outline or of a hole in it.
    pub profile_min_area: f64,
    /// The most, in millimetres, that an arc or a circle sags from the straight lines that stand
    /// for it in the checks of a profile and in the drawing.
    pub profile_chord: f64,
    /// Two points nearer than this, in millimetres, that no constraint joins are named by the
    /// check of a sketch.
    pub check_near: f64,
    /// A line nearer than this, in degrees, to horizontal or vertical without being so is named
    /// by the check of a sketch.
    pub check_angle: f64,
}

fn missing(key: &str) -> CadError {
    CadError::Config(format!("{key} is missing"))
}

fn real(c: &Config, key: &str, low: f64, high: f64) -> Result<f64, CadError> {
    let text = c.get(key).ok_or_else(|| missing(key))?;
    let value: f64 = text
        .parse()
        .map_err(|_| CadError::Config(format!("{key} is not a number")))?;
    if value.is_finite() && (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(CadError::Config(format!(
            "{key} must be from {low} to {high}"
        )))
    }
}

fn count(c: &Config, key: &str, low: u32, high: u32) -> Result<u32, CadError> {
    let value = c.number(key)?;
    if (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(CadError::Config(format!(
            "{key} must be from {low} to {high}"
        )))
    }
}

impl SketchSettings {
    /// The defaults that ship with the crate.
    pub fn defaults() -> SketchSettings {
        let config = Config::parse(DEFAULT_SKETCH_CONFIG).expect("the shipped settings are valid");
        SketchSettings::from_config(&config).expect("the shipped settings are complete")
    }

    /// The defaults with the keys of a user file put over them. Keys of other parts are accepted
    /// and ignored here.
    pub fn with_user_config(text: &str) -> Result<SketchSettings, CadError> {
        let mut config = Config::parse(DEFAULT_SKETCH_CONFIG)?;
        config.overlay(&Config::parse(text)?);
        SketchSettings::from_config(&config)
    }

    /// Reads the typed settings from a complete configuration.
    pub fn from_config(c: &Config) -> Result<SketchSettings, CadError> {
        let s = SketchSettings {
            tolerance: real(c, "sketch.tolerance", 1e-12, 1e-3)?,
            max_iterations: count(c, "sketch.max_iterations", 1, 100_000)?,
            max_step: real(c, "sketch.max_step", 1e-3, 1e6)?,
            fd_step: real(c, "sketch.fd_step", 1e-9, 1.0)?,
            rank_tolerance: real(c, "sketch.rank_tolerance", 1e-12, 0.1)?,
            damping_start: real(c, "sketch.damping_start", 1e-12, 1e6)?,
            damping_factor: real(c, "sketch.damping_factor", 1.5, 1000.0)?,
            damping_max: real(c, "sketch.damping_max", 1.0, 1e30)?,
            stall_tolerance: real(c, "sketch.stall_tolerance", 1e-15, 1.0)?,
            time_limit_ms: u64::from(count(c, "sketch.time_limit_ms", 0, 3_600_000)?),
            spline_samples: count(c, "sketch.spline_samples", 2, 1000)? as usize,
            spline_steps: count(c, "sketch.spline_steps", 1, 100)? as usize,
            max_elements: count(c, "sketch.max_elements", 1, 100_000)? as usize,
            max_constraints: count(c, "sketch.max_constraints", 1, 200_000)? as usize,
            max_file_bytes: u64::from(count(c, "sketch.max_file_bytes", 1024, 1 << 30)?),
            max_sketches: count(c, "sketch.max_sketches", 1, 10_000)? as usize,
            profile_join: real(c, "sketch.profile_join", 1e-6, 1.0)?,
            profile_min_area: real(c, "sketch.profile_min_area", 1e-9, 1e6)?,
            profile_chord: real(c, "sketch.profile_chord", 1e-5, 1.0)?,
            check_near: real(c, "sketch.check_near", 0.0, 1000.0)?,
            check_angle: real(c, "sketch.check_angle", 0.0, 44.0)?,
        };
        if s.damping_start >= s.damping_max {
            return Err(CadError::Config(
                "sketch.damping_start must be below sketch.damping_max".into(),
            ));
        }
        Ok(s)
    }
}

/// The text of the shipped settings of the sketch, to write them to a file.
pub fn default_file() -> &'static str {
    DEFAULT_SKETCH_CONFIG
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_gives_the_defaults() {
        let s = SketchSettings::defaults();
        assert_eq!(s.tolerance, 1e-8);
        assert_eq!(s.max_iterations, 100);
        assert_eq!(s.max_step, 50.0);
        assert_eq!(s.fd_step, 1e-4);
        assert_eq!(s.rank_tolerance, 1e-6);
        assert_eq!((s.damping_start, s.damping_factor), (1e-3, 10.0));
        assert_eq!(s.damping_max, 1e12);
        assert_eq!(s.stall_tolerance, 1e-7);
        assert_eq!(s.time_limit_ms, 15_000);
        assert_eq!((s.spline_samples, s.spline_steps), (16, 8));
        assert_eq!((s.max_elements, s.max_constraints), (500, 1000));
        assert_eq!(s.max_file_bytes, 1_048_576);
        assert_eq!(s.max_sketches, 64);
        assert_eq!(
            (s.profile_join, s.profile_min_area, s.profile_chord),
            (0.001, 0.01, 0.005)
        );
        assert_eq!(SketchSettings::with_user_config(default_file()).unwrap(), s);
    }

    #[test]
    fn a_user_file_changes_only_its_keys_and_can_share_a_file_with_the_other_settings() {
        let s = SketchSettings::with_user_config("[sketch]\nmax_iterations = 7\n").unwrap();
        assert_eq!(s.max_iterations, 7);
        assert_eq!(s.tolerance, 1e-8);
        let both = format!(
            "{}\n{}\n{}",
            crate::config::DEFAULT_CONFIG,
            crate::uiconfig::default_file(),
            default_file()
        );
        assert_eq!(
            SketchSettings::with_user_config(&both).unwrap(),
            SketchSettings::defaults()
        );
        assert!(crate::config::Settings::with_user_config(&both).is_ok());
        assert!(crate::uiconfig::UiSettings::with_user_config(&both).is_ok());
    }

    #[test]
    fn values_outside_their_range_or_not_numbers_are_refused() {
        for text in [
            "[sketch]\ntolerance = 0\n",
            "[sketch]\ntolerance = small\n",
            "[sketch]\nmax_iterations = 0\n",
            "[sketch]\ndamping_factor = 1\n",
            "[sketch]\ndamping_start = 100000000000000\n",
            "[sketch]\nmax_file_bytes = 10\n",
            "[sketch]\nfd_step = 5\n",
            "[sketch]\nprofile_join = 0\n",
            "[sketch]\nmax_sketches = 0\n",
            "[sketch]\nprofile_min_area = 0\n",
            "[sketch]\nprofile_chord = 2\n",
            "[sketch]\nspline_samples = 1\n",
            "[sketch]\nspline_steps = 0\n",
        ] {
            let error = SketchSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }
}
