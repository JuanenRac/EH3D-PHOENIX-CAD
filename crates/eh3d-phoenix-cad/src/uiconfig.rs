// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/uiconfig.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The settings of the window: the size it opens at, how the views turn and zoom, how a hole or a
//! post is dragged, how things are measured, how the files written from the window are made, the
//! box a new project starts with and the envelope checked when a project has no board.
//!
//! They live in `phoenix-cad-window.default.cfg`, the same form as the settings of the library;
//! the code holds none of the values. A user file only needs the keys it changes.

use crate::assembly::{Dim, Edge, MateKind};
use crate::catalog::Axis;
use crate::config::Config;
use crate::enclosure::{Enclosure, EnclosureParams, Face};
use crate::export::Format;
use crate::fins::FinAxis;
use crate::mount::BoreKind;
use crate::panels::SketchFormat;
use crate::units::{parse_angle, Angle, Unit};
use crate::{CadError, Length};

/// The shipped settings of the window, as text.
pub const DEFAULT_UI_CONFIG: &str = include_str!("../phoenix-cad-window.default.cfg");

/// What a step added from the window starts with. The position of a hole or a post moves along
/// by `pitch` for each try until the model accepts it, so that a second step does not land on the
/// first.
#[derive(Debug, Clone, PartialEq)]
pub struct NewStepDefaults {
    /// How many positions are tried before the step is refused.
    pub tries: u32,
    /// The distance between two tries.
    pub pitch: Length,
    /// The face of a new hole.
    pub hole_face: Face,
    /// The position `u` of a new hole.
    pub hole_u: Length,
    /// The position `v` of a new hole.
    pub hole_v: Length,
    /// The diameter of a new hole.
    pub hole_diameter: Length,
    /// The position `x` of a new post.
    pub post_x: Length,
    /// The position `y` of a new post.
    pub post_y: Length,
    /// The outer diameter of a new post.
    pub post_outer: Length,
    /// The height of a new post.
    pub post_height: Length,
    /// What the bore of a new post is for.
    pub post_kind: BoreKind,
    /// The diameter of the bore of a new post.
    pub post_bore_diameter: Length,
    /// The depth of the bore of a new post.
    pub post_bore_depth: Length,
    /// The height of a new extrusion.
    pub extrude_height: Length,
    /// The depth of a new pocket; zero cuts through the face.
    pub pocket_depth: Length,
    /// How many positions a new pattern has.
    pub pattern_count: u32,
    /// The step between two positions of a new line of holes or posts, along `u` or `x`.
    pub pattern_step: Length,
    /// The distance from the seed to the centre of a pattern that is changed to a circle, along
    /// both axes (so that the positions of a circle of four make a square the seed is a corner of).
    pub pattern_radius: Length,
    /// The angle between two positions of a circle.
    pub pattern_angle: Angle,
    /// The face of a new set of cooling fins.
    pub fin_face: Face,
    /// The direction the fins of a new set run.
    pub fin_along: FinAxis,
    /// How many fins a new set has.
    pub fin_count: u32,
    /// The thickness of a fin of a new set.
    pub fin_thickness: Length,
    /// The height of a fin of a new set.
    pub fin_height: Length,
    /// The distance from the middle of one fin to the middle of the next in a new set.
    pub fin_pitch: Length,
    /// Where the first fin of a new set is, across the direction they run.
    pub fin_first: Length,
    /// Where the fins of a new set start, along the direction they run.
    pub fin_start: Length,
    /// The length of a fin of a new set.
    pub fin_length: Length,
    /// The position `x` of a new part of the catalog (the smallest corner of its bounding box).
    pub part_x: Length,
    /// The position `y` of a new part of the catalog.
    pub part_y: Length,
    /// The position `z` of a new part of the catalog.
    pub part_z: Length,
    /// The direction the length of a new part of the catalog runs along.
    pub part_axis: Axis,
    /// The roll of a new part about its length, in quarter turns (0 to 3).
    pub part_roll: u8,
    /// The kind of a new mate: `gap`, `align` or `stack`.
    pub mate_kind: String,
    /// The side of the fixed part that the placed part goes on, for a new gap.
    pub mate_direction: Axis,
    /// The air between the two faces of a new gap.
    pub mate_distance: Length,
    /// The axis across the plane of a new alignment.
    pub mate_axis: Dim,
    /// The faces a new alignment puts on one plane.
    pub mate_edge: Edge,
    /// How far the middle of the placed part is from the middle of the fixed one, for a new offset.
    pub mate_offset: Length,
    /// The position of the plane of a new symmetry, across the axis of `mate_axis`.
    pub mate_plane: Length,
    /// The quarter turns of the roll of the placed part, for a new turn (0 to 3).
    pub mate_quarters: u8,
    /// The fraction of the fixed part, in thousandths, for a new proportion (0 to 1000).
    pub mate_permille: u16,
    /// The material of a new turned body, a name of the table of densities of the settings.
    pub turned_material: String,
}

impl NewStepDefaults {
    /// The mate of a kind (`gap`, `align` or `stack`) with the values of these defaults.
    pub fn mate_of(&self, kind: &str) -> Option<MateKind> {
        match kind {
            "gap" => Some(MateKind::Gap {
                direction: self.mate_direction,
                distance: self.mate_distance,
            }),
            "align" => Some(MateKind::Align {
                axis: self.mate_axis,
                edge: self.mate_edge,
            }),
            "stack" => Some(MateKind::Stack),
            "offset" => Some(MateKind::Offset {
                axis: self.mate_axis,
                distance: self.mate_offset,
            }),
            "symmetric" => Some(MateKind::Symmetric {
                axis: self.mate_axis,
                plane: self.mate_plane,
            }),
            "turn" => Some(MateKind::Turn {
                quarters: self.mate_quarters,
            }),
            "inset" => Some(MateKind::Inset {
                axis: self.mate_axis,
                edge: self.mate_edge,
                distance: self.mate_distance,
            }),
            "overlap" => Some(MateKind::Overlap {
                direction: self.mate_direction,
                distance: self.mate_distance,
            }),
            "proportion" => Some(MateKind::Proportion {
                axis: self.mate_axis,
                permille: self.mate_permille,
            }),
            "tangent" => Some(MateKind::Tangent {
                direction: self.mate_direction,
            }),
            "angle" => Some(MateKind::Angle {
                about: self.mate_axis,
                quarters: self.mate_quarters,
            }),
            _ => None,
        }
    }
}

