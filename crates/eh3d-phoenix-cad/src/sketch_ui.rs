// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/sketch_ui.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The state of the sketch window and everything it decides without a screen: the tools, how a
//! click is snapped to the grid and to what is already drawn, the selection of elements and
//! constraints, the constraints and dimensions that can be added to a selection, dragging with the
//! solver running at each move, the health of the sketch, the history of the changes and the file.
//!
//! The window (`gui`) only draws the list of primitives this state gives ([`SketchEditor::scene`])
//! and passes on what the person does (a click, a drag, the wheel, a key). Every change is a
//! transaction: the sketch is changed first and kept only when the model accepts it, so a refused
//! change leaves the sketch exactly as it was. A constraint that makes the sketch over-constrained
//! is accepted and kept: the state says which constraints repeat or contradict the others and they
//! can be switched off.
//!
//! The tuned values (the grid, the radius of a snap, the angle that counts as horizontal, the
//! limits of the zoom) live in the `[sketch_ui]` section of `phoenix-cad-sketch.default.cfg`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::config::{Config, Settings};
use crate::coordentry;
use crate::enclosure::Face;
use crate::history::History;
use crate::lang::{fill, Lang, Msg};
use crate::scad::mm_text;
use crate::sketch::curve::{ellipse_points, spline_points};
use crate::sketch::file;
use crate::sketch::settings::{SketchSettings, DEFAULT_SKETCH_CONFIG};
use crate::sketch::solver::Outcome;
use crate::sketch::{
    Constraint, ConstraintEntry, ConstraintId, Dim, Element, ElementId, Kind, Sketch, SketchPlane,
};
use crate::units::{div_round_half_away, Angle};
use crate::vars::Variables;
use crate::window::Status;
use crate::{CadError, Length};

/// A point of the screen, in pixels, with the origin at the upper left corner of the canvas.
pub type Px = (f64, f64);

/// A point of the sketch, in millimetres.
pub type Mm = (f64, f64);

const NM_PER_MM: f64 = 1_000_000.0;

// -------------------------------------------------------------------------------------------
// Settings
// -------------------------------------------------------------------------------------------

/// The settings of the sketch window with their types.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchUiSettings {
    /// The distance between the lines of the grid, in millimetres.
    pub grid: f64,
    /// Whether a click is snapped to the grid when the window opens.
    pub grid_snap: bool,
    /// The pixels from a point or a line within which a click snaps to it.
    pub snap_radius: f64,
    /// The pixels from an element within which a click picks it.
    pub pick_radius: f64,
    /// The degrees from horizontal or vertical within which a new line is made so.
    pub auto_tolerance: f64,
    /// Whether the constraints of a new line are proposed when the window opens.
    pub auto_constraints: bool,
    /// The shortest line, radius or side that is drawn, in millimetres.
    pub min_segment: f64,
    /// The pixels for each millimetre when the canvas opens.
    pub scale: f64,
    /// The smallest pixels for each millimetre.
    pub scale_min: f64,
    /// The largest pixels for each millimetre.
    pub scale_max: f64,
    /// The zoom for each unit of the mouse wheel (the exponent of the factor).
    pub wheel_speed: f64,
    /// The segments of a circle.
    pub arc_segments: u32,
    /// Every how many lines of the grid there is a heavier one.
    pub major_every: u32,
    /// The most changes kept to go back to.
    pub undo_depth: usize,
    /// Whether the solver runs at each move of a drag.
    pub live_drag: bool,
    /// The grid is not drawn when its lines would be closer than this many pixels.
    pub min_grid_px: f64,
    /// The pixels between a dimension and what it measures.
    pub label_offset: f64,
    /// The pixels left empty around the drawing when it is fitted to the canvas.
    pub margin: f64,
    /// The radius, in millimetres, that rounding a corner takes when no number is typed in the
    /// box of the dimensions.
    pub fillet_radius: f64,
    /// The distance, in millimetres, that chamfering a corner takes when no number is typed in
    /// the box of the dimensions.
    pub chamfer_distance: f64,
    /// The number of positions of a pattern (the original included) when no number is typed in
    /// the box of the dimensions.
    pub pattern_count: u32,
    /// The distance, in millimetres, that offsetting an outline takes (outwards) when no number
    /// is typed in the box of the dimensions.
    pub offset_distance: f64,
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

impl SketchUiSettings {
    /// The defaults that ship with the crate.
    pub fn defaults() -> SketchUiSettings {
        let config = Config::parse(DEFAULT_SKETCH_CONFIG).expect("the shipped settings are valid");
        SketchUiSettings::from_config(&config).expect("the shipped settings are complete")
    }

    /// The defaults with the keys of a user file put over them. Keys of other parts are accepted
    /// and ignored here.
    pub fn with_user_config(text: &str) -> Result<SketchUiSettings, CadError> {
        let mut config = Config::parse(DEFAULT_SKETCH_CONFIG)?;
        config.overlay(&Config::parse(text)?);
        SketchUiSettings::from_config(&config)
    }

    /// Reads the typed settings from a complete configuration.
    pub fn from_config(c: &Config) -> Result<SketchUiSettings, CadError> {
        let s = SketchUiSettings {
            grid: real(c, "sketch_ui.grid", 0.001, 1000.0)?,
            grid_snap: count(c, "sketch_ui.grid_snap", 0, 1)? == 1,
            snap_radius: real(c, "sketch_ui.snap_radius", 1.0, 100.0)?,
            pick_radius: real(c, "sketch_ui.pick_radius", 1.0, 100.0)?,
            auto_tolerance: real(c, "sketch_ui.auto_tolerance", 0.0, 45.0)?,
            auto_constraints: count(c, "sketch_ui.auto_constraints", 0, 1)? == 1,
            min_segment: real(c, "sketch_ui.min_segment", 0.000_001, 100.0)?,
            scale: real(c, "sketch_ui.scale", 0.01, 1000.0)?,
            scale_min: real(c, "sketch_ui.scale_min", 0.001, 1000.0)?,
            scale_max: real(c, "sketch_ui.scale_max", 0.01, 100_000.0)?,
            wheel_speed: real(c, "sketch_ui.wheel_speed", 0.000_01, 1.0)?,
            arc_segments: count(c, "sketch_ui.arc_segments", 8, 720)?,
            major_every: count(c, "sketch_ui.major_every", 2, 100)?,
            undo_depth: count(c, "sketch_ui.undo_depth", 1, 10_000)? as usize,
            live_drag: count(c, "sketch_ui.live_drag", 0, 1)? == 1,
            min_grid_px: real(c, "sketch_ui.min_grid_px", 2.0, 200.0)?,
            label_offset: real(c, "sketch_ui.label_offset", 0.0, 200.0)?,
            margin: real(c, "sketch_ui.margin", 0.0, 400.0)?,
            fillet_radius: real(c, "sketch_ui.fillet_radius", 0.001, 1000.0)?,
            chamfer_distance: real(c, "sketch_ui.chamfer_distance", 0.001, 1000.0)?,
            pattern_count: count(c, "sketch_ui.pattern_count", 2, 1000)?,
            offset_distance: real(c, "sketch_ui.offset_distance", 0.001, 1000.0)?,
        };
        if s.scale_min >= s.scale_max || !(s.scale_min..=s.scale_max).contains(&s.scale) {
            return Err(CadError::Config(
                "sketch_ui.scale must lie between sketch_ui.scale_min and sketch_ui.scale_max"
                    .into(),
            ));
        }
        Ok(s)
    }
}

// -------------------------------------------------------------------------------------------
// The canvas
// -------------------------------------------------------------------------------------------

/// The window onto the sketch: where the centre of the canvas is, how many pixels a millimetre
/// is and how big the canvas is. The second axis of the sketch points up on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View2 {
    /// The point of the sketch at the centre of the canvas, in millimetres.
    pub center: Mm,
    /// Pixels for each millimetre.
    pub scale: f64,
    /// The size of the canvas in pixels.
    pub size: Px,
}

impl View2 {
    /// A view of a canvas of `size` pixels centred on the origin.
    pub fn new(scale: f64, size: Px) -> View2 {
        View2 {
            center: (0.0, 0.0),
            scale,
            size,
        }
    }

    /// The pixel of a point of the sketch.
    pub fn to_px(&self, p: Mm) -> Px {
        (
            self.size.0 / 2.0 + (p.0 - self.center.0) * self.scale,
            self.size.1 / 2.0 - (p.1 - self.center.1) * self.scale,
        )
    }

    /// The point of the sketch at a pixel.
    pub fn to_mm(&self, p: Px) -> Mm {
        (
            self.center.0 + (p.0 - self.size.0 / 2.0) / self.scale,
            self.center.1 - (p.1 - self.size.1 / 2.0) / self.scale,
        )
    }

    /// Multiplies the scale by `factor` (inside the limits) keeping the point under the pixel
    /// `at` where it is.
    pub fn zoom_at(&mut self, at: Px, factor: f64, low: f64, high: f64) {
        let fixed = self.to_mm(at);
        self.scale = (self.scale * factor).clamp(low, high);
        let now = self.to_mm(at);
        self.center = (
            self.center.0 + fixed.0 - now.0,
            self.center.1 + fixed.1 - now.1,
        );
    }

    /// Moves the drawing by `dx` and `dy` pixels.
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.center = (
            self.center.0 - dx / self.scale,
            self.center.1 + dy / self.scale,
        );
    }
}

// -------------------------------------------------------------------------------------------
// Tools, selection, snaps
// -------------------------------------------------------------------------------------------

/// What a click on the canvas does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Pick elements and drag them.
    Select,
    /// Draw points.
    Point,
    /// Draw a line from two clicks.
    Line,
    /// Draw lines that share their ends until it is finished.
    Polyline,
    /// Draw a rectangle from two opposite corners.
    Rectangle,
    /// Draw a circle from its centre and a point of it.
    Circle,
    /// Draw an arc from its centre, its start and its end.
    Arc,
    /// Draw an ellipse from its centre, the end of its first semi-axis and a point that gives
    /// the second one.
    Ellipse,
    /// Draw a spline by its control points until it is finished.
    Spline,
    /// Draw a line that touches a curve, from a point or from another circle or arc.
    Tangent,
}

impl Tool {
    /// Every tool, in the order of the toolbar.
    pub const ALL: [Tool; 10] = [
        Tool::Select,
        Tool::Point,
        Tool::Line,
        Tool::Polyline,
        Tool::Rectangle,
        Tool::Circle,
        Tool::Arc,
        Tool::Ellipse,
        Tool::Spline,
        Tool::Tangent,
    ];

    /// The words that name the tool.
    pub fn msg(self) -> Msg {
        match self {
            Tool::Select => Msg::ToolSelect,
            Tool::Point => Msg::ToolPoint,
            Tool::Line => Msg::ToolLine,
            Tool::Polyline => Msg::ToolPolyline,
            Tool::Rectangle => Msg::ToolRectangle,
            Tool::Circle => Msg::ToolCircle,
            Tool::Arc => Msg::ToolArc,
            Tool::Ellipse => Msg::ToolEllipse,
            Tool::Spline => Msg::ToolSpline,
            Tool::Tangent => Msg::ToolTangent,
        }
    }

    /// What to click, as a sentence.
    pub fn hint(self) -> Msg {
        match self {
            Tool::Select => Msg::HintSelect,
            Tool::Point => Msg::HintPoint,
            Tool::Line => Msg::HintLine,
            Tool::Polyline => Msg::HintPolyline,
            Tool::Rectangle => Msg::HintRectangle,
            Tool::Circle => Msg::HintCircle,
            Tool::Arc => Msg::HintArc,
            Tool::Ellipse => Msg::HintEllipse,
            Tool::Spline => Msg::HintSpline,
            Tool::Tangent => Msg::HintTangent,
        }
    }
}

/// What is selected: elements and constraints, in the order they were picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picked {
    /// The elements.
    pub elements: Vec<ElementId>,
    /// The constraints.
    pub constraints: Vec<ConstraintId>,
}

impl Picked {
    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.constraints.is_empty()
    }
}

/// What a click is snapped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SnapKind {
    /// Nothing: the place of the pointer.
    Free,
    /// A line of the grid.
    Grid,
    /// A point that exists.
    Point(ElementId),
    /// A line, a circle or an arc that exists.
    Object(ElementId),
}

/// Where a click lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    /// The place, in millimetres.
    pub at: Mm,
    /// What it was snapped to.
    pub kind: SnapKind,
}

/// A place a new element is tied to: a point that exists, or a new point that may lie on an
/// object that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    Existing(ElementId),
    New {
        x: Length,
        y: Length,
        on: Option<ElementId>,
    },
}

/// The geometric constraints that can be added to a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintTool {
    /// Two points are one.
    Coincident,
    /// A point lies on a line, a circle or an arc.
    PointOnObject,
    /// A line, or two points, are level.
    Horizontal,
    /// A line, or two points, are plumb.
    Vertical,
    /// Two lines are parallel.
    Parallel,
    /// Two lines are perpendicular.
    Perpendicular,
    /// A line and a circle or two circles touch.
    Tangent,
    /// Two lines or two circles are the same size.
    Equal,
    /// Two lines lie on one line.
    Collinear,
    /// Two circles or arcs have the same centre.
    Concentric,
    /// Two points are mirror images across a line or through a point, two lines or two circles
    /// across a line (the line is the last one picked).
    Symmetric,
    /// A point is the midpoint of a line.
    Midpoint,
    /// A point (the first picked) is as far from the second point as from the third.
    Equidistant,
    /// The angle from the first line to the second is the angle from the third to the fourth.
    EqualAngle,
    /// Two lines (or two circles or arcs) are in the ratio typed in the value box (`3:2`, `3/2`
    /// or `3` for `3:1`): the first is that many parts to the second's other part.
    Proportional,
    /// The first line picked halves the angle from the second line to the third.
    Bisector,
    /// Points are held where they are.
    Fixed,
}

impl ConstraintTool {
    /// Every tool, in the order of the panel.
    pub const ALL: [ConstraintTool; 17] = [
        ConstraintTool::Coincident,
        ConstraintTool::PointOnObject,
        ConstraintTool::Horizontal,
        ConstraintTool::Vertical,
        ConstraintTool::Parallel,
        ConstraintTool::Perpendicular,
        ConstraintTool::Tangent,
        ConstraintTool::Equal,
        ConstraintTool::Collinear,
        ConstraintTool::Concentric,
        ConstraintTool::Symmetric,
        ConstraintTool::Midpoint,
        ConstraintTool::Equidistant,
        ConstraintTool::EqualAngle,
        ConstraintTool::Proportional,
        ConstraintTool::Bisector,
        ConstraintTool::Fixed,
    ];

    /// The words that name the constraint.
    pub fn msg(self) -> Msg {
        match self {
            ConstraintTool::Coincident => Msg::CoCoincident,
            ConstraintTool::PointOnObject => Msg::CoPointOnObject,
            ConstraintTool::Horizontal => Msg::CoHorizontal,
            ConstraintTool::Vertical => Msg::CoVertical,
            ConstraintTool::Parallel => Msg::CoParallel,
            ConstraintTool::Perpendicular => Msg::CoPerpendicular,
            ConstraintTool::Tangent => Msg::CoTangent,
            ConstraintTool::Equal => Msg::CoEqual,
            ConstraintTool::Collinear => Msg::CoCollinear,
            ConstraintTool::Concentric => Msg::CoConcentric,
            ConstraintTool::Symmetric => Msg::CoSymmetric,
            ConstraintTool::Midpoint => Msg::CoMidpoint,
            ConstraintTool::Equidistant => Msg::CoEquidistant,
            ConstraintTool::EqualAngle => Msg::CoEqualAngle,
            ConstraintTool::Proportional => Msg::CoProportional,
            ConstraintTool::Bisector => Msg::CoBisector,
            ConstraintTool::Fixed => Msg::CoFixed,
        }
    }
}

/// The dimensions that can be added to a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimTool {
    /// The distance between two points.
    Distance,
    /// The horizontal distance between two points.
    DistanceX,
    /// The vertical distance between two points.
    DistanceY,
    /// The length of a line.
    Length,
    /// The radius of a circle or an arc.
    Radius,
    /// The diameter of a circle or an arc.
    Diameter,
    /// The angle between two lines.
    Angle,
    /// The angle between a line and the first axis.
    LineAngle,
    /// The distance from a point to a line.
    PointLine,
    /// The first semi-axis of an ellipse.
    SemiAxisFirst,
    /// The second semi-axis of an ellipse.
    SemiAxisSecond,
}

impl DimTool {
    /// Every dimension, in the order of the panel.
    pub const ALL: [DimTool; 11] = [
        DimTool::Distance,
        DimTool::DistanceX,
        DimTool::DistanceY,
        DimTool::Length,
        DimTool::Radius,
        DimTool::Diameter,
        DimTool::Angle,
        DimTool::LineAngle,
        DimTool::PointLine,
        DimTool::SemiAxisFirst,
        DimTool::SemiAxisSecond,
    ];

    /// The words that name the dimension.
    pub fn msg(self) -> Msg {
        match self {
            DimTool::Distance => Msg::DiDistance,
            DimTool::DistanceX => Msg::DiDistanceX,
            DimTool::DistanceY => Msg::DiDistanceY,
            DimTool::Length => Msg::DiLength,
            DimTool::Radius => Msg::DiRadius,
            DimTool::Diameter => Msg::DiDiameter,
            DimTool::Angle => Msg::DiAngle,
            DimTool::LineAngle => Msg::DiLineAngle,
            DimTool::PointLine => Msg::DiPointLine,
            DimTool::SemiAxisFirst => Msg::DiSemiAxisFirst,
            DimTool::SemiAxisSecond => Msg::DiSemiAxisSecond,
        }
    }
}

/// How sound the sketch is, as the colour of its indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Fully constrained.
    Green,
    /// Something is still free (or there is nothing yet).
    Amber,
    /// Over-constrained, or the solver found no solution.
    Red,
}

/// The state of the sketch after the solver ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// There is nothing drawn.
    Empty,
    /// Every degree of freedom is taken.
    Full,
    /// Some degrees of freedom are left.
    Under,
    /// Some constraints repeat or contradict the others.
    Over,
    /// The solver ran out of steps, or the sketch is too large to solve.
    Failed,
}

/// What the solver said about the sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// How sound the sketch is.
    pub health: Health,
    /// The degrees of freedom left, when the sketch was solved.
    pub dof: Option<usize>,
    /// The constraints that repeat others.
    pub redundant: Vec<ConstraintId>,
    /// The constraints that contradict others.
    pub conflicting: Vec<ConstraintId>,
    /// The error, when the sketch could not be solved at all.
    pub error: Option<CadError>,
}

impl Report {
    fn of(sketch: &Sketch, outcome: Result<Outcome, CadError>) -> Report {
        let none = |health, dof| Report {
            health,
            dof,
            redundant: Vec::new(),
            conflicting: Vec::new(),
            error: None,
        };
        match outcome {
            Ok(Outcome::Solved { dof, .. }) => {
                if sketch.elements().is_empty() {
                    none(Health::Empty, Some(0))
                } else if dof == 0 {
                    none(Health::Full, Some(0))
                } else {
                    none(Health::Under, Some(dof))
                }
            }
            Ok(Outcome::OverConstrained {
                redundant,
                conflicting,
            }) => Report {
                health: Health::Over,
                dof: None,
                redundant,
                conflicting,
                error: None,
            },
            Ok(Outcome::NotConverged { .. }) => none(Health::Failed, None),
            Err(e) => Report {
                error: Some(e),
                ..none(Health::Failed, None)
            },
        }
    }

    /// The colour of the indicator.
    pub fn tone(&self) -> Tone {
        match self.health {
            Health::Full => Tone::Green,
            Health::Empty | Health::Under => Tone::Amber,
            Health::Over | Health::Failed => Tone::Red,
        }
    }

    /// Every constraint that adds nothing or contradicts, in order of their identifiers.
    pub fn problems(&self) -> Vec<ConstraintId> {
        let mut all: Vec<ConstraintId> = self
            .conflicting
            .iter()
            .chain(self.redundant.iter())
            .copied()
            .collect();
        all.sort();
        all.dedup();
        all
    }
}

/// How a constraint stands in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMark {
    /// Nothing is wrong.
    Ok,
    /// It repeats other constraints.
    Redundant,
    /// It contradicts other constraints.
    Conflict,
}

/// A line of the list of constraints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintRow {
    /// The identifier.
    pub id: ConstraintId,
    /// The words that name its kind.
    pub label: Msg,
    /// The elements it is about, as their identifiers.
    pub elements: String,
    /// The value of a dimension, in millimetres or degrees.
    pub value: Option<String>,
    /// What to type to give the dimension this value: its expression, or the value itself.
    pub edit: Option<String>,
    /// Whether the solver takes it into account.
    pub enabled: bool,
    /// Whether it is a reference dimension: its value is what the drawing measures, in brackets.
    pub reference: bool,
    /// Whether it is selected.
    pub selected: bool,
    /// How it stands.
    pub mark: RowMark,
}

/// A line of the list of elements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementRow {
    /// The identifier.
    pub id: ElementId,
    /// The words that name its kind.
    pub label: Msg,
    /// Where it is, in millimetres.
    pub detail: String,
    /// Whether it is construction geometry.
    pub construction: bool,
    /// Whether it is selected.
    pub selected: bool,
}

// -------------------------------------------------------------------------------------------
// What is drawn
// -------------------------------------------------------------------------------------------

/// How a primitive is drawn; the window gives each a colour and a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    /// A line of the grid.
    GridMinor,
    /// A heavier line of the grid.
    GridMajor,
    /// An axis.
    Axis,
    /// Geometry of the profile.
    Normal,
    /// Construction geometry.
    Construction,
    /// Selected.
    Selected,
    /// About the selected constraint.
    Related,
    /// What a constraint that contradicts others is about.
    Conflict,
    /// What a constraint that repeats others is about.
    Redundant,
    /// What is being drawn.
    Preview,
    /// A dimension.
    Dimension,
    /// The sign of a constraint.
    Marker,
}

/// A primitive of the drawing, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    /// A straight segment.
    Segment {
        /// One end.
        a: Px,
        /// The other end.
        b: Px,
        /// How it is drawn.
        stroke: Stroke,
    },
    /// A broken line (a circle or an arc).
    Polyline {
        /// The corners.
        points: Vec<Px>,
        /// How it is drawn.
        stroke: Stroke,
    },
    /// A point.
    Dot {
        /// Where it is.
        at: Px,
        /// How it is drawn.
        stroke: Stroke,
    },
    /// A ring around a place (what a click would snap to).
    Ring {
        /// The centre.
        at: Px,
        /// How it is drawn.
        stroke: Stroke,
    },
    /// A short text.
    Text {
        /// Where it is, its centre.
        at: Px,
        /// The text.
        text: String,
        /// How it is drawn.
        stroke: Stroke,
    },
}

// -------------------------------------------------------------------------------------------
// Geometry of the drawing
// -------------------------------------------------------------------------------------------

/// The number typed in the box of the dimensions (in the unit of the project) or, when the box is
/// empty, the default in millimetres, as nanometres. A number that is not positive is refused
/// unless `signed`, which still refuses zero.
fn typed_nm(
    text: &str,
    default_mm: f64,
    unit_nm: i128,
    signed: bool,
    what: &str,
) -> Result<i64, CadError> {
    let mm = if text.is_empty() {
        default_mm
    } else {
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && ((signed && *v != 0.0) || *v > 0.0))
            .map(|v| v * unit_nm as f64 / NM_PER_MM)
            .ok_or_else(|| CadError::SketchElement(format!("{what} is a number")))?
    };
    i64::try_from((mm * NM_PER_MM).round() as i128)
        .map_err(|_| CadError::SketchElement(format!("{what} is out of range")))
}

fn mm_of(l: Length) -> f64 {
    l.get() as f64 / NM_PER_MM
}

fn to_len(v: f64) -> Result<Length, CadError> {
    if !v.is_finite() {
        return Err(CadError::ValueOutOfRange("position in the sketch"));
    }
    Length::new((v * NM_PER_MM).round() as i64)
}

fn dist(a: Mm, b: Mm) -> f64 {
    let (dx, dy): (f64, f64) = (b.0 - a.0, b.1 - a.1);
    (dx * dx + dy * dy).sqrt()
}

/// The distance from a point to a segment and the nearest point of the segment.
fn segment_distance(p: Mm, a: Mm, b: Mm) -> (f64, Mm) {
    let (dx, dy): (f64, f64) = (b.0 - a.0, b.1 - a.1);
    let len2: f64 = dx * dx + dy * dy;
    let t: f64 = if len2 <= 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let nearest = (a.0 + t * dx, a.1 + t * dy);
    (dist(p, nearest), nearest)
}

/// The distance from a point to a circle and the nearest point of the circle.
fn circle_distance(p: Mm, center: Mm, radius: f64) -> Option<(f64, Mm)> {
    let d = dist(p, center);
    if d <= 0.0 {
        return None;
    }
    let k = radius / d;
    let nearest = (
        center.0 + (p.0 - center.0) * k,
        center.1 + (p.1 - center.1) * k,
    );
    Some(((d - radius).abs(), nearest))
}

/// The distance from a point to a polyline (closed or not) and the nearest point of it.
fn polyline_distance(p: Mm, points: &[Mm], closed: bool) -> Option<(f64, Mm)> {
    let n = points.len();
    if n < 2 {
        return None;
    }
    let last = if closed { n } else { n - 1 };
    let mut best: Option<(f64, Mm)> = None;
    for i in 0..last {
        let found = segment_distance(p, points[i], points[(i + 1) % n]);
        if best.is_none_or(|(d, _)| found.0 < d) {
            best = Some(found);
        }
    }
    best
}

fn direction(center: Mm, p: Mm) -> f64 {
    let (dx, dy): (f64, f64) = (p.0 - center.0, p.1 - center.1);
    dy.atan2(dx)
}

/// Whether the direction of `p` from the centre lies on the arc that runs counter-clockwise from
/// `start` to `end`.
fn on_arc(center: Mm, start: Mm, end: Mm, p: Mm) -> bool {
    let turn = std::f64::consts::TAU;
    let sweep = (direction(center, end) - direction(center, start)).rem_euclid(turn);
    let at = (direction(center, p) - direction(center, start)).rem_euclid(turn);
    at <= sweep
}

fn arc_points(center: Mm, start: Mm, end: Mm, segments: u32) -> Vec<Mm> {
    let turn = std::f64::consts::TAU;
    let radius = dist(center, start);
    let first = direction(center, start);
    let sweep = (direction(center, end) - first).rem_euclid(turn);
    let sweep = if sweep <= 0.0 { turn } else { sweep };
    let steps = ((segments as f64) * sweep / turn).ceil().max(2.0) as u32;
    (0..=steps)
        .map(|k| {
            let a = first + sweep * f64::from(k) / f64::from(steps);
            (center.0 + radius * a.cos(), center.1 + radius * a.sin())
        })
        .collect()
}