/// How a hole or a post is dragged with the mouse in the views.
#[derive(Debug, Clone, PartialEq)]
pub struct DragSettings {
    /// Whether a dragged centre snaps to the grid when the window opens.
    pub snap: bool,
    /// The grid a dragged centre snaps to; zero means no grid.
    pub grid: Length,
    /// How near to the drawn centre, in pixels, a press has to be to pick the hole or the post.
    pub hit_radius: f64,
}

/// How the measurement tools of the views read and keep what they measure.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureSettings {
    /// The unit of a length; `None` is the unit shown everywhere else (`units.display`).
    pub unit: Option<Unit>,
    /// The decimals of a length.
    pub decimals: u32,
    /// The decimals of an angle, in degrees.
    pub angle_decimals: u32,
    /// How near to a drawn point or edge, in pixels, a click has to be to pick it.
    pub pick_radius: f64,
    /// How many readings are kept; the oldest is dropped.
    pub keep: u32,
    /// The size of the cross drawn on a point that is picked or measured.
    pub marker: Length,
}

/// How the files written from the window are made.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportSettings {
    /// The format the export dialog starts with.
    pub format: Format,
    /// Whether the box to write over an existing file is ticked when the window opens; the
    /// shipped value is no.
    pub overwrite: bool,
    /// The largest file written, in KiB.
    pub max_kib: u32,
}

/// How the panels of the Reports menu start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelSettings {
    /// Whether the hole panel starts by listing the drills and cutters instead of the holes.
    pub holes_tools: bool,
    /// Whether the placements panel starts with the parts pulled apart.
    pub explode: bool,
    /// The percentage the exploded view starts with (the settings of the library limit how far
    /// it may go).
    pub explode_percent: u32,
    /// The format the drawing of a sketch starts with.
    pub sketch_format: SketchFormat,
    /// The axis the revolve panel starts with.
    pub revolve_axis: crate::revolve::Axis,
    /// The turn, in whole degrees, the revolve panel starts with.
    pub revolve_angle: u32,
    /// The axis across the plane the section panel starts with.
    pub section_axis: crate::assembly::Dim,
    /// The position of the plane the section panel starts with.
    pub section_position: Length,
    /// The most planes the section panel cuts at once (the one it is asked for and the others).
    pub section_max_planes: u32,
    /// The most changes on each side of the present that the history panel lists.
    pub history_shown: u32,
    /// The most fields the history panel names under each change (0 names none).
    pub history_fields: u32,
    /// The side, in pixels, of the small picture of each plane of the section panel.
    pub section_preview_size: u32,
    /// The margin, in pixels, between the outline and the edge of that picture.
    pub section_preview_margin: u32,
    /// The side, in pixels, of the picture of a DXF drawing in the import panel.
    pub import_preview_size: u32,
    /// How many lines make a full circle in that picture.
    pub import_preview_segments: u32,
    /// The most positions the pattern panel lists (the rest are counted).
    pub part_pattern_shown: u32,
    /// The side, in pixels, of the plan of the pattern panel.
    pub pattern_preview_size: u32,
    /// The unit the panel that imports a DXF drawing starts with: `mm`, `cm`, `m` or `in`.
    pub import_unit: String,
    /// The face the sketch of an imported DXF drawing starts on.
    pub import_face: crate::enclosure::Face,
}

impl PanelSettings {
    /// The settings of the shipped file.
    pub fn shipped() -> PanelSettings {
        UiSettings::defaults().panels
    }
}

/// What the box made round the board of the branch `pcb` starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteSettings {
    /// The room between the board and the walls.
    pub board_gap: Length,
    /// The room above the tallest part of the board.
    pub board_headroom: Length,
    /// The height of the post under each mounting hole.
    pub post_height: Length,
    /// The screw of the posts, a name of the table of screws.
    pub post_screw: String,
    /// What the bore of a post is made for.
    pub post_kind: BoreKind,
    /// The room every part of the board must have when the fit is checked.
    pub part_clearance: Length,
    /// The room round a connector in its opening.
    pub opening_clearance: Length,
    /// The width of the sheet of the flat faces that are handed back.
    pub sheet_width: Length,
    /// The room between two flat faces on that sheet.
    pub sheet_gap: Length,
    /// The public key files that check the signatures of a project of the suite.
    pub trusted_keys: Vec<String>,
}

impl SuiteSettings {
    fn from_config(c: &Config) -> Result<SuiteSettings, CadError> {
        let room = |key: &str| {
            let value = c.length(key)?;
            if value.get() >= 0 {
                Ok(value)
            } else {
                Err(CadError::Config(format!("{key} must not be negative")))
            }
        };
        let post_height = c.length("suite.post_height")?;
        if post_height.get() <= 0 {
            return Err(CadError::Config(
                "suite.post_height must be above zero".to_owned(),
            ));
        }
        let post_screw = c
            .get("suite.post_screw")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| missing("suite.post_screw"))?
            .to_owned();
        let kind = c
            .get("suite.post_kind")
            .ok_or_else(|| missing("suite.post_kind"))?;
        Ok(SuiteSettings {
            board_gap: room("suite.board_gap")?,
            board_headroom: room("suite.board_headroom")?,
            post_height,
            post_screw,
            part_clearance: room("suite.part_clearance")?,
            opening_clearance: room("suite.opening_clearance")?,
            sheet_width: room("suite.sheet_width")?,
            sheet_gap: room("suite.sheet_gap")?,
            trusted_keys: match c.get("suite.trusted_keys") {
                None | Some("" | "none") => Vec::new(),
                Some(list) => list
                    .split(';')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_owned)
                    .collect(),
            },
            post_kind: BoreKind::from_name(kind).ok_or_else(|| {
                CadError::Config(format!(
                    "suite.post_kind: {kind} is not insert or self-tapping"
                ))
            })?,
        })
    }
}