fn circle_points(center: Mm, radius: f64, segments: u32) -> Vec<Mm> {
    (0..=segments)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(segments);
            (center.0 + radius * a.cos(), center.1 + radius * a.sin())
        })
        .collect()
}

/// The text of an angle in degrees with up to three decimals and no trailing zeros.
pub fn degrees_text(angle: Angle) -> String {
    let thousandths = div_round_half_away(i128::from(angle.get()), 1_000_000).unwrap_or(0);
    let sign = if thousandths < 0 { "-" } else { "" };
    let abs = thousandths.unsigned_abs();
    let (whole, frac) = (abs / 1000, abs % 1000);
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let digits = format!("{frac:03}");
        format!("{sign}{whole}.{}", digits.trim_end_matches('0'))
    }
}

fn constraint_msg(c: &Constraint) -> Msg {
    match c {
        Constraint::Coincident(..) => Msg::CoCoincident,
        Constraint::PointOnObject { .. } => Msg::CoPointOnObject,
        Constraint::Horizontal(..) | Constraint::HorizontalPoints(..) => Msg::CoHorizontal,
        Constraint::Vertical(..) | Constraint::VerticalPoints(..) => Msg::CoVertical,
        Constraint::Parallel(..) => Msg::CoParallel,
        Constraint::Perpendicular(..) => Msg::CoPerpendicular,
        Constraint::Tangent(..) => Msg::CoTangent,
        Constraint::Equal(..)
        | Constraint::EqualDistance { .. }
        | Constraint::EqualSemiAxis(..) => Msg::CoEqual,
        Constraint::SemiAxis { second: false, .. } => Msg::DiSemiAxisFirst,
        Constraint::SemiAxis { second: true, .. } => Msg::DiSemiAxisSecond,
        Constraint::EqualAngle { .. } => Msg::CoEqualAngle,
        Constraint::Proportional { .. } => Msg::CoProportional,
        Constraint::Bisector { .. } => Msg::CoBisector,
        Constraint::Equidistant { .. } => Msg::CoEquidistant,
        Constraint::Collinear(..) | Constraint::CollinearPoints(..) => Msg::CoCollinear,
        Constraint::Concentric(..) => Msg::CoConcentric,
        Constraint::SymmetricLine { .. } | Constraint::SymmetricPoint { .. } => Msg::CoSymmetric,
        Constraint::SymmetricLines { .. } => Msg::CoSymmetricLines,
        Constraint::SymmetricCircles { .. } => Msg::CoSymmetricCircles,
        Constraint::Midpoint { .. } => Msg::CoMidpoint,
        Constraint::Fixed { .. } => Msg::CoFixed,
        Constraint::Distance { .. } => Msg::DiDistance,
        Constraint::DistanceX { .. } => Msg::DiDistanceX,
        Constraint::DistanceY { .. } => Msg::DiDistanceY,
        Constraint::LineLength { .. } => Msg::DiLength,
        Constraint::Radius { .. } => Msg::DiRadius,
        Constraint::Diameter { .. } => Msg::DiDiameter,
        Constraint::AngleBetween { .. } => Msg::DiAngle,
        Constraint::LineAngle { .. } => Msg::DiLineAngle,
        Constraint::PointLineDistance { .. } => Msg::DiPointLine,
    }
}

/// The ratio a text says: `3:2` or `3/2` (two whole numbers from 1 to 1000), or `3` for `3:1`.
pub fn ratio_of(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let part = |t: &str| {
        t.trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=1000).contains(n))
    };
    match text.split_once([':', '/']) {
        Some((a, b)) => Some((part(a)?, part(b)?)),
        None => Some((part(text)?, 1)),
    }
}

fn kind_msg(kind: Kind) -> Msg {
    match kind {
        Kind::Point => Msg::ElPoint,
        Kind::Line => Msg::ElLine,
        Kind::Circle => Msg::ElCircle,
        Kind::Arc => Msg::ElArc,
        Kind::Ellipse => Msg::ElEllipse,
        Kind::Spline => Msg::ElSpline,
    }
}

/// The sign drawn beside a geometric constraint.
fn marker_of(c: &Constraint) -> Option<&'static str> {
    match c {
        Constraint::Horizontal(..) | Constraint::HorizontalPoints(..) => Some("H"),
        Constraint::Vertical(..) | Constraint::VerticalPoints(..) => Some("V"),
        Constraint::Parallel(..) => Some("//"),
        Constraint::Perpendicular(..) => Some("+"),
        Constraint::Tangent(..) => Some("T"),
        Constraint::Equal(..)
        | Constraint::EqualSemiAxis(..)
        | Constraint::EqualDistance { .. }
        | Constraint::EqualAngle { .. }
        | Constraint::Equidistant { .. } => Some("="),
        Constraint::Proportional { .. } => Some(":"),
        Constraint::Bisector { .. } => Some("B"),
        Constraint::Collinear(..) | Constraint::CollinearPoints(..) => Some("CL"),
        Constraint::Concentric(..) => Some("CN"),
        Constraint::Coincident(..) => Some("C"),
        Constraint::PointOnObject { .. } => Some("O"),
        Constraint::SymmetricLine { .. }
        | Constraint::SymmetricPoint { .. }
        | Constraint::SymmetricLines { .. }
        | Constraint::SymmetricCircles { .. } => Some("S"),
        Constraint::Midpoint { .. } => Some("M"),
        Constraint::Fixed { .. } => Some("F"),
        _ => None,
    }
}

/// What a closure that changes the sketch may use.
struct Ctx<'a> {
    variables: &'a Variables,
    library: &'a Settings,
    solver: &'a SketchSettings,
    ui: &'a SketchUiSettings,
}

/// A drag in progress.
#[derive(Debug, Clone)]
struct Drag {
    before: Sketch,
    targets: Vec<(ElementId, Mm)>,
    start: Mm,
    over: Option<ElementId>,
    /// Where it was dragged to, kept for the drop when the solver does not run at each move.
    dropped: Option<Mm>,
}

/// The sketch window: the sketch and everything the person sees of it.
#[derive(Debug, Clone)]
pub struct SketchEditor {
    /// The language of the texts.
    pub lang: Lang,
    /// The sketch.
    pub sketch: Sketch,
    /// What a click does.
    pub tool: Tool,
    /// Whether new lines, circles and arcs are construction geometry.
    pub construction_mode: bool,
    /// Whether a click is snapped to the grid.
    pub grid_snap: bool,
    /// Whether the constraints of a new line are proposed and added.
    pub auto_constraints: bool,
    /// What is selected.
    pub picked: Picked,
    /// The window onto the sketch.
    pub view: View2,
    /// What the status bar says.
    pub status: Status,
    /// The file the sketch was opened from or saved to.
    pub path: Option<PathBuf>,
    /// The sketch files read or written here, to notice that another program changed one.
    outside: crate::outside::Seen,
    /// True when the sketch has changes that are not saved.
    pub dirty: bool,
    /// True when the sketch came from an encrypted branch of a file of the suite.
    pub from_encrypted: bool,
    /// What the solver said about the sketch.
    pub report: Report,
    /// What a click would snap to, where the pointer is.
    pub hover: Option<Snap>,
    /// The text typed for the value of a dimension that is about to be added.
    pub dim_input: String,
    /// The settings of the library (units, the language of the formulas).
    pub library: Settings,
    /// The settings of the solver.
    pub solver: SketchSettings,
    /// The settings of the window.
    pub ui: SketchUiSettings,
    /// The variables of the project, which the dimensions may use.
    pub variables: Variables,
    /// The name typed for the sketch, which it takes when it is kept in the project.
    pub name_input: String,
    /// The text typed for a point, which `type_point` places.
    pub point_input: String,
    last_point: [i64; 2],
    history: History<Sketch>,
    pending: Vec<Anchor>,
    chain: Option<Sketch>,
    chain_first: Option<ElementId>,
    drag: Option<Drag>,
    cursor: Option<Mm>,
}

fn new_sketch() -> Sketch {
    Sketch::new("sketch", SketchPlane::on_face(Face::Top)).expect("the name is valid")
}

impl SketchEditor {
    /// A window with an empty sketch on the top face.
    pub fn new(
        lang: Lang,
        library: Settings,
        solver: SketchSettings,
        ui: SketchUiSettings,
    ) -> SketchEditor {
        let view = View2::new(ui.scale, (800.0, 600.0));
        let mut editor = SketchEditor {
            lang,
            sketch: new_sketch(),
            tool: Tool::Select,
            construction_mode: false,
            grid_snap: ui.grid_snap,
            auto_constraints: ui.auto_constraints,
            picked: Picked::default(),
            view,
            status: Status::Ready,
            path: None,
            outside: crate::outside::Seen::default(),
            dirty: false,
            from_encrypted: false,
            report: Report {
                health: Health::Empty,
                dof: Some(0),
                redundant: Vec::new(),
                conflicting: Vec::new(),
                error: None,
            },
            hover: None,
            dim_input: String::new(),
            history: History::new(ui.undo_depth),
            library,
            solver,
            ui,
            variables: Variables::new(),
            name_input: "sketch".to_string(),
            point_input: String::new(),
            last_point: [0, 0],
            pending: Vec::new(),
            chain: None,
            chain_first: None,
            drag: None,
            cursor: None,
        };
        editor.evaluate(false);
        editor
    }

    /// A window with the settings that ship with the crate.
    pub fn with_defaults(lang: Lang) -> SketchEditor {
        SketchEditor::new(
            lang,
            Settings::defaults(),
            SketchSettings::defaults(),
            SketchUiSettings::defaults(),
        )
    }

    /// Starts an empty sketch.
    pub fn new_sketch(&mut self) {
        self.sketch = new_sketch();
        self.name_input = self.sketch.name().to_string();
        self.reset_session();
        self.path = None;
        self.from_encrypted = false;
        self.status = Status::Done(Msg::SketchNew, Vec::new());
        self.evaluate(false);
    }

    fn reset_session(&mut self) {
        self.history.clear();
        self.picked = Picked::default();
        self.pending.clear();
        self.chain = None;
        self.chain_first = None;
        self.drag = None;
        self.dirty = false;
        self.dim_input.clear();
        self.point_input.clear();
        self.last_point = [0, 0];
    }

    // ---------------------------------------------------------------------------------------
    // The solver and the transactions
    // ---------------------------------------------------------------------------------------

    /// Runs the solver. With `adopt` the sketch is moved to the solution; without it the sketch
    /// is left alone and only the report is made.
    fn evaluate(&mut self, adopt: bool) {
        let outcome = if adopt {
            self.sketch.solve(&self.solver)
        } else {
            self.sketch.clone().solve(&self.solver)
        };
        self.report = Report::of(&self.sketch, outcome);
    }

    /// Changes the sketch as a transaction: when `f` fails the sketch is as it was and the status
    /// says why; when it succeeds the solver runs and the change is one step of the history (or
    /// part of the polyline being drawn).
    fn edit<T>(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut Sketch, &Ctx) -> Result<T, CadError>,
    ) -> Option<T> {
        let before = self.sketch.clone();
        let result = {
            let ctx = Ctx {
                variables: &self.variables,
                library: &self.library,
                solver: &self.solver,
                ui: &self.ui,
            };
            f(&mut self.sketch, &ctx)
        };
        match result {
            Ok(value) => {
                self.evaluate(true);
                if self.sketch != before {
                    self.dirty = true;
                    if self.chain.is_none() {
                        self.history.record(name, before);
                    }
                }
                Some(value)
            }
            Err(e) => {
                self.sketch = before;
                self.status = Status::Error(e);
                None
            }
        }
    }

    /// Gives the sketch the variables of the project; the dimensions that use them are
    /// calculated again.
    pub fn set_variables(&mut self, variables: &Variables) {
        if self.variables == *variables {
            return;
        }
        self.variables = variables.clone();
        let before = self.sketch.clone();
        let result = self
            .sketch
            .resolve_dimensions(&self.variables, &self.library);
        match result {
            Ok(()) => {
                self.evaluate(true);
                if self.sketch != before {
                    self.dirty = true;
                }
            }
            Err(e) => {
                self.sketch = before;
                self.status = Status::Error(e);
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Snapping and picking
    // ---------------------------------------------------------------------------------------

    fn position(&self, id: ElementId) -> Option<Mm> {
        match self.sketch.element(id) {
            Some(Element::Point { x, y }) => Some((mm_of(*x), mm_of(*y))),
            _ => None,
        }
    }

    /// The pixels of a point of the sketch.
    fn px(&self, id: ElementId) -> Option<Px> {
        self.position(id).map(|p| self.view.to_px(p))
    }

    fn anchor_position(&self, anchor: &Anchor) -> Option<Mm> {
        match anchor {
            Anchor::Existing(id) => self.position(*id),
            Anchor::New { x, y, .. } => Some((mm_of(*x), mm_of(*y))),
        }
    }

    /// The points of the polyline that stands for an ellipse or a span of a spline in the
    /// sketch (the second is whether it is closed), as the canvas draws it.
    fn curve_points(&self, id: ElementId) -> Option<(Vec<Mm>, bool)> {
        match self.sketch.element(id)? {
            Element::Ellipse {
                center,
                axis_end,
                semi_minor,
            } => Some((
                ellipse_points(
                    self.position(*center)?,
                    self.position(*axis_end)?,
                    mm_of(*semi_minor),
                    self.ui.arc_segments as usize,
                ),
                true,
            )),
            Element::Spline { controls } => {
                let c = [
                    self.position(controls[0])?,
                    self.position(controls[1])?,
                    self.position(controls[2])?,
                    self.position(controls[3])?,
                ];
                Some((
                    spline_points(&c, (self.ui.arc_segments as usize / 4).max(8)),
                    false,
                ))
            }
            _ => None,
        }
    }

    /// The nearest object (line, circle, arc, ellipse or spline) to a point and the nearest place
    /// of it.
    fn nearest_object(&self, p: Mm, within: f64) -> Option<(ElementId, Mm)> {
        let mut best: Option<(f64, ElementId, Mm)> = None;
        for entry in self.sketch.elements() {
            let found = match entry.element {
                Element::Point { .. } => None,
                Element::Line { a, b } => match (self.position(a), self.position(b)) {
                    (Some(a), Some(b)) => Some(segment_distance(p, a, b)),
                    _ => None,
                },
                Element::Circle { center, radius } => self
                    .position(center)
                    .and_then(|c| circle_distance(p, c, mm_of(radius))),
                Element::Arc { center, start, end } => {
                    match (
                        self.position(center),
                        self.position(start),
                        self.position(end),
                    ) {
                        (Some(c), Some(s), Some(e)) if on_arc(c, s, e, p) => {
                            circle_distance(p, c, dist(c, s))
                        }
                        _ => None,
                    }
                }
                Element::Ellipse { .. } | Element::Spline { .. } => self
                    .curve_points(entry.id)
                    .and_then(|(points, closed)| polyline_distance(p, &points, closed)),
            };
            if let Some((d, at)) = found {
                if d <= within && best.is_none_or(|(bd, _, _)| d < bd) {
                    best = Some((d, entry.id, at));
                }
            }
        }
        best.map(|(_, id, at)| (id, at))
    }

    /// The nearest point to a place, other than the ones in `skip`.
    fn nearest_point(&self, p: Mm, within: f64, skip: &[ElementId]) -> Option<(ElementId, Mm)> {
        let mut best: Option<(f64, ElementId, Mm)> = None;
        for entry in self.sketch.elements() {
            if skip.contains(&entry.id) {
                continue;
            }
            if let Element::Point { x, y } = entry.element {
                let at = (mm_of(x), mm_of(y));
                let d = dist(p, at);
                if d <= within && best.is_none_or(|(bd, _, _)| d < bd) {
                    best = Some((d, entry.id, at));
                }
            }
        }
        best.map(|(_, id, at)| (id, at))
    }

    /// Where a click at a pixel lands: on a point that exists, else on an object that exists,
    /// else on the grid (when it is on), else where the pointer is.
    pub fn snap_at(&self, px: Px) -> Snap {
        self.snap_skipping(px, &[])
    }

    fn snap_skipping(&self, px: Px, skip: &[ElementId]) -> Snap {
        let p = self.view.to_mm(px);
        let within = self.ui.snap_radius / self.view.scale;
        if let Some((id, at)) = self.nearest_point(p, within, skip) {
            return Snap {
                at,
                kind: SnapKind::Point(id),
            };
        }
        if let Some((id, at)) = self.nearest_object(p, within) {
            return Snap {
                at,
                kind: SnapKind::Object(id),
            };
        }
        if self.grid_snap {
            let g = self.ui.grid;
            return Snap {
                at: ((p.0 / g).round() * g, (p.1 / g).round() * g),
                kind: SnapKind::Grid,
            };
        }
        Snap {
            at: p,
            kind: SnapKind::Free,
        }
    }

    /// The element under a pixel: a point first, else the nearest line, circle or arc.
    pub fn hit(&self, px: Px) -> Option<ElementId> {
        let p = self.view.to_mm(px);
        let within = self.ui.pick_radius / self.view.scale;
        if let Some((id, _)) = self.nearest_point(p, within, &[]) {
            return Some(id);
        }
        self.nearest_object(p, within).map(|(id, _)| id)
    }

    fn anchor(&self, snap: &Snap) -> Result<Anchor, CadError> {
        match snap.kind {
            SnapKind::Point(id) => Ok(Anchor::Existing(id)),
            SnapKind::Object(id) => Ok(Anchor::New {
                x: to_len(snap.at.0)?,
                y: to_len(snap.at.1)?,
                on: Some(id),
            }),
            SnapKind::Grid | SnapKind::Free => Ok(Anchor::New {
                x: to_len(snap.at.0)?,
                y: to_len(snap.at.1)?,
                on: None,
            }),
        }
    }

    // ---------------------------------------------------------------------------------------
    // The view
    // ---------------------------------------------------------------------------------------

    /// Tells the size of the canvas.
    pub fn set_canvas(&mut self, size: Px) {
        self.view.size = size;
    }

    /// Zooms with the wheel around a pixel.
    pub fn wheel(&mut self, at: Px, scroll: f64) {
        let factor = (scroll * self.ui.wheel_speed).exp();
        self.view
            .zoom_at(at, factor, self.ui.scale_min, self.ui.scale_max);
    }

    /// Moves the drawing by a drag of the canvas.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.view.pan_by(dx, dy);
    }

    /// Fits the whole drawing to the canvas (the view of an empty sketch is the one it opens
    /// with).
    pub fn fit(&mut self) {
        let mut low = (f64::MAX, f64::MAX);
        let mut high = (f64::MIN, f64::MIN);
        let mut any = false;
        let mut take = |p: Mm, r: f64| {
            low = (low.0.min(p.0 - r), low.1.min(p.1 - r));
            high = (high.0.max(p.0 + r), high.1.max(p.1 + r));
            any = true;
        };
        for entry in self.sketch.elements() {
            match entry.element {
                Element::Point { x, y } => take((mm_of(x), mm_of(y)), 0.0),
                Element::Circle { center, radius } => {
                    if let Some(c) = self.position(center) {
                        take(c, mm_of(radius));
                    }
                }
                Element::Arc { center, start, end } => {
                    if let (Some(c), Some(s), Some(e)) = (
                        self.position(center),
                        self.position(start),
                        self.position(end),
                    ) {
                        for p in arc_points(c, s, e, self.ui.arc_segments) {
                            take(p, 0.0);
                        }
                    }
                }
                Element::Ellipse { .. } | Element::Spline { .. } => {
                    if let Some((points, _)) = self.curve_points(entry.id) {
                        for p in points {
                            take(p, 0.0);
                        }
                    }
                }
                _ => {}
            }
        }
        if !any {
            self.view.center = (0.0, 0.0);
            self.view.scale = self.ui.scale;
            return;
        }
        self.view.center = ((low.0 + high.0) / 2.0, (low.1 + high.1) / 2.0);
        let room = (
            (self.view.size.0 - 2.0 * self.ui.margin).max(1.0),
            (self.view.size.1 - 2.0 * self.ui.margin).max(1.0),
        );
        let (w, h) = ((high.0 - low.0).max(1e-9), (high.1 - low.1).max(1e-9));
        let scale = (room.0 / w).min(room.1 / h);
        self.view.scale = scale.clamp(self.ui.scale_min, self.ui.scale_max);
    }

    // ---------------------------------------------------------------------------------------
    // Tools
    // ---------------------------------------------------------------------------------------

    /// Chooses what a click does. A drawing that was started is dropped.
    pub fn set_tool(&mut self, tool: Tool) {
        self.cancel();
        self.tool = tool;
        self.status = Status::Done(tool.hint(), Vec::new());
    }

    /// Escape: drops what is being drawn or dragged, or else clears the selection.
    pub fn cancel(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.sketch = drag.before;
            self.evaluate(false);
            return;
        }
        if !self.pending.is_empty() || self.chain.is_some() {
            self.pending.clear();
            self.finish_chain();
            return;
        }
        self.picked = Picked::default();
    }

    /// Enter, or a right click while drawing: ends a polyline or a spline.
    pub fn finish(&mut self) {
        if self.tool == Tool::Spline && !self.pending.is_empty() {
            self.finish_spline(false);
        }
        self.pending.clear();
        self.finish_chain();
    }

    fn finish_chain(&mut self) {
        self.chain_first = None;
        if let Some(before) = self.chain.take() {
            if self.sketch != before {
                let name = Msg::ToolPolyline.tr(self.lang);
                self.history.record(name, before);
            }
        }
    }

    /// Whether a drawing is half done, and so what the window shows beside the pointer.
    pub fn is_drawing(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The pointer moved over the canvas: what a click would snap to, and the rubber band.
    pub fn pointer_move(&mut self, px: Px) {
        let skip: Vec<ElementId> = self
            .drag
            .as_ref()
            .map(|d| d.targets.iter().map(|t| t.0).collect())
            .unwrap_or_default();
        let snap = self.snap_skipping(px, &skip);
        self.cursor = Some(snap.at);
        self.hover = Some(snap);
    }

    /// The pointer left the canvas.
    pub fn pointer_leave(&mut self) {
        self.hover = None;
        self.cursor = None;
    }

    /// A click with a drawing tool.
    pub fn place(&mut self, px: Px) {
        if self.tool == Tool::Select {
            return;
        }
        let snap = self.snap_at(px);
        let anchor = match self.anchor(&snap) {
            Ok(a) => a,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        self.place_anchor(anchor);
    }

    /// Takes the place of a click: the same drawing step whether the place was clicked or typed.
    fn place_anchor(&mut self, anchor: Anchor) {
        if let Some((x, y)) = self.anchor_position(&anchor) {
            if let (Ok(x), Ok(y)) = (to_len(x), to_len(y)) {
                self.last_point = [x.get(), y.get()];
            }
        }
        match self.tool {
            Tool::Select => {}
            Tool::Point => self.place_point(anchor),
            Tool::Line => self.place_line(anchor, false),
            Tool::Polyline => self.place_line(anchor, true),
            Tool::Rectangle => self.place_rectangle(anchor),
            Tool::Circle => self.place_circle(anchor),
            Tool::Arc => self.place_arc(anchor),
            Tool::Ellipse => self.place_ellipse(anchor),
            Tool::Spline => self.place_control(anchor),
            Tool::Tangent => self.place_tangent(anchor),
        }
    }

    /// The point in `point_input` is placed as a click would place it: `10,5` from the origin,
    /// `@3,-2` from the last point placed, `20<45` a distance and an angle from the origin and
    /// `@20<45` the same from the last point (a number without a unit is in millimetres). The
    /// box is emptied when the point was placed; a text that is not a point, a point out of the
    /// range of lengths or the Select tool leave the box as it is and say why in the status line.
    pub fn type_point(&mut self) {
        if self.tool == Tool::Select {
            self.status = Status::Problem(Msg::PointEntryNeedsTool, Vec::new());
            return;
        }
        let typed = match coordentry::parse(&self.point_input) {
            Ok(t) => t,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let at = match coordentry::place(&typed, self.last_point) {
            Ok(a) => a,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let (Ok(x), Ok(y)) = (Length::new(at[0]), Length::new(at[1])) else {
            return;
        };
        self.status = Status::Ready;
        self.place_anchor(Anchor::New { x, y, on: None });
        if !self.status.is_problem() {
            self.point_input.clear();
        }
    }

    /// The last point placed, by a click or by typing, in millimetres: what `@` is measured from.
    pub fn last_point_mm(&self) -> Mm {
        (
            self.last_point[0] as f64 / NM_PER_MM,
            self.last_point[1] as f64 / NM_PER_MM,
        )
    }

    fn drew(&mut self, tool: Tool) {
        self.status = Status::Done(Msg::ElementDrawn, vec![tool.msg().tr(self.lang).to_owned()]);
    }

    fn too_short(&mut self) {
        self.status = Status::Problem(Msg::TooShort, Vec::new());
    }

    fn place_point(&mut self, anchor: Anchor) {
        if matches!(anchor, Anchor::Existing(_)) {
            self.status = Status::Problem(Msg::AlreadyAPoint, Vec::new());
            return;
        }
        let name = Msg::ToolPoint.tr(self.lang);
        if self
            .edit(name, |s, _| materialize(s, &anchor).map(|_| ()))
            .is_some()
        {
            self.drew(Tool::Point);
        }
    }

    fn place_line(&mut self, anchor: Anchor, chain: bool) {
        let Some(start) = self.pending.first().copied() else {
            self.pending.push(anchor);
            return;
        };
        let (Some(a), Some(b)) = (self.anchor_position(&start), self.anchor_position(&anchor))
        else {
            return;
        };
        if dist(a, b) < self.ui.min_segment {
            self.too_short();
            return;
        }
        if chain && self.chain.is_none() {
            self.chain = Some(self.sketch.clone());
        }
        let construction = self.construction_mode;
        let auto = self.auto_constraints;
        let tool = if chain { Tool::Polyline } else { Tool::Line };
        let name = tool.msg().tr(self.lang);
        let made = self.edit(name, |s, ctx| {
            let p = materialize(s, &start)?;
            let q = materialize(s, &anchor)?;
            let line = s.add_line(p, q)?;
            if construction {
                s.set_construction(line, true)?;
            }
            if auto {
                auto_constrain(s, ctx, line, a, b);
            }
            Ok((p, q))
        });
        let Some((first, last)) = made else {
            return;
        };
        self.drew(tool);
        if chain {
            let closed = self.chain_first == Some(last);
            if self.chain_first.is_none() {
                self.chain_first = Some(first);
            }
            if closed {
                self.finish();
            } else {
                self.pending = vec![Anchor::Existing(last)];
            }
        } else {
            self.pending.clear();
        }
    }

    fn place_rectangle(&mut self, anchor: Anchor) {
        let Some(first) = self.pending.first().copied() else {
            self.pending.push(anchor);
            return;
        };
        let (Some(a), Some(b)) = (self.anchor_position(&first), self.anchor_position(&anchor))
        else {
            return;
        };
        if (a.0 - b.0).abs() < self.ui.min_segment || (a.1 - b.1).abs() < self.ui.min_segment {
            self.too_short();
            return;
        }
        let construction = self.construction_mode;
        let name = Msg::ToolRectangle.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let c1 = anchor_lengths(s, &first)?;
            let c2 = anchor_lengths(s, &anchor)?;
            let rect = s.add_rectangle(c1, c2)?;
            let (x_min, y_min) = (c1.0.min(c2.0), c1.1.min(c2.1));
            for (anchor, at) in [(&first, c1), (&anchor, c2)] {
                let index = match (at.0 == x_min, at.1 == y_min) {
                    (true, true) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                    (true, false) => 3,
                };
                link(s, rect.points[index], anchor)?;
            }
            if construction {
                for line in rect.lines {
                    s.set_construction(line, true)?;
                }
            }
            Ok(())
        });
        if made.is_some() {
            self.pending.clear();
            self.drew(Tool::Rectangle);
        }
    }

    fn place_circle(&mut self, anchor: Anchor) {
        let Some(center) = self.pending.first().copied() else {
            self.pending.push(anchor);
            return;
        };
        let (Some(c), Some(p)) = (self.anchor_position(&center), self.anchor_position(&anchor))
        else {
            return;
        };
        let radius = dist(c, p);
        if radius < self.ui.min_segment {
            self.too_short();
            return;
        }
        let construction = self.construction_mode;
        let name = Msg::ToolCircle.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let id = materialize(s, &center)?;
            let circle = s.add_circle(id, to_len(radius)?)?;
            if construction {
                s.set_construction(circle, true)?;
            }
            Ok(())
        });
        if made.is_some() {
            self.pending.clear();
            self.drew(Tool::Circle);
        }
    }

    fn place_arc(&mut self, anchor: Anchor) {
        if self.pending.len() < 2 {
            if let (Some(first), Some(here)) = (
                self.pending.first().and_then(|a| self.anchor_position(a)),
                self.anchor_position(&anchor),
            ) {
                if dist(first, here) < self.ui.min_segment {
                    self.too_short();
                    return;
                }
            }
            self.pending.push(anchor);
            return;
        }
        let (center, start) = (self.pending[0], self.pending[1]);
        let (Some(c), Some(s0), Some(p)) = (
            self.anchor_position(&center),
            self.anchor_position(&start),
            self.anchor_position(&anchor),
        ) else {
            return;
        };
        let radius = dist(c, s0);
        let reach = dist(c, p);
        if reach < self.ui.min_segment {
            self.too_short();
            return;
        }
        let end = (
            c.0 + (p.0 - c.0) * radius / reach,
            c.1 + (p.1 - c.1) * radius / reach,
        );
        let construction = self.construction_mode;
        let name = Msg::ToolArc.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let c = materialize(s, &center)?;
            let a = materialize(s, &start)?;
            let end = Anchor::New {
                x: to_len(end.0)?,
                y: to_len(end.1)?,
                on: None,
            };
            let b = materialize(s, &end)?;
            let arc = s.add_arc(c, a, b)?;
            if construction {
                s.set_construction(arc, true)?;
            }
            Ok(())
        });
        if made.is_some() {
            self.pending.clear();
            self.drew(Tool::Arc);
        }
    }

    fn place_ellipse(&mut self, anchor: Anchor) {
        let Some(at) = self.anchor_position(&anchor) else {
            return;
        };
        if self.pending.len() < 2 {
            if let Some(first) = self.pending.first().and_then(|a| self.anchor_position(a)) {
                if dist(first, at) < self.ui.min_segment {
                    self.too_short();
                    return;
                }
            }
            self.pending.push(anchor);
            return;
        }
        let (center, end) = (self.pending[0], self.pending[1]);
        let (Some(c), Some(e)) = (self.anchor_position(&center), self.anchor_position(&end)) else {
            return;
        };
        let minor = off_axis(c, e, at);
        if minor < self.ui.min_segment {
            self.too_short();
            return;
        }
        let construction = self.construction_mode;
        let name = Msg::ToolEllipse.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let c = materialize(s, &center)?;
            let e = materialize(s, &end)?;
            let ellipse = s.add_ellipse(c, e, to_len(minor)?)?;
            if construction {
                s.set_construction(ellipse, true)?;
            }
            Ok(())
        });
        if made.is_some() {
            self.pending.clear();
            self.drew(Tool::Ellipse);
        }
    }

    /// A control point of a spline; a click back on the first one, after three more, closes it.
    fn place_control(&mut self, anchor: Anchor) {
        let Some(at) = self.anchor_position(&anchor) else {
            return;
        };
        let near = |a: &Anchor| {
            self.anchor_position(a)
                .is_some_and(|p| dist(p, at) < self.ui.min_segment)
        };
        if self.pending.len() >= 4 && self.pending.first().is_some_and(near) {
            self.finish_spline(true);
            return;
        }
        if self.pending.iter().any(near) {
            self.too_short();
            return;
        }
        self.pending.push(anchor);
    }

    fn finish_spline(&mut self, closed: bool) {
        if self.pending.len() < 4 {
            self.status = Status::Problem(Msg::SplineNeedsFour, Vec::new());
            return;
        }
        let points = self.pending.clone();
        let construction = self.construction_mode;
        let name = Msg::ToolSpline.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let mut ids = Vec::with_capacity(points.len() + 3);
            for anchor in &points {
                ids.push(materialize(s, anchor)?);
            }
            if closed {
                ids.extend_from_within(..3);
            }
            for span in s.add_spline_chain(&ids)? {
                if construction {
                    s.set_construction(span, true)?;
                }
            }
            Ok(())
        });
        self.pending.clear();
        if made.is_some() {
            self.drew(Tool::Spline);
        }
    }

    /// The curve a click landed on, when a line can be tangent to it.
    fn tangent_curve(&self, anchor: &Anchor) -> Option<(ElementId, bool)> {
        let Anchor::New { on: Some(id), .. } = anchor else {
            return None;
        };
        match self.kind_of(*id)? {
            Kind::Circle | Kind::Arc => Some((*id, true)),
            Kind::Ellipse | Kind::Spline => Some((*id, false)),
            _ => None,
        }
    }

    /// The first click is a point, or a circle or an arc; the second the curve to touch.
    fn place_tangent(&mut self, anchor: Anchor) {
        let Some(first) = self.pending.first().copied() else {
            self.pending.push(anchor);
            return;
        };
        let (Some((curve, circular)), Some(here), Some(there)) = (
            self.tangent_curve(&anchor),
            self.anchor_position(&anchor),
            self.anchor_position(&first),
        ) else {
            self.status = Status::Problem(Msg::TangentNeedsCurve, Vec::new());
            return;
        };
        let other = self
            .tangent_curve(&first)
            .filter(|(id, round)| *round && circular && *id != curve);
        let construction = self.construction_mode;
        let name = Msg::ToolTangent.tr(self.lang);
        let made = self.edit(name, |s, _| {
            let line = match other {
                Some((id, _)) => s.add_common_tangent(id, there, curve, here)?,
                None => {
                    let start = materialize(s, &first)?;
                    s.add_tangent_line(start, curve, here)?
                }
            };
            if construction {
                s.set_construction(line, true)?;
            }
            Ok(())
        });
        if made.is_some() {
            self.pending.clear();
            self.drew(Tool::Tangent);
        }
    }

    /// The constraint a line being drawn would get, so that the window can say so before the
    /// second click.
    pub fn proposal(&self) -> Option<Msg> {
        if !self.auto_constraints || !matches!(self.tool, Tool::Line | Tool::Polyline) {
            return None;
        }
        let a = self.pending.first().and_then(|a| self.anchor_position(a))?;
        let b = self.cursor?;
        if dist(a, b) < self.ui.min_segment {
            return None;
        }
        match near_axis(a, b, self.ui.auto_tolerance) {
            Some(Axis::Horizontal) => Some(Msg::HintHorizontal),
            Some(Axis::Vertical) => Some(Msg::HintVertical),
            None => None,
        }
    }

    // ---------------------------------------------------------------------------------------
    // Selection
    // ---------------------------------------------------------------------------------------

    /// A click with the selection tool: picks what is under the pixel, or with `extend` adds it
    /// to (or takes it from) what is picked. A click on nothing clears the selection.
    pub fn select_at(&mut self, px: Px, extend: bool) {
        match self.hit(px) {
            Some(id) => {
                if extend {
                    if let Some(k) = self.picked.elements.iter().position(|e| *e == id) {
                        self.picked.elements.remove(k);
                    } else {
                        self.picked.elements.push(id);
                    }
                } else {
                    self.picked = Picked {
                        elements: vec![id],
                        constraints: Vec::new(),
                    };
                }
            }
            None => {
                if !extend {
                    self.picked = Picked::default();
                }
            }
        }
    }

    /// Picks an element of the list.
    pub fn select_element(&mut self, id: ElementId, extend: bool) {
        if !extend {
            self.picked = Picked::default();
        }
        if let Some(k) = self.picked.elements.iter().position(|e| *e == id) {
            if extend {
                self.picked.elements.remove(k);
            }
        } else {
            self.picked.elements.push(id);
        }
    }

    /// Picks a constraint of the list.
    pub fn select_constraint(&mut self, id: ConstraintId, extend: bool) {
        if !extend {
            self.picked = Picked::default();
        }
        if let Some(k) = self.picked.constraints.iter().position(|c| *c == id) {
            if extend {
                self.picked.constraints.remove(k);
            }
        } else {
            self.picked.constraints.push(id);
        }
    }

    /// Picks every element.
    pub fn select_all(&mut self) {
        self.picked = Picked {
            elements: self.sketch.elements().iter().map(|e| e.id).collect(),
            constraints: Vec::new(),
        };
    }

    fn kind_of(&self, id: ElementId) -> Option<Kind> {
        self.sketch.element(id).map(Element::kind)
    }

    // ---------------------------------------------------------------------------------------
    // Constraints from the selection
    // ---------------------------------------------------------------------------------------

    fn picked_of(&self, kinds: &[Kind]) -> Vec<ElementId> {
        self.picked
            .elements
            .iter()
            .copied()
            .filter(|id| self.kind_of(*id).is_some_and(|k| kinds.contains(&k)))
            .collect()
    }

    /// The constraints a tool makes of the selection, or why it cannot.
    fn build(&self, tool: ConstraintTool) -> Result<Vec<Constraint>, CadError> {
        let all = &self.picked.elements;
        let points = self.picked_of(&[Kind::Point]);
        let lines = self.picked_of(&[Kind::Line]);
        let rounds = self.picked_of(&[Kind::Circle, Kind::Arc]);
        let ellipses = self.picked_of(&[Kind::Ellipse]);
        let curves = self.picked_of(&[Kind::Ellipse, Kind::Spline]);
        let wrong =
            || CadError::SketchConstraint("the selection does not fit this constraint".into());
        let built = match tool {
            ConstraintTool::Coincident if all.len() == 2 && points.len() == 2 => {
                vec![Constraint::Coincident(points[0], points[1])]
            }
            ConstraintTool::PointOnObject
                if all.len() == 2 && points.len() == 1 && lines.len() + rounds.len() == 1 =>
            {
                let object = lines
                    .first()
                    .or(rounds.first())
                    .copied()
                    .ok_or_else(wrong)?;
                vec![Constraint::PointOnObject {
                    point: points[0],
                    object,
                }]
            }
            ConstraintTool::Horizontal if !all.is_empty() && lines.len() == all.len() => {
                lines.iter().map(|l| Constraint::Horizontal(*l)).collect()
            }
            ConstraintTool::Horizontal if all.len() == 2 && points.len() == 2 => {
                vec![Constraint::HorizontalPoints(points[0], points[1])]
            }
            ConstraintTool::Vertical if !all.is_empty() && lines.len() == all.len() => {
                lines.iter().map(|l| Constraint::Vertical(*l)).collect()
            }
            ConstraintTool::Vertical if all.len() == 2 && points.len() == 2 => {
                vec![Constraint::VerticalPoints(points[0], points[1])]
            }
            ConstraintTool::Parallel if all.len() >= 2 && lines.len() == all.len() => {
                // three or more: every one is made parallel to the first
                lines[1..]
                    .iter()
                    .map(|other| Constraint::Parallel(lines[0], *other))
                    .collect()
            }
            ConstraintTool::Perpendicular if all.len() == 2 && lines.len() == 2 => {
                vec![Constraint::Perpendicular(lines[0], lines[1])]
            }
            ConstraintTool::Collinear if all.len() >= 2 && lines.len() == all.len() => {
                // three or more: every one is made collinear with the first
                lines[1..]
                    .iter()
                    .map(|other| Constraint::Collinear(lines[0], *other))
                    .collect()
            }
            ConstraintTool::Tangent
                if all.len() == 2 && (!rounds.is_empty() || curves.len() == 1) =>
            {
                vec![Constraint::Tangent(all[0], all[1])]
            }
            ConstraintTool::Equal
                if all.len() >= 2
                    && (lines.len() == all.len()
                        || rounds.len() == all.len()
                        || ellipses.len() == all.len()) =>
            {
                // three or more: every one is made equal to the first
                all[1..]
                    .iter()
                    .map(|other| Constraint::Equal(all[0], *other))
                    .collect()
            }
            ConstraintTool::Collinear if all.len() == 3 && points.len() == 3 => {
                vec![Constraint::CollinearPoints(points[0], points[1], points[2])]
            }
            ConstraintTool::Equal if all.len() == 4 && points.len() == 4 => {
                vec![Constraint::EqualDistance {
                    a: points[0],
                    b: points[1],
                    c: points[2],
                    d: points[3],
                }]
            }
            ConstraintTool::Concentric
                if all.len() >= 2 && rounds.len() + ellipses.len() == all.len() =>
            {
                // three or more: every one is made concentric with the first
                all[1..]
                    .iter()
                    .map(|other| Constraint::Concentric(all[0], *other))
                    .collect()
            }
            ConstraintTool::Symmetric if all.len() == 3 && points.len() == 3 => {
                vec![Constraint::SymmetricPoint {
                    a: points[0],
                    b: points[1],
                    center: points[2],
                }]
            }
            ConstraintTool::Symmetric
                if all.len() == 3 && points.len() == 2 && lines.len() == 1 =>
            {
                vec![Constraint::SymmetricLine {
                    a: points[0],
                    b: points[1],
                    axis: lines[0],
                }]
            }
            ConstraintTool::Symmetric if all.len() == 3 && lines.len() == 3 => {
                vec![Constraint::SymmetricLines {
                    a: lines[0],
                    b: lines[1],
                    axis: lines[2],
                }]
            }
            ConstraintTool::Symmetric
                if all.len() == 3
                    && (rounds.len() == 2 || ellipses.len() == 2)
                    && lines.len() == 1 =>
            {
                let pair = if rounds.len() == 2 {
                    &rounds
                } else {
                    &ellipses
                };
                vec![Constraint::SymmetricCircles {
                    a: pair[0],
                    b: pair[1],
                    axis: lines[0],
                }]
            }
            ConstraintTool::Equidistant if all.len() == 3 && points.len() == 3 => {
                vec![Constraint::Equidistant {
                    point: points[0],
                    a: points[1],
                    b: points[2],
                }]
            }
            ConstraintTool::EqualAngle if all.len() == 4 && lines.len() == 4 => {
                vec![Constraint::EqualAngle {
                    a: lines[0],
                    b: lines[1],
                    c: lines[2],
                    d: lines[3],
                }]
            }
            ConstraintTool::Proportional
                if all.len() == 2 && (lines.len() == 2 || rounds.len() == 2) =>
            {
                let (num, den) = ratio_of(&self.dim_input).ok_or_else(|| {
                    CadError::SketchConstraint(
                        "type the ratio first, as 3:2 or 3/2, with whole numbers from 1 to 1000"
                            .into(),
                    )
                })?;
                vec![Constraint::Proportional {
                    a: all[0],
                    b: all[1],
                    num,
                    den,
                }]
            }
            ConstraintTool::Bisector if all.len() == 3 && lines.len() == 3 => {
                vec![Constraint::Bisector {
                    bisector: lines[0],
                    a: lines[1],
                    b: lines[2],
                }]
            }
            ConstraintTool::Midpoint if all.len() == 2 && points.len() == 1 && lines.len() == 1 => {
                vec![Constraint::Midpoint {
                    point: points[0],
                    line: lines[0],
                }]
            }
            ConstraintTool::Fixed if !all.is_empty() && points.len() == all.len() => points
                .iter()
                .map(|p| {
                    let (x, y) = self.sketch.point(*p)?;
                    Ok(Constraint::Fixed { point: *p, x, y })
                })
                .collect::<Result<Vec<_>, CadError>>()?,
            _ => return Err(wrong()),
        };
        for c in &built {
            self.sketch.check_constraint(c)?;
        }
        Ok(built)
    }

    /// Whether the selection is two lines, which is what rounding a corner takes.
    pub fn can_round_corner(&self) -> bool {
        self.picked.constraints.is_empty()
            && self.picked.elements.len() == 2
            && self.picked_of(&[Kind::Line]).len() == 2
    }

    /// Rounds the corner where the two selected lines meet with an arc. The radius is the number
    /// typed in the box of the dimensions (in the unit of the project) or, when the box is empty,
    /// `sketch_ui.fillet_radius`; the arc keeps a radius dimension that can be edited. A refused
    /// corner (the lines do not meet, are too short for the radius, or have constraints that the
    /// shortening would break) leaves the sketch as it was, and the status says why. One change
    /// of the history.
    pub fn round_corner(&mut self) {
        if !self.can_round_corner() {
            self.status = Status::Problem(Msg::RoundCornerHint, Vec::new());
            return;
        }
        let lines = self.picked_of(&[Kind::Line]);
        let text = self.dim_input.trim().replace(',', ".");
        let default = self.ui.fillet_radius;
        let name = Msg::RoundCorner.tr(self.lang);
        let done = self.edit(name, |s, ctx| {
            let mm = if text.is_empty() {
                default
            } else {
                text.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(|v| v * ctx.library.unit.nanometres() as f64 / NM_PER_MM)
                    .ok_or_else(|| {
                        CadError::SketchElement("the radius of a corner is a number".into())
                    })?
            };
            let nm = i64::try_from((mm * NM_PER_MM).round() as i128).map_err(|_| {
                CadError::SketchElement("the radius of a corner is out of range".into())
            })?;
            let corner = s.round_corner(lines[0], lines[1], Length::new(nm)?)?;
            Ok((corner.arc, nm))
        });
        if let Some((arc, nm)) = done {
            self.picked = Picked {
                elements: vec![arc],
                constraints: Vec::new(),
            };
            self.dim_input.clear();
            self.status = Status::Done(Msg::CornerRounded, vec![mm_text(nm)]);
        }
    }

    /// Whether the selection is something to mirror and, picked last, the line to mirror it
    /// across.
    pub fn can_mirror(&self) -> bool {
        self.picked.constraints.is_empty()
            && self.picked.elements.len() >= 2
            && self
                .picked
                .elements
                .last()
                .is_some_and(|id| self.kind_of(*id) == Some(Kind::Line))
    }

    /// Mirrors the selection across the line picked last: copies of its points, lines, circles and
    /// arcs on the other side of the line, each point tied to its original with a symmetric
    /// constraint (so the copies follow the originals) and each circle with an equal radius. The
    /// copies become the selection. A refused mirror leaves the sketch as it was and the status
    /// says why. One change of the history.
    pub fn mirror_selection(&mut self) {
        if !self.can_mirror() {
            self.status = Status::Problem(Msg::MirrorHint, Vec::new());
            return;
        }
        let mut items = self.picked.elements.clone();
        let Some(axis) = items.pop() else {
            return;
        };
        let name = Msg::MirrorSelection.tr(self.lang);
        let done = self.edit(name, |s, _| s.mirror(&items, axis, true));
        if let Some(made) = done {
            self.status = Status::Done(Msg::SelectionMirrored, vec![made.len().to_string()]);
            self.picked = Picked {
                elements: made,
                constraints: Vec::new(),
            };
        }
    }

    /// Whether the selection is two lines that meet, which is what chamfering a corner takes.
    pub fn can_chamfer_corner(&self) -> bool {
        self.can_round_corner()
    }

    /// Cuts the corner where the two selected lines meet with a straight line: both lines are
    /// shortened by the distance typed in the box of the dimensions (in the unit of the project)
    /// or, when the box is empty, by `sketch_ui.chamfer_distance`. A refused corner leaves the
    /// sketch as it was, and the status says why. One change of the history.
    pub fn chamfer_corner(&mut self) {
        if !self.can_chamfer_corner() {
            self.status = Status::Problem(Msg::ChamferHint, Vec::new());
            return;
        }
        let lines = self.picked_of(&[Kind::Line]);
        let text = self.dim_input.trim().replace(',', ".");
        let default = self.ui.chamfer_distance;
        let name = Msg::ChamferCorner.tr(self.lang);
        let done = self.edit(name, |s, ctx| {
            let nm = typed_nm(
                &text,
                default,
                ctx.library.unit.nanometres(),
                false,
                "the distance of a chamfer",
            )?;
            let line = s.chamfer_corner(lines[0], lines[1], Length::new(nm)?)?;
            Ok((line, nm))
        });
        if let Some((line, nm)) = done {
            self.picked = Picked {
                elements: vec![line],
                constraints: Vec::new(),
            };
            self.dim_input.clear();
            self.status = Status::Done(Msg::CornerChamfered, vec![mm_text(nm)]);
        }
    }

    /// Whether the selection is the line to trim, the line that cuts it and, if wanted, the end
    /// of the first line to cut off.
    pub fn can_trim_line(&self) -> bool {
        let e = &self.picked.elements;
        self.picked.constraints.is_empty()
            && (e.len() == 2 || e.len() == 3)
            && e[..2]
                .iter()
                .all(|id| self.kind_of(*id) == Some(Kind::Line))
            && e.get(2)
                .is_none_or(|id| self.kind_of(*id) == Some(Kind::Point))
    }

    /// Cuts the first selected line where the second one crosses it. The part that goes is the
    /// one with the end selected third or, without it, the shorter one; the new end is tied to
    /// the cutter. A refused trim leaves the sketch as it was, and the status says why. One
    /// change of the history.
    pub fn trim_selected_line(&mut self) {
        if !self.can_trim_line() {
            self.status = Status::Problem(Msg::TrimHint, Vec::new());
            return;
        }
        let e = self.picked.elements.clone();
        let name = Msg::TrimLine.tr(self.lang);
        let done = self.edit(name, |s, _| s.trim_line(e[0], e[1], e.get(2).copied()));
        if done.is_some() {
            self.picked = Picked {
                elements: vec![e[0]],
                constraints: Vec::new(),
            };
            self.status = Status::Done(Msg::LineTrimmed, Vec::new());
        }
    }

    /// Whether the selection is the line to extend and the line it must reach.
    pub fn can_extend_line(&self) -> bool {
        self.picked.constraints.is_empty()
            && self.picked.elements.len() == 2
            && self.picked_of(&[Kind::Line]).len() == 2
    }

    /// Extends the first selected line until it meets the second; the new end is tied to the
    /// second line. A refused extension leaves the sketch as it was, and the status says why.
    /// One change of the history.
    pub fn extend_selected_line(&mut self) {
        if !self.can_extend_line() {
            self.status = Status::Problem(Msg::ExtendHint, Vec::new());
            return;
        }
        let e = self.picked.elements.clone();
        let name = Msg::ExtendLine.tr(self.lang);
        let done = self.edit(name, |s, _| s.extend_line(e[0], e[1]));
        if done.is_some() {
            self.picked = Picked {
                elements: vec![e[0]],
                constraints: Vec::new(),
            };
            self.status = Status::Done(Msg::LineExtended, Vec::new());
        }
    }

    /// The number of positions of a pattern: the number typed in the box of the dimensions or,
    /// when the box is empty, `sketch_ui.pattern_count`.
    fn typed_pattern_count(&self) -> Result<u32, CadError> {
        let text = self.dim_input.trim();
        if text.is_empty() {
            return Ok(self.ui.pattern_count);
        }
        text.parse::<u32>().map_err(|_| {
            CadError::SketchElement("the number of positions of a pattern is a whole number".into())
        })
    }

    /// Whether the selection is something to repeat and, picked last, the line whose direction
    /// and length are the step of a linear pattern.
    pub fn can_linear_pattern(&self) -> bool {
        let e = &self.picked.elements;
        self.picked.constraints.is_empty()
            && e.len() >= 2
            && e.last().is_some_and(|id| {
                self.kind_of(*id) == Some(Kind::Line) && !e[..e.len() - 1].contains(id)
            })
    }

    /// Repeats the selection along the line picked last: each copy is one step (from the first
    /// end of the line to the second) further than the one before, with as many positions as the
    /// box of the dimensions or `sketch_ui.pattern_count` says. The copies become the selection.
    /// A refused pattern leaves the sketch as it was, and the status says why. One change of the
    /// history.
    pub fn linear_pattern_selection(&mut self) {
        if !self.can_linear_pattern() {
            self.status = Status::Problem(Msg::LinearPatternHint, Vec::new());
            return;
        }
        let count = match self.typed_pattern_count() {
            Ok(count) => count,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let mut items = self.picked.elements.clone();
        let Some(direction) = items.pop() else {
            return;
        };
        let name = Msg::LinearPattern.tr(self.lang);
        let done = self.edit(name, |s, _| {
            let Some(Element::Line { a, b }) = s.element(direction).copied() else {
                return Err(CadError::SketchElement(
                    "the step of a pattern is a line".into(),
                ));
            };
            let (pa, pb) = (s.point(a)?, s.point(b)?);
            let dx = Length::new(pb.0.get() - pa.0.get())?;
            let dy = Length::new(pb.1.get() - pa.1.get())?;
            s.linear_pattern(&items, dx, dy, count)
        });
        if let Some(made) = done {
            self.status = Status::Done(Msg::PatternMade, vec![made.len().to_string()]);
            self.picked = Picked {
                elements: made,
                constraints: Vec::new(),
            };
            self.dim_input.clear();
        }
    }

    /// Whether the selection is something to repeat and, picked last, the point that is the
    /// centre of a circular pattern.
    pub fn can_circular_pattern(&self) -> bool {
        self.picked.constraints.is_empty()
            && self.picked.elements.len() >= 2
            && self
                .picked
                .elements
                .last()
                .is_some_and(|id| self.kind_of(*id) == Some(Kind::Point))
    }

    /// Repeats the selection round the point picked last, sharing a full turn equally between as
    /// many positions as the box of the dimensions or `sketch_ui.pattern_count` says. The copies
    /// become the selection. A refused pattern leaves the sketch as it was, and the status says
    /// why. One change of the history.
    pub fn circular_pattern_selection(&mut self) {
        if !self.can_circular_pattern() {
            self.status = Status::Problem(Msg::CircularPatternHint, Vec::new());
            return;
        }
        let count = match self.typed_pattern_count() {
            Ok(count) => count,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let mut items = self.picked.elements.clone();
        let Some(center) = items.pop() else {
            return;
        };
        let name = Msg::CircularPattern.tr(self.lang);
        let done = self.edit(name, |s, _| {
            let step = Angle::new(360_000_000_000 / i64::from(count.max(1)))?;
            s.circular_pattern(&items, center, count, step)
        });
        if let Some(made) = done {
            self.status = Status::Done(Msg::PatternMade, vec![made.len().to_string()]);
            self.picked = Picked {
                elements: made,
                constraints: Vec::new(),
            };
            self.dim_input.clear();
        }
    }

    /// Whether the selection is circles, or the lines of an outline, which is what an offset takes.
    pub fn can_offset_outline(&self) -> bool {
        let e = &self.picked.elements;
        self.picked.constraints.is_empty()
            && !e.is_empty()
            && (self.picked_of(&[Kind::Circle]).len() == e.len()
                || self.picked_of(&[Kind::Line]).len() == e.len())
    }

    /// Draws a parallel copy of the selected circles or closed outline at the distance typed in
    /// the box of the dimensions (negative goes inwards) or, when the box is empty, at
    /// `sketch_ui.offset_distance` outwards. The new elements become the selection. A refused
    /// offset leaves the sketch as it was, and the status says why. One change of the history.
    pub fn offset_selection(&mut self) {
        if !self.can_offset_outline() {
            self.status = Status::Problem(Msg::OffsetHint, Vec::new());
            return;
        }
        let items = self.picked.elements.clone();
        let text = self.dim_input.trim().replace(',', ".");
        let default = self.ui.offset_distance;
        let name = Msg::OffsetOutline.tr(self.lang);
        let done = self.edit(name, |s, ctx| {
            let nm = typed_nm(
                &text,
                default,
                ctx.library.unit.nanometres(),
                true,
                "the distance of an offset",
            )?;
            s.offset_outline(&items, Length::new(nm)?)
        });
        if let Some(made) = done {
            self.status = Status::Done(Msg::OutlineOffset, vec![made.len().to_string()]);
            self.picked = Picked {
                elements: made,
                constraints: Vec::new(),
            };
            self.dim_input.clear();
        }
    }

    /// The constraints that can be added to the selection.
    pub fn available(&self) -> Vec<ConstraintTool> {
        ConstraintTool::ALL
            .into_iter()
            .filter(|t| self.build(*t).is_ok())
            .collect()
    }

    /// Adds a constraint to the selection. A constraint that makes the sketch over-constrained is
    /// kept: the state says which ones to switch off.
    pub fn add_constraint(&mut self, tool: ConstraintTool) {
        let built = match self.build(tool) {
            Ok(built) => built,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let name = tool.msg().tr(self.lang);
        let added = self.edit(name, |s, _| {
            let mut ids = Vec::new();
            for c in built {
                ids.push(s.add_constraint(c)?);
            }
            Ok(ids)
        });
        if let Some(ids) = added {
            self.status = Status::Done(Msg::ConstraintAdded, vec![name.to_owned()]);
            self.picked.constraints = ids;
        }
    }

    // ---------------------------------------------------------------------------------------
    // Dimensions
    // ---------------------------------------------------------------------------------------

    fn dim_built(&self, tool: DimTool) -> Result<Constraint, CadError> {
        let all = &self.picked.elements;
        let points = self.picked_of(&[Kind::Point]);
        let lines = self.picked_of(&[Kind::Line]);
        let rounds = self.picked_of(&[Kind::Circle, Kind::Arc]);
        let wrong =
            || CadError::SketchConstraint("the selection does not fit this dimension".into());
        let c = match tool {
            DimTool::Distance | DimTool::DistanceX | DimTool::DistanceY
                if all.len() == 2 && points.len() == 2 =>
            {
                let (a, b) = (points[0], points[1]);
                let (pa, pb) = (self.sketch.point(a)?, self.sketch.point(b)?);
                let (pa, pb) = ((mm_of(pa.0), mm_of(pa.1)), (mm_of(pb.0), mm_of(pb.1)));
                match tool {
                    DimTool::Distance => Constraint::Distance {
                        a,
                        b,
                        dim: Dim::fixed(to_len(dist(pa, pb))?),
                    },
                    DimTool::DistanceX => Constraint::DistanceX {
                        a,
                        b,
                        dim: Dim::fixed(to_len(pb.0 - pa.0)?),
                    },
                    _ => Constraint::DistanceY {
                        a,
                        b,
                        dim: Dim::fixed(to_len(pb.1 - pa.1)?),
                    },
                }
            }
            DimTool::Length if all.len() == 1 && lines.len() == 1 => {
                let Some(Element::Line { a, b }) = self.sketch.element(lines[0]).copied() else {
                    return Err(wrong());
                };
                let (pa, pb) = (
                    self.position(a).ok_or_else(wrong)?,
                    self.position(b).ok_or_else(wrong)?,
                );
                Constraint::LineLength {
                    line: lines[0],
                    dim: Dim::fixed(to_len(dist(pa, pb))?),
                }
            }
            DimTool::Radius | DimTool::Diameter if all.len() == 1 && rounds.len() == 1 => {
                let radius = match self.sketch.element(rounds[0]).copied() {
                    Some(Element::Circle { radius, .. }) => radius,
                    Some(Element::Arc { center, start, .. }) => {
                        let (c, s) = (
                            self.position(center).ok_or_else(wrong)?,
                            self.position(start).ok_or_else(wrong)?,
                        );
                        to_len(dist(c, s))?
                    }
                    _ => return Err(wrong()),
                };
                if tool == DimTool::Radius {
                    Constraint::Radius {
                        round: rounds[0],
                        dim: Dim::fixed(radius),
                    }
                } else {
                    let twice = radius
                        .get()
                        .checked_mul(2)
                        .ok_or(CadError::ValueOutOfRange("diameter"))?;
                    Constraint::Diameter {
                        round: rounds[0],
                        dim: Dim::fixed(Length::new(twice)?),
                    }
                }
            }
            DimTool::SemiAxisFirst | DimTool::SemiAxisSecond
                if all.len() == 1 && self.picked_of(&[Kind::Ellipse]).len() == 1 =>
            {
                let ellipse = all[0];
                let Some(Element::Ellipse {
                    center,
                    axis_end,
                    semi_minor,
                }) = self.sketch.element(ellipse).copied()
                else {
                    return Err(wrong());
                };
                let second = tool == DimTool::SemiAxisSecond;
                let value = if second {
                    semi_minor
                } else {
                    let (c, e) = (
                        self.position(center).ok_or_else(wrong)?,
                        self.position(axis_end).ok_or_else(wrong)?,
                    );
                    to_len(dist(c, e))?
                };
                Constraint::SemiAxis {
                    ellipse,
                    second,
                    dim: Dim::fixed(value),
                }
            }
            DimTool::Angle if all.len() == 2 && lines.len() == 2 => {
                let measured = self.sketch.measured_angle(lines[0], lines[1])?;
                Constraint::AngleBetween {
                    a: lines[0],
                    b: lines[1],
                    dim: Dim::fixed(measured),
                }
            }
            DimTool::LineAngle if all.len() == 1 && lines.len() == 1 => {
                let measured = self.sketch.measured_line_angle(lines[0])?;
                Constraint::LineAngle {
                    line: lines[0],
                    dim: Dim::fixed(measured),
                }
            }
            DimTool::PointLine if all.len() == 2 && points.len() == 1 && lines.len() == 1 => {
                let Some(Element::Line { a, b }) = self.sketch.element(lines[0]).copied() else {
                    return Err(wrong());
                };
                let (p, pa, pb) = (
                    self.position(points[0]).ok_or_else(wrong)?,
                    self.position(a).ok_or_else(wrong)?,
                    self.position(b).ok_or_else(wrong)?,
                );
                let (d, w) = ((pb.0 - pa.0, pb.1 - pa.1), (p.0 - pa.0, p.1 - pa.1));
                let length = dist(pa, pb);
                if length <= 0.0 {
                    return Err(wrong());
                }
                let away = (d.0 * w.1 - d.1 * w.0).abs() / length;
                Constraint::PointLineDistance {
                    point: points[0],
                    line: lines[0],
                    dim: Dim::fixed(to_len(away)?),
                }
            }
            _ => return Err(wrong()),
        };
        self.sketch.check_constraint(&c)?;
        Ok(c)
    }

    /// The dimensions that can be added to the selection.
    pub fn dimensions_available(&self) -> Vec<DimTool> {
        DimTool::ALL
            .into_iter()
            .filter(|t| self.dim_built(*t).is_ok())
            .collect()
    }

    /// Adds a dimension to the selection with the value it has now, or with the text typed in
    /// `dim_input` (a value, a variable or a formula) when there is one.
    pub fn add_dimension(&mut self, tool: DimTool) {
        let built = match self.dim_built(tool) {
            Ok(c) => c,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        let text = self.dim_input.trim().to_owned();
        let name = tool.msg().tr(self.lang);
        let added = self.edit(name, |s, ctx| {
            let id = s.add_constraint(built)?;
            if !text.is_empty() {
                apply_text(s, ctx, id, &text)?;
            }
            Ok(id)
        });
        if let Some(id) = added {
            self.picked = Picked {
                elements: Vec::new(),
                constraints: vec![id],
            };
            self.dim_input.clear();
            self.status = Status::Done(Msg::ConstraintAdded, vec![name.to_owned()]);
        }
    }

    /// Gives a dimension the value, variable or formula typed. A refused text leaves the sketch
    /// as it was.
    pub fn edit_dimension(&mut self, id: ConstraintId, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.status = Status::Problem(Msg::ValueNeeded, Vec::new());
            return;
        }
        let name = self.dimension_name(id);
        let shown = text.clone();
        let done = self.edit(&name, |s, ctx| apply_text(s, ctx, id, &text));
        if done.is_some() {
            self.status = Status::Done(Msg::DimensionChanged, vec![name, shown]);
        }
    }

    fn dimension_name(&self, id: ConstraintId) -> String {
        self.sketch.constraint(id).map_or_else(String::new, |c| {
            constraint_msg(&c.constraint).tr(self.lang).to_owned()
        })
    }

    /// The value of a dimension and what to type to give it the same value again: its expression
    /// when it has one, else the value.
    fn dimension_texts(c: &Constraint) -> Option<(String, String)> {
        let (value, expr) = match c {
            Constraint::Distance { dim, .. }
            | Constraint::DistanceX { dim, .. }
            | Constraint::DistanceY { dim, .. }
            | Constraint::LineLength { dim, .. }
            | Constraint::PointLineDistance { dim, .. }
            | Constraint::SemiAxis { dim, .. }
            | Constraint::Radius { dim, .. }
            | Constraint::Diameter { dim, .. } => (mm_text(dim.value.get()), dim.expr.clone()),
            Constraint::AngleBetween { dim, .. } | Constraint::LineAngle { dim, .. } => {
                (degrees_text(dim.value), dim.expr.clone())
            }
            _ => return None,
        };
        let edit = expr.unwrap_or_else(|| value.clone());
        Some((value, edit))
    }

    // ---------------------------------------------------------------------------------------
    // Lists
    // ---------------------------------------------------------------------------------------

    /// The constraints, as lines of a list.
    pub fn constraint_rows(&self) -> Vec<ConstraintRow> {
        self.sketch
            .constraints()
            .iter()
            .map(|entry| {
                let texts =
                    SketchEditor::dimension_texts(&self.shown_constraint(entry)).map(|texts| {
                        if entry.reference {
                            (format!("({})", texts.0), texts.1)
                        } else {
                            texts
                        }
                    });
                let ids: Vec<String> = entry
                    .constraint
                    .elements()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                let mark = if self.report.conflicting.contains(&entry.id) {
                    RowMark::Conflict
                } else if self.report.redundant.contains(&entry.id) {
                    RowMark::Redundant
                } else {
                    RowMark::Ok
                };
                ConstraintRow {
                    id: entry.id,
                    label: constraint_msg(&entry.constraint),
                    elements: ids.join(" "),
                    value: texts.as_ref().map(|t| t.0.clone()),
                    edit: texts.map(|t| t.1),
                    enabled: entry.enabled,
                    reference: entry.reference,
                    selected: self.picked.constraints.contains(&entry.id),
                    mark,
                }
            })
            .collect()
    }

    /// The elements, as lines of a list.
    pub fn element_rows(&self) -> Vec<ElementRow> {
        self.sketch
            .elements()
            .iter()
            .map(|e| {
                let detail = match e.element {
                    Element::Point { x, y } => {
                        format!("({}, {})", mm_text(x.get()), mm_text(y.get()))
                    }
                    Element::Line { a, b } => format!("{a} - {b}"),
                    Element::Circle { center, radius } => {
                        format!("{center}, R {}", mm_text(radius.get()))
                    }
                    Element::Arc { center, start, end } => format!("{center}: {start} - {end}"),
                    Element::Ellipse {
                        center,
                        axis_end,
                        semi_minor,
                    } => format!("{center}: {axis_end}, b {}", mm_text(semi_minor.get())),
                    Element::Spline { controls } => format!(
                        "{} {} {} {}",
                        controls[0], controls[1], controls[2], controls[3]
                    ),
                };
                ElementRow {
                    id: e.id,
                    label: kind_msg(e.element.kind()),
                    detail,
                    construction: e.construction,
                    selected: self.picked.elements.contains(&e.id),
                }
            })
            .collect()
    }

    /// The state of the sketch, in words: fully constrained, the degrees of freedom left,
    /// over-constrained or not solved.
    pub fn state_text(&self) -> String {
        match self.report.health {
            Health::Empty => Msg::StateEmpty.tr(self.lang).to_owned(),
            Health::Full => Msg::StateFull.tr(self.lang).to_owned(),
            Health::Under => fill(
                Msg::StateUnder.tr(self.lang),
                &[&self.report.dof.unwrap_or(0).to_string()],
            ),
            Health::Over => Msg::StateOver.tr(self.lang).to_owned(),
            Health::Failed => Msg::StateNotSolved.tr(self.lang).to_owned(),
        }
    }

    /// The constraints that contradict and the ones that repeat, in words.
    pub fn problem_lines(&self) -> Vec<String> {
        let list = |ids: &[ConstraintId]| {
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut lines = Vec::new();
        if !self.report.conflicting.is_empty() {
            lines.push(fill(
                Msg::ConflictList.tr(self.lang),
                &[&list(&self.report.conflicting)],
            ));
        }
        if !self.report.redundant.is_empty() {
            lines.push(fill(
                Msg::RedundantList.tr(self.lang),
                &[&list(&self.report.redundant)],
            ));
        }
        if let Some(e) = &self.report.error {
            lines.push(crate::window::error_text(e, self.lang));
        }
        lines
    }

    // ---------------------------------------------------------------------------------------
    // Editing what is there
    // ---------------------------------------------------------------------------------------

    /// The constraint as it is shown: a reference dimension with what the drawing measures now.
    fn shown_constraint(&self, entry: &ConstraintEntry) -> Constraint {
        if entry.reference {
            if let Ok(measured) = self.sketch.measured(entry.id) {
                return measured;
            }
        }
        entry.constraint.clone()
    }

    /// Makes a dimension a reference (it reads the drawing and holds nothing) or makes it drive
    /// the drawing again, and solves again. A refusal leaves the sketch as it was.
    pub fn set_reference(&mut self, id: ConstraintId, reference: bool) {
        let name = self.dimension_name(id);
        let done = self.edit(&name, |s, _| s.set_reference(id, reference));
        if done.is_some() {
            let message = if reference {
                Msg::ReferenceOn
            } else {
                Msg::ReferenceOff
            };
            self.status = Status::Done(message, vec![name]);
        }
    }

    /// Switches a constraint on or off and solves again.
    pub fn set_enabled(&mut self, id: ConstraintId, enabled: bool) {
        let name = self.dimension_name(id);
        let _ = self.edit(&name, |s, _| s.set_enabled(id, enabled));
    }

    /// Switches off the constraints that repeat or contradict the others: the latest one the
    /// solver names, and again for what is still named, until the sketch holds together.
    pub fn disable_problems(&mut self) {
        if self.report.problems().is_empty() {
            return;
        }
        let name = Msg::DisableProblems.tr(self.lang);
        let done = self.edit(name, |s, ctx| {
            let mut switched = 0usize;
            while switched < s.constraints().len() {
                let outcome = s.clone().solve(ctx.solver);
                let Some(last) = Report::of(s, outcome).problems().last().copied() else {
                    break;
                };
                s.set_enabled(last, false)?;
                switched += 1;
            }
            Ok(switched)
        });
        if let Some(n) = done {
            self.status = Status::Done(Msg::ProblemsDisabled, vec![n.to_string()]);
        }
    }

    /// Removes the selection with what depends on it (the lines of a point, the constraints about
    /// anything removed).
    pub fn delete_selection(&mut self) {
        if self.picked.is_empty() {
            self.status = Status::Problem(Msg::SelectFirst, Vec::new());
            return;
        }
        let picked = self.picked.clone();
        let name = Msg::DeleteSelection.tr(self.lang);
        let removed = self.edit(name, |s, _| {
            let mut ids: BTreeSet<ElementId> = picked.elements.iter().copied().collect();
            loop {
                let before = ids.len();
                for e in s.elements() {
                    if e.element.parts().iter().any(|p| ids.contains(p)) {
                        ids.insert(e.id);
                    }
                }
                if ids.len() == before {
                    break;
                }
            }
            let mut doomed: BTreeSet<ConstraintId> = picked.constraints.iter().copied().collect();
            for c in s.constraints() {
                if c.constraint.elements().iter().any(|e| ids.contains(e)) {
                    doomed.insert(c.id);
                }
            }
            for id in &doomed {
                s.remove_constraint(*id)?;
            }
            for id in ids.iter().rev() {
                s.remove_element(*id)?;
            }
            Ok(doomed.len() + ids.len())
        });
        if let Some(n) = removed {
            self.picked = Picked::default();
            self.status = Status::Done(Msg::ElementsDeleted, vec![n.to_string()]);
        }
    }

    /// Turns the selected elements into construction geometry, or back into geometry of the
    /// profile when every one of them is construction.
    pub fn toggle_construction(&mut self) {
        let ids = self.picked.elements.clone();
        if ids.is_empty() {
            self.status = Status::Problem(Msg::SelectFirst, Vec::new());
            return;
        }
        let name = Msg::ToggleConstruction.tr(self.lang);
        let all_construction = ids.iter().all(|id| {
            self.sketch
                .elements()
                .iter()
                .any(|e| e.id == *id && e.construction)
        });
        let _ = self.edit(name, |s, _| {
            for id in &ids {
                s.set_construction(*id, !all_construction)?;
            }
            Ok(())
        });
    }

    // ---------------------------------------------------------------------------------------
    // Dragging
    // ---------------------------------------------------------------------------------------

    /// Starts to drag what is under the pixel (it becomes the selection when it is not part of
    /// it). The answer is false when there is nothing there.
    pub fn begin_drag(&mut self, px: Px) -> bool {
        let Some(id) = self.hit(px) else {
            return false;
        };
        if !self.picked.elements.contains(&id) {
            self.picked = Picked {
                elements: vec![id],
                constraints: Vec::new(),
            };
        }
        let mut ids: Vec<ElementId> = Vec::new();
        for picked in self.picked.elements.clone() {
            let parts = match self.sketch.element(picked) {
                Some(Element::Point { .. }) => vec![picked],
                Some(Element::Line { a, b }) => vec![*a, *b],
                Some(Element::Circle { center, .. }) => vec![*center],
                Some(Element::Arc { center, start, end }) => vec![*center, *start, *end],
                Some(Element::Ellipse {
                    center, axis_end, ..
                }) => vec![*center, *axis_end],
                Some(Element::Spline { controls }) => controls.to_vec(),
                None => Vec::new(),
            };
            for p in parts {
                if !ids.contains(&p) {
                    ids.push(p);
                }
            }
        }
        let targets: Vec<(ElementId, Mm)> = ids
            .into_iter()
            .filter_map(|p| self.position(p).map(|at| (p, at)))
            .collect();
        if targets.is_empty() {
            return false;
        }
        self.drag = Some(Drag {
            before: self.sketch.clone(),
            targets,
            start: self.view.to_mm(px),
            over: None,
            dropped: None,
        });
        true
    }

    /// Moves what is dragged to the pixel. The solver runs at each move (when the settings say so)
    /// with the dragged points held at the pointer, so what is tied to them follows and what
    /// cannot move stays: a drag that no solution allows leaves the sketch where it was.
    pub fn drag_to(&mut self, px: Px) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        let skip: Vec<ElementId> = drag.targets.iter().map(|t| t.0).collect();
        let snap = self.snap_skipping(px, &skip);
        let mut delta = {
            let here = self.view.to_mm(px);
            (here.0 - drag.start.0, here.1 - drag.start.1)
        };
        let mut over = None;
        if let (SnapKind::Point(other), [(_, first)]) = (snap.kind, drag.targets.as_slice()) {
            delta = (snap.at.0 - first.0, snap.at.1 - first.1);
            over = Some(other);
        } else if self.grid_snap && drag.targets.len() == 1 {
            let first = drag.targets[0].1;
            let g = self.ui.grid;
            let target = (
                ((first.0 + delta.0) / g).round() * g,
                ((first.1 + delta.1) / g).round() * g,
            );
            delta = (target.0 - first.0, target.1 - first.1);
        }
        if let Some(d) = self.drag.as_mut() {
            d.over = over;
            d.dropped = Some(delta);
        }
        if self.ui.live_drag {
            self.solve_held(&drag.targets, delta);
        }
    }

    /// Everything that is dragged is held at the pointer; when the constraints between the dragged
    /// points forbid it (the two ends of a horizontal line cannot both be held), only the first
    /// one is held and the others follow where the constraints put them.
    fn solve_held(&mut self, targets: &[(ElementId, Mm)], delta: Mm) {
        if !self.solve_drag(targets, delta) && targets.len() > 1 {
            self.solve_drag(&targets[..1], delta);
        }
    }

    /// Solves the sketch with the given points held at their start moved by `delta`, and keeps
    /// the solution. False when there is none (the sketch is not changed).
    fn solve_drag(&mut self, held: &[(ElementId, Mm)], delta: Mm) -> bool {
        let mut trial = self.sketch.clone();
        for (id, at) in held {
            let (Ok(x), Ok(y)) = (to_len(at.0 + delta.0), to_len(at.1 + delta.1)) else {
                return false;
            };
            if trial
                .add_constraint(Constraint::Fixed { point: *id, x, y })
                .is_err()
            {
                return false;
            }
        }
        if !matches!(trial.solve(&self.solver), Ok(Outcome::Solved { .. })) {
            return false;
        }
        for entry in trial.elements() {
            match entry.element {
                Element::Point { x, y } => self.sketch.set_point_exact(entry.id, x, y),
                Element::Circle { radius, .. } => self.sketch.set_radius_exact(entry.id, radius),
                _ => {}
            }
        }
        true
    }

    /// Ends the drag: a point dropped on another point is made coincident with it, and the whole
    /// drag is one step of the history.
    pub fn end_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if let (false, Some(delta)) = (self.ui.live_drag, drag.dropped) {
            self.solve_held(&drag.targets, delta);
        }
        if let (Some(over), [(point, _)]) = (drag.over, drag.targets.as_slice()) {
            if self.position(*point) == self.position(over) {
                let _ = self
                    .sketch
                    .add_constraint(Constraint::Coincident(*point, over));
            }
        }
        self.evaluate(true);
        if self.sketch != drag.before {
            self.dirty = true;
            let name = Msg::HistMove.tr(self.lang);
            self.history.record(name, drag.before);
            self.status = Status::Done(Msg::ElementMoved, Vec::new());
        }
    }

    /// Whether a drag is going on.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    // ---------------------------------------------------------------------------------------
    // History
    // ---------------------------------------------------------------------------------------

    /// Whether there is a change to go back to.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Whether there is a change to take forward again.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Goes back one change.
    pub fn undo(&mut self) {
        self.finish_chain();
        self.pending.clear();
        match self.history.undo(self.sketch.clone()) {
            Some((name, previous)) => self.restore(previous, Msg::Undone, name),
            None => self.status = Status::Done(Msg::NothingToUndo, Vec::new()),
        }
    }

    /// Goes forward one change that was undone.
    pub fn redo(&mut self) {
        match self.history.redo(self.sketch.clone()) {
            Some((name, next)) => self.restore(next, Msg::Redone, name),
            None => self.status = Status::Done(Msg::NothingToRedo, Vec::new()),
        }
    }

    fn restore(&mut self, sketch: Sketch, message: Msg, name: String) {
        self.sketch = sketch;
        self.name_input = self.sketch.name().to_string();
        self.dirty = true;
        self.picked
            .elements
            .retain(|id| self.sketch.element(*id).is_some());
        self.picked
            .constraints
            .retain(|id| self.sketch.constraint(*id).is_some());
        self.status = Status::Done(message, vec![name]);
        // the sketch that comes back may hold values from before a variable changed
        let restored = self.sketch.clone();
        if let Err(e) = self
            .sketch
            .resolve_dimensions(&self.variables, &self.library)
        {
            self.sketch = restored;
            self.status = Status::Error(e);
        }
        self.evaluate(false);
    }

    // ---------------------------------------------------------------------------------------
    // Files
    // ---------------------------------------------------------------------------------------

    /// Opens a sketch file. The answer is false (and the status says why) when it could not be
    /// read; the sketch that was open stays as it was.
    pub fn open_file(&mut self, path: &Path) -> bool {
        match file::read_file(path, &self.solver) {
            Ok(sketch) => {
                self.sketch = sketch;
                self.name_input = self.sketch.name().to_string();
                self.reset_session();
                self.path = Some(path.to_path_buf());
                self.from_encrypted = false;
                self.outside.remember(path);
                self.evaluate(false);
                self.fit();
                self.status = Status::Done(Msg::Opened, vec![file_name(path)]);
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// Takes a sketch of the project to edit. It has no file until it is saved to one.
    pub fn load_from_project(&mut self, sketch: Sketch) {
        self.sketch = sketch;
        self.name_input = self.sketch.name().to_string();
        self.reset_session();
        self.path = None;
        // the caller says where it came from
        self.from_encrypted = false;
        self.evaluate(false);
        self.fit();
        self.status = Status::Ready;
    }

    /// The text a save of the sketch would write now: what a recovery copy holds.
    pub fn recovery_text(&self) -> String {
        file::to_text(&self.sketch)
    }

    /// Takes the work of a recovery copy of the sketch of `path` (none: one without a file of its
    /// own). It is not saved: the file stays as it is until the person saves. False, and the
    /// status says why, when the copy cannot be read; the sketch stays as it was.
    pub fn recover(&mut self, bytes: &[u8], path: Option<&Path>) -> bool {
        let read = std::str::from_utf8(bytes)
            .map_err(|_| CadError::SketchFile("the file is not text".into()))
            .and_then(file::from_text)
            .and_then(|sketch| sketch.check_limits(&self.solver).map(|()| sketch));
        match read {
            Ok(sketch) => {
                self.load_from_project(sketch);
                if let Some(path) = path {
                    self.outside.remember(path);
                    self.path = Some(path.to_path_buf());
                }
                self.dirty = true;
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// The sketch to keep in the project, under the name typed for it. The answer is `None`
    /// (and the status says why) when the name is not valid.
    pub fn sketch_for_project(&mut self) -> Option<Sketch> {
        let name = self.name_input.trim().to_string();
        if !name.is_empty() && name != self.sketch.name() {
            self.edit("Name", |s, _| s.set_name(&name))?;
        }
        self.name_input = self.sketch.name().to_string();
        Some(self.sketch.clone())
    }

    /// Says in the status bar that the sketch was kept in the project.
    pub fn mark_kept(&mut self) {
        self.dirty = false;
        self.status = Status::Done(Msg::SketchKept, vec![self.sketch.name().to_string()]);
    }

    /// Writes the sketch to `path`, atomically, keeping the copies of the settings.
    pub fn save_to(&mut self, path: &Path) -> bool {
        // a sketch that another program saved is not written over without a second order to save
        if self.outside.refuse(path) {
            self.status = Status::Problem(Msg::ChangedOutside, vec![file_name(path)]);
            return false;
        }
        match file::write_file(path, &self.sketch, self.library.backups) {
            Ok(()) => {
                self.outside.remember(path);
                self.path = Some(path.to_path_buf());
                self.dirty = false;
                self.status = Status::Done(Msg::Saved, vec![file_name(path)]);
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// Writes the sketch to the file it came from. False when it has none yet.
    pub fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.save_to(&path),
            None => false,
        }
    }

    // ---------------------------------------------------------------------------------------
    // The drawing
    // ---------------------------------------------------------------------------------------

    fn stroke_of(&self, entry_id: ElementId, construction: bool) -> Stroke {
        if self.picked.elements.contains(&entry_id) {
            return Stroke::Selected;
        }
        for row in &self.picked.constraints {
            if let Some(c) = self.sketch.constraint(*row) {
                if c.constraint.elements().contains(&entry_id) {
                    return Stroke::Related;
                }
            }
        }
        for c in self.sketch.constraints() {
            let mark = if self.report.conflicting.contains(&c.id) {
                Stroke::Conflict
            } else if self.report.redundant.contains(&c.id) {
                Stroke::Redundant
            } else {
                continue;
            };
            if c.constraint.elements().contains(&entry_id) {
                return mark;
            }
        }
        if construction {
            Stroke::Construction
        } else {
            Stroke::Normal
        }
    }

    fn grid_prims(&self, out: &mut Vec<Prim>) {
        let (w, h) = self.view.size;
        let mut step = self.ui.grid;
        let mut guard = 0;
        while step * self.view.scale < self.ui.min_grid_px && guard < 12 {
            step *= 10.0;
            guard += 1;
        }
        let low = self.view.to_mm((0.0, h));
        let high = self.view.to_mm((w, 0.0));
        let first_x = (low.0 / step).floor() as i64;
        let last_x = (high.0 / step).ceil() as i64;
        let first_y = (low.1 / step).floor() as i64;
        let last_y = (high.1 / step).ceil() as i64;
        if (last_x - first_x) > 600 || (last_y - first_y) > 600 {
            return;
        }
        let major = i64::from(self.ui.major_every);
        for k in first_x..=last_x {
            let x = self.view.to_px((k as f64 * step, 0.0)).0;
            let stroke = if k == 0 {
                Stroke::Axis
            } else if k % major == 0 {
                Stroke::GridMajor
            } else {
                Stroke::GridMinor
            };
            out.push(Prim::Segment {
                a: (x, 0.0),
                b: (x, h),
                stroke,
            });
        }
        for k in first_y..=last_y {
            let y = self.view.to_px((0.0, k as f64 * step)).1;
            let stroke = if k == 0 {
                Stroke::Axis
            } else if k % major == 0 {
                Stroke::GridMajor
            } else {
                Stroke::GridMinor
            };
            out.push(Prim::Segment {
                a: (0.0, y),
                b: (w, y),
                stroke,
            });
        }
    }

    fn shape_prims(&self, out: &mut Vec<Prim>) {
        let segments = self.ui.arc_segments;
        let to_px = |points: Vec<Mm>| -> Vec<Px> {
            points.into_iter().map(|p| self.view.to_px(p)).collect()
        };
        // lines, circles and arcs first, so that the points are drawn over them
        for entry in self.sketch.elements() {
            let stroke = self.stroke_of(entry.id, entry.construction);
            match entry.element {
                Element::Point { .. } => {}
                Element::Line { a, b } => {
                    if let (Some(a), Some(b)) = (self.px(a), self.px(b)) {
                        out.push(Prim::Segment { a, b, stroke });
                    }
                }
                Element::Circle { center, radius } => {
                    if let Some(c) = self.position(center) {
                        out.push(Prim::Polyline {
                            points: to_px(circle_points(c, mm_of(radius), segments)),
                            stroke,
                        });
                    }
                }
                Element::Arc { center, start, end } => {
                    if let (Some(c), Some(s), Some(e)) = (
                        self.position(center),
                        self.position(start),
                        self.position(end),
                    ) {
                        out.push(Prim::Polyline {
                            points: to_px(arc_points(c, s, e, segments)),
                            stroke,
                        });
                    }
                }
                Element::Ellipse { .. } | Element::Spline { .. } => {
                    if let Some((mut points, closed)) = self.curve_points(entry.id) {
                        if closed {
                            if let Some(first) = points.first().copied() {
                                points.push(first);
                            }
                        }
                        out.push(Prim::Polyline {
                            points: to_px(points),
                            stroke,
                        });
                    }
                }
            }
        }
        for entry in self.sketch.elements() {
            if let Element::Point { .. } = entry.element {
                if let Some(at) = self.px(entry.id) {
                    out.push(Prim::Dot {
                        at,
                        stroke: self.stroke_of(entry.id, false),
                    });
                }
            }
        }
    }

    /// The middle of an element in the sketch, for the signs and the dimensions beside it.
    fn middle(&self, id: ElementId) -> Option<Mm> {
        match self.sketch.element(id)? {
            Element::Point { x, y } => Some((mm_of(*x), mm_of(*y))),
            Element::Line { a, b } => {
                let (a, b) = (self.position(*a)?, self.position(*b)?);
                Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
            }
            Element::Circle { center, .. }
            | Element::Arc { center, .. }
            | Element::Ellipse { center, .. } => self.position(*center),
            Element::Spline { controls } => {
                let (a, b) = (self.position(controls[1])?, self.position(controls[2])?);
                Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
            }
        }
    }

    fn label_prims(&self, out: &mut Vec<Prim>) {
        let off = self.ui.label_offset;
        for entry in self.sketch.constraints() {
            if !entry.enabled {
                continue;
            }
            let shown = self.shown_constraint(entry);
            let c = &shown;
            let stroke = if self.report.conflicting.contains(&entry.id) {
                Stroke::Conflict
            } else if self.report.redundant.contains(&entry.id) {
                Stroke::Redundant
            } else if self.picked.constraints.contains(&entry.id) {
                Stroke::Selected
            } else {
                Stroke::Dimension
            };
            if let Some(sign) = marker_of(c) {
                let on = c.elements().into_iter().find_map(|e| self.middle(e));
                if let Some(m) = on {
                    let at = self.view.to_px(m);
                    out.push(Prim::Text {
                        at: (at.0 + off * 0.6, at.1 - off * 0.6),
                        text: sign.to_owned(),
                        stroke: if stroke == Stroke::Dimension {
                            Stroke::Marker
                        } else {
                            stroke
                        },
                    });
                }
                continue;
            }
            let Some((value, _)) = SketchEditor::dimension_texts(c) else {
                continue;
            };
            let prefix = match c {
                Constraint::DistanceX { .. } => "dx ",
                Constraint::DistanceY { .. } => "dy ",
                Constraint::Radius { .. } => "R ",
                Constraint::Diameter { .. } => "D ",
                _ => "",
            };
            let suffix = if matches!(
                c,
                Constraint::AngleBetween { .. } | Constraint::LineAngle { .. }
            ) {
                "\u{b0}"
            } else {
                ""
            };
            let name = match c {
                Constraint::Distance { dim, .. }
                | Constraint::DistanceX { dim, .. }
                | Constraint::DistanceY { dim, .. }
                | Constraint::LineLength { dim, .. }
                | Constraint::PointLineDistance { dim, .. }
                | Constraint::SemiAxis { dim, .. }
                | Constraint::Radius { dim, .. }
                | Constraint::Diameter { dim, .. } => dim.expr.clone(),
                Constraint::AngleBetween { dim, .. } | Constraint::LineAngle { dim, .. } => {
                    dim.expr.clone()
                }
                _ => None,
            };
            let text = match name {
                Some(expr) => format!("{prefix}{value}{suffix} ({expr})"),
                None => format!("{prefix}{value}{suffix}"),
            };
            // a reference is written in brackets, as on a drawing
            let text = if entry.reference {
                format!("({text})")
            } else {
                text
            };
            match c {
                Constraint::Distance { a, b, .. }
                | Constraint::DistanceX { a, b, .. }
                | Constraint::DistanceY { a, b, .. } => {
                    if let (Some(pa), Some(pb)) = (self.px(*a), self.px(*b)) {
                        let (pa, pb) = shifted(pa, pb, off);
                        out.push(Prim::Segment {
                            a: pa,
                            b: pb,
                            stroke,
                        });
                        out.push(Prim::Text {
                            at: ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0),
                            text,
                            stroke,
                        });
                    }
                }
                Constraint::LineLength { line, .. } => {
                    if let Some(Element::Line { a, b }) = self.sketch.element(*line) {
                        if let (Some(pa), Some(pb)) = (self.px(*a), self.px(*b)) {
                            let (pa, pb) = shifted(pa, pb, off);
                            out.push(Prim::Segment {
                                a: pa,
                                b: pb,
                                stroke,
                            });
                            out.push(Prim::Text {
                                at: ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0),
                                text,
                                stroke,
                            });
                        }
                    }
                }
                _ => {
                    if let Some(m) = c.elements().first().and_then(|e| self.middle(*e)) {
                        let at = self.view.to_px(m);
                        out.push(Prim::Text {
                            at: (at.0, at.1 - off),
                            text,
                            stroke,
                        });
                    }
                }
            }
        }
    }

    fn preview_prims(&self, out: &mut Vec<Prim>) {
        if let Some(snap) = &self.hover {
            let at = self.view.to_px(snap.at);
            if !matches!(snap.kind, SnapKind::Free) {
                out.push(Prim::Ring {
                    at,
                    stroke: Stroke::Preview,
                });
            }
        }
        let (Some(cursor), false) = (self.cursor, self.pending.is_empty()) else {
            return;
        };
        let here = self.view.to_px(cursor);
        let first = self
            .pending
            .first()
            .and_then(|a| self.anchor_position(a))
            .map(|p| self.view.to_px(p));
        let Some(first) = first else {
            return;
        };
        match self.tool {
            Tool::Line | Tool::Polyline | Tool::Tangent => out.push(Prim::Segment {
                a: first,
                b: here,
                stroke: Stroke::Preview,
            }),
            Tool::Rectangle => {
                let corners = [first, (here.0, first.1), here, (first.0, here.1), first];
                out.push(Prim::Polyline {
                    points: corners.to_vec(),
                    stroke: Stroke::Preview,
                });
            }
            Tool::Circle => {
                let c = self.view.to_mm(first);
                let r = dist(c, cursor);
                out.push(Prim::Polyline {
                    points: circle_points(c, r, self.ui.arc_segments)
                        .into_iter()
                        .map(|p| self.view.to_px(p))
                        .collect(),
                    stroke: Stroke::Preview,
                });
            }
            Tool::Arc => {
                let c = self.view.to_mm(first);
                match self.pending.get(1).and_then(|a| self.anchor_position(a)) {
                    None => out.push(Prim::Segment {
                        a: first,
                        b: here,
                        stroke: Stroke::Preview,
                    }),
                    Some(s) => {
                        let r = dist(c, s);
                        let reach = dist(c, cursor);
                        if reach > 0.0 {
                            let e = (
                                c.0 + (cursor.0 - c.0) * r / reach,
                                c.1 + (cursor.1 - c.1) * r / reach,
                            );
                            out.push(Prim::Polyline {
                                points: arc_points(c, s, e, self.ui.arc_segments)
                                    .into_iter()
                                    .map(|p| self.view.to_px(p))
                                    .collect(),
                                stroke: Stroke::Preview,
                            });
                        }
                    }
                }
            }
            Tool::Ellipse => match self.pending.get(1).and_then(|a| self.anchor_position(a)) {
                None => out.push(Prim::Segment {
                    a: first,
                    b: here,
                    stroke: Stroke::Preview,
                }),
                Some(e) => {
                    let c = self.view.to_mm(first);
                    let minor = off_axis(c, e, cursor);
                    out.push(Prim::Polyline {
                        points: ellipse_points(c, e, minor, self.ui.arc_segments as usize)
                            .into_iter()
                            .map(|p| self.view.to_px(p))
                            .collect(),
                        stroke: Stroke::Preview,
                    });
                }
            },
            Tool::Spline => out.push(Prim::Polyline {
                points: self
                    .pending
                    .iter()
                    .filter_map(|a| self.anchor_position(a))
                    .chain([cursor])
                    .map(|p| self.view.to_px(p))
                    .collect(),
                stroke: Stroke::Preview,
            }),
            Tool::Point | Tool::Select => {}
        }
    }

    /// Everything the canvas draws, back to front: the grid and the axes, the geometry, the signs
    /// and dimensions of the constraints and what is being drawn.
    pub fn scene(&self) -> Vec<Prim> {
        let mut out = Vec::new();
        self.grid_prims(&mut out);
        self.shape_prims(&mut out);
        self.label_prims(&mut out);
        self.preview_prims(&mut out);
        out
    }
}

/// The distance of `p` from the line through `c` and `e`: the second semi-axis of an ellipse.
fn off_axis(c: Mm, e: Mm, p: Mm) -> f64 {
    let length = dist(c, e);
    if length <= 0.0 {
        return 0.0;
    }
    ((e.0 - c.0) * (p.1 - c.1) - (e.1 - c.1) * (p.0 - c.0)).abs() / length
}

/// A segment moved sideways by `off` pixels (to the left of its direction).
fn shifted(a: Px, b: Px, off: f64) -> (Px, Px) {
    let (dx, dy): (f64, f64) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.0 {
        return (a, b);
    }
    let (nx, ny) = (dy / len * off, -dx / len * off);
    ((a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

// -------------------------------------------------------------------------------------------
// Pieces of the transactions
// -------------------------------------------------------------------------------------------

/// The point an anchor stands for, added to the sketch when it is new.
fn materialize(s: &mut Sketch, anchor: &Anchor) -> Result<ElementId, CadError> {
    match *anchor {
        Anchor::Existing(id) => Ok(id),
        Anchor::New { x, y, on } => {
            let id = s.add_point(x, y)?;
            if let Some(object) = on {
                s.add_constraint(Constraint::PointOnObject { point: id, object })?;
            }
            Ok(id)
        }
    }
}

fn anchor_lengths(s: &Sketch, anchor: &Anchor) -> Result<(Length, Length), CadError> {
    match *anchor {
        Anchor::Existing(id) => s.point(id),
        Anchor::New { x, y, .. } => Ok((x, y)),
    }
}

/// Ties a point of a new shape to what its corner was clicked on.
fn link(s: &mut Sketch, point: ElementId, anchor: &Anchor) -> Result<(), CadError> {
    match *anchor {
        Anchor::Existing(other) => {
            s.add_constraint(Constraint::Coincident(point, other))?;
        }
        Anchor::New {
            on: Some(object), ..
        } => {
            s.add_constraint(Constraint::PointOnObject { point, object })?;
        }
        Anchor::New { on: None, .. } => {}
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

/// Whether the line from `a` to `b` is within `tolerance` degrees of an axis.
fn near_axis(a: Mm, b: Mm, tolerance: f64) -> Option<Axis> {
    let (dx, dy): (f64, f64) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    let angle = dy.atan2(dx).to_degrees();
    if angle <= tolerance {
        Some(Axis::Horizontal)
    } else if angle >= 90.0 - tolerance {
        Some(Axis::Vertical)
    } else {
        None
    }
}

/// Adds the constraint that a new line close to horizontal or vertical asks for, unless it makes
/// the sketch unsolvable.
fn auto_constrain(s: &mut Sketch, ctx: &Ctx, line: ElementId, a: Mm, b: Mm) {
    let constraint = match near_axis(a, b, ctx.ui.auto_tolerance) {
        Some(Axis::Horizontal) => Constraint::Horizontal(line),
        Some(Axis::Vertical) => Constraint::Vertical(line),
        None => return,
    };
    let mut trial = s.clone();
    if trial.add_constraint(constraint.clone()).is_err() {
        return;
    }
    if matches!(trial.solve(ctx.solver), Ok(Outcome::Solved { .. })) {
        s.add_constraint(constraint).ok();
    }
}

/// Gives a dimension the value, variable or formula typed: a bare number is a length in the unit
/// of the settings (degrees for an angle) and stays a plain value; anything else is a formula
/// over the variables and the constants and is kept with the dimension.
fn apply_text(s: &mut Sketch, ctx: &Ctx, id: ConstraintId, text: &str) -> Result<(), CadError> {
    let angle = matches!(
        s.constraint(id).map(|c| &c.constraint),
        Some(Constraint::AngleBetween { .. } | Constraint::LineAngle { .. })
    );
    let numeric = !text.chars().any(char::is_alphabetic);
    let expr = if numeric {
        let number = text.replace(',', ".");
        if angle {
            format!("{number} deg")
        } else {
            format!("{number} {}", ctx.library.unit.suffix())
        }
    } else {
        text.to_owned()
    };
    s.set_dimension_expr(id, Some(&expr))?;
    s.resolve_dimensions(ctx.variables, ctx.library)?;
    if numeric {
        s.set_dimension_expr(id, None)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> SketchEditor {
        let mut e = SketchEditor::with_defaults(Lang::En);
        e.set_canvas((800.0, 600.0));
        e
    }

    /// The pixel of a point of the sketch in millimetres.
    fn at(e: &SketchEditor, x: f64, y: f64) -> Px {
        e.view.to_px((x, y))
    }

    fn click(e: &mut SketchEditor, x: f64, y: f64) {
        let p = at(e, x, y);
        e.pointer_move(p);
        e.place(p);
    }

    fn mm(v: f64) -> Length {
        to_len(v).unwrap()
    }

    fn point(e: &SketchEditor, id: u32) -> (Length, Length) {
        e.sketch.point(ElementId(id)).unwrap()
    }

    fn ids(e: &SketchEditor) -> usize {
        e.sketch.elements().len()
    }

    /// A rectangle from (0, 0) to (40, 25) drawn with the tool.
    fn rectangle(e: &mut SketchEditor) {
        e.set_tool(Tool::Rectangle);
        click(e, 0.0, 0.0);
        click(e, 40.0, 25.0);
        e.set_tool(Tool::Select);
    }

    fn pick(e: &mut SketchEditor, list: &[u32]) {
        e.picked = Picked {
            elements: list.iter().map(|n| ElementId(*n)).collect(),
            constraints: Vec::new(),
        };
    }

    #[test]
    fn the_tools_of_the_ellipse_the_spline_and_the_tangent_draw_with_clicks() {
        let mut e = SketchEditor::with_defaults(Lang::En);
        e.set_canvas((800.0, 600.0));
        let click = |e: &mut SketchEditor, x: f64, y: f64| {
            let px = e.view.to_px((x, y));
            e.place(px);
        };
        let count = |e: &SketchEditor, kind: Kind| {
            e.sketch
                .elements()
                .iter()
                .filter(|entry| e.kind_of(entry.id) == Some(kind))
                .count()
        };
        e.set_tool(Tool::Ellipse);
        for (x, y) in [(0.0, 0.0), (20.0, 0.0), (0.0, 10.0)] {
            click(&mut e, x, y);
        }
        assert_eq!(count(&e, Kind::Ellipse), 1);
        e.set_tool(Tool::Tangent);
        click(&mut e, 40.0, 0.0);
        click(&mut e, 0.0, 10.0);
        assert_eq!(count(&e, Kind::Line), 1);
        e.set_tool(Tool::Spline);
        for (x, y) in [(-60.0, -40.0), (-50.0, -20.0), (-30.0, -20.0)] {
            click(&mut e, x, y);
        }
        e.finish();
        assert_eq!(count(&e, Kind::Spline), 0);
        for (x, y) in [
            (-60.0, -40.0),
            (-50.0, -20.0),
            (-30.0, -20.0),
            (-20.0, -40.0),
        ] {
            click(&mut e, x, y);
        }
        // a click back on the first point closes the curve: four spans
        click(&mut e, -60.0, -40.0);
        assert_eq!(count(&e, Kind::Spline), 4);
        assert!(!e.is_drawing());
        // a tangent from a point to a span of the spline: the first span runs from the first
        // to the second third of the control polygon
        e.set_tool(Tool::Tangent);
        click(&mut e, -60.0, -20.0);
        let on = e
            .sketch
            .elements()
            .iter()
            .find_map(|entry| match &entry.element {
                Element::Spline { controls } => {
                    Some(controls.map(|id| match e.sketch.element(id) {
                        Some(Element::Point { x, y }) => {
                            (x.get() as f64 / 1.0e6, y.get() as f64 / 1.0e6)
                        }
                        _ => (0.0, 0.0),
                    }))
                }
                _ => None,
            })
            .map(|c| crate::sketch::curve::spline_at(&c, 0.5))
            .unwrap();
        click(&mut e, on.0, on.1);
        assert_eq!(count(&e, Kind::Line), 2);
    }

    #[test]
    fn the_settings_come_from_the_shipped_file_and_a_user_file_changes_its_keys() {
        let s = SketchUiSettings::defaults();
        assert_eq!(s.grid, 1.0);
        assert!(s.grid_snap && s.auto_constraints && s.live_drag);
        assert_eq!(
            (s.snap_radius, s.pick_radius, s.auto_tolerance),
            (10.0, 8.0, 3.0)
        );
        assert_eq!((s.scale, s.scale_min, s.scale_max), (8.0, 0.5, 400.0));
        assert_eq!((s.arc_segments, s.major_every, s.undo_depth), (48, 10, 100));
        assert_eq!(SketchUiSettings::with_user_config("").unwrap(), s);
        let both = format!(
            "{}\n{}\n{}",
            crate::config::DEFAULT_CONFIG,
            crate::uiconfig::default_file(),
            crate::sketch::settings::default_file()
        );
        assert_eq!(SketchUiSettings::with_user_config(&both).unwrap(), s);
        let own =
            SketchUiSettings::with_user_config("[sketch_ui]\ngrid = 2.5\ngrid_snap = 0\n").unwrap();
        assert_eq!(own.grid, 2.5);
        assert!(!own.grid_snap);
        assert_eq!(own.snap_radius, 10.0);
        // the keys of the solver are still read by their own part
        assert_eq!(
            SketchSettings::with_user_config(&both).unwrap(),
            SketchSettings::defaults()
        );
    }

    #[test]
    fn values_outside_their_range_are_refused() {
        for text in [
            "[sketch_ui]\ngrid = 0\n",
            "[sketch_ui]\ngrid_snap = 2\n",
            "[sketch_ui]\nsnap_radius = 500\n",
            "[sketch_ui]\nauto_tolerance = 60\n",
            "[sketch_ui]\nscale_min = 500\n",
            "[sketch_ui]\nscale = 5000\n",
            "[sketch_ui]\narc_segments = 3\n",
            "[sketch_ui]\nmajor_every = one\n",
        ] {
            let error = SketchUiSettings::with_user_config(text).unwrap_err();
            assert_eq!(error.code(), "PHOENIX-CAD-011", "{text:?}: {error}");
        }
    }

    #[test]
    fn the_canvas_maps_pixels_to_the_sketch_and_back() {
        let v = View2::new(10.0, (800.0, 600.0));
        assert_eq!(v.to_px((0.0, 0.0)), (400.0, 300.0));
        assert_eq!(v.to_px((5.0, 2.0)), (450.0, 280.0));
        assert_eq!(v.to_mm((450.0, 280.0)), (5.0, 2.0));
        let w = View2 {
            center: (10.0, -4.0),
            ..v
        };
        assert_eq!(w.to_px((10.0, -4.0)), (400.0, 300.0));
        let back = w.to_mm(w.to_px((1.5, 2.5)));
        assert!((back.0 - 1.5).abs() < 1e-12 && (back.1 - 2.5).abs() < 1e-12);
    }

    #[test]
    fn the_wheel_zooms_around_the_pointer_and_stays_in_its_limits() {
        let mut e = editor();
        let p = (600.0, 200.0);
        let before = e.view.to_mm(p);
        e.wheel(p, 400.0);
        assert!(e.view.scale > 8.0);
        let after = e.view.to_mm(p);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
        e.wheel(p, 1e9);
        assert_eq!(e.view.scale, 400.0);
        e.wheel(p, -1e9);
        assert_eq!(e.view.scale, 0.5);
        let mut e = editor();
        e.pan(80.0, -40.0);
        assert_eq!(e.view.center, (-10.0, -5.0));
    }

    #[test]
    fn a_click_lands_on_the_grid_unless_the_grid_is_off() {
        let mut e = editor();
        let snap = e.snap_at(at(&e, 3.4, 7.6));
        assert_eq!(snap.kind, SnapKind::Grid);
        assert_eq!(snap.at, (3.0, 8.0));
        e.grid_snap = false;
        let snap = e.snap_at(at(&e, 3.4, 7.6));
        assert_eq!(snap.kind, SnapKind::Free);
        assert!((snap.at.0 - 3.4).abs() < 1e-9 && (snap.at.1 - 7.6).abs() < 1e-9);
    }

    #[test]
    fn a_click_lands_on_a_point_and_then_on_a_line_before_the_grid() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 20.0, 0.0);
        // one pixel is 0.125 mm at 8 px/mm: a click 0.3 mm from the end is inside 10 px
        let near = e.snap_at(at(&e, 20.3, 0.2));
        assert_eq!(near.kind, SnapKind::Point(ElementId(2)));
        assert_eq!(near.at, (20.0, 0.0));
        let along = e.snap_at(at(&e, 10.0, 0.4));
        assert_eq!(along.kind, SnapKind::Object(ElementId(3)));
        assert!((along.at.0 - 10.0).abs() < 1e-9 && along.at.1 == 0.0);
        let far = e.snap_at(at(&e, 10.0, 5.0));
        assert_eq!(far.kind, SnapKind::Grid);
        assert_eq!(far.at, (10.0, 5.0));
    }

    #[test]
    fn a_point_clicked_on_a_line_is_tied_to_it() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 20.0, 0.0);
        e.set_tool(Tool::Point);
        click(&mut e, 10.0, 0.4);
        assert_eq!(ids(&e), 4);
        let c = e.sketch.constraints().last().unwrap();
        assert_eq!(
            c.constraint,
            Constraint::PointOnObject {
                point: ElementId(4),
                object: ElementId(3)
            }
        );
        // the solver moved the point onto the line
        assert_eq!(point(&e, 4).1, Length::ZERO);
        click(&mut e, 0.0, 0.0);
        assert_eq!(
            e.status,
            Status::Problem(Msg::AlreadyAPoint, Vec::new()),
            "a click on a point adds nothing"
        );
    }

    #[test]
    fn a_line_is_two_clicks_and_one_step_of_the_history() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 3.0, 4.0);
        assert!(e.is_drawing());
        assert_eq!(ids(&e), 0);
        click(&mut e, 33.0, 24.0);
        assert!(!e.is_drawing());
        assert_eq!(ids(&e), 3);
        assert_eq!(point(&e, 1), (mm(3.0), mm(4.0)));
        assert_eq!(point(&e, 2), (mm(33.0), mm(24.0)));
        assert_eq!(
            e.sketch.constraints().len(),
            0,
            "30 by 20 is not near an axis"
        );
        assert_eq!(e.history.undo_names(), vec!["Line"]);
        assert!(e.dirty);
        e.undo();
        assert_eq!(ids(&e), 0);
        e.redo();
        assert_eq!(ids(&e), 3);
    }

    #[test]
    fn a_line_near_horizontal_or_vertical_is_made_so_and_the_window_says_it_first() {
        let mut e = editor();
        e.grid_snap = false;
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        e.pointer_move(at(&e, 20.0, 0.4));
        assert_eq!(e.proposal(), Some(Msg::HintHorizontal));
        e.pointer_move(at(&e, 20.0, 12.0));
        assert_eq!(e.proposal(), None);
        e.pointer_move(at(&e, 0.5, 20.0));
        assert_eq!(e.proposal(), Some(Msg::HintVertical));
        click(&mut e, 20.0, 0.4);
        assert_eq!(
            e.sketch.constraints()[0].constraint,
            Constraint::Horizontal(ElementId(3))
        );
        let (a, b) = (point(&e, 1), point(&e, 2));
        assert_eq!(a.1, b.1, "the ends are level after the solver");
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(
            e.report.dof,
            Some(3),
            "four coordinates less one constraint"
        );
        // with the proposal off nothing is added
        let mut e = editor();
        e.grid_snap = false;
        e.auto_constraints = false;
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        assert_eq!(e.proposal(), None);
        click(&mut e, 20.0, 0.4);
        assert!(e.sketch.constraints().is_empty());
    }

    #[test]
    fn a_line_shorter_than_the_least_is_not_drawn() {
        let mut e = editor();
        e.grid_snap = false;
        e.set_tool(Tool::Line);
        click(&mut e, 5.0, 5.0);
        let p = at(&e, 5.000_000_5, 5.0);
        e.place(p);
        assert_eq!(e.status, Status::Problem(Msg::TooShort, Vec::new()));
        assert_eq!(ids(&e), 0);
        assert!(e.is_drawing());
    }

    #[test]
    fn a_polyline_shares_its_corners_and_is_one_step_that_a_click_on_the_first_corner_closes() {
        let mut e = editor();
        e.set_tool(Tool::Polyline);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 30.0, 0.0);
        click(&mut e, 30.0, 20.0);
        assert_eq!(ids(&e), 5, "three points and two lines");
        assert!(e.is_drawing());
        click(&mut e, 0.0, 0.0);
        assert_eq!(ids(&e), 6, "the last line ends on the first point");
        assert!(!e.is_drawing(), "closing the shape ends it");
        assert_eq!(e.history.undo_names(), vec!["Polyline"]);
        let lines: Vec<&Element> = e
            .sketch
            .elements()
            .iter()
            .map(|x| &x.element)
            .filter(|x| matches!(x, Element::Line { .. }))
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[2],
            &Element::Line {
                a: ElementId(4),
                b: ElementId(1)
            }
        );
        // two of the three lines are horizontal or vertical
        assert_eq!(e.sketch.constraints().len(), 2);
        e.undo();
        assert_eq!(ids(&e), 0);
        // finish with the keyboard keeps what was drawn
        e.set_tool(Tool::Polyline);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 10.0);
        e.finish();
        assert!(!e.is_drawing());
        assert_eq!(ids(&e), 3);
        assert_eq!(e.history.undo_names(), vec!["Polyline"]);
    }

    #[test]
    fn a_rectangle_is_two_corners_with_four_degrees_of_freedom() {
        let mut e = editor();
        rectangle(&mut e);
        assert_eq!(ids(&e), 8);
        assert_eq!(e.sketch.constraints().len(), 4);
        assert_eq!(point(&e, 1), (mm(0.0), mm(0.0)));
        assert_eq!(point(&e, 3), (mm(40.0), mm(25.0)));
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(e.report.dof, Some(4));
        assert_eq!(e.report.tone(), Tone::Amber);
        assert_eq!(e.state_text(), "4 degrees of freedom left");
        // a corner clicked on a point that exists is tied to it
        e.set_tool(Tool::Rectangle);
        click(&mut e, 40.0, 25.0);
        click(&mut e, 60.0, 45.0);
        let last = e.sketch.constraints().last().unwrap();
        assert_eq!(
            last.constraint,
            Constraint::Coincident(ElementId(9), ElementId(3))
        );
    }

    #[test]
    fn a_circle_takes_its_radius_from_the_second_click() {
        let mut e = editor();
        e.set_tool(Tool::Circle);
        click(&mut e, 10.0, 10.0);
        e.pointer_move(at(&e, 13.0, 14.0));
        assert!(!e.scene().is_empty());
        click(&mut e, 13.0, 14.0);
        assert_eq!(ids(&e), 2);
        assert_eq!(
            e.sketch.element(ElementId(2)),
            Some(&Element::Circle {
                center: ElementId(1),
                radius: mm(5.0)
            })
        );
        assert_eq!(e.report.dof, Some(3), "a centre and a radius");
    }

    #[test]
    fn an_arc_ends_on_its_circle_in_the_direction_of_the_third_click() {
        let mut e = editor();
        e.set_tool(Tool::Arc);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 0.0);
        click(&mut e, 0.0, 30.0);
        assert_eq!(ids(&e), 4);
        assert_eq!(
            point(&e, 3),
            (mm(0.0), mm(10.0)),
            "30 mm up is brought to the radius of 10"
        );
        assert!(matches!(
            e.sketch.element(ElementId(4)),
            Some(Element::Arc { .. })
        ));
    }

    #[test]
    fn construction_mode_draws_construction_geometry_and_the_selection_toggles_it() {
        let mut e = editor();
        e.construction_mode = true;
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 10.0);
        assert!(e.sketch.elements()[2].construction);
        assert!(
            !e.sketch.elements()[0].construction,
            "points are not construction"
        );
        e.construction_mode = false;
        pick(&mut e, &[3]);
        e.toggle_construction();
        assert!(!e.sketch.elements()[2].construction);
        e.toggle_construction();
        assert!(e.sketch.elements()[2].construction);
        let strokes: Vec<Stroke> = e
            .scene()
            .iter()
            .filter_map(|p| match p {
                Prim::Segment { stroke, .. } => Some(*stroke),
                _ => None,
            })
            .collect();
        assert!(strokes.contains(&Stroke::Selected) || strokes.contains(&Stroke::Construction));
        e.toggle_construction();
        e.picked = Picked::default();
        e.toggle_construction();
        assert_eq!(e.status, Status::Problem(Msg::SelectFirst, Vec::new()));
    }

    #[test]
    fn a_click_picks_a_point_before_a_line_and_the_extend_key_adds_and_takes_away() {
        let mut e = editor();
        rectangle(&mut e);
        e.select_at(at(&e, 0.2, 0.1), false);
        assert_eq!(
            e.picked.elements,
            vec![ElementId(1)],
            "the corner, not the sides"
        );
        e.select_at(at(&e, 20.0, 0.1), true);
        assert_eq!(e.picked.elements, vec![ElementId(1), ElementId(5)]);
        e.select_at(at(&e, 0.0, 0.0), true);
        assert_eq!(e.picked.elements, vec![ElementId(5)]);
        e.select_at(at(&e, 20.0, 12.0), false);
        assert!(e.picked.is_empty());
        e.select_all();
        assert_eq!(e.picked.elements.len(), 8);
        e.select_constraint(ConstraintId(2), false);
        assert_eq!(e.picked.constraints, vec![ConstraintId(2)]);
        assert!(e.picked.elements.is_empty());
        e.select_element(ElementId(3), true);
        e.select_element(ElementId(3), true);
        assert_eq!(
            e.picked.elements.len(),
            0,
            "an extended pick of the same element takes it away"
        );
    }

    #[test]
    fn a_circle_is_picked_on_its_outline_and_an_arc_only_inside_its_sweep() {
        let mut e = editor();
        e.set_tool(Tool::Circle);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 0.0);
        e.set_tool(Tool::Arc);
        click(&mut e, 40.0, 0.0);
        click(&mut e, 50.0, 0.0);
        click(&mut e, 40.0, 10.0);
        e.set_tool(Tool::Select);
        e.select_at(at(&e, 0.0, 10.2), false);
        assert_eq!(e.picked.elements, vec![ElementId(2)]);
        e.select_at(at(&e, 0.0, 3.0), false);
        assert!(e.picked.is_empty(), "inside the circle is not on it");
        // the arc runs from the east to the north: its east and north are picked, its south is not
        e.select_at(at(&e, 50.0, 0.0), false);
        assert_eq!(e.picked.elements, vec![ElementId(4)], "the start point");
        let on = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
        e.select_at(at(&e, 40.0 + on, on), false);
        assert_eq!(e.picked.elements, vec![ElementId(6)]);
        e.select_at(at(&e, 40.0, -10.2), false);
        assert!(
            e.picked.is_empty(),
            "the south of the circle of the arc is not on the arc"
        );
    }

    #[test]
    fn the_constraints_offered_are_the_ones_the_selection_allows() {
        let mut e = editor();
        rectangle(&mut e);
        // two sides: ids of the lines are 5, 6, 7, 8
        pick(&mut e, &[5, 6]);
        let offered = e.available();
        assert!(offered.contains(&ConstraintTool::Parallel));
        assert!(offered.contains(&ConstraintTool::Perpendicular));
        assert!(offered.contains(&ConstraintTool::Equal));
        assert!(offered.contains(&ConstraintTool::Horizontal));
        assert!(!offered.contains(&ConstraintTool::Tangent));
        assert!(!offered.contains(&ConstraintTool::Coincident));
        pick(&mut e, &[1, 3]);
        let offered = e.available();
        assert!(offered.contains(&ConstraintTool::Coincident));
        assert!(offered.contains(&ConstraintTool::Horizontal));
        assert!(offered.contains(&ConstraintTool::Vertical));
        assert!(offered.contains(&ConstraintTool::Fixed));
        assert!(!offered.contains(&ConstraintTool::Parallel));
        pick(&mut e, &[1, 5]);
        let offered = e.available();
        assert!(offered.contains(&ConstraintTool::PointOnObject));
        assert!(offered.contains(&ConstraintTool::Midpoint));
        pick(&mut e, &[]);
        assert!(e.available().is_empty());
        assert!(e.dimensions_available().is_empty());
        pick(&mut e, &[5]);
        assert_eq!(
            e.dimensions_available(),
            vec![DimTool::Length, DimTool::LineAngle]
        );
        pick(&mut e, &[1, 3]);
        assert_eq!(
            e.dimensions_available(),
            vec![DimTool::Distance, DimTool::DistanceX, DimTool::DistanceY]
        );
        pick(&mut e, &[5, 6]);
        assert_eq!(e.dimensions_available(), vec![DimTool::Angle]);
    }

    #[test]
    fn collinear_and_the_two_new_dimensions_are_offered_for_their_selections() {
        let mut e = editor();
        rectangle(&mut e);
        // the bottom side and the top side: two lines can be made collinear
        pick(&mut e, &[5, 7]);
        assert!(e.available().contains(&ConstraintTool::Collinear));
        pick(&mut e, &[1, 3]);
        assert!(!e.available().contains(&ConstraintTool::Collinear));
        // a side and its angle with the first axis: the bottom side lies along it
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::LineAngle);
        let angle = e
            .sketch
            .constraints()
            .iter()
            .find_map(|c| match &c.constraint {
                Constraint::LineAngle { dim, .. } => Some(dim.value),
                _ => None,
            });
        assert_eq!(angle, Some(Angle::ZERO));
        // a corner and the opposite side: 40 mm apart; a corner and a side through it: not offered
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1, 6]);
        assert_eq!(e.dimensions_available(), vec![DimTool::PointLine]);
        e.add_dimension(DimTool::PointLine);
        let away = e
            .sketch
            .constraints()
            .iter()
            .find_map(|c| match &c.constraint {
                Constraint::PointLineDistance { dim, .. } => Some(dim.value),
                _ => None,
            });
        assert_eq!(away, Some(mm(40.0)));
        pick(&mut e, &[1, 5]);
        assert!(!e.dimensions_available().contains(&DimTool::PointLine));
        // every new constraint and dimension has a name, a value to show and a sign
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5, 7]);
        e.add_constraint(ConstraintTool::Collinear);
        assert!(e
            .sketch
            .constraints()
            .iter()
            .any(|c| matches!(c.constraint, Constraint::Collinear(..))));
        for t in [ConstraintTool::Collinear] {
            for l in Lang::ALL {
                assert!(!t.msg().tr(l).is_empty());
            }
        }
        assert_eq!(
            constraint_msg(&Constraint::Collinear(ElementId(5), ElementId(7))),
            Msg::CoCollinear
        );
        assert_eq!(
            marker_of(&Constraint::Collinear(ElementId(5), ElementId(7))),
            Some("CL")
        );
        let line_angle = Constraint::LineAngle {
            line: ElementId(5),
            dim: Dim::fixed(Angle::from_deg(30).unwrap()),
        };
        assert_eq!(
            SketchEditor::dimension_texts(&line_angle),
            Some(("30".to_owned(), "30".to_owned()))
        );
    }

    #[test]
    fn a_geometric_constraint_is_added_to_the_selection_and_solved() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 20.0, 5.0);
        click(&mut e, 0.0, 10.0);
        click(&mut e, 20.0, 20.0);
        e.set_tool(Tool::Select);
        pick(&mut e, &[3, 6]);
        e.add_constraint(ConstraintTool::Parallel);
        assert_eq!(
            e.sketch.constraints().last().unwrap().constraint,
            Constraint::Parallel(ElementId(3), ElementId(6))
        );
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(e.report.dof, Some(7), "eight coordinates less one");
        assert_eq!(e.picked.constraints.len(), 1);
        // a selection that does not fit is refused and nothing changes
        let before = e.sketch.clone();
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Parallel);
        assert_eq!(e.sketch, before);
        assert_eq!(
            e.status.text(Lang::En).split(' ').next(),
            Some("PHOENIX-CAD-032")
        );
        // two points held where they are
        pick(&mut e, &[1, 2]);
        e.add_constraint(ConstraintTool::Fixed);
        assert_eq!(e.sketch.constraints().len(), 3);
        assert_eq!(e.report.dof, Some(3));
    }

    #[test]
    fn a_dimension_takes_the_value_it_has_and_is_edited_with_a_value_or_a_variable() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Fixed);
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::Length);
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(row.label, Msg::DiLength);
        assert_eq!(row.value.as_deref(), Some("40"));
        assert_eq!(row.edit.as_deref(), Some("40"));
        assert_eq!(
            e.report.dof,
            Some(1),
            "four, less two held and one measured"
        );
        // a number is a length in millimetres and stays a plain value
        let id = row.id;
        e.edit_dimension(id, "50");
        assert_eq!(
            point(&e, 2).0,
            mm(50.0),
            "the solver moved the right side to 50 mm"
        );
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(row.value.as_deref(), Some("50"));
        assert_eq!(row.edit.as_deref(), Some("50"));
        // a unit and a formula
        e.edit_dimension(id, "1.5 in");
        assert_eq!(
            e.constraint_rows().pop().unwrap().value.as_deref(),
            Some("38.1")
        );
        // a variable makes it follow the variable
        let mut vars = Variables::new();
        vars.set("width", mm(30.0)).unwrap();
        e.set_variables(&vars);
        e.edit_dimension(id, "width / 2 + 5 mm");
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(row.value.as_deref(), Some("20"));
        assert_eq!(row.edit.as_deref(), Some("width / 2 + 5 mm"));
        assert_eq!(point(&e, 2).0, mm(20.0));
        vars.set("width", mm(60.0)).unwrap();
        e.set_variables(&vars);
        assert_eq!(
            e.constraint_rows().pop().unwrap().value.as_deref(),
            Some("35")
        );
        assert_eq!(point(&e, 2).0, mm(35.0));
        // a text the model refuses leaves everything as it was
        let before = e.sketch.clone();
        for bad in ["nothing", "-3", "0", "width +"] {
            e.edit_dimension(id, bad);
            assert_eq!(e.sketch, before, "{bad}");
            assert!(e.status.is_problem(), "{bad}");
        }
        e.edit_dimension(id, "  ");
        assert_eq!(e.status, Status::Problem(Msg::ValueNeeded, Vec::new()));
    }

    #[test]
    fn a_dimension_can_be_typed_before_it_is_added_and_an_angle_is_in_degrees() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Fixed);
        pick(&mut e, &[1, 3]);
        e.dim_input = "50".to_owned();
        e.add_dimension(DimTool::DistanceX);
        assert_eq!(point(&e, 3).0, mm(50.0));
        assert!(e.dim_input.is_empty());
        // the angle between the bottom and the right side is a quarter turn
        pick(&mut e, &[5, 6]);
        e.add_dimension(DimTool::Angle);
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(row.value.as_deref(), Some("90"));
        assert_eq!(
            e.report.health,
            Health::Over,
            "the rectangle is already square"
        );
        assert!(e.report.redundant.contains(&row.id), "{:?}", e.report);
        e.edit_dimension(row.id, "45");
        assert_eq!(e.report.tone(), Tone::Red, "now it contradicts the sides");
        assert!(matches!(e.report.health, Health::Over | Health::Failed));
        assert!(e.report.redundant.is_empty());
        // the way back is to switch the angle off
        e.set_enabled(row.id, false);
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(
            e.report.dof,
            Some(1),
            "the rectangle is held at a corner and measured along one side"
        );
        assert_eq!(degrees_text(Angle::from_deg(90).unwrap()), "90");
        assert_eq!(degrees_text(Angle::new(12_345_000_000).unwrap()), "12.345");
        assert_eq!(degrees_text(Angle::new(-500_000_000).unwrap()), "-0.5");
    }

    #[test]
    fn a_rectangle_held_and_measured_is_fully_constrained() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Fixed);
        assert_eq!(e.report.dof, Some(2));
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::Length);
        pick(&mut e, &[6]);
        e.add_dimension(DimTool::Length);
        assert_eq!(e.report.health, Health::Full);
        assert_eq!(e.report.tone(), Tone::Green);
        assert_eq!(e.state_text(), "Fully constrained");
        assert_eq!(e.report.dof, Some(0));
    }

    #[test]
    fn a_dimension_made_a_reference_reads_the_drawing_in_brackets() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 30.0, 40.0);
        e.set_tool(Tool::Select);
        pick(&mut e, &[3]);
        e.add_dimension(DimTool::Length);
        pick(&mut e, &[3]);
        e.add_dimension(DimTool::Length);
        assert_eq!(e.report.health, Health::Over);
        let second = e.constraint_rows()[1].id;
        // as a reference it no longer repeats the first
        e.set_reference(second, true);
        assert_eq!(e.report.health, Health::Under);
        let row = e.constraint_rows()[1].clone();
        assert!(row.reference && row.enabled);
        assert_eq!(row.value.as_deref(), Some("(50)"));
        assert!(matches!(e.status, Status::Done(Msg::ReferenceOn, _)));
        let labelled = e
            .scene()
            .into_iter()
            .any(|p| matches!(p, Prim::Text { ref text, .. } if text == "(50)"));
        assert!(labelled, "the label is in brackets");
        // it follows the one that holds the line
        let first = e.constraint_rows()[0].id;
        e.edit_dimension(first, "60");
        // the reading, within what the grid of nanometres leaves
        let read = |e: &SketchEditor| -> f64 {
            let value = e.constraint_rows()[1].value.clone().unwrap();
            let inside = value.strip_prefix('(').and_then(|v| v.strip_suffix(')'));
            inside.unwrap().parse().unwrap()
        };
        assert!((read(&e) - 60.0).abs() < 1e-4, "{}", read(&e));
        // it is read, not set
        e.edit_dimension(second, "10");
        assert!(matches!(e.status, Status::Error(_)));
        assert!((read(&e) - 60.0).abs() < 1e-4, "{}", read(&e));
        // driving again it holds the value of now and repeats the first
        e.set_reference(second, false);
        assert_eq!(e.report.health, Health::Over);
        assert!(!e.constraint_rows()[1].reference);
        e.undo();
        assert!(e.constraint_rows()[1].reference);
    }

    #[test]
    fn constraints_that_contradict_or_repeat_are_kept_listed_and_can_be_switched_off() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 30.0, 40.0);
        e.set_tool(Tool::Select);
        pick(&mut e, &[3]);
        e.add_dimension(DimTool::Length);
        assert_eq!(
            e.constraint_rows()[0].value.as_deref(),
            Some("50"),
            "3-4-5 times ten"
        );
        let first = e.constraint_rows()[0].id;
        // the same length again: it repeats the first
        pick(&mut e, &[3]);
        e.add_dimension(DimTool::Length);
        assert_eq!(e.report.health, Health::Over);
        assert_eq!(e.report.tone(), Tone::Red);
        let second = e.constraint_rows()[1].id;
        assert_eq!(
            e.report.redundant,
            vec![first, second],
            "it names the one it repeats"
        );
        assert!(e.report.conflicting.is_empty());
        assert_eq!(e.constraint_rows()[1].mark, RowMark::Redundant);
        assert_eq!(e.problem_lines(), vec!["Redundant: c1 c2".to_owned()]);
        // a different length contradicts it
        e.edit_dimension(second, "60");
        assert_eq!(e.report.conflicting, vec![first, second]);
        assert_eq!(e.constraint_rows()[1].mark, RowMark::Conflict);
        assert_eq!(e.problem_lines(), vec!["In conflict: c1 c2".to_owned()]);
        let stroke = e.scene().into_iter().find_map(|p| match p {
            Prim::Segment {
                stroke: Stroke::Conflict,
                ..
            } => Some(()),
            _ => None,
        });
        assert!(
            stroke.is_some(),
            "what the constraint is about is drawn in the colour of a conflict"
        );
        // the sketch was not moved while it was over-constrained
        assert_eq!(point(&e, 2), (mm(30.0), mm(40.0)));
        e.disable_problems();
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(e.report.dof, Some(3));
        assert!(!e.constraint_rows()[1].enabled);
        assert!(e.constraint_rows()[0].enabled);
        assert_eq!(
            e.status,
            Status::Done(Msg::ProblemsDisabled, vec!["1".into()])
        );
        e.set_enabled(second, true);
        assert_eq!(e.report.health, Health::Over);
        e.undo();
        assert_eq!(e.report.health, Health::Under);
    }

    #[test]
    fn dragging_a_corner_solves_at_every_move_and_is_one_step_that_undo_takes_back() {
        let mut e = editor();
        rectangle(&mut e);
        let drawn = e.sketch.clone();
        let corner = at(&e, 40.0, 25.0);
        assert!(e.begin_drag(corner));
        e.drag_to(at(&e, 45.0, 28.0));
        assert_eq!(point(&e, 3), (mm(45.0), mm(28.0)));
        assert_eq!(
            point(&e, 2),
            (mm(45.0), mm(0.0)),
            "the right side stays plumb"
        );
        assert_eq!(point(&e, 4), (mm(0.0), mm(28.0)), "the top stays level");
        e.drag_to(at(&e, 50.0, 30.0));
        assert!(e.is_dragging());
        e.end_drag();
        assert!(!e.is_dragging());
        assert_eq!(point(&e, 3), (mm(50.0), mm(30.0)));
        assert_eq!(e.history.undo_names(), vec!["Rectangle", "Move"]);
        e.undo();
        assert_eq!(e.sketch, drawn);
        e.redo();
        assert_eq!(point(&e, 3), (mm(50.0), mm(30.0)));
        // a click that never moved is no change
        let mut e = editor();
        rectangle(&mut e);
        assert!(e.begin_drag(at(&e, 40.0, 25.0)));
        e.end_drag();
        assert_eq!(e.history.undo_names(), vec!["Rectangle"]);
        // nothing to drag away from the drawing
        assert!(!e.begin_drag(at(&e, 20.0, 12.5)));
        e.drag_to(at(&e, 1.0, 1.0));
        e.end_drag();
    }

    #[test]
    fn a_drag_cannot_move_what_the_constraints_hold_and_dragging_a_side_moves_both_ends() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Fixed);
        let held = e.sketch.clone();
        assert!(e.begin_drag(at(&e, 0.0, 0.0)));
        e.drag_to(at(&e, 5.0, 5.0));
        e.end_drag();
        assert_eq!(e.sketch, held, "a point that is held stays");
        // the top side up 10 mm: its two corners go up and the verticals follow
        e.picked = Picked::default();
        assert!(e.begin_drag(at(&e, 20.0, 25.0)));
        e.drag_to(at(&e, 20.0, 35.0));
        e.end_drag();
        assert_eq!(point(&e, 3), (mm(40.0), mm(35.0)));
        assert_eq!(point(&e, 4), (mm(0.0), mm(35.0)));
        assert_eq!(point(&e, 2), (mm(40.0), mm(0.0)));
        // Escape while dragging puts everything back
        assert!(e.begin_drag(at(&e, 40.0, 35.0)));
        e.drag_to(at(&e, 60.0, 50.0));
        e.cancel();
        assert!(!e.is_dragging());
        assert_eq!(point(&e, 3), (mm(40.0), mm(35.0)));
    }

    #[test]
    fn a_point_dropped_on_another_point_becomes_coincident_with_it() {
        let mut e = editor();
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 20.0);
        click(&mut e, 30.0, 0.0);
        click(&mut e, 40.0, 20.0);
        e.set_tool(Tool::Select);
        assert!(e.begin_drag(at(&e, 30.0, 0.0)));
        e.drag_to(at(&e, 10.3, 20.2));
        e.end_drag();
        assert_eq!(
            point(&e, 4),
            point(&e, 2),
            "dropped exactly on the other point"
        );
        assert_eq!(
            e.sketch.constraints().last().unwrap().constraint,
            Constraint::Coincident(ElementId(4), ElementId(2))
        );
        assert_eq!(e.report.dof, Some(6), "eight coordinates less two");
        assert_eq!(e.history.undo_names(), vec!["Line", "Line", "Move"]);
        // a point does not snap to itself or to what is dragged with it
        e.undo();
        assert!(e.sketch.constraints().is_empty());
    }

    #[test]
    fn a_drag_with_the_solver_off_moves_nothing_until_it_is_dropped() {
        let mut e = editor();
        e.ui.live_drag = false;
        rectangle(&mut e);
        assert!(e.begin_drag(at(&e, 40.0, 25.0)));
        e.drag_to(at(&e, 45.0, 28.0));
        assert_eq!(point(&e, 3), (mm(40.0), mm(25.0)));
        e.end_drag();
        assert_eq!(point(&e, 3), (mm(45.0), mm(28.0)));
        assert_eq!(e.history.undo_names().len(), 2);
    }

    #[test]
    fn deleting_takes_what_depends_on_the_selection() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.delete_selection();
        // the corner, its two sides and their constraints go
        assert_eq!(ids(&e), 5);
        assert_eq!(e.sketch.constraints().len(), 2);
        assert_eq!(
            e.status,
            Status::Done(Msg::ElementsDeleted, vec!["5".into()])
        );
        e.undo();
        assert_eq!(ids(&e), 8);
        assert_eq!(e.sketch.constraints().len(), 4);
        // only a constraint selected: only it goes
        e.select_constraint(ConstraintId(1), false);
        e.delete_selection();
        assert_eq!(ids(&e), 8);
        assert_eq!(e.sketch.constraints().len(), 3);
        e.picked = Picked::default();
        e.delete_selection();
        assert_eq!(e.status, Status::Problem(Msg::SelectFirst, Vec::new()));
    }

    #[test]
    fn the_history_forgets_what_was_undone_when_something_new_is_done_and_keeps_its_depth() {
        let mut e = editor();
        e.ui.undo_depth = 2;
        e.history = History::new(2);
        e.set_tool(Tool::Point);
        click(&mut e, 1.0, 1.0);
        click(&mut e, 2.0, 2.0);
        click(&mut e, 3.0, 3.0);
        assert_eq!(e.history.undo_names().len(), 2);
        e.undo();
        assert!(e.can_redo());
        click(&mut e, 4.0, 4.0);
        assert!(!e.can_redo());
        e.undo();
        e.undo();
        e.undo();
        assert_eq!(e.status, Status::Done(Msg::NothingToUndo, Vec::new()));
        assert_eq!(ids(&e), 1, "the first point was past the depth");
        // what was selected and is gone is no longer selected
        e.redo();
        pick(&mut e, &[1, 2]);
        e.undo();
        assert_eq!(e.picked.elements, vec![ElementId(1)]);
    }

    #[test]
    fn the_sketch_is_saved_next_to_the_project_and_read_back_the_same() {
        let dir =
            std::env::temp_dir().join(format!("phoenix-cad-sketch-ui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::Length);
        let project = dir.join("caja.phoenixproj");
        let path = file::sibling_path(&project);
        assert!(path.to_string_lossy().ends_with("caja.phoenixsketch"));
        assert!(e.save_to(&path));
        assert!(!e.dirty);
        assert_eq!(
            e.status,
            Status::Done(Msg::Saved, vec!["caja.phoenixsketch".into()])
        );
        assert!(e.save());
        let mut other = editor();
        assert!(other.open_file(&path));
        assert_eq!(other.sketch, e.sketch);
        assert_eq!(other.report, e.report);
        assert!(!other.can_undo());
        assert!(!other.dirty);
        assert_eq!(other.path.as_deref(), Some(path.as_path()));
        // a file that is not a sketch leaves the sketch that was open as it was
        let bad = dir.join("bad.phoenixsketch");
        std::fs::write(&bad, "phoenix-sketch 9\n").unwrap();
        let before = other.sketch.clone();
        assert!(!other.open_file(&bad));
        assert_eq!(other.sketch, before);
        assert_eq!(
            other.status.text(Lang::En).split(' ').next(),
            Some("PHOENIX-CAD-035")
        );
        assert!(!other.open_file(&dir.join("missing.phoenixsketch")));
        other.new_sketch();
        assert_eq!(ids(&other), 0);
        assert!(other.path.is_none());
        assert!(!other.save(), "a sketch with no file asks for a name");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_scene_has_the_grid_the_axes_the_geometry_the_signs_and_the_dimensions() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::Length);
        e.picked = Picked::default();
        let scene = e.scene();
        let count = |s: Stroke| {
            scene
                .iter()
                .filter(|p| match p {
                    Prim::Segment { stroke, .. }
                    | Prim::Polyline { stroke, .. }
                    | Prim::Dot { stroke, .. }
                    | Prim::Ring { stroke, .. }
                    | Prim::Text { stroke, .. } => *stroke == s,
                })
                .count()
        };
        assert_eq!(count(Stroke::Axis), 2);
        assert!(count(Stroke::GridMinor) > 100);
        assert!(count(Stroke::GridMajor) > 4);
        assert_eq!(count(Stroke::Normal), 4 + 4, "four sides and four corners");
        assert_eq!(count(Stroke::Marker), 4, "H V H V");
        let texts: Vec<&str> = scene
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.iter().filter(|t| **t == "H").count(), 2);
        assert!(texts.contains(&"40"));
        // an axis is where the origin is on the canvas
        let axis_x: Vec<f64> = scene
            .iter()
            .filter_map(|p| match p {
                Prim::Segment {
                    a,
                    stroke: Stroke::Axis,
                    b,
                } if a.0 == b.0 => Some(a.0),
                _ => None,
            })
            .collect();
        assert_eq!(axis_x, vec![400.0]);
        // the grid is not drawn when its lines would crowd each other
        e.view.scale = 0.5;
        let far = e.scene();
        let minor = far
            .iter()
            .filter(|p| {
                matches!(
                    p,
                    Prim::Segment {
                        stroke: Stroke::GridMinor,
                        ..
                    }
                )
            })
            .count();
        assert!(minor <= 200, "{minor}");
    }

    #[test]
    fn what_is_being_drawn_and_what_a_click_would_snap_to_are_in_the_scene() {
        let mut e = editor();
        e.set_tool(Tool::Rectangle);
        click(&mut e, 0.0, 0.0);
        e.pointer_move(at(&e, 20.0, 10.0));
        let preview = e
            .scene()
            .into_iter()
            .filter(|p| {
                matches!(
                    p,
                    Prim::Polyline {
                        stroke: Stroke::Preview,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(preview, 1);
        e.set_tool(Tool::Line);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 10.0, 10.0);
        e.set_tool(Tool::Line);
        click(&mut e, 5.0, 5.0);
        e.pointer_move(at(&e, 10.0, 10.1));
        let scene = e.scene();
        assert!(scene.iter().any(|p| matches!(p, Prim::Ring { .. })));
        assert!(scene.iter().any(|p| matches!(
            p,
            Prim::Segment {
                stroke: Stroke::Preview,
                ..
            }
        )));
        e.pointer_leave();
        assert!(e.hover.is_none());
        // Escape drops the drawing, then the selection
        e.cancel();
        assert!(!e.is_drawing());
    }

    #[test]
    fn the_view_is_fitted_to_the_drawing() {
        let mut e = editor();
        e.fit();
        assert_eq!((e.view.center, e.view.scale), ((0.0, 0.0), 8.0));
        e.set_tool(Tool::Rectangle);
        click(&mut e, 0.0, 0.0);
        click(&mut e, 40.0, 25.0);
        e.fit();
        assert_eq!(e.view.center, (20.0, 12.5));
        // 800 by 600 with 40 px of margin: 720 / 40 = 18 and 520 / 25 = 20.8
        assert!((e.view.scale - 18.0).abs() < 1e-9, "{}", e.view.scale);
    }

    #[test]
    fn fitting_the_view_takes_in_the_whole_of_a_curve_and_not_only_its_points() {
        let mut e = editor();
        e.set_tool(Tool::Ellipse);
        for (x, y) in [(0.0, 0.0), (20.0, 0.0), (0.0, 10.0)] {
            click(&mut e, x, y);
        }
        e.fit();
        // the ellipse goes from -20 to 20; its two points are at 0 and 20
        assert!(e.view.center.0.abs() < 0.5, "{:?}", e.view.center);
        assert!(e.view.center.1.abs() < 0.5, "{:?}", e.view.center);
    }

    #[test]
    fn the_lists_say_what_is_there() {
        let mut e = editor();
        e.set_tool(Tool::Circle);
        click(&mut e, 2.0, 3.0);
        click(&mut e, 7.0, 3.0);
        pick(&mut e, &[2]);
        let rows = e.element_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].label, rows[0].detail.as_str()),
            (Msg::ElPoint, "(2, 3)")
        );
        assert_eq!(
            (rows[1].label, rows[1].detail.as_str()),
            (Msg::ElCircle, "e1, R 5")
        );
        assert!(rows[1].selected && !rows[0].selected);
        e.add_dimension(DimTool::Diameter);
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(
            (row.label, row.value.as_deref()),
            (Msg::DiDiameter, Some("10"))
        );
        assert_eq!(row.elements, "e2");
        let en = Msg::DiDiameter.tr(Lang::En);
        let es = Msg::DiDiameter.tr(Lang::Es);
        assert_ne!(en, es);
    }

    #[test]
    fn every_tool_and_kind_has_words_in_the_eight_languages() {
        for t in Tool::ALL {
            for l in Lang::ALL {
                assert!(!t.msg().tr(l).is_empty() && !t.hint().tr(l).is_empty());
            }
        }
        for t in ConstraintTool::ALL {
            for l in Lang::ALL {
                assert!(!t.msg().tr(l).is_empty());
            }
        }
        for t in DimTool::ALL {
            for l in Lang::ALL {
                assert!(!t.msg().tr(l).is_empty());
            }
        }
        assert_eq!(
            Msg::StateUnder.tr(Lang::Pt),
            "{0} graus de liberdade por fixar"
        );
    }

    #[test]
    fn the_example_sketch_opens_fully_constrained_and_is_written_back_the_same() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join("box.phoenixsketch");
        let mut e = editor();
        assert!(e.open_file(&path), "{:?}", e.status);
        assert_eq!(e.sketch.elements().len(), 12);
        assert_eq!(e.sketch.constraints().len(), 13);
        assert_eq!(e.report.health, Health::Full);
        assert_eq!(e.report.tone(), Tone::Green);
        assert_eq!(e.state_text(), "Fully constrained");
        // the plate is 100 by 60 mm and the holes sit 10 mm from its corners
        assert_eq!(point(&e, 3), (mm(100.0), mm(60.0)));
        assert_eq!(point(&e, 9), (mm(10.0), mm(10.0)));
        assert_eq!(point(&e, 11), (mm(90.0), mm(50.0)));
        assert_eq!(
            e.sketch.element(ElementId(12)),
            Some(&Element::Circle {
                center: ElementId(11),
                radius: mm(2.5)
            })
        );
        // the file is the text the program writes
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(file::to_text(&e.sketch), text);
        // dragging a hole is held by its dimensions; the plate does not move either
        let before = e.sketch.clone();
        assert!(e.begin_drag(at(&e, 10.0, 10.0)));
        e.drag_to(at(&e, 30.0, 30.0));
        e.end_drag();
        assert_eq!(e.sketch, before);
        // freeing a dimension lets the hole move and the state goes amber
        e.set_enabled(ConstraintId(9), false);
        assert_eq!(e.report.health, Health::Under);
        assert_eq!(e.report.dof, Some(1));
        let window = SketchEditor::with_defaults(Lang::Pt);
        assert_eq!(window.state_text(), "Esboço vazio");
    }

    #[test]
    fn the_distance_helpers_are_exact_on_a_three_four_five() {
        assert_eq!(dist((0.0, 0.0), (3.0, 4.0)), 5.0);
        let (d, near) = segment_distance((5.0, 3.0), (0.0, 0.0), (10.0, 0.0));
        assert_eq!((d, near), (3.0, (5.0, 0.0)));
        let (d, near) = segment_distance((-4.0, 3.0), (0.0, 0.0), (10.0, 0.0));
        assert_eq!((d, near), (5.0, (0.0, 0.0)));
        let (d, near) = circle_distance((0.0, 13.0), (0.0, 0.0), 5.0).unwrap();
        assert_eq!((d, near), (8.0, (0.0, 5.0)));
        assert!(circle_distance((1.0, 1.0), (1.0, 1.0), 5.0).is_none());
        assert!(on_arc((0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)));
        assert!(!on_arc((0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, -1.0)));
        assert_eq!(
            near_axis((0.0, 0.0), (10.0, 0.4), 3.0),
            Some(Axis::Horizontal)
        );
        assert_eq!(near_axis((0.0, 0.0), (10.0, 10.0), 3.0), None);
        assert_eq!(
            near_axis((0.0, 0.0), (-0.2, -9.0), 3.0),
            Some(Axis::Vertical)
        );
        assert!(to_len(f64::NAN).is_err());
        assert!(to_len(1e12).is_err());
        assert_eq!(to_len(1.5).unwrap().get(), 1_500_000);
    }

    #[test]
    fn a_sketch_of_the_project_is_taken_renamed_and_kept_under_its_name() {
        let mut w = editor();
        let mut k = Sketch::new("plate", SketchPlane::on_face(Face::Front)).unwrap();
        k.add_rectangle(
            (Length::from_mm(0).unwrap(), Length::from_mm(0).unwrap()),
            (Length::from_mm(40).unwrap(), Length::from_mm(25).unwrap()),
        )
        .unwrap();
        w.load_from_project(k.clone());
        assert_eq!(w.sketch, k);
        assert_eq!(w.name_input, "plate");
        assert!(w.path.is_none() && !w.dirty && !w.can_undo());
        // the same name keeps the sketch as it is
        assert_eq!(w.sketch_for_project().unwrap(), k);
        // another name renames it, as a step of the history
        w.name_input = " cover ".to_string();
        let kept = w.sketch_for_project().unwrap();
        assert_eq!(kept.name(), "cover");
        assert!(w.dirty && w.can_undo());
        w.undo();
        assert_eq!(w.sketch.name(), "plate");
        assert_eq!(w.name_input, "plate");
        // a name that is not a name is refused and the sketch is as it was
        w.name_input = "two words".to_string();
        assert!(w.sketch_for_project().is_none());
        assert!(w.status.is_problem() || matches!(w.status, Status::Error(_)));
        assert_eq!(w.sketch.name(), "plate");
        w.name_input = "plate".to_string();
        w.sketch_for_project().unwrap();
        w.mark_kept();
        assert_eq!(
            w.status,
            Status::Done(Msg::SketchKept, vec!["plate".into()])
        );
        w.new_sketch();
        assert_eq!(w.name_input, "sketch");
    }

    #[test]
    fn symmetric_takes_two_lines_or_two_circles_and_the_line_picked_last_as_the_axis() {
        let mut e = editor();
        let point =
            |e: &mut SketchEditor, x: f64, y: f64| e.sketch.add_point(mm(x), mm(y)).unwrap();
        let (a, b) = (point(&mut e, 0.0, 0.0), point(&mut e, 5.0, 0.0));
        let (c, d) = (point(&mut e, 0.0, 10.0), point(&mut e, 5.0, 10.0));
        let (s, t) = (point(&mut e, 20.0, 0.0), point(&mut e, 20.0, 10.0));
        let first = e.sketch.add_line(a, b).unwrap();
        let second = e.sketch.add_line(c, d).unwrap();
        let axis = e.sketch.add_line(s, t).unwrap();
        pick(&mut e, &[first.0, second.0, axis.0]);
        assert!(e.available().contains(&ConstraintTool::Symmetric));
        e.add_constraint(ConstraintTool::Symmetric);
        assert!(e.sketch.constraints().iter().any(|k| k.constraint
            == Constraint::SymmetricLines {
                a: first,
                b: second,
                axis
            }));
        // two lines without an axis are not enough
        pick(&mut e, &[first.0, second.0]);
        assert!(!e.available().contains(&ConstraintTool::Symmetric));
        // two circles and a line
        let (m, n) = (point(&mut e, 0.0, 30.0), point(&mut e, 30.0, 30.0));
        let r1 = e.sketch.add_circle(m, mm(3.0)).unwrap();
        let r2 = e.sketch.add_circle(n, mm(3.0)).unwrap();
        pick(&mut e, &[r1.0, r2.0, axis.0]);
        assert!(e.available().contains(&ConstraintTool::Symmetric));
        e.add_constraint(ConstraintTool::Symmetric);
        let made = Constraint::SymmetricCircles { a: r1, b: r2, axis };
        assert!(e.sketch.constraints().iter().any(|k| k.constraint == made));
        assert_eq!(constraint_msg(&made), Msg::CoSymmetricCircles);
        assert_eq!(marker_of(&made), Some("S"));
        let lines = Constraint::SymmetricLines {
            a: first,
            b: second,
            axis,
        };
        assert_eq!(constraint_msg(&lines), Msg::CoSymmetricLines);
        for l in Lang::ALL {
            assert!(!Msg::CoSymmetricLines.tr(l).is_empty());
            assert!(!Msg::CoSymmetricCircles.tr(l).is_empty());
        }
        // a circle, a line and a point do not fit
        pick(&mut e, &[r1.0, axis.0, a.0]);
        assert!(!e.available().contains(&ConstraintTool::Symmetric));
    }

    #[test]
    fn parallel_collinear_and_concentric_tie_every_selected_item_to_the_first() {
        let mut e = editor();
        let mut lines = Vec::new();
        for y in [0.0, 10.0, 20.0, 30.0] {
            let a = e.sketch.add_point(mm(0.0), mm(y)).unwrap();
            let b = e.sketch.add_point(mm(10.0), mm(y + 1.0)).unwrap();
            lines.push(e.sketch.add_line(a, b).unwrap());
        }
        let n: Vec<u32> = lines.iter().map(|l| l.0).collect();
        // two lines: one constraint, as before; four lines: three
        pick(&mut e, &n[..2]);
        assert!(e.available().contains(&ConstraintTool::Parallel));
        assert!(e.available().contains(&ConstraintTool::Collinear));
        assert!(e.available().contains(&ConstraintTool::Perpendicular));
        pick(&mut e, &n);
        assert!(e.available().contains(&ConstraintTool::Parallel));
        assert!(e.available().contains(&ConstraintTool::Collinear));
        assert!(
            !e.available().contains(&ConstraintTool::Perpendicular),
            "a perpendicular still takes two lines"
        );
        e.add_constraint(ConstraintTool::Parallel);
        let made: Vec<_> = e
            .sketch
            .constraints()
            .iter()
            .map(|c| c.constraint.clone())
            .collect();
        assert_eq!(
            made,
            vec![
                Constraint::Parallel(lines[0], lines[1]),
                Constraint::Parallel(lines[0], lines[2]),
                Constraint::Parallel(lines[0], lines[3]),
            ]
        );
        pick(&mut e, &n[1..]);
        e.add_constraint(ConstraintTool::Collinear);
        assert!(e
            .sketch
            .constraints()
            .iter()
            .any(|c| c.constraint == Constraint::Collinear(lines[1], lines[3])));
        // a line and a point are not offered the three tools
        let p = e.sketch.add_point(mm(50.0), mm(50.0)).unwrap();
        pick(&mut e, &[n[0], p.0]);
        assert!(!e.available().contains(&ConstraintTool::Parallel));
        assert!(!e.available().contains(&ConstraintTool::Collinear));
        // circles: three of them share one centre
        let mut circles = Vec::new();
        for (x, r) in [(60.0, 3.0), (70.0, 4.0), (80.0, 5.0)] {
            let c = e.sketch.add_point(mm(x), mm(10.0)).unwrap();
            circles.push(e.sketch.add_circle(c, mm(r)).unwrap());
        }
        let c: Vec<u32> = circles.iter().map(|c| c.0).collect();
        pick(&mut e, &c);
        assert!(e.available().contains(&ConstraintTool::Concentric));
        e.add_constraint(ConstraintTool::Concentric);
        for other in &circles[1..] {
            assert!(e
                .sketch
                .constraints()
                .iter()
                .any(|k| k.constraint == Constraint::Concentric(circles[0], *other)));
        }
    }

    #[test]
    fn three_points_can_be_made_collinear_and_four_points_two_equal_distances() {
        let mut e = editor();
        let mut ids = Vec::new();
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (20.0, 5.0), (30.0, 5.0)] {
            ids.push(e.sketch.add_point(mm(x), mm(y)).unwrap());
        }
        let n: Vec<u32> = ids.iter().map(|i| i.0).collect();
        pick(&mut e, &n[..3]);
        assert!(e.available().contains(&ConstraintTool::Collinear));
        assert!(e.available().contains(&ConstraintTool::Symmetric));
        assert!(!e.available().contains(&ConstraintTool::Equal));
        pick(&mut e, &n);
        assert!(e.available().contains(&ConstraintTool::Equal));
        assert!(!e.available().contains(&ConstraintTool::Collinear));
        // two points are not enough for either
        pick(&mut e, &n[..2]);
        assert!(!e.available().contains(&ConstraintTool::Collinear));
        assert!(!e.available().contains(&ConstraintTool::Equal));
        pick(&mut e, &n[..3]);
        e.add_constraint(ConstraintTool::Collinear);
        pick(&mut e, &n);
        e.add_constraint(ConstraintTool::Equal);
        let kinds: Vec<_> = e
            .sketch
            .constraints()
            .iter()
            .map(|c| c.constraint.clone())
            .collect();
        assert_eq!(
            kinds,
            vec![
                Constraint::CollinearPoints(ids[0], ids[1], ids[2]),
                Constraint::EqualDistance {
                    a: ids[0],
                    b: ids[1],
                    c: ids[2],
                    d: ids[3],
                },
            ]
        );
        assert_eq!(constraint_msg(&kinds[0]), Msg::CoCollinear);
        assert_eq!(constraint_msg(&kinds[1]), Msg::CoEqual);
        assert_eq!(marker_of(&kinds[0]), Some("CL"));
        assert_eq!(marker_of(&kinds[1]), Some("="));
    }

    #[test]
    fn three_points_can_be_made_equidistant_and_four_lines_equal_in_angle() {
        let mut e = editor();
        let mut ids = Vec::new();
        for (x, y) in [(5.0, 9.0), (0.0, 0.0), (10.0, 0.0)] {
            ids.push(e.sketch.add_point(mm(x), mm(y)).unwrap());
        }
        let n: Vec<u32> = ids.iter().map(|i| i.0).collect();
        pick(&mut e, &n);
        assert!(e.available().contains(&ConstraintTool::Equidistant));
        // two points, or four, are not enough for it
        pick(&mut e, &n[..2]);
        assert!(!e.available().contains(&ConstraintTool::Equidistant));
        pick(&mut e, &n);
        e.add_constraint(ConstraintTool::Equidistant);
        let made = e.sketch.constraints()[0].constraint.clone();
        assert_eq!(
            made,
            Constraint::Equidistant {
                point: ids[0],
                a: ids[1],
                b: ids[2],
            }
        );
        assert_eq!(constraint_msg(&made), Msg::CoEquidistant);
        assert_eq!(marker_of(&made), Some("="));
        // the point is now as far from the other two as from each other
        let d = |p: ElementId, q: ElementId| {
            let (px, py) = e.sketch.point(p).unwrap();
            let (qx, qy) = e.sketch.point(q).unwrap();
            let (dx, dy) = ((px.get() - qx.get()) as f64, (py.get() - qy.get()) as f64);
            (dx * dx + dy * dy).sqrt()
        };
        assert!((d(ids[0], ids[1]) - d(ids[0], ids[2])).abs() < 1000.0);

        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5, 6, 7, 8]);
        assert!(e.available().contains(&ConstraintTool::EqualAngle));
        assert!(e.available().contains(&ConstraintTool::Equal));
        pick(&mut e, &[5, 6, 7]);
        assert!(!e.available().contains(&ConstraintTool::EqualAngle));
        pick(&mut e, &[5, 6, 7, 8]);
        e.add_constraint(ConstraintTool::EqualAngle);
        let made = e.sketch.constraints().last().unwrap().constraint.clone();
        assert!(matches!(made, Constraint::EqualAngle { .. }), "{made:?}");
        assert_eq!(constraint_msg(&made), Msg::CoEqualAngle);
        for l in Lang::ALL {
            assert!(!Msg::CoEquidistant.tr(l).is_empty());
            assert_ne!(Msg::CoEqualAngle.tr(l), Msg::CoEqual.tr(l));
        }
    }

    #[test]
    fn a_ratio_is_read_from_the_text_and_a_proportion_or_a_bisector_is_made_of_the_selection() {
        assert_eq!(ratio_of("3:2"), Some((3, 2)));
        assert_eq!(ratio_of(" 3 / 2 "), Some((3, 2)));
        assert_eq!(ratio_of("5"), Some((5, 1)));
        assert_eq!(ratio_of("1000:1"), Some((1000, 1)));
        for bad in [
            "", "0", "3:0", "1001:1", "a:b", "3:", ":3", "3:2:1", "-1", "1.5",
        ] {
            assert_eq!(ratio_of(bad), None, "{bad:?}");
        }
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5, 6]);
        // no ratio typed: the tool is not offered
        e.dim_input.clear();
        assert!(!e.available().contains(&ConstraintTool::Proportional));
        e.dim_input = "3:2".to_string();
        assert!(e.available().contains(&ConstraintTool::Proportional));
        e.add_constraint(ConstraintTool::Proportional);
        let made = e.sketch.constraints().last().unwrap().constraint.clone();
        assert!(
            matches!(made, Constraint::Proportional { num: 3, den: 2, .. }),
            "{made:?}"
        );
        assert_eq!(constraint_msg(&made), Msg::CoProportional);
        assert_eq!(marker_of(&made), Some(":"));
        pick(&mut e, &[5, 6, 7]);
        assert!(!e.available().contains(&ConstraintTool::Proportional));
        assert!(e.available().contains(&ConstraintTool::Bisector));
        e.add_constraint(ConstraintTool::Bisector);
        let made = e.sketch.constraints().last().unwrap().constraint.clone();
        assert!(matches!(made, Constraint::Bisector { .. }), "{made:?}");
        assert_eq!(constraint_msg(&made), Msg::CoBisector);
        assert_eq!(marker_of(&made), Some("B"));
        pick(&mut e, &[5, 6]);
        assert!(!e.available().contains(&ConstraintTool::Bisector));
        for l in Lang::ALL {
            assert!(!Msg::CoProportional.tr(l).is_empty());
            assert!(!Msg::CoBisector.tr(l).is_empty());
        }
    }

    #[test]
    fn equal_ties_every_selected_line_to_the_first_and_concentric_needs_two_circles() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5, 6, 7]);
        assert!(e.available().contains(&ConstraintTool::Equal));
        assert!(!e.available().contains(&ConstraintTool::Concentric));
        e.add_constraint(ConstraintTool::Equal);
        let equal = e
            .sketch
            .constraints()
            .iter()
            .filter(|c| matches!(c.constraint, Constraint::Equal(..)))
            .count();
        assert_eq!(equal, 2);
        // a line and a point are not offered the new tool, two circles are
        let c1 = e.sketch.add_point(mm(60.0), mm(10.0)).unwrap();
        let r1 = e.sketch.add_circle(c1, mm(4.0)).unwrap();
        let c2 = e.sketch.add_point(mm(70.0), mm(10.0)).unwrap();
        let r2 = e.sketch.add_circle(c2, mm(6.0)).unwrap();
        pick(&mut e, &[r1.0, r2.0]);
        assert!(e.available().contains(&ConstraintTool::Concentric));
        assert!(e.available().contains(&ConstraintTool::Equal));
        e.add_constraint(ConstraintTool::Concentric);
        assert!(e
            .sketch
            .constraints()
            .iter()
            .any(|c| c.constraint == Constraint::Concentric(r1, r2)));
        pick(&mut e, &[5, r1.0]);
        assert!(!e.available().contains(&ConstraintTool::Concentric));
        assert!(!e.available().contains(&ConstraintTool::Equal));
        for l in Lang::ALL {
            assert!(!ConstraintTool::Concentric.msg().tr(l).is_empty());
        }
        assert_eq!(
            constraint_msg(&Constraint::Concentric(r1, r2)),
            Msg::CoConcentric
        );
        assert_eq!(marker_of(&Constraint::Concentric(r1, r2)), Some("CN"));
    }

    #[test]
    fn two_lines_that_meet_are_rounded_with_the_radius_of_the_settings_or_the_one_typed() {
        let mut e = editor();
        rectangle(&mut e);
        // nothing selected, one line, a point and a line: not a corner
        assert!(!e.can_round_corner());
        e.round_corner();
        assert!(matches!(e.status, Status::Problem(Msg::RoundCornerHint, _)));
        pick(&mut e, &[5]);
        assert!(!e.can_round_corner());
        pick(&mut e, &[1, 5]);
        assert!(!e.can_round_corner());
        // two sides that meet at a corner of the rectangle: 40 by 25 mm, 2 mm by default
        pick(&mut e, &[5, 6]);
        assert!(e.can_round_corner());
        e.round_corner();
        assert!(
            matches!(&e.status, Status::Done(Msg::CornerRounded, v) if v == &vec!["2".to_owned()]),
            "{:?}",
            e.status
        );
        let arcs: Vec<_> = e
            .sketch
            .elements()
            .iter()
            .filter(|x| x.element.kind() == Kind::Arc)
            .collect();
        assert_eq!(arcs.len(), 1);
        // the arc is selected, the corner is one change of the history and one undo brings it back
        assert_eq!(e.picked.elements, vec![arcs[0].id]);
        let lines_before = e.sketch.elements().len();
        e.undo();
        assert!(e
            .sketch
            .elements()
            .iter()
            .all(|x| x.element.kind() != Kind::Arc));
        assert!(e.sketch.elements().len() < lines_before);
        e.redo();
        assert_eq!(e.sketch.elements().len(), lines_before);
        // a typed number is the radius, in the unit of the project, and is used up
        e.undo();
        pick(&mut e, &[6, 7]);
        e.dim_input = "3,5".to_owned();
        e.round_corner();
        assert!(
            matches!(&e.status, Status::Done(Msg::CornerRounded, v) if v == &vec!["3.5".to_owned()]),
            "{:?}",
            e.status
        );
        assert!(e.dim_input.is_empty());
    }

    #[test]
    fn a_corner_that_is_refused_leaves_the_sketch_and_the_history_as_they_were() {
        let mut e = editor();
        rectangle(&mut e);
        let before = e.sketch.clone();
        let can_undo = e.can_undo();
        // a radius too large for a side of 25 mm
        pick(&mut e, &[5, 6]);
        e.dim_input = "30".to_owned();
        e.round_corner();
        assert!(matches!(e.status, Status::Error(_)), "{:?}", e.status);
        assert_eq!(e.sketch, before);
        assert_eq!(e.can_undo(), can_undo);
        // not a number, or not positive
        for text in ["abc", "0", "-2", "width / 2"] {
            e.dim_input = text.to_owned();
            e.round_corner();
            assert!(
                matches!(e.status, Status::Error(_)),
                "{text}: {:?}",
                e.status
            );
            assert_eq!(e.sketch, before, "{text}");
        }
        // two sides of the rectangle that do not meet
        pick(&mut e, &[5, 7]);
        e.dim_input.clear();
        e.round_corner();
        assert!(matches!(e.status, Status::Error(_)));
        assert_eq!(e.sketch, before);
    }

    #[test]
    fn the_radius_of_a_corner_has_a_setting_with_limits() {
        assert_eq!(SketchUiSettings::defaults().fillet_radius, 2.0);
        let own = SketchUiSettings::with_user_config("[sketch_ui]\nfillet_radius = 0.5\n").unwrap();
        assert_eq!(own.fillet_radius, 0.5);
        for bad in ["0", "-1", "1001", "x"] {
            assert!(
                SketchUiSettings::with_user_config(&format!(
                    "[sketch_ui]\nfillet_radius = {bad}\n"
                ))
                .is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_selection_is_mirrored_across_the_line_picked_last() {
        let mut e = editor();
        rectangle(&mut e);
        // the rectangle has the points 1 to 4 and the lines 5 to 8; draw a vertical axis to the left
        e.set_tool(Tool::Line);
        click(&mut e, -10.0, -5.0);
        click(&mut e, -10.0, 30.0);
        e.set_tool(Tool::Select);
        let axis = e
            .sketch
            .elements()
            .iter()
            .rev()
            .find(|x| x.element.kind() == Kind::Line)
            .map(|x| x.id)
            .unwrap();
        // nothing to mirror, or no line last
        assert!(!e.can_mirror());
        pick(&mut e, &[5]);
        assert!(!e.can_mirror());
        e.mirror_selection();
        assert!(matches!(e.status, Status::Problem(Msg::MirrorHint, _)));
        pick(&mut e, &[5, 6, axis.0]);
        assert!(e.can_mirror());
        let lines = |e: &SketchEditor| {
            e.sketch
                .elements()
                .iter()
                .filter(|x| x.element.kind() == Kind::Line)
                .count()
        };
        let before = lines(&e);
        e.mirror_selection();
        assert!(
            matches!(&e.status, Status::Done(Msg::SelectionMirrored, v) if v == &vec!["2".to_owned()]),
            "{:?}",
            e.status
        );
        assert_eq!(lines(&e), before + 2);
        // the copies are selected, and one undo takes them all back
        assert_eq!(e.picked.elements.len(), 2);
        e.undo();
        assert_eq!(lines(&e), before);
        e.redo();
        assert_eq!(lines(&e), before + 2);
    }

    #[test]
    fn a_mirror_that_is_refused_says_so_and_changes_nothing() {
        let mut e = editor();
        rectangle(&mut e);
        let before = e.sketch.clone();
        // a line mirrored across itself is refused by the library
        pick(&mut e, &[5, 5]);
        assert!(e.can_mirror());
        e.mirror_selection();
        assert!(matches!(e.status, Status::Error(_)), "{:?}", e.status);
        assert_eq!(e.sketch, before);
    }

    /// A line of the sketch from (x0, y0) to (x1, y1) in millimetres, with its two points.
    fn extra_line(e: &mut SketchEditor, x0: f64, y0: f64, x1: f64, y1: f64) -> ElementId {
        let a = e.sketch.add_point(mm(x0), mm(y0)).unwrap();
        let b = e.sketch.add_point(mm(x1), mm(y1)).unwrap();
        e.sketch.add_line(a, b).unwrap()
    }

    fn line_ends(e: &SketchEditor, line: ElementId) -> ((f64, f64), (f64, f64)) {
        let Some(Element::Line { a, b }) = e.sketch.element(line).copied() else {
            panic!("not a line");
        };
        let at = |id| {
            let (x, y) = e.sketch.point(id).unwrap();
            (mm_of(x), mm_of(y))
        };
        (at(a), at(b))
    }

    #[test]
    fn the_new_edits_have_settings_with_limits() {
        let s = SketchUiSettings::defaults();
        assert_eq!(
            (s.chamfer_distance, s.pattern_count, s.offset_distance),
            (2.0, 3, 2.0)
        );
        let own = SketchUiSettings::with_user_config(
            "[sketch_ui]\nchamfer_distance = 0.5\npattern_count = 7\noffset_distance = 4\n",
        )
        .unwrap();
        assert_eq!(
            (own.chamfer_distance, own.pattern_count, own.offset_distance),
            (0.5, 7, 4.0)
        );
        for bad in [
            "chamfer_distance = 0",
            "chamfer_distance = 1001",
            "pattern_count = 1",
            "pattern_count = 1001",
            "offset_distance = -1",
            "offset_distance = x",
        ] {
            assert!(
                SketchUiSettings::with_user_config(&format!("[sketch_ui]\n{bad}\n")).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_corner_is_chamfered_with_the_distance_of_the_box_or_of_the_settings() {
        let mut e = editor();
        rectangle(&mut e);
        // the selection does not fit
        pick(&mut e, &[5]);
        assert!(!e.can_chamfer_corner());
        e.chamfer_corner();
        assert!(matches!(e.status, Status::Problem(Msg::ChamferHint, _)));
        pick(&mut e, &[5, 6]);
        assert!(e.can_chamfer_corner());
        e.dim_input = "3".to_owned();
        e.chamfer_corner();
        assert!(
            matches!(&e.status, Status::Done(Msg::CornerChamfered, v) if v == &vec!["3".to_owned()]),
            "{:?}",
            e.status
        );
        assert!(e.dim_input.is_empty());
        assert_eq!(e.picked.elements.len(), 1);
        assert_eq!(line_ends(&e, ElementId(5)).1 .0, 37.0);
        // one change of the history
        e.undo();
        assert_eq!(line_ends(&e, ElementId(5)).1 .0, 40.0);
        // an empty box takes the setting
        pick(&mut e, &[5, 6]);
        e.chamfer_corner();
        assert!(
            matches!(&e.status, Status::Done(Msg::CornerChamfered, v) if v == &vec!["2".to_owned()]),
            "{:?}",
            e.status
        );
    }

    #[test]
    fn a_chamfer_that_is_refused_leaves_the_sketch_and_the_history_as_they_were() {
        let mut e = editor();
        rectangle(&mut e);
        let before = e.sketch.clone();
        let can_undo = e.can_undo();
        pick(&mut e, &[5, 6]);
        for text in ["30", "abc", "0", "-2"] {
            e.dim_input = text.to_owned();
            e.chamfer_corner();
            assert!(
                matches!(e.status, Status::Error(_)),
                "{text}: {:?}",
                e.status
            );
            assert_eq!(e.sketch, before, "{text}");
            assert_eq!(e.can_undo(), can_undo, "{text}");
        }
    }

    #[test]
    fn a_line_is_trimmed_at_the_one_that_crosses_it_and_the_end_can_be_chosen() {
        let mut e = editor();
        rectangle(&mut e);
        let line = extra_line(&mut e, -10.0, 10.0, 50.0, 10.0);
        // the right side of the rectangle (x = 40) cuts it: the shorter side, the right one, goes
        pick(&mut e, &[line.0, 6]);
        assert!(e.can_trim_line());
        e.trim_selected_line();
        assert!(
            matches!(e.status, Status::Done(Msg::LineTrimmed, _)),
            "{:?}",
            e.status
        );
        assert_eq!(line_ends(&e, line), ((-10.0, 10.0), (40.0, 10.0)));
        e.undo();
        assert_eq!(line_ends(&e, line), ((-10.0, 10.0), (50.0, 10.0)));
        // with an end chosen, the other side goes
        let Some(Element::Line { a, .. }) = e.sketch.element(line).copied() else {
            panic!();
        };
        pick(&mut e, &[line.0, 6, a.0]);
        assert!(e.can_trim_line());
        e.trim_selected_line();
        assert_eq!(line_ends(&e, line), ((40.0, 10.0), (50.0, 10.0)));
    }

    #[test]
    fn a_trim_that_does_not_fit_or_is_refused_changes_nothing() {
        let mut e = editor();
        rectangle(&mut e);
        let line = extra_line(&mut e, -10.0, 10.0, 30.0, 10.0);
        let before = e.sketch.clone();
        pick(&mut e, &[line.0]);
        assert!(!e.can_trim_line());
        e.trim_selected_line();
        assert!(matches!(e.status, Status::Problem(Msg::TrimHint, _)));
        // a point first, or a line third
        pick(&mut e, &[1, 6]);
        assert!(!e.can_trim_line());
        pick(&mut e, &[line.0, 6, 7]);
        assert!(!e.can_trim_line());
        // the right side of the rectangle is out of the reach of the line: nothing is cut
        pick(&mut e, &[line.0, 6]);
        e.trim_selected_line();
        assert!(matches!(e.status, Status::Error(_)), "{:?}", e.status);
        assert_eq!(e.sketch, before);
    }

    #[test]
    fn a_line_is_extended_to_the_one_it_must_reach() {
        let mut e = editor();
        rectangle(&mut e);
        let line = extra_line(&mut e, -10.0, 10.0, 20.0, 10.0);
        pick(&mut e, &[line.0, 6]);
        assert!(e.can_extend_line());
        e.extend_selected_line();
        assert!(
            matches!(e.status, Status::Done(Msg::LineExtended, _)),
            "{:?}",
            e.status
        );
        assert_eq!(line_ends(&e, line), ((-10.0, 10.0), (40.0, 10.0)));
        e.undo();
        assert_eq!(line_ends(&e, line), ((-10.0, 10.0), (20.0, 10.0)));
        // a line that already reaches it is refused, and so is a selection that does not fit
        let before = e.sketch.clone();
        pick(&mut e, &[5, 6]);
        e.extend_selected_line();
        assert!(matches!(e.status, Status::Error(_)), "{:?}", e.status);
        assert_eq!(e.sketch, before);
        pick(&mut e, &[5]);
        assert!(!e.can_extend_line());
        e.extend_selected_line();
        assert!(matches!(e.status, Status::Problem(Msg::ExtendHint, _)));
    }

    #[test]
    fn a_selection_is_repeated_along_the_line_picked_last() {
        let mut e = editor();
        rectangle(&mut e);
        let seed = e.sketch.add_point(mm(5.0), mm(5.0)).unwrap();
        // the bottom side of the rectangle is the step: 40 mm along the first axis
        pick(&mut e, &[seed.0]);
        assert!(!e.can_linear_pattern());
        pick(&mut e, &[seed.0, 5]);
        assert!(e.can_linear_pattern());
        e.dim_input = "4".to_owned();
        e.linear_pattern_selection();
        assert!(
            matches!(&e.status, Status::Done(Msg::PatternMade, v) if v == &vec!["3".to_owned()]),
            "{:?}",
            e.status
        );
        assert_eq!(e.picked.elements.len(), 3);
        let xs: Vec<f64> = e
            .picked
            .elements
            .iter()
            .map(|id| mm_of(e.sketch.point(*id).unwrap().0))
            .collect();
        assert_eq!(xs, vec![45.0, 85.0, 125.0]);
        e.undo();
        assert_eq!(e.sketch.elements().len(), 9);
        // an empty box takes the setting (3 positions: two copies)
        pick(&mut e, &[seed.0, 5]);
        e.linear_pattern_selection();
        assert!(
            matches!(&e.status, Status::Done(Msg::PatternMade, v) if v == &vec!["2".to_owned()]),
            "{:?}",
            e.status
        );
    }

    #[test]
    fn a_pattern_that_is_refused_leaves_the_sketch_and_the_history_as_they_were() {
        let mut e = editor();
        rectangle(&mut e);
        let seed = e.sketch.add_point(mm(5.0), mm(5.0)).unwrap();
        let before = e.sketch.clone();
        let can_undo = e.can_undo();
        for text in ["1", "abc", "-3", "2.5", "5000"] {
            pick(&mut e, &[seed.0, 5]);
            e.dim_input = text.to_owned();
            e.linear_pattern_selection();
            assert!(
                matches!(e.status, Status::Error(_)),
                "{text}: {:?}",
                e.status
            );
            assert_eq!(e.sketch, before, "{text}");
            assert_eq!(e.can_undo(), can_undo, "{text}");
            pick(&mut e, &[seed.0, 1]);
            e.circular_pattern_selection();
            assert!(
                matches!(e.status, Status::Error(_)),
                "{text}: {:?}",
                e.status
            );
            assert_eq!(e.sketch, before, "{text}");
        }
        // the step line named twice, a line where a point is needed
        pick(&mut e, &[5, 5]);
        assert!(!e.can_linear_pattern());
        pick(&mut e, &[seed.0, 5]);
        assert!(!e.can_circular_pattern());
        e.circular_pattern_selection();
        assert!(matches!(
            e.status,
            Status::Problem(Msg::CircularPatternHint, _)
        ));
    }

    #[test]
    fn a_selection_is_repeated_round_the_point_picked_last() {
        let mut e = editor();
        let centre = e.sketch.add_point(mm(0.0), mm(0.0)).unwrap();
        let seed = e.sketch.add_point(mm(10.0), mm(0.0)).unwrap();
        pick(&mut e, &[seed.0]);
        assert!(!e.can_circular_pattern());
        pick(&mut e, &[seed.0, centre.0]);
        assert!(e.can_circular_pattern());
        e.dim_input = "4".to_owned();
        e.circular_pattern_selection();
        assert!(
            matches!(&e.status, Status::Done(Msg::PatternMade, v) if v == &vec!["3".to_owned()]),
            "{:?}",
            e.status
        );
        let spots: Vec<(f64, f64)> = e
            .picked
            .elements
            .iter()
            .map(|id| {
                let (x, y) = e.sketch.point(*id).unwrap();
                (mm_of(x), mm_of(y))
            })
            .collect();
        assert_eq!(spots, vec![(0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)]);
        e.undo();
        assert_eq!(e.sketch.elements().len(), 2);
        e.redo();
        assert_eq!(e.sketch.elements().len(), 5);
    }

    #[test]
    fn an_outline_is_offset_outwards_or_inwards() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[5, 6, 7, 8]);
        assert!(e.can_offset_outline());
        // the setting, outwards
        e.offset_selection();
        assert!(
            matches!(&e.status, Status::Done(Msg::OutlineOffset, v) if v == &vec!["4".to_owned()]),
            "{:?}",
            e.status
        );
        assert_eq!(e.picked.elements.len(), 4);
        let first = e.picked.elements[0];
        assert_eq!(line_ends(&e, first).0, (-2.0, -2.0));
        e.undo();
        // inwards with a negative number, in the unit of the project
        pick(&mut e, &[5, 6, 7, 8]);
        e.dim_input = "-3,5".to_owned();
        e.offset_selection();
        let first = e.picked.elements[0];
        assert_eq!(line_ends(&e, first).0, (3.5, 3.5));
        assert!(e.dim_input.is_empty());
    }

    #[test]
    fn an_offset_that_does_not_fit_or_is_refused_changes_nothing() {
        let mut e = editor();
        rectangle(&mut e);
        let before = e.sketch.clone();
        let can_undo = e.can_undo();
        pick(&mut e, &[]);
        assert!(!e.can_offset_outline());
        e.offset_selection();
        assert!(matches!(e.status, Status::Problem(Msg::OffsetHint, _)));
        pick(&mut e, &[1, 2]);
        assert!(!e.can_offset_outline());
        pick(&mut e, &[5, 6, 7, 8]);
        for text in ["-13", "0", "abc"] {
            e.dim_input = text.to_owned();
            e.offset_selection();
            assert!(
                matches!(e.status, Status::Error(_)),
                "{text}: {:?}",
                e.status
            );
            assert_eq!(e.sketch, before, "{text}");
            assert_eq!(e.can_undo(), can_undo, "{text}");
        }
        // three sides are not an outline
        pick(&mut e, &[5, 6, 7]);
        e.dim_input.clear();
        e.offset_selection();
        assert!(matches!(e.status, Status::Error(_)));
        assert_eq!(e.sketch, before);
    }

    #[test]
    fn random_texts_are_read_as_a_ratio_or_refused_with_a_fixed_seed() {
        let mut state = 0x4A71_0016_7E57_0123u64;
        let mut next = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        let pieces = [
            "0", "1", "2", "7", "999", "1000", "1001", ":", "/", " ", "-", "x", ".", "00", "٣",
        ];
        let (mut read, mut refused) = (0, 0);
        for _ in 0..3000 {
            let text: String = (0..1 + next(5))
                .map(|_| pieces[next(pieces.len() as u64) as usize])
                .collect();
            match ratio_of(&text) {
                Some((a, b)) => {
                    read += 1;
                    assert!(
                        (1..=1000).contains(&a) && (1..=1000).contains(&b),
                        "{text:?}"
                    );
                    // what was read is what the text says
                    let nums: Vec<u32> = text
                        .split([':', '/'])
                        .map(|p| p.trim().parse().unwrap())
                        .collect();
                    assert_eq!(nums[0], a, "{text:?}");
                    assert_eq!(nums.get(1).copied().unwrap_or(1), b, "{text:?}");
                }
                None => refused += 1,
            }
        }
        assert!(read > 100 && refused > 1000, "{read} {refused}");
    }

    /// Types a point into the entry line and presses Enter.
    fn type_in(e: &mut SketchEditor, text: &str) {
        e.point_input = text.to_owned();
        e.type_point();
    }

    /// Every point of the sketch, in nanometres, in the order they were drawn.
    fn all_points(e: &SketchEditor) -> Vec<[i64; 2]> {
        e.sketch
            .elements()
            .iter()
            .filter_map(|entry| match entry.element {
                Element::Point { x, y } => Some([x.get(), y.get()]),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn typed_points_draw_a_polyline_from_the_origin_and_from_the_last_point() {
        let mut e = editor();
        e.set_tool(Tool::Polyline);
        type_in(&mut e, "0,0");
        assert!(e.point_input.is_empty(), "the box is emptied");
        type_in(&mut e, "@10,0");
        type_in(&mut e, "@0,5");
        // a line from (0, 0) to (10, 0) and one from there to (10, 5)
        assert_eq!(
            all_points(&e),
            vec![[0, 0], [10_000_000, 0], [10_000_000, 5_000_000]]
        );
        assert_eq!(e.last_point_mm(), (10.0, 5.0));
        let lines = e
            .sketch
            .elements()
            .iter()
            .filter(|entry| matches!(entry.element, Element::Line { .. }))
            .count();
        assert_eq!(lines, 2);
        // a polar point from the origin and one from the last point: 10 at 90 degrees is plumb
        e.set_tool(Tool::Point);
        type_in(&mut e, "10<90");
        assert_eq!(all_points(&e).last(), Some(&[0, 10_000_000]));
        type_in(&mut e, "@10<0");
        assert_eq!(all_points(&e).last(), Some(&[10_000_000, 10_000_000]));
        // units and a semicolon for a comma that is a decimal mark
        type_in(&mut e, "0,5; 2,5");
        assert_eq!(all_points(&e).last(), Some(&[500_000, 2_500_000]));
        // the drawing can be undone, point by point
        assert!(e.can_undo());
    }

    #[test]
    fn a_text_that_is_not_a_point_changes_nothing_and_is_kept_to_be_corrected() {
        let mut e = editor();
        // the Select tool draws nothing: the status says to choose a tool
        type_in(&mut e, "1,1");
        assert!(e.status.is_problem());
        assert_eq!(e.point_input, "1,1");
        assert!(all_points(&e).is_empty());
        e.set_tool(Tool::Point);
        for text in ["", "abc", "1", "1,2,3", "@", "1<", "<45", "1e999 mm,0"] {
            type_in(&mut e, text);
            assert!(e.status.is_problem(), "{text:?}");
            assert_eq!(e.point_input, text);
            assert!(all_points(&e).is_empty(), "{text:?}");
        }
        // a point beyond the range of lengths is refused with its code
        type_in(&mut e, "2000000000 m,0");
        match &e.status {
            Status::Error(err) => assert_eq!(err.code(), "PHOENIX-CAD-001"),
            other => panic!("{other:?}"),
        }
        assert!(all_points(&e).is_empty());
        // correcting the text places it
        type_in(&mut e, "3,4");
        assert_eq!(all_points(&e), vec![[3_000_000, 4_000_000]]);
        assert!(!e.status.is_problem());
    }

    #[test]
    fn the_new_sketch_forgets_the_typed_text_and_the_last_point() {
        let mut e = editor();
        e.set_tool(Tool::Point);
        type_in(&mut e, "7,7");
        e.point_input = "pending".to_owned();
        e.new_sketch();
        assert!(e.point_input.is_empty());
        assert_eq!(e.last_point_mm(), (0.0, 0.0));
        e.set_tool(Tool::Point);
        type_in(&mut e, "@1,1");
        assert_eq!(all_points(&e), vec![[1_000_000, 1_000_000]]);
    }

    #[test]
    fn a_seeded_family_of_typed_sequences_places_the_sums_of_its_steps() {
        let mut seed = 0x7e47_3d01u64;
        let mut next = move |n: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for case in 0..30 {
            let mut e = editor();
            e.set_tool(Tool::Point);
            let mut at = [0i64, 0i64];
            let mut want: Vec<[i64; 2]> = Vec::new();
            for step in 0..1 + next(8) {
                let (dx, dy) = (next(41) as i64 - 20, next(41) as i64 - 20);
                if step == 0 {
                    type_in(&mut e, &format!("{dx},{dy}"));
                    at = [dx * 1_000_000, dy * 1_000_000];
                } else {
                    type_in(&mut e, &format!("@{dx},{dy}"));
                    at = [at[0] + dx * 1_000_000, at[1] + dy * 1_000_000];
                }
                want.push(at);
                assert!(!e.status.is_problem(), "case {case} step {step}");
            }
            assert_eq!(all_points(&e), want, "case {case}");
        }
    }

    #[test]
    fn undoing_after_a_variable_changed_keeps_the_dimension_with_the_variable() {
        let mut e = editor();
        rectangle(&mut e);
        pick(&mut e, &[1]);
        e.add_constraint(ConstraintTool::Fixed);
        pick(&mut e, &[5]);
        e.add_dimension(DimTool::Length);
        let id = e.constraint_rows().pop().unwrap().id;
        let mut vars = Variables::new();
        vars.set("width", mm(30.0)).unwrap();
        e.set_variables(&vars);
        e.edit_dimension(id, "width / 2 + 5 mm");
        e.edit_dimension(id, "width / 2 + 6 mm");
        vars.set("width", mm(60.0)).unwrap();
        e.set_variables(&vars);
        e.undo();
        let row = e.constraint_rows().pop().unwrap();
        assert_eq!(row.edit.as_deref(), Some("width / 2 + 5 mm"));
        assert_eq!(row.value.as_deref(), Some("35"));
    }
}