/// The settings of the window with their types.
#[derive(Debug, Clone, PartialEq)]
pub struct UiSettings {
    /// The size of the window when it opens, in pixels.
    pub window_size: (u32, u32),
    /// The smallest size of the window, in pixels.
    pub window_min: (u32, u32),
    /// The minutes between two recovery copies of work that is not saved; 0 writes none.
    pub autosave_minutes: u32,
    /// The turn of the 3D view about the vertical axis, in degrees.
    pub yaw: f64,
    /// The angle of the 3D view above the horizon, in degrees.
    pub pitch: f64,
    /// The smallest zoom of a view.
    pub zoom_min: f64,
    /// The largest zoom of a view.
    pub zoom_max: f64,
    /// Degrees of turn for each pixel dragged.
    pub rotate_speed: f64,
    /// The zoom for each unit of the mouse wheel.
    pub wheel_speed: f64,
    /// The segments of the circle that draws a hole or a post.
    pub circle_segments: u32,
    /// The pixels left empty around a drawing.
    pub margin: f64,
    /// The box a new project starts with.
    pub new_box: EnclosureParams,
    /// What the box made round the board of a project of the suite starts with.
    pub suite: SuiteSettings,
    /// The length, the width and the height of the envelope checked without a board.
    pub fit: [Length; 3],
    /// The size given to an edge that goes from sharp to rounded or chamfered.
    pub edge_size: Length,
    /// What a step added from the window starts with.
    pub new_step: NewStepDefaults,
    /// How a hole or a post is dragged.
    pub drag: DragSettings,
    /// How things are measured.
    pub measure: MeasureSettings,
    /// How the files written from the window are made.
    pub export: ExportSettings,
    /// How the panels of the Reports menu start.
    pub panels: PanelSettings,
    /// The limits of the panel «Attachments» (`[attachments] max_mb`, `[viewer] max_*_mb`).
    pub attachments: eh3d_attachpanel::PanelLimits,
    /// The limits of the view of a file of another program (`[model_view]`).
    pub model_view: ModelViewSettings,
}

/// The settings of the view of a file of another program.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelViewSettings {
    /// The largest file that is read, in megabytes.
    pub max_mb: u32,
    /// The most triangles that are drawn.
    pub max_triangles: u32,
    /// An edge is drawn when its two triangles turn by more than this many degrees.
    pub edge_angle: f64,
    /// Whether the light follows the surface between its sharp edges when a file is opened.
    pub smooth: bool,
    /// Whether a cut solid is closed by a face when a file is opened.
    pub cut_face: bool,
    /// The points looked at along each side of a pixel while nothing is being dragged.
    pub samples: u32,
    /// The threads that draw the picture; 0 takes what the computer has.
    pub threads: u32,
    /// The most memory of the buffers of the picture, in megabytes.
    pub max_buffer_mb: u32,
}

impl ModelViewSettings {
    fn from_config(c: &Config) -> Result<ModelViewSettings, CadError> {
        Ok(ModelViewSettings {
            max_mb: count(c, "model_view.max_mb", 1, 1024)?,
            max_triangles: count(c, "model_view.max_triangles", 100, 2_000_000)?,
            edge_angle: real(c, "model_view.edge_angle", 0.0, 180.0)?,
            smooth: count(c, "model_view.smooth", 0, 1)? == 1,
            cut_face: count(c, "model_view.cut_face", 0, 1)? == 1,
            samples: count(c, "model_view.samples", 1, 3)?,
            threads: count(c, "model_view.threads", 0, 16)?,
            max_buffer_mb: count(c, "model_view.max_buffer_mb", 16, 2048)?,
        })
    }
}

/// The limits of the panel of the attachments: the keys of the sections `[attachments]` and
/// `[viewer]`, which the panel itself reads and checks.
fn attachment_limits(c: &Config) -> Result<eh3d_attachpanel::PanelLimits, CadError> {
    let mut limits = eh3d_attachpanel::PanelLimits::default();
    for key in c.keys() {
        if !eh3d_attachpanel::PanelLimits::is_key(key) {
            continue;
        }
        let value = c.get(key).unwrap_or_default();
        if !limits.apply(key, value) {
            return Err(CadError::Config(format!(
                "{key} is not a limit of the attachments or its value is not a whole number from 1 to 4096"
            )));
        }
    }
    Ok(limits)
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

fn word<'a>(c: &'a Config, key: &str) -> Result<&'a str, CadError> {
    c.get(key).ok_or_else(|| missing(key))
}

fn positive(c: &Config, key: &str) -> Result<Length, CadError> {
    let value = c.length(key)?;
    if value.get() > 0 {
        Ok(value)
    } else {
        Err(CadError::Config(format!("{key} must be positive")))
    }
}

impl NewStepDefaults {
    fn from_config(c: &Config) -> Result<NewStepDefaults, CadError> {
        let face = word(c, "new_step.hole_face")?;
        let kind = word(c, "new_step.post_kind")?;
        let fin_face = word(c, "new_step.fin_face")?;
        let fin_along = word(c, "new_step.fin_along")?;
        let part_axis = word(c, "new_step.part_axis")?;
        let part_roll = count(c, "new_step.part_roll", 0, 270)?;
        let mate_kind = word(c, "new_step.mate_kind")?;
        if ![
            "gap",
            "align",
            "stack",
            "offset",
            "symmetric",
            "turn",
            "inset",
            "proportion",
            "overlap",
            "tangent",
            "angle",
        ]
        .contains(&mate_kind)
        {
            return Err(CadError::Config(format!(
                "new_step.mate_kind: {mate_kind} is not gap, align, stack, offset, symmetric, turn, inset, proportion, overlap, tangent or angle"
            )));
        }
        let mate_direction = word(c, "new_step.mate_direction")?;
        let mate_axis = word(c, "new_step.mate_axis")?;
        let mate_edge = word(c, "new_step.mate_edge")?;
        let turned_material = word(c, "new_step.turned_material")?;
        if turned_material.is_empty() {
            return Err(CadError::Config(
                "new_step.turned_material must name a material".into(),
            ));
        }
        let mate_distance = c.length("new_step.mate_distance")?;
        if mate_distance.get() < 0 {
            return Err(CadError::Config(
                "new_step.mate_distance must not be negative".into(),
            ));
        }
        if part_roll % 90 != 0 {
            return Err(CadError::Config(
                "new_step.part_roll must be 0, 90, 180 or 270".into(),
            ));
        }
        Ok(NewStepDefaults {
            tries: count(c, "new_step.tries", 1, 1000)?,
            pitch: c.length("new_step.pitch")?,
            hole_face: Face::from_name(face).ok_or_else(|| {
                CadError::Config(format!("new_step.hole_face: {face} is not a face"))
            })?,
            hole_u: c.length("new_step.hole_u")?,
            hole_v: c.length("new_step.hole_v")?,
            hole_diameter: c.length("new_step.hole_diameter")?,
            post_x: c.length("new_step.post_x")?,
            post_y: c.length("new_step.post_y")?,
            post_outer: c.length("new_step.post_outer")?,
            post_height: c.length("new_step.post_height")?,
            post_kind: BoreKind::from_name(kind).ok_or_else(|| {
                CadError::Config(format!(
                    "new_step.post_kind: {kind} is not insert or self-tapping"
                ))
            })?,
            post_bore_diameter: c.length("new_step.post_bore_diameter")?,
            post_bore_depth: c.length("new_step.post_bore_depth")?,
            extrude_height: c.length("new_step.extrude_height")?,
            pocket_depth: c.length("new_step.pocket_depth")?,
            pattern_count: count(c, "new_step.pattern_count", 2, 1000)?,
            pattern_step: positive(c, "new_step.pattern_step")?,
            pattern_radius: positive(c, "new_step.pattern_radius")?,
            pattern_angle: {
                let key = "new_step.pattern_angle";
                let angle = parse_angle(word(c, key)?)
                    .map_err(|e| CadError::Config(format!("{key}: {e}")))?;
                if angle == Angle::ZERO {
                    return Err(CadError::Config(format!("{key} must not be zero")));
                }
                angle
            },
            fin_face: Face::from_name(fin_face).ok_or_else(|| {
                CadError::Config(format!("new_step.fin_face: {fin_face} is not a face"))
            })?,
            fin_along: FinAxis::from_name(fin_along).ok_or_else(|| {
                CadError::Config(format!("new_step.fin_along: {fin_along} is not u or v"))
            })?,
            fin_count: count(c, "new_step.fin_count", 1, 1000)?,
            fin_thickness: positive(c, "new_step.fin_thickness")?,
            fin_height: positive(c, "new_step.fin_height")?,
            fin_pitch: positive(c, "new_step.fin_pitch")?,
            fin_first: c.length("new_step.fin_first")?,
            fin_start: c.length("new_step.fin_start")?,
            fin_length: positive(c, "new_step.fin_length")?,
            part_x: c.length("new_step.part_x")?,
            part_y: c.length("new_step.part_y")?,
            part_z: c.length("new_step.part_z")?,
            part_axis: Axis::from_name(part_axis).ok_or_else(|| {
                CadError::Config(format!(
                    "new_step.part_axis: {part_axis} is not +x, -x, +y, -y, +z or -z"
                ))
            })?,
            part_roll: u8::try_from(part_roll / 90).unwrap_or(0),
            mate_kind: mate_kind.to_string(),
            mate_direction: Axis::from_name(mate_direction).ok_or_else(|| {
                CadError::Config(format!(
                    "new_step.mate_direction: {mate_direction} is not +x, -x, +y, -y, +z or -z"
                ))
            })?,
            mate_distance,
            mate_axis: Dim::from_name(mate_axis).ok_or_else(|| {
                CadError::Config(format!("new_step.mate_axis: {mate_axis} is not x, y or z"))
            })?,
            mate_edge: Edge::from_name(mate_edge).ok_or_else(|| {
                CadError::Config(format!(
                    "new_step.mate_edge: {mate_edge} is not min, max or center"
                ))
            })?,
            turned_material: turned_material.to_string(),
            mate_offset: c.length("new_step.mate_offset")?,
            mate_plane: c.length("new_step.mate_plane")?,
            mate_quarters: u8::try_from(count(c, "new_step.mate_quarters", 0, 3)?).unwrap_or(0),
            mate_permille: u16::try_from(count(c, "new_step.mate_permille", 0, 1000)?)
                .unwrap_or(500),
        })
    }
}

impl DragSettings {
    fn from_config(c: &Config) -> Result<DragSettings, CadError> {
        let grid = c.length("drag.grid")?;
        if grid.get() < 0 || grid.get() > 1_000_000_000 {
            return Err(CadError::Config(
                "drag.grid must be from 0 mm to 1000 mm".into(),
            ));
        }
        Ok(DragSettings {
            snap: count(c, "drag.snap", 0, 1)? == 1,
            grid,
            hit_radius: real(c, "drag.hit_radius", 1.0, 200.0)?,
        })
    }
}

impl MeasureSettings {
    fn from_config(c: &Config) -> Result<MeasureSettings, CadError> {
        let unit = match word(c, "measure.unit")? {
            "display" => None,
            other => Some(Unit::from_suffix(other).ok_or_else(|| {
                CadError::Config(format!("measure.unit: {other} is not a unit or display"))
            })?),
        };
        Ok(MeasureSettings {
            unit,
            decimals: count(c, "measure.decimals", 0, 12)?,
            angle_decimals: count(c, "measure.angle_decimals", 0, 9)?,
            pick_radius: real(c, "measure.pick_radius", 1.0, 200.0)?,
            keep: count(c, "measure.keep", 1, 1000)?,
            marker: c.length("measure.marker")?,
        })
    }
}

impl ExportSettings {
    fn from_config(c: &Config) -> Result<ExportSettings, CadError> {
        let name = word(c, "export.format")?;
        Ok(ExportSettings {
            format: Format::from_name(name).ok_or_else(|| {
                CadError::Config(format!(
                    "export.format: {name} is not a format of the export menu"
                ))
            })?,
            overwrite: count(c, "export.overwrite", 0, 1)? == 1,
            max_kib: count(c, "export.max_kib", 1, 1_048_576)?,
        })
    }
}

impl PanelSettings {
    fn from_config(c: &Config) -> Result<PanelSettings, CadError> {
        let name = word(c, "panels.sketch_format")?;
        let axis = word(c, "panels.revolve_axis")?;
        let section_axis = word(c, "panels.section_axis")?;
        let import_unit = word(c, "panels.import_unit")?;
        let import_face = word(c, "panels.import_face")?;
        Ok(PanelSettings {
            holes_tools: count(c, "panels.holes_tools", 0, 1)? == 1,
            explode: count(c, "panels.explode", 0, 1)? == 1,
            explode_percent: count(
                c,
                "panels.explode_percent",
                0,
                crate::placement::EXPLODE_CAP_PERCENT,
            )?,
            sketch_format: SketchFormat::from_name(name).ok_or_else(|| {
                CadError::Config(format!("panels.sketch_format: {name} is not dxf or svg"))
            })?,
            revolve_axis: crate::revolve::Axis::from_name(axis).ok_or_else(|| {
                CadError::Config(format!("panels.revolve_axis: {axis} is not x or y"))
            })?,
            revolve_angle: count(c, "panels.revolve_angle", 1, 360)?,
            section_axis: crate::assembly::Dim::from_name(section_axis).ok_or_else(|| {
                CadError::Config(format!(
                    "panels.section_axis: {section_axis} is not x, y or z"
                ))
            })?,
            section_position: c.length("panels.section_position")?,
            section_max_planes: count(c, "panels.section_max_planes", 1, 64)?,
            history_shown: count(c, "panels.history_shown", 1, 10_000)?,
            history_fields: count(c, "panels.history_fields", 0, 100)?,
            section_preview_size: count(c, "panels.section_preview_size", 60, 1000)?,
            section_preview_margin: count(c, "panels.section_preview_margin", 0, 100)?,
            part_pattern_shown: count(c, "panels.part_pattern_shown", 1, 10_000)?,
            pattern_preview_size: count(c, "panels.pattern_preview_size", 60, 1000)?,
            import_preview_size: count(c, "panels.import_preview_size", 60, 1000)?,
            import_preview_segments: count(c, "panels.import_preview_segments", 8, 360)?,
            import_unit: crate::dxf_import::unit_nm(import_unit)
                .map(|_| import_unit.to_string())
                .ok_or_else(|| {
                    CadError::Config(format!(
                        "panels.import_unit: {import_unit} is not mm, cm, m or in"
                    ))
                })?,
            import_face: crate::enclosure::Face::from_name(import_face).ok_or_else(|| {
                CadError::Config(format!("panels.import_face: {import_face} is not a face"))
            })?,
        })
    }
}

impl UiSettings {
    /// The defaults that ship with the crate.
    pub fn defaults() -> UiSettings {
        let config = Config::parse(DEFAULT_UI_CONFIG).expect("the shipped settings are valid");
        UiSettings::from_config(&config).expect("the shipped settings are complete")
    }

    /// The defaults with the keys of a user file put over them. Keys of other parts (the
    /// settings of the library) are accepted and ignored here.
    pub fn with_user_config(text: &str) -> Result<UiSettings, CadError> {
        let mut config = Config::parse(DEFAULT_UI_CONFIG)?;
        config.overlay(&Config::parse(text)?);
        UiSettings::from_config(&config)
    }

    /// Reads the typed settings from a complete configuration.
    pub fn from_config(c: &Config) -> Result<UiSettings, CadError> {
        let window_size = (
            count(c, "window.width", 320, 8192)?,
            count(c, "window.height", 240, 8192)?,
        );
        let window_min = (
            count(c, "window.min_width", 200, 8192)?,
            count(c, "window.min_height", 150, 8192)?,
        );
        let new_box = EnclosureParams {
            inner_length: c.length("new_box.inner_length")?,
            inner_width: c.length("new_box.inner_width")?,
            inner_height: c.length("new_box.inner_height")?,
            wall: c.length("new_box.wall")?,
            floor: c.length("new_box.floor")?,
            lid: c.length("new_box.lid")?,
            edge_margin: c.length("new_box.edge_margin")?,
            min_web: c.length("new_box.min_web")?,
        };
        Enclosure::new(new_box).map_err(|e| CadError::Config(format!("new_box: {e}")))?;
        let zoom_min = real(c, "view.zoom_min", 0.01, 1.0)?;
        let zoom_max = real(c, "view.zoom_max", 1.0, 1000.0)?;
        Ok(UiSettings {
            window_size,
            window_min,
            autosave_minutes: count(c, "autosave.minutes", 0, 1440)?,
            yaw: real(c, "view.yaw", -360.0, 360.0)?,
            pitch: real(c, "view.pitch", 0.0, 90.0)?,
            zoom_min,
            zoom_max,
            rotate_speed: real(c, "view.rotate_speed", 0.01, 10.0)?,
            wheel_speed: real(c, "view.wheel_speed", 0.00001, 0.1)?,
            circle_segments: count(c, "view.circle_segments", 8, 256)?,
            margin: real(c, "view.margin", 0.0, 400.0)?,
            new_box,
            suite: SuiteSettings::from_config(c)?,
            fit: [
                c.length("fit.length")?,
                c.length("fit.width")?,
                c.length("fit.height")?,
            ],
            edge_size: c.length("edges.size")?,
            new_step: NewStepDefaults::from_config(c)?,
            drag: DragSettings::from_config(c)?,
            measure: MeasureSettings::from_config(c)?,
            export: ExportSettings::from_config(c)?,
            panels: PanelSettings::from_config(c)?,
            attachments: attachment_limits(c)?,
            model_view: ModelViewSettings::from_config(c)?,
        })
    }
}

/// The text of the shipped settings of the window, to write them to a file.
pub fn default_file() -> &'static str {
    DEFAULT_UI_CONFIG
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    #[test]
    fn the_shipped_file_gives_the_defaults() {
        let s = UiSettings::defaults();
        assert_eq!(s.window_size, (1180, 760));
        assert_eq!(s.window_min, (760, 480));
        assert_eq!((s.yaw, s.pitch), (35.0, 28.0));
        assert_eq!((s.zoom_min, s.zoom_max), (0.2, 12.0));
        assert_eq!(s.circle_segments, 32);
        assert_eq!(s.new_box.inner_length, mm(100));
        assert_eq!(s.new_box.min_web, mm(2));
        assert_eq!(s.fit, [mm(90), mm(50), mm(20)]);
        assert_eq!(s.edge_size, mm(1));
        let n = &s.new_step;
        assert_eq!((n.tries, n.pitch), (12, mm(12)));
        assert_eq!(n.hole_face, Face::Front);
        assert_eq!(
            (n.hole_u, n.hole_v, n.hole_diameter),
            (mm(14), mm(15), mm(6))
        );
        assert_eq!(n.post_kind, BoreKind::Insert);
        assert_eq!(n.post_bore_diameter, Length::new(4_200_000).unwrap());
        assert!(s.drag.snap);
        assert_eq!(s.drag.grid, Length::new(500_000).unwrap());
        assert_eq!(s.drag.hit_radius, 12.0);
        assert_eq!(s.measure.unit, None);
        assert_eq!((s.measure.decimals, s.measure.angle_decimals), (3, 2));
        assert_eq!((s.measure.pick_radius, s.measure.keep), (10.0, 16));
        assert_eq!(s.measure.marker, Length::new(1_500_000).unwrap());
        assert_eq!(s.export.format, Format::Script);
        assert!(!s.export.overwrite);
        assert_eq!(s.export.max_kib, 65_536);
        assert!(!s.panels.holes_tools);
        assert!(!s.panels.explode);
        assert_eq!(s.panels.explode_percent, 50);
        assert_eq!(s.panels.sketch_format, SketchFormat::Dxf);
        assert_eq!(s.panels.revolve_axis, crate::revolve::Axis::X);
        assert_eq!(s.panels.revolve_angle, 360);
        assert_eq!(s.panels.section_axis, crate::assembly::Dim::Z);
        assert_eq!(s.panels.section_position, mm(0));
        assert_eq!(s.panels.history_shown, 50);
        assert_eq!(
            (
                s.panels.section_max_planes,
                s.panels.section_preview_size,
                s.panels.section_preview_margin
            ),
            (6, 180, 8)
        );
        assert_eq!(
            (
                s.panels.import_preview_size,
                s.panels.import_preview_segments
            ),
            (240, 24)
        );
        assert_eq!(
            (s.panels.part_pattern_shown, s.panels.pattern_preview_size),
            (24, 240)
        );
        assert_eq!(s.panels.import_unit, "mm");
        assert_eq!(s.panels.import_face, crate::enclosure::Face::Front);
        assert_eq!((n.pattern_count, n.pattern_step), (4, mm(10)));
        assert_eq!(n.pattern_radius, mm(5));
        assert_eq!(n.pattern_angle, Angle::from_deg(90).unwrap());
        assert_eq!(
            (n.fin_face, n.fin_along, n.fin_count),
            (Face::Top, FinAxis::U, 5)
        );
        assert_eq!(
            (n.fin_thickness, n.fin_height, n.fin_pitch),
            (mm(2), mm(15), mm(8))
        );
        assert_eq!(
            (n.fin_first, n.fin_start, n.fin_length),
            (mm(12), mm(10), mm(80))
        );
        assert_eq!((n.part_x, n.part_y, n.part_z), (mm(0), mm(0), mm(0)));
        assert_eq!((n.part_axis, n.part_roll), (Axis::PlusZ, 0));
        assert_eq!(n.mate_kind, "stack");
        assert_eq!((n.mate_direction, n.mate_distance), (Axis::PlusZ, mm(0)));
        assert_eq!((n.mate_axis, n.mate_edge), (Dim::Z, Edge::Min));
        assert_eq!(n.turned_material, "PLA");
        assert_eq!(
            (n.mate_offset, n.mate_plane, n.mate_quarters),
            (mm(0), mm(0), 1)
        );
        assert_eq!(
            n.mate_of("offset"),
            Some(MateKind::Offset {
                axis: Dim::Z,
                distance: mm(0)
            })
        );
        assert_eq!(
            n.mate_of("symmetric"),
            Some(MateKind::Symmetric {
                axis: Dim::Z,
                plane: mm(0)
            })
        );
        assert_eq!(n.mate_of("turn"), Some(MateKind::Turn { quarters: 1 }));
        assert_eq!(n.mate_permille, 500);
        assert_eq!(
            n.mate_of("proportion"),
            Some(MateKind::Proportion {
                axis: Dim::Z,
                permille: 500
            })
        );
        assert_eq!(n.mate_of("stack"), Some(MateKind::Stack));
        assert_eq!(
            n.mate_of("gap"),
            Some(MateKind::Gap {
                direction: Axis::PlusZ,
                distance: mm(0)
            })
        );
        assert_eq!(
            n.mate_of("align"),
            Some(MateKind::Align {
                axis: Dim::Z,
                edge: Edge::Min
            })
        );
        assert_eq!(n.mate_of("glue"), None);
    }

    #[test]
    fn the_panels_are_read_and_checked() {
        let s = UiSettings::with_user_config(
            "[panels]
holes_tools = 1
explode = 1
explode_percent = 120
sketch_format = svg
revolve_axis = y
revolve_angle = 90
import_unit = in
import_face = top
",
        )
        .unwrap();
        assert_eq!(s.panels.import_unit, "in");
        assert_eq!(s.panels.import_face, crate::enclosure::Face::Top);
        assert_eq!(s.panels.revolve_axis, crate::revolve::Axis::Y);
        assert_eq!(s.panels.revolve_angle, 90);
        assert!(s.panels.holes_tools);
        assert!(s.panels.explode);
        assert_eq!(s.panels.explode_percent, 120);
        assert_eq!(s.panels.sketch_format, SketchFormat::Svg);
        assert_eq!(PanelSettings::shipped(), UiSettings::defaults().panels);
        for bad in [
            "[panels]
holes_tools = 2
",
            "[panels]
explode = yes
",
            "[panels]
explode_percent = 10001
",
            "[panels]
explode_percent = -1
",
            "[panels]
sketch_format = pdf
",
            "[panels]
revolve_axis = z
",
            "[panels]
section_axis = w
",
            "[panels]
import_unit = ft
",
            "[panels]
import_face = middle
",
            "[panels]
revolve_angle = 0
",
            "[panels]
revolve_angle = 361
",
        ] {
            assert!(UiSettings::with_user_config(bad).is_err(), "{bad}");
        }
        // 10 000 percent is the most
        assert!(UiSettings::with_user_config(
            "[panels]
explode_percent = 10000
"
        )
        .is_ok());
    }

    #[test]
    fn the_minutes_of_the_recovery_copies_are_read_and_checked() {
        assert_eq!(UiSettings::defaults().autosave_minutes, 5);
        for (text, minutes) in [("0", 0), ("1", 1), ("1440", 1440)] {
            let s = UiSettings::with_user_config(&format!("[autosave]\nminutes = {text}\n"));
            assert_eq!(s.unwrap().autosave_minutes, minutes);
        }
        for text in ["1441", "-1", "often"] {
            let e = UiSettings::with_user_config(&format!("[autosave]\nminutes = {text}\n"))
                .unwrap_err();
            assert_eq!(e.code(), "PHOENIX-CAD-011", "{text}: {e}");
        }
    }

    #[test]
    fn the_export_is_read_and_checked() {
        let s = UiSettings::with_user_config(
            "[export]
format = step
overwrite = 1
max_kib = 512
",
        )
        .unwrap();
        assert_eq!(s.export.format, Format::Step);
        assert!(s.export.overwrite);
        assert_eq!(s.export.max_kib, 512);
        let report = UiSettings::with_user_config(
            "[export]
format = report
",
        )
        .unwrap();
        assert_eq!(report.export.format, Format::Report);
        // 1 KiB is the least and 1 048 576 KiB (1 GiB) the most
        assert_eq!(
            UiSettings::with_user_config(
                "[export]
max_kib = 1
"
            )
            .unwrap()
            .export
            .max_kib,
            1
        );
        for text in [
            "[export]
format = pdf
",
            "[export]
format = 
",
            "[export]
overwrite = 2
",
            "[export]
max_kib = 0
",
            "[export]
max_kib = 1048577
",
            "[export]
max_kib = big
",
        ] {
            let error = UiSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }

    #[test]
    fn the_dragging_and_the_measuring_are_read_and_checked() {
        let s = UiSettings::with_user_config(
            "[drag]
snap = 0
grid = 1/16 in
hit_radius = 20
[measure]
unit = in
decimals = 4
keep = 3
",
        )
        .unwrap();
        assert!(!s.drag.snap);
        assert_eq!(s.drag.grid, Length::new(1_587_500).unwrap());
        assert_eq!(s.drag.hit_radius, 20.0);
        assert_eq!(s.measure.unit, Some(Unit::Inch));
        assert_eq!((s.measure.decimals, s.measure.keep), (4, 3));
        let none = UiSettings::with_user_config(
            "[drag]
grid = 0 mm
",
        )
        .unwrap();
        assert_eq!(none.drag.grid, Length::ZERO);
        for text in [
            "[drag]
grid = -1 mm
",
            "[drag]
grid = 2 m
",
            "[drag]
snap = 2
",
            "[drag]
hit_radius = 0
",
            "[drag]
hit_radius = near
",
            "[measure]
unit = furlong
",
            "[measure]
decimals = 13
",
            "[measure]
angle_decimals = 10
",
            "[measure]
pick_radius = 500
",
            "[measure]
keep = 0
",
            "[measure]
marker = big
",
        ] {
            let error = UiSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }

    #[test]
    fn the_defaults_of_a_new_step_are_read_and_checked() {
        let s =
            UiSettings::with_user_config("[new_step]\nhole_face = top\npost_kind = self-tapping\n")
                .unwrap();
        assert_eq!(s.new_step.hole_face, Face::Top);
        assert_eq!(s.new_step.post_kind, BoreKind::SelfTapping);
        let s = UiSettings::with_user_config(
            "[new_step]\npattern_count = 1000\npattern_step = 2.5 mm\npattern_radius = 1/2 in\npattern_angle = 22.5 deg\n",
        )
        .unwrap();
        assert_eq!(s.new_step.pattern_count, 1000);
        assert_eq!(s.new_step.pattern_step, Length::new(2_500_000).unwrap());
        assert_eq!(s.new_step.pattern_radius, Length::new(12_700_000).unwrap());
        assert_eq!(s.new_step.pattern_angle.get(), 22_500_000_000);
        let s = UiSettings::with_user_config(
            "[new_step]\nfin_face = right\nfin_along = v\nfin_count = 1000\nfin_first = 0 mm\n",
        )
        .unwrap();
        assert_eq!(
            (
                s.new_step.fin_face,
                s.new_step.fin_along,
                s.new_step.fin_count
            ),
            (Face::Right, FinAxis::V, 1000)
        );
        assert_eq!(s.new_step.fin_first, Length::ZERO);
        let s = UiSettings::with_user_config(
            "[new_step]\npart_x = -5 mm\npart_y = 1 in\npart_axis = -y\npart_roll = 270\n",
        )
        .unwrap();
        assert_eq!(s.new_step.part_x, Length::new(-5_000_000).unwrap());
        assert_eq!(s.new_step.part_y, Length::new(25_400_000).unwrap());
        assert_eq!(
            (s.new_step.part_axis, s.new_step.part_roll),
            (Axis::MinusY, 3)
        );
        let s = UiSettings::with_user_config(
            "[new_step]\nmate_kind = gap\nmate_direction = -y\nmate_distance = 2.5 mm\nmate_axis = x\nmate_edge = center\n",
        )
        .unwrap();
        assert_eq!(s.new_step.mate_kind, "gap");
        assert_eq!(
            s.new_step.mate_of("gap"),
            Some(MateKind::Gap {
                direction: Axis::MinusY,
                distance: Length::new(2_500_000).unwrap()
            })
        );
        assert_eq!(
            s.new_step.mate_of("align"),
            Some(MateKind::Align {
                axis: Dim::X,
                edge: Edge::Center
            })
        );
        for text in [
            "[new_step]\nmate_kind = glue\n",
            "[new_step]\nmate_direction = up\n",
            "[new_step]\nmate_axis = w\n",
            "[new_step]\nmate_edge = middle\n",
            "[new_step]\nmate_distance = -1 mm\n",
            "[new_step]\nmate_distance = far\n",
            "[new_step]\nhole_face = side\n",
            "[new_step]\npost_kind = glue\n",
            "[new_step]\ntries = 0\n",
            "[new_step]\npitch = wide\n",
            "[new_step]\npattern_count = 1\n",
            "[new_step]\npattern_count = 1001\n",
            "[new_step]\npattern_step = 0 mm\n",
            "[new_step]\npattern_radius = -1 mm\n",
            "[new_step]\npattern_angle = 0\n",
            "[new_step]\npattern_angle = round\n",
            "[new_step]\nfin_face = roof\n",
            "[new_step]\nfin_along = w\n",
            "[new_step]\nfin_count = 0\n",
            "[new_step]\nfin_count = 1001\n",
            "[new_step]\nfin_thickness = 0 mm\n",
            "[new_step]\nfin_height = -2 mm\n",
            "[new_step]\nfin_pitch = 0 mm\n",
            "[new_step]\nfin_length = thin\n",
            "[new_step]\npart_axis = up\n",
            "[new_step]\npart_axis = z\n",
            "[new_step]\npart_roll = 45\n",
            "[new_step]\npart_roll = 360\n",
            "[new_step]\npart_x = far\n",
        ] {
            let error = UiSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }

    #[test]
    fn the_limits_of_the_attachments_are_read_and_refused_by_their_keys() {
        assert_eq!(
            UiSettings::defaults().attachments,
            eh3d_attachpanel::PanelLimits::default()
        );
        let mine =
            UiSettings::with_user_config("[attachments]\nmax_mb = 16\n[viewer]\nmax_pdf_mb = 8\n")
                .unwrap();
        assert_eq!(mine.attachments.attachments.max_attachment_bytes, 16 << 20);
        assert_eq!(mine.attachments.viewer.max_pdf_bytes, 8 << 20);
        for bad in [
            "[attachments]\nmax_mb = 0",
            "[attachments]\nmax_mb = 4097",
            "[viewer]\nother = 4",
            "[viewer]\nmax_pdf_mb = x",
        ] {
            let e = UiSettings::with_user_config(bad).unwrap_err().to_string();
            assert!(e.contains("4096"), "{bad}: {e}");
        }
        // the settings of the library accept the same file
        crate::config::Settings::with_user_config("[attachments]\nmax_mb = 16\n").unwrap();
    }

    #[test]
    fn a_user_file_changes_only_the_keys_it_names() {
        let s = UiSettings::with_user_config("[view]\nyaw = 10\n[fit]\nlength = 4 in\n").unwrap();
        assert_eq!(s.yaw, 10.0);
        assert_eq!(s.fit[0], Length::new(101_600_000).unwrap());
        assert_eq!(s.pitch, 28.0);
    }

    #[test]
    fn the_settings_of_the_library_can_sit_in_the_same_file() {
        let both = format!("{}\n{}", crate::config::DEFAULT_CONFIG, default_file());
        assert_eq!(
            UiSettings::with_user_config(&both).unwrap(),
            UiSettings::defaults()
        );
        assert!(crate::config::Settings::with_user_config(&both).is_ok());
    }

    #[test]
    fn values_outside_their_range_or_not_numbers_are_refused() {
        for text in [
            "[view]\npitch = 91\n",
            "[view]\nzoom_min = 2\n",
            "[view]\nyaw = north\n",
            "[view]\ncircle_segments = 3\n",
            "[window]\nwidth = 100\n",
            "[new_box]\nwall = 0 mm\n",
            "[fit]\nlength = 5\n",
        ] {
            let error = UiSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }

    #[test]
    fn the_fields_of_the_history_and_the_new_kinds_of_mate_are_read_and_refused_by_their_keys() {
        let shipped = UiSettings::defaults();
        assert_eq!(shipped.panels.history_fields, 6);
        let n = &shipped.new_step;
        assert_eq!(
            n.mate_of("tangent"),
            Some(MateKind::Tangent {
                direction: n.mate_direction
            })
        );
        assert_eq!(
            n.mate_of("angle"),
            Some(MateKind::Angle {
                about: n.mate_axis,
                quarters: n.mate_quarters
            })
        );
        assert_eq!(n.mate_of("rotate"), None);
        // the number of fields named under a change goes from 0 (none) to 100
        for (value, ok) in [
            ("0", true),
            ("100", true),
            ("101", false),
            ("-1", false),
            ("x", false),
        ] {
            let r = UiSettings::with_user_config(&format!("[panels]\nhistory_fields = {value}\n"));
            assert_eq!(r.is_ok(), ok, "{value}");
            if let Err(e) = r {
                assert!(
                    e.to_string().contains("panels.history_fields"),
                    "{value}: {e}"
                );
            }
        }
        // the kinds a new mate can start as
        for kind in ["tangent", "angle", "stack", "overlap"] {
            let s =
                UiSettings::with_user_config(&format!("[new_step]\nmate_kind = {kind}\n")).unwrap();
            assert_eq!(s.new_step.mate_kind, kind);
        }
        let e = UiSettings::with_user_config("[new_step]\nmate_kind = rotate\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("overlap, tangent or angle"), "{e}");
    }
}
