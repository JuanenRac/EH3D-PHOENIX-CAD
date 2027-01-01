// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/window.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The state of the window and everything it decides without a screen: the project that is open,
//! the tree of the model, the fields of the properties, what an edit does, the history of the
//! changes, the views and the texts of the status bar. The sketches of the project (kept in its file
//! and used by the extrusions and pockets) are part of the recipe it edits.
//!
//! The window (`gui`) only draws this state and passes on what the person does. An edit is a
//! transaction: the new recipe is built first and the change is kept only when the model accepts
//! it, so a refused value leaves the project exactly as it was.

mod follow;
mod link;
mod mates;
mod part_patterns;
mod scalars;
mod sections;
mod steps;
mod variants;
mod versions;

pub use follow::LinkRow;
#[cfg(feature = "gui")]
pub(crate) use link::{ask_in_background, ServerAsk, ServerTold};
pub use variants::{StepChoice, VariantCheck, VariantFile, VariantRow, VariantStepRow};

use crate::assembly::{Dim, Edge, Mate, MateKind, Report};
use crate::body::{Built, Step, StepState};
use crate::catalog::{self, Axis, Kind as PartKind, Library, Orientation, PartInstance, Shape};
use crate::config::Settings;
use crate::drag::{self, Drawn, Plane};
use crate::eh3dfile;
use crate::enclosure::{
    Edging, Enclosure, EnclosureParams, Face, Hole, HoleStyle, Id, Operation, Treatment,
};
use crate::export::{self, Format};
use crate::expr::{parse, Constants, Names, Value};
use crate::featuredag::HistorySettings;
use crate::fins::{FinAxis, FinSet};
use crate::fit::{check_fit, Envelope, FitReport};
use crate::history::History;
use crate::lang::{fill, Lang, Msg};
use crate::mass::mass_micrograms;
use crate::measure::{self, Geometry, Label, Measurement, Quantity, Reference};
use crate::mechanical::{element_of, Mechanical};
use crate::messages;
use crate::mount::{Lid, Post};
use crate::parametric::{ParamModel, Parameter};
use crate::pattern::{Layout, PatternOp, Seed};
use crate::plans::panel::PlanState;
use crate::plans::settings::SheetSettings;
use crate::profile::ProfileLimits;
use crate::project::{Document, ProjectUnits, MAX_UNIT_DECIMALS};
use crate::scad::mm_text;
use crate::scene::{
    face_plane, floor_plane, mm, outer_size, post_centre, project_with, references, scene_with,
    BoardBox, Camera, Fit, Frame, Highlight, Kind, Line2, Mapping, Point3, Segment,
};
use crate::sketch::file as sketch_file;
use crate::sketch::settings::SketchSettings;
use crate::sketch::{check_sketch_name, ElementId, Sketch};
use crate::store;
use crate::swept::SweptSpec;
use crate::turned::TurnedSpec;
use crate::uiconfig::UiSettings;
use crate::units::{format_angle, format_length, parse_angle, parse_length, Angle, Count, Unit};
use crate::vars::{Param, VarKind, VarValue, Variables};
use crate::{CadError, Length};
use eh3d_project::suiteview;
use std::path::{Path, PathBuf};

/// The extensions of the project files that the window opens and writes.
pub const PROJECT_EXTENSIONS: [&str; 2] = ["phoenixproj", "eh3d"];

/// What is selected in the tree of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// Nothing.
    Nothing,
    /// The dimensions of the box.
    Body,
    /// A hole of a face: the index of its step.
    Hole(usize),
    /// A post: the index of its step.
    Post(usize),
    /// The treatment of the edges: the index of its step.
    Edging(usize),
    /// The fixing of the lid: the index of its step.
    Lid(usize),
    /// An extrusion or a pocket: the index of its step.
    Feature(usize),
    /// A pattern of holes or posts: the index of its step.
    Pattern(usize),
    /// A set of cooling fins: the index of its step.
    Fins(usize),
    /// A part of the catalog placed in the model: the index of its step.
    Part(usize),
    /// A mate between two placed parts: the index of its step.
    Mate(usize),
    /// A turned body: the index of its step.
    Turned(usize),
    /// A swept body: the index of its step.
    Swept(usize),
    /// A part of the open library, which is not in the model: its place in the library.
    CatalogPart(usize),
    /// A step that has no editor of its own: its index.
    Other(usize),
    /// A screw hole of the lid, by its position in the list the lid derives.
    Screw(usize),
    /// The envelope that is checked against the box.
    Fit,
    /// The sheet of variables.
    Sheet,
}

/// A step that the person can add from the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewStep {
    /// A hole in a face.
    Hole,
    /// A post on the floor.
    Post,
    /// The treatment of the edges.
    Edging,
    /// An extrusion of a sketch of the project.
    Extrude,
    /// A pocket of a sketch of the project.
    Pocket,
    /// A pattern of holes in a face.
    HolePattern,
    /// A pattern of posts on the floor.
    PostPattern,
    /// A set of cooling fins on a face.
    Fins,
    /// The part of the open library that is chosen, placed in the model.
    Part,
    /// A mate between the selected part and the one before it, of the kind the settings say.
    Mate,
    /// A sketch of the project turned about an axis, as a body of its own.
    Turned,
    /// The profile of a sketch of the project swept along the path of another, as a body.
    Swept,
}

/// A row of the sheet of variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRow {
    /// The name of the variable.
    pub name: String,
    /// The value as text, in the unit of the settings.
    pub text: String,
    /// The value that was calculated when the variable holds a length; zero when it holds a number
    /// or an angle (see `kind`; the value is in `text`).
    pub value: Length,
    /// What the variable holds.
    pub kind: VarKind,
    /// The parameters of the box that depend on the variable, directly or through other
    /// parameters, in the order of the fields.
    pub used_by: Vec<Param>,
}

/// The names an expression of a variable sees: the other variables, then the constants.
struct VariableNames<'a> {
    vars: &'a Variables,
    constants: &'a Constants,
}

impl Names for VariableNames<'_> {
    fn lookup(&self, name: &str) -> Option<Value> {
        self.vars
            .get_value(name)
            .map(VarValue::to_value)
            .or_else(|| self.constants.get(name))
    }
}

impl Selection {
    /// The index of the step that this selection is, when it is a step.
    pub fn step(self) -> Option<usize> {
        match self {
            Selection::Hole(i)
            | Selection::Post(i)
            | Selection::Edging(i)
            | Selection::Lid(i)
            | Selection::Feature(i)
            | Selection::Pattern(i)
            | Selection::Fins(i)
            | Selection::Part(i)
            | Selection::Mate(i)
            | Selection::Turned(i)
            | Selection::Swept(i)
            | Selection::Other(i) => Some(i),
            Selection::Nothing
            | Selection::Body
            | Selection::CatalogPart(_)
            | Selection::Screw(_)
            | Selection::Fit
            | Selection::Sheet => None,
        }
    }
}

/// What a field of the properties edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A parameter of the box.
    Param(Param),
    /// The name of a hole or a post.
    Name,
    /// The face of a hole.
    Face,
    /// The position `u` of a hole.
    U,
    /// The position `v` of a hole.
    V,
    /// The diameter of a hole.
    Diameter,
    /// The position `x` of a post.
    PostX,
    /// The position `y` of a post.
    PostY,
    /// The diameter of a post.
    PostOuter,
    /// The height of a post.
    PostHeight,
    /// The diameter of the bore of a post.
    BoreDiameter,
    /// The depth of the bore of a post.
    BoreDepth,
    /// The treatment of one group of edges (0 vertical, 1 lid, 2 floor).
    EdgeKind(usize),
    /// The size of the treatment of one group of edges.
    EdgeSize(usize),
    /// The diameter of the screw holes of the lid.
    LidHole,
    /// The clearance of the lip of the lid.
    LidClearance,
    /// The thickness of the lip.
    LipThickness,
    /// The depth of the lip.
    LipDepth,
    /// One side of the envelope that is checked (0 length, 1 width, 2 height).
    Fit(usize),
    /// The sketch an extrusion or a pocket is made from.
    Sketch,
    /// The height of an extrusion.
    Height,
    /// The depth of a pocket, or that it goes through.
    PocketDepth,
    /// The outlines of a sketch that an extrusion or a pocket takes.
    Outlines,
    /// The draft angle of an extrusion or a pocket, in degrees.
    Taper,
    /// How a pattern is laid out: along a line or round a centre.
    PatternLayout,
    /// How many positions a pattern has.
    PatternCount,
    /// The step of a line of positions along `u` (or `x`).
    StepU,
    /// The step of a line of positions along `v` (or `y`).
    StepV,
    /// The centre of a circle of positions, along `u` (or `x`).
    CenterU,
    /// The centre of a circle of positions, along `v` (or `y`).
    CenterV,
    /// The angle between two positions of a circle.
    StepAngle,
    /// The direction the fins of a set run.
    FinDirection,
    /// How many fins a set has.
    FinCount,
    /// The thickness of a fin.
    FinThickness,
    /// The height of a fin.
    FinHeight,
    /// The distance from the middle of one fin to the middle of the next.
    FinPitch,
    /// Where the middle of the first fin is, across the direction the fins run.
    FinFirst,
    /// Where the fins start, along the direction they run.
    FinStart,
    /// The length of a fin.
    FinLength,
    /// The surface of the fins and the face between them (read only).
    FinArea,
    /// The estimate of the heat the fins give to still air (read only).
    FinPower,
    /// The library and the part a placed part came from (read only).
    PartLibrary,
    /// The kind of a part (read only).
    PartKind,
    /// The material of a part (read only).
    PartMaterial,
    /// The position `x` of a placed part.
    PartX,
    /// The position `y` of a placed part.
    PartY,
    /// The position `z` of a placed part.
    PartZ,
    /// The direction the length of a placed part runs along.
    PartDirection,
    /// The roll of a placed part about its length, in degrees.
    PartRoll,
    /// The length a placed profile is cut to.
    PartCut,
    /// The size of a part in the model (read only).
    PartSize,
    /// The volume of the material of a part (read only).
    PartVolume,
    /// The mass of a part (read only).
    PartMass,
    /// The part a mate is relative to (typed as its name).
    MateA,
    /// The part a mate places (typed as its name).
    MateB,
    /// The kind of a mate.
    MateKind,
    /// The side of the fixed part that a gap puts the placed part on.
    MateDirection,
    /// The air between the two faces of a gap.
    MateDistance,
    /// The axis across the plane of an alignment.
    MateAxis,
    /// The faces an alignment puts on one plane.
    MateEdge,
    /// How far the middles of the two parts of an offset are apart.
    MateOffset,
    /// The position of the plane of a symmetry.
    MatePlane,
    /// The roll of the placed part relative to the fixed one, for a turn, in degrees.
    MateTurn,
    /// The fraction of the fixed part, in thousandths, for a proportion.
    MateProportion,
    /// Where a part really is once its mates are applied (read only).
    PartPlaced,
    /// The parts that share volume with a part (read only).
    PartConflicts,
    /// The axis of the sketch a turned body is turned about.
    TurnedAxis,
    /// The turn of a turned body, in degrees.
    TurnedAngle,
    /// The material of a turned or a swept body.
    TurnedMaterial,
    /// The sketch that draws the path of a swept body.
    SweptPath,
}

/// How a field is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Typed text.
    Text,
    /// One of a list: the value that is kept and the words that name it.
    Choice(Vec<(&'static str, Msg)>),
}

/// A field of the panel of properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// What it edits.
    pub key: Key,
    /// The words that name it.
    pub label: Msg,
    /// The value as text.
    pub text: String,
    /// What the value calculates to, when it is a formula (empty otherwise).
    pub note: String,
    /// How it is edited.
    pub input: Input,
    /// Whether it can be changed.
    pub editable: bool,
}

/// How a step of the tree stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// It was applied.
    Normal,
    /// It is suppressed.
    Suppressed,
    /// The model refused it.
    Failed,
    /// It is after the tip.
    AfterTip,
}

/// A line of the tree of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeItem {
    /// What it selects.
    pub selection: Selection,
    /// The name shown.
    pub label: String,
    /// How it stands.
    pub mark: Mark,
}

/// A group of the tree of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeGroup {
    /// The words that name the group.
    pub title: Msg,
    /// Its lines.
    pub items: Vec<TreeItem>,
}

/// What the status bar says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Nothing happened yet.
    Ready,
    /// Something was done: the sentence and its values.
    Done(Msg, Vec<String>),
    /// Something was refused: the sentence and its values.
    Problem(Msg, Vec<String>),
    /// The library refused something: its error.
    Error(CadError),
}

/// The text of an error in a language: the code, the title in that language and, when the
/// library gave one, the detail it wrote (in English).
pub fn error_text(error: &CadError, lang: Lang) -> String {
    let code = error.code();
    let title = messages::message(code, lang.code()).unwrap_or("");
    let full = error.to_string();
    match full.split_once(": ") {
        Some((_, detail)) if !detail.is_empty() => format!("{code} {title} ({detail})"),
        _ => format!("{code} {title}"),
    }
}

impl Status {
    /// The text in a language.
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Status::Ready => Msg::Ready.tr(lang).to_string(),
            Status::Done(message, values) | Status::Problem(message, values) => {
                let values: Vec<&str> = values.iter().map(String::as_str).collect();
                fill(message.tr(lang), &values)
            }
            Status::Error(error) => error_text(error, lang),
        }
    }

    /// Whether it is a refusal.
    pub fn is_problem(&self) -> bool {
        matches!(self, Status::Problem(..) | Status::Error(_))
    }
}

/// What the status bar measures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// The outer size of the box.
    pub outer: [Length; 3],
    /// The inner size.
    pub inner: [Length; 3],
    /// The volume of the material of the empty box, in cubic nanometres, plus the extrusions and
    /// minus the pockets.
    pub material_nm3: i128,
    /// How many steps the model refused.
    pub failed: usize,
    /// Whether the envelope fits, and the room left.
    pub fit: FitReport,
    /// Whether the envelope is the board of the project (otherwise it is the one typed).
    pub fit_from_board: bool,
    /// Which placed parts share volume (`None` when the check could not be made).
    pub interference: Option<Report>,
    /// Why that check could not be made.
    pub interference_error: Option<CadError>,
}

/// The two views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    /// The 3D view.
    Iso,
    /// The plan.
    Plan,
}

/// The point of view of one view and what the mouse does to it.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewControl {
    /// The point of view.
    pub camera: Camera,
    /// The zoom over the size that fits the pane.
    pub zoom: f64,
    /// The movement of the drawing, in pixels.
    pub pan: (f64, f64),
    home: Camera,
    zoom_min: f64,
    zoom_max: f64,
}

impl ViewControl {
    /// A view that starts at `camera` and zooms between the two limits.
    pub fn new(camera: Camera, zoom_min: f64, zoom_max: f64) -> ViewControl {
        ViewControl {
            camera,
            zoom: 1.0,
            pan: (0.0, 0.0),
            home: camera,
            zoom_min,
            zoom_max,
        }
    }

    /// Turns the view for a drag of `dx` and `dy` pixels at `speed` degrees for each pixel.
    pub fn rotate(&mut self, dx: f64, dy: f64, speed: f64) {
        let yaw = self.camera.yaw + dx * speed;
        self.camera.yaw = (yaw + 180.0).rem_euclid(360.0) - 180.0;
        self.camera.pitch = (self.camera.pitch + dy * speed).clamp(0.0, 90.0);
    }

    /// Multiplies the zoom by `factor`, inside the limits.
    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(self.zoom_min, self.zoom_max);
    }

    /// Moves the drawing by `dx` and `dy` pixels.
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.pan = (self.pan.0 + dx, self.pan.1 + dy);
    }

    /// Goes back to the point of view the view started at.
    pub fn reset(&mut self) {
        self.camera = self.home;
        self.zoom = 1.0;
        self.pan = (0.0, 0.0);
    }
}

/// What a click in the views does besides turning and moving them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureTool {
    /// Nothing is measured: a press on a hole or a post drags it.
    Off,
    /// The distance between two points or edges.
    Distance,
    /// The angle between two edges or between three points.
    Angle,
}

/// What a pick may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Any,
    Points,
    Edges,
}

/// A hole or a post that is being dragged.
#[derive(Debug, Clone)]
struct Drag {
    /// The view the pointer is in.
    view: ViewKind,
    /// The index of its step.
    step: usize,
    /// Its name.
    name: String,
    /// The recipe when the drag started, which a cancel goes back to.
    before: Mechanical,
    /// Whether the project had unsaved changes when the drag started.
    was_dirty: bool,
    /// The plane its position is a point of.
    plane: Plane,
    /// How far its centre was from the pointer when it was picked, on the plane.
    offset: (f64, f64),
    /// Whether it has moved from where it was picked.
    moved: bool,
}

/// A hole or a post that can be picked.
struct Candidate {
    step: usize,
    name: String,
    plane: Plane,
    /// The position on the plane.
    centre: (f64, f64),
    /// Where its centre is drawn.
    at: Point3,
    is_hole: bool,
}

/// The window: the project and everything the person sees of it.
#[derive(Debug, Clone)]
pub struct Window {
    /// The language of the texts.
    pub lang: Lang,
    /// The settings of the library.
    pub settings: Settings,
    /// The settings of the window.
    pub ui: UiSettings,
    /// The file the project was opened from or saved to.
    pub path: Option<PathBuf>,
    /// True when the project has a part this program does not understand: it is not edited.
    pub read_only: bool,
    /// True when the project has changes that are not saved.
    pub dirty: bool,
    /// The project file of the suite a write was refused for because another program saved it
    /// since it was read here, until the person chooses what to do.
    pub changed: Option<PathBuf>,
    /// The file of the suite with an encrypted branch that waits for its password: the window asks for it and opens the file when it is given.
    pub pending_unlock: Option<crate::suitewin::Unlock>,
    /// The file whose branches the person unlocked with a password in this window: the password lives in memory only while it is the open
    /// project, and is wiped when another project takes its place.
    pub(crate) unlocked_file: Option<PathBuf>,
    /// True when the project in the window came from (or was written into) an encrypted branch:
    /// it stays so under another name, until another project takes its place.
    pub from_encrypted: bool,
    /// The name and the tag of the version of the server this window opened or saved, or was told about.
    pub(crate) server_seen: Option<(String, String)>,
    /// The drawing and the sketch name an import was refused for because the project has that name.
    import_asked: Option<(PathBuf, String)>,
    /// The project file of the suite the window read or saved, with its mark at that moment.
    seen: Option<(PathBuf, String)>,
    /// The plain project files the window read or saved, to notice that another program changed one.
    outside: crate::outside::Seen,
    /// The recipe of the box.
    pub mech: Mechanical,
    /// What is selected in the tree.
    pub selection: Selection,
    /// The fields of the properties of the selection.
    pub fields: Vec<Field>,
    /// What the status bar says.
    pub status: Status,
    /// The 3D view.
    pub view3d: ViewControl,
    /// The plan.
    pub plan: ViewControl,
    /// What the status bar measures.
    pub info: Info,
    /// The envelope checked when the project has no board.
    pub manual: [Length; 3],
    /// The settings of the sketches: the limits of their outlines and of the domain of the file.
    pub sketch_settings: SketchSettings,
    /// The sketch the next extrusion or pocket is made from (the first one when it is none).
    pub active_sketch: Option<String>,
    /// Whether a dragged hole or post snaps to the grid of the settings.
    pub snap_to_grid: bool,
    /// The measurement tool that is on.
    pub measure_tool: MeasureTool,
    /// The format the export dialog is on.
    pub export_format: Format,
    /// Whether the box to write over an existing file is ticked.
    pub export_overwrite: bool,
    /// Whether the solid is exported as the model for fabrication (holes widened by the printer
    /// profile). Off unless it is asked for.
    pub export_fabrication: bool,
    /// The settings of the drawing sheets.
    pub sheet_settings: SheetSettings,
    /// The library of parts that is open, when one is.
    pub library: Option<Library>,
    /// The unit and the decimals of the settings, which a project without units of its own follows.
    base_units: (Unit, u32),
    /// The part of the library the next part added is made from (its place in the library).
    pub catalog_choice: usize,
    measurements: Vec<Measurement>,
    pending: Vec<Reference>,
    drag: Option<Drag>,
    document: Document,
    /// The limits under which the history of features of a project is read.
    pub history_settings: HistorySettings,
    history: History<Mechanical>,
    built: Built,
}

/// What a state kept for undo costs: the length of its text form, which grows with the steps,
/// the sketches and the variants it holds.
fn mechanical_cost(state: &Mechanical) -> usize {
    format!("{state:?}").len()
}

fn param_msg(param: Param) -> Msg {
    match param {
        Param::InnerLength => Msg::FieldInnerLength,
        Param::InnerWidth => Msg::FieldInnerWidth,
        Param::InnerHeight => Msg::FieldInnerHeight,
        Param::Wall => Msg::FieldWall,
        Param::Floor => Msg::FieldFloor,
        Param::Lid => Msg::FieldLid,
        Param::EdgeMargin => Msg::FieldEdgeMargin,
        Param::MinWeb => Msg::FieldMinWeb,
    }
}

/// The words that name a format of export.
pub fn format_msg(format: Format) -> Msg {
    match format {
        Format::Script => Msg::ExportScript,
        Format::Step => Msg::ExportStep,
        Format::Stl => Msg::ExportStl,
        Format::DxfTop => Msg::ExportDxfTop,
        Format::DxfFront => Msg::ExportDxfFront,
        Format::DxfSide => Msg::ExportDxfSide,
        Format::DxfSheet => Msg::ExportDxfSheet,
        Format::SvgTop => Msg::ExportSvgTop,
        Format::SvgFront => Msg::ExportSvgFront,
        Format::SvgSide => Msg::ExportSvgSide,
        Format::SvgSheet => Msg::ExportSvgSheet,
        Format::PdfSheet => Msg::ExportPdfSheet,
        Format::Report => Msg::ExportReport,
        Format::Bill => Msg::ExportBill,
        Format::Obj => Msg::ExportObj,
        Format::ThreeMf => Msg::ExportThreeMf,
        Format::Order => Msg::ExportOrder,
        Format::Glb => Msg::ExportGlb,
    }
}

/// The word that names a kind of part.
pub fn kind_msg(kind: PartKind) -> Msg {
    match kind {
        PartKind::Profile => Msg::KindProfile,
        PartKind::Screw => Msg::KindScrew,
        PartKind::Bracket => Msg::KindBracket,
    }
}

/// The words that name a face.
pub fn face_msg(face: Face) -> Msg {
    match face {
        Face::Front => Msg::FaceFront,
        Face::Back => Msg::FaceBack,
        Face::Left => Msg::FaceLeft,
        Face::Right => Msg::FaceRight,
        Face::Top => Msg::FaceTop,
        Face::Bottom => Msg::FaceBottom,
    }
}

fn face_choices() -> Vec<(&'static str, Msg)> {
    Face::ALL.iter().map(|f| (f.name(), face_msg(*f))).collect()
}

fn edge_choices() -> Vec<(&'static str, Msg)> {
    vec![
        ("sharp", Msg::EdgeSharp),
        ("round", Msg::EdgeRound),
        ("chamfer", Msg::EdgeChamfer),
    ]
}

fn treatment_name(t: Treatment) -> &'static str {
    match t {
        Treatment::Sharp => "sharp",
        Treatment::Round(_) => "round",
        Treatment::Chamfer(_) => "chamfer",
    }
}

fn edge_at(edging: &Edging, index: usize) -> Treatment {
    match index {
        0 => edging.vertical,
        1 => edging.top,
        _ => edging.bottom,
    }
}

fn set_edge(edging: &mut Edging, index: usize, treatment: Treatment) {
    match index {
        0 => edging.vertical = treatment,
        1 => edging.top = treatment,
        _ => edging.bottom = treatment,
    }
}

fn edge_msg(index: usize) -> Msg {
    match index {
        0 => Msg::FieldVertical,
        1 => Msg::FieldTopEdges,
        _ => Msg::FieldBottomEdges,
    }
}

/// The name a step is shown with: its own, or the one of what it adds.
pub fn step_label(step: &Step) -> String {
    if !step.name.is_empty() {
        return step.name.clone();
    }
    match &step.op {
        Operation::AddHole { hole, .. } | Operation::ReplaceHole { hole, .. } => hole.name.clone(),
        Operation::AddPost { post, .. } | Operation::ReplacePost { post, .. } => post.name.clone(),
        Operation::AddPattern { pattern, .. } => pattern.name().to_string(),
        Operation::AddFins { fins, .. } => fins.name.clone(),
        Operation::AddPart { part, .. } => part.name.clone(),
        Operation::AddTurned { turned, .. } => turned.name.clone(),
        Operation::AddSwept { swept, .. } => swept.name.clone(),
        _ => "-".to_string(),
    }
}

fn the_selection_of(index: usize, step: &Step) -> Selection {
    match &step.op {
        Operation::AddHole { .. } => Selection::Hole(index),
        Operation::AddPost { .. } => Selection::Post(index),
        Operation::SetEdging(_) => Selection::Edging(index),
        Operation::SetLid(Some(_)) => Selection::Lid(index),
        Operation::Extrude { .. } | Operation::Pocket { .. } => Selection::Feature(index),
        Operation::AddPattern { .. } => Selection::Pattern(index),
        Operation::AddFins { .. } => Selection::Fins(index),
        Operation::AddPart { .. } => Selection::Part(index),
        Operation::AddMate { .. } => Selection::Mate(index),
        Operation::AddTurned { .. } => Selection::Turned(index),
        Operation::AddSwept { .. } => Selection::Swept(index),
        _ => Selection::Other(index),
    }
}

fn mark_of(state: Option<&StepState>) -> Mark {
    match state {
        Some(StepState::Suppressed) => Mark::Suppressed,
        Some(StepState::Failed(_)) => Mark::Failed,
        Some(StepState::AfterTip) => Mark::AfterTip,
        Some(StepState::Valid) | None => Mark::Normal,
    }
}

fn refusal() -> CadError {
    CadError::ValueOutOfRange("field")
}

impl Window {
    /// A window with a new project: the box of the settings, no steps.
    pub fn new(lang: Lang, settings: Settings, ui: UiSettings) -> Result<Window, CadError> {
        let mech = Mechanical::new(ParamModel::new(ui.new_box)?, Variables::new());
        let built = mech.build(&settings.constants, &settings.expr)?;
        let manual = ui.fit;
        let base_units = (settings.unit, settings.decimals);
        let mut window = Window {
            lang,
            base_units,
            view3d: ViewControl::new(
                Camera {
                    yaw: ui.yaw,
                    pitch: ui.pitch,
                },
                ui.zoom_min,
                ui.zoom_max,
            ),
            plan: ViewControl::new(Camera::TOP, ui.zoom_min, ui.zoom_max),
            snap_to_grid: ui.drag.snap,
            measure_tool: MeasureTool::Off,
            export_format: ui.export.format,
            export_overwrite: ui.export.overwrite,
            export_fabrication: false,
            sheet_settings: SheetSettings::defaults(),
            library: None,
            catalog_choice: 0,
            measurements: Vec::new(),
            pending: Vec::new(),
            drag: None,
            history: History::new(settings.undo_depth)
                .with_budget(settings.undo_budget, mechanical_cost),
            changed: None,
            pending_unlock: None,
            unlocked_file: None,
            from_encrypted: false,
            server_seen: None,
            import_asked: None,
            seen: None,
            outside: crate::outside::Seen::default(),
            info: Info {
                outer: [Length::ZERO; 3],
                inner: [Length::ZERO; 3],
                material_nm3: 0,
                failed: 0,
                fit: check_fit(
                    &built.enclosure,
                    &Envelope {
                        length: manual[0],
                        width: manual[1],
                        height: manual[2],
                    },
                    Length::ZERO,
                ),
                fit_from_board: false,
                interference: None,
                interference_error: None,
            },
            settings,
            ui,
            path: None,
            read_only: false,
            dirty: false,
            mech,
            selection: Selection::Body,
            fields: Vec::new(),
            status: Status::Ready,
            manual,
            sketch_settings: SketchSettings::defaults(),
            history_settings: HistorySettings::defaults(),
            active_sketch: None,
            document: Document::new(),
            built,
        };
        window.refresh();
        Ok(window)
    }

    /// Reads the limits of the history of features from a settings file.
    pub fn use_history_config(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.history_settings = HistorySettings::with_user_config(&text)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(())
    }

    /// Reads the settings of the drawing sheets from a settings file.
    pub fn use_sheet_config(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.sheet_settings = SheetSettings::with_user_config(&text)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(())
    }

    /// A panel of the drawing sheet, on no project yet, with the settings of this window.
    pub fn plan_state(&self) -> PlanState {
        PlanState::new(
            self.sheet_settings.clone(),
            self.settings.clone(),
            self.history_settings.clone(),
            self.sketch_settings.clone(),
        )
    }

    /// Starts a new project with the box of the settings.
    pub fn new_project(&mut self) {
        self.start_project();
        if matches!(self.status, Status::Done(..)) {
            self.release_passwords();
        }
    }

    fn start_project(&mut self) {
        let fresh = Mechanical::new(
            match ParamModel::new(self.ui.new_box) {
                Ok(model) => model,
                Err(e) => {
                    self.status = Status::Error(e);
                    return;
                }
            },
            Variables::new(),
        );
        let built = match fresh.build(&self.settings.constants, &self.settings.expr) {
            Ok(built) => built,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };
        self.mech = fresh;
        self.built = built;
        self.document = Document::new();
        (self.settings.unit, self.settings.decimals) = self.base_units;
        self.path = None;
        self.from_encrypted = false;
        self.changed = None;
        self.seen = None;
        self.server_seen = None;
        self.read_only = false;
        self.dirty = false;
        self.history.clear();
        self.selection = Selection::Body;
        self.manual = self.ui.fit;
        self.status = Status::Done(Msg::NewProject, Vec::new());
        self.refresh();
        self.clear_measurements();
    }

    /// The built model.
    pub fn enclosure(&self) -> &Enclosure {
        &self.built.enclosure
    }

    /// What the model did with each step.
    pub fn states(&self) -> &[StepState] {
        &self.built.states
    }

    /// The parameters of the box as calculated.
    pub fn params(&self) -> EnclosureParams {
        *self.built.enclosure.params()
    }

    /// Whether a change can be undone.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Whether a change can be redone.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The names of the changes that can be undone, the oldest first.
    pub fn undo_names(&self) -> Vec<&str> {
        self.history.undo_names()
    }

    /// The names of the changes that can be redone, the next one last.
    pub fn redo_names(&self) -> Vec<&str> {
        self.history.redo_names()
    }

    fn unit_text(&self, length: Length) -> String {
        format_length(length, self.settings.unit, self.settings.decimals)
    }

    /// A length as typed: with its unit, or without one, in the unit of the settings.
    pub fn parse_text(&self, text: &str) -> Result<Length, CadError> {
        let t = text.trim();
        if t.chars().any(char::is_alphabetic) {
            parse_length(t)
        } else {
            parse_length(&format!("{t} {}", self.settings.unit.suffix()))
        }
    }

    /// Builds a recipe with the settings of the window, the limits of the profiles of the sketches
    /// among them.
    fn rebuild(&self, mech: &Mechanical) -> Result<Built, CadError> {
        mech.build_with_limits(
            &self.settings.constants,
            &self.settings.expr,
            Some(ProfileLimits::from_settings(&self.sketch_settings)),
            Some(self.settings.design),
        )
    }

    /// Changes the settings of the sketches and builds the project again with them.
    pub fn set_sketch_settings(&mut self, settings: SketchSettings) {
        self.sketch_settings = settings;
        if let Ok(built) = self.rebuild(&self.mech) {
            self.built = built;
            self.refresh();
        }
    }

    // -----------------------------------------------------------------------------------------
    // The tree and the selection
    // -----------------------------------------------------------------------------------------

    /// The tree of the model.
    pub fn tree(&self) -> Vec<TreeGroup> {
        let lang = self.lang;
        let mut holes = Vec::new();
        let mut posts = Vec::new();
        let mut patterns = Vec::new();
        let mut fins = Vec::new();
        let mut parts = Vec::new();
        let mut mates = Vec::new();
        let mut turned = Vec::new();
        let mut swept = Vec::new();
        let mut edges = Vec::new();
        let mut lids = Vec::new();
        let mut features = Vec::new();
        let mut others = Vec::new();
        for (i, step) in self.mech.steps.iter().enumerate() {
            let selection = the_selection_of(i, step);
            let item = TreeItem {
                selection,
                label: step_label(step),
                mark: mark_of(self.built.states.get(i)),
            };
            match selection {
                Selection::Hole(_) => holes.push(item),
                Selection::Post(_) => posts.push(item),
                Selection::Pattern(_) => patterns.push(item),
                Selection::Fins(_) => fins.push(item),
                Selection::Part(_) => parts.push(item),
                Selection::Mate(_) => mates.push(item),
                Selection::Turned(_) => turned.push(item),
                Selection::Swept(_) => swept.push(item),
                Selection::Edging(_) => edges.push(item),
                Selection::Lid(_) => lids.push(item),
                Selection::Feature(_) => features.push(item),
                _ => others.push(item),
            }
        }
        let screws: Vec<TreeItem> = self
            .built
            .enclosure
            .lid_holes()
            .iter()
            .enumerate()
            .map(|(k, hole)| TreeItem {
                selection: Selection::Screw(k),
                label: hole.name.clone(),
                mark: Mark::Normal,
            })
            .collect();
        let library: Vec<TreeItem> = self
            .library
            .as_ref()
            .map(|l| {
                l.parts
                    .iter()
                    .enumerate()
                    .map(|(k, p)| TreeItem {
                        selection: Selection::CatalogPart(k),
                        label: p.name.clone(),
                        mark: Mark::Normal,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut groups = vec![TreeGroup {
            title: Msg::GroupBox,
            items: vec![TreeItem {
                selection: Selection::Body,
                label: Msg::Dimensions.tr(lang).to_string(),
                mark: Mark::Normal,
            }],
        }];
        groups.push(TreeGroup {
            title: Msg::GroupVariables,
            items: vec![TreeItem {
                selection: Selection::Sheet,
                label: format!("{} ({})", Msg::SheetTitle.tr(lang), self.mech.vars.len()),
                mark: Mark::Normal,
            }],
        });
        for (title, items) in [
            (Msg::GroupHoles, holes),
            (Msg::GroupPosts, posts),
            (Msg::GroupPatterns, patterns),
            (Msg::GroupFins, fins),
            (Msg::GroupParts, parts),
            (Msg::GroupMates, mates),
            (Msg::GroupTurned, turned),
            (Msg::GroupSwept, swept),
            (Msg::GroupEdges, edges),
            (Msg::GroupLid, lids),
            (Msg::GroupScrews, screws),
            (Msg::GroupFeatures, features),
            (Msg::GroupOther, others),
            (Msg::GroupLibrary, library),
        ] {
            if !items.is_empty() {
                groups.push(TreeGroup { title, items });
            }
        }
        groups.push(TreeGroup {
            title: Msg::GroupFit,
            items: vec![TreeItem {
                selection: Selection::Fit,
                label: Msg::Envelope.tr(lang).to_string(),
                mark: Mark::Normal,
            }],
        });
        groups
    }

    /// Selects an item of the tree. A step that does not exist selects the box.
    pub fn select(&mut self, selection: Selection) {
        let valid = match selection {
            Selection::Hole(i)
            | Selection::Post(i)
            | Selection::Edging(i)
            | Selection::Lid(i)
            | Selection::Feature(i)
            | Selection::Pattern(i)
            | Selection::Fins(i)
            | Selection::Part(i)
            | Selection::Mate(i)
            | Selection::Turned(i)
            | Selection::Swept(i)
            | Selection::Other(i) => i < self.mech.steps.len(),
            Selection::CatalogPart(k) => k < self.library.as_ref().map_or(0, |l| l.parts.len()),
            Selection::Screw(k) => k < self.built.enclosure.lid_holes().len(),
            Selection::Nothing | Selection::Body | Selection::Fit | Selection::Sheet => true,
        };
        self.selection = if valid { selection } else { Selection::Body };
        if let (true, Selection::CatalogPart(k)) = (valid, selection) {
            self.catalog_choice = k;
        }
        self.refresh_fields();
    }

    /// What is drawn in the colour of the selection.
    pub fn highlight(&self) -> Highlight {
        let id_of = |i: usize| -> Highlight {
            match self.mech.steps.get(i).map(|s| &s.op) {
                Some(Operation::AddHole { id, .. })
                | Some(Operation::AddPost { id, .. })
                | Some(Operation::Extrude { id, .. })
                | Some(Operation::Pocket { id, .. })
                | Some(Operation::AddFins { id, .. })
                | Some(Operation::AddPart { id, .. })
                | Some(Operation::AddTurned { id, .. })
                | Some(Operation::AddSwept { id, .. }) => Highlight::Object(*id),
                Some(Operation::AddMate { mate, .. }) => Highlight::Object(mate.b),
                Some(Operation::AddPattern { id, .. }) => Highlight::Pattern(*id),
                _ => Highlight::Nothing,
            }
        };
        match self.selection {
            Selection::Hole(i)
            | Selection::Post(i)
            | Selection::Feature(i)
            | Selection::Pattern(i)
            | Selection::Fins(i)
            | Selection::Part(i)
            | Selection::Turned(i)
            | Selection::Swept(i)
            | Selection::Mate(i) => id_of(i),
            Selection::Screw(k) => Highlight::Screw(k),
            _ => Highlight::Nothing,
        }
    }

    /// How the model treated the selected step.
    pub fn selected_state(&self) -> Option<&StepState> {
        self.selection.step().and_then(|i| self.built.states.get(i))
    }

    /// Whether the selected step is suppressed.
    pub fn selected_suppressed(&self) -> bool {
        self.selection
            .step()
            .and_then(|i| self.mech.steps.get(i))
            .is_some_and(|s| s.suppressed)
    }

    // -----------------------------------------------------------------------------------------
    // Fields
    // -----------------------------------------------------------------------------------------

    fn length_field(&self, key: Key, label: Msg, value: Length, editable: bool) -> Field {
        Field {
            key,
            label,
            text: self.unit_text(value),
            note: String::new(),
            input: Input::Text,
            editable,
        }
    }

    fn sketch_field(&self, sketch: &str, editable: bool) -> Field {
        Field {
            key: Key::Sketch,
            label: Msg::FieldSketch,
            text: sketch.to_string(),
            note: String::new(),
            input: Input::Text,
            editable,
        }
    }

    /// The depth of a pocket as typed: a length, or empty or the word for through.
    fn parse_depth(&self, text: &str) -> Result<Option<Length>, CadError> {
        let t = text.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("through") || t == Msg::Through.tr(self.lang) {
            Ok(None)
        } else {
            self.parse_text(t).map(Some)
        }
    }

    fn make_fields(&self) -> Vec<Field> {
        let writable = !self.read_only;
        let step = self
            .selection
            .step()
            .and_then(|i| self.mech.steps.get(i).map(|s| &s.op));
        match (self.selection, step) {
            (Selection::Body, _) => Param::ALL
                .iter()
                .map(|param| {
                    let resolved = self.unit_text(param.get(self.built.enclosure.params()));
                    let (text, note) = match self.mech.model.get(*param) {
                        Some(Parameter::Fixed(length)) => (self.unit_text(*length), String::new()),
                        Some(Parameter::Variable(name)) => (name.clone(), resolved),
                        Some(Parameter::Expr(expr)) => (expr.to_text(), resolved),
                        None => (
                            self.unit_text(param.get(self.mech.model.base())),
                            String::new(),
                        ),
                    };
                    Field {
                        key: Key::Param(*param),
                        label: param_msg(*param),
                        text,
                        note,
                        input: Input::Text,
                        editable: writable,
                    }
                })
                .collect(),
            (Selection::Hole(_), Some(Operation::AddHole { hole, .. })) => vec![
                Field {
                    key: Key::Name,
                    label: Msg::FieldName,
                    text: hole.name.clone(),
                    note: String::new(),
                    input: Input::Text,
                    editable: writable,
                },
                Field {
                    key: Key::Face,
                    label: Msg::FieldFace,
                    text: hole.face.name().to_string(),
                    note: String::new(),
                    input: Input::Choice(face_choices()),
                    editable: writable,
                },
                self.length_field(Key::U, Msg::FieldU, hole.u, writable),
                self.length_field(Key::V, Msg::FieldV, hole.v, writable),
                self.length_field(Key::Diameter, Msg::FieldDiameter, hole.diameter, writable),
            ],
            (Selection::Post(_), Some(Operation::AddPost { post, .. })) => vec![
                Field {
                    key: Key::Name,
                    label: Msg::FieldName,
                    text: post.name.clone(),
                    note: String::new(),
                    input: Input::Text,
                    editable: writable,
                },
                self.length_field(Key::PostX, Msg::FieldPostX, post.x, writable),
                self.length_field(Key::PostY, Msg::FieldPostY, post.y, writable),
                self.length_field(
                    Key::PostOuter,
                    Msg::FieldPostOuter,
                    post.outer_diameter,
                    writable,
                ),
                self.length_field(Key::PostHeight, Msg::FieldPostHeight, post.height, writable),
                self.length_field(
                    Key::BoreDiameter,
                    Msg::FieldBoreDiameter,
                    post.bore_diameter,
                    writable,
                ),
                self.length_field(
                    Key::BoreDepth,
                    Msg::FieldBoreDepth,
                    post.bore_depth,
                    writable,
                ),
            ],
            (
                Selection::Feature(_),
                Some(Operation::Extrude {
                    sketch,
                    height,
                    outlines,
                    taper,
                    ..
                }),
            ) => vec![
                self.sketch_field(sketch, writable),
                self.length_field(Key::Height, Msg::FieldHeight, *height, writable),
                self.outlines_field(outlines, writable),
                Self::taper_field(*taper, writable),
            ],
            (
                Selection::Feature(_),
                Some(Operation::Pocket {
                    sketch,
                    depth,
                    outlines,
                    taper,
                    ..
                }),
            ) => vec![
                self.sketch_field(sketch, writable),
                match depth {
                    Some(d) => {
                        self.length_field(Key::PocketDepth, Msg::FieldPocketDepth, *d, writable)
                    }
                    None => Field {
                        key: Key::PocketDepth,
                        label: Msg::FieldPocketDepth,
                        text: Msg::Through.tr(self.lang).to_string(),
                        note: String::new(),
                        input: Input::Text,
                        editable: writable,
                    },
                },
                self.outlines_field(outlines, writable),
                Self::taper_field(*taper, writable),
            ],
            (Selection::Pattern(_), Some(Operation::AddPattern { pattern, .. })) => {
                self.pattern_fields(pattern, writable)
            }
            (Selection::Fins(_), Some(Operation::AddFins { fins, .. })) => {
                self.fins_fields(fins, writable)
            }
            (Selection::Part(_), Some(Operation::AddPart { id, part })) => {
                self.part_fields(*id, part, writable)
            }
            (Selection::Mate(_), Some(Operation::AddMate { mate, .. })) => {
                self.mate_fields(mate, writable)
            }
            (Selection::Turned(_), Some(Operation::AddTurned { id, turned })) => {
                self.turned_fields(*id, turned, writable)
            }
            (Selection::Swept(_), Some(Operation::AddSwept { id, swept })) => {
                self.swept_fields(*id, swept, writable)
            }
            (Selection::CatalogPart(k), _) => self.catalog_fields(k),
            (Selection::Edging(_), Some(Operation::SetEdging(edging))) => {
                let mut out = Vec::new();
                for index in 0..3 {
                    let t = edge_at(edging, index);
                    out.push(Field {
                        key: Key::EdgeKind(index),
                        label: edge_msg(index),
                        text: treatment_name(t).to_string(),
                        note: String::new(),
                        input: Input::Choice(edge_choices()),
                        editable: writable,
                    });
                    out.push(self.length_field(
                        Key::EdgeSize(index),
                        Msg::FieldEdgeSize,
                        if t.is_sharp() {
                            self.ui.edge_size
                        } else {
                            t.size()
                        },
                        writable && !t.is_sharp(),
                    ));
                }
                out
            }
            (Selection::Lid(_), Some(Operation::SetLid(Some(lid)))) => {
                let mut out = vec![
                    self.length_field(Key::LidHole, Msg::FieldLidHole, lid.hole_diameter, writable),
                    self.length_field(
                        Key::LidClearance,
                        Msg::FieldClearance,
                        lid.clearance,
                        writable,
                    ),
                ];
                if let Some(lip) = &lid.lip {
                    out.push(self.length_field(
                        Key::LipThickness,
                        Msg::FieldLipThickness,
                        lip.thickness,
                        writable,
                    ));
                    out.push(self.length_field(
                        Key::LipDepth,
                        Msg::FieldLipDepth,
                        lip.depth,
                        writable,
                    ));
                }
                out
            }
            (Selection::Screw(k), _) => match self.built.enclosure.lid_holes().get(k) {
                Some(hole) => vec![
                    self.length_field(Key::U, Msg::FieldU, hole.u, false),
                    self.length_field(Key::V, Msg::FieldV, hole.v, false),
                    self.length_field(Key::Diameter, Msg::FieldDiameter, hole.diameter, false),
                ],
                None => Vec::new(),
            },
            (Selection::Fit, _) => {
                let (envelope, from_board) = self.envelope();
                [
                    (0, Msg::FieldFitLength, envelope.length),
                    (1, Msg::FieldFitWidth, envelope.width),
                    (2, Msg::FieldFitHeight, envelope.height),
                ]
                .into_iter()
                .map(|(k, label, value)| {
                    self.length_field(Key::Fit(k), label, value, !from_board && !self.read_only)
                })
                .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The fields of a pattern: the seed (the first hole or post), how the positions follow from
    /// it and how many there are.
    fn pattern_fields(&self, pattern: &PatternOp, writable: bool) -> Vec<Field> {
        let text_field = |key: Key, label: Msg, text: String| Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: writable,
        };
        let mut out = vec![text_field(
            Key::Name,
            Msg::FieldName,
            pattern.name().to_string(),
        )];
        match &pattern.seed {
            Seed::Hole(hole) => {
                out.push(Field {
                    key: Key::Face,
                    label: Msg::FieldFace,
                    text: hole.face.name().to_string(),
                    note: String::new(),
                    input: Input::Choice(face_choices()),
                    editable: writable,
                });
                out.push(self.length_field(Key::U, Msg::FieldU, hole.u, writable));
                out.push(self.length_field(Key::V, Msg::FieldV, hole.v, writable));
                out.push(self.length_field(
                    Key::Diameter,
                    Msg::FieldDiameter,
                    hole.diameter,
                    writable,
                ));
            }
            Seed::Post(post) => {
                for (key, label, value) in [
                    (Key::PostX, Msg::FieldPostX, post.x),
                    (Key::PostY, Msg::FieldPostY, post.y),
                    (Key::PostOuter, Msg::FieldPostOuter, post.outer_diameter),
                    (Key::PostHeight, Msg::FieldPostHeight, post.height),
                    (
                        Key::BoreDiameter,
                        Msg::FieldBoreDiameter,
                        post.bore_diameter,
                    ),
                    (Key::BoreDepth, Msg::FieldBoreDepth, post.bore_depth),
                ] {
                    out.push(self.length_field(key, label, value, writable));
                }
            }
        }
        let word = match pattern.layout {
            Layout::Linear { .. } => "linear",
            Layout::Circular { .. } => "circular",
        };
        out.push(Field {
            key: Key::PatternLayout,
            label: Msg::FieldLayout,
            text: word.to_string(),
            note: String::new(),
            input: Input::Choice(vec![
                ("linear", Msg::LayoutLinear),
                ("circular", Msg::LayoutCircular),
            ]),
            editable: writable,
        });
        out.push(text_field(
            Key::PatternCount,
            Msg::FieldCount,
            pattern.layout.count().get().to_string(),
        ));
        match pattern.layout {
            Layout::Linear { step, .. } => {
                out.push(self.length_field(Key::StepU, Msg::FieldStepU, step.0, writable));
                out.push(self.length_field(Key::StepV, Msg::FieldStepV, step.1, writable));
            }
            Layout::Circular { center, step, .. } => {
                out.push(self.length_field(Key::CenterU, Msg::FieldCenterU, center.0, writable));
                out.push(self.length_field(Key::CenterV, Msg::FieldCenterV, center.1, writable));
                out.push(text_field(
                    Key::StepAngle,
                    Msg::FieldStepAngle,
                    format_angle(step),
                ));
            }
        }
        out
    }

    /// The fields of a set of cooling fins, and the surface and the estimate of the heat, which
    /// are read only.
    fn fins_fields(&self, fins: &FinSet, writable: bool) -> Vec<Field> {
        let lang = self.lang;
        let plain = |key: Key, label: Msg, text: String, editable: bool, note: String| Field {
            key,
            label,
            text,
            note,
            input: Input::Text,
            editable,
        };
        let mut out = vec![
            plain(
                Key::Name,
                Msg::FieldName,
                fins.name.clone(),
                writable,
                String::new(),
            ),
            Field {
                key: Key::Face,
                label: Msg::FieldFace,
                text: fins.face.name().to_string(),
                note: String::new(),
                input: Input::Choice(face_choices()),
                editable: writable,
            },
            Field {
                key: Key::FinDirection,
                label: Msg::FieldFinDirection,
                text: fins.along.name().to_string(),
                note: String::new(),
                input: Input::Choice(vec![("u", Msg::FinRunsU), ("v", Msg::FinRunsV)]),
                editable: writable,
            },
            plain(
                Key::FinCount,
                Msg::FieldFinCount,
                fins.count.get().to_string(),
                writable,
                String::new(),
            ),
        ];
        for (key, label, value) in [
            (Key::FinThickness, Msg::FieldFinThickness, fins.thickness),
            (Key::FinHeight, Msg::FieldHeight, fins.height),
            (Key::FinPitch, Msg::FieldFinPitch, fins.pitch),
            (Key::FinFirst, Msg::FieldFinFirst, fins.first),
            (Key::FinStart, Msg::FieldFinStart, fins.start),
            (Key::FinLength, Msg::FieldFinLength, fins.length),
        ] {
            out.push(self.length_field(key, label, value, writable));
        }
        let thermal = fins.thermal(&self.settings.thermal);
        let temperature = self.settings.thermal.delta_t_k();
        out.push(plain(
            Key::FinArea,
            Msg::FieldFinArea,
            fill(
                Msg::FinAreaText.tr(lang),
                &[&format!("{:.1}", thermal.area_mm2 / 100.0)],
            ),
            false,
            String::new(),
        ));
        out.push(plain(
            Key::FinPower,
            Msg::FieldFinPower,
            fill(
                Msg::FinPowerText.tr(lang),
                &[
                    &format!("{:.2}", thermal.power_w),
                    &format!("{temperature}"),
                    &format!("{:.1}", thermal.power_w / thermal.flat_power_w),
                ],
            ),
            false,
            if self.settings.thermal.emissivity_milli > 0 {
                if self.settings.thermal.fin_view_factor {
                    Msg::FinEstimateNoteShading
                } else {
                    Msg::FinEstimateNoteRadiation
                }
            } else {
                Msg::FinEstimateNote
            }
            .tr(lang)
            .to_string(),
        ));
        out
    }

    /// A read only field of text.
    fn info_field(key: Key, label: Msg, text: String) -> Field {
        Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: false,
        }
    }

    /// The size of a part in the model as text.
    fn size_text(&self, size: [i64; 3]) -> String {
        size.map(|v| self.unit_text(Length::new(v).unwrap_or(Length::ZERO)))
            .join(" x ")
    }

    /// The volume and the mass of a part as read only fields. The mass needs the density of the
    /// material in the settings; without it the field says so with a dash.
    fn material_fields(&self, volume: Result<i128, CadError>, material: &str) -> Vec<Field> {
        let volume = volume.ok();
        let volume_text = volume.map_or("-".to_string(), |v| {
            format!("{} mm3", catalog::volume_mm3_text(v))
        });
        let mass_text = match (volume, self.settings.materials.get(material)) {
            (Some(v), Some(density)) => mass_micrograms(v, *density).map_or("-".to_string(), |m| {
                format!("{} g", catalog::mass_g_text(m))
            }),
            _ => "-".to_string(),
        };
        vec![
            Self::info_field(Key::PartVolume, Msg::FieldPartVolume, volume_text),
            Self::info_field(Key::PartMass, Msg::FieldPartMass, mass_text),
        ]
    }

    /// The name of a placed part or of a turned or swept body, or its id when it is not in the
    /// model.
    fn part_name(&self, id: &Id) -> String {
        self.built
            .enclosure
            .name_of(id)
            .unwrap_or_else(|| id.to_string())
    }

    /// The placed part, or the turned or swept body, with a name, refused when there is none or
    /// more than one.
    fn part_named(&self, name: &str) -> Result<Id, CadError> {
        let name = name.trim();
        let e = &self.built.enclosure;
        let named = e
            .parts()
            .iter()
            .map(|(id, p)| (*id, p.name.as_str()))
            .chain(e.turned().iter().map(|(id, b)| (*id, b.spec.name.as_str())))
            .chain(e.swept().iter().map(|(id, b)| (*id, b.spec.name.as_str())));
        let mut found = named.filter(|(_, n)| *n == name).map(|(id, _)| id);
        match (found.next(), found.next()) {
            (Some(id), None) => Ok(id),
            (Some(_), Some(_)) => Err(CadError::Duplicate(name.to_string())),
            _ => Err(CadError::UnknownName(name.to_string())),
        }
    }

    /// A position as text, in the unit of the window.
    fn position_text(&self, at: [Length; 3]) -> String {
        at.map(|v| self.unit_text(v)).join(", ")
    }

    /// The names of the parts that share volume with a part.
    fn partners_of(&self, id: Id) -> Vec<String> {
        let Some(report) = &self.info.interference else {
            return Vec::new();
        };
        report
            .conflicts
            .iter()
            .filter_map(|c| {
                if c.a == id {
                    Some(self.part_name(&c.b))
                } else if c.b == id {
                    Some(self.part_name(&c.a))
                } else {
                    None
                }
            })
            .collect()
    }

    /// The fields of a mate: the two parts, the kind and the values of the kind, and where the
    /// placed part is.
    fn mate_fields(&self, mate: &Mate, writable: bool) -> Vec<Field> {
        let text = |key: Key, label: Msg, text: String| Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: writable,
        };
        let choice = |key: Key, label: Msg, text: &str, list: Vec<(&'static str, Msg)>| Field {
            key,
            label,
            text: text.to_string(),
            note: String::new(),
            input: Input::Choice(list),
            editable: writable,
        };
        let mut out = vec![
            text(Key::MateA, Msg::FieldMateA, self.part_name(&mate.a)),
            text(Key::MateB, Msg::FieldMateB, self.part_name(&mate.b)),
            choice(
                Key::MateKind,
                Msg::FieldMateKind,
                mate.kind.name(),
                vec![
                    ("gap", Msg::MateGap),
                    ("align", Msg::MateAlign),
                    ("stack", Msg::MateStack),
                    ("offset", Msg::MateOffset),
                    ("symmetric", Msg::MateSymmetric),
                    ("turn", Msg::MateTurn),
                    ("inset", Msg::MateInset),
                    ("proportion", Msg::MateProportion),
                    ("overlap", Msg::MateOverlap),
                    ("tangent", Msg::MateTangent),
                    ("angle", Msg::MateAngle),
                ],
            ),
        ];
        match mate.kind {
            MateKind::Gap {
                direction,
                distance,
            }
            | MateKind::Overlap {
                direction,
                distance,
            } => {
                out.push(text(
                    Key::MateDirection,
                    Msg::FieldMateDirection,
                    direction.name().to_string(),
                ));
                out.push(self.length_field(
                    Key::MateDistance,
                    Msg::FieldMateDistance,
                    distance,
                    writable,
                ));
            }
            MateKind::Align { axis, edge } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    axis.name().to_string(),
                ));
                out.push(choice(
                    Key::MateEdge,
                    Msg::FieldMateEdge,
                    edge.name(),
                    vec![
                        ("min", Msg::MateEdgeMin),
                        ("max", Msg::MateEdgeMax),
                        ("center", Msg::MateEdgeCenter),
                    ],
                ));
            }
            MateKind::Stack => {}
            MateKind::Offset { axis, distance } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    axis.name().to_string(),
                ));
                out.push(self.length_field(
                    Key::MateOffset,
                    Msg::FieldMateOffset,
                    distance,
                    writable,
                ));
            }
            MateKind::Symmetric { axis, plane } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    axis.name().to_string(),
                ));
                out.push(self.length_field(Key::MatePlane, Msg::FieldMatePlane, plane, writable));
            }
            MateKind::Turn { quarters } => {
                out.push(text(
                    Key::MateTurn,
                    Msg::FieldMateTurn,
                    (u32::from(quarters) * 90).to_string(),
                ));
            }
            MateKind::Inset {
                axis,
                edge,
                distance,
            } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    axis.name().to_string(),
                ));
                out.push(choice(
                    Key::MateEdge,
                    Msg::FieldMateEdge,
                    edge.name(),
                    vec![("min", Msg::MateEdgeMin), ("max", Msg::MateEdgeMax)],
                ));
                out.push(self.length_field(
                    Key::MateDistance,
                    Msg::FieldMateDistance,
                    distance,
                    writable,
                ));
            }
            MateKind::Tangent { direction } => {
                out.push(text(
                    Key::MateDirection,
                    Msg::FieldMateDirection,
                    direction.name().to_string(),
                ));
            }
            MateKind::Angle { about, quarters } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    about.name().to_string(),
                ));
                out.push(text(
                    Key::MateTurn,
                    Msg::FieldMateTurn,
                    (u32::from(quarters) * 90).to_string(),
                ));
            }
            MateKind::Proportion { axis, permille } => {
                out.push(text(
                    Key::MateAxis,
                    Msg::FieldMateAxis,
                    axis.name().to_string(),
                ));
                out.push(text(
                    Key::MateProportion,
                    Msg::FieldMateProportion,
                    permille.to_string(),
                ));
            }
        }
        if let Ok(placed) = self.built.enclosure.try_placed_all() {
            if let Some(p) = placed.get(&mate.b) {
                out.push(Self::info_field(
                    Key::PartPlaced,
                    Msg::FieldPartPlaced,
                    self.position_text(p.at),
                ));
            }
        }
        out
    }

    /// A mate after an edit of the field `key`.
    fn edited_mate(&self, mate: &Mate, key: Key, text: &str) -> Result<Mate, CadError> {
        let mut m = *mate;
        let word = text.trim();
        match (key, &mut m.kind) {
            (Key::MateA, _) => m.a = self.part_named(text)?,
            (Key::MateB, _) => m.b = self.part_named(text)?,
            (Key::MateKind, kind) => {
                *kind = self
                    .ui
                    .new_step
                    .mate_of(word)
                    .ok_or_else(|| CadError::Reference(word.to_string()))?;
            }
            (
                Key::MateDirection,
                MateKind::Gap { direction, .. }
                | MateKind::Overlap { direction, .. }
                | MateKind::Tangent { direction },
            ) => {
                *direction =
                    Axis::from_name(word).ok_or_else(|| CadError::Reference(word.to_string()))?;
            }
            (
                Key::MateDistance,
                MateKind::Gap { distance, .. }
                | MateKind::Overlap { distance, .. }
                | MateKind::Inset { distance, .. },
            ) => {
                *distance = self.parse_text(text)?;
            }
            (
                Key::MateAxis,
                MateKind::Align { axis, .. }
                | MateKind::Offset { axis, .. }
                | MateKind::Symmetric { axis, .. }
                | MateKind::Inset { axis, .. }
                | MateKind::Proportion { axis, .. }
                | MateKind::Angle { about: axis, .. },
            ) => {
                *axis =
                    Dim::from_name(word).ok_or_else(|| CadError::Reference(word.to_string()))?;
            }
            (Key::MateOffset, MateKind::Offset { distance, .. }) => {
                *distance = self.parse_text(text)?;
            }
            (Key::MatePlane, MateKind::Symmetric { plane, .. }) => {
                *plane = self.parse_text(text)?;
            }
            (Key::MateProportion, MateKind::Proportion { permille, .. }) => {
                *permille = word
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p <= 1000)
                    .ok_or(CadError::ValueOutOfRange("proportion"))?;
            }
            (Key::MateTurn, MateKind::Turn { quarters } | MateKind::Angle { quarters, .. }) => {
                let degrees = word
                    .parse::<u32>()
                    .map_err(|_| CadError::ValueOutOfRange("roll"))?;
                if degrees % 90 != 0 || degrees > 270 {
                    return Err(CadError::ValueOutOfRange("roll"));
                }
                *quarters = u8::try_from(degrees / 90).unwrap_or(0);
            }
            (Key::MateEdge, MateKind::Align { edge, .. } | MateKind::Inset { edge, .. }) => {
                *edge =
                    Edge::from_name(word).ok_or_else(|| CadError::Reference(word.to_string()))?;
            }
            _ => return Err(refusal()),
        }
        Ok(m)
    }

    /// The fields of a part placed in the model.
    fn part_fields(&self, id: Id, part: &PartInstance, writable: bool) -> Vec<Field> {
        let lang = self.lang;
        let text = |key: Key, label: Msg, text: String| Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: writable,
        };
        let mut out = vec![
            text(Key::Name, Msg::FieldName, part.name.clone()),
            Self::info_field(
                Key::PartLibrary,
                Msg::FieldPartLibrary,
                format!("{} / {}", part.library, part.part.name),
            ),
            Self::info_field(
                Key::PartKind,
                Msg::FieldPartKind,
                kind_msg(part.part.kind()).tr(lang).to_string(),
            ),
            Self::info_field(
                Key::PartMaterial,
                Msg::FieldPartMaterial,
                part.part.material.clone(),
            ),
            self.length_field(Key::PartX, Msg::FieldPartX, part.at[0], writable),
            self.length_field(Key::PartY, Msg::FieldPartY, part.at[1], writable),
            self.length_field(Key::PartZ, Msg::FieldPartZ, part.at[2], writable),
            text(
                Key::PartDirection,
                Msg::FieldPartDirection,
                part.orientation.axis.name().to_string(),
            ),
            text(
                Key::PartRoll,
                Msg::FieldPartRoll,
                (u32::from(part.orientation.roll) * 90).to_string(),
            ),
        ];
        if let Some(cut) = part.cut {
            out.push(self.length_field(Key::PartCut, Msg::FieldPartCut, cut, writable));
        }
        out.push(Self::info_field(
            Key::PartSize,
            Msg::FieldPartSize,
            self.size_text(part.extent().0),
        ));
        // where the mates put it, when that is not where it was typed
        let placed = self.built.enclosure.placed_parts();
        if let Some(p) = placed.get(&id).filter(|p| p.at != part.at) {
            out.push(Self::info_field(
                Key::PartPlaced,
                Msg::FieldPartPlaced,
                self.position_text(p.at),
            ));
        }
        let partners = self.partners_of(id);
        if !partners.is_empty() {
            out.push(Self::info_field(
                Key::PartConflicts,
                Msg::FieldPartConflicts,
                partners.join(", "),
            ));
        }
        out.extend(self.material_fields(part.volume_nm3(), &part.part.material));
        out
    }

    /// The fields of a turned body: its name, its sketch, the axis and the turn, the material, the
    /// position of the origin of the sketch and, once the model has it, its volume, mass and size.
    fn turned_fields(&self, id: Id, turned: &TurnedSpec, writable: bool) -> Vec<Field> {
        let text = |key: Key, label: Msg, text: String| Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: writable,
        };
        let mut out = vec![
            text(Key::Name, Msg::FieldName, turned.name.clone()),
            self.sketch_field(&turned.sketch, writable),
            text(
                Key::TurnedAxis,
                Msg::FieldTurnedAxis,
                turned.axis.name().to_string(),
            ),
            text(
                Key::TurnedAngle,
                Msg::FieldTurnedAngle,
                format_angle(turned.angle),
            ),
            text(
                Key::TurnedMaterial,
                Msg::FieldPartMaterial,
                turned.material.clone(),
            ),
            self.length_field(Key::PartX, Msg::FieldPartX, turned.at[0], writable),
            self.length_field(Key::PartY, Msg::FieldPartY, turned.at[1], writable),
            self.length_field(Key::PartZ, Msg::FieldPartZ, turned.at[2], writable),
        ];
        if let Some(body) = self.built.enclosure.turned().get(&id) {
            if let Ok((lo, hi)) = body.bounds() {
                out.push(Self::info_field(
                    Key::PartSize,
                    Msg::FieldPartSize,
                    self.size_text([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]),
                ));
            }
            out.extend(self.body_mate_fields(id, turned.at, body.spec.at));
            out.extend(self.material_fields(body.volume_nm3(), &turned.material));
        }
        out
    }

    /// The fields that a mate or an interference adds to a turned or a swept body: where the mates
    /// put it, when that is not where it was typed, and the parts whose boxes share volume with
    /// its box.
    fn body_mate_fields(&self, id: Id, typed: [Length; 3], placed: [Length; 3]) -> Vec<Field> {
        let mut out = Vec::new();
        if placed != typed {
            out.push(Self::info_field(
                Key::PartPlaced,
                Msg::FieldPartPlaced,
                self.position_text(placed),
            ));
        }
        let partners = self.partners_of(id);
        if !partners.is_empty() {
            out.push(Self::info_field(
                Key::PartConflicts,
                Msg::FieldPartConflicts,
                partners.join(", "),
            ));
        }
        out
    }

    /// The fields of a swept body: its name, the two sketches, the material, the position of the
    /// origin of the sketches and, once the model has it, its size, volume and mass.
    fn swept_fields(&self, id: Id, swept: &SweptSpec, writable: bool) -> Vec<Field> {
        let text = |key: Key, label: Msg, text: String| Field {
            key,
            label,
            text,
            note: String::new(),
            input: Input::Text,
            editable: writable,
        };
        let mut out = vec![
            text(Key::Name, Msg::FieldName, swept.name.clone()),
            text(Key::Sketch, Msg::FieldSweptProfile, swept.profile.clone()),
            text(Key::SweptPath, Msg::FieldSweptPath, swept.path.clone()),
            text(
                Key::TurnedMaterial,
                Msg::FieldPartMaterial,
                swept.material.clone(),
            ),
            self.length_field(Key::PartX, Msg::FieldPartX, swept.at[0], writable),
            self.length_field(Key::PartY, Msg::FieldPartY, swept.at[1], writable),
            self.length_field(Key::PartZ, Msg::FieldPartZ, swept.at[2], writable),
        ];
        if let Some(body) = self.built.enclosure.swept().get(&id) {
            if let Ok((lo, hi)) = body.bounds() {
                out.push(Self::info_field(
                    Key::PartSize,
                    Msg::FieldPartSize,
                    self.size_text([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]),
                ));
            }
            out.extend(self.body_mate_fields(id, swept.at, body.spec.at));
            out.extend(self.material_fields(body.volume_nm3(), &swept.material));
        }
        out
    }

    /// A swept body after an edit of the field `key`. The material has to be one of the settings.
    fn edited_swept(&self, swept: &SweptSpec, key: Key, text: &str) -> Result<SweptSpec, CadError> {
        let mut t = swept.clone();
        match key {
            Key::Name => t.name = text.trim().to_string(),
            Key::Sketch => t.profile = self.edited_sketch(&swept.profile, key, text)?,
            Key::SweptPath => {
                let name = text.trim();
                check_sketch_name(name)?;
                t.path = name.to_string();
            }
            Key::TurnedMaterial => {
                let name = text.trim();
                if !self.settings.materials.contains_key(name) {
                    return Err(CadError::UnknownName(name.to_string()));
                }
                t.material = name.to_string();
            }
            Key::PartX => t.at[0] = self.parse_text(text)?,
            Key::PartY => t.at[1] = self.parse_text(text)?,
            Key::PartZ => t.at[2] = self.parse_text(text)?,
            _ => return Err(refusal()),
        }
        Ok(t)
    }

    /// A turned body after an edit of the field `key`. The material has to be one of the settings.
    fn edited_turned(
        &self,
        turned: &TurnedSpec,
        key: Key,
        text: &str,
    ) -> Result<TurnedSpec, CadError> {
        let mut t = turned.clone();
        match key {
            Key::Name => t.name = text.trim().to_string(),
            Key::Sketch => t.sketch = self.edited_sketch(&turned.sketch, key, text)?,
            Key::TurnedAxis => {
                t.axis = crate::revolve::Axis::from_name(text.trim())
                    .ok_or_else(|| CadError::Reference(text.trim().to_string()))?;
            }
            Key::TurnedAngle => t.angle = parse_angle(text)?,
            Key::TurnedMaterial => {
                let name = text.trim();
                if !self.settings.materials.contains_key(name) {
                    return Err(CadError::UnknownName(name.to_string()));
                }
                t.material = name.to_string();
            }
            Key::PartX => t.at[0] = self.parse_text(text)?,
            Key::PartY => t.at[1] = self.parse_text(text)?,
            Key::PartZ => t.at[2] = self.parse_text(text)?,
            _ => return Err(refusal()),
        }
        Ok(t)
    }

    /// The fields of a part of the open library, which are all read only: what it is made of and
    /// how big it is at its usual cut.
    fn catalog_fields(&self, index: usize) -> Vec<Field> {
        let Some(part) = self.library.as_ref().and_then(|l| l.parts.get(index)) else {
            return Vec::new();
        };
        let mut out = vec![
            Self::info_field(Key::Name, Msg::FieldName, part.name.clone()),
            Self::info_field(
                Key::PartKind,
                Msg::FieldPartKind,
                kind_msg(part.kind()).tr(self.lang).to_string(),
            ),
            Self::info_field(
                Key::PartMaterial,
                Msg::FieldPartMaterial,
                part.material.clone(),
            ),
            Self::info_field(
                Key::PartSize,
                Msg::FieldPartSize,
                self.size_text(part.size(None)),
            ),
        ];
        out.extend(self.material_fields(part.volume_nm3(None), &part.material));
        out
    }

    /// A part placed in the model after an edit of the field `key`.
    fn edited_part(
        &self,
        part: &PartInstance,
        key: Key,
        text: &str,
    ) -> Result<PartInstance, CadError> {
        let mut p = part.clone();
        match key {
            Key::Name => p.name = text.trim().to_string(),
            Key::PartX => p.at[0] = self.parse_text(text)?,
            Key::PartY => p.at[1] = self.parse_text(text)?,
            Key::PartZ => p.at[2] = self.parse_text(text)?,
            Key::PartDirection => {
                p.orientation.axis = Axis::from_name(text.trim())
                    .ok_or_else(|| CadError::Reference(text.trim().to_string()))?;
            }
            Key::PartRoll => {
                let degrees = text
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| CadError::ValueOutOfRange("roll"))?;
                if degrees % 90 != 0 || degrees > 270 {
                    return Err(CadError::ValueOutOfRange("roll"));
                }
                p.orientation.roll = u8::try_from(degrees / 90).unwrap_or(0);
            }
            Key::PartCut if p.cut.is_some() => p.cut = Some(self.parse_text(text)?),
            _ => return Err(refusal()),
        }
        Ok(p)
    }

    /// Opens a library of parts from a file. The materials of its parts have to be in the
    /// settings. When it cannot be opened the one that was open stays and the status bar says why.
    pub fn open_library(&mut self, path: &Path) -> bool {
        let opened = catalog::read_file(path, &self.settings.design.catalog).and_then(|library| {
            library
                .check_materials(&self.settings.materials)
                .map(|()| library)
        });
        match opened {
            Ok(library) => {
                self.status = Status::Done(
                    Msg::LibraryLoaded,
                    vec![library.name.clone(), library.parts.len().to_string()],
                );
                self.library = Some(library);
                self.catalog_choice = 0;
                self.refresh_fields();
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// The bill of materials of the parts placed in the model.
    pub fn bill(&self) -> Result<catalog::Bill, CadError> {
        catalog::bill(
            self.built.enclosure.parts().values(),
            &self.settings.materials,
        )
    }

    /// The bill of materials as comma separated values.
    pub fn bill_csv_text(&self) -> Result<String, CadError> {
        self.bill().map(|bill| catalog::bill_csv(&bill))
    }

    /// The order sheet of the model as a self-contained HTML page in the language of the window:
    /// the bars to buy and what is sawn from each, the holes to drill and the parts of the
    /// catalog with their quantities and cost (see [`crate::ordersheet`]).
    pub fn order_sheet_html(&self) -> Result<String, CadError> {
        let plan = self.stock_plan()?;
        let holes = crate::schedule::rows(&self.built.enclosure);
        let bom = self.bom()?;
        let name = export::suggested_name(self.path.as_deref(), Format::Order);
        let title = name
            .rsplit_once('.')
            .map_or(name.as_str(), |(stem, _)| stem);
        crate::ordersheet::html(&crate::ordersheet::Sheet {
            title,
            lang: self.lang,
            plan: &plan,
            holes: &holes,
            bom: &bom,
            max_rows: self.settings.design.order_max_rows as usize,
        })
    }

    /// The cutting plan of the profiles placed in the model: the pieces of the cut list fitted
    /// into bars (see [`crate::nesting`]).
    pub fn stock_plan(&self) -> Result<crate::nesting::Plan, CadError> {
        crate::nesting::plan(self.built.enclosure.parts().values(), &self.settings.stock)
    }

    /// The cutting plan as comma separated values.
    pub fn stock_csv_text(&self) -> Result<String, CadError> {
        self.stock_plan()
            .map(|plan| crate::nesting::plan_csv(&plan, &self.settings.stock))
    }

    /// The cutting plan as lines of text in the language of the window.
    pub fn stock_text(&self) -> Result<String, CadError> {
        self.stock_plan()
            .map(|plan| crate::panels::cutplan_text_in(&plan, self.lang))
    }

    /// The pairs of placed parts that do not touch and are closer than the minimum of the
    /// settings (see [`crate::clearance`]), with the parts where the mates put them.
    pub fn clearance_report(&self) -> Result<crate::clearance::Report, CadError> {
        let placed = self.built.enclosure.try_placed_parts()?;
        crate::clearance::find_all(
            &placed,
            &self.settings.clearance,
            &self.settings.design.assembly,
        )
    }

    /// The pairs that are too close as lines of text in the language of the window.
    pub fn clearance_text(&self) -> Result<String, CadError> {
        let placed = self.placed_parts()?;
        let report = crate::clearance::find_all(
            &placed,
            &self.settings.clearance,
            &self.settings.design.assembly,
        )?;
        Ok(crate::panels::clearance_text_in(
            &report,
            &placed,
            &self.settings.clearance,
            self.lang,
        ))
    }

    /// The pairs that are too close as comma separated values.
    pub fn clearance_csv_text(&self) -> Result<String, CadError> {
        let placed = self.built.enclosure.try_placed_parts()?;
        let report = crate::clearance::find_all(
            &placed,
            &self.settings.clearance,
            &self.settings.design.assembly,
        )?;
        Ok(crate::clearance::report_csv(
            &report,
            &placed,
            &self.settings.clearance,
        ))
    }

    /// The table of where the placed parts are (with the mates applied) and the box of the whole
    /// assembly, as comma separated values; with `explode` the parts are pulled apart by that
    /// percentage first (see [`crate::placement`]).
    pub fn placement_csv_text(&self, explode: Option<u32>) -> Result<String, CadError> {
        let mut placed = self.built.enclosure.try_placed_parts()?;
        if let Some(percent) = explode {
            placed = crate::placement::explode(&placed, percent, &self.settings.placement)?;
        }
        crate::placement::table(&placed).map(|t| crate::placement::table_csv(&t))
    }

    /// The table of placements as lines of text in the language of the window, with the parts
    /// pulled apart by `explode` percent when it is given.
    pub fn placement_text(&self, explode: Option<u32>) -> Result<String, CadError> {
        let mut placed = self.placed_parts()?;
        if let Some(percent) = explode {
            placed = crate::placement::explode(&placed, percent, &self.settings.placement)?;
        }
        crate::placement::table(&placed).map(|t| crate::panels::placements_text_in(&t, self.lang))
    }

    /// The schedule of the holes of the box as lines of text in the language of the window, or
    /// with `tools` the drills and cutters they need.
    pub fn holes_text(&self, tools: bool) -> String {
        let rows = crate::schedule::rows(&self.built.enclosure);
        if tools {
            crate::panels::tools_text_in(&rows, self.lang)
        } else {
            crate::panels::holes_text_in(&rows, self.lang)
        }
    }

    /// The schedule of the holes of the box as comma separated values, or with `tools` the list of
    /// drills and cutters they need (see [`crate::schedule`]).
    pub fn holes_csv_text(&self, tools: bool) -> String {
        let rows = crate::schedule::rows(&self.built.enclosure);
        if tools {
            crate::schedule::tools_csv(&rows)
        } else {
            crate::schedule::rows_csv(&rows)
        }
    }

    /// A sketch of the project by name; without a name, the only sketch the project has.
    /// Refused with `PHOENIX-CAD-014` when there is none of that name, none at all, or several and
    /// no name was given.
    pub fn find_sketch(&self, name: Option<&str>) -> Result<Sketch, CadError> {
        match (name, self.mech.sketches.as_slice()) {
            (Some(n), _) => self
                .mech
                .sketch(n)
                .cloned()
                .ok_or_else(|| CadError::UnknownName(format!("the project has no sketch {n}"))),
            (None, [one]) => Ok(one.clone()),
            (None, []) => Err(CadError::UnknownName("the project has no sketch".into())),
            (None, _) => Err(CadError::UnknownName(format!(
                "the project has several sketches ({}): name one",
                self.sketch_names().join(", ")
            ))),
        }
    }

    /// The mass of the placed parts (with the mates applied) and their centre of mass (see
    /// [`crate::balance`]).
    pub fn balance(&self) -> Result<crate::balance::Balance, CadError> {
        let placed = self.built.enclosure.try_placed_parts()?;
        let weighed = self.weighed_bodies()?;
        crate::balance::balance_with(&placed, &weighed, &self.settings.materials)
    }

    /// The mass and the centre of mass of each turned and swept body of the model.
    fn weighed_bodies(&self) -> Result<Vec<crate::balance::Weighed>, CadError> {
        let density_of = |material: &str, name: &str| -> Result<u32, CadError> {
            self.settings
                .materials
                .get(material)
                .copied()
                .ok_or_else(|| {
                    CadError::Part(format!(
                        "the material {material} of {name} is not in the settings"
                    ))
                })
        };
        let mut out = Vec::new();
        for s in self.built.enclosure.swept().values() {
            let density = density_of(&s.spec.material, &s.spec.name)?;
            out.push(s.weigh(density, &self.settings.mesh)?);
        }
        let turned: Result<Vec<crate::balance::Weighed>, CadError> = self
            .built
            .enclosure
            .turned()
            .values()
            .map(|t| {
                let density = *self
                    .settings
                    .materials
                    .get(&t.spec.material)
                    .ok_or_else(|| {
                        CadError::Part(format!(
                            "the material {} of {} is not in the settings",
                            t.spec.material, t.spec.name
                        ))
                    })?;
                t.weigh(density, &self.settings.mesh)
            })
            .collect();
        out.extend(turned?);
        Ok(out)
    }

    /// The placed parts (with the mates applied) with their kind, material, volume, mass and box
    /// (see [`crate::partlist`]).
    pub fn part_list(&self) -> Result<crate::partlist::List, CadError> {
        crate::partlist::list_with(
            &self.placed_parts()?,
            self.built.enclosure.turned(),
            self.built.enclosure.swept(),
            &self.settings.materials,
        )
    }

    /// The bill of materials with cost of the placed parts and the turned and swept bodies, priced
    /// with the settings (see [`crate::bom`]).
    pub fn bom(&self) -> Result<crate::bom::Bom, CadError> {
        crate::bom::from_list(&self.part_list()?, &self.settings.cost)
    }

    /// The bill of materials with cost as comma separated values.
    pub fn bom_csv(&self) -> Result<String, CadError> {
        self.bom().map(|b| crate::bom::csv(&b))
    }

    /// The bill of materials with cost as lines of text in the language of the window.
    pub fn bom_text(&self) -> Result<String, CadError> {
        self.bom().map(|b| crate::bom::text_in(&b, self.lang))
    }

    /// The totals of the bill of materials by material or by kind of piece as comma separated
    /// values.
    pub fn bom_groups_csv(&self, by: crate::bom::GroupBy) -> Result<String, CadError> {
        self.bom().map(|b| crate::bom::groups_csv(&b, by))
    }

    /// The totals of the bill of materials by material or by kind of piece as lines of text in the
    /// language of the window.
    pub fn bom_groups_text(&self, by: crate::bom::GroupBy) -> Result<String, CadError> {
        self.bom()
            .map(|b| crate::bom::groups_text_in(&b, by, self.lang))
    }

    /// The bills of the assemblies of the model: the parts that mates join, each set with its own
    /// bill, and the parts and bodies that no mate holds (see [`crate::bom::by_assembly`]).
    pub fn bom_assemblies(&self) -> Result<Vec<crate::bom::AssemblyBom>, CadError> {
        crate::bom::by_assembly(
            &self.placed_parts()?,
            self.built.enclosure.turned(),
            self.built.enclosure.swept(),
            &self.settings.materials,
            self.built.enclosure.mates(),
            &self.settings.cost,
        )
    }

    /// The bills of the assemblies as comma separated values.
    pub fn bom_assemblies_csv(&self) -> Result<String, CadError> {
        self.bom_assemblies()
            .map(|a| crate::bom::assemblies_csv(&a))
    }

    /// The bills of the assemblies as lines of text in the language of the window.
    pub fn bom_assemblies_text(&self) -> Result<String, CadError> {
        self.bom_assemblies()
            .map(|a| crate::bom::assemblies_text_in(&a, self.lang))
    }

    /// The list of the placed parts as comma separated values.
    pub fn part_list_csv(&self) -> Result<String, CadError> {
        self.part_list().map(|l| crate::partlist::csv(&l))
    }

    /// The list of the placed parts as lines of text in the language of the window.
    pub fn part_list_text(&self) -> Result<String, CadError> {
        self.part_list()
            .map(|l| crate::partlist::text_in(&l, self.lang))
    }

    /// The balance of the placed parts as lines of text in the language of the window.
    pub fn balance_text(&self) -> Result<String, CadError> {
        self.balance()
            .map(|b| crate::panels::balance_text_in(&b, self.lang))
    }

    /// The parts placed in the model with the mates applied.
    fn placed_parts(&self) -> Result<std::collections::BTreeMap<Id, PartInstance>, CadError> {
        self.built.enclosure.try_placed_parts()
    }

    /// The report of a panel of the Reports menu as text in the language of the window (see
    /// [`crate::panels`]). A model with no part placed says so for the reports about parts; a
    /// refusal of the library is written as the text of its error. The panel of the drawing of a
    /// sketch has no report: it says only when the project has no sketch.
    pub fn panel_text(
        &self,
        panel: crate::panels::Panel,
        options: &crate::panels::PanelOptions,
    ) -> String {
        use crate::panels::{self, Panel};
        let lang = self.lang;
        let needs_parts = matches!(panel, Panel::CutPlan | Panel::Clearance | Panel::Placements);
        let needs_bodies = matches!(panel, Panel::PartList | Panel::Balance | Panel::Bom);
        let no_parts = self.built.enclosure.parts().is_empty();
        let no_bodies = no_parts
            && self.built.enclosure.turned().is_empty()
            && self.built.enclosure.swept().is_empty();
        if (needs_parts && no_parts) || (needs_bodies && no_bodies) {
            return Msg::PanelNoParts.tr(lang).to_string();
        }
        let text = match panel {
            Panel::CutPlan => self
                .stock_plan()
                .map(|plan| panels::cutplan_text_in(&plan, lang)),
            Panel::Holes => {
                let rows = crate::schedule::rows(&self.built.enclosure);
                Ok(if options.holes_tools {
                    panels::tools_text_in(&rows, lang)
                } else {
                    panels::holes_text_in(&rows, lang)
                })
            }
            Panel::Clearance => self.placed_parts().and_then(|placed| {
                crate::clearance::find_all(
                    &placed,
                    &self.settings.clearance,
                    &self.settings.design.assembly,
                )
                .map(|report| {
                    panels::clearance_text_in(&report, &placed, &self.settings.clearance, lang)
                })
            }),
            Panel::Placements => self.placed_parts().and_then(|placed| {
                let placed = match options.explode {
                    Some(percent) => {
                        crate::placement::explode(&placed, percent, &self.settings.placement)?
                    }
                    None => placed,
                };
                crate::placement::table(&placed).map(|t| panels::placements_text_in(&t, lang))
            }),
            Panel::PartList => self.part_list().map(|l| crate::partlist::text_in(&l, lang)),
            Panel::Bom => self.bom().map(|b| {
                let mut text = crate::bom::text_in(&b, lang);
                if let Some(by) = options.bom_group {
                    text.push('\n');
                    text.push_str(&crate::bom::groups_text_in(&b, by, lang));
                }
                if options.bom_by_assembly {
                    // a list by sets that cannot be made says why, it is not left out
                    let sets = self
                        .bom_assemblies_text()
                        .unwrap_or_else(|e| error_text(&e, lang));
                    text.push('\n');
                    text.push_str(&sets);
                }
                text
            }),
            Panel::Balance => self.balance().map(|b| panels::balance_text_in(&b, lang)),
            Panel::Section
            | Panel::ImportDxf
            | Panel::Mates
            | Panel::PartPattern
            | Panel::Compare => Ok(String::new()),
            Panel::History => Ok(self.history_text()),
            Panel::Units => Ok(self.units_panel_text()),
            Panel::Server => Ok(self.server_panel_text()),
            Panel::TitleBlock => Ok(self.title_block_panel_text()),
            Panel::SketchExport | Panel::Revolve => Ok(if self.mech.sketches.is_empty() {
                Msg::PanelNoSketch.tr(lang).to_string()
            } else {
                String::new()
            }),
        };
        text.unwrap_or_else(|e| error_text(&e, lang))
    }

    /// The figures of a sketch of the project turned about one of its axes as lines of text in the
    /// language of the window (see [`crate::revolve`]). The angle is typed in degrees and the
    /// material, when there is one, is a name of the settings; a refusal is written as the text
    /// of its error.
    pub fn revolve_panel_text(
        &self,
        sketch: &str,
        axis: crate::revolve::Axis,
        angle: &str,
        material: Option<&str>,
    ) -> String {
        let lang = self.lang;
        let figures = || -> Result<String, CadError> {
            let found = self.find_sketch(Some(sketch))?;
            let angle = crate::units::parse_angle(angle)?;
            let profile = crate::profile::Profile::from_sketch(
                &found,
                &ProfileLimits::from_settings(&self.sketch_settings),
            )?;
            let turned = crate::revolve::revolve(&profile, axis, angle)?;
            let density = match material {
                Some(name) => Some((
                    name,
                    *self.settings.materials.get(name).ok_or_else(|| {
                        CadError::UnknownName(format!("{name} is not a material of the settings"))
                    })?,
                )),
                None => None,
            };
            crate::revolve::revolve_text(&turned, density, lang)
        };
        figures().unwrap_or_else(|e| error_text(&e, lang))
    }

    /// The section of the model by the plane across `axis` at a position typed as a length (see
    /// [`crate::section`]): the model is made into triangles with the settings of the mesh, so a
    /// model that cannot be refused with `PHOENIX-CAD-048` to `-050` has no section.
    pub fn section(&self, axis: Dim, position: &str) -> Result<crate::section::Section, CadError> {
        let at = self.parse_text(position)?;
        let bodies = crate::solid::bodies(&self.built.enclosure, &self.settings.mesh)?;
        Ok(crate::section::cut(&bodies, axis, at))
    }

    /// The report of a section as lines of text in the language of the window; a refusal is
    /// written as the text of its error.
    pub fn section_panel_text(&self, axis: Dim, position: &str) -> String {
        match self.section(axis, position) {
            Ok(section) => crate::section::text_in(&section, self.lang),
            Err(e) => error_text(&e, self.lang),
        }
    }

    /// The name of the model for the title block of a drawing: the name of the project file
    /// without its extension, or `box`.
    pub fn model_name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "box".to_string(), |s| s.to_string_lossy().into_owned())
    }

    /// The text of the DXF or SVG drawing of a section (see [`crate::section::render_titled`]).
    pub fn section_drawing_text(
        &self,
        axis: Dim,
        position: &str,
        dxf: bool,
    ) -> Result<String, CadError> {
        let section = self.section(axis, position)?;
        crate::section::render_titled(
            &section,
            &self.settings.drawing,
            dxf,
            &self.settings.title_block,
            &self.model_name(),
            self.lang,
        )
    }

    /// The name suggested for the file of the drawing of a section: `section-z-15.dxf` for the
    /// plane across `z` at 15 mm (a point in the position is written as an underscore).
    pub fn section_file_name(
        &self,
        axis: Dim,
        position: &str,
        format: crate::panels::SketchFormat,
    ) -> String {
        let at = self
            .parse_text(position)
            .map_or_else(|_| "0".to_string(), |l| mm_text(l.get()).replace('.', "_"));
        format!("section-{}-{at}.{}", axis.name(), format.name())
    }

    /// Writes the drawing of a section in a file next to the project, as the drawing of a sketch
    /// is written (a name that holds a folder is refused, and so is a file that exists unless
    /// `overwrite` is true). The status bar says what happened.
    pub fn write_section_drawing(
        &mut self,
        axis: Dim,
        position: &str,
        format: crate::panels::SketchFormat,
        file: &str,
        overwrite: bool,
    ) -> bool {
        let written = self
            .section_drawing_text(axis, position, format.is_dxf())
            .and_then(|text| {
                let target = crate::panels::drawing_target(self.path.as_deref(), file)?;
                let bytes = export::write_file(
                    &target,
                    &text,
                    overwrite,
                    self.path.as_deref(),
                    self.ui.export.max_kib,
                )?;
                let name = target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok((name, bytes))
            });
        match written {
            Ok((name, bytes)) => {
                self.status = Status::Done(Msg::Exported, vec![name, bytes.to_string()]);
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// Writes a sketch of the project as a DXF or SVG drawing in a file next to the project (see
    /// [`crate::sketch_export`]). The file is only a name: one that holds a folder is refused, and
    /// so is a file that exists unless `overwrite` is true. The status bar says what happened.
    pub fn write_sketch_drawing(
        &mut self,
        sketch: &str,
        format: crate::panels::SketchFormat,
        file: &str,
        overwrite: bool,
    ) -> bool {
        match self.sketch_drawing_file(sketch, format, file, overwrite) {
            Ok((name, bytes)) => {
                self.status = Status::Done(Msg::Exported, vec![name, bytes.to_string()]);
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// [`Window::write_sketch_drawing`] with the radius of a tool compensated (see
    /// [`crate::toolpath`]). The diameter is written with its unit and the side must be chosen.
    /// Returns the sentences of the places the tool cannot make, none when it can make everything,
    /// or nothing when the file was not written; the status bar says what happened.
    pub fn write_tool_drawing(
        &mut self,
        sketch: &str,
        format: crate::panels::SketchFormat,
        file: &str,
        overwrite: bool,
        diameter: &str,
        side: Option<crate::toolpath::ToolSide>,
    ) -> Option<Vec<String>> {
        let Some(side) = side else {
            self.status = Status::Problem(Msg::ToolSideMissing, Vec::new());
            return None;
        };
        let written = crate::toolpath::ToolComp::parse(diameter, side).and_then(|tool| {
            let found = self.find_sketch(Some(sketch))?;
            let (text, warnings) = crate::sketch_export::render_compensated(
                &found,
                &self.sketch_settings,
                &self.settings.drawing,
                format.is_dxf(),
                &self.settings.title_block,
                self.lang,
                tool,
            )?;
            let (name, bytes) = self.write_drawing_text(&text, file, overwrite)?;
            let lines: Vec<String> = warnings
                .iter()
                .map(|w| w.text(self.lang, tool.diameter))
                .collect();
            Ok((name, bytes, lines))
        });
        match written {
            Ok((name, bytes, lines)) => {
                self.status = if lines.is_empty() {
                    Status::Done(Msg::Exported, vec![name, bytes.to_string()])
                } else {
                    Status::Problem(
                        Msg::ToolWritten,
                        vec![name, bytes.to_string(), lines.len().to_string()],
                    )
                };
                Some(lines)
            }
            Err(e) => {
                self.status = Status::Error(e);
                None
            }
        }
    }

    fn sketch_drawing_file(
        &self,
        sketch: &str,
        format: crate::panels::SketchFormat,
        file: &str,
        overwrite: bool,
    ) -> Result<(String, usize), CadError> {
        let found = self.find_sketch(Some(sketch))?;
        let text = crate::sketch_export::render_titled(
            &found,
            &self.sketch_settings,
            &self.settings.drawing,
            format.is_dxf(),
            &self.settings.title_block,
            self.lang,
        )?;
        self.write_drawing_text(&text, file, overwrite)
    }

    fn write_drawing_text(
        &self,
        text: &str,
        file: &str,
        overwrite: bool,
    ) -> Result<(String, usize), CadError> {
        let target = crate::panels::drawing_target(self.path.as_deref(), file)?;
        let bytes = export::write_file(
            &target,
            text,
            overwrite,
            self.path.as_deref(),
            self.ui.export.max_kib,
        )?;
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok((name, bytes))
    }

    fn refresh_fields(&mut self) {
        self.fields = self.make_fields();
    }

    fn refresh(&mut self) {
        self.info = self.measure();
        self.refresh_fields();
    }

    /// Sets the text of a field while it is typed. Nothing changes in the model until
    /// [`Window::commit`].
    pub fn type_in(&mut self, index: usize, text: String) {
        if let Some(field) = self.fields.get_mut(index) {
            field.text = text;
        }
    }

    /// Sets a field to one of its choices and commits it.
    pub fn choose(&mut self, index: usize, value: &str) {
        self.type_in(index, value.to_string());
        self.commit(index);
    }

    /// Commits the text of a field: the model is built again with it and the change is kept only
    /// when the model accepts it. A refused value is told in the status bar and the field goes
    /// back to the value it had.
    pub fn commit(&mut self, index: usize) {
        let Some(field) = self.fields.get(index).cloned() else {
            return;
        };
        if !field.editable || self.read_only {
            self.refresh_fields();
            return;
        }
        // The text of a field is rounded for the screen: a field left as it was shown must not
        // write that rounded value over the exact one.
        if self
            .make_fields()
            .get(index)
            .is_some_and(|shown| shown.text == field.text)
        {
            return;
        }
        let label = field.label.tr(self.lang).to_string();
        let result = if let Key::Fit(k) = field.key {
            self.set_manual(k, &field.text)
        } else {
            let name = fill(Msg::ChangeOf.tr(self.lang), &[&label]);
            let done = Status::Done(Msg::ChangeOf, vec![label.clone()]);
            self.edited(field.key, &field.text)
                .and_then(|(next, step)| self.change(&name, done, next, step))
        };
        if let Err(e) = result {
            self.status = Status::Problem(Msg::Refused, vec![error_text(&e, self.lang)]);
        }
        self.refresh_fields();
    }

    fn set_manual(&mut self, index: usize, text: &str) -> Result<(), CadError> {
        let length = self.parse_text(text)?;
        if length.get() <= 0 {
            return Err(CadError::NotPositive("envelope"));
        }
        if let Some(slot) = self.manual.get_mut(index) {
            *slot = length;
        }
        self.refresh();
        Ok(())
    }

    /// The recipe with one field changed, and the step to check when the change is to a step.
    fn edited(&self, key: Key, text: &str) -> Result<(Mechanical, Option<usize>), CadError> {
        let mut next = self.mech.clone();
        if let (Selection::Body, Key::Param(param)) = (self.selection, key) {
            let t = text.trim();
            match self.parse_text(t) {
                Ok(length) => next.model.set(param, Parameter::Fixed(length))?,
                Err(_) => next.model.set_expr(param, t, &self.settings.expr)?,
            }
            return Ok((next, None));
        }
        let index = self.selection.step().ok_or_else(refusal)?;
        let step = self.mech.steps.get(index).ok_or_else(refusal)?;
        let op = self.edited_operation(&step.op, key, text)?;
        match next.steps.get_mut(index) {
            Some(slot) => slot.op = op,
            None => return Err(refusal()),
        }
        Ok((next, Some(index)))
    }

    fn edited_operation(
        &self,
        op: &Operation,
        key: Key,
        text: &str,
    ) -> Result<Operation, CadError> {
        match op {
            Operation::AddHole { id, hole } => Ok(Operation::AddHole {
                id: *id,
                hole: self.edited_hole(hole, key, text)?,
            }),
            Operation::AddPost { id, post } => Ok(Operation::AddPost {
                id: *id,
                post: self.edited_post(post, key, text)?,
            }),
            Operation::AddPattern { id, pattern } => Ok(Operation::AddPattern {
                id: *id,
                pattern: self.edited_pattern(pattern, key, text)?,
            }),
            Operation::AddFins { id, fins } => Ok(Operation::AddFins {
                id: *id,
                fins: self.edited_fins(fins, key, text)?,
            }),
            Operation::AddPart { id, part } => Ok(Operation::AddPart {
                id: *id,
                part: self.edited_part(part, key, text)?,
            }),
            Operation::AddMate { id, mate } => Ok(Operation::AddMate {
                id: *id,
                mate: self.edited_mate(mate, key, text)?,
            }),
            Operation::AddTurned { id, turned } => Ok(Operation::AddTurned {
                id: *id,
                turned: self.edited_turned(turned, key, text)?,
            }),
            Operation::AddSwept { id, swept } => Ok(Operation::AddSwept {
                id: *id,
                swept: self.edited_swept(swept, key, text)?,
            }),
            Operation::SetEdging(edging) => {
                Ok(Operation::SetEdging(self.edited_edging(edging, key, text)?))
            }
            Operation::SetLid(Some(lid)) => {
                Ok(Operation::SetLid(Some(self.edited_lid(lid, key, text)?)))
            }
            Operation::Extrude {
                id,
                sketch,
                height,
                outlines,
                taper,
            } => Ok(Operation::Extrude {
                id: *id,
                sketch: self.edited_sketch(sketch, key, text)?,
                height: if key == Key::Height {
                    self.parse_text(text)?
                } else {
                    *height
                },
                outlines: self.edited_outlines(outlines, key, text)?,
                taper: if key == Key::Taper {
                    parse_angle(text)?
                } else {
                    *taper
                },
            }),
            Operation::Pocket {
                id,
                sketch,
                depth,
                outlines,
                taper,
            } => Ok(Operation::Pocket {
                id: *id,
                sketch: self.edited_sketch(sketch, key, text)?,
                depth: if key == Key::PocketDepth {
                    self.parse_depth(text)?
                } else {
                    *depth
                },
                outlines: self.edited_outlines(outlines, key, text)?,
                taper: if key == Key::Taper {
                    parse_angle(text)?
                } else {
                    *taper
                },
            }),
            _ => Err(refusal()),
        }
    }

    /// The draft angle of an extrusion or a pocket, in degrees.
    fn taper_field(taper: Angle, writable: bool) -> Field {
        Field {
            key: Key::Taper,
            label: Msg::FieldTaper,
            text: format_angle(taper),
            note: String::new(),
            input: Input::Text,
            editable: writable,
        }
    }

    /// The outlines of an extrusion or a pocket as text: the elements that name them, or the
    /// word for all of them.
    fn outlines_field(&self, outlines: &[ElementId], writable: bool) -> Field {
        let names: Vec<String> = outlines.iter().map(ElementId::to_string).collect();
        Field {
            key: Key::Outlines,
            label: Msg::FieldOutlines,
            text: if names.is_empty() {
                Msg::AllOutlines.tr(self.lang).to_string()
            } else {
                names.join(", ")
            },
            note: String::new(),
            input: Input::Text,
            editable: writable,
        }
    }

    /// The outlines after an edit: empty text or the word for all takes every outline.
    fn edited_outlines(
        &self,
        now: &[ElementId],
        key: Key,
        text: &str,
    ) -> Result<Vec<ElementId>, CadError> {
        if key != Key::Outlines {
            return Ok(now.to_vec());
        }
        let text = text.trim();
        if text.is_empty() || text == Msg::AllOutlines.tr(self.lang) {
            return Ok(Vec::new());
        }
        let mut out = text
            .split([',', ' '])
            .filter(|w| !w.is_empty())
            .map(|w| element_of(w).ok_or_else(|| CadError::UnknownName(w.to_string())))
            .collect::<Result<Vec<_>, _>>()?;
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// A pattern after an edit of the field `key`: a field of the seed, or of the layout.
    fn edited_pattern(
        &self,
        pattern: &PatternOp,
        key: Key,
        text: &str,
    ) -> Result<PatternOp, CadError> {
        let mut p = pattern.clone();
        match key {
            Key::PatternLayout => p.layout = self.switched_layout(pattern, text.trim())?,
            Key::PatternCount => {
                let n = text
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| CadError::ValueOutOfRange("count"))?;
                let count = Count::new(n)?;
                match &mut p.layout {
                    Layout::Linear { count: c, .. } | Layout::Circular { count: c, .. } => {
                        *c = count;
                    }
                }
            }
            Key::StepU | Key::StepV => match &mut p.layout {
                Layout::Linear { step, .. } => {
                    let length = self.parse_text(text)?;
                    if key == Key::StepU {
                        step.0 = length;
                    } else {
                        step.1 = length;
                    }
                }
                Layout::Circular { .. } => return Err(refusal()),
            },
            Key::CenterU | Key::CenterV => match &mut p.layout {
                Layout::Circular { center, .. } => {
                    let length = self.parse_text(text)?;
                    if key == Key::CenterU {
                        center.0 = length;
                    } else {
                        center.1 = length;
                    }
                }
                Layout::Linear { .. } => return Err(refusal()),
            },
            Key::StepAngle => match &mut p.layout {
                Layout::Circular { step, .. } => *step = parse_angle(text)?,
                Layout::Linear { .. } => return Err(refusal()),
            },
            _ => {
                p.seed = match &pattern.seed {
                    Seed::Hole(hole) => Seed::Hole(self.edited_hole(hole, key, text)?),
                    Seed::Post(post) => Seed::Post(self.edited_post(post, key, text)?),
                }
            }
        }
        Ok(p)
    }

    /// A set of cooling fins after an edit of the field `key`.
    fn edited_fins(&self, fins: &FinSet, key: Key, text: &str) -> Result<FinSet, CadError> {
        let mut s = fins.clone();
        match key {
            Key::Name => s.name = text.trim().to_string(),
            Key::Face => {
                s.face = Face::from_name(text.trim())
                    .ok_or_else(|| CadError::Reference(text.trim().to_string()))?;
            }
            Key::FinDirection => {
                s.along = FinAxis::from_name(text.trim())
                    .ok_or_else(|| CadError::Reference(text.trim().to_string()))?;
            }
            Key::FinCount => {
                let n = text
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| CadError::ValueOutOfRange("count"))?;
                s.count = Count::new(n)?;
            }
            Key::FinThickness => s.thickness = self.parse_text(text)?,
            Key::FinHeight => s.height = self.parse_text(text)?,
            Key::FinPitch => s.pitch = self.parse_text(text)?,
            Key::FinFirst => s.first = self.parse_text(text)?,
            Key::FinStart => s.start = self.parse_text(text)?,
            Key::FinLength => s.length = self.parse_text(text)?,
            _ => return Err(refusal()),
        }
        Ok(s)
    }

    /// The layout a pattern gets when it is changed to `kind` (`linear` or `circular`): a line
    /// starts with the step of the settings, a circle with its centre the radius of the settings
    /// away from the seed along both axes and the angle of the settings. The count stays.
    fn switched_layout(&self, pattern: &PatternOp, kind: &str) -> Result<Layout, CadError> {
        let count = pattern.layout.count();
        let d = &self.ui.new_step;
        match (kind, pattern.layout) {
            ("linear", Layout::Linear { .. }) | ("circular", Layout::Circular { .. }) => {
                Ok(pattern.layout)
            }
            ("linear", Layout::Circular { .. }) => Ok(Layout::Linear {
                step: (d.pattern_step, Length::ZERO),
                count,
            }),
            ("circular", Layout::Linear { .. }) => {
                let (a, b) = pattern.seed_position();
                Ok(Layout::Circular {
                    center: (
                        a.checked_add(d.pattern_radius)?,
                        b.checked_add(d.pattern_radius)?,
                    ),
                    step: d.pattern_angle,
                    count,
                })
            }
            _ => Err(CadError::Reference(kind.to_string())),
        }
    }

    /// The name of the sketch of a feature after an edit of the field `key`.
    fn edited_sketch(&self, sketch: &str, key: Key, text: &str) -> Result<String, CadError> {
        match key {
            Key::Sketch => {
                let name = text.trim();
                check_sketch_name(name)?;
                Ok(name.to_string())
            }
            Key::Height | Key::PocketDepth | Key::Outlines | Key::Taper => Ok(sketch.to_string()),
            _ => Err(refusal()),
        }
    }

    fn edited_hole(&self, hole: &Hole, key: Key, text: &str) -> Result<Hole, CadError> {
        let mut h = hole.clone();
        match key {
            Key::Name => h.name = text.trim().to_string(),
            Key::Face => {
                h.face = Face::from_name(text.trim())
                    .ok_or_else(|| CadError::Reference(text.trim().to_string()))?;
            }
            Key::U => h.u = self.parse_text(text)?,
            Key::V => h.v = self.parse_text(text)?,
            Key::Diameter => h.diameter = self.parse_text(text)?,
            _ => return Err(refusal()),
        }
        Ok(h)
    }

    fn edited_post(&self, post: &Post, key: Key, text: &str) -> Result<Post, CadError> {
        let mut p = post.clone();
        match key {
            Key::Name => p.name = text.trim().to_string(),
            Key::PostX => p.x = self.parse_text(text)?,
            Key::PostY => p.y = self.parse_text(text)?,
            Key::PostOuter => p.outer_diameter = self.parse_text(text)?,
            Key::PostHeight => p.height = self.parse_text(text)?,
            Key::BoreDiameter => p.bore_diameter = self.parse_text(text)?,
            Key::BoreDepth => p.bore_depth = self.parse_text(text)?,
            _ => return Err(refusal()),
        }
        Ok(p)
    }

    fn edited_edging(&self, edging: &Edging, key: Key, text: &str) -> Result<Edging, CadError> {
        let mut e = *edging;
        match key {
            Key::EdgeKind(index) => {
                let old = edge_at(&e, index);
                let size = if old.is_sharp() {
                    self.ui.edge_size
                } else {
                    old.size()
                };
                let next = match text.trim() {
                    "sharp" => Treatment::Sharp,
                    "round" => Treatment::Round(size),
                    "chamfer" => Treatment::Chamfer(size),
                    other => return Err(CadError::Reference(other.to_string())),
                };
                set_edge(&mut e, index, next);
            }
            Key::EdgeSize(index) => {
                let size = self.parse_text(text)?;
                let next = match edge_at(&e, index) {
                    Treatment::Sharp => Treatment::Sharp,
                    Treatment::Round(_) => Treatment::Round(size),
                    Treatment::Chamfer(_) => Treatment::Chamfer(size),
                };
                set_edge(&mut e, index, next);
            }
            _ => return Err(refusal()),
        }
        Ok(e)
    }

    fn edited_lid(&self, lid: &Lid, key: Key, text: &str) -> Result<Lid, CadError> {
        let mut l = lid.clone();
        match key {
            Key::LidHole => l.hole_diameter = self.parse_text(text)?,
            Key::LidClearance => l.clearance = self.parse_text(text)?,
            Key::LipThickness | Key::LipDepth => {
                let length = self.parse_text(text)?;
                let lip = l.lip.as_mut().ok_or_else(refusal)?;
                if key == Key::LipThickness {
                    lip.thickness = length;
                } else {
                    lip.depth = length;
                }
            }
            _ => return Err(refusal()),
        }
        Ok(l)
    }

    /// Keeps a changed recipe when the model accepts it: it must build, and the step that was
    /// edited must be applied (or be suppressed or after the tip). The change is recorded in the
    /// history under `name` and `done` is what the status bar says afterwards.
    fn change(
        &mut self,
        name: &str,
        done: Status,
        next: Mechanical,
        check_step: Option<usize>,
    ) -> Result<(), CadError> {
        if next == self.mech {
            return Ok(());
        }
        let mut next = next;
        if next.vars != self.mech.vars {
            self.recalculate_sketches(&mut next)?;
        }
        let built = self.rebuild(&next)?;
        if let Some(index) = check_step {
            if let Some(StepState::Failed(e)) = built.states.get(index) {
                return Err(e.clone());
            }
        }
        let before = std::mem::replace(&mut self.mech, next);
        self.history.record(name, before);
        self.built = built;
        self.dirty = true;
        self.status = done;
        self.refresh();
        Ok(())
    }

    /// Calculates the dimensions of the sketches of `next` that are written as formulas with its variables and solves them
    /// again, so that what is built from a sketch follows the variables. A sketch that cannot be solved with them refuses
    /// the change and is named; one whose formulas could not be calculated before either is left as it is.
    fn recalculate_sketches(&self, next: &mut Mechanical) -> Result<(), CadError> {
        let names: Vec<String> = next.sketches.iter().map(|s| s.name().to_string()).collect();
        for name in names {
            let Some(held) = next.sketch(&name) else {
                continue;
            };
            let mut sketch = held.clone();
            if let Err(e) = sketch.resolve_dimensions(&next.vars, &self.settings) {
                if held
                    .clone()
                    .resolve_dimensions(&self.mech.vars, &self.settings)
                    .is_err()
                {
                    continue;
                }
                return Err(CadError::SketchConstraint(format!("{name}: {e}")));
            }
            if sketch == *held {
                continue;
            }
            if !matches!(
                sketch.solve(&self.sketch_settings)?,
                crate::sketch::solver::Outcome::Solved { .. }
            ) {
                return Err(CadError::SketchOverConstrained(format!(
                    "the sketch {name} cannot be solved with these values"
                )));
            }
            next.put_sketch(sketch);
            self.follow_sketch(next, &name)?;
        }
        Ok(())
    }

    /// Suppresses the selected step or brings it back.
    pub fn toggle_suppressed(&mut self) {
        let Some(index) = self.selection.step() else {
            return;
        };
        if self.read_only {
            self.status = Status::Problem(Msg::ReadOnlyBadge, Vec::new());
            return;
        }
        let Some(step) = self.mech.steps.get(index) else {
            return;
        };
        let label = step_label(step);
        let mut next = self.mech.clone();
        if let Some(slot) = next.steps.get_mut(index) {
            slot.suppressed = !slot.suppressed;
        }
        let name = fill(Msg::ToggleStep.tr(self.lang), &[&label]);
        let done = Status::Done(Msg::ToggleStep, vec![label]);
        if let Err(e) = self.change(&name, done, next, None) {
            self.status = Status::Problem(Msg::Refused, vec![error_text(&e, self.lang)]);
        }
        self.refresh_fields();
    }

    // -----------------------------------------------------------------------------------------
    // The sheet of variables
    // -----------------------------------------------------------------------------------------

    /// The rows of the sheet of variables, in the order of the names.
    pub fn sheet(&self) -> Vec<SheetRow> {
        self.mech
            .vars
            .names()
            .into_iter()
            .filter_map(|name| {
                let held = self.mech.vars.get_value(name)?;
                let value = match held {
                    VarValue::Length(length) => length,
                    _ => Length::ZERO,
                };
                Some(SheetRow {
                    name: name.to_string(),
                    text: self.variable_text(held),
                    value,
                    kind: held.kind(),
                    used_by: self.dependents_of(name),
                })
            })
            .collect()
    }

    /// The parameters whose value depends on a variable: the ones that name it and, going on, the
    /// ones whose formula names one of those.
    fn dependents_of(&self, variable: &str) -> Vec<Param> {
        let shadowed = Param::from_name(variable).is_some();
        let mut found: Vec<Param> = Vec::new();
        loop {
            let before = found.len();
            for (param, definition) in self.mech.model.entries() {
                if found.contains(&param) {
                    continue;
                }
                let uses = match definition {
                    Parameter::Fixed(_) => false,
                    Parameter::Variable(name) => name == variable,
                    Parameter::Expr(expr) => expr.names().iter().any(|(name, _)| {
                        (name == variable && !shadowed)
                            || Param::from_name(name).is_some_and(|p| found.contains(&p))
                    }),
                };
                if uses {
                    found.push(param);
                }
            }
            if found.len() == before {
                break;
            }
        }
        found.sort();
        found
    }

    /// The words that name the parameters a row is used by, or that it is not used.
    pub fn used_by_text(&self, row: &SheetRow) -> String {
        if row.used_by.is_empty() {
            return Msg::VariableUnused.tr(self.lang).to_string();
        }
        let labels: Vec<&str> = row
            .used_by
            .iter()
            .map(|p| param_msg(*p).tr(self.lang))
            .collect();
        labels.join(", ")
    }

    /// What a text typed for a variable calculates to: a length with or without its unit, or a
    /// formula over the variables and the constants of the settings.
    pub fn variable_value(&self, text: &str) -> Result<Length, CadError> {
        let t = text.trim();
        if let Ok(length) = self.parse_text(t) {
            return Ok(length);
        }
        let formula = if t.chars().any(char::is_alphabetic) {
            t.to_string()
        } else {
            format!("({t}) * 1 {}", self.settings.unit.suffix())
        };
        let names = VariableNames {
            vars: &self.mech.vars,
            constants: &self.settings.constants,
        };
        parse(&formula, &self.settings.expr)?.eval_length(&names, &self.settings.expr)
    }

    /// Gives a variable a value or a formula, creating the variable when there is none. A variable
    /// keeps what it holds (a length, a number or an angle) and the text is read as that kind. The
    /// parameters that use it are calculated again; when the model does not accept the new value
    /// nothing changes.
    pub fn set_variable(&mut self, name: &str, text: &str) {
        if self.read_only_refusal() {
            return;
        }
        let kind = self
            .mech
            .vars
            .get_value(name.trim())
            .map_or(VarKind::Length, VarValue::kind);
        let result = self.variable_change(name.trim(), text, false, kind);
        self.finish(result);
    }

    /// Adds a variable that does not exist yet, and holds a length.
    pub fn add_variable(&mut self, name: &str, text: &str) {
        self.add_variable_kind(name, text, VarKind::Length);
    }

    fn variable_change(
        &mut self,
        name: &str,
        text: &str,
        new: bool,
        kind: VarKind,
    ) -> Result<(), CadError> {
        if new && self.mech.vars.get_value(name).is_some() {
            return Err(CadError::Duplicate(name.to_string()));
        }
        // a variable that follows a drawing is changed in the drawing
        if self.mech.links.contains_key(name) {
            return Err(CadError::InUse(name.to_string()));
        }
        let value = self.variable_value_of(text, kind)?;
        let mut next = self.mech.clone();
        next.vars.set_value(name, value)?;
        let shown = vec![name.to_string(), self.variable_text(value)];
        let title = fill(Msg::VariableChanged.tr(self.lang), &[&shown[0], &shown[1]]);
        self.change(
            &title,
            Status::Done(Msg::VariableChanged, shown),
            next,
            None,
        )
    }

    /// Takes a variable away. A variable that a parameter still uses is refused, and the box
    /// stays as it was.
    pub fn remove_variable(&mut self, name: &str) {
        if self.read_only_refusal() {
            return;
        }
        let result = self.variable_removal(name);
        self.finish(result);
    }

    fn variable_removal(&mut self, name: &str) -> Result<(), CadError> {
        let mut next = self.mech.clone();
        next.vars.remove(name)?;
        next.links.remove(name);
        if !self.dependents_of(name).is_empty() {
            return Err(CadError::InUse(name.to_string()));
        }
        let title = fill(Msg::VariableRemoved.tr(self.lang), &[name]);
        let done = Status::Done(Msg::VariableRemoved, vec![name.to_string()]);
        self.change(&title, done, next, None)
    }

    /// Says in the status bar that the project is read-only and answers true when it is.
    fn read_only_refusal(&mut self) -> bool {
        if self.read_only {
            self.status = Status::Problem(Msg::ReadOnlyBadge, Vec::new());
        }
        self.read_only
    }

    /// Tells a refusal in the status bar and brings the fields up to date.
    fn finish(&mut self, result: Result<(), CadError>) {
        if let Err(e) = result {
            self.status = Status::Problem(Msg::Refused, vec![error_text(&e, self.lang)]);
        }
        self.refresh_fields();
    }

    // -----------------------------------------------------------------------------------------
    // Adding and removing steps
    // -----------------------------------------------------------------------------------------

    /// Every id the recipe uses, for a step, a hole of the board or a post made for one.
    fn used_ids(&self) -> Vec<Id> {
        let mut ids = Vec::new();
        for step in &self.mech.steps {
            match &step.op {
                Operation::AddHole { id, .. }
                | Operation::ReplaceHole { id, .. }
                | Operation::RemoveHole { id }
                | Operation::RemovePost { id }
                | Operation::Extrude { id, .. }
                | Operation::Pocket { id, .. }
                | Operation::RemoveFeature { id }
                | Operation::RemovePattern { id }
                | Operation::AddFins { id, .. }
                | Operation::RemoveFins { id }
                | Operation::AddPart { id, .. }
                | Operation::RemovePart { id }
                | Operation::AddMate { id, .. }
                | Operation::RemoveMate { id }
                | Operation::AddTurned { id, .. }
                | Operation::RemoveTurned { id }
                | Operation::AddSwept { id, .. }
                | Operation::RemoveSwept { id } => ids.push(*id),
                Operation::AddPattern { id, pattern } => ids.extend(pattern.instance_ids(*id)),
                Operation::AddPost { id, post } | Operation::ReplacePost { id, post } => {
                    ids.push(*id);
                    ids.extend(post.board_hole);
                }
                _ => {}
            }
        }
        if let Some(board) = &self.mech.board {
            ids.extend(board.holes.iter().map(|h| h.id));
        }
        ids
    }

    /// An id that nothing in the recipe uses, the same for the same recipe.
    fn fresh_id(&self) -> Result<Id, CadError> {
        let used = self.used_ids();
        let start = 0x1000 + self.mech.steps.len() as u64;
        for n in start..start + 0x1000 {
            let id = Id::from_parts(1_700_000_000_000, (n & 0x0fff) as u16, n)
                .map_err(|_| CadError::ValueOutOfRange("id"))?;
            if !used.contains(&id) {
                return Ok(id);
            }
        }
        Err(CadError::ValueOutOfRange("id"))
    }

    /// The operation of a new step and its name, for the `attempt`-th position tried.
    fn new_operation(&self, kind: NewStep, attempt: u32) -> Result<(Operation, String), CadError> {
        let d = &self.ui.new_step;
        let moved = d
            .pitch
            .get()
            .checked_mul(i64::from(attempt))
            .ok_or(CadError::Overflow("pitch"))?;
        let shift = Length::new(moved)?;
        match kind {
            NewStep::Hole => {
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddHole { .. }))
                    .count();
                let name = fill(Msg::NameHole.tr(self.lang), &[&(count + 1).to_string()]);
                let hole = Hole {
                    name: name.clone(),
                    face: d.hole_face,
                    u: d.hole_u.checked_add(shift)?,
                    v: d.hole_v,
                    diameter: d.hole_diameter,
                    style: HoleStyle::Plain,
                };
                Ok((
                    Operation::AddHole {
                        id: self.fresh_id()?,
                        hole,
                    },
                    name,
                ))
            }
            NewStep::Post => {
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddPost { .. }))
                    .count();
                let name = fill(Msg::NamePost.tr(self.lang), &[&(count + 1).to_string()]);
                let post = Post {
                    name: name.clone(),
                    board_hole: None,
                    x: d.post_x.checked_add(shift)?,
                    y: d.post_y,
                    outer_diameter: d.post_outer,
                    height: d.post_height,
                    kind: d.post_kind,
                    bore_diameter: d.post_bore_diameter,
                    bore_depth: d.post_bore_depth,
                    base: None,
                };
                Ok((
                    Operation::AddPost {
                        id: self.fresh_id()?,
                        post,
                    },
                    name,
                ))
            }
            NewStep::HolePattern | NewStep::PostPattern => {
                let is_hole = kind == NewStep::HolePattern;
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| match &s.op {
                        Operation::AddPattern { pattern, .. } => {
                            matches!(pattern.seed, Seed::Hole(_)) == is_hole
                        }
                        _ => false,
                    })
                    .count();
                let n = (count + 1).to_string();
                let (msg, seed) = if is_hole {
                    let name = fill(Msg::NameHolePattern.tr(self.lang), &[&n]);
                    (
                        name.clone(),
                        Seed::Hole(Hole {
                            name,
                            face: d.hole_face,
                            u: d.hole_u.checked_add(shift)?,
                            v: d.hole_v,
                            diameter: d.hole_diameter,
                            style: HoleStyle::Plain,
                        }),
                    )
                } else {
                    let name = fill(Msg::NamePostPattern.tr(self.lang), &[&n]);
                    (
                        name.clone(),
                        Seed::Post(Post {
                            name,
                            board_hole: None,
                            x: d.post_x.checked_add(shift)?,
                            y: d.post_y,
                            outer_diameter: d.post_outer,
                            height: d.post_height,
                            kind: d.post_kind,
                            bore_diameter: d.post_bore_diameter,
                            bore_depth: d.post_bore_depth,
                            base: None,
                        }),
                    )
                };
                let pattern = PatternOp {
                    seed,
                    layout: Layout::Linear {
                        step: (d.pattern_step, Length::ZERO),
                        count: Count::new(i64::from(d.pattern_count))?,
                    },
                };
                Ok((
                    Operation::AddPattern {
                        id: self.fresh_id()?,
                        pattern,
                    },
                    msg,
                ))
            }
            NewStep::Fins => {
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddFins { .. }))
                    .count();
                let name = fill(Msg::NameFins.tr(self.lang), &[&(count + 1).to_string()]);
                let fins = FinSet {
                    name: name.clone(),
                    face: d.fin_face,
                    along: d.fin_along,
                    count: Count::new(i64::from(d.fin_count))?,
                    thickness: d.fin_thickness,
                    height: d.fin_height,
                    pitch: d.fin_pitch,
                    first: d.fin_first.checked_add(shift)?,
                    start: d.fin_start,
                    length: d.fin_length,
                };
                Ok((
                    Operation::AddFins {
                        id: self.fresh_id()?,
                        fins,
                    },
                    name,
                ))
            }
            NewStep::Part => {
                let library = self
                    .library
                    .as_ref()
                    .ok_or_else(|| CadError::Part("no library is open".to_string()))?;
                let chosen = library
                    .parts
                    .get(self.catalog_choice)
                    .or_else(|| library.parts.first())
                    .ok_or_else(|| CadError::Part("the library has no part".to_string()))?;
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddPart { .. }))
                    .count();
                let name = fill(Msg::NamePart.tr(self.lang), &[&(count + 1).to_string()]);
                let cut = match chosen.shape {
                    Shape::Profile { default_cut, .. } => Some(default_cut),
                    _ => None,
                };
                let part = PartInstance {
                    name: name.clone(),
                    library: library.name.clone(),
                    part: chosen.clone(),
                    at: [d.part_x.checked_add(shift)?, d.part_y, d.part_z],
                    orientation: Orientation {
                        axis: d.part_axis,
                        roll: d.part_roll,
                    },
                    cut,
                };
                Ok((
                    Operation::AddPart {
                        id: self.fresh_id()?,
                        part,
                    },
                    name,
                ))
            }
            NewStep::Mate => {
                // the parts and the turned and swept bodies that are there, in the order of their
                // steps (a body is mated by its box)
                let e = &self.built.enclosure;
                let ids: Vec<Id> = self
                    .mech
                    .steps
                    .iter()
                    .take(self.mech.tip)
                    .filter_map(|s| match &s.op {
                        Operation::AddPart { id, .. } if e.parts().contains_key(id) => Some(*id),
                        Operation::AddTurned { id, .. } | Operation::AddSwept { id, .. }
                            if e.is_body(id) =>
                        {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .collect();
                let selected = match self.selection {
                    Selection::Part(i) | Selection::Turned(i) | Selection::Swept(i) => {
                        match self.mech.steps.get(i).map(|s| &s.op) {
                            Some(
                                Operation::AddPart { id, .. }
                                | Operation::AddTurned { id, .. }
                                | Operation::AddSwept { id, .. },
                            ) => Some(*id),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let placed = selected
                    .filter(|id| ids.contains(id))
                    .or_else(|| ids.last().copied())
                    .ok_or_else(|| CadError::Mate("the model has no part".to_string()))?;
                let at = ids.iter().position(|id| *id == placed).unwrap_or(0);
                let fixed = if at > 0 {
                    ids[at - 1]
                } else {
                    *ids.get(1).ok_or_else(|| {
                        CadError::Mate("a mate needs two parts in the model".to_string())
                    })?
                };
                let kind = d.mate_of(&d.mate_kind).ok_or_else(refusal)?;
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddMate { .. }))
                    .count();
                let name = fill(Msg::NameMate.tr(self.lang), &[&(count + 1).to_string()]);
                Ok((
                    Operation::AddMate {
                        id: self.fresh_id()?,
                        mate: Mate {
                            a: fixed,
                            b: placed,
                            kind,
                        },
                    },
                    name,
                ))
            }
            NewStep::Extrude | NewStep::Pocket => {
                let sketch = self
                    .active_sketch
                    .as_ref()
                    .filter(|name| self.mech.sketch(name).is_some())
                    .cloned()
                    .or_else(|| self.mech.sketches.first().map(|s| s.name().to_string()))
                    .ok_or_else(|| CadError::Feature("the project has no sketch".to_string()))?;
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| {
                        matches!(s.op, Operation::Extrude { .. } | Operation::Pocket { .. })
                    })
                    .count();
                let id = self.fresh_id()?;
                let n = (count + 1).to_string();
                if kind == NewStep::Extrude {
                    Ok((
                        Operation::Extrude {
                            id,
                            sketch,
                            height: d.extrude_height,
                            outlines: Vec::new(),
                            taper: crate::units::Angle::ZERO,
                        },
                        fill(Msg::NameExtrude.tr(self.lang), &[&n]),
                    ))
                } else {
                    let depth = (d.pocket_depth.get() > 0).then_some(d.pocket_depth);
                    Ok((
                        Operation::Pocket {
                            id,
                            sketch,
                            depth,
                            outlines: Vec::new(),
                            taper: crate::units::Angle::ZERO,
                        },
                        fill(Msg::NamePocket.tr(self.lang), &[&n]),
                    ))
                }
            }
            NewStep::Turned => {
                let sketch = self
                    .active_sketch
                    .as_ref()
                    .filter(|name| self.mech.sketch(name).is_some())
                    .cloned()
                    .or_else(|| self.mech.sketches.first().map(|s| s.name().to_string()))
                    .ok_or_else(|| CadError::Feature("the project has no sketch".to_string()))?;
                if !self.settings.materials.contains_key(&d.turned_material) {
                    return Err(CadError::UnknownName(d.turned_material.clone()));
                }
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddTurned { .. }))
                    .count();
                let name = fill(Msg::NameTurned.tr(self.lang), &[&(count + 1).to_string()]);
                let turned = TurnedSpec {
                    name: name.clone(),
                    sketch,
                    axis: self.ui.panels.revolve_axis,
                    angle: crate::units::Angle::from_deg(i64::from(self.ui.panels.revolve_angle))?,
                    at: [d.part_x.checked_add(shift)?, d.part_y, d.part_z],
                    material: d.turned_material.clone(),
                };
                Ok((
                    Operation::AddTurned {
                        id: self.fresh_id()?,
                        turned,
                    },
                    name,
                ))
            }
            NewStep::Swept => {
                // the profile is the active sketch (the first one when none is) and the path the
                // first sketch that is not the profile
                let profile = self
                    .active_sketch
                    .as_ref()
                    .filter(|name| self.mech.sketch(name).is_some())
                    .cloned()
                    .or_else(|| self.mech.sketches.first().map(|s| s.name().to_string()))
                    .ok_or_else(|| CadError::Feature("the project has no sketch".to_string()))?;
                let path = self
                    .mech
                    .sketches
                    .iter()
                    .map(|s| s.name().to_string())
                    .find(|name| *name != profile)
                    .ok_or_else(|| {
                        CadError::Feature(
                            "a swept body needs two sketches, the profile and the path".to_string(),
                        )
                    })?;
                if !self.settings.materials.contains_key(&d.turned_material) {
                    return Err(CadError::UnknownName(d.turned_material.clone()));
                }
                let count = self
                    .mech
                    .steps
                    .iter()
                    .filter(|s| matches!(s.op, Operation::AddSwept { .. }))
                    .count();
                let name = fill(Msg::NameSwept.tr(self.lang), &[&(count + 1).to_string()]);
                let swept = SweptSpec {
                    name: name.clone(),
                    profile,
                    path,
                    at: [d.part_x.checked_add(shift)?, d.part_y, d.part_z],
                    material: d.turned_material.clone(),
                };
                Ok((
                    Operation::AddSwept {
                        id: self.fresh_id()?,
                        swept,
                    },
                    name,
                ))
            }
            NewStep::Edging => {
                if self
                    .mech
                    .steps
                    .iter()
                    .any(|s| matches!(s.op, Operation::SetEdging(_)))
                {
                    return Err(CadError::Duplicate("edges".to_string()));
                }
                let edging = Edging {
                    vertical: Treatment::Round(self.ui.edge_size),
                    top: Treatment::Sharp,
                    bottom: Treatment::Sharp,
                };
                Ok((
                    Operation::SetEdging(edging),
                    Msg::NameEdging.tr(self.lang).to_string(),
                ))
            }
        }
    }

    /// Adds a step at the tip of the history and selects it. A hole or a post starts where the
    /// settings say and moves along until the model accepts it; when no position is accepted
    /// nothing changes. The addition is one entry of the history.
    pub fn add_step(&mut self, kind: NewStep) {
        if self.read_only_refusal() {
            return;
        }
        let result = self.step_addition(kind);
        self.finish(result);
    }

    fn step_addition(&mut self, kind: NewStep) -> Result<(), CadError> {
        let tries = match kind {
            NewStep::Edging
            | NewStep::Extrude
            | NewStep::Pocket
            | NewStep::Mate
            | NewStep::Turned
            | NewStep::Swept => 1,
            NewStep::Hole
            | NewStep::Post
            | NewStep::HolePattern
            | NewStep::PostPattern
            | NewStep::Fins
            | NewStep::Part => self.ui.new_step.tries,
        };
        let mut last = refusal();
        for attempt in 0..tries {
            let (op, label) = self.new_operation(kind, attempt)?;
            let mut next = self.mech.clone();
            let index = next.tip.min(next.steps.len());
            next.steps.insert(
                index,
                Step {
                    name: label.clone(),
                    op,
                    suppressed: false,
                },
            );
            next.tip = index + 1;
            let title = fill(Msg::StepAdded.tr(self.lang), &[&label]);
            let done = Status::Done(Msg::StepAdded, vec![label]);
            match self.change(&title, done, next, Some(index)) {
                Ok(()) => {
                    if let Some(step) = self.mech.steps.get(index) {
                        self.selection = the_selection_of(index, step);
                    }
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// The names of the sketches of the project.
    pub fn sketch_names(&self) -> Vec<String> {
        self.mech
            .sketches
            .iter()
            .map(|s| s.name().to_string())
            .collect()
    }

    /// Puts a sketch in the project (replacing the one of the same name) and makes it the one
    /// the next extrusion or pocket uses. One entry of the history; the steps that use the sketch
    /// are built again from it. False when the project did not take it (the status bar says why).
    pub fn keep_sketch(&mut self, sketch: Sketch) -> bool {
        if self.read_only_refusal() {
            return false;
        }
        // what cannot be read back is not put in the project
        if let Err(e) = sketch.check_limits(&self.sketch_settings) {
            self.status = Status::Error(e);
            return false;
        }
        let name = sketch.name().to_string();
        let mut next = self.mech.clone();
        if next.sketches.len() >= self.sketch_settings.max_sketches && next.sketch(&name).is_none()
        {
            self.status = Status::Error(CadError::ValueOutOfRange("sketches"));
            return false;
        }
        next.put_sketch(sketch);
        if let Err(e) = self.follow_sketch(&mut next, &name) {
            self.finish(Err(e));
            return false;
        }
        let title = fill(Msg::SketchKept.tr(self.lang), &[&name]);
        let done = Status::Done(Msg::SketchKept, vec![name.clone()]);
        let result = self.change(&title, done, next, None);
        let kept = result.is_ok();
        if kept {
            self.active_sketch = Some(name);
        }
        self.finish(result);
        kept
    }

    /// Reads a sketch file (`.phoenixsketch`) and puts it in the project: the way in for the
    /// sketches that were kept next to a project before they could be kept inside it.
    pub fn import_sketch_file(&mut self, path: &Path) -> bool {
        match sketch_file::read_file(path, &self.sketch_settings) {
            Ok(sketch) => {
                self.keep_sketch(sketch);
                !self.status.is_problem()
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// Reads a flat DXF drawing and puts the sketch it makes in the project (see
    /// [`crate::dxf_import`]): the lines, circles and arcs of the drawing, on the face and in the
    /// unit (`mm`, `cm`, `m` or `in`) that are given, under the name given or, when that is empty,
    /// under the name of the file. One entry of the history. On success the text says what was
    /// read and what was left out, in the language of the window; a refusal is in the status bar
    /// and the project is as it was.
    pub fn import_dxf(
        &mut self,
        path: &Path,
        name: &str,
        face: Face,
        unit: &str,
    ) -> Option<String> {
        self.import_dxf_layers(path, name, face, unit, "")
    }

    /// The names in a line of layers typed as `CUT, HOLES` (separated by commas or semicolons,
    /// the empty ones dropped).
    fn layer_names(typed: &str) -> Vec<String> {
        typed
            .split([',', ';'])
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    /// The text of a DXF drawing, read within the size limit of the export settings.
    fn dxf_text(&self, path: &Path) -> Result<String, CadError> {
        store::load_limited(path, u64::from(self.ui.export.max_kib) * 1024).and_then(|bytes| {
            String::from_utf8(bytes)
                .map_err(|_| CadError::SketchFile("the drawing is not text".into()))
        })
    }

    /// Like [`Window::import_dxf`] but reads only the entities of the layers in `layers` (names
    /// typed separated by commas or semicolons, compared without regard to case; empty reads them
    /// all). The report says how many entities the layers left out.
    pub fn import_dxf_layers(
        &mut self,
        path: &Path,
        name: &str,
        face: Face,
        unit: &str,
        layers: &str,
    ) -> Option<String> {
        if self.read_only_refusal() {
            return None;
        }
        let fixed = crate::dxf_import::unit_nm(unit);
        if fixed.is_none() && !unit.trim().eq_ignore_ascii_case("auto") {
            self.status = Status::Error(CadError::SketchFile(format!(
                "{unit} is not a unit of a drawing (mm, cm, m, in or auto)"
            )));
            return None;
        }
        let name = match name.trim() {
            "" => path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            typed => typed.to_string(),
        };
        let chosen = Self::layer_names(layers);
        let mut unit_note = None;
        let read = self.dxf_text(path).and_then(|text| {
            let unit_nm = match fixed {
                Some(nm) => nm,
                None => {
                    let (nm, note) = crate::dxf_import::auto_unit(&text, self.lang)?;
                    unit_note = Some(note);
                    nm
                }
            };
            crate::dxf_import::from_dxf_layers(
                &text,
                &name,
                crate::sketch::SketchPlane::on_face(face),
                unit_nm,
                ProfileLimits::from_settings(&self.sketch_settings).join_nm,
                (self.sketch_settings.profile_chord * 1e6).round() as i64,
                self.settings.drawing.max_entities as usize,
                &chosen,
            )
        });
        match read {
            Ok(imported) => {
                let mut report = crate::dxf_import::report_text(&imported, self.lang);
                if let Some(note) = unit_note {
                    report.push('\n');
                    report.push_str(&note);
                }
                // a drawing does not take the place of a sketch of the project without a second order to import it
                let kept = imported.sketch.name().to_string();
                let asked = Some((path.to_path_buf(), kept.clone()));
                if self.mech.sketch(&kept).is_some() && self.import_asked != asked {
                    self.import_asked = asked;
                    self.status = Status::Problem(Msg::SketchNameTaken, vec![kept]);
                    return None;
                }
                self.import_asked = None;
                self.keep_sketch(imported.sketch);
                (!self.status.is_problem()).then_some(report)
            }
            Err(e) => {
                self.status = Status::Error(e);
                None
            }
        }
    }

    /// A look at a DXF drawing before it is imported: the text lists the layers with how many
    /// entities each holds and what the choice of layers (see [`Window::import_dxf_layers`])
    /// would read, in the language of the window, and the lines are the picture of that, fitted in
    /// a pane of `panels.import_preview_size` pixels (the lines of circles are marked as holes).
    /// The project is not changed; a refusal is in the status bar and gives nothing.
    pub fn dxf_preview(
        &mut self,
        path: &Path,
        unit: &str,
        layers: &str,
    ) -> Option<(String, Vec<crate::section::PreviewLine>)> {
        let fixed = crate::dxf_import::unit_nm(unit);
        if fixed.is_none() && !unit.trim().eq_ignore_ascii_case("auto") {
            self.status = Status::Error(CadError::SketchFile(format!(
                "{unit} is not a unit of a drawing (mm, cm, m, in or auto)"
            )));
            return None;
        }
        let chosen = Self::layer_names(layers);
        let looked = self.dxf_text(path).and_then(|text| {
            let unit_nm = match fixed {
                Some(nm) => nm,
                None => crate::dxf_import::auto_unit(&text, self.lang)?.0,
            };
            let found = crate::dxf_import::layers(&text)?;
            let imported = crate::dxf_import::from_dxf_layers(
                &text,
                "preview",
                crate::sketch::SketchPlane::on_face(Face::Front),
                unit_nm,
                ProfileLimits::from_settings(&self.sketch_settings).join_nm,
                (self.sketch_settings.profile_chord * 1e6).round() as i64,
                self.settings.drawing.max_entities as usize,
                &chosen,
            )?;
            Ok((found, imported))
        });
        match looked {
            Ok((found, imported)) => {
                let listed: Vec<String> = found.iter().map(|(k, v)| format!("{k} ({v})")).collect();
                let mut text = fill(Msg::DxfLayers.tr(self.lang), &[&listed.join(", ")]);
                text.push('\n');
                text.push_str(&crate::dxf_import::report_text(&imported, self.lang));
                let side = f64::from(self.ui.panels.import_preview_size);
                let lines = crate::dxf_import::preview(
                    &imported,
                    side,
                    side,
                    8.0,
                    self.ui.panels.import_preview_segments as usize,
                );
                Some((text, lines))
            }
            Err(e) => {
                self.status = Status::Error(e);
                None
            }
        }
    }

    /// Writes a sketch of the project to a sketch file: the way out.
    pub fn export_sketch_file(&mut self, name: &str, path: &Path) -> bool {
        let Some(sketch) = self.mech.sketch(name) else {
            self.status = Status::Error(CadError::UnknownName(name.to_string()));
            return false;
        };
        match sketch_file::write_file(path, sketch, self.settings.backups) {
            Ok(()) => {
                let file = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.status = Status::Done(Msg::Saved, vec![file]);
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// Removes a sketch from the project. A sketch that a step uses is refused.
    pub fn remove_sketch(&mut self, name: &str) {
        if self.read_only_refusal() {
            return;
        }
        let used = self.mech.steps.iter().any(|s| match &s.op {
            Operation::Extrude { sketch, .. } | Operation::Pocket { sketch, .. } => sketch == name,
            Operation::AddTurned { turned, .. } => turned.sketch == name,
            Operation::AddSwept { swept, .. } => swept.profile == name || swept.path == name,
            _ => false,
        });
        let result = if used {
            Err(CadError::InUse(name.to_string()))
        } else if self.mech.sketch(name).is_none() {
            Err(CadError::UnknownName(name.to_string()))
        } else {
            let mut next = self.mech.clone();
            next.sketches.retain(|s| s.name() != name);
            let title = fill(Msg::StepRemoved.tr(self.lang), &[name]);
            let done = Status::Done(Msg::StepRemoved, vec![name.to_string()]);
            self.change(&title, done, next, None)
        };
        self.finish(result);
    }

    /// Removes the selected step. A step that others need (a hole that a later step replaces, for
    /// one) is refused and the recipe stays as it was.
    pub fn remove_step(&mut self) {
        if self.read_only_refusal() {
            return;
        }
        let result = self.step_removal();
        self.finish(result);
    }

    fn step_removal(&mut self) -> Result<(), CadError> {
        let index = self.selection.step().ok_or_else(refusal)?;
        let step = self.mech.steps.get(index).ok_or_else(refusal)?;
        let label = step_label(step);
        let mut next = self.mech.clone();
        next.steps.remove(index);
        if index < next.tip {
            next.tip -= 1;
        }
        let built = self.rebuild(&next)?;
        let failed = built
            .states
            .iter()
            .filter(|s| matches!(s, StepState::Failed(_)))
            .count();
        if failed > self.info.failed {
            return Err(CadError::InUse(label));
        }
        let title = fill(Msg::StepRemoved.tr(self.lang), &[&label]);
        let done = Status::Done(Msg::StepRemoved, vec![label]);
        self.change(&title, done, next, None)?;
        self.selection = Selection::Body;
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // History
    // -----------------------------------------------------------------------------------------

    /// Goes back one change.
    pub fn undo(&mut self) {
        if self.drag.is_some() {
            return;
        }
        match self.history.undo(self.mech.clone()) {
            Some((name, previous)) => self.restore(previous, Msg::Undone, name),
            None => self.status = Status::Done(Msg::NothingToUndo, Vec::new()),
        }
    }

    /// Goes forward one change that was undone.
    pub fn redo(&mut self) {
        if self.drag.is_some() {
            return;
        }
        match self.history.redo(self.mech.clone()) {
            Some((name, next)) => self.restore(next, Msg::Redone, name),
            None => self.status = Status::Done(Msg::NothingToRedo, Vec::new()),
        }
    }

    fn restore(&mut self, mech: Mechanical, message: Msg, name: String) {
        match self.rebuild(&mech) {
            Ok(built) => {
                self.mech = mech;
                self.built = built;
                self.dirty = true;
                self.status = Status::Done(message, vec![name]);
                if let Some(i) = self.selection.step() {
                    if i >= self.mech.steps.len() {
                        self.selection = Selection::Body;
                    }
                }
                self.refresh();
            }
            Err(e) => self.status = Status::Error(e),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Files
    // -----------------------------------------------------------------------------------------

    /// Opens a project. The answer is false (and the status says why) when it could not be read;
    /// the project that was open stays as it was.
    pub fn open(&mut self, path: &Path) -> bool {
        let opened = match self.read_project(path) {
            Ok(()) => {
                self.clear_measurements();
                true
            }
            Err(status) => {
                self.status = status;
                false
            }
        };
        self.release_passwords();
        opened
    }

    /// Reads again a file that was changed on disk for the box that is open, and keeps what undo can
    /// take back: the change of the box is one more step, named `name`.
    pub(crate) fn reopen_as_step(&mut self, path: &Path, name: &str) -> bool {
        let before = self.mech.clone();
        let history = self.history.clone();
        if !self.open(path) {
            return false;
        }
        self.history = history;
        if self.mech != before {
            self.history.record(name, before);
        }
        true
    }

    /// Forgets the passwords of encrypted branches that belong to a file that is not the open project any more.
    pub(crate) fn release_passwords(&mut self) {
        let current = self.path.clone();
        if let Some(file) = self.unlocked_file.take() {
            let same = current
                .as_deref()
                .is_some_and(|open| eh3dfile::same_file(open, &file));
            if same {
                self.unlocked_file = Some(file);
            } else {
                eh3dfile::forget_file(&file);
            }
        }
    }

    fn read_project(&mut self, path: &Path) -> Result<(), Status> {
        let limit = self.settings.mechanical.max_bytes.saturating_add(1 << 20);
        // the mark is taken before the bytes are read: a save of another program between the two
        // is seen as a change
        let mark = Self::mark_of(path);
        // a project file, or the branch `cad` of a project file of the suite (`.eh3d`)
        let bytes = eh3dfile::load_project_bytes(path, limit as u64).map_err(Status::Error)?;
        self.read_project_bytes(&bytes, Some(path))?;
        self.from_encrypted = crate::autosave::read_from_encrypted(path);
        self.seen = mark;
        Ok(())
    }

    /// Opens a project from its bytes; `path` is the file it came from, if it came from one (a
    /// project read from the server has none, and saving it asks for one).
    fn read_project_bytes(&mut self, bytes: &[u8], path: Option<&Path>) -> Result<(), Status> {
        let limit = self.settings.mechanical.max_bytes.saturating_add(1 << 20);
        // the history of features is kept as it is while the box is edited; one that cannot be read
        // leaves the project read-only
        let (opened, unknown_history) = Document::open_keeping_history(
            bytes,
            limit,
            self.history_settings.clone(),
            &self.settings,
        )
        .map_err(Status::Error)?;
        let mut mech = opened
            .document
            .mechanical(&self.settings.expr, &self.settings.mechanical)
            .map_err(Status::Error)?
            .ok_or_else(|| Status::Problem(Msg::NoMechanical, Vec::new()))?;
        // sketches that cannot be read (damaged, or of a newer version) leave the project open
        // but not editable, so that they are kept as they are
        let damaged = match opened.document.sketches(&self.sketch_settings) {
            Ok(list) => {
                mech.sketches = list;
                None
            }
            Err(e) => Some(e),
        };
        // variants that cannot be read are kept as they are in the same way
        // and when an older program changed the lengths or the steps of a variant that also holds
        // numbers or angles, or took such a variant away, the person is told
        let mut variants_edited = false;
        let damaged = match opened.document.variants_noted(&self.settings.variants) {
            Ok((set, notes)) => {
                mech.variants = set;
                variants_edited = !notes.is_empty();
                damaged
            }
            Err(e) => damaged.or(Some(e)),
        };
        let damaged = match opened.document.variable_links() {
            Ok(links) => {
                mech.links = links;
                damaged
            }
            Err(e) => damaged.or(Some(e)),
        };
        // a file kept with sketches behind its variables is brought up to them, and then has changes to save
        let mut stale = false;
        if damaged.is_none() && !opened.read_only {
            let mut fresh = mech.clone();
            if self.recalculate_sketches(&mut fresh).is_ok() && fresh != mech {
                mech = fresh;
                stale = true;
            }
        }
        let built = self.rebuild(&mech).map_err(Status::Error)?;
        // the units of the project win over the ones of the settings; units that cannot be read
        // leave the project open in the units of the settings
        let (units, units_lost) = match opened.document.project_units() {
            Ok(units) => (units, false),
            Err(_) => (None, true),
        };
        (self.settings.unit, self.settings.decimals) =
            units.map_or(self.base_units, |u| (u.unit, u.decimals));
        self.mech = mech;
        self.built = built;
        self.document = opened.document;
        self.read_only = opened.read_only || damaged.is_some();
        self.active_sketch = None;
        self.path = path.map(Path::to_path_buf);
        // the caller says where the bytes came from
        self.from_encrypted = false;
        self.changed = None;
        self.seen = None;
        self.server_seen = None;
        if let Some(plain) = path.filter(|p| !eh3dfile::is_eh3d(p)) {
            self.outside.remember(plain);
        }
        self.dirty = stale;
        self.history.clear();
        self.selection = Selection::Body;
        let name = path
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.status = if let Some(e) = damaged {
            Status::Error(e)
        } else if let Some(e) = unknown_history {
            Status::Problem(Msg::HistoryUnknown, vec![e.code().to_string()])
        } else if self.read_only {
            Status::Problem(Msg::ReadOnlyOpened, Vec::new())
        } else if units_lost {
            Status::Problem(Msg::UnitsIgnored, Vec::new())
        } else if variants_edited {
            Status::Problem(Msg::VariantsEditedByOlder, Vec::new())
        } else {
            Status::Done(Msg::Opened, vec![name])
        };
        self.refresh();
        Ok(())
    }

    /// The project file of the suite at `path` with its mark as it is now; nothing for another
    /// kind of file or one that cannot be read.
    fn mark_of(path: &Path) -> Option<(PathBuf, String)> {
        if !eh3dfile::is_eh3d(path) || !path.is_file() {
            return None;
        }
        let mark = suiteview::view(path, eh3dfile::BRANCH).ok()?.own_hash?;
        Some((path.to_path_buf(), mark))
    }

    /// The mark of `file` taken when the window read or saved it.
    pub(crate) fn seen_mark(&self, file: &Path) -> Option<&str> {
        self.seen
            .as_ref()
            .filter(|(seen, _)| suiteview::same_file(seen, file))
            .map(|(_, mark)| mark.as_str())
    }

    /// Whether `file` still holds what the window read or saved. It is asked right before every
    /// write into it: when another program saved it meanwhile, the window says so, remembers it in
    /// [`Window::changed`] and nothing is to be written. A file the window did not read passes.
    pub(crate) fn is_unchanged(&mut self, file: &Path) -> bool {
        let unchanged = self
            .seen_mark(file)
            .is_none_or(|mark| suiteview::check_unchanged(file, mark).is_ok());
        if !unchanged {
            self.refuse_changed(file);
        }
        unchanged
    }

    /// Says that `file` was saved by another program and that nothing was written.
    pub(crate) fn refuse_changed(&mut self, file: &Path) {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.changed = Some(file.to_path_buf());
        self.status = Status::Problem(Msg::SuiteChanged, vec![name]);
    }

    /// Whether another program changed this plain project since the window read or saved it.
    pub(crate) fn changed_outside(&self, file: &Path) -> bool {
        self.outside.changed(file)
    }

    /// Takes the mark of a plain project again after another part of this program wrote it.
    pub(crate) fn wrote_plain(&mut self, file: &Path) {
        self.outside.remember(file);
    }

    /// Keeps the sheet of the panel «Planos» in the project file. The document the window holds
    /// takes what was written, so that the next save of the project does not put the older one
    /// back.
    pub fn keep_sheet(&mut self, plans: &mut PlanState) -> Result<(), CadError> {
        // the sheet is added to what the file holds now: when that was already changed outside, the next save of the project still says so
        let file = plans.path.clone();
        let was_changed = file.as_deref().is_some_and(|p| self.changed_outside(p));
        // a project of the suite that another program saved meanwhile is not written into
        if let Some(p) = file.as_deref().filter(|p| eh3dfile::is_eh3d(p)) {
            if !self.is_unchanged(p) {
                return Ok(());
            }
        }
        let saved = plans.save(self.lang);
        // taken whatever the answer: the file can be written and the evaluation after it fail
        if let Some((plan, history)) = plans.take_written() {
            self.document.set_plan(&plan)?;
            if let Some(history) = history {
                self.document.set_history(&history)?;
            }
            if let Some(p) = file.filter(|_| !was_changed) {
                if eh3dfile::is_eh3d(&p) {
                    self.seen = Self::mark_of(&p);
                } else {
                    self.wrote_plain(&p);
                }
            }
        }
        saved
    }

    /// Takes the mark again after a write of this program. A save of another program is not
    /// taken in: the old mark stays and the next write is refused.
    pub(crate) fn seen_again(&mut self) {
        let Some((file, mark)) = &self.seen else {
            return;
        };
        if suiteview::check_unchanged(file, mark).is_ok() {
            if let Some(now) = Self::mark_of(file) {
                self.seen = Some(now);
            }
        }
    }

    /// The file of the suite whose branches go along when the project is saved as `path`: the
    /// one the window works on, when `path` is another file of the suite that is not there yet.
    pub(crate) fn carried_from(&self, path: &Path) -> Option<PathBuf> {
        self.path
            .as_deref()
            .filter(|from| eh3dfile::is_eh3d(from) && eh3dfile::is_eh3d(path))
            .filter(|from| from.is_file() && !path.exists())
            .map(Path::to_path_buf)
    }

    /// The document as a save writes it: the one that was read with what the window holds put
    /// over it.
    fn put_into(&self, document: &mut Document) -> Result<(), CadError> {
        document
            .set_mechanical(&self.mech, &self.settings.mechanical)
            .and_then(|()| document.set_sketches(&self.mech.sketches, &self.sketch_settings))
            .and_then(|()| document.set_variants(&self.mech.variants, &self.settings.variants))
            .and_then(|()| document.set_variable_links(&self.mech.links))
    }

    /// The bytes a save would write now, with the drawing sheet of `sheet` when it has changes
    /// that are not saved. Nothing is written and nothing changes: it is what a recovery copy
    /// holds.
    pub fn recovery_bytes(&self, sheet: Option<&PlanState>) -> Result<Vec<u8>, CadError> {
        let mut document = self.document.clone();
        if let Some(sheet) = sheet {
            sheet.put_into(&mut document)?;
        }
        self.put_into(&mut document)?;
        Ok(document.to_bytes())
    }

    /// Takes the work of a recovery copy of the project of `file` (none: a project that never had
    /// one). It is not saved: the file stays as it is until the person saves. False, and the
    /// status says why, when the copy cannot be read; the window stays as it was.
    pub fn recover(&mut self, bytes: &[u8], file: Option<&Path>) -> bool {
        let mark = file.and_then(Self::mark_of);
        if let Err(status) = self.read_project_bytes(bytes, file) {
            self.status = status;
            return false;
        }
        self.from_encrypted = file.is_some_and(crate::autosave::read_from_encrypted);
        self.seen = mark;
        self.dirty = true;
        self.release_passwords();
        true
    }

    /// Writes the project to `path` (atomically, keeping the copies of the settings). The answer
    /// is false when it could not be written.
    pub fn save_to(&mut self, path: &Path) -> bool {
        if self.read_only {
            self.status = Status::Problem(Msg::ReadOnlyBadge, Vec::new());
            return false;
        }
        // a project of the suite that another program saved meanwhile is not written over
        if eh3dfile::is_eh3d(path) && !self.is_unchanged(path) {
            return false;
        }
        // a plain project that another program saved is not written over without a second order to save
        if !eh3dfile::is_eh3d(path) && self.outside.refuse(path) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.status = Status::Problem(Msg::ChangedOutside, vec![name]);
            return false;
        }
        let mut document = self.document.clone();
        // a project of the suite saved under a new name takes every branch with it
        let source = self.carried_from(path);
        // saving what a signature covers removes it: the person is told
        let signed = crate::signing::standing(source.as_deref().unwrap_or(path));
        let written = self
            .put_into(&mut document)
            .and_then(|()| match &source {
                Some(from) => eh3dfile::copy_project(from, path),
                None => Ok(()),
            })
            .and_then(|()| {
                if eh3dfile::is_eh3d(path) {
                    // only the branch `cad` is written; the other branches keep their bytes
                    let how = eh3dfile::SaveSettings {
                        keep_backup: self.settings.backups > 0,
                        ..eh3dfile::SaveSettings::default()
                    };
                    eh3dfile::save_cad_project(path, &document.to_bytes(), &how)
                } else {
                    store::save_atomic(path, &document.to_bytes(), self.settings.backups)
                }
            });
        match written {
            Ok(()) => {
                self.document = document;
                // a project saved under another name takes the passwords of its branches along (in memory)
                if let Some(old) = self.unlocked_file.take() {
                    if !eh3dfile::same_file(&old, path) {
                        eh3dfile::forget_file(&old);
                    }
                    self.unlocked_file = Some(path.to_path_buf());
                }
                self.path = Some(path.to_path_buf());
                self.from_encrypted |= crate::autosave::read_from_encrypted(path);
                self.dirty = false;
                self.changed = None;
                self.seen = Self::mark_of(path);
                if !eh3dfile::is_eh3d(path) {
                    self.outside.remember(path);
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let said = if signed.lost(crate::signing::standing(path)) {
                    Msg::SignatureRemoved
                } else {
                    Msg::Saved
                };
                self.status = Status::Done(said, vec![name]);
                true
            }
            Err(e) => {
                // a copy that could not be written to is not left behind
                if source.is_some() {
                    let _ = std::fs::remove_file(path);
                }
                // saved by another program between the look and the write
                if suiteview::is_changed_refusal(&format!("{e:?}")) {
                    self.refuse_changed(path);
                } else {
                    self.status = Status::Error(e);
                }
                false
            }
        }
    }

    /// A new project that will be saved into a file of the suite which holds no project of this
    /// program yet: the file is named, nothing is written until it is saved.
    pub fn new_project_in(&mut self, path: &Path) {
        self.start_project();
        if matches!(self.status, Status::Done(..)) {
            self.path = Some(path.to_path_buf());
            self.seen = Self::mark_of(path);
            self.dirty = true;
            self.release_passwords();
        }
    }

    /// The units this project keeps (`None` while it follows the settings).
    pub fn project_units(&self) -> Option<ProjectUnits> {
        self.document.project_units().ok().flatten()
    }

    /// Sets the unit and the decimals of the project, which are saved with it and win over the
    /// ones of the settings whoever opens it, or takes them away with `None` (the project follows
    /// the settings again). False, and the status says why, when the project is read-only or the
    /// decimals are over 12.
    pub fn set_project_units(&mut self, units: Option<ProjectUnits>) -> bool {
        if self.read_only {
            self.status = Status::Problem(Msg::ReadOnlyBadge, Vec::new());
            return false;
        }
        if units.is_some_and(|u| u.decimals > MAX_UNIT_DECIMALS) {
            self.status = Status::Error(CadError::ValueOutOfRange("decimals"));
            return false;
        }
        if let Err(e) = self.document.set_project_units(units) {
            self.status = Status::Error(e);
            return false;
        }
        (self.settings.unit, self.settings.decimals) =
            units.map_or(self.base_units, |u| (u.unit, u.decimals));
        self.dirty = true;
        self.status = match units {
            Some(u) => Status::Done(
                Msg::UnitsSetDone,
                vec![u.unit.suffix().to_string(), u.decimals.to_string()],
            ),
            None => Status::Done(Msg::UnitsClearedDone, Vec::new()),
        };
        self.refresh();
        true
    }

    /// Writes the project to the file it came from. False when it has none yet.
    pub fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.save_to(&path),
            None => false,
        }
    }

    // -----------------------------------------------------------------------------------------
    // What the status bar measures
    // -----------------------------------------------------------------------------------------

    /// The envelope that is checked and whether it is the board of the project.
    pub fn envelope(&self) -> (Envelope, bool) {
        if let Some(board) = &self.mech.board {
            if let Some(((x0, y0), (x1, y1))) = board.bounds() {
                let height = board.thickness.get() + board.tallest_component.map_or(0, Length::get);
                if let (Ok(length), Ok(width), Ok(height)) = (
                    Length::new(x1 - x0),
                    Length::new(y1 - y0),
                    Length::new(height),
                ) {
                    return (
                        Envelope {
                            length,
                            width,
                            height,
                        },
                        true,
                    );
                }
            }
        }
        (
            Envelope {
                length: self.manual[0],
                width: self.manual[1],
                height: self.manual[2],
            },
            false,
        )
    }

    fn measure(&self) -> Info {
        let e = &self.built.enclosure;
        let p = e.params();
        let (ox, oy, oz) = p.outer();
        let (envelope, from_board) = self.envelope();
        let interference = e.interference();
        Info {
            outer: [ox, oy, oz],
            inner: [p.inner_length, p.inner_width, p.inner_height],
            material_nm3: {
                let (added, removed) = e.features_volume_nm3();
                e.material_volume_nm3() + added - removed
            },
            failed: self
                .built
                .states
                .iter()
                .filter(|s| matches!(s, StepState::Failed(_)))
                .count(),
            fit: check_fit(e, &envelope, self.settings.printer.fit_clearance),
            fit_from_board: from_board,
            interference_error: interference.as_ref().err().cloned(),
            interference: interference.ok(),
        }
    }

    /// The sizes and the material, as the status bar shows them.
    pub fn measures_text(&self) -> String {
        let outer: Vec<String> = self.info.outer.iter().map(|l| mm_text(l.get())).collect();
        let inner: Vec<String> = self.info.inner.iter().map(|l| mm_text(l.get())).collect();
        let material = format!("{:.1}", self.info.material_nm3 as f64 / 1e21);
        fill(
            Msg::Measures.tr(self.lang),
            &[
                &outer[0], &outer[1], &outer[2], &inner[0], &inner[1], &inner[2], &material,
            ],
        )
    }

    /// Whether the envelope fits, as the status bar says it.
    pub fn fit_text(&self) -> String {
        let r = &self.info.fit;
        let spare = [
            mm_text(r.spare_length),
            mm_text(r.spare_width),
            mm_text(r.spare_height),
        ];
        let message = if r.fits {
            Msg::FitOk
        } else if r.fits_turned {
            Msg::FitTurned
        } else {
            Msg::FitNo
        };
        fill(message.tr(self.lang), &[&spare[0], &spare[1], &spare[2]])
    }

    /// How many steps the model refused, when it refused any.
    pub fn failed_text(&self) -> Option<String> {
        (self.info.failed > 0).then(|| {
            fill(
                Msg::StepsFailed.tr(self.lang),
                &[&self.info.failed.to_string()],
            )
        })
    }

    /// The fit report as text that can be copied or written to a file: the measures, whether the
    /// board fits and a line for each step with its state, in the language of the window. It is
    /// what the `check` command prints.
    pub fn report_text(&self) -> String {
        let lang = self.lang;
        let mut lines = vec![self.measures_text(), self.fit_text()];
        for (i, step) in self.mech.steps.iter().enumerate() {
            let state = match self.states().get(i) {
                Some(StepState::Valid) | None => Msg::StateValid.tr(lang).to_owned(),
                Some(StepState::Suppressed) => Msg::StateSuppressed.tr(lang).to_owned(),
                Some(StepState::AfterTip) => Msg::StateAfterTip.tr(lang).to_owned(),
                Some(StepState::Failed(e)) => {
                    format!("{}: {}", Msg::StateFailed.tr(lang), error_text(e, lang))
                }
            };
            lines.push(format!("{:>3}  {}  {state}", i + 1, step_label(step)));
        }
        // the estimate of each set of fins, said to be one
        let temperature = format!("{}", self.settings.thermal.delta_t_k());
        for set in self.built.enclosure.fins().values() {
            let t = set.thermal(&self.settings.thermal);
            lines.push(fill(
                Msg::ReportFins.tr(lang),
                &[
                    &set.name,
                    &set.count.get().to_string(),
                    &format!("{:.1}", t.area_mm2 / 100.0),
                    &format!("{:.2}", t.power_w),
                    &temperature,
                ],
            ));
        }
        lines.extend(self.lid_gap_lines());
        lines.extend(self.parts_report_lines());
        lines.extend(self.assembly_report_lines(false));
        lines.join(
            "
",
        )
    }

    /// A line for each post that ends far below the screwed lid (`lid.post_gap_warning`).
    fn lid_gap_lines(&self) -> Vec<String> {
        let e = &self.built.enclosure;
        let Some(lid) = e.lid() else {
            return Vec::new();
        };
        crate::mount::posts_far_below_lid(
            e.params().inner_height,
            e.posts(),
            lid,
            self.settings.lid.post_gap_warning,
        )
        .into_iter()
        .map(|(name, gap)| {
            fill(
                Msg::ReportLidGap.tr(self.lang),
                &[&name, &mm_text(gap.get())],
            )
        })
        .collect()
    }

    /// The line that says why the parts could not be checked for shared volume, so that a check
    /// that was not made is never read as one that found nothing.
    pub(crate) fn interference_unchecked(&self) -> Option<String> {
        let error = self.info.interference_error.as_ref()?;
        Some(fill(
            Msg::InterferenceUnchecked.tr(self.lang),
            &[&error_text(error, self.lang)],
        ))
    }

    /// The text of the check of the assembly, in the language of the window: how many mates there
    /// are and which pairs of parts share volume. It is what the `interference` command prints.
    pub fn assembly_text(&self) -> String {
        self.assembly_report_lines(true).join("\n")
    }

    /// Whether no pair of placed parts shares volume.
    pub fn assembly_clear(&self) -> bool {
        self.info
            .interference
            .as_ref()
            .is_some_and(|r| r.conflicts.is_empty())
    }

    /// The lines of the report about the assembly: how many mates there are and which pairs of
    /// parts share volume (with the parts in the places the mates give them). The check is part of
    /// the report when there are two parts or more, or when `always` asks for it.
    fn assembly_report_lines(&self, always: bool) -> Vec<String> {
        let lang = self.lang;
        let mut lines = Vec::new();
        let mates = self.built.enclosure.mates().len();
        if mates > 0 {
            lines.push(fill(Msg::ReportMates.tr(lang), &[&mates.to_string()]));
        }
        let e = &self.built.enclosure;
        if e.parts().len() + e.turned().len() + e.swept().len() < 2 && !always {
            return lines;
        }
        let Some(report) = &self.info.interference else {
            lines.extend(self.interference_unchecked());
            return lines;
        };
        if report.conflicts.is_empty() {
            lines.push(fill(
                Msg::ReportInterferenceNone.tr(lang),
                &[
                    &report.boxes_overlapping.to_string(),
                    &report.passes.to_string(),
                ],
            ));
            return lines;
        }
        lines.push(fill(
            Msg::ReportInterference.tr(lang),
            &[
                &report.conflicts.len().to_string(),
                &report.boxes_overlapping.to_string(),
                &report.passes.to_string(),
            ],
        ));
        let shown = self.settings.design.assembly.max_report_pairs;
        for c in report.conflicts.iter().take(shown) {
            lines.push(fill(
                Msg::ReportConflict.tr(lang),
                &[
                    &self.part_name(&c.a),
                    &self.part_name(&c.b),
                    &catalog::volume_mm3_text(c.shared_nm3),
                ],
            ));
        }
        if report.conflicts.len() > shown {
            lines.push(fill(
                Msg::ReportConflictMore.tr(lang),
                &[&(report.conflicts.len() - shown).to_string()],
            ));
        }
        lines
    }

    /// The lines of the report about the parts placed in the model: the totals, a line for each
    /// part and cut, and the cut list of each profile (lengths in millimetres).
    fn parts_report_lines(&self) -> Vec<String> {
        let lang = self.lang;
        if self.built.enclosure.parts().is_empty() {
            return Vec::new();
        }
        let bill = match self.bill() {
            Ok(bill) => bill,
            Err(e) => return vec![error_text(&e, lang)],
        };
        let mm = |nm: i64| format!("{} mm", mm_text(nm));
        let mut lines = vec![fill(
            Msg::ReportParts.tr(lang),
            &[
                &bill.pieces.to_string(),
                &catalog::volume_mm3_text(bill.volume_nm3),
                &catalog::mass_g_text(bill.mass_ug),
            ],
        )];
        for l in &bill.lines {
            lines.push(fill(
                Msg::ReportPartLine.tr(lang),
                &[
                    kind_msg(l.kind).tr(lang),
                    &l.part,
                    &l.material,
                    &l.count.to_string(),
                    &l.cut.map_or("-".to_string(), |c| mm(c.get())),
                    &catalog::mass_g_text(l.mass_ug),
                ],
            ));
        }
        for cut in catalog::cut_list(&bill) {
            let pieces: Vec<String> = cut
                .cuts
                .iter()
                .map(|(len, n)| format!("{n} x {}", mm(len.get())))
                .collect();
            lines.push(fill(
                Msg::ReportCut.tr(lang),
                &[
                    &cut.part,
                    &pieces.join(" + "),
                    &mm(i64::try_from(cut.total_nm).unwrap_or(i64::MAX)),
                ],
            ));
        }
        lines
    }

    /// Says in the status bar that the report was put on the clipboard.
    pub fn report_copied(&mut self) {
        self.status = Status::Done(Msg::ReportCopied, Vec::new());
    }

    // -----------------------------------------------------------------------------------------
    // Export
    // -----------------------------------------------------------------------------------------

    /// The bytes of a format for the model as it is now. The STEP file is refused with
    /// `PHOENIX-CAD-022` when the model has a shape it does not draw (a treated edge around the
    /// lid or the floor, for one); it and the STL file are refused with `PHOENIX-CAD-048` to
    /// `-050` when the solid cannot be made, does not match the model or is above the limits.
    pub fn export_bytes(&self, format: Format) -> Result<Vec<u8>, CadError> {
        let text = match format {
            Format::Bill => self.bill_csv_text()?,
            Format::Order => self.order_sheet_html()?,
            Format::Report => self.report_text(),
            _ => String::new(),
        };
        let name = export::suggested_name(self.path.as_deref(), format);
        let stem = name
            .rsplit_once('.')
            .map_or(name.as_str(), |(stem, _)| stem);
        let widened;
        let solid = if self.export_fabrication && format.takes_fabrication() {
            widened = self
                .settings
                .printer
                .for_fabrication(&self.built.enclosure)?;
            &widened
        } else {
            &self.built.enclosure
        };
        export::render_titled(format, solid, &text, &self.settings, self.lang, stem)
    }

    /// The text of a format for the model as it is now; a binary STL file is not text and is
    /// refused (ask for [`Window::export_bytes`]).
    pub fn export_text(&self, format: Format) -> Result<String, CadError> {
        String::from_utf8(self.export_bytes(format)?)
            .map_err(|_| CadError::Export("the file is binary, not text".to_owned()))
    }

    /// The name suggested for a file of a format, from the name of the project.
    pub fn export_name(&self, format: Format) -> String {
        export::suggested_name(self.path.as_deref(), format)
    }

    /// Writes the model in a format to `path`. Nothing is written over unless `overwrite` says
    /// so, nor over the project that is open. The status bar says what was written, or the code
    /// of the reason it was not; the project and its history are not touched. The answer is false
    /// when nothing was written.
    pub fn export_to(&mut self, format: Format, path: &Path, overwrite: bool) -> bool {
        let written = self.export_bytes(format).and_then(|bytes| {
            export::write_bytes(
                path,
                &bytes,
                overwrite,
                self.path.as_deref(),
                self.ui.export.max_kib,
            )
        });
        match written {
            Ok(bytes) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // a file that lacks steps the model refused is never announced as a plain success
                let undrawn = match format {
                    Format::Script => self.built.enclosure.bodies_not_in_script(),
                    _ => (0, 0),
                };
                self.status = if self.info.failed > 0 {
                    Status::Problem(
                        Msg::ExportIncomplete,
                        vec![name, self.info.failed.to_string()],
                    )
                } else if undrawn != (0, 0) {
                    Status::Problem(
                        Msg::ExportScriptOmits,
                        vec![name, undrawn.0.to_string(), undrawn.1.to_string()],
                    )
                } else {
                    Status::Done(Msg::Exported, vec![name, bytes.to_string()])
                };
                true
            }
            Err(e) => {
                self.status = Status::Error(e);
                false
            }
        }
    }

    /// The steps the model refused and left out of the part, by their names.
    pub fn failed_steps(&self) -> Vec<String> {
        self.mech
            .steps
            .iter()
            .zip(self.states())
            .filter(|(_, state)| matches!(state, StepState::Failed(_)))
            .map(|(step, _)| step_label(step))
            .collect()
    }

    // -----------------------------------------------------------------------------------------
    // The views
    // -----------------------------------------------------------------------------------------

    /// The box that holds the board, or the envelope checked, inside the box.
    pub fn board_box(&self) -> Option<BoardBox> {
        let p = self.built.enclosure.params();
        let (envelope, from_board) = self.envelope();
        let (bw, bh) = (envelope.length.get(), envelope.width.get());
        let (il, iw) = (p.inner_length.get(), p.inner_width.get());
        let placement = match (&self.mech.board, from_board) {
            (Some(board), true) => board.placement.map(|(x, y)| (x.get(), y.get())),
            _ => None,
        };
        let (px, py) = placement.unwrap_or(((il - bw) / 2, (iw - bh) / 2));
        let rest = if from_board {
            self.built
                .enclosure
                .posts()
                .values()
                .map(|post| post.height.get())
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let min = [
            mm(p.wall.get() + px),
            mm(p.wall.get() + py),
            mm(p.floor.get() + rest),
        ];
        Some(BoardBox {
            min,
            max: [
                min[0] + mm(bw),
                min[1] + mm(bh),
                min[2] + mm(envelope.height.get()),
            ],
        })
    }

    /// How a view puts the model on a pane of `pane` pixels.
    fn frame_of(&self, view: ViewKind, pane: (f64, f64)) -> Frame {
        let (control, fit) = match view {
            ViewKind::Iso => (&self.view3d, Fit::Sphere),
            ViewKind::Plan => (&self.plan, Fit::Bounds),
        };
        Frame {
            camera: control.camera,
            zoom: control.zoom,
            pan: control.pan,
            pane,
            margin: self.ui.margin,
            fit,
        }
    }

    /// The lines of the model (without the marks of the measurements).
    fn model_segments(&self) -> Vec<Segment> {
        let conflicts = self
            .info
            .interference
            .as_ref()
            .map(Report::conflicting)
            .unwrap_or_default();
        scene_with(
            &self.built.enclosure,
            self.board_box(),
            self.highlight(),
            self.ui.circle_segments,
            &conflicts,
        )
    }

    /// How a view puts the model on a pane, which is also the way back from a point of the pane.
    pub fn view_mapping(&self, view: ViewKind, pane: (f64, f64)) -> Mapping {
        Mapping::of(
            &self.model_segments(),
            outer_size(&self.built.enclosure),
            &self.frame_of(view, pane),
        )
    }

    /// The lines of a view put on a pane of `pane` pixels: the model and the marks of the
    /// measurements. The size of the drawing depends on the model only.
    pub fn lines(&self, view: ViewKind, pane: (f64, f64)) -> Vec<Line2> {
        let mut segments = self.model_segments();
        let mapping = Mapping::of(
            &segments,
            outer_size(&self.built.enclosure),
            &self.frame_of(view, pane),
        );
        segments.extend(self.measure_segments());
        project_with(&mapping, &segments)
    }

    /// The control of a view.
    pub fn control_mut(&mut self, view: ViewKind) -> &mut ViewControl {
        match view {
            ViewKind::Iso => &mut self.view3d,
            ViewKind::Plan => &mut self.plan,
        }
    }

    /// Sets the zoom for a turn of the mouse wheel of `scroll` units (a positive turn zooms in).
    pub fn wheel(&mut self, view: ViewKind, scroll: f64) {
        let factor = (scroll * self.ui.wheel_speed).exp();
        self.control_mut(view).zoom_by(factor);
    }

    /// Turns the 3D view for a drag of `dx` and `dy` pixels.
    pub fn rotate_3d(&mut self, dx: f64, dy: f64) {
        let speed = self.ui.rotate_speed;
        self.view3d.rotate(dx, dy, speed);
    }
}

// ---------------------------------------------------------------------------------------------
// Dragging and measuring in the views
// ---------------------------------------------------------------------------------------------

/// The reference under a point of the pane: a point within `radius` pixels (the nearest to the
/// pointer, and of two at the same distance the nearer to the viewer) or, when `want` allows
/// edges and there is no point, the edge nearest to it.
fn pick_reference(
    refs: &[Reference],
    mapping: &Mapping,
    px: (f64, f64),
    radius: f64,
    want: Want,
) -> Option<usize> {
    if want != Want::Edges {
        let mut indexes = Vec::new();
        let mut drawn: Vec<Drawn> = Vec::new();
        for (k, r) in refs.iter().enumerate() {
            if let Geometry::Point(p) = r.geometry {
                indexes.push(k);
                drawn.push(mapping.to_pane(p));
            }
        }
        if let Some(i) = drag::nearest(px, &drawn, radius) {
            return indexes.get(i).copied();
        }
    }
    if want == Want::Points {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for (k, r) in refs.iter().enumerate() {
        if let Geometry::Edge(a, b) = r.geometry {
            let d = drag::distance_to_segment(px, mapping.to_pane(a).0, mapping.to_pane(b).0);
            if d <= radius && best.is_none_or(|(_, bd)| d < bd - 1e-9) {
                best = Some((k, d));
            }
        }
    }
    best.map(|(k, _)| k)
}

/// The refusal that is told when a view shows the plane of the object edge on.
fn edge_on() -> CadError {
    CadError::Drag("this view shows the plane of the object edge on".into())
}

impl Window {
    /// Whether a hole or a post is being dragged.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The holes and the posts that were applied, with where each is on its plane and drawn.
    fn candidates(&self) -> Vec<Candidate> {
        let enclosure = &self.built.enclosure;
        let mut out = Vec::new();
        for (i, step) in self.mech.steps.iter().enumerate() {
            if !matches!(self.built.states.get(i), Some(StepState::Valid)) {
                continue;
            }
            match &step.op {
                Operation::AddHole { id, hole } if enclosure.holes().contains_key(id) => {
                    let plane = face_plane(enclosure, hole.face);
                    let centre = (mm(hole.u.get()), mm(hole.v.get()));
                    out.push(Candidate {
                        step: i,
                        name: hole.name.clone(),
                        plane,
                        centre,
                        at: plane.at(centre.0, centre.1),
                        is_hole: true,
                    });
                }
                Operation::AddPost { id, post } if enclosure.posts().contains_key(id) => {
                    out.push(Candidate {
                        step: i,
                        name: post.name.clone(),
                        plane: floor_plane(enclosure.params()),
                        centre: (mm(post.x.get()), mm(post.y.get())),
                        at: post_centre(enclosure.params(), post),
                        is_hole: false,
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// Picks the hole or the post drawn within the radius of the settings of the point `px` of a
    /// view and starts dragging it; the thing is selected in the tree. False when there is none
    /// (the view is turned or moved instead), when the project is read-only, a tool of
    /// measurement is on, or the view does not show where on the plane of the thing the pointer is
    /// (a face seen edge on), which the status bar says.
    pub fn drag_begin(&mut self, view: ViewKind, pane: (f64, f64), px: (f64, f64)) -> bool {
        if self.read_only || self.drag.is_some() || self.measure_tool != MeasureTool::Off {
            return false;
        }
        let mapping = self.view_mapping(view, pane);
        let candidates = self.candidates();
        let drawn: Vec<Drawn> = candidates.iter().map(|c| mapping.to_pane(c.at)).collect();
        let Some(c) =
            drag::nearest(px, &drawn, self.ui.drag.hit_radius).and_then(|k| candidates.get(k))
        else {
            return false;
        };
        let Some(pointer) = mapping.on_plane(px, c.plane.origin, c.plane.a, c.plane.b) else {
            self.status = Status::Error(edge_on());
            return false;
        };
        self.select(if c.is_hole {
            Selection::Hole(c.step)
        } else {
            Selection::Post(c.step)
        });
        self.drag = Some(Drag {
            view,
            step: c.step,
            name: c.name.clone(),
            before: self.mech.clone(),
            was_dirty: self.dirty,
            plane: c.plane,
            offset: drag::grab_offset(c.centre, pointer),
            moved: false,
        });
        true
    }

    /// Moves the thing that is dragged to where the pointer `px` is, snapped to the grid when
    /// that is on. The new position is kept only when the model accepts it (the margins, the
    /// distances to the other holes and posts, the lid and every other check of the model): a
    /// refusal is told in the status bar and the thing stays where it last was accepted. Nothing
    /// is recorded in the history until [`Window::drag_end`].
    pub fn drag_move(&mut self, pane: (f64, f64), px: (f64, f64)) {
        let Some(drag) = self.drag.as_ref() else {
            return;
        };
        let (view, plane, offset, step) = (drag.view, drag.plane, drag.offset, drag.step);
        let name = drag.name.clone();
        let mapping = self.view_mapping(view, pane);
        let Some(pointer) = mapping.on_plane(px, plane.origin, plane.a, plane.b) else {
            self.status = Status::Error(edge_on());
            return;
        };
        let grid = if self.snap_to_grid {
            self.ui.drag.grid.get()
        } else {
            0
        };
        let (un, vn) = drag::dragged(pointer, offset, grid);
        let (u, v) = match (Length::new(un), Length::new(vn)) {
            (Ok(u), Ok(v)) => (u, v),
            (Err(e), _) | (_, Err(e)) => {
                self.status = Status::Problem(Msg::Refused, vec![error_text(&e, self.lang)]);
                return;
            }
        };
        let mut next = self.mech.clone();
        match next.steps.get_mut(step).map(|s| &mut s.op) {
            Some(Operation::AddHole { hole, .. }) => {
                hole.u = u;
                hole.v = v;
            }
            Some(Operation::AddPost { post, .. }) => {
                post.x = u;
                post.y = v;
            }
            _ => return,
        }
        if next == self.mech {
            return;
        }
        let built = match self.rebuild(&next) {
            Ok(built) => built,
            Err(e) => {
                self.status = Status::Problem(Msg::Refused, vec![error_text(&e, self.lang)]);
                return;
            }
        };
        // the thing and every other step must be as valid as they were
        for (k, state) in built.states.iter().enumerate() {
            if let StepState::Failed(e) = state {
                if !matches!(self.built.states.get(k), Some(StepState::Failed(_))) {
                    self.status = Status::Problem(Msg::Refused, vec![error_text(e, self.lang)]);
                    return;
                }
            }
        }
        if let Some(d) = self.drag.as_mut() {
            d.moved = true;
        }
        self.status = Status::Done(
            Msg::DragDone,
            vec![name, self.unit_text(u), self.unit_text(v)],
        );
        self.mech = next;
        self.built = built;
        self.dirty = true;
        self.refresh();
    }

    /// Lets go of what is dragged: if it moved, the move is one entry of the history, which undo
    /// takes back to where it was picked.
    pub fn drag_end(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.moved || self.mech == drag.before {
            self.dirty = drag.was_dirty;
            return;
        }
        let name = fill(Msg::DragName.tr(self.lang), &[&drag.name]);
        self.history.record(&name, drag.before);
        self.dirty = true;
    }

    /// Gives up the drag: what was dragged goes back to where it was picked and nothing is
    /// recorded.
    pub fn drag_cancel(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if drag.moved {
            if let Ok(built) = self.rebuild(&drag.before) {
                self.mech = drag.before;
                self.built = built;
            }
            self.dirty = drag.was_dirty;
            self.refresh();
        }
        self.status = Status::Done(Msg::DragCancelled, Vec::new());
    }

    // -----------------------------------------------------------------------------------------
    // Measurements
    // -----------------------------------------------------------------------------------------

    /// Turns a measurement tool on or off; what was half picked is forgotten.
    pub fn set_measure_tool(&mut self, tool: MeasureTool) {
        self.pending.clear();
        self.measure_tool = tool;
        if tool != MeasureTool::Off {
            self.status = Status::Done(Msg::MeasurePickFirst, Vec::new());
        }
    }

    /// The readings kept, the oldest first.
    pub fn measurements(&self) -> &[Measurement] {
        &self.measurements
    }

    /// How many references of the measurement in progress are picked.
    pub fn picked(&self) -> usize {
        self.pending.len()
    }

    /// Forgets every reading and what was half picked.
    pub fn clear_measurements(&mut self) {
        self.measurements.clear();
        self.pending.clear();
    }

    /// Forgets one reading.
    pub fn remove_measurement(&mut self, index: usize) {
        if index < self.measurements.len() {
            self.measurements.remove(index);
        }
    }

    /// What the next pick may be: a point, an edge or either.
    fn wanted(&self) -> Want {
        match (self.measure_tool, self.pending.first()) {
            (MeasureTool::Angle, Some(first)) if first.is_point() => Want::Points,
            (MeasureTool::Angle, Some(_)) => Want::Edges,
            _ => Want::Any,
        }
    }

    /// A click at the point `px` of a view while a measurement tool is on: the point or the edge
    /// under it is picked (points first), and when the measurement has all it needs the reading
    /// is kept and told in the status bar. True when a tool is on, so the click is not for the
    /// view.
    pub fn measure_click(&mut self, view: ViewKind, pane: (f64, f64), px: (f64, f64)) -> bool {
        if self.measure_tool == MeasureTool::Off {
            return false;
        }
        let mapping = self.view_mapping(view, pane);
        let refs = references(&self.built.enclosure);
        let radius = self.ui.measure.pick_radius;
        let Some(picked) =
            pick_reference(&refs, &mapping, px, radius, self.wanted()).and_then(|k| refs.get(k))
        else {
            return true;
        };
        self.pending.push(picked.clone());
        let needed = match (self.measure_tool, self.pending.first()) {
            (MeasureTool::Angle, Some(first)) => measure::angle_needs(first),
            _ => 2,
        };
        if self.pending.len() < needed {
            self.status = Status::Done(
                Msg::MeasurePickNext,
                vec![(self.pending.len() + 1).to_string(), needed.to_string()],
            );
            return true;
        }
        let picks = std::mem::take(&mut self.pending);
        let result = match (self.measure_tool, picks.as_slice()) {
            (MeasureTool::Distance, [a, b]) => Ok(measure::distance(a, b)),
            _ => measure::angle(&picks),
        };
        match result {
            Ok(reading) => {
                self.status = Status::Done(Msg::Measured, vec![self.value_text(&reading)]);
                self.measurements.push(reading);
                let keep = self.ui.measure.keep as usize;
                if self.measurements.len() > keep {
                    let extra = self.measurements.len() - keep;
                    self.measurements.drain(..extra);
                }
            }
            Err(e) => self.status = Status::Error(e),
        }
        true
    }

    /// A length in millimetres as text, in the unit of the measurements.
    fn length_text(&self, millimetres: f64) -> String {
        let unit = self.ui.measure.unit.unwrap_or(self.settings.unit);
        match Length::new(drag::mm_to_nm(millimetres)) {
            Ok(length) => format_length(length, unit, self.ui.measure.decimals),
            Err(_) => format!("{millimetres} mm"),
        }
    }

    /// An angle in degrees as text.
    fn angle_text(&self, degrees: f64) -> String {
        format!(
            "{:.*}\u{b0}",
            self.ui.measure.angle_decimals as usize, degrees
        )
    }

    fn point_text(&self, p: Point3) -> String {
        format!(
            "{}, {}, {}",
            self.length_text(p[0]),
            self.length_text(p[1]),
            self.length_text(p[2])
        )
    }

    /// What a reference is, in words.
    pub fn reference_text(&self, reference: &Reference) -> String {
        let lang = self.lang;
        match (&reference.label, reference.geometry) {
            (Label::Hole(name), _) => fill(Msg::RefHole.tr(lang), &[name]),
            (Label::Post(name), _) => fill(Msg::RefPost.tr(lang), &[name]),
            (Label::OuterCorner, Geometry::Point(p)) => {
                fill(Msg::RefOuterCorner.tr(lang), &[&self.point_text(p)])
            }
            (Label::InnerCorner, Geometry::Point(p)) => {
                fill(Msg::RefInnerCorner.tr(lang), &[&self.point_text(p)])
            }
            (Label::OuterEdge, Geometry::Edge(a, b)) => fill(
                Msg::RefOuterEdge.tr(lang),
                &[&self.point_text(a), &self.point_text(b)],
            ),
            (Label::InnerEdge, Geometry::Edge(a, b)) => fill(
                Msg::RefInnerEdge.tr(lang),
                &[&self.point_text(a), &self.point_text(b)],
            ),
            _ => String::new(),
        }
    }

    /// The value of a reading with its unit.
    pub fn value_text(&self, reading: &Measurement) -> String {
        match reading.quantity {
            Quantity::Distance => self.length_text(reading.value),
            Quantity::Angle => self.angle_text(reading.value),
        }
    }

    /// A reading as a sentence for the panel.
    pub fn reading_text(&self, reading: &Measurement) -> String {
        let lang = self.lang;
        let names: Vec<String> = reading
            .refs
            .iter()
            .map(|r| self.reference_text(r))
            .collect();
        let value = self.value_text(reading);
        match (reading.quantity, names.as_slice()) {
            (Quantity::Distance, [a, b]) => {
                let [dx, dy, dz] = reading.delta;
                fill(
                    Msg::ReadDistance.tr(lang),
                    &[
                        a,
                        b,
                        &value,
                        &self.length_text(dx),
                        &self.length_text(dy),
                        &self.length_text(dz),
                    ],
                )
            }
            (Quantity::Angle, [a, b]) => fill(Msg::ReadAngleEdges.tr(lang), &[a, b, &value]),
            (Quantity::Angle, [a, v, b]) => fill(Msg::ReadAngle.tr(lang), &[a, v, b, &value]),
            _ => value,
        }
    }

    /// The marks the measurements add to the drawing: the lines of the readings, the references
    /// picked so far, and a small cross on each point.
    fn measure_segments(&self) -> Vec<Segment> {
        let half = mm(self.ui.measure.marker.get()) / 2.0;
        let cross = |out: &mut Vec<Segment>, p: Point3| {
            for d in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
                out.push(Segment {
                    a: [p[0] - half * d[0], p[1] - half * d[1], p[2] - half * d[2]],
                    b: [p[0] + half * d[0], p[1] + half * d[1], p[2] + half * d[2]],
                    kind: Kind::Measure,
                });
            }
        };
        let mut out = Vec::new();
        for reading in &self.measurements {
            for (a, b) in &reading.lines {
                out.push(Segment {
                    a: *a,
                    b: *b,
                    kind: Kind::Measure,
                });
                cross(&mut out, *a);
                cross(&mut out, *b);
            }
        }
        for picked in &self.pending {
            match picked.geometry {
                Geometry::Point(p) => cross(&mut out, p),
                Geometry::Edge(a, b) => out.push(Segment {
                    a,
                    b,
                    kind: Kind::Measure,
                }),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm_len(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    #[test]
    fn a_check_of_shared_volume_that_could_not_be_made_is_not_told_as_clear() {
        let mut w = example();
        w.info.interference = None;
        w.info.interference_error = Some(CadError::Mate("a part is out of range".into()));
        let text = w.assembly_text();
        assert!(text.contains("could not be checked for shared volume"));
        assert!(text.contains("a part is out of range"));
        assert!(!w.assembly_clear());
    }

    fn example_path() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/box.phoenixproj"
        ))
    }

    fn fresh() -> Window {
        Window::new(Lang::En, Settings::defaults(), UiSettings::defaults()).unwrap()
    }

    fn example() -> Window {
        let mut w = fresh();
        assert!(w.open(&example_path()), "{:?}", w.status);
        w
    }

    /// The index of the field of a key.
    fn field(w: &Window, key: Key) -> usize {
        w.fields.iter().position(|f| f.key == key).unwrap()
    }

    fn set(w: &mut Window, key: Key, text: &str) {
        let i = field(w, key);
        w.type_in(i, text.to_string());
        w.commit(i);
    }

    #[test]
    fn a_field_left_as_it_was_shown_keeps_the_exact_value() {
        let mut w = fresh();
        set(&mut w, Key::Param(Param::Wall), "3.4 mm");
        assert!(w.set_project_units(Some(crate::project::ProjectUnits {
            unit: crate::units::Unit::Inch,
            decimals: 3,
        })));
        let kept = w.mech.clone();
        let changes = w.undo_names().len();
        let wall = field(&w, Key::Param(Param::Wall));
        w.commit(wall);
        assert_eq!(w.mech, kept);
        assert_eq!(w.undo_names().len(), changes);
    }

    #[test]
    fn a_large_imported_sketch_is_saved_and_reopened_as_it_was() {
        let dir = Scratch::new("large-sketch");
        let mut body = String::new();
        for k in 0..60 {
            // separate squares of 4 mm, four lines each
            let (x, y) = ((k % 10) * 6, (k / 10) * 6);
            let corners = [(x, y), (x + 4, y), (x + 4, y + 4), (x, y + 4), (x, y)];
            for pair in corners.windows(2) {
                let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
                body.push_str(&format!(
                    "0\nLINE\n8\n0\n10\n{x1}\n20\n{y1}\n11\n{x2}\n21\n{y2}\n"
                ));
            }
        }
        let drawing = dir.0.join("squares.dxf");
        std::fs::write(
            &drawing,
            format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n"),
        )
        .unwrap();
        let mut w = fresh();
        let told = w.import_dxf(&drawing, "squares", Face::Top, "mm");
        assert!(told.is_some(), "{}", w.status.text(Lang::En));
        let path = dir.0.join("large.phoenixproj");
        assert!(w.save_to(&path), "{}", w.status.text(Lang::En));
        let mut again = fresh();
        assert!(again.open(&path) && !again.read_only);
        assert_eq!(again.mech, w.mech);
        assert!(again.mech.sketch("squares").is_some());
    }

    #[test]
    fn a_change_of_a_variable_moves_the_walls_of_the_solid() {
        let mut w = fresh();
        let wide = |w: &Window| {
            let bytes = w.export_bytes(Format::Stl).unwrap();
            let x = crate::mesh::read_stl(&bytes)
                .unwrap()
                .iter()
                .flat_map(|t| [t[0], t[3], t[6]])
                .fold((f64::MAX, f64::MIN), |(low, high), x| {
                    (low.min(x), high.max(x))
                });
            x.1 - x.0
        };
        w.add_variable("long", "80 mm");
        set(&mut w, Key::Param(Param::InnerLength), "long");
        assert!(!w.status.is_problem(), "{}", w.status.text(Lang::En));
        let wall = w.enclosure().params().wall.get() as f64 / 1_000_000.0;
        assert!((wide(&w) - (80.0 + 2.0 * wall)).abs() < 0.001);
        w.set_variable("long", "120 mm");
        assert!(!w.status.is_problem(), "{}", w.status.text(Lang::En));
        assert!((wide(&w) - (120.0 + 2.0 * wall)).abs() < 0.001);
    }

    /// A fresh folder for one test, removed at the end of it.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("phoenix-cad-window-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_project_is_the_box_of_the_settings_and_measures_it() {
        let w = fresh();
        assert_eq!(w.info.outer, [mm_len(104), mm_len(64), mm_len(35)]);
        assert_eq!(w.info.inner, [mm_len(100), mm_len(60), mm_len(30)]);
        // 104 * 64 * 35 - 100 * 60 * 30 = 52 960 mm3
        assert_eq!(
            w.measures_text(),
            "Outside 104 x 64 x 35 mm - inside 100 x 60 x 30 mm - material 53.0 cm3"
        );
        // a box 100 x 60 x 30 holds 90 x 50 x 20 with 0.2 mm all round and 9.6 mm to spare
        assert_eq!(w.fit_text(), "It fits, with 9.6 / 9.6 / 9.6 mm to spare");
        assert_eq!(w.failed_text(), None);
        assert!(!w.dirty && !w.can_undo() && !w.can_redo());
        assert_eq!(w.selection, Selection::Body);
        assert_eq!(w.fields.len(), 8);
        assert_eq!(w.fields[0].text, "100.000 mm");
    }

    #[test]
    fn the_example_opens_and_every_step_is_applied() {
        let w = example();
        assert_eq!(w.mech.steps.len(), 8);
        assert!(
            w.states().iter().all(|s| *s == StepState::Valid),
            "{:?}",
            w.states()
        );
        assert!(!w.read_only && !w.dirty);
        let groups = w.tree();
        let sizes: Vec<(Msg, usize)> = groups.iter().map(|g| (g.title, g.items.len())).collect();
        assert_eq!(
            sizes,
            [
                (Msg::GroupBox, 1),
                (Msg::GroupVariables, 1),
                (Msg::GroupHoles, 2),
                (Msg::GroupPosts, 4),
                (Msg::GroupEdges, 1),
                (Msg::GroupLid, 1),
                (Msg::GroupScrews, 4),
                (Msg::GroupFit, 1),
            ]
        );
        // the board of the example is 60 x 40 mm and 1.6 + 5 mm high: 100 - 60 - 0.4 = 39.6
        assert!(w.info.fit_from_board);
        assert_eq!(w.fit_text(), "It fits, with 39.6 / 19.6 / 23 mm to spare");
    }

    #[test]
    fn the_length_of_the_box_comes_from_a_variable_in_the_example() {
        let mut w = example();
        assert_eq!(w.fields[0].text, "length");
        assert_eq!(w.fields[0].note, "100.000 mm");
        // a value typed over a variable makes the length a plain value
        set(&mut w, Key::Param(Param::InnerLength), "120");
        assert_eq!(w.info.inner[0], mm_len(120));
        assert_eq!(w.fields[0].text, "120.000 mm");
        assert!(w.dirty && w.can_undo());
    }

    #[test]
    fn a_wall_that_is_changed_regenerates_the_box_and_the_fit() {
        let mut w = example();
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        assert_eq!(w.info.outer, [mm_len(106), mm_len(66), mm_len(35)]);
        assert_eq!(
            w.status,
            Status::Done(Msg::ChangeOf, vec!["Wall".to_string()])
        );
        assert_eq!(w.undo_names(), ["Change of Wall"]);
        // the fit is checked again with the new box (the inner space did not change)
        assert_eq!(w.fit_text(), "It fits, with 39.6 / 19.6 / 23 mm to spare");
        // a box too small for the board says so
        set(&mut w, Key::Param(Param::InnerLength), "50 mm");
        assert!(!w.info.fit.fits);
        assert!(w.fit_text().starts_with("It does not fit"));
    }

    #[test]
    fn a_formula_follows_what_it_names() {
        let mut w = example();
        set(&mut w, Key::Param(Param::Floor), "wall");
        assert_eq!(w.fields[field(&w, Key::Param(Param::Floor))].text, "wall");
        assert_eq!(
            w.fields[field(&w, Key::Param(Param::Floor))].note,
            "2.000 mm"
        );
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        // the floor is the wall: 30 + 3 + 3 high
        assert_eq!(w.info.outer[2], mm_len(36));
        let note = &w.fields[field(&w, Key::Param(Param::Floor))].note;
        assert_eq!(note, "3.000 mm");
    }

    #[test]
    fn a_value_the_model_refuses_leaves_the_project_as_it_was() {
        let mut w = example();
        let before = w.mech.clone();
        set(&mut w, Key::Param(Param::Wall), "0 mm");
        assert!(w.status.is_problem());
        assert_eq!(w.mech, before);
        assert!(!w.dirty && !w.can_undo());
        // the field shows the value it had
        assert_eq!(
            w.fields[field(&w, Key::Param(Param::Wall))].text,
            "2.000 mm"
        );
        // nonsense is refused with the code of the library, in the language of the window
        set(&mut w, Key::Param(Param::Wall), "2 +");
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-023"));
        w.lang = Lang::Es;
        assert!(w
            .status
            .text(Lang::Es)
            .starts_with("Sin cambios: PHOENIX-CAD-023"));
        assert_eq!(w.mech, before);
    }

    #[test]
    fn a_hole_is_edited_and_moved_to_where_the_model_refuses_it() {
        let mut w = example();
        w.select(Selection::Hole(0));
        assert_eq!(w.fields.len(), 5);
        assert_eq!(w.fields[field(&w, Key::U)].text, "30.000 mm");
        set(&mut w, Key::U, "40");
        assert_eq!(w.fields[field(&w, Key::U)].text, "40.000 mm");
        assert_eq!(w.states()[0], StepState::Valid);
        // 1 mm from the edge is closer than the margin of 3 mm
        let kept = w.mech.clone();
        set(&mut w, Key::U, "1 mm");
        assert!(w
            .status
            .text(Lang::En)
            .starts_with("Not changed: PHOENIX-CAD-003"));
        assert_eq!(w.mech, kept);
        // the hole goes to another face
        let face = field(&w, Key::Face);
        w.choose(face, "top");
        assert_eq!(w.fields[field(&w, Key::Face)].text, "top");
        assert_eq!(w.states()[0], StepState::Valid);
    }

    #[test]
    fn a_post_and_the_edges_and_the_lid_have_their_own_fields() {
        let mut w = example();
        w.select(Selection::Post(3));
        assert_eq!(w.fields.len(), 7);
        set(&mut w, Key::PostHeight, "8 mm");
        assert_eq!(w.states()[3], StepState::Valid);
        w.select(Selection::Edging(2));
        assert_eq!(w.fields.len(), 6);
        assert_eq!(w.fields[0].text, "round");
        assert_eq!(w.fields[1].text, "1.500 mm");
        assert!(w.fields[1].editable && !w.fields[3].editable);
        // sharp to chamfered takes the size of the settings
        let kind = field(&w, Key::EdgeKind(1));
        w.choose(kind, "chamfer");
        assert_eq!(w.fields[field(&w, Key::EdgeKind(1))].text, "chamfer");
        assert_eq!(w.fields[field(&w, Key::EdgeSize(1))].text, "1.000 mm");
        w.select(Selection::Lid(7));
        assert_eq!(w.fields.len(), 4);
        set(&mut w, Key::LipDepth, "4 mm");
        assert_eq!(w.states()[7], StepState::Valid);
    }

    #[test]
    fn the_screws_of_the_lid_are_derived_and_cannot_be_edited() {
        let mut w = example();
        w.select(Selection::Screw(0));
        assert_eq!(w.fields.len(), 3);
        assert!(w.fields.iter().all(|f| !f.editable));
        // over the first post, 2 mm of wall and 25 mm along, 2 mm of wall and 15 mm across
        assert_eq!(w.fields[0].text, "27.000 mm");
        assert_eq!(w.fields[1].text, "17.000 mm");
        assert_eq!(w.highlight(), Highlight::Screw(0));
        w.select(Selection::Screw(9));
        assert_eq!(w.selection, Selection::Body);
    }

    #[test]
    fn a_step_can_be_suppressed_and_brought_back() {
        let mut w = example();
        w.select(Selection::Hole(1));
        assert!(!w.selected_suppressed());
        w.toggle_suppressed();
        assert!(w.selected_suppressed());
        assert_eq!(w.states()[1], StepState::Suppressed);
        assert_eq!(w.tree()[2].items[1].mark, Mark::Suppressed);
        assert_eq!(w.enclosure().holes().len(), 1);
        w.undo();
        assert_eq!(w.enclosure().holes().len(), 2);
        assert_eq!(w.states()[1], StepState::Valid);
    }

    #[test]
    fn the_history_goes_back_and_forward_and_forgets_on_a_new_change() {
        let mut w = example();
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        set(&mut w, Key::Param(Param::Lid), "4 mm");
        assert_eq!(w.info.outer, [mm_len(106), mm_len(66), mm_len(36)]);
        w.undo();
        assert_eq!(w.info.outer, [mm_len(106), mm_len(66), mm_len(35)]);
        assert_eq!(
            w.status,
            Status::Done(Msg::Undone, vec!["Change of Lid thickness".to_string()])
        );
        w.undo();
        assert_eq!(w.info.outer, [mm_len(104), mm_len(64), mm_len(35)]);
        assert!(!w.can_undo() && w.can_redo());
        w.undo();
        assert_eq!(w.status, Status::Done(Msg::NothingToUndo, Vec::new()));
        w.redo();
        assert_eq!(w.info.outer, [mm_len(106), mm_len(66), mm_len(35)]);
        // a new change forgets the one that could have been redone
        set(&mut w, Key::Param(Param::Floor), "3 mm");
        assert!(!w.can_redo());
        w.redo();
        assert_eq!(w.status, Status::Done(Msg::NothingToRedo, Vec::new()));
        assert_eq!(w.info.outer[2], mm_len(36));
    }

    #[test]
    fn the_envelope_is_typed_when_the_project_has_no_board() {
        let mut w = fresh();
        w.select(Selection::Fit);
        assert!(w.fields.iter().all(|f| f.editable));
        set(&mut w, Key::Fit(0), "99 mm");
        assert_eq!(w.manual[0], mm_len(99));
        // 100 - 99 - 0.4 = 0.6 mm
        assert_eq!(w.fit_text(), "It fits, with 0.6 / 9.6 / 9.6 mm to spare");
        set(&mut w, Key::Fit(0), "100 mm");
        assert!(w.fit_text().starts_with("It does not fit"));
        set(&mut w, Key::Fit(1), "0 mm");
        assert!(w.status.is_problem());
        assert_eq!(w.manual[1], mm_len(50));
        // it is not a change of the project
        assert!(!w.dirty && !w.can_undo());
        // with a board the envelope is the board's and cannot be typed
        let mut with_board = example();
        with_board.select(Selection::Fit);
        assert!(with_board.fields.iter().all(|f| !f.editable));
    }

    #[test]
    fn a_project_is_saved_and_read_back_the_same() {
        let dir = Scratch::new("save");
        let mut w = example();
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        let path = dir.0.join("changed.phoenixproj");
        assert!(w.save_to(&path), "{:?}", w.status);
        assert!(!w.dirty);
        assert_eq!(w.path.as_deref(), Some(path.as_path()));
        let mut other = fresh();
        assert!(other.open(&path), "{:?}", other.status);
        assert_eq!(other.mech, w.mech);
        assert_eq!(other.info.outer, [mm_len(106), mm_len(66), mm_len(35)]);
        // saving again keeps the copy of the settings
        assert!(w.save());
        assert!(crate::store::backup_path(&path, 1).exists());
    }

    #[test]
    fn a_file_that_is_not_a_project_is_refused_and_the_project_stays() {
        let dir = Scratch::new("bad");
        let path = dir.0.join("bad.phoenixproj");
        std::fs::write(&path, b"this is not a project").unwrap();
        let mut w = example();
        let before = w.mech.clone();
        assert!(!w.open(&path));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-018"));
        assert_eq!(w.mech, before);
        assert!(!w.open(&dir.0.join("missing.phoenixproj")));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-012"));
    }

    #[test]
    fn a_project_with_a_part_that_is_not_understood_is_read_only() {
        let dir = Scratch::new("readonly");
        let mut doc = Document::new();
        doc.set_mechanical(&fresh().mech, &Settings::defaults().mechanical)
            .unwrap();
        doc.set("thermal", true, b"something newer".to_vec())
            .unwrap();
        let path = dir.0.join("newer.phoenixproj");
        std::fs::write(&path, doc.to_bytes()).unwrap();
        let mut w = fresh();
        assert!(w.open(&path));
        assert!(w.read_only);
        assert_eq!(w.status, Status::Problem(Msg::ReadOnlyOpened, Vec::new()));
        assert!(w.fields.iter().all(|f| !f.editable));
        let before = w.mech.clone();
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        assert_eq!(w.mech, before);
        assert!(!w.save_to(&dir.0.join("copy.phoenixproj")));
    }

    #[test]
    fn a_project_with_a_history_is_edited_saved_and_reopened_without_losing_it() {
        let dir = Scratch::new("history-kept");
        let mut doc = Document::new();
        doc.set_mechanical(&fresh().mech, &Settings::defaults().mechanical)
            .unwrap();
        // the text of an empty history with a line of a newer program, which is kept as it is
        let history = crate::featuredag::FeatureDag::from_bytes(
            b"history 1\nparameter 01890000-0000-7000-8000-000000000001 wall 2 mm\nx-later kept\n",
            HistorySettings::defaults(),
            &Settings::defaults(),
        )
        .unwrap();
        doc.set_history(&history).unwrap();
        let before = doc
            .get(crate::featuredag::HISTORY_DOMAIN)
            .unwrap()
            .data
            .clone();
        let path = dir.0.join("with-history.phoenixproj");
        std::fs::write(&path, doc.to_bytes()).unwrap();
        let mut w = fresh();
        assert!(w.open(&path));
        assert!(!w.read_only, "{}", w.status.text(Lang::En));
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        assert!(w.dirty);
        assert!(w.save_to(&path), "{}", w.status.text(Lang::En));
        let mut again = fresh();
        assert!(again.open(&path) && !again.read_only);
        assert_eq!(again.mech, w.mech);
        assert_eq!(
            again
                .document
                .get(crate::featuredag::HISTORY_DOMAIN)
                .unwrap()
                .data,
            before
        );
        // a history of a newer version is shown, not edited, and the person is told why
        doc.set(
            crate::featuredag::HISTORY_DOMAIN,
            true,
            b"history 9\n".to_vec(),
        )
        .unwrap();
        std::fs::write(&path, doc.to_bytes()).unwrap();
        let mut w = fresh();
        assert!(w.open(&path) && w.read_only);
        assert_eq!(
            w.status,
            Status::Problem(Msg::HistoryUnknown, vec!["PHOENIX-CAD-051".to_string()])
        );
        assert!(!w.save_to(&path));
    }

    #[test]
    fn a_project_without_a_mechanical_part_is_refused() {
        let dir = Scratch::new("empty");
        let path = dir.0.join("empty.phoenixproj");
        std::fs::write(&path, Document::new().to_bytes()).unwrap();
        let mut w = fresh();
        assert!(!w.open(&path));
        assert_eq!(w.status, Status::Problem(Msg::NoMechanical, Vec::new()));
    }

    #[test]
    fn a_new_project_replaces_the_one_that_was_open() {
        let mut w = example();
        set(&mut w, Key::Param(Param::Wall), "3 mm");
        w.new_project();
        assert_eq!(w.mech.steps.len(), 0);
        assert!(w.path.is_none() && !w.dirty && !w.can_undo());
        assert_eq!(w.info.outer, [mm_len(104), mm_len(64), mm_len(35)]);
        assert_eq!(w.status, Status::Done(Msg::NewProject, Vec::new()));
    }

    #[test]
    fn the_views_turn_zoom_and_come_back() {
        let mut w = fresh();
        let start = w.view3d.camera;
        assert_eq!(
            start,
            Camera {
                yaw: 35.0,
                pitch: 28.0
            }
        );
        // 100 px to the right at 0.4 degrees for each pixel
        w.rotate_3d(100.0, -50.0);
        assert!((w.view3d.camera.yaw - 75.0).abs() < 1e-9);
        assert!((w.view3d.camera.pitch - 8.0).abs() < 1e-9);
        w.rotate_3d(0.0, -1000.0);
        assert_eq!(w.view3d.camera.pitch, 0.0);
        w.rotate_3d(0.0, 100_000.0);
        assert_eq!(w.view3d.camera.pitch, 90.0);
        // the zoom stays inside its limits
        w.wheel(ViewKind::Iso, 1.0e6);
        assert_eq!(w.view3d.zoom, 12.0);
        w.wheel(ViewKind::Plan, -1.0e6);
        assert_eq!(w.plan.zoom, 0.2);
        w.control_mut(ViewKind::Plan).pan_by(5.0, 6.0);
        assert_eq!(w.plan.pan, (5.0, 6.0));
        w.control_mut(ViewKind::Iso).reset();
        w.control_mut(ViewKind::Plan).reset();
        assert_eq!(w.view3d.camera, start);
        assert_eq!(
            (w.view3d.zoom, w.plan.zoom, w.plan.pan),
            (1.0, 1.0, (0.0, 0.0))
        );
        // the yaw wraps round
        w.rotate_3d(1000.0, 0.0);
        assert!(w.view3d.camera.yaw > -180.0 && w.view3d.camera.yaw <= 180.0);
    }

    #[test]
    fn the_views_have_lines_inside_their_pane() {
        let w = example();
        for view in [ViewKind::Iso, ViewKind::Plan] {
            let lines = w.lines(view, (600.0, 400.0));
            assert!(lines.len() > 100);
            for l in &lines {
                for p in [l.a, l.b] {
                    assert!(
                        p.0 > -1.0 && p.0 < 601.0 && p.1 > -1.0 && p.1 < 401.0,
                        "{p:?}"
                    );
                }
            }
        }
        // the plan shows the length to the right: the outer box spans 104 mm in x
        let plan = w.lines(ViewKind::Plan, (600.0, 400.0));
        let widest = plan.iter().map(|l| l.a.0.max(l.b.0)).fold(0.0f64, f64::max);
        let narrowest = plan
            .iter()
            .map(|l| l.a.0.min(l.b.0))
            .fold(600.0f64, f64::min);
        // the pane is 600 px wide with a margin of 24 on each side: the 104 mm of the length
        // take 552 px (and the 64 mm of the width take 340 px, which fit in the 352 left)
        assert!(
            (widest - narrowest - 552.0).abs() < 1e-6,
            "{}",
            widest - narrowest
        );
    }

    #[test]
    fn the_board_box_sits_on_the_tallest_post() {
        let w = example();
        let b = w.board_box().unwrap();
        // centred: (100 - 60) / 2 = 20 mm and (60 - 40) / 2 = 10 mm from the walls of 2 mm; on
        // the posts, 2 mm of floor and 6 mm of post
        assert_eq!(b.min, [22.0, 12.0, 8.0]);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(b.max[0], 82.0) && close(b.max[1], 52.0) && close(b.max[2], 14.6));
    }

    #[test]
    fn errors_are_told_with_their_code_and_the_title_of_the_language() {
        let e = CadError::HoleOutsideFace("usb".into());
        assert_eq!(
            error_text(&e, Lang::En),
            "PHOENIX-CAD-003 Hole outside its face (hole usb)"
        );
        assert!(error_text(&e, Lang::De).starts_with("PHOENIX-CAD-003 "));
        assert_eq!(
            error_text(&CadError::ExprOverflow { pos: 3 }, Lang::En),
            "PHOENIX-CAD-026 Expression arithmetic overflows"
        );
    }

    /// The recipe of a window put straight into it, built again (a test sets up what the
    /// window never makes by itself).
    fn rebuild(w: &mut Window) {
        w.built = w
            .mech
            .build(&w.settings.constants, &w.settings.expr)
            .unwrap();
        w.refresh();
    }

    fn hole_of(w: &Window, index: usize) -> Hole {
        match &w.mech.steps[index].op {
            Operation::AddHole { hole, .. } => hole.clone(),
            other => panic!("not a hole: {other:?}"),
        }
    }

    fn post_of(w: &Window, index: usize) -> Post {
        match &w.mech.steps[index].op {
            Operation::AddPost { post, .. } => post.clone(),
            other => panic!("not a post: {other:?}"),
        }
    }

    fn problem(w: &Window) -> bool {
        w.status.is_problem()
    }

    #[test]
    fn the_sheet_lists_the_variables_and_the_parameters_that_use_them() {
        let w = example();
        let rows = w.sheet();
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["length", "width"]);
        assert_eq!(rows[0].text, "100.000 mm");
        assert_eq!(rows[0].value, mm_len(100));
        assert_eq!(rows[0].used_by, [Param::InnerLength]);
        assert_eq!(rows[1].used_by, [Param::InnerWidth]);
        assert_eq!(w.used_by_text(&rows[0]), "Inner length");
        let groups = w.tree();
        assert_eq!(groups[1].title, Msg::GroupVariables);
        assert_eq!(groups[1].items[0].selection, Selection::Sheet);
        assert_eq!(groups[1].items[0].label, "Sheet of variables (2)");
    }

    #[test]
    fn the_sheet_is_selected_without_fields_or_a_step() {
        let mut w = example();
        w.select(Selection::Sheet);
        assert_eq!(w.selection, Selection::Sheet);
        assert_eq!(w.selection.step(), None);
        assert!(w.fields.is_empty());
    }

    #[test]
    fn a_variable_that_is_changed_recalculates_what_depends_on_it() {
        let mut w = example();
        w.set_variable("length", "120 mm");
        // the inner length 120 and two walls of 2 mm
        assert_eq!(w.info.inner[0], mm_len(120));
        assert_eq!(w.info.outer[0], mm_len(124));
        assert_eq!(
            w.status,
            Status::Done(
                Msg::VariableChanged,
                vec!["length".to_string(), "120.000 mm".to_string()]
            )
        );
        assert_eq!(w.sheet()[0].value, mm_len(120));
        assert!(w.dirty && w.can_undo());
        w.undo();
        assert_eq!(w.info.inner[0], mm_len(100));
        assert_eq!(w.sheet()[0].value, mm_len(100));
        assert_eq!(
            w.status,
            Status::Done(
                Msg::Undone,
                vec!["Variable length = 120.000 mm".to_string()]
            )
        );
        w.redo();
        assert_eq!(w.info.inner[0], mm_len(120));
    }

    #[test]
    fn a_variable_can_be_a_formula_over_the_others_and_over_numbers() {
        let mut w = example();
        // 60 * 2 + 10 = 130
        w.set_variable("length", "width * 2 + 10 mm");
        assert_eq!(w.sheet()[0].value, mm_len(130));
        assert_eq!(w.info.inner[0], mm_len(130));
        // a formula of numbers only is in the unit of the settings: 100 / 2 + 70 = 120
        w.set_variable("length", "100 / 2 + 70");
        assert_eq!(w.sheet()[0].value, mm_len(120));
        assert_eq!(w.sheet()[0].text, "120.000 mm");
        // a value in another unit: 5 in = 127 mm
        w.set_variable("length", "5 in");
        assert_eq!(w.sheet()[0].value, mm_len(127));
    }

    #[test]
    fn a_value_the_model_refuses_leaves_the_variable_as_it_was() {
        let mut w = example();
        let before = w.mech.clone();
        for text in ["0 mm", "nothing + 1 mm", "width +", "2 +* 3"] {
            w.set_variable("length", text);
            assert!(problem(&w), "{text}");
            assert_eq!(w.mech, before, "{text}");
        }
        assert!(!w.dirty && !w.can_undo());
        // a name that is not a word
        w.add_variable("2fast", "5 mm");
        assert!(problem(&w));
        assert_eq!(w.mech, before);
    }

    #[test]
    fn a_variable_is_added_used_and_removed_only_when_nothing_needs_it() {
        let mut w = example();
        w.add_variable("gap", "5 mm");
        let names: Vec<String> = w.sheet().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["gap", "length", "width"]);
        assert_eq!(w.used_by_text(&w.sheet()[0]), "not used");
        // adding it again is refused and the value stays
        w.add_variable("gap", "9 mm");
        assert!(problem(&w));
        assert_eq!(w.sheet()[0].value, mm_len(5));
        // the wall takes its value from the variable, the lid from the wall
        w.select(Selection::Body);
        set(&mut w, Key::Param(Param::Wall), "gap");
        set(&mut w, Key::Param(Param::Lid), "wall + 1 mm");
        assert_eq!(w.info.outer, [mm_len(110), mm_len(70), mm_len(30 + 2 + 6)]);
        assert_eq!(w.sheet()[0].used_by, [Param::Wall, Param::Lid]);
        w.remove_variable("gap");
        assert!(problem(&w));
        assert_eq!(w.sheet()[0].name, "gap");
        // changing the variable moves the wall and the lid: 3 and 4 mm (the floor stays 2 mm)
        w.set_variable("gap", "3 mm");
        assert_eq!(w.info.outer, [mm_len(106), mm_len(66), mm_len(30 + 2 + 4)]);
        // a variable nothing uses goes, and comes back with undo
        w.add_variable("spare", "1 mm");
        assert_eq!(w.sheet().len(), 4);
        w.remove_variable("spare");
        assert_eq!(w.sheet().len(), 3);
        w.undo();
        assert_eq!(w.sheet().len(), 4);
        // one that does not exist is refused
        w.remove_variable("ghost");
        assert!(problem(&w));
    }

    #[test]
    fn a_hole_is_added_where_the_settings_say_and_moves_along_when_taken() {
        let mut w = fresh();
        w.add_step(NewStep::Hole);
        assert_eq!(w.mech.steps.len(), 1);
        assert_eq!(w.mech.tip, 1);
        assert_eq!(w.selection, Selection::Hole(0));
        assert_eq!(
            w.status,
            Status::Done(Msg::StepAdded, vec!["Hole 1".to_string()])
        );
        let first = hole_of(&w, 0);
        assert_eq!(first.name, "Hole 1");
        assert_eq!(first.face, Face::Front);
        assert_eq!(
            (first.u, first.v, first.diameter),
            (mm_len(14), mm_len(15), mm_len(6))
        );
        assert_eq!(w.fields.len(), 5);
        assert!(w.dirty && w.can_undo());
        // the same place is taken: the next try is one pitch (12 mm) along
        w.add_step(NewStep::Hole);
        assert_eq!(w.mech.steps.len(), 2);
        assert_eq!(hole_of(&w, 1).u, mm_len(26));
        assert_eq!(w.selection, Selection::Hole(1));
        assert_eq!(w.enclosure().holes().len(), 2);
        let ids: Vec<Id> = w
            .mech
            .steps
            .iter()
            .filter_map(|s| match &s.op {
                Operation::AddHole { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        assert_ne!(ids[0], ids[1]);
        // one undo takes back one addition, and redo brings it again
        w.undo();
        assert_eq!(w.mech.steps.len(), 1);
        assert_eq!(w.selection, Selection::Body);
        assert_eq!(w.enclosure().holes().len(), 1);
        w.redo();
        assert_eq!(w.mech.steps.len(), 2);
        assert_eq!(w.enclosure().holes().len(), 2);
    }

    #[test]
    fn a_post_is_added_and_the_next_one_moves_along() {
        let mut w = fresh();
        w.add_step(NewStep::Post);
        let first = post_of(&w, 0);
        assert_eq!(first.name, "Post 1");
        assert_eq!((first.x, first.y), (mm_len(10), mm_len(10)));
        assert_eq!(first.board_hole, None);
        assert_eq!(w.selection, Selection::Post(0));
        w.add_step(NewStep::Post);
        assert_eq!(post_of(&w, 1).x, mm_len(22));
        assert_eq!(w.enclosure().posts().len(), 2);
        assert_eq!(w.tree()[2].title, Msg::GroupPosts);
        assert_eq!(w.tree()[2].items.len(), 2);
    }

    #[test]
    fn the_edge_treatment_is_added_once() {
        let mut w = fresh();
        w.add_step(NewStep::Edging);
        assert_eq!(w.selection, Selection::Edging(0));
        assert_eq!(
            w.status,
            Status::Done(Msg::StepAdded, vec!["Edge treatment".to_string()])
        );
        assert_eq!(w.enclosure().edging().vertical, Treatment::Round(mm_len(1)));
        assert!(w.enclosure().edging().top.is_sharp());
        w.add_step(NewStep::Edging);
        assert!(problem(&w));
        assert_eq!(w.mech.steps.len(), 1);
    }

    #[test]
    fn a_step_added_behind_the_tip_goes_at_the_tip() {
        let mut w = example();
        w.mech.tip = 3;
        rebuild(&mut w);
        assert_eq!(w.states()[3], StepState::AfterTip);
        w.add_step(NewStep::Hole);
        assert_eq!(w.mech.steps.len(), 9);
        assert_eq!(w.mech.tip, 4);
        assert_eq!(hole_of(&w, 3).name, "Hole 3");
        assert_eq!(w.states()[3], StepState::Valid);
        assert_eq!(w.states()[4], StepState::AfterTip);
        assert_eq!(w.selection, Selection::Hole(3));
        w.undo();
        assert_eq!(w.mech.tip, 3);
        assert_eq!(w.mech.steps.len(), 8);
    }

    #[test]
    fn a_step_is_removed_with_one_undo_to_bring_it_back() {
        let mut w = fresh();
        w.add_step(NewStep::Hole);
        w.add_step(NewStep::Post);
        w.select(Selection::Hole(0));
        w.remove_step();
        assert_eq!(w.mech.steps.len(), 1);
        assert_eq!(w.mech.tip, 1);
        assert_eq!(w.selection, Selection::Body);
        assert_eq!(w.enclosure().holes().len(), 0);
        assert_eq!(w.enclosure().posts().len(), 1);
        assert_eq!(
            w.status,
            Status::Done(Msg::StepRemoved, vec!["Hole 1".to_string()])
        );
        w.undo();
        assert_eq!(w.mech.steps.len(), 2);
        assert_eq!(w.mech.tip, 2);
        assert_eq!(w.enclosure().holes().len(), 1);
        // nothing selected that is a step: refused
        w.select(Selection::Body);
        let before = w.mech.clone();
        w.remove_step();
        assert!(problem(&w));
        assert_eq!(w.mech, before);
    }

    #[test]
    fn a_step_that_a_later_step_needs_is_not_removed() {
        let mut w = fresh();
        w.add_step(NewStep::Hole);
        let (id, hole) = match &w.mech.steps[0].op {
            Operation::AddHole { id, hole } => (*id, hole.clone()),
            other => panic!("not a hole: {other:?}"),
        };
        w.mech.steps.push(Step {
            name: "wider".to_string(),
            op: Operation::ReplaceHole { id, hole },
            suppressed: false,
        });
        w.mech.tip = 2;
        rebuild(&mut w);
        assert!(w.states().iter().all(|s| *s == StepState::Valid));
        w.select(Selection::Hole(0));
        let before = w.mech.clone();
        w.remove_step();
        assert!(problem(&w));
        assert_eq!(w.mech, before);
    }

    #[test]
    fn a_read_only_project_gets_no_new_steps_or_variables() {
        let mut w = fresh();
        w.read_only = true;
        w.add_step(NewStep::Hole);
        assert_eq!(w.status, Status::Problem(Msg::ReadOnlyBadge, Vec::new()));
        w.add_variable("gap", "5 mm");
        w.set_variable("gap", "5 mm");
        w.remove_variable("gap");
        w.remove_step();
        assert_eq!(w.status, Status::Problem(Msg::ReadOnlyBadge, Vec::new()));
        assert!(w.mech.steps.is_empty() && w.mech.vars.is_empty());
        assert!(!w.dirty);
    }

    #[test]
    fn the_positions_tried_come_from_the_settings() {
        let ui = UiSettings::with_user_config(
            "[new_step]\ntries = 1\nhole_face = left\nhole_u = 20 mm\nhole_diameter = 4 mm\n",
        )
        .unwrap();
        let mut w = Window::new(Lang::En, Settings::defaults(), ui).unwrap();
        w.add_step(NewStep::Hole);
        let hole = hole_of(&w, 0);
        assert_eq!(
            (hole.face, hole.u, hole.diameter),
            (Face::Left, mm_len(20), mm_len(4))
        );
        // one try only: the same place is refused
        w.add_step(NewStep::Hole);
        assert!(problem(&w));
        assert_eq!(w.mech.steps.len(), 1);
    }

    #[test]
    fn a_project_with_added_steps_and_variables_is_saved_and_read_again() {
        let dir = Scratch::new("added");
        let path = dir.0.join("added.phoenixproj");
        let mut w = fresh();
        w.add_variable("gap", "5 mm");
        w.add_step(NewStep::Hole);
        w.add_step(NewStep::Post);
        w.add_step(NewStep::Edging);
        assert!(w.save_to(&path), "{:?}", w.status);
        let mut again = fresh();
        assert!(again.open(&path), "{:?}", again.status);
        assert_eq!(again.mech, w.mech);
        assert_eq!(again.sheet()[0].value, mm_len(5));
        assert!(again.states().iter().all(|s| *s == StepState::Valid));
    }

    /// A sketch on the lid: a rectangle of 40 by 25 mm and a hole of diameter 6 mm in it, with
    /// its origin at (10, 10) mm of the face.
    fn plate() -> Sketch {
        let plane = crate::sketch::SketchPlane {
            face: Face::Top,
            u0: mm_len(10),
            v0: mm_len(10),
            offset: Length::ZERO,
        };
        let mut k = Sketch::new("plate", plane).unwrap();
        k.add_rectangle((mm_len(0), mm_len(0)), (mm_len(40), mm_len(25)))
            .unwrap();
        let c = k.add_point(mm_len(20), mm_len(12)).unwrap();
        k.add_circle(c, mm_len(3)).unwrap();
        k
    }

    /// The material of the empty box (52 960 mm3) with `extra` mm3 more, in cubic nanometres.
    fn material(extra_mm3: f64) -> f64 {
        (52_960.0 + extra_mm3) * 1e18
    }

    fn area_mm2() -> f64 {
        1000.0 - 9.0 * std::f64::consts::PI
    }

    fn close(a: i128, b: f64) -> bool {
        (a as f64 - b).abs() < 1e8
    }

    #[test]
    fn an_extrusion_needs_a_sketch_and_then_changes_the_tree_the_volume_and_the_history() {
        let mut w = fresh();
        w.add_step(NewStep::Extrude);
        assert!(problem(&w));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-037"));
        assert!(w.mech.steps.is_empty() && !w.can_undo());
        w.keep_sketch(plate());
        assert_eq!(w.sketch_names(), ["plate"]);
        assert_eq!(
            w.status,
            Status::Done(Msg::SketchKept, vec!["plate".into()])
        );
        w.add_step(NewStep::Extrude);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Feature(0));
        let groups = w.tree();
        let features = groups
            .iter()
            .find(|g| g.title == Msg::GroupFeatures)
            .unwrap();
        assert_eq!(features.items.len(), 1);
        assert_eq!(features.items[0].label, "Extrusion 1");
        let keys: Vec<Key> = w.fields.iter().map(|f| f.key).collect();
        assert_eq!(keys, [Key::Sketch, Key::Height, Key::Outlines, Key::Taper]);
        // the box and 5 mm of the plate: 52 960 + 5 * (1000 - 9 pi) mm3
        assert!(close(w.info.material_nm3, material(5.0 * area_mm2())));
        set(&mut w, Key::Height, "10 mm");
        assert!(
            close(w.info.material_nm3, material(10.0 * area_mm2())),
            "{}",
            w.info.material_nm3
        );
        assert!(
            w.measures_text().contains("material 62.7 cm3"),
            "{}",
            w.measures_text()
        );
        // the lines of the views have the outline and its height
        let with = w.lines(ViewKind::Iso, (400.0, 300.0)).len();
        w.undo();
        w.undo();
        w.undo();
        assert!(w.mech.steps.is_empty() && w.mech.sketches.is_empty());
        assert!(w.lines(ViewKind::Iso, (400.0, 300.0)).len() < with);
        w.redo();
        w.redo();
        w.redo();
        assert!(close(w.info.material_nm3, material(10.0 * area_mm2())));
    }

    #[test]
    fn a_pocket_goes_through_or_to_a_depth_and_takes_its_volume_away() {
        let mut w = fresh();
        w.keep_sketch(plate());
        w.add_step(NewStep::Pocket);
        assert!(!problem(&w), "{:?}", w.status);
        let depth = field(&w, Key::PocketDepth);
        assert_eq!(w.fields[depth].text, "through");
        // the lid is 3 mm thick
        assert!(close(w.info.material_nm3, material(-3.0 * area_mm2())));
        set(&mut w, Key::PocketDepth, "2 mm");
        assert!(close(w.info.material_nm3, material(-2.0 * area_mm2())));
        // deeper than the lid is refused and the pocket stays as it was
        set(&mut w, Key::PocketDepth, "4 mm");
        assert!(problem(&w));
        assert!(close(w.info.material_nm3, material(-2.0 * area_mm2())));
        set(&mut w, Key::PocketDepth, "through");
        assert!(matches!(
            w.mech.steps[0].op,
            Operation::Pocket { depth: None, .. }
        ));
        // a name that is not a name of a sketch is refused too
        set(&mut w, Key::Sketch, "no such sketch");
        assert!(problem(&w));
        set(&mut w, Key::Sketch, "other");
        assert!(problem(&w));
        assert_eq!(w.sketch_names(), ["plate"]);
    }

    #[test]
    fn a_change_of_the_sketch_changes_the_steps_that_use_it_and_a_used_sketch_cannot_be_removed() {
        let mut w = fresh();
        w.keep_sketch(plate());
        w.add_step(NewStep::Extrude);
        let mut small = plate();
        small.set_plane(crate::sketch::SketchPlane {
            face: Face::Top,
            u0: mm_len(10),
            v0: mm_len(10),
            offset: Length::ZERO,
        });
        let c = small.add_point(mm_len(5), mm_len(5)).unwrap();
        small.add_circle(c, mm_len(2)).unwrap();
        w.keep_sketch(small);
        assert_eq!(w.sketch_names(), ["plate"]);
        // a second hole of diameter 4 mm: 5 * pi * 2^2 less
        let expect = material(5.0 * (area_mm2() - 4.0 * std::f64::consts::PI));
        assert!(close(w.info.material_nm3, expect));
        w.remove_sketch("plate");
        assert!(problem(&w));
        assert_eq!(w.sketch_names(), ["plate"]);
        w.select(Selection::Feature(0));
        w.remove_step();
        w.remove_sketch("plate");
        assert!(!problem(&w), "{:?}", w.status);
        assert!(w.sketch_names().is_empty());
    }

    #[test]
    fn the_sketches_and_the_steps_go_to_the_project_file_and_come_back() {
        let dir = Scratch::new("sketches");
        let path = dir.0.join("with.phoenixproj");
        let mut w = fresh();
        w.keep_sketch(plate());
        w.add_step(NewStep::Extrude);
        w.add_step(NewStep::Pocket);
        assert!(w.save_to(&path), "{:?}", w.status);
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(text.contains("domain sketch optional "));
        assert!(text.contains("mechanical 2\n"));
        let mut again = fresh();
        assert!(again.open(&path), "{:?}", again.status);
        assert_eq!(again.mech, w.mech);
        assert!(again.states().iter().all(|s| *s == StepState::Valid));
        assert_eq!(again.info.material_nm3, w.info.material_nm3);
        // saving it again gives the same file
        assert!(again.save_to(&path));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        // a project with no sketch has no such domain and stays in version 1
        let plain = dir.0.join("plain.phoenixproj");
        let mut p = fresh();
        p.add_step(NewStep::Hole);
        assert!(p.save_to(&plain));
        let plain_text = String::from_utf8_lossy(&std::fs::read(&plain).unwrap()).to_string();
        assert!(!plain_text.contains("domain sketch") && plain_text.contains("mechanical 1\n"));
        // the example, written before the sketches existed, opens as it did
        let old = example();
        assert!(old.mech.sketches.is_empty() && !old.read_only);
    }

    #[test]
    fn sketches_that_cannot_be_read_open_the_project_read_only_and_are_kept_as_they_are() {
        let dir = Scratch::new("damaged");
        let path = dir.0.join("with.phoenixproj");
        let mut w = fresh();
        w.keep_sketch(plate());
        w.add_step(NewStep::Extrude);
        assert!(w.save_to(&path));
        let good = Document::from_bytes(&std::fs::read(&path).unwrap(), 1 << 24).unwrap();
        for (what, data) in [
            ("damaged", b"hello\n".to_vec()),
            ("newer", b"sketch 2\nwhat comes later \xff\n".to_vec()),
        ] {
            let mut doc = good.clone();
            doc.set("sketch", false, data.clone()).unwrap();
            let broken = dir.0.join(format!("{what}.phoenixproj"));
            std::fs::write(&broken, doc.to_bytes()).unwrap();
            let before = std::fs::read(&broken).unwrap();
            let mut opened = fresh();
            assert!(opened.open(&broken), "{what}: {:?}", opened.status);
            assert!(opened.read_only, "{what}");
            match &opened.status {
                Status::Error(e) => assert_eq!(e.code(), "PHOENIX-CAD-035", "{what}"),
                other => panic!("{what}: {other:?}"),
            }
            // the steps that need the sketch say they failed, and nothing can be written over it
            assert!(matches!(opened.states()[0], StepState::Failed(_)), "{what}");
            assert!(!opened.save_to(&broken));
            assert_eq!(std::fs::read(&broken).unwrap(), before, "{what}");
        }
    }

    /// The text of a DXF drawing of a square of the side given, in the units of the drawing.
    fn square_dxf(side: f64) -> String {
        let line = |x1: f64, y1: f64, x2: f64, y2: f64| {
            format!("0\nLINE\n8\n0\n10\n{x1}\n20\n{y1}\n30\n0\n11\n{x2}\n21\n{y2}\n31\n0\n")
        };
        format!(
            "0\nSECTION\n2\nENTITIES\n{}{}{}{}0\nTEXT\n8\n0\n1\nnote\n0\nENDSEC\n0\nEOF\n",
            line(0.0, 0.0, side, 0.0),
            line(side, 0.0, side, side),
            line(side, side, 0.0, side),
            line(0.0, side, 0.0, 0.0)
        )
    }

    #[test]
    fn the_unit_of_a_drawing_can_be_read_from_its_header_when_it_is_typed_as_auto() {
        let dir = Scratch::new("dxfauto");
        let body = square_dxf(2.0);
        let header = |unit: &str| {
            format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{unit}\n0\nENDSEC\n{body}")
        };
        let inches = dir.0.join("inches.dxf");
        std::fs::write(&inches, header("1")).unwrap();
        let plain = dir.0.join("plain.dxf");
        std::fs::write(&plain, body).unwrap();
        let mut w = fresh();
        let limits = ProfileLimits::from_settings(&w.sketch_settings);
        let area = |s: &Sketch| {
            crate::profile::Profile::from_sketch(s, &limits)
                .unwrap()
                .area_nm2()
        };
        let report = w
            .import_dxf(&inches, "in", Face::Front, "auto")
            .expect("imported");
        assert!(report.starts_with("read: 4 lines"), "{report}");
        assert!(
            report.ends_with("unit read from the drawing: in"),
            "{report}"
        );
        // the square of two inches is 50.8 mm across
        let found = w.find_sketch(Some("in")).unwrap();
        assert!(
            (area(&found) - 2.58064e15).abs() < 1.0e9,
            "{}",
            area(&found)
        );
        // a drawing that says nothing is read in millimetres and the report says so
        let report = w
            .import_dxf(&plain, "plain", Face::Front, "AUTO")
            .expect("imported");
        assert!(report.ends_with("so mm is used"), "{report}");
        let found = w.find_sketch(Some("plain")).unwrap();
        assert!((area(&found) - 4.0e12).abs() < 1.0e6, "{}", area(&found));
        // the preview takes it too, and a word that is no unit is still refused
        assert!(w.dxf_preview(&inches, "auto", "").is_some());
        assert!(w.import_dxf(&plain, "x", Face::Front, "yd").is_none());
        assert!(w.dxf_preview(&plain, "yd", "").is_none());
    }

    #[test]
    fn a_dxf_drawing_is_imported_as_a_sketch_in_the_unit_and_on_the_face_that_are_chosen() {
        let dir = Scratch::new("dxf");
        let file = dir.0.join("bracket.dxf");
        std::fs::write(&file, square_dxf(10.0)).unwrap();
        let mut w = fresh();
        let report = w.import_dxf(&file, "", Face::Top, "mm").expect("imported");
        assert_eq!(
            report,
            "read: 4 lines, 0 circles, 0 arcs\nleft out: TEXT x 1"
        );
        assert_eq!(w.sketch_names(), ["bracket"]);
        assert!(w.dirty && w.can_undo());
        assert_eq!(w.active_sketch.as_deref(), Some("bracket"));
        let found = w.find_sketch(Some("bracket")).unwrap();
        assert_eq!(found.plane().face, Face::Top);
        let limits = ProfileLimits::from_settings(&w.sketch_settings);
        let area = |s: &Sketch| {
            crate::profile::Profile::from_sketch(s, &limits)
                .unwrap()
                .area_nm2()
        };
        // 10 x 10 mm
        assert!((area(&found) - 1.0e14).abs() < 1.0e6, "{}", area(&found));
        // a name typed wins over the name of the file, and the unit scales the drawing
        let report = w.import_dxf(&file, " inches ", Face::Front, "in");
        assert!(report.is_some(), "{:?}", w.status);
        let inches = w.find_sketch(Some("inches")).unwrap();
        // 10 in = 254 mm
        assert!(
            (area(&inches) - 6.4516e16).abs() < 1.0e9,
            "{}",
            area(&inches)
        );
        assert_eq!(inches.plane().face, Face::Front);
        // the report is in the language of the window
        w.lang = Lang::De;
        let report = w.import_dxf(&file, "zwei", Face::Front, "cm").unwrap();
        assert!(report.starts_with("gelesen: 4 Linien"), "{report}");
        // one undo takes the last sketch away
        w.undo();
        assert_eq!(w.sketch_names(), ["bracket", "inches"]);
    }

    #[test]
    fn a_drawing_that_cannot_be_imported_leaves_the_project_as_it_was() {
        let dir = Scratch::new("dxf-bad");
        let good = dir.0.join("good.dxf");
        std::fs::write(&good, square_dxf(10.0)).unwrap();
        std::fs::write(dir.0.join("bad.dxf"), "this is not a drawing\n").unwrap();
        std::fs::write(dir.0.join("binary.dxf"), [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let mut w = fresh();
        let code = |w: &Window| match &w.status {
            Status::Error(e) => e.code(),
            other => panic!("not an error: {other:?}"),
        };
        assert!(w
            .import_dxf(&dir.0.join("bad.dxf"), "", Face::Front, "mm")
            .is_none());
        assert_eq!(code(&w), "PHOENIX-CAD-035");
        assert!(w
            .import_dxf(&dir.0.join("binary.dxf"), "", Face::Front, "mm")
            .is_none());
        assert_eq!(code(&w), "PHOENIX-CAD-035");
        assert!(w
            .import_dxf(&dir.0.join("missing.dxf"), "", Face::Front, "mm")
            .is_none());
        assert!(w.import_dxf(&good, "", Face::Front, "furlong").is_none());
        assert_eq!(code(&w), "PHOENIX-CAD-035");
        // a name that a sketch cannot have is refused
        assert!(w
            .import_dxf(&good, "two words", Face::Front, "mm")
            .is_none());
        assert!(w.sketch_names().is_empty() && !w.dirty && !w.can_undo());
        // a file larger than the limit of the files is refused too
        let mut small = fresh();
        small.ui.export.max_kib = 1;
        std::fs::write(dir.0.join("big.dxf"), vec![b' '; 2048]).unwrap();
        assert!(small
            .import_dxf(&dir.0.join("big.dxf"), "", Face::Front, "mm")
            .is_none());
        assert!(small.sketch_names().is_empty());
        // a project that was opened read-only is not changed
        let mut locked = fresh();
        locked.read_only = true;
        assert!(locked.import_dxf(&good, "", Face::Front, "mm").is_none());
        assert!(locked.sketch_names().is_empty());
    }

    #[test]
    fn a_drawing_takes_the_place_of_a_sketch_of_the_same_name_only_on_a_second_order() {
        let dir = Scratch::new("dxf-name");
        let file = dir.0.join("bracket.dxf");
        std::fs::write(&file, square_dxf(10.0)).unwrap();
        let mut w = fresh();
        assert!(w.import_dxf(&file, "", Face::Top, "mm").is_some());
        let kept = w.find_sketch(Some("bracket")).unwrap();
        std::fs::write(&file, square_dxf(20.0)).unwrap();
        assert!(w.import_dxf(&file, "", Face::Top, "mm").is_none());
        assert!(
            matches!(w.status, Status::Problem(Msg::SketchNameTaken, _)),
            "{:?}",
            w.status
        );
        assert_eq!(w.find_sketch(Some("bracket")).unwrap(), kept);
        assert!(w.import_dxf(&file, "", Face::Top, "mm").is_some());
        assert_ne!(w.find_sketch(Some("bracket")).unwrap(), kept);
    }

    /// A drawing with a square on the layer CUT and a circle on the layer HOLES.
    fn two_layer_dxf() -> String {
        let line = |x1: f64, y1: f64, x2: f64, y2: f64| {
            format!("0\nLINE\n8\nCUT\n10\n{x1}\n20\n{y1}\n11\n{x2}\n21\n{y2}\n")
        };
        format!(
            "0\nSECTION\n2\nENTITIES\n{}{}{}{}0\nCIRCLE\n8\nHOLES\n10\n5\n20\n5\n40\n2\n0\nENDSEC\n0\nEOF\n",
            line(0.0, 0.0, 10.0, 0.0),
            line(10.0, 0.0, 10.0, 10.0),
            line(10.0, 10.0, 0.0, 10.0),
            line(0.0, 10.0, 0.0, 0.0)
        )
    }

    #[test]
    fn only_the_layers_that_are_typed_are_imported_and_the_report_counts_the_rest() {
        let dir = Scratch::new("dxf-layers");
        let file = dir.0.join("plate.dxf");
        std::fs::write(&file, two_layer_dxf()).unwrap();
        let mut w = fresh();
        let all = w
            .import_dxf_layers(&file, "all", Face::Front, "mm", "")
            .unwrap();
        assert_eq!(all, "read: 4 lines, 1 circles, 0 arcs");
        let cut = w
            .import_dxf_layers(&file, "cut", Face::Front, "mm", " cut ")
            .unwrap();
        assert_eq!(
            cut,
            "read: 4 lines, 0 circles, 0 arcs\nleft out by layer: 1 entities"
        );
        let holes = w
            .import_dxf_layers(&file, "holes", Face::Front, "mm", "x; HOLES,")
            .unwrap();
        assert_eq!(
            holes,
            "read: 0 lines, 1 circles, 0 arcs\nleft out by layer: 4 entities"
        );
        assert_eq!(w.sketch_names(), ["all", "cut", "holes"]);
        // a layer the drawing does not have leaves nothing to import and nothing changes
        assert!(w
            .import_dxf_layers(&file, "none", Face::Front, "mm", "missing")
            .is_none());
        assert_eq!(w.sketch_names(), ["all", "cut", "holes"]);
    }

    #[test]
    fn the_preview_lists_the_layers_and_draws_what_the_choice_would_read_without_changing_anything()
    {
        let dir = Scratch::new("dxf-preview");
        let file = dir.0.join("plate.dxf");
        std::fs::write(&file, two_layer_dxf()).unwrap();
        let mut w = fresh();
        let (text, lines) = w.dxf_preview(&file, "mm", "").expect("previewed");
        assert_eq!(
            text,
            "layers: CUT (4), HOLES (1)\nread: 4 lines, 1 circles, 0 arcs"
        );
        // four sides and a circle of the segments of the settings
        let ring = w.ui.panels.import_preview_segments as usize;
        assert_eq!(lines.len(), 4 + ring);
        assert_eq!(lines.iter().filter(|l| l.hole).count(), ring);
        let side = f64::from(w.ui.panels.import_preview_size);
        let inside = |p: (f64, f64)| (0.0..=side).contains(&p.0) && (0.0..=side).contains(&p.1);
        assert!(lines.iter().all(|l| inside(l.a) && inside(l.b)));
        let (text, lines) = w.dxf_preview(&file, "mm", "HOLES").unwrap();
        assert!(text.ends_with("left out by layer: 4 entities"), "{text}");
        assert_eq!(lines.len(), ring);
        w.lang = Lang::Es;
        let (text, _) = w.dxf_preview(&file, "mm", "").unwrap();
        assert!(text.starts_with("capas: CUT (4), HOLES (1)"), "{text}");
        // nothing was imported
        assert!(w.sketch_names().is_empty() && !w.dirty && !w.can_undo());
        // a refusal is in the status bar and gives nothing
        assert!(w.dxf_preview(&file, "furlong", "").is_none());
        assert!(w
            .dxf_preview(&dir.0.join("missing.dxf"), "mm", "")
            .is_none());
        std::fs::write(dir.0.join("bad.dxf"), "this is not a drawing\n").unwrap();
        assert!(w.dxf_preview(&dir.0.join("bad.dxf"), "mm", "").is_none());
        assert!(w.dxf_preview(&file, "mm", "missing").is_none());
    }

    /// A window with one tube of the library placed at the origin (40 x 20 mm across, 300 mm long
    /// along z) and a pattern draft for it.
    fn pattern_window() -> (Window, crate::panels::PartPatternDraft) {
        let mut w = with_library();
        choose_part(&mut w, "tube-40x20");
        w.add_step(NewStep::Part);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        let draft = w.part_pattern_draft_new();
        (w, draft)
    }

    #[test]
    fn the_prefilled_step_of_a_pattern_stays_in_millimetres_in_a_project_in_inches() {
        let (mut w, _) = pattern_window();
        // wider than the tube, so that the copy does not share its place
        w.ui.new_step.pattern_step = mm_len(100);
        assert!(w.set_project_units(Some(crate::project::ProjectUnits {
            unit: crate::units::Unit::Inch,
            decimals: 3,
        })));
        let mut draft = w.part_pattern_draft_new();
        draft.count = "2".into();
        assert!(w.add_part_pattern(&draft), "{:?}", w.status);
        assert_eq!(part_of(&w, 1).at[0], mm_len(100));
    }

    #[test]
    fn the_prefilled_values_of_a_mate_stay_in_millimetres_in_a_project_in_inches() {
        let (mut w, _) = pattern_window();
        w.ui.new_step.mate_distance = mm_len(10);
        w.ui.new_step.mate_plane = mm_len(25);
        assert!(w.set_project_units(Some(crate::project::ProjectUnits {
            unit: crate::units::Unit::Inch,
            decimals: 3,
        })));
        let draft = w.mate_draft_new();
        assert_eq!(w.parse_text(&draft.distance).unwrap(), mm_len(10));
        assert_eq!(w.parse_text(&draft.plane).unwrap(), mm_len(25));
    }

    #[test]
    fn a_pattern_of_a_part_adds_a_step_for_each_copy_in_one_entry_of_the_history() {
        let (mut w, mut draft) = pattern_window();
        assert_eq!(draft.kind, "linear");
        assert_eq!(
            (draft.count.as_str(), draft.step[0].as_str()),
            ("4", "10 mm")
        );
        draft.step[0] = "100".into();
        draft.count = "3".into();
        let before = w.mech.steps.len();
        assert!(w.add_part_pattern(&draft), "{:?}", w.status);
        assert_eq!(w.mech.steps.len(), before + 2);
        assert_eq!(w.enclosure().parts().len(), 3);
        // the copies are named after the part and stand 100 mm apart along x
        assert_eq!(w.mech.steps[1].name, "Part 1 2");
        assert_eq!(part_of(&w, 1).at, [mm_len(100), mm_len(0), mm_len(0)]);
        assert_eq!(part_of(&w, 2).at, [mm_len(200), mm_len(0), mm_len(0)]);
        assert_eq!(part_of(&w, 2).part, part_of(&w, 0).part);
        assert_eq!(w.selection, Selection::Part(1));
        assert!(w.dirty);
        assert_eq!(w.status.text(Lang::En), "Pattern of Part 1: 2 copies added");
        // one undo takes both copies away, one redo brings them back
        w.undo();
        assert_eq!(w.mech.steps.len(), before);
        assert_eq!(w.enclosure().parts().len(), 1);
        w.redo();
        assert_eq!(w.enclosure().parts().len(), 3);
        // the ids of the copies are all different
        let ids: std::collections::BTreeSet<_> = w.enclosure().parts().keys().collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn a_pattern_that_the_model_refuses_adds_nothing() {
        let (mut w, mut draft) = pattern_window();
        // 20 mm apart while the tube is 40 mm wide: the copies would share volume
        draft.step[0] = "20".into();
        draft.count = "3".into();
        let before = w.mech.clone();
        assert!(!w.add_part_pattern(&draft));
        assert!(w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.mech, before);
        assert!(!w.can_redo());
        // so does a count above the limit of the settings, a step of nothing and a bad value
        w.settings.design.part_pattern_max = 3;
        draft.step[0] = "100".into();
        draft.count = "4".into();
        assert!(!w.add_part_pattern(&draft));
        assert!(w.status.text(Lang::En).contains("more than the 3"));
        draft.count = "3".into();
        draft.step[0] = "0".into();
        assert!(!w.add_part_pattern(&draft));
        draft.step[0] = "far".into();
        assert!(!w.add_part_pattern(&draft));
        draft.step[0] = "100".into();
        draft.count = "many".into();
        assert!(!w.add_part_pattern(&draft));
        draft.count = "3".into();
        draft.kind = "spiral".into();
        assert!(!w.add_part_pattern(&draft));
        assert_eq!(w.mech, before);
        // and a project that was opened read-only is not changed
        draft.kind = "linear".into();
        w.read_only = true;
        assert!(!w.add_part_pattern(&draft));
        assert_eq!(w.mech, before);
    }

    #[test]
    fn a_grid_and_a_circle_of_parts_follow_their_layouts() {
        let (mut w, mut draft) = pattern_window();
        draft.kind = "grid".into();
        draft.count = "2".into();
        draft.rows = "2".into();
        draft.step = ["100".into(), "60".into(), "0".into()];
        let copies = w.part_pattern_copies(&draft).unwrap();
        let at: Vec<[Length; 3]> = copies.iter().map(|c| c.at).collect();
        assert_eq!(
            at,
            vec![
                [mm_len(100), mm_len(0), mm_len(0)],
                [mm_len(0), mm_len(60), mm_len(0)],
                [mm_len(100), mm_len(60), mm_len(0)]
            ]
        );
        assert!(w.add_part_pattern(&draft), "{:?}", w.status);
        assert_eq!(w.enclosure().parts().len(), 4);
        // a circle of four positions about a centre 150 mm from the origin along x
        let (mut c, mut draft) = pattern_window();
        draft.kind = "circular".into();
        draft.count = "4".into();
        draft.center = ["150".into(), "0".into()];
        draft.angle = "90".into();
        let at: Vec<[Length; 3]> = c
            .part_pattern_copies(&draft)
            .unwrap()
            .iter()
            .map(|p| p.at)
            .collect();
        assert_eq!(
            at,
            vec![
                [mm_len(150), mm_len(-150), mm_len(0)],
                [mm_len(300), mm_len(0), mm_len(0)],
                [mm_len(150), mm_len(150), mm_len(0)]
            ]
        );
        assert!(c.add_part_pattern(&draft), "{:?}", c.status);
        assert_eq!(c.enclosure().parts().len(), 4);
    }

    #[test]
    fn the_pattern_panel_lists_the_positions_draws_the_plan_and_tells_what_the_trial_found() {
        let (mut w, mut draft) = pattern_window();
        draft.step[0] = "100".into();
        draft.count = "3".into();
        let text = w.part_pattern_text(&draft);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Pattern of Part 1: 3 positions");
        assert_eq!(lines[1], "1. Part 1 at 0.000 mm, 0.000 mm, 0.000 mm");
        assert_eq!(lines[3], "3. Part 1 3 at 200.000 mm, 0.000 mm, 0.000 mm");
        assert_eq!(
            lines[4],
            "The pattern is accepted and no pair of parts would share volume."
        );
        // the plan has the box of each position, the part itself marked
        let side = 240.0;
        let plan = w.part_pattern_lines(&draft, side);
        assert_eq!(plan.len(), 12);
        assert_eq!(plan.iter().filter(|l| l.hole).count(), 4);
        // only the first lines are listed when there are many positions
        w.ui.panels.part_pattern_shown = 2;
        let text = w.part_pattern_text(&draft);
        assert!(text.contains("... and 1 more"), "{text}");
        assert!(!text.contains("3. Part 1 3"), "{text}");
        // a refusal is told in the language of the window, and the project is as it was
        w.lang = Lang::Es;
        draft.step[0] = "20".into();
        let before = w.mech.clone();
        let text = w.part_pattern_text(&draft);
        assert!(text.contains("El patrón se rechaza"), "{text}");
        draft.count = "1".into();
        assert!(w.part_pattern_text(&draft).contains("El patrón se rechaza"));
        assert!(w.part_pattern_lines(&draft, side).is_empty());
        assert_eq!(w.mech, before);
        // no part, no pattern
        let empty = fresh();
        assert_eq!(
            empty.part_pattern_text(&draft),
            "Place a part in the model first."
        );
        assert!(empty.part_pattern_choices().is_empty());
        assert!(empty.part_pattern_lines(&draft, side).is_empty());
        for l in Lang::ALL {
            assert!(!Msg::PartPatAdded.tr(l).is_empty());
        }
    }

    #[test]
    fn a_pattern_is_broken_into_single_holes_in_one_entry_of_the_history() {
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        assert_eq!(w.selection, Selection::Pattern(0));
        let before = hole_places(&w);
        let solid = w.enclosure().clone();
        w.break_pattern();
        assert!(!problem(&w), "{:?}", w.status);
        // four steps of single holes in the place of the pattern, the same holes in the model
        assert_eq!(w.mech.steps.len(), 4);
        assert!(w
            .mech
            .steps
            .iter()
            .all(|s| matches!(s.op, Operation::AddHole { .. })));
        assert_eq!(w.mech.steps[1].name, "Hole pattern 1 2");
        assert_eq!(hole_places(&w), before);
        assert_eq!(w.mech.tip, 4);
        assert_eq!(w.enclosure().holes(), solid.holes());
        assert_eq!(w.selection, Selection::Hole(0));
        assert_eq!(
            w.status.text(Lang::En),
            "Pattern Hole pattern 1 broken into 4 single items"
        );
        assert!(w.tree().iter().all(|g| g.title != Msg::GroupPatterns));
        // a single hole can be taken away alone now
        w.select(Selection::Hole(1));
        w.remove_step();
        assert_eq!(w.mech.steps.len(), 3);
        w.undo();
        // one undo brings the pattern back
        w.undo();
        assert_eq!(w.mech.steps.len(), 1);
        assert!(matches!(w.mech.steps[0].op, Operation::AddPattern { .. }));
        // a selection that is not a pattern, and a read-only project, change nothing
        w.select(Selection::Body);
        let same = w.mech.clone();
        w.break_pattern();
        assert!(problem(&w));
        assert_eq!(w.mech, same);
        w.select(Selection::Pattern(0));
        w.read_only = true;
        w.break_pattern();
        assert_eq!(w.mech, same);
        // a pattern of posts breaks into posts
        let mut p = fresh();
        p.add_step(NewStep::PostPattern);
        if matches!(p.selection, Selection::Pattern(_)) {
            let posts = p.enclosure().posts().len();
            p.break_pattern();
            assert!(!problem(&p), "{:?}", p.status);
            assert_eq!(p.enclosure().posts().len(), posts);
            assert!(p
                .mech
                .steps
                .iter()
                .all(|s| matches!(s.op, Operation::AddPost { .. })));
        }
    }

    #[test]
    fn the_panel_of_the_import_has_no_report_of_its_own() {
        use crate::panels::{Panel, PanelOptions};
        assert_eq!(
            fresh().panel_text(Panel::ImportDxf, &PanelOptions::default()),
            ""
        );
    }

    #[test]
    fn a_sketch_file_is_imported_into_the_project_and_a_sketch_is_exported_to_one() {
        let dir = Scratch::new("files");
        let file = dir.0.join("plate.phoenixsketch");
        let mut w = fresh();
        w.keep_sketch(plate());
        assert!(w.export_sketch_file("plate", &file), "{:?}", w.status);
        assert!(!w.export_sketch_file("nothing", &file));
        let mut other = fresh();
        assert!(other.import_sketch_file(&file), "{:?}", other.status);
        assert_eq!(other.mech.sketches, w.mech.sketches);
        assert!(other.dirty && other.can_undo());
        // a file that is not a sketch is refused and the project is as it was
        std::fs::write(dir.0.join("bad.phoenixsketch"), "nothing\n").unwrap();
        let mut third = fresh();
        assert!(!third.import_sketch_file(&dir.0.join("bad.phoenixsketch")));
        assert!(third.mech.sketches.is_empty() && !third.dirty);
        assert!(!third.import_sketch_file(&dir.0.join("missing.phoenixsketch")));
    }

    // ---------------------------------------------------------------------------------------------
    // Dragging and measuring
    // ---------------------------------------------------------------------------------------------

    fn pane() -> (f64, f64) {
        (800.0, 600.0)
    }

    /// Where a point of the model is drawn in a view of the example.
    fn drawn(w: &Window, view: ViewKind, p: Point3) -> (f64, f64) {
        w.view_mapping(view, pane()).to_pane(p).0
    }

    /// The position of the post of a step, in millimetres.
    fn post_at(w: &Window, step: usize) -> (f64, f64) {
        match &w.mech.steps[step].op {
            Operation::AddPost { post, .. } => (mm(post.x.get()), mm(post.y.get())),
            other => panic!("not a post: {other:?}"),
        }
    }

    /// The position of the hole of a step, in millimetres.
    fn hole_at(w: &Window, step: usize) -> (f64, f64) {
        match &w.mech.steps[step].op {
            Operation::AddHole { hole, .. } => (mm(hole.u.get()), mm(hole.v.get())),
            other => panic!("not a hole: {other:?}"),
        }
    }

    /// The top centre of the post of a step, as drawn in a view.
    fn post_px(w: &Window, view: ViewKind, step: usize) -> (f64, f64) {
        match &w.mech.steps[step].op {
            Operation::AddPost { post, .. } => {
                drawn(w, view, post_centre(w.enclosure().params(), post))
            }
            other => panic!("not a post: {other:?}"),
        }
    }

    // the steps of the example: 0 and 1 are the holes, 2 the edges, 3 to 6 the posts H1 to H4, 7 the lid

    #[test]
    fn a_post_dragged_in_the_plan_lands_on_the_grid_and_is_one_entry_of_the_history() {
        let mut w = example();
        assert_eq!(post_at(&w, 3), (25.0, 15.0));
        let start = post_px(&w, ViewKind::Plan, 3);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        assert!(w.dragging());
        assert_eq!(w.selection, Selection::Post(3));
        // the pointer goes to 30.3 and 19.8 mm from the inner corner: the floor is at 2 mm
        // and so are the walls, so the point of the model is (32.3, 21.8)
        let to = drawn(&w, ViewKind::Plan, [32.3, 21.8, 2.0]);
        w.drag_move(pane(), to);
        // on the grid of 0.5 mm: 30.3 goes up to 30.5 and 19.8 up to 20
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
        assert_eq!(
            w.status,
            Status::Done(
                Msg::DragDone,
                vec![
                    "post H1".to_string(),
                    "30.500 mm".to_string(),
                    "20.000 mm".to_string()
                ]
            )
        );
        // nothing is in the history while the pointer is down
        assert!(!w.can_undo());
        assert!(w.states().iter().all(|s| *s == StepState::Valid));
        w.drag_end();
        assert!(!w.dragging());
        assert!(w.dirty);
        assert_eq!(w.undo_names(), ["Move post H1"]);
        w.undo();
        assert_eq!(post_at(&w, 3), (25.0, 15.0));
        w.redo();
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
    }

    #[test]
    fn without_the_grid_a_drag_is_exact_to_the_nanometre() {
        let mut w = example();
        w.snap_to_grid = false;
        let start = post_px(&w, ViewKind::Plan, 3);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [32.3, 21.8, 2.0]));
        match &w.mech.steps[3].op {
            Operation::AddPost { post, .. } => {
                assert_eq!(post.x.get(), 30_300_000);
                assert_eq!(post.y.get(), 19_800_000);
            }
            other => panic!("{other:?}"),
        }
        w.drag_end();
    }

    #[test]
    fn a_post_keeps_its_place_under_the_pointer_when_it_is_picked_off_centre() {
        let mut w = example();
        w.snap_to_grid = false;
        // picked 1 mm to the right and half a millimetre up of the centre of the post (27, 17)
        let start = drawn(&w, ViewKind::Plan, [28.0, 17.5, 2.0]);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        // the pointer goes 10 mm to the right and 5 mm up: so does the post
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [38.0, 22.5, 2.0]));
        let (x, y) = post_at(&w, 3);
        assert!(
            (x - 35.0).abs() < 1e-6 && (y - 20.0).abs() < 1e-6,
            "{x} {y}"
        );
        w.drag_end();
    }

    #[test]
    fn a_position_the_model_refuses_is_told_and_the_post_stays_where_it_was_accepted() {
        let mut w = example();
        let start = post_px(&w, ViewKind::Plan, 3);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [32.3, 21.8, 2.0]));
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
        // on top of the post H2 (at 75, 15 from the inner corner)
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [77.0, 17.0, 2.0]));
        assert!(w.status.is_problem(), "{:?}", w.status);
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-028"));
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
        // outside the walls
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [-20.0, 17.0, 2.0]));
        assert!(w.status.is_problem(), "{:?}", w.status);
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
        assert!(w.states().iter().all(|s| *s == StepState::Valid));
        w.drag_end();
        assert_eq!(w.undo_names(), ["Move post H1"]);
    }

    #[test]
    fn a_drag_that_is_cancelled_or_never_moved_leaves_nothing_behind() {
        let mut w = example();
        let start = post_px(&w, ViewKind::Plan, 3);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [32.3, 21.8, 2.0]));
        assert!(w.dirty);
        w.drag_cancel();
        assert!(!w.dragging() && !w.dirty && !w.can_undo());
        assert_eq!(post_at(&w, 3), (25.0, 15.0));
        assert_eq!(w.status, Status::Done(Msg::DragCancelled, Vec::new()));
        // a press and a release without a move
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_end();
        assert!(!w.dirty && !w.can_undo());
        // undo is not taken while the pointer is down
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_move(pane(), drawn(&w, ViewKind::Plan, [32.3, 21.8, 2.0]));
        w.undo();
        assert_eq!(post_at(&w, 3), (30.5, 20.0));
        w.drag_end();
    }

    #[test]
    fn a_hole_is_dragged_over_its_face_in_the_3d_view_but_not_in_the_plan() {
        let mut w = example();
        assert_eq!(hole_at(&w, 0), (30.0, 17.0));
        // the front face is seen edge on from above: the status bar says so
        let in_plan = drawn(&w, ViewKind::Plan, [30.0, 0.0, 17.0]);
        assert!(!w.drag_begin(ViewKind::Plan, pane(), in_plan));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-039"));
        // in the 3D view u runs along the length and v up: (40.3, 17.2) lands on (40.5, 17)
        let start = drawn(&w, ViewKind::Iso, [30.0, 0.0, 17.0]);
        assert!(w.drag_begin(ViewKind::Iso, pane(), start));
        assert_eq!(w.selection, Selection::Hole(0));
        w.drag_move(pane(), drawn(&w, ViewKind::Iso, [40.3, 0.0, 17.2]));
        assert_eq!(hole_at(&w, 0), (40.5, 17.0));
        w.drag_end();
        assert_eq!(w.undo_names(), ["Move usb"]);
    }

    #[test]
    fn nothing_is_dragged_when_the_project_is_read_only_or_a_tool_of_measurement_is_on() {
        let mut w = example();
        let start = post_px(&w, ViewKind::Plan, 3);
        // far from every hole and post
        assert!(!w.drag_begin(ViewKind::Plan, pane(), (5.0, 5.0)));
        w.read_only = true;
        assert!(!w.drag_begin(ViewKind::Plan, pane(), start));
        w.read_only = false;
        w.set_measure_tool(MeasureTool::Distance);
        assert!(!w.drag_begin(ViewKind::Plan, pane(), start));
        w.set_measure_tool(MeasureTool::Off);
        assert!(w.drag_begin(ViewKind::Plan, pane(), start));
        w.drag_cancel();
    }

    #[test]
    fn the_distance_between_two_holes_is_read_in_the_unit_of_the_measurements() {
        let mut w = example();
        assert!(!w.measure_click(ViewKind::Plan, pane(), (0.0, 0.0)));
        w.set_measure_tool(MeasureTool::Distance);
        assert_eq!(w.status, Status::Done(Msg::MeasurePickFirst, Vec::new()));
        // the hole usb is at (30, 0, 17) and the hole vent, on the back, at (52, 64, 17)
        let usb = drawn(&w, ViewKind::Plan, [30.0, 0.0, 17.0]);
        let vent = drawn(&w, ViewKind::Plan, [52.0, 64.0, 17.0]);
        assert!(w.measure_click(ViewKind::Plan, pane(), usb));
        assert_eq!(w.picked(), 1);
        assert_eq!(
            w.status,
            Status::Done(Msg::MeasurePickNext, vec!["2".to_string(), "2".to_string()])
        );
        assert!(w.measure_click(ViewKind::Plan, pane(), vent));
        assert_eq!(w.picked(), 0);
        let reading = w.measurements()[0].clone();
        // sqrt(22^2 + 64^2 + 0^2) = sqrt(4580)
        assert!((reading.value - 4580f64.sqrt()).abs() < 1e-9);
        assert_eq!(w.value_text(&reading), "67.676 mm");
        assert_eq!(
            w.reading_text(&reading),
            "Distance from hole usb to hole vent: 67.676 mm (x 22.000 mm, y 64.000 mm, z 0.000 mm)"
        );
        assert_eq!(
            w.status,
            Status::Done(Msg::Measured, vec!["67.676 mm".to_string()])
        );
        // the line and a cross at each end are drawn: 1 line and 6 lines of crosses
        let marks = w
            .lines(ViewKind::Plan, pane())
            .iter()
            .filter(|l| l.kind == Kind::Measure)
            .count();
        assert_eq!(marks, 7);
        // in inches, with four decimals: 67.6757 mm is 2.6644 in
        w.ui.measure.unit = Some(crate::units::Unit::Inch);
        w.ui.measure.decimals = 4;
        assert_eq!(w.value_text(&reading), "2.6644 in");
    }

    #[test]
    fn the_angle_at_a_post_is_read_between_the_lines_to_two_others() {
        let mut w = example();
        w.set_measure_tool(MeasureTool::Angle);
        // the posts H2, H1 and H3 at (77, 17), (27, 17) and (27, 47), 8 mm up: the lines to
        // the other two run along x and along y from H1, a right angle
        for p in [[77.0, 17.0, 8.0], [27.0, 17.0, 8.0], [27.0, 47.0, 8.0]] {
            let px = drawn(&w, ViewKind::Plan, p);
            assert!(w.measure_click(ViewKind::Plan, pane(), px));
        }
        let reading = w.measurements()[0].clone();
        assert!((reading.value - 90.0).abs() < 1e-9);
        assert_eq!(
            w.reading_text(&reading),
            "Angle at post post H1 between post post H2 and post post H3: 90.00\u{b0}"
        );
    }

    #[test]
    fn the_angle_between_two_edges_is_read_when_the_first_pick_is_an_edge() {
        let mut w = example();
        w.set_measure_tool(MeasureTool::Angle);
        // the middle of the front edge of the outer box and of its left edge
        for p in [[52.0, 0.0, 0.0], [0.0, 32.0, 0.0]] {
            let px = drawn(&w, ViewKind::Plan, p);
            assert!(w.measure_click(ViewKind::Plan, pane(), px));
        }
        let reading = w.measurements()[0].clone();
        assert!((reading.value - 90.0).abs() < 1e-9);
        assert_eq!(
            w.reading_text(&reading),
            "Angle between outer edge (0.000 mm, 0.000 mm, 0.000 mm) to (104.000 mm, 0.000 mm, 0.000 mm) and outer edge (0.000 mm, 0.000 mm, 0.000 mm) to (0.000 mm, 64.000 mm, 0.000 mm): 90.00\u{b0}"
        );
    }

    #[test]
    fn the_readings_kept_are_the_newest_and_can_be_cleared() {
        let mut w = example();
        w.ui.measure.keep = 2;
        w.set_measure_tool(MeasureTool::Distance);
        let usb = drawn(&w, ViewKind::Plan, [30.0, 0.0, 17.0]);
        let vent = drawn(&w, ViewKind::Plan, [52.0, 64.0, 17.0]);
        let h1 = post_px(&w, ViewKind::Plan, 3);
        for (a, b) in [(usb, vent), (usb, h1), (vent, h1)] {
            w.measure_click(ViewKind::Plan, pane(), a);
            w.measure_click(ViewKind::Plan, pane(), b);
        }
        assert_eq!(w.measurements().len(), 2);
        // the first one kept is usb to the post H1: (27, 17, 8) from (30, 0, 17) is 3, 17, -9
        let first = &w.measurements()[0];
        assert_eq!(first.delta, [-3.0, 17.0, -9.0]);
        w.remove_measurement(0);
        assert_eq!(w.measurements().len(), 1);
        w.measure_click(ViewKind::Plan, pane(), usb);
        assert_eq!(w.picked(), 1);
        w.clear_measurements();
        assert!(w.measurements().is_empty() && w.picked() == 0);
        // a click on nothing picks nothing
        assert!(w.measure_click(ViewKind::Plan, pane(), (1.0, 1.0)));
        assert_eq!(w.picked(), 0);
        w.set_measure_tool(MeasureTool::Off);
        assert!(!w.measure_click(ViewKind::Plan, pane(), usb));
    }

    // -----------------------------------------------------------------------------------------
    // The fit report and the export
    // -----------------------------------------------------------------------------------------

    /// A window on a copy of the example in a fresh folder, the copy being named `name`.
    fn example_copy(dir: &Scratch, name: &str) -> (Window, PathBuf) {
        let copy = dir.0.join(name);
        std::fs::copy(example_path(), &copy).unwrap();
        let mut w = fresh();
        assert!(w.open(&copy), "{:?}", w.status);
        (w, copy)
    }

    #[test]
    fn the_report_of_a_new_project_is_its_measures_and_its_fit() {
        let mut w = fresh();
        // 70 and 41 characters, joined by a line break
        assert_eq!(
            w.report_text(),
            "Outside 104 x 64 x 35 mm - inside 100 x 60 x 30 mm - material 53.0 cm3\n\
             It fits, with 9.6 / 9.6 / 9.6 mm to spare"
        );
        assert_eq!(w.report_text().len(), 112);
        w.lang = Lang::Es;
        assert_eq!(
            w.report_text(),
            "Exterior 104 x 64 x 35 mm - interior 100 x 60 x 30 mm - material 53.0 cm3\n\
             Cabe, con 9.6 / 9.6 / 9.6 mm de sobra"
        );
        assert_eq!(w.report_text().len(), 111);
    }

    #[test]
    fn the_report_has_a_line_for_each_step_with_its_state() {
        let mut w = example();
        let text = w.report_text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2 + 8, "{text}");
        assert_eq!(lines[1], "It fits, with 39.6 / 19.6 / 23 mm to spare");
        assert_eq!(lines[2], "  1  usb port  valid");
        assert_eq!(lines[9], "  8  lid  valid");
        // a suppressed step says so, and nothing else in the report changes its place
        w.select(Selection::Hole(0));
        w.toggle_suppressed();
        let text = w.report_text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 10, "{text}");
        assert_eq!(lines[2], "  1  usb port  suppressed");
        assert_eq!(lines[3], "  2  vent  valid");
    }

    #[test]
    fn the_report_is_made_of_the_measures_the_fit_and_the_steps() {
        // the check command prints exactly this text
        let w = example();
        let text = w.report_text();
        assert!(text.starts_with(&w.measures_text()));
        assert!(text.contains(&w.fit_text()));
        assert_eq!(text.lines().count(), 2 + w.mech.steps.len());
    }

    #[test]
    fn the_export_starts_as_the_settings_say() {
        let w = fresh();
        assert_eq!(w.export_format, Format::Script);
        assert!(!w.export_overwrite);
        let ui =
            UiSettings::with_user_config("[export]\nformat = report\noverwrite = 1\n").unwrap();
        let w = Window::new(Lang::En, Settings::defaults(), ui).unwrap();
        assert_eq!(w.export_format, Format::Report);
        assert!(w.export_overwrite);
    }

    #[test]
    fn the_names_suggested_follow_the_project() {
        let dir = Scratch::new("names");
        let (w, _) = example_copy(&dir, "mybox.phoenixproj");
        assert_eq!(w.export_name(Format::Script), "mybox.scad");
        assert_eq!(w.export_name(Format::Step), "mybox.step");
        assert_eq!(w.export_name(Format::Report), "mybox.txt");
        assert_eq!(fresh().export_name(Format::Step), "box.step");
    }

    #[test]
    fn the_solid_and_the_drawings_are_written_from_the_window_and_named_after_the_project() {
        let dir = Scratch::new("solid");
        let (mut w, _) = example_copy(&dir, "mybox.phoenixproj");
        assert_eq!(w.export_name(Format::Stl), "mybox.stl");
        assert_eq!(w.export_name(Format::DxfFront), "mybox.dxf");
        assert_eq!(w.export_name(Format::SvgSide), "mybox.svg");
        let stl = dir.0.join("mybox.stl");
        assert!(w.export_to(Format::Stl, &stl, false), "{:?}", w.status);
        let bytes = std::fs::read(&stl).unwrap();
        let triangles = crate::mesh::read_stl(&bytes).unwrap();
        assert_eq!(bytes.len(), 84 + 50 * triangles.len());
        assert_eq!(
            w.status,
            Status::Done(
                Msg::Exported,
                vec!["mybox.stl".into(), bytes.len().to_string()]
            )
        );
        // the same file is not written twice without the order
        assert!(!w.export_to(Format::Stl, &stl, false));
        assert!(w.status.text(Lang::En).starts_with("PHOENIX-CAD-040"));
        // a binary file is not text
        let err = w.export_text(Format::Stl).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-041");
        assert_eq!(w.export_bytes(Format::Stl).unwrap(), bytes);
        for (format, name, needle) in [
            (Format::DxfTop, "plan.dxf", "CONTORNO"),
            (Format::SvgFront, "front.svg", "<svg "),
        ] {
            let target = dir.0.join(name);
            assert!(w.export_to(format, &target, false), "{:?}", w.status);
            assert!(std::fs::read_to_string(&target).unwrap().contains(needle));
        }
        // the project is not touched by an export
        assert!(!w.dirty && !w.can_undo());
    }

    #[test]
    fn a_solid_that_cannot_be_made_is_refused_in_the_status_bar_and_nothing_is_written() {
        let dir = Scratch::new("refused");
        let mut w = fresh();
        // the plate of the example covers the holes of the screws of its lid
        let plate = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/plate.phoenixproj"
        ));
        assert!(w.open(&plate), "{:?}", w.status);
        let target = dir.0.join("box.stl");
        assert!(!w.export_to(Format::Stl, &target, false));
        assert!(w.status.text(Lang::En).starts_with("PHOENIX-CAD-048"));
        assert!(!target.exists());
    }

    #[test]
    fn the_script_is_written_and_the_status_says_how_many_bytes() {
        let dir = Scratch::new("script");
        let mut w = fresh();
        let target = dir.0.join("box.scad");
        assert!(
            w.export_to(Format::Script, &target, false),
            "{:?}",
            w.status
        );
        let text = std::fs::read_to_string(&target).unwrap();
        assert_eq!(text, crate::scad::to_scad(w.enclosure()));
        assert_eq!(
            w.status,
            Status::Done(
                Msg::Exported,
                vec!["box.scad".into(), text.len().to_string()]
            )
        );
        assert!(w.status.text(Lang::En).starts_with("Exported box.scad ("));
        // the project is not touched by an export
        assert!(!w.dirty && !w.can_undo());
    }

    #[test]
    fn the_report_is_written_in_the_language_of_the_window() {
        let dir = Scratch::new("report");
        let mut w = fresh();
        let target = dir.0.join("fit.txt");
        assert!(w.export_to(Format::Report, &target, false));
        // 112 bytes in English: 70 + 1 + 41
        assert_eq!(std::fs::read(&target).unwrap().len(), 112);
        w.lang = Lang::Es;
        assert!(w.export_to(Format::Report, &target, true));
        let spanish = std::fs::read_to_string(&target).unwrap();
        assert_eq!(spanish.len(), 111);
        assert!(
            spanish.starts_with("Exterior 104 x 64 x 35 mm"),
            "{spanish}"
        );
        assert_eq!(spanish, w.report_text());
    }

    /// The solids of a STEP text read back, each checked to be closed.
    fn step_solids(text: &str) -> usize {
        let limits = crate::step_import::StepLimits::from_settings(
            &crate::config::Settings::defaults().mesh,
        );
        let bodies = crate::step_import::read_step(text, &limits).unwrap();
        for body in &bodies {
            body.mesh.check_closed().unwrap();
        }
        bodies.len()
    }

    #[test]
    fn a_new_box_is_written_as_a_step_file() {
        let dir = Scratch::new("step");
        let mut w = fresh();
        let target = dir.0.join("box.step");
        assert!(w.export_to(Format::Step, &target, false), "{:?}", w.status);
        let text = std::fs::read_to_string(&target).unwrap();
        assert!(text.starts_with("ISO-10303-21;"), "{text}");
        assert_eq!(text, crate::step::to_step(w.enclosure()));
    }

    #[test]
    fn a_shape_the_step_file_does_not_draw_gives_the_code_022_and_writes_nothing() {
        let dir = Scratch::new("shape");
        // the STEP file does not draw a treated edge around the lid
        let mut w = fresh();
        w.add_step(NewStep::Edging);
        let kind = field(&w, Key::EdgeKind(1));
        w.choose(kind, "chamfer");
        let target = dir.0.join("box.step");
        assert!(!w.export_to(Format::Step, &target, true));
        assert!(!target.exists());
        assert!(w.status.is_problem());
        let text = w.status.text(Lang::En);
        assert!(
            text.starts_with("PHOENIX-CAD-022 Shape not drawn by this export"),
            "{text}"
        );
        // the script of the same model is written
        assert!(w.export_to(Format::Script, &dir.0.join("box.scad"), false));
    }

    #[test]
    fn a_file_that_exists_is_kept_until_the_box_to_write_over_it_is_ticked() {
        let dir = Scratch::new("exists");
        let mut w = fresh();
        let target = dir.0.join("fit.txt");
        std::fs::write(&target, "mine").unwrap();
        assert!(!w.export_to(Format::Report, &target, false));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine");
        let text = w.status.text(Lang::En);
        assert!(
            text.starts_with("PHOENIX-CAD-040 File exists and was not written over (fit.txt)"),
            "{text}"
        );
        let text = w.status.text(Lang::Pt);
        assert!(
            text.starts_with("PHOENIX-CAD-040 O ficheiro existe e não foi substituído"),
            "{text}"
        );
        assert!(w.export_to(Format::Report, &target, true));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), w.report_text());
    }

    #[test]
    fn the_project_that_is_open_is_never_written_over() {
        let dir = Scratch::new("project");
        // a project opened from a file with an ordinary name
        let (mut w, copy) = example_copy(&dir, "keep.dat");
        let before = std::fs::read(&copy).unwrap();
        assert!(!w.export_to(Format::Script, &copy, true));
        assert_eq!(std::fs::read(&copy).unwrap(), before);
        let text = w.status.text(Lang::En);
        assert!(
            text.starts_with("PHOENIX-CAD-041 Export not possible"),
            "{text}"
        );
        assert!(text.contains("the project that is open"), "{text}");
        // and a name that ends in the extension of a project is refused too
        let other = dir.0.join("other.phoenixproj");
        assert!(!w.export_to(Format::Script, &other, true));
        assert!(!other.exists());
        assert!(!w.dirty);
    }

    #[test]
    fn a_text_larger_than_the_setting_is_refused_with_the_code_041() {
        let dir = Scratch::new("large");
        let ui = UiSettings::with_user_config("[export]\nmax_kib = 1\n").unwrap();
        let mut w = Window::new(Lang::En, Settings::defaults(), ui).unwrap();
        // the report is 112 bytes and fits in 1 KiB
        assert!(w.export_to(Format::Report, &dir.0.join("fit.txt"), false));
        // the script of the example is larger than 1024 bytes
        assert!(w.open(&example_path()));
        let big = crate::scad::to_scad(w.enclosure()).len();
        assert!(big > 1024, "{big}");
        assert!(!w.export_to(Format::Script, &dir.0.join("big.scad"), false));
        assert!(!dir.0.join("big.scad").exists());
        let text = w.status.text(Lang::En);
        assert!(
            text.contains("PHOENIX-CAD-041") && text.contains(&format!("{big} bytes")),
            "{text}"
        );
    }

    #[test]
    fn the_report_is_marked_as_copied() {
        let mut w = fresh();
        w.report_copied();
        assert_eq!(w.status.text(Lang::En), "Report copied to the clipboard");
        assert!(!w.status.is_problem());
    }

    fn pattern_of(w: &Window, index: usize) -> PatternOp {
        match &w.mech.steps[index].op {
            Operation::AddPattern { pattern, .. } => pattern.clone(),
            other => panic!("not a pattern: {other:?}"),
        }
    }

    /// The positions of the holes of the enclosure, in millimetres, in the order of their names.
    fn hole_places(w: &Window) -> Vec<(String, f64, f64)> {
        let mut out: Vec<(String, f64, f64)> = w
            .enclosure()
            .holes()
            .values()
            .map(|h| {
                (
                    h.name.clone(),
                    h.u.get() as f64 / 1e6,
                    h.v.get() as f64 / 1e6,
                )
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn a_pattern_of_holes_is_added_from_the_settings_and_shows_in_its_own_group_of_the_tree() {
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.mech.steps.len(), 1);
        assert_eq!(w.selection, Selection::Pattern(0));
        assert_eq!(w.mech.steps[0].name, "Hole pattern 1");
        // four holes on the front face from (14, 15) mm, 10 mm apart
        assert_eq!(
            hole_places(&w),
            vec![
                ("Hole pattern 1 1".to_string(), 14.0, 15.0),
                ("Hole pattern 1 2".to_string(), 24.0, 15.0),
                ("Hole pattern 1 3".to_string(), 34.0, 15.0),
                ("Hole pattern 1 4".to_string(), 44.0, 15.0),
            ]
        );
        let groups = w.tree();
        let group = groups
            .iter()
            .find(|g| g.title == Msg::GroupPatterns)
            .unwrap();
        assert_eq!(group.items.len(), 1);
        assert_eq!(group.items[0].label, "Hole pattern 1");
        assert_eq!(group.items[0].selection, Selection::Pattern(0));
        // no group of single holes: the positions are not steps
        assert!(groups.iter().all(|g| g.title != Msg::GroupHoles));
        // the fields: name, face, u, v, diameter, layout, count and the two steps of a line
        let keys: Vec<Key> = w.fields.iter().map(|f| f.key).collect();
        assert_eq!(
            keys,
            vec![
                Key::Name,
                Key::Face,
                Key::U,
                Key::V,
                Key::Diameter,
                Key::PatternLayout,
                Key::PatternCount,
                Key::StepU,
                Key::StepV
            ]
        );
        assert_eq!(w.fields[field(&w, Key::PatternCount)].text, "4");
        assert_eq!(w.fields[field(&w, Key::StepU)].text, "10.000 mm");
        // the whole pattern is the selection that is drawn in its colour
        let id = match &w.mech.steps[0].op {
            Operation::AddPattern { id, .. } => *id,
            _ => unreachable!(),
        };
        assert_eq!(w.highlight(), Highlight::Pattern(id));
    }

    #[test]
    fn editing_a_pattern_builds_all_its_positions_again_and_a_refusal_changes_nothing() {
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        set(&mut w, Key::PatternCount, "6");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.enclosure().holes().len(), 6);
        // the seed moves and the whole row follows: from 20 to 70 mm
        set(&mut w, Key::U, "20 mm");
        let places = hole_places(&w);
        assert_eq!((places[0].1, places[5].1), (20.0, 70.0));
        // 5 mm apart leaves 6 - 5 = -1 mm of web between holes of 6 mm: refused, and nothing moved
        let before = w.mech.clone();
        set(&mut w, Key::StepU, "5 mm");
        assert!(problem(&w));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-004"));
        assert_eq!(w.mech, before);
        // 8 mm apart leaves exactly the least web of 2 mm
        set(&mut w, Key::StepU, "8 mm");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(hole_places(&w)[5].1, 60.0);
        // one position is not a pattern, and a count that is not a number is refused
        for text in ["1", "0", "-3", "many", "99999999999"] {
            let before = w.mech.clone();
            set(&mut w, Key::PatternCount, text);
            assert!(problem(&w), "{text}");
            assert_eq!(w.mech, before, "{text}");
        }
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-007"));
        set(&mut w, Key::PatternCount, "1");
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-042"));
        // the face changes for every position
        set(&mut w, Key::Face, "top");
        assert!(w.enclosure().holes().values().all(|h| h.face == Face::Top));
        // more than the settings allow is refused with the same code
        let mut small = Settings::defaults();
        small.design.pattern_max = 6;
        let mut limited = Window::new(Lang::En, small, UiSettings::defaults()).unwrap();
        limited.add_step(NewStep::HolePattern);
        set(&mut limited, Key::PatternCount, "6");
        assert!(!problem(&limited), "{:?}", limited.status);
        set(&mut limited, Key::PatternCount, "7");
        assert!(problem(&limited));
        assert!(limited.status.text(Lang::En).contains("PHOENIX-CAD-042"));
        assert_eq!(limited.enclosure().holes().len(), 6);
    }

    #[test]
    fn a_line_becomes_a_circle_of_exact_positions_and_back() {
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        set(&mut w, Key::U, "20 mm");
        // the circle of the settings: centre 5 mm from the seed along both axes, 90 degrees
        set(&mut w, Key::PatternLayout, "circular");
        assert!(!problem(&w), "{:?}", w.status);
        let keys: Vec<Key> = w.fields.iter().map(|f| f.key).collect();
        assert_eq!(
            &keys[5..],
            &[
                Key::PatternLayout,
                Key::PatternCount,
                Key::CenterU,
                Key::CenterV,
                Key::StepAngle
            ]
        );
        assert_eq!(w.fields[field(&w, Key::CenterU)].text, "25.000 mm");
        assert_eq!(w.fields[field(&w, Key::StepAngle)].text, "90");
        let places: Vec<(f64, f64)> = hole_places(&w).iter().map(|p| (p.1, p.2)).collect();
        assert_eq!(
            places,
            vec![(20.0, 15.0), (30.0, 15.0), (30.0, 25.0), (20.0, 25.0)]
        );
        // 45 degrees puts the holes 5.4 mm apart: refused
        let before = w.mech.clone();
        set(&mut w, Key::StepAngle, "45");
        assert!(problem(&w));
        assert_eq!(w.mech, before);
        // an angle that is not an angle is refused, and so is a field of the other layout
        set(&mut w, Key::StepAngle, "round");
        assert!(problem(&w));
        assert_eq!(w.mech, before);
        // the angle can be a fraction of a degree: 360 / 4 = 90 written as 360/4
        set(&mut w, Key::StepAngle, "360/4");
        assert_eq!(w.mech, before);
        set(&mut w, Key::PatternLayout, "linear");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.fields[field(&w, Key::StepU)].text, "10.000 mm");
        assert_eq!(w.fields[field(&w, Key::StepV)].text, "0.000 mm");
        let one = pattern_of(&w, 0);
        assert!(matches!(one.layout, Layout::Linear { .. }));
        // and a layout that is neither is not one
        set(&mut w, Key::PatternLayout, "spiral");
        assert!(problem(&w));
    }

    #[test]
    fn a_pattern_goes_back_with_undo_and_a_removal_takes_every_position() {
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        w.add_step(NewStep::PostPattern);
        assert_eq!(w.selection, Selection::Pattern(1));
        assert_eq!(w.enclosure().holes().len(), 4);
        assert_eq!(w.enclosure().posts().len(), 4);
        let names: Vec<String> = w
            .enclosure()
            .posts()
            .values()
            .map(|p| p.name.clone())
            .collect();
        assert!(names.contains(&"Post pattern 1 4".to_string()), "{names:?}");
        // editing a post pattern: a different pillar and a longer row
        set(&mut w, Key::PostOuter, "9 mm");
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::PatternCount, "5");
        assert_eq!(w.enclosure().posts().len(), 5);
        w.undo();
        assert_eq!(w.enclosure().posts().len(), 4);
        w.redo();
        assert_eq!(w.enclosure().posts().len(), 5);
        // removing the selected pattern takes its five posts and leaves the holes
        w.remove_step();
        assert!(!problem(&w), "{:?}", w.status);
        assert!(w.enclosure().posts().is_empty());
        assert_eq!(w.enclosure().holes().len(), 4);
        assert_eq!(w.mech.steps.len(), 1);
        w.undo();
        assert_eq!(w.enclosure().posts().len(), 5);
        // a second pattern of holes is named after the first
        w.add_step(NewStep::HolePattern);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.mech.steps[2].name, "Hole pattern 2");
        // the new pattern moved along by the pitch until nothing was in the way: 14, 26, 38 and 50
        // are within the web of a hole of the first one (14, 24, 34 and 44), 62 is not
        assert_eq!(pattern_of(&w, 2).seed_position().0, mm_len(62));
        assert_eq!(w.enclosure().holes().len(), 8);
    }

    #[test]
    fn a_single_hole_added_after_a_pattern_does_not_take_an_id_of_a_position() {
        let mut w = fresh();
        w.add_step(NewStep::PostPattern);
        let before: Vec<Id> = w.enclosure().posts().keys().copied().collect();
        // the row of the first four posts is at 10, 20, 30 and 40 mm: the next places that fit are
        // 58, 70 and 82 mm
        for _ in 0..3 {
            w.add_step(NewStep::Post);
        }
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.enclosure().posts().len(), before.len() + 3);
        for id in &before {
            assert!(w.enclosure().posts().contains_key(id));
        }
        // and one position of a pattern cannot be removed on its own through the model
        let any = *before.last().unwrap();
        let mut e = w.enclosure().clone();
        assert_eq!(
            e.apply(Operation::RemovePost { id: any })
                .unwrap_err()
                .code(),
            "PHOENIX-CAD-042"
        );
    }

    #[test]
    fn a_project_with_patterns_is_written_as_version_three_and_opens_the_same() {
        let dir = Scratch::new("patterns");
        let path = dir.0.join("vents.phoenixproj");
        let mut w = fresh();
        w.add_step(NewStep::HolePattern);
        w.add_step(NewStep::PostPattern);
        set(&mut w, Key::PatternLayout, "circular");
        assert!(!problem(&w), "{:?}", w.status);
        assert!(w.save_to(&path), "{:?}", w.status);
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("mechanical 3\n"), "{text}");
        assert!(text.contains(" add-pattern "));
        let mut again = fresh();
        assert!(again.open(&path), "{:?}", again.status);
        assert_eq!(again.mech, w.mech);
        assert_eq!(hole_places(&again), hole_places(&w));
        assert_eq!(again.enclosure().posts().len(), 4);
        // the same bytes when it is written again
        let second = dir.0.join("again.phoenixproj");
        assert!(again.save_to(&second));
        assert_eq!(std::fs::read(&second).unwrap(), bytes);
    }

    fn fins_of(w: &Window, index: usize) -> FinSet {
        match &w.mech.steps[index].op {
            Operation::AddFins { fins, .. } => fins.clone(),
            other => panic!("not fins: {other:?}"),
        }
    }

    fn text_of(w: &Window, key: Key) -> String {
        w.fields[field(w, key)].text.clone()
    }

    #[test]
    fn a_set_of_cooling_fins_is_added_from_the_settings_with_its_surface_and_an_estimate() {
        let mut w = fresh();
        let bare = w.info.material_nm3;
        w.add_step(NewStep::Fins);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Fins(0));
        assert_eq!(w.mech.steps[0].name, "Fins 1");
        let set = fins_of(&w, 0);
        assert_eq!(
            (set.face, set.along, set.count.get()),
            (Face::Top, FinAxis::U, 5)
        );
        // 5 fins of 2 x 15 x 80 mm add 12000 mm3 of material
        assert_eq!(
            w.info.material_nm3 - bare,
            12_000i128 * 1_000_000_000_000_000_000
        );
        let groups = w.tree();
        let group = groups.iter().find(|g| g.title == Msg::GroupFins).unwrap();
        assert_eq!(group.items.len(), 1);
        assert_eq!(group.items[0].selection, Selection::Fins(0));
        let keys: Vec<Key> = w.fields.iter().map(|f| f.key).collect();
        assert_eq!(
            keys,
            vec![
                Key::Name,
                Key::Face,
                Key::FinDirection,
                Key::FinCount,
                Key::FinThickness,
                Key::FinHeight,
                Key::FinPitch,
                Key::FinFirst,
                Key::FinStart,
                Key::FinLength,
                Key::FinArea,
                Key::FinPower
            ]
        );
        // worked out by hand: a fin of 2 x 15 x 80 mm has 2620 mm2, five of them 13100 mm2, and the
        // bare face between them 34 * 80 - 5 * 2 * 80 = 1920 mm2: 15020 mm2 = 150.2 cm2
        assert_eq!(text_of(&w, Key::FinArea), "150.2 cm2");
        assert_eq!(
            text_of(&w, Key::FinPower),
            "4.79 W at 40 K over the air, 5.5 times the bare face"
        );
        // both are read only, and the second says that it is an estimate
        for key in [Key::FinArea, Key::FinPower] {
            assert!(!w.fields[field(&w, key)].editable);
        }
        assert!(w.fields[field(&w, Key::FinPower)].note.contains("estimate"));
        assert_eq!(text_of(&w, Key::FinThickness), "2.000 mm");
        let id = match &w.mech.steps[0].op {
            Operation::AddFins { id, .. } => *id,
            _ => unreachable!(),
        };
        assert_eq!(w.highlight(), Highlight::Object(id));
        // the report says the numbers are an estimate
        assert!(w
            .report_text()
            .ends_with("Fins 1: 5 fins, 150.2 cm2 of surface, about 4.79 W at 40 K over the air (estimate for still air)"));
    }

    #[test]
    fn editing_the_fins_gives_new_numbers_and_every_limit_refuses_with_its_code() {
        let mut w = fresh();
        w.add_step(NewStep::Fins);
        set(&mut w, Key::FinCount, "7");
        assert!(!problem(&w), "{:?}", w.status);
        // 7 fins: 212.2 cm2 and 6.77 W (worked out by hand and by a second calculation)
        assert_eq!(text_of(&w, Key::FinArea), "212.2 cm2");
        assert_eq!(
            text_of(&w, Key::FinPower),
            "6.77 W at 40 K over the air, 5.3 times the bare face"
        );
        // each refusal leaves the set as it was and says why
        for (key, text) in [
            (Key::FinPitch, "4 mm"),
            (Key::FinThickness, "0.5 mm"),
            (Key::FinHeight, "40 mm"),
            (Key::FinFirst, "1 mm"),
            (Key::FinLength, "120 mm"),
            (Key::FinCount, "129"),
            (Key::Face, "front"),
            (Key::FinDirection, "v"),
        ] {
            let before = w.mech.clone();
            set(&mut w, key, text);
            assert!(problem(&w), "{key:?} {text}");
            assert!(
                w.status.text(Lang::En).contains("PHOENIX-CAD-043"),
                "{key:?} {text}: {}",
                w.status.text(Lang::En)
            );
            assert_eq!(w.mech, before, "{key:?} {text}");
        }
        // a count that is not a number is another error
        set(&mut w, Key::FinCount, "lots");
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-007"));
        // the floor takes the same fins, and the name is free text
        set(&mut w, Key::Face, "bottom");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(fins_of(&w, 0).face, Face::Bottom);
        set(&mut w, Key::Name, "radiator");
        assert_eq!(w.mech.steps[0].name, "Fins 1");
        assert_eq!(fins_of(&w, 0).name, "radiator");
        assert!(w
            .tree()
            .iter()
            .any(|g| g.items.iter().any(|i| i.label == "Fins 1")));
        // undo goes back one change at a time
        w.undo();
        assert_eq!(fins_of(&w, 0).name, "Fins 1");
        w.undo();
        assert_eq!(fins_of(&w, 0).face, Face::Top);
    }

    #[test]
    fn the_estimate_follows_the_settings_and_a_second_set_that_has_no_room_is_refused() {
        // fins printed in plastic (0.2 W/mK): the estimate drops from 4.79 W to 1.92 W
        let plastic = Settings::with_user_config("[thermal]\nconductivity_w_mk = 0.2\n").unwrap();
        let mut w = Window::new(Lang::En, plastic, UiSettings::defaults()).unwrap();
        w.add_step(NewStep::Fins);
        assert_eq!(
            text_of(&w, Key::FinPower),
            "1.92 W at 40 K over the air, 2.2 times the bare face"
        );
        let warm =
            Settings::with_user_config("[thermal]\ndelta_t_k = 25.5\nconvection_w_m2k = 10\n")
                .unwrap();
        let mut v = Window::new(Lang::Es, warm, UiSettings::defaults()).unwrap();
        v.add_step(NewStep::Fins);
        assert!(
            text_of(&v, Key::FinPower).contains("con 25.5 K sobre el aire"),
            "{}",
            text_of(&v, Key::FinPower)
        );
        // with an emissivity the note says that the radiation is in the estimate, and the heat is
        // more than the convection alone
        let hot = Settings::with_user_config("[thermal]\nemissivity = 0.9\n").unwrap();
        let mut r = Window::new(Lang::En, hot, UiSettings::defaults()).unwrap();
        r.add_step(NewStep::Fins);
        assert_eq!(
            r.fields[field(&r, Key::FinPower)].note,
            Msg::FinEstimateNoteRadiation.tr(Lang::En)
        );
        let mut plain = fresh();
        plain.add_step(NewStep::Fins);
        assert_eq!(
            plain.fields[field(&plain, Key::FinPower)].note,
            Msg::FinEstimateNote.tr(Lang::En)
        );
        // with the view factor between the fins the note says so, and the heat is more than
        // with the outer envelope alone
        let seen = Settings::with_user_config("[thermal]\nemissivity = 0.9\nfin_view_factor = 1\n")
            .unwrap();
        let mut s = Window::new(Lang::En, seen, UiSettings::defaults()).unwrap();
        s.add_step(NewStep::Fins);
        assert_eq!(
            s.fields[field(&s, Key::FinPower)].note,
            Msg::FinEstimateNoteShading.tr(Lang::En)
        );
        assert_ne!(text_of(&s, Key::FinPower), text_of(&r, Key::FinPower));
        assert_ne!(text_of(&r, Key::FinPower), text_of(&plain, Key::FinPower));
        // the face has no room for a second set of five fins: every try is refused
        let mut x = fresh();
        x.add_step(NewStep::Fins);
        x.add_step(NewStep::Fins);
        assert!(problem(&x));
        assert!(x.status.text(Lang::En).contains("PHOENIX-CAD-043"));
        assert_eq!(x.mech.steps.len(), 1);
        // but a short first set leaves room: 2 fins up to 21 mm, then 5 fins from 36 mm would
        // end at 69 mm, past the face, so the second set is made smaller first
        set(&mut x, Key::FinCount, "2");
        x.add_step(NewStep::Fins);
        assert!(problem(&x));
        x.ui.new_step.fin_count = 2;
        x.add_step(NewStep::Fins);
        assert!(!problem(&x), "{:?}", x.status);
        assert_eq!(x.mech.steps.len(), 2);
        assert_eq!(x.mech.steps[1].name, "Fins 2");
        assert_eq!(x.enclosure().fins().len(), 2);
        // removing the first takes its fins, and undo brings them back
        x.select(Selection::Fins(0));
        x.remove_step();
        assert_eq!(x.enclosure().fins().len(), 1);
        x.undo();
        assert_eq!(x.enclosure().fins().len(), 2);
    }

    #[test]
    fn a_project_with_fins_is_written_as_version_three_and_the_script_has_them() {
        let dir = Scratch::new("fins");
        let path = dir.0.join("sink.phoenixproj");
        let mut w = fresh();
        w.add_step(NewStep::Fins);
        assert!(w.save_to(&path), "{:?}", w.status);
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("mechanical 3\n"), "{text}");
        assert!(text.contains(" add-fins "));
        let mut again = fresh();
        assert!(again.open(&path), "{:?}", again.status);
        assert_eq!(again.mech, w.mech);
        assert_eq!(again.enclosure().fins().len(), 1);
        let script = again.export_text(Format::Script).unwrap();
        assert!(script.contains("// fins Fins 1, top face"));
        // the STEP file draws them as part of the box
        let step = again.export_text(Format::Step).unwrap();
        assert_eq!(step_solids(&step), 1);
    }

    fn library_path() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/chassis.phoenixlib"
        ))
    }

    fn frame_path() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/frame.phoenixproj"
        ))
    }

    fn with_library() -> Window {
        let mut w = fresh();
        assert!(w.open_library(&library_path()), "{:?}", w.status);
        w
    }

    /// Chooses a part of the library by clicking it in the tree.
    fn choose_part(w: &mut Window, name: &str) {
        let k = w
            .library
            .as_ref()
            .unwrap()
            .parts
            .iter()
            .position(|p| p.name == name)
            .unwrap();
        w.select(Selection::CatalogPart(k));
    }

    fn part_of(w: &Window, index: usize) -> PartInstance {
        match &w.mech.steps[index].op {
            Operation::AddPart { part, .. } => part.clone(),
            other => panic!("not a part: {other:?}"),
        }
    }

    #[test]
    fn the_library_is_opened_listed_in_the_tree_and_each_part_shows_its_numbers() {
        let mut w = with_library();
        assert_eq!(
            w.status.text(Lang::En),
            "Library chassis-basic opened: 8 parts"
        );
        let tree = w.tree();
        let group = tree.iter().find(|g| g.title == Msg::GroupLibrary).unwrap();
        let names: Vec<&str> = group.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            names,
            [
                "tube-20x20",
                "tube-40x20",
                "bar-10x10",
                "bolt-m3x10",
                "flat-m3x8",
                "hex-m4x16",
                "angle-30",
                "angle-20"
            ]
        );
        assert_eq!(group.items[3].selection, Selection::CatalogPart(3));
        // no library, no group
        assert!(!fresh().tree().iter().any(|g| g.title == Msg::GroupLibrary));
        // 20 x 20 with a wall of 1.5 mm is 111 mm2: 33300 mm3 over the usual cut of 300 mm, 89.91 g of aluminium
        w.select(Selection::CatalogPart(0));
        assert_eq!(w.catalog_choice, 0);
        assert_eq!(text_of(&w, Key::Name), "tube-20x20");
        assert_eq!(text_of(&w, Key::PartKind), "profile");
        assert_eq!(text_of(&w, Key::PartMaterial), "aluminium");
        assert_eq!(
            text_of(&w, Key::PartSize),
            "20.000 mm x 20.000 mm x 300.000 mm"
        );
        assert_eq!(text_of(&w, Key::PartVolume), "33300.000 mm3");
        assert_eq!(text_of(&w, Key::PartMass), "89.910 g");
        assert!(w.fields.iter().all(|f| !f.editable));
        // the screw M3 x 10: head 5.5 x 3, so 5.5 x 5.5 x 13 mm and 1.114 g of steel
        choose_part(&mut w, "bolt-m3x10");
        assert_eq!(w.catalog_choice, 3);
        assert_eq!(
            text_of(&w, Key::PartSize),
            "5.500 mm x 5.500 mm x 13.000 mm"
        );
        assert_eq!(text_of(&w, Key::PartMass), "1.114 g");
        // a part that is not there selects the box
        w.select(Selection::CatalogPart(99));
        assert_eq!(w.selection, Selection::Body);
    }

    #[test]
    fn a_library_that_cannot_be_opened_leaves_the_one_that_is_open() {
        let mut w = with_library();
        assert!(!w.open_library(&library_path().with_file_name("none.phoenixlib")));
        assert!(w.status.is_problem());
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-012"));
        assert_eq!(w.library.as_ref().unwrap().parts.len(), 8);
        // a project is not a library
        assert!(!w.open_library(&example_path()));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-044"));
        // a material that the settings do not have
        let dir = Scratch::new("library-material");
        let file = dir.0.join("odd.phoenixlib");
        std::fs::write(
            &file,
            "phoenix-library 1\nname odd\npart bar profile unobtainium 10000000 10000000 0 100000000 1000000000\n",
        )
        .unwrap();
        assert!(!w.open_library(&file));
        let text = w.status.text(Lang::En);
        assert!(
            text.contains("PHOENIX-CAD-044") && text.contains("unobtainium"),
            "{text}"
        );
        assert_eq!(w.library.as_ref().unwrap().name, "chassis-basic");
        // and the same library in Portuguese of Portugal
        w.lang = Lang::Pt;
        assert!(w
            .status
            .text(Lang::Pt)
            .contains("Biblioteca de peças inválida"));
    }

    #[test]
    fn a_part_is_added_from_the_library_where_the_settings_say_and_moves_along_to_a_free_place() {
        let mut w = with_library();
        choose_part(&mut w, "tube-40x20");
        w.add_step(NewStep::Part);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Part(0));
        assert_eq!(w.mech.steps[0].name, "Part 1");
        let first = part_of(&w, 0);
        assert_eq!(first.library, "chassis-basic");
        assert_eq!(first.part.name, "tube-40x20");
        assert_eq!(first.cut, Some(mm_len(300)));
        assert_eq!(first.at, [mm_len(0), mm_len(0), mm_len(0)]);
        let group = w
            .tree()
            .into_iter()
            .find(|g| g.title == Msg::GroupParts)
            .unwrap();
        assert_eq!(group.items.len(), 1);
        assert_eq!(group.items[0].selection, Selection::Part(0));
        // the second one would share volume with the first (40 mm wide along x): the tries move
        // it by 12 mm each, and the fourth try (48 mm) is the first that is clear of it
        w.add_step(NewStep::Part);
        assert_eq!(part_of(&w, 1).at, [mm_len(48), mm_len(0), mm_len(0)]);
        assert_eq!(w.enclosure().parts().len(), 2);
        // the part is highlighted and drawn
        assert!(matches!(w.highlight(), Highlight::Object(_)));
        // the kinds of parts that have no cut have none
        choose_part(&mut w, "angle-30");
        w.add_step(NewStep::Part);
        assert_eq!(part_of(&w, 2).cut, None);
        assert!(!w.fields.iter().any(|f| f.key == Key::PartCut));
        // removing the step takes the part away and undo brings it back
        w.remove_step();
        assert_eq!(w.enclosure().parts().len(), 2);
        w.undo();
        assert_eq!(w.enclosure().parts().len(), 3);
        w.redo();
        assert_eq!(w.enclosure().parts().len(), 2);
    }

    #[test]
    fn a_part_cannot_be_added_without_a_library() {
        let mut w = fresh();
        w.add_step(NewStep::Part);
        assert!(w.status.is_problem());
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-045"));
        assert!(w.mech.steps.is_empty());
        assert!(!w.can_undo());
    }

    #[test]
    fn editing_a_part_gives_new_numbers_and_every_limit_refuses_with_its_code() {
        let mut w = with_library();
        choose_part(&mut w, "tube-40x20");
        w.add_step(NewStep::Part);
        let keys: Vec<Key> = w.fields.iter().map(|f| f.key).collect();
        assert_eq!(
            keys,
            [
                Key::Name,
                Key::PartLibrary,
                Key::PartKind,
                Key::PartMaterial,
                Key::PartX,
                Key::PartY,
                Key::PartZ,
                Key::PartDirection,
                Key::PartRoll,
                Key::PartCut,
                Key::PartSize,
                Key::PartVolume,
                Key::PartMass
            ]
        );
        assert_eq!(text_of(&w, Key::PartLibrary), "chassis-basic / tube-40x20");
        // the usual cut: 40 x 20 with a wall of 2 mm is 224 mm2, 67200 mm3 over 300 mm, 181.44 g
        assert_eq!(text_of(&w, Key::PartVolume), "67200.000 mm3");
        assert_eq!(text_of(&w, Key::PartMass), "181.440 g");
        // a length along +x with a quarter turn of roll: 250 mm along x, 20 along y, 40 along z
        set(&mut w, Key::PartCut, "250");
        set(&mut w, Key::PartDirection, "+x");
        set(&mut w, Key::PartRoll, "90");
        set(&mut w, Key::PartX, "100");
        set(&mut w, Key::PartY, "-5 mm");
        set(&mut w, Key::PartZ, "0.5 in");
        assert!(!w.status.is_problem(), "{:?}", w.status);
        let part = part_of(&w, 0);
        assert_eq!(part.cut, Some(mm_len(250)));
        assert_eq!(part.orientation.roll, 1);
        assert_eq!(
            part.at,
            [mm_len(100), mm_len(-5), Length::new(12_700_000).unwrap()]
        );
        assert_eq!(
            text_of(&w, Key::PartSize),
            "250.000 mm x 20.000 mm x 40.000 mm"
        );
        // 224 mm2 over 250 mm is 56000 mm3 and 151.2 g
        assert_eq!(text_of(&w, Key::PartVolume), "56000.000 mm3");
        assert_eq!(text_of(&w, Key::PartMass), "151.200 g");
        assert_eq!(text_of(&w, Key::PartRoll), "90");
        // the refusals leave the part as it was
        let before = w.mech.clone();
        for (key, text, code) in [
            (Key::PartCut, "2001", "PHOENIX-CAD-045"),
            (Key::PartCut, "0.9 mm", "PHOENIX-CAD-045"),
            (Key::PartCut, "long", "PHOENIX-CAD-008"),
            (Key::PartDirection, "up", "PHOENIX-CAD-010"),
            (Key::PartRoll, "45", "PHOENIX-CAD-007"),
            (Key::PartRoll, "360", "PHOENIX-CAD-007"),
            (Key::PartRoll, "-90", "PHOENIX-CAD-007"),
            (Key::PartX, "7000", "PHOENIX-CAD-045"),
            (Key::PartX, "far", "PHOENIX-CAD-008"),
        ] {
            set(&mut w, key, text);
            assert!(w.status.is_problem(), "{key:?} {text}");
            assert!(
                w.status.text(Lang::En).contains(code),
                "{key:?} {text}: {}",
                w.status.text(Lang::En)
            );
            assert_eq!(w.mech, before, "{key:?} {text}");
        }
        // the bar is 2000 mm long: exactly that is allowed
        set(&mut w, Key::PartCut, "2000");
        assert!(!w.status.is_problem());
        assert_eq!(part_of(&w, 0).cut, Some(mm_len(2000)));
        // the name is free text
        set(&mut w, Key::Name, "rail");
        assert_eq!(part_of(&w, 0).name, "rail");
        // the read only fields are not edited
        let i = field(&w, Key::PartMass);
        assert!(!w.fields[i].editable);
        w.type_in(i, "1".to_string());
        w.commit(i);
        assert_eq!(part_of(&w, 0).name, "rail");
        // every edit was one entry of the history
        w.undo();
        assert_eq!(part_of(&w, 0).name, "Part 1");
        w.redo();
        assert_eq!(part_of(&w, 0).name, "rail");
    }

    #[test]
    fn two_profiles_cannot_share_volume_in_the_window_and_the_setting_can_allow_it() {
        let mut w = with_library();
        choose_part(&mut w, "tube-20x20");
        w.add_step(NewStep::Part);
        w.add_step(NewStep::Part);
        // the second landed 24 mm along (20 mm wide, tries every 12 mm)
        assert_eq!(part_of(&w, 1).at[0], mm_len(24));
        set(&mut w, Key::PartX, "19.999999");
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-045"));
        assert!(w.status.text(Lang::En).contains("shares volume with"));
        set(&mut w, Key::PartX, "20");
        assert!(!w.status.is_problem());
        let mut loose =
            Settings::with_user_config("[catalog]\nrefuse_profile_overlap = 0\n").unwrap();
        loose.design.catalog.refuse_overlap = false;
        let mut v = Window::new(Lang::En, loose, UiSettings::defaults()).unwrap();
        assert!(v.open_library(&library_path()));
        v.add_step(NewStep::Part);
        v.add_step(NewStep::Part);
        // with the overlap allowed the first try is clear
        assert_eq!(part_of(&v, 1).at[0], mm_len(0));
    }

    #[test]
    fn the_example_frame_opens_with_every_step_valid_and_has_a_bill_of_materials() {
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        assert_eq!(w.mech.steps.len(), 18);
        assert_eq!(w.info.failed, 0);
        assert_eq!(w.enclosure().parts().len(), 18);
        let bill = w.bill().unwrap();
        assert_eq!(bill.pieces, 18);
        assert_eq!(bill.volume_nm3, 251_025_900_595_183_194_300_000);
        assert_eq!(bill.mass_ug, 684_085_058);
        assert_eq!(
            w.bill_csv_text().unwrap(),
            "kind,part,material,count,cut_mm,volume_mm3,mass_g\n\
             profile,tube-20x20,aluminium,4,150,66600.000,179.820\n\
             profile,tube-20x20,aluminium,2,160,35520.000,95.904\n\
             profile,tube-40x20,aluminium,2,300,134400.000,362.880\n\
             screw,bolt-m3x10,steel,4,,567.843,4.458\n\
             screw,hex-m4x16,stainless,2,,639.761,5.118\n\
             bracket,angle-30,aluminium,4,,13298.296,35.905\n\
             total,,,18,,251025.901,684.085\n"
        );
        let report = w.report_text();
        for line in [
            "Parts: 18 pieces, 251025.901 mm3 of material, 684.085 g",
            "  profile: tube-20x20, aluminium, 4 x 150 mm, 179.820 g",
            "  screw: bolt-m3x10, steel, 4 x -, 4.458 g",
            "  bracket: angle-30, aluminium, 4 x -, 35.905 g",
            "Cut list tube-20x20: 2 x 160 mm + 4 x 150 mm, 920 mm in all",
            "Cut list tube-40x20: 2 x 300 mm, 600 mm in all",
        ] {
            assert!(report.contains(line), "{line}\n{report}");
        }
        // the report speaks the language of the window
        w.lang = Lang::De;
        let german = w.report_text();
        assert!(
            german.contains("Teile: 18 Stück, 251025.901 mm3 Material, 684.085 g"),
            "{german}"
        );
        assert!(
            german.contains("  Profil: tube-20x20, aluminium, 4 x 150 mm, 179.820 g"),
            "{german}"
        );
        assert!(
            german.contains("Zuschnittliste tube-40x20: 2 x 300 mm, insgesamt 600 mm"),
            "{german}"
        );
        // and a project without parts has no such lines
        let plain = example().report_text();
        assert!(!plain.contains("Parts:"));
    }

    #[test]
    fn the_order_sheet_of_the_frame_has_the_bars_the_parts_and_the_cost_in_one_page() {
        let dir = Scratch::new("order");
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        assert_eq!(w.export_name(Format::Order), "frame.html");
        let page = w.order_sheet_html().unwrap();
        assert!(page.contains("<title>Order sheet: frame</title>"), "{page}");
        assert!(page.contains("<h2>Profile cuts</h2>"), "{page}");
        assert!(page.contains("<h2>Parts of the catalog</h2>"), "{page}");
        // the figures are the ones of the bill and the cutting plan
        let bom = w.bom().unwrap();
        assert!(page.contains(&format!("pieces: {}", bom.pieces)), "{page}");
        assert!(
            page.contains(&format!(
                "total {} EUR",
                crate::bom::money_text(bom.total_milli)
            )),
            "{page}"
        );
        let bars = w.stock_plan().unwrap().bars();
        assert!(page.contains(&format!("Bars to buy: {bars}")), "{page}");
        assert!(!page.contains("<script") && !page.contains("http"));
        // it is exported like the other formats, never over a file that exists
        let target = dir.0.join("frame.html");
        assert!(w.export_to(Format::Order, &target, false), "{:?}", w.status);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), page);
        assert!(!w.export_to(Format::Order, &target, false));
        // the words follow the language of the window
        w.lang = Lang::De;
        let german = w.order_sheet_html().unwrap();
        assert!(german.contains("<html lang=\"de\">"), "{german}");
        assert!(german.contains("<h2>Profilzuschnitte</h2>"), "{german}");
        // a project with no part lists its holes only
        let plain = example().order_sheet_html().unwrap();
        assert!(plain.contains("<h2>Holes to drill</h2>"), "{plain}");
        assert!(!plain.contains("Parts of the catalog") && !plain.contains("Profile cuts"));
        // and the limit of the settings stops a table that is too long
        let mut small = example();
        small.settings.design.order_max_rows = 1;
        let e = small.order_sheet_html().unwrap_err();
        assert_eq!(e.code(), "PHOENIX-CAD-050");
    }

    #[test]
    fn the_obj_and_3mf_files_carry_the_colours_of_the_materials_only_when_the_setting_says_so() {
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let plain_obj = w.export_text(Format::Obj).unwrap();
        let plain_3mf = w.export_bytes(Format::ThreeMf).unwrap();
        assert!(!plain_obj.contains("colours by material"));
        w.settings.mesh.colors = true;
        let obj = w.export_text(Format::Obj).unwrap();
        assert!(obj.contains("colours by material"));
        // the same triangles, with six numbers on each vertex line
        let count = |t: &str, p: &str| t.lines().filter(|l| l.starts_with(p)).count();
        assert_eq!(count(&obj, "v "), count(&plain_obj, "v "));
        assert_eq!(count(&obj, "f "), count(&plain_obj, "f "));
        assert!(obj
            .lines()
            .filter(|l| l.starts_with("v "))
            .all(|l| l.split(' ').count() == 7));
        let bytes = w.export_bytes(Format::ThreeMf).unwrap();
        let model = String::from_utf8(
            crate::interchange::read_stored_zip(&bytes).unwrap()[2]
                .1
                .clone(),
        )
        .unwrap();
        assert!(model.contains("<basematerials "), "{model}");
        assert!(model.contains("pindex="));
        // every material of the bill has its entry, once
        for line in w
            .bom()
            .unwrap()
            .lines
            .iter()
            .filter(|l| !l.material.is_empty())
        {
            let base = format!("<base name=\"{}\"", line.material);
            assert_eq!(model.matches(&base).count(), 1, "{}", line.material);
        }
        // and the plain package has none
        let plain = String::from_utf8(
            crate::interchange::read_stored_zip(&plain_3mf).unwrap()[2]
                .1
                .clone(),
        )
        .unwrap();
        assert!(!plain.contains("basematerials"));
        // the two read back to the same solids, and only the coloured package gives colours
        let coloured = crate::interchange::read_three_mf(&bytes).unwrap();
        let bare = crate::interchange::read_three_mf(&plain_3mf).unwrap();
        let shapes = |bodies: &[crate::interchange::Body]| {
            bodies
                .iter()
                .map(|b| (b.name.clone(), b.mesh.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(shapes(&coloured), shapes(&bare));
        assert!(coloured.iter().any(|b| b.paint.is_some()));
        assert!(bare.iter().all(|b| b.paint.is_none()));
    }

    #[test]
    fn the_bill_is_exported_to_a_file_and_the_script_has_the_parts() {
        let dir = Scratch::new("bill");
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        assert_eq!(w.export_name(Format::Bill), "frame.csv");
        let target = dir.0.join("frame.csv");
        assert!(w.export_to(Format::Bill, &target, false), "{:?}", w.status);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            w.bill_csv_text().unwrap()
        );
        // the script has one block for each part and the STEP file one solid or more for each
        let script = w.export_text(Format::Script).unwrap();
        assert_eq!(script.matches("  // part ").count(), 18);
        assert!(script.contains("  // part front rail, tube-40x20 of the library chassis-basic\n"));
        let step = w.export_text(Format::Step).unwrap();
        assert!(step_solids(&step) >= 19);
        // a project with no parts has a bill with only the totals
        let plain = example().export_text(Format::Bill).unwrap();
        assert_eq!(
            plain,
            "kind,part,material,count,cut_mm,volume_mm3,mass_g\ntotal,,,0,,0.000,0.000\n"
        );
    }

    #[test]
    fn the_cutting_plan_of_the_frame_is_one_bar_for_each_profile() {
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let csv = w.stock_csv_text().unwrap();
        // two rails of 300 mm and one kerf between them: 1990 - 603 - 3 = 1384 mm of offcut
        assert!(
            csv.contains(
                "tube-40x20,aluminium,1,2000,300+300,1384,stock
"
            ),
            "{csv}"
        );
        assert!(csv.contains("tube-20x20,aluminium,1,2000,"), "{csv}");
        assert!(
            csv.ends_with(
                "total,,2,,8,,
"
            ),
            "{csv}"
        );
        let text = w.stock_text().unwrap();
        assert!(
            text.ends_with(
                "2 bars in all
"
            ),
            "{text}"
        );
        // a project without parts has an empty plan
        assert_eq!(
            example().stock_csv_text().unwrap(),
            "part,material,bar,bar_mm,pieces_mm,offcut_mm,offcut_use
total,,0,,0,,
"
        );
    }

    #[test]
    fn the_clearance_of_the_placed_parts_is_listed_from_the_minimum_of_the_settings() {
        let mut w = fresh();
        assert!(w.open(&assembly_path()), "{:?}", w.status);
        // the shipped minimum finds nothing in the example
        assert!(w.clearance_report().unwrap().pairs.is_empty());
        assert_eq!(
            w.clearance_csv_text().unwrap(),
            "part_a,part_b,distance_mm
total,0,
"
        );
        // a wide minimum finds pairs, the closest first, and the csv counts them
        w.settings.clearance.min_gap = Length::from_mm(500).unwrap();
        let report = w.clearance_report().unwrap();
        assert!(!report.pairs.is_empty());
        assert!(report
            .pairs
            .windows(2)
            .all(|p| p[0].distance_sq <= p[1].distance_sq));
        let csv = w.clearance_csv_text().unwrap();
        assert!(
            csv.ends_with(&format!(
                "total,{},
",
                report.pairs.len()
            )),
            "{csv}"
        );
        // and a minimum of zero turns the check off
        w.settings.clearance.min_gap = Length::ZERO;
        assert!(w.clearance_report().unwrap().pairs.is_empty());
    }

    #[test]
    fn the_placements_of_the_assembly_follow_the_mates_and_can_be_pulled_apart() {
        let mut w = fresh();
        assert!(w.open(&assembly_path()), "{:?}", w.status);
        let csv = w.placement_csv_text(None).unwrap();
        let rows = csv.lines().count();
        assert!(rows > 3, "{csv}");
        assert!(csv.lines().last().unwrap().starts_with("total,"), "{csv}");
        // the same number of lines when pulled apart, and different positions
        let apart = w.placement_csv_text(Some(100)).unwrap();
        assert_eq!(apart.lines().count(), rows);
        assert_ne!(apart, csv);
        assert_eq!(w.placement_csv_text(Some(0)).unwrap(), csv);
        // more than the settings allow is refused with the code of the part
        let err = w.placement_csv_text(Some(501)).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-045");
    }

    #[test]
    fn the_hole_schedule_of_a_project_lists_its_holes_and_its_tools() {
        let w = example();
        let csv = w.holes_csv_text(false);
        // the holes of the screws of the lid are in the table too
        let n = w.enclosure().all_holes().len();
        assert!(n > w.enclosure().holes().len(), "{n}");
        assert!(
            csv.ends_with(&format!(
                "total,{n},,,,,,
"
            )),
            "{csv}"
        );
        assert_eq!(csv.lines().count(), n + 2);
        let tools = w.holes_csv_text(true);
        assert!(tools.starts_with(
            "diameter_mm,style,detail,count
"
        ));
        assert!(
            tools.ends_with(&format!(
                "total,,,{n}
"
            )),
            "{tools}"
        );
    }

    #[test]
    fn each_panel_gives_its_report_in_the_language_of_the_window() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let none = PanelOptions::default();
        let plan = w.panel_text(Panel::CutPlan, &none);
        assert!(plan.contains(" bars of "), "{plan}");
        assert!(plan.ends_with(" bars in all\n"), "{plan}");
        assert_eq!(plan, w.stock_text().unwrap());
        let balance = w.panel_text(Panel::Balance, &none);
        assert!(balance.starts_with("parts: 18\nmass: "), "{balance}");
        assert_eq!(balance, w.balance_text().unwrap());
        let clearance = w.panel_text(Panel::Clearance, &none);
        assert!(
            clearance.contains("pairs closer than 2 mm: "),
            "{clearance}"
        );
        assert_eq!(clearance, w.clearance_text().unwrap());
        let places = w.panel_text(Panel::Placements, &none);
        // a line for each of the 18 parts and the box of the assembly
        assert_eq!(places.lines().count(), 19, "{places}");
        assert!(places
            .lines()
            .last()
            .unwrap()
            .starts_with("parts: 18; box: "));
        // the same panels in Spanish and in German say the same numbers with other words
        w.lang = Lang::Es;
        assert!(w
            .panel_text(Panel::Balance, &none)
            .starts_with("piezas: 18\nmasa: "));
        assert!(w.panel_text(Panel::CutPlan, &none).contains(" barras de "));
        assert!(w
            .panel_text(Panel::Clearance, &none)
            .contains("pares a menos de 2 mm: "));
        w.lang = Lang::De;
        assert!(w
            .panel_text(Panel::Placements, &none)
            .contains("Quader: Ecke "));
        assert!(w.panel_text(Panel::CutPlan, &none).contains(" Stangen zu "));
    }

    #[test]
    fn the_exploded_view_of_the_panel_follows_the_percentage_and_the_limit() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = fresh();
        assert!(w.open(&assembly_path()), "{:?}", w.status);
        let plain = w.panel_text(Panel::Placements, &PanelOptions::default());
        let apart = w.panel_text(
            Panel::Placements,
            &PanelOptions {
                holes_tools: false,
                explode: Some(50),
                ..PanelOptions::default()
            },
        );
        assert_ne!(plain, apart);
        assert_eq!(plain.lines().count(), apart.lines().count());
        assert_eq!(apart, w.placement_text(Some(50)).unwrap());
        // 0 percent leaves the parts where they are
        let zero = w.panel_text(
            Panel::Placements,
            &PanelOptions {
                holes_tools: false,
                explode: Some(0),
                ..PanelOptions::default()
            },
        );
        assert_eq!(zero, plain);
        // more than the settings allow is the text of the refusal, in the language of the window
        let over = w.panel_text(
            Panel::Placements,
            &PanelOptions {
                holes_tools: false,
                explode: Some(501),
                ..PanelOptions::default()
            },
        );
        assert!(over.starts_with("PHOENIX-CAD-045 "), "{over}");
    }

    #[test]
    fn the_hole_panel_lists_the_holes_or_the_tools_and_a_new_project_has_nothing_to_report() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = example();
        let n = w.enclosure().all_holes().len();
        let holes = w.panel_text(Panel::Holes, &PanelOptions::default());
        assert_eq!(holes.lines().count(), n + 1, "{holes}");
        assert!(holes.ends_with(&format!("holes: {n}\n")), "{holes}");
        assert_eq!(holes, w.holes_text(false));
        let tools = w.panel_text(
            Panel::Holes,
            &PanelOptions {
                holes_tools: true,
                explode: None,
                ..PanelOptions::default()
            },
        );
        assert!(tools.ends_with(&format!("holes: {n}\n")), "{tools}");
        assert!(tools.lines().count() <= holes.lines().count());
        w.lang = Lang::De;
        assert!(w
            .panel_text(Panel::Holes, &PanelOptions::default())
            .ends_with(&format!("Bohrungen: {n}\n")));
        // a new project has no part and no sketch
        let new = fresh();
        let none = PanelOptions::default();
        for panel in [
            Panel::CutPlan,
            Panel::Clearance,
            Panel::Placements,
            Panel::Balance,
        ] {
            assert_eq!(
                new.panel_text(panel, &none),
                Msg::PanelNoParts.tr(Lang::En),
                "{panel:?}"
            );
        }
        assert_eq!(
            new.panel_text(Panel::SketchExport, &none),
            Msg::PanelNoSketch.tr(Lang::En)
        );
        assert_eq!(new.panel_text(Panel::Holes, &none), "holes: 0\n");
    }

    #[test]
    fn the_window_compensates_the_tool_only_with_a_diameter_and_a_side() {
        use crate::panels::SketchFormat;
        use crate::toolpath::ToolSide;
        let dir = Scratch::new("tool-drawing");
        let plate = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/plate.phoenixproj"
        ));
        let copy = dir.0.join("plate.phoenixproj");
        std::fs::copy(&plate, &copy).unwrap();
        let mut w = fresh();
        assert!(w.open(&copy), "{:?}", w.status);
        let name = w.sketch_names()[0].clone();
        let dxf = SketchFormat::Dxf;
        let inside = Some(ToolSide::Inside);
        // neither a diameter without a side nor a side without a diameter writes anything
        assert!(w
            .write_tool_drawing(&name, dxf, "a.dxf", false, "1 mm", None)
            .is_none());
        assert!(w
            .write_tool_drawing(&name, dxf, "a.dxf", false, "", inside)
            .is_none());
        assert!(!dir.0.join("a.dxf").exists());
        let warnings = w
            .write_tool_drawing(&name, dxf, "a.dxf", false, "1 mm", inside)
            .unwrap_or_else(|| panic!("{:?}", w.status));
        assert!(!warnings.is_empty());
        assert!(matches!(w.status, Status::Problem(Msg::ToolWritten, _)));
        assert!(dir.0.join("a.dxf").exists());
    }

    #[test]
    fn a_sketch_is_written_as_a_drawing_next_to_the_project_and_never_over_a_file() {
        use crate::panels::SketchFormat;
        let dir = Scratch::new("sketch-drawing");
        let plate = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/plate.phoenixproj"
        ));
        let copy = dir.0.join("plate.phoenixproj");
        std::fs::copy(&plate, &copy).unwrap();
        let mut w = fresh();
        assert!(w.open(&copy), "{:?}", w.status);
        let name = w.sketch_names()[0].clone();
        assert!(
            w.write_sketch_drawing(&name, SketchFormat::Dxf, "outline.dxf", false),
            "{:?}",
            w.status
        );
        let text = std::fs::read_to_string(dir.0.join("outline.dxf")).unwrap();
        assert!(text.contains("CONTORNO"));
        assert!(w
            .status
            .text(Lang::En)
            .starts_with("Exported outline.dxf ("));
        let code = |w: &Window| match &w.status {
            Status::Error(e) => e.code(),
            _ => "none",
        };
        // the same name again is refused and the file is kept
        assert!(!w.write_sketch_drawing(&name, SketchFormat::Svg, "outline.dxf", false));
        assert_eq!(code(&w), "PHOENIX-CAD-040");
        assert_eq!(
            std::fs::read_to_string(dir.0.join("outline.dxf")).unwrap(),
            text
        );
        // with the box ticked it is replaced, now by the SVG drawing
        assert!(w.write_sketch_drawing(&name, SketchFormat::Svg, "outline.dxf", true));
        assert!(std::fs::read_to_string(dir.0.join("outline.dxf"))
            .unwrap()
            .contains("<svg"));
        // a name that holds a folder, the project itself and a sketch that is not there
        assert!(!w.write_sketch_drawing(&name, SketchFormat::Dxf, "../outline.dxf", true));
        assert_eq!(code(&w), "PHOENIX-CAD-041");
        assert!(!w.write_sketch_drawing(&name, SketchFormat::Dxf, "plate.phoenixproj", true));
        assert_eq!(code(&w), "PHOENIX-CAD-041");
        assert!(!w.write_sketch_drawing("nothing", SketchFormat::Dxf, "x.dxf", true));
        assert_eq!(code(&w), "PHOENIX-CAD-014");
        assert!(!dir.0.join("x.dxf").exists());
    }

    #[test]
    fn a_sketch_of_the_project_is_found_by_name_or_as_the_only_one() {
        let mut w = fresh();
        let plate = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/plate.phoenixproj"
        ));
        assert!(w.open(&plate), "{:?}", w.status);
        let names = w.sketch_names();
        assert!(!names.is_empty());
        let first = w.find_sketch(Some(&names[0])).unwrap();
        assert_eq!(first.name(), names[0]);
        if names.len() == 1 {
            assert_eq!(w.find_sketch(None).unwrap().name(), names[0]);
        } else {
            assert_eq!(w.find_sketch(None).unwrap_err().code(), "PHOENIX-CAD-014");
        }
        assert_eq!(
            w.find_sketch(Some("nothing")).unwrap_err().code(),
            "PHOENIX-CAD-014"
        );
        // a project with no sketch
        let none = example();
        if none.sketch_names().is_empty() {
            assert_eq!(
                none.find_sketch(None).unwrap_err().code(),
                "PHOENIX-CAD-014"
            );
        }
        // the drawing of a sketch of the example has an outline
        let dxf =
            crate::sketch_export::render(&first, &w.sketch_settings, &w.settings.drawing, true)
                .unwrap();
        assert!(dxf.contains(
            "
CONTORNO
"
        ));
    }

    #[test]
    fn the_revolve_panel_turns_a_sketch_of_the_project_and_tells_a_refusal_in_the_language() {
        use crate::panels::{Panel, PanelOptions};
        use crate::revolve::Axis as TurnAxis;
        let mut w = fresh();
        let none = PanelOptions::default();
        assert_eq!(
            w.panel_text(Panel::Revolve, &none),
            Msg::PanelNoSketch.tr(Lang::En)
        );
        w.keep_sketch(plate());
        assert_eq!(w.panel_text(Panel::Revolve, &none), "");
        // 40 x 25 mm from the axis with a hole of 3 mm radius at 12 mm: 2 pi (12500 - 108 pi)
        let full = w.revolve_panel_text("plate", TurnAxis::X, "360", None);
        assert!(
            full.contains(
                "volume: 76407.982 mm3
"
            ),
            "{full}"
        );
        assert!(!full.contains("mass of"), "{full}");
        let half = w.revolve_panel_text("plate", TurnAxis::X, " 180 ", None);
        assert!(
            half.contains(
                "volume: 38203.991 mm3
"
            ),
            "{half}"
        );
        let with = w.revolve_panel_text("plate", TurnAxis::X, "360", Some("PLA"));
        assert!(
            with.ends_with(
                "mass of PLA: 94.746 g
"
            ),
            "{with}"
        );
        w.lang = Lang::Es;
        let es = w.revolve_panel_text("plate", TurnAxis::X, "360", None);
        assert!(
            es.contains(
                "volumen: 76407.982 mm3
"
            ),
            "{es}"
        );
        w.lang = Lang::En;
        // what is refused is written as the text of its error
        let missing = w.revolve_panel_text("nothing", TurnAxis::X, "360", None);
        assert!(missing.starts_with("PHOENIX-CAD-014"), "{missing}");
        let bad = w.revolve_panel_text("plate", TurnAxis::X, "a turn", None);
        assert!(bad.starts_with("PHOENIX-CAD-008"), "{bad}");
        let zero = w.revolve_panel_text("plate", TurnAxis::X, "0", None);
        assert!(zero.starts_with("PHOENIX-CAD-007"), "{zero}");
        let glue = w.revolve_panel_text("plate", TurnAxis::X, "360", Some("glue"));
        assert!(glue.starts_with("PHOENIX-CAD-014"), "{glue}");
        let mut across =
            Sketch::new("across", crate::sketch::SketchPlane::on_face(Face::Front)).unwrap();
        across
            .add_rectangle((mm_len(-5), mm_len(-5)), (mm_len(5), mm_len(5)))
            .unwrap();
        w.keep_sketch(across);
        let crossing = w.revolve_panel_text("across", TurnAxis::X, "360", None);
        assert!(crossing.starts_with("PHOENIX-CAD-036"), "{crossing}");
    }

    #[test]
    fn a_turned_body_is_a_step_with_fields_a_volume_and_a_place_in_the_lists_and_the_files() {
        let mut w = fresh();
        // without a sketch there is nothing to turn
        w.add_step(NewStep::Turned);
        assert!(problem(&w), "{:?}", w.status);
        w.keep_sketch(plate());
        w.add_step(NewStep::Turned);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Turned(0));
        assert_eq!(w.mech.steps[0].name, "Turned body 1");
        assert_eq!(w.enclosure().turned().len(), 1);
        assert_eq!(w.mech.version(), 6);
        // 40 x 25 mm from the axis with a hole of 3 mm radius: a full turn holds 76407.982 mm3
        assert!(text_of(&w, Key::PartVolume).starts_with("76407.98"));
        assert_eq!(text_of(&w, Key::TurnedAxis), "x");
        assert_eq!(text_of(&w, Key::TurnedAngle), "360");
        assert_eq!(text_of(&w, Key::TurnedMaterial), "PLA");
        // the group of the tree
        let groups = w.tree();
        assert!(groups.iter().any(|g| g.title == Msg::GroupTurned));
        // half a turn has half the volume
        set(&mut w, Key::TurnedAngle, "180");
        assert!(!problem(&w), "{:?}", w.status);
        assert!(text_of(&w, Key::PartVolume).starts_with("38203.99"));
        // a refused value leaves the body as it was
        for (key, text) in [
            (Key::TurnedAxis, "z"),
            (Key::TurnedMaterial, "glue"),
            (Key::TurnedAngle, "0"),
            (Key::Sketch, "nothing"),
        ] {
            set(&mut w, key, text);
            assert!(problem(&w), "{key:?} {text}");
        }
        assert_eq!(text_of(&w, Key::TurnedAngle), "180");
        set(&mut w, Key::PartX, "50 mm");
        assert!(!problem(&w), "{:?}", w.status);
        // the lists and the balance count it
        let b = w.balance().unwrap();
        assert_eq!((b.parts, b.estimated), (1, 0));
        assert!(
            b.mass_ug > 47_000_000 && b.mass_ug < 47_800_000,
            "{}",
            b.mass_ug
        );
        let list = w.part_list().unwrap();
        assert_eq!(list.rows.len(), 1);
        assert!(list.rows[0].turned);
        let csv = w.part_list_csv().unwrap();
        assert!(
            csv.contains("Turned body 1,turned,plate,PLA,1240,"),
            "{csv}"
        );
        assert!(csv.contains("total,1 parts,"), "{csv}");
        w.lang = Lang::Es;
        assert!(w.part_list_text().unwrap().contains("de revolución"));
        w.lang = Lang::En;
        // the sketch it uses cannot be removed
        w.remove_sketch("plate");
        assert!(problem(&w), "{:?}", w.status);
        // and the files of triangles hold the body after the box
        let bodies = crate::solid::bodies(w.enclosure(), &w.settings.mesh).unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[1].name, "Turned body 1");
        let step = crate::step::export_step(w.enclosure()).unwrap();
        assert!(step.contains("BREP('Turned_body_1',"), "{step}");
        assert!(step_solids(&step) >= 2);
    }

    #[test]
    fn a_swept_body_is_a_step_with_fields_a_volume_and_a_place_in_the_lists_and_the_files() {
        use crate::enclosure::Face as SketchFace;
        use crate::sketch::SketchPlane;
        let mut w = fresh();
        // a swept body needs two sketches
        w.keep_sketch(plate());
        w.add_step(NewStep::Swept);
        assert!(problem(&w), "{:?}", w.status);
        let plane = || SketchPlane::on_face(SketchFace::Front);
        let mut rail = Sketch::new("rail", plane()).unwrap();
        let a = rail.add_point(mm_len(0), mm_len(0)).unwrap();
        let b = rail.add_point(mm_len(100), mm_len(0)).unwrap();
        rail.add_line(a, b).unwrap();
        w.keep_sketch(rail);
        // the sketch that was kept last is the active one: the profile is the plate
        w.active_sketch = Some("plate".to_string());
        w.add_step(NewStep::Swept);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Swept(0));
        assert_eq!(w.mech.steps[0].name, "Swept body 1");
        assert_eq!(w.enclosure().swept().len(), 1);
        assert_eq!(w.mech.version(), 6);
        // the profile is the sketch plate and the path the other one: the plate is 1000 mm2 less
        // the hole (pi 9 mm2) and the volume is that over 100 mm
        assert!(
            text_of(&w, Key::PartVolume).starts_with("97"),
            "{}",
            text_of(&w, Key::PartVolume)
        );
        assert_eq!(text_of(&w, Key::Sketch), "plate");
        assert_eq!(text_of(&w, Key::SweptPath), "rail");
        assert!(w.tree().iter().any(|g| g.title == Msg::GroupSwept));
        // a refused value leaves the body as it was
        for (key, text) in [
            (Key::SweptPath, "nothing"),
            (Key::TurnedMaterial, "glue"),
            (Key::Sketch, "nothing"),
        ] {
            set(&mut w, key, text);
            assert!(problem(&w), "{key:?} {text}");
        }
        set(&mut w, Key::PartX, "50 mm");
        assert!(!problem(&w), "{:?}", w.status);
        // the lists and the balance count it
        let b = w.balance().unwrap();
        assert_eq!((b.parts, b.estimated), (1, 0));
        let list = w.part_list().unwrap();
        assert!(list.rows[0].swept && !list.rows[0].turned);
        let csv = w.part_list_csv().unwrap();
        assert!(csv.contains("Swept body 1,swept,rail,PLA,1240,"), "{csv}");
        // neither sketch can be removed
        for name in ["plate", "rail"] {
            w.remove_sketch(name);
            assert!(problem(&w), "{name}");
        }
        let bodies = crate::solid::bodies(w.enclosure(), &w.settings.mesh).unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[1].name, "Swept body 1");
        let step = crate::step::export_step(w.enclosure()).unwrap();
        assert!(step.contains("BREP('Swept_body_1',"), "{step}");
        assert!(step_solids(&step) >= 2);
    }

    #[test]
    fn the_balance_of_the_frame_agrees_with_its_bill_of_materials() {
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let b = w.balance().unwrap();
        assert_eq!(b.parts, 18);
        // the bill rounds the mass of each line and the balance the mass of each part, so the two
        // totals can differ by the rounding, at most half a microgram for each of them
        let bill = w.bill().unwrap().mass_ug;
        assert!((bill - b.mass_ug).abs() <= 18, "{bill} {}", b.mass_ug);
        let c = b.centre_nm.unwrap();
        // the frame is 300 mm along x and 220 mm along y: the centre lies inside its box
        assert!(c[0] > 0 && c[0] < 300_000_000, "{c:?}");
        assert!(c[1] > 0 && c[1] < 220_000_000, "{c:?}");
        assert!(w.balance_text().unwrap().starts_with(
            "parts: 18
mass: "
        ));
    }

    #[test]
    fn a_project_with_parts_is_written_as_version_four_and_read_again_the_same() {
        let dir = Scratch::new("parts-file");
        let path = dir.0.join("rail.phoenixproj");
        let mut w = with_library();
        choose_part(&mut w, "bar-10x10");
        w.add_step(NewStep::Part);
        choose_part(&mut w, "hex-m4x16");
        w.add_step(NewStep::Part);
        assert!(w.save_to(&path), "{:?}", w.status);
        let text = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert!(text.contains("mechanical 4\n"), "{text}");
        assert_eq!(text.matches(" add-part ").count(), 2);
        let mut again = fresh();
        assert!(again.open(&path), "{:?}", again.status);
        assert_eq!(again.mech, w.mech);
        assert_eq!(again.enclosure().parts().len(), 2);
        // and written again it is the same bytes
        let second = dir.0.join("again.phoenixproj");
        assert!(again.save_to(&second));
        assert_eq!(
            std::fs::read(&second).unwrap(),
            std::fs::read(&path).unwrap()
        );
        // the example written before the parts existed is still version 1 when it is saved
        let mut old = example();
        let plain = dir.0.join("plain.phoenixproj");
        assert!(old.save_to(&plain));
        let plain_text = String::from_utf8(std::fs::read(&plain).unwrap()).unwrap();
        assert!(plain_text.contains("mechanical 1\n") && !plain_text.contains("add-part"));
    }

    fn assembly_path() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/assembly.phoenixproj"
        ))
    }

    /// Two tubes of 20 x 20 x 300 mm added from the library: the second lands at x = 24 mm, the
    /// first place along that the tries find clear of the first one.
    fn two_tubes_in_the_window() -> Window {
        let mut w = with_library();
        choose_part(&mut w, "tube-20x20");
        w.add_step(NewStep::Part);
        w.add_step(NewStep::Part);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.enclosure().parts().len(), 2);
        assert_eq!(part_of(&w, 1).at, [mm_len(24), mm_len(0), mm_len(0)]);
        w
    }

    /// Where a placed part really is, in whole millimetres, once the mates are applied.
    fn placed_at(w: &Window, name: &str) -> [i64; 3] {
        let placed = w.enclosure().placed_parts();
        let p = placed.values().find(|p| p.name == name).unwrap();
        p.at.map(|l| l.get() / 1_000_000)
    }

    fn conflict_lines(w: &Window) -> usize {
        w.lines(ViewKind::Iso, (600.0, 400.0))
            .iter()
            .filter(|l| l.kind == Kind::Conflict)
            .count()
    }

    #[test]
    fn a_turned_body_is_mated_from_the_window_by_its_box_and_named_in_the_fields() {
        let mut w = two_tubes_in_the_window();
        w.keep_sketch(plate());
        w.add_step(NewStep::Turned);
        assert!(!problem(&w), "{:?}", w.status);
        // the mate starts as a stack of the selected body on the part before it
        w.add_step(NewStep::Mate);
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateA), "Part 2");
        assert_eq!(text_of(&w, Key::MateB), "Turned body 1");
        assert!(matches!(w.highlight(), Highlight::Object(_)));
        // the lower face of the box of the body lies on the upper face of the part
        let placed = w.enclosure().placed_parts();
        let top = placed
            .values()
            .find(|p| p.name == "Part 2")
            .unwrap()
            .bounds()
            .unwrap()
            .1[2];
        let (lo, _) = w
            .enclosure()
            .turned()
            .values()
            .next()
            .unwrap()
            .bounds()
            .unwrap();
        assert_eq!(lo[2], top);
        // the body shows where the mate put it, and nothing shares volume with it
        assert!(
            !w.assembly_text().contains("Turned body 1 /"),
            "{}",
            w.assembly_text()
        );
        assert_eq!(conflict_lines(&w), 0);
        // the mate goes through the file with the body in it
        let dir = Scratch::new("mate-body");
        let file = dir.0.join("mated.phoenixproj");
        assert!(w.save_to(&file), "{:?}", w.status);
        let mut again = fresh();
        assert!(again.open(&file), "{:?}", again.status);
        let (lo_again, _) = again
            .enclosure()
            .turned()
            .values()
            .next()
            .unwrap()
            .bounds()
            .unwrap();
        assert_eq!(lo_again, lo);
        // an offset that pushes the body into the part is a conflict named in the report
        let kind = field(&w, Key::MateKind);
        w.choose(kind, "offset");
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::MateOffset, "0 mm");
        assert!(!problem(&w), "{:?}", w.status);
        assert!(
            w.assembly_text().contains("Turned body 1"),
            "{}",
            w.assembly_text()
        );
        assert!(conflict_lines(&w) > 0);
    }

    #[test]
    fn a_mate_is_added_from_the_window_and_its_fields_change_where_the_part_is() {
        let mut w = two_tubes_in_the_window();
        w.select(Selection::Part(1));
        w.add_step(NewStep::Mate);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.selection, Selection::Mate(2));
        assert_eq!(w.mech.steps[2].name, "Mate 1");
        assert_eq!(w.mech.version(), 5);
        // the settings start a mate as a stack, of the selected part on the one before it: the
        // first tube is 300 mm tall, so the second stands at z = 300
        assert_eq!(text_of(&w, Key::MateA), "Part 1");
        assert_eq!(text_of(&w, Key::MateB), "Part 2");
        assert_eq!(text_of(&w, Key::MateKind), "stack");
        assert_eq!(
            text_of(&w, Key::PartPlaced),
            "24.000 mm, 0.000 mm, 300.000 mm"
        );
        let tree = w.tree();
        let group = tree.iter().find(|g| g.title == Msg::GroupMates).unwrap();
        assert_eq!(group.items.len(), 1);
        assert_eq!(group.items[0].label, "Mate 1");
        assert_eq!(group.items[0].selection, Selection::Mate(2));
        // the part it places is the one drawn in the colour of the selection
        assert!(matches!(w.highlight(), Highlight::Object(_)));
        // a gap: the fields of the kind appear, 5 mm of air above the first tube
        let kind = field(&w, Key::MateKind);
        w.choose(kind, "gap");
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateDirection), "+z");
        assert_eq!(text_of(&w, Key::MateDistance), "0.000 mm");
        set(&mut w, Key::MateDistance, "5 mm");
        assert_eq!(
            text_of(&w, Key::PartPlaced),
            "24.000 mm, 0.000 mm, 305.000 mm"
        );
        // on the side of larger x it is at 0 + 20 + 5 and keeps the z it was typed with
        set(&mut w, Key::MateDirection, "+x");
        assert_eq!(
            text_of(&w, Key::PartPlaced),
            "25.000 mm, 0.000 mm, 0.000 mm"
        );
        // an alignment: the upper faces in x are both at 20 mm
        let kind = field(&w, Key::MateKind);
        w.choose(kind, "align");
        set(&mut w, Key::MateAxis, "y");
        let edge = field(&w, Key::MateEdge);
        w.choose(edge, "max");
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateEdge), "max");
        assert_eq!(
            text_of(&w, Key::PartPlaced),
            "24.000 mm, 0.000 mm, 0.000 mm"
        );
        // refusals tell why and leave the mate as it was
        set(&mut w, Key::MateAxis, "w");
        assert!(w.status.is_problem());
        assert_eq!(text_of(&w, Key::MateAxis), "y");
        set(&mut w, Key::MateB, "Part 7");
        assert!(
            w.status.text(Lang::En).contains("PHOENIX-CAD-014"),
            "{:?}",
            w.status
        );
        set(&mut w, Key::MateA, "Part 2");
        assert!(
            w.status.text(Lang::En).contains("PHOENIX-CAD-046"),
            "{:?}",
            w.status
        );
        assert_eq!(text_of(&w, Key::MateA), "Part 1");
        // every field change is an entry of the history
        w.undo();
        assert_eq!(text_of(&w, Key::MateEdge), "min");
        w.undo();
        w.undo();
        assert_eq!(text_of(&w, Key::MateKind), "gap");
        assert_eq!(text_of(&w, Key::MateDirection), "+x");
        w.redo();
        assert_eq!(text_of(&w, Key::MateKind), "align");
    }

    #[test]
    fn a_mate_that_cannot_be_added_says_why_and_leaves_the_project_as_it_was() {
        // no part at all, and only one
        let mut w = with_library();
        w.add_step(NewStep::Mate);
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-046"));
        assert!(
            w.status.text(Lang::En).contains("no part"),
            "{:?}",
            w.status
        );
        choose_part(&mut w, "tube-20x20");
        w.add_step(NewStep::Part);
        w.add_step(NewStep::Mate);
        assert!(
            w.status.text(Lang::En).contains("two parts"),
            "{:?}",
            w.status
        );
        assert_eq!(w.mech.steps.len(), 1);
        // the same part placed twice along z
        let mut w = two_tubes_in_the_window();
        w.add_step(NewStep::Mate);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        w.add_step(NewStep::Mate);
        let text = w.status.text(Lang::En);
        assert!(
            text.contains("PHOENIX-CAD-046") && text.contains("two mates along z"),
            "{text}"
        );
        assert_eq!(w.mech.steps.len(), 3);
        assert_eq!(w.enclosure().mates().len(), 1);
        // a part a mate uses cannot be removed from the tree
        w.select(Selection::Part(0));
        w.remove_step();
        assert!(w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.enclosure().parts().len(), 2);
        // but the mate can, and the part goes back to where it was typed
        w.select(Selection::Mate(2));
        w.remove_step();
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert!(w.enclosure().mates().is_empty());
        assert_eq!(placed_at(&w, "Part 2"), [24, 0, 0]);
        w.undo();
        assert_eq!(placed_at(&w, "Part 2"), [24, 0, 300]);
        assert!(w.tree().iter().any(|g| g.title == Msg::GroupMates));
    }

    #[test]
    fn parts_that_share_volume_are_told_in_the_report_the_fields_and_the_views() {
        let mut w = two_tubes_in_the_window();
        assert_eq!(conflict_lines(&w), 0);
        assert!(w.info.interference.as_ref().unwrap().conflicts.is_empty());
        assert!(w.assembly_clear());
        assert!(w.report_text().contains(
            "Interference: none (0 pairs with overlapping boxes looked at, 0 screws through holes)"
        ));
        // an alignment of the lower faces in x puts the second tube over the first one
        w.select(Selection::Part(1));
        w.add_step(NewStep::Mate);
        let kind = field(&w, Key::MateKind);
        w.choose(kind, "align");
        set(&mut w, Key::MateAxis, "x");
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert!(!w.assembly_clear());
        let report = w.info.interference.as_ref().unwrap();
        assert_eq!(report.conflicts.len(), 1);
        // 20 x 20 x 300 mm of bounding box shared
        assert_eq!(
            report.conflicts[0].shared_nm3,
            120_000 * 1_000_000_000_000_000_000
        );
        let text = w.report_text();
        assert!(text.contains("Mates: 1"), "{text}");
        assert!(
            text.contains("Interference: 1 pairs share volume (1 pairs with overlapping boxes looked at, 0 screws through holes)"),
            "{text}"
        );
        assert!(
            text.contains("  Part 1 / Part 2: up to 120000.000 mm3 shared by the bounding boxes"),
            "{text}"
        );
        assert_eq!(w.assembly_text().lines().count(), 3);
        // the part says who it shares volume with, and the views draw it in the colour of a conflict
        w.select(Selection::Part(1));
        assert_eq!(text_of(&w, Key::PartConflicts), "Part 1");
        assert_eq!(text_of(&w, Key::PartPlaced), "0.000 mm, 0.000 mm, 0.000 mm");
        w.select(Selection::Part(0));
        assert_eq!(text_of(&w, Key::PartConflicts), "Part 2");
        w.select(Selection::Body);
        assert!(conflict_lines(&w) > 0);
        // the part that is selected keeps the colour of the selection
        let before = conflict_lines(&w);
        w.select(Selection::Part(1));
        assert!(conflict_lines(&w) < before);
        // a mate that takes them apart takes the conflict away
        w.select(Selection::Mate(2));
        let kind = field(&w, Key::MateKind);
        w.choose(kind, "stack");
        assert!(w.assembly_clear());
        w.select(Selection::Body);
        assert_eq!(conflict_lines(&w), 0);
        // and the report in the language of the window
        w.lang = Lang::Es;
        assert!(w.report_text().contains("Interferencias: ninguna (0 pares"));
        w.lang = Lang::Pt;
        assert!(w.report_text().contains("Interferências: nenhuma (0 pares"));
    }

    #[test]
    fn the_assembly_example_opens_with_every_mate_valid_and_no_interference() {
        let mut w = fresh();
        assert!(w.open(&assembly_path()), "{:?}", w.status);
        assert_eq!(w.mech.version(), 5);
        assert_eq!(w.info.failed, 0);
        assert_eq!(w.enclosure().parts().len(), 6);
        assert_eq!(w.enclosure().mates().len(), 11);
        let tree = w.tree();
        let group = tree.iter().find(|g| g.title == Msg::GroupMates).unwrap();
        assert_eq!(group.items.len(), 11);
        // the base rail is 300 x 40 x 20 mm; the posts stand on it, the left one flush with its
        // end and both in the middle of its width, the top rail stands on the left post, and the
        // bracket is against the post (x = 20) in the middle of its width, at the z it was typed
        assert_eq!(placed_at(&w, "base rail"), [0, 0, 0]);
        assert_eq!(placed_at(&w, "left post"), [0, 10, 20]);
        assert_eq!(placed_at(&w, "right post"), [280, 10, 20]);
        assert_eq!(placed_at(&w, "top rail"), [0, 0, 170]);
        assert_eq!(placed_at(&w, "shelf bracket"), [20, 10, 100]);
        // the bolt goes through the hole of the bracket: no conflict, one pass
        assert!(w.assembly_clear());
        let report = w.info.interference.as_ref().unwrap();
        assert_eq!(
            (report.boxes_overlapping, report.passes, report.clear),
            (1, 1, 0)
        );
        // a clearance larger than the room in the hole turns the pass into a conflict
        let mut tight = Settings::defaults();
        tight.design.assembly.hole_clearance = Length::new(2_000_000).unwrap();
        let mut w = Window::new(Lang::En, tight, UiSettings::defaults()).unwrap();
        assert!(w.open(&assembly_path()), "{:?}", w.status);
        assert!(!w.assembly_clear());
        let text = w.report_text();
        assert!(
            text.contains(
                "  shelf bracket / shelf bolt: up to 181.500 mm3 shared by the bounding boxes"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_bolts_of_the_example_frame_go_through_the_holes_of_the_brackets() {
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        assert_eq!(w.mech.version(), 4);
        assert!(w.assembly_clear());
        let report = w.info.interference.as_ref().unwrap();
        assert_eq!(
            (report.boxes_overlapping, report.passes, report.clear),
            (4, 4, 0)
        );
        assert!(w.report_text().contains(
            "Interference: none (4 pairs with overlapping boxes looked at, 4 screws through holes)"
        ));
    }

    #[test]
    fn the_title_block_of_the_drawings_follows_the_settings_and_the_language_of_the_window() {
        let mut w = example();
        let plain = w.export_text(Format::DxfTop).unwrap();
        assert!(!plain.contains("ROTULO"));
        w.settings.title_block.enabled = true;
        w.settings.title_block.author = "Ana".into();
        w.lang = Lang::Es;
        let dxf = w.export_text(Format::DxfTop).unwrap();
        // the DXF file is ASCII: the accent is written as an escape
        assert!(dxf.contains("1\nN\\U+00FAmero de plano\n"));
        // the name of the project is the title
        assert!(dxf.contains("1\nbox\n"), "{dxf}");
        assert!(dxf.contains("1\nAna\n"));
        let svg = w.export_text(Format::SvgFront).unwrap();
        assert!(svg.contains(">Número de plano</text>"));
    }

    #[test]
    fn the_bill_with_cost_is_a_panel_that_follows_the_settings_and_the_language() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let bom = w.bom().unwrap();
        // the pieces and the mass are the ones of the list and of the balance
        assert_eq!(bom.pieces, 18);
        assert_eq!(bom.mass_ug, w.balance().unwrap().mass_ug);
        assert_eq!(bom.mass_ug, w.part_list().unwrap().mass_ug);
        assert_eq!(bom.unpriced, 0);
        let csv = w.bom_csv().unwrap();
        assert!(csv.starts_with("item,name,kind,material,"), "{csv}");
        assert_eq!(csv.lines().count(), 1 + bom.lines.len() + 3);
        let text = w.panel_text(Panel::Bom, &PanelOptions::default());
        assert_eq!(text, w.bom_text().unwrap());
        assert!(text.contains("subtotal "), "{text}");
        w.lang = Lang::Fr;
        assert!(w
            .panel_text(Panel::Bom, &PanelOptions::default())
            .contains("sous-total "));
        // a price in the settings changes the cost and nothing else
        let before = bom.total_milli;
        assert!(before > 0);
        let mut settings = Settings::defaults();
        settings.cost.markup_percent = 100;
        let mut pricier = Window::new(Lang::En, settings, UiSettings::defaults()).unwrap();
        assert!(pricier.open(&frame_path()), "{:?}", pricier.status);
        let doubled = pricier.bom().unwrap();
        assert_eq!(doubled.mass_ug, bom.mass_ug);
        assert_eq!(doubled.subtotal_milli, bom.subtotal_milli);
        assert_eq!(doubled.total_milli, 2 * bom.subtotal_milli);
        // a material without a price is said to have none, and the cost leaves it out
        let mut settings = Settings::defaults();
        settings.cost.prices_milli_per_kg.clear();
        let mut free = Window::new(Lang::En, settings, UiSettings::defaults()).unwrap();
        assert!(free.open(&frame_path()), "{:?}", free.status);
        let none = free.bom().unwrap();
        assert_eq!(none.total_milli, 0);
        assert_eq!(none.unpriced, none.lines.len());
        assert!(free
            .bom_text()
            .unwrap()
            .contains("no price for the material of"));
        // a new project has no part
        assert_eq!(
            fresh().panel_text(Panel::Bom, &PanelOptions::default()),
            Msg::PanelNoParts.tr(Lang::En)
        );
    }

    #[test]
    fn the_bill_panel_can_add_the_totals_by_material_or_by_kind_and_they_add_up() {
        use crate::bom::GroupBy;
        use crate::panels::{Panel, PanelOptions, PanelState};
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let bom = w.bom().unwrap();
        let plain = w.panel_text(Panel::Bom, &PanelOptions::default());
        let by_material = w.panel_text(
            Panel::Bom,
            &PanelOptions {
                bom_group: Some(GroupBy::Material),
                ..PanelOptions::default()
            },
        );
        // the lines of the bill come first and the totals by group after an empty line
        assert!(by_material.starts_with(&plain), "{by_material}");
        let totals = &by_material[plain.len()..];
        assert!(totals.starts_with("\nTotals by material\n"), "{totals}");
        assert_eq!(
            totals.lines().count(),
            2 + crate::bom::groups(&bom, GroupBy::Material, None).len()
        );
        assert_eq!(
            totals,
            format!("\n{}", w.bom_groups_text(GroupBy::Material).unwrap())
        );
        // the rows of the values add up to the bill: the last one is the whole of it
        let csv = w.bom_groups_csv(GroupBy::Kind).unwrap();
        assert!(csv.starts_with("kind,lines,pieces,"), "{csv}");
        let last = csv.lines().last().unwrap();
        assert!(
            last.starts_with(&format!("total,{},{},", bom.lines.len(), bom.pieces)),
            "{last}"
        );
        let pieces: u32 = csv
            .lines()
            .skip(1)
            .filter(|l| !l.starts_with("total,"))
            .map(|l| l.split(',').nth(2).unwrap().parse::<u32>().unwrap())
            .sum();
        assert_eq!(pieces, bom.pieces);
        // the state of the panel passes the choice on
        let mut state = PanelState::new(&w.ui.panels, false);
        assert_eq!(state.options().bom_group, None);
        state.bom_group = Some(GroupBy::Kind);
        assert_eq!(state.options().bom_group, Some(GroupBy::Kind));
        // a new project has no part, with or without totals
        assert_eq!(
            fresh().panel_text(Panel::Bom, &state.options()),
            Msg::PanelNoParts.tr(Lang::En)
        );
    }

    #[test]
    fn the_bill_panel_can_add_the_bill_of_each_assembly_after_the_bill_of_all() {
        use crate::panels::{Panel, PanelOptions, PanelState};
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let plain = w.panel_text(Panel::Bom, &PanelOptions::default());
        let with = w.panel_text(
            Panel::Bom,
            &PanelOptions {
                bom_by_assembly: true,
                ..PanelOptions::default()
            },
        );
        assert!(with.starts_with(&plain), "{with}");
        let sets = w.bom_assemblies().unwrap();
        assert_eq!(
            &with[plain.len()..],
            format!("\n{}", w.bom_assemblies_text().unwrap())
        );
        assert!(!sets.is_empty());
        // the state of the panel passes the choice on, and a new project has no part
        let mut state = PanelState::new(&w.ui.panels, false);
        assert!(!state.options().bom_by_assembly);
        state.bom_by_assembly = true;
        assert!(state.options().bom_by_assembly);
        assert_eq!(
            fresh().panel_text(Panel::Bom, &state.options()),
            Msg::PanelNoParts.tr(Lang::En)
        );
    }

    #[test]
    fn the_part_list_of_the_frame_has_its_parts_and_the_mass_of_the_balance() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = fresh();
        assert!(w.open(&frame_path()), "{:?}", w.status);
        let l = w.part_list().unwrap();
        assert_eq!(l.rows.len(), 18);
        assert_eq!(l.mass_ug, w.balance().unwrap().mass_ug);
        let csv = w.part_list_csv().unwrap();
        assert!(csv.starts_with("name,kind,part,material,"), "{csv}");
        assert_eq!(csv.lines().count(), 20);
        let text = w.panel_text(Panel::PartList, &PanelOptions::default());
        assert_eq!(text, w.part_list_text().unwrap());
        assert!(text.contains(" (profile, "), "{text}");
        w.lang = Lang::De;
        assert!(w
            .panel_text(Panel::PartList, &PanelOptions::default())
            .contains(" (Profil, "));
        // a new project has no part
        assert_eq!(
            fresh().panel_text(Panel::PartList, &PanelOptions::default()),
            Msg::PanelNoParts.tr(Lang::En)
        );
    }

    #[test]
    fn the_newer_mates_have_their_fields_and_are_edited_like_the_others() {
        let mut w = two_tubes_in_the_window();
        w.add_step(NewStep::Mate);
        assert!(!problem(&w), "{:?}", w.status);
        // an offset along z: the middles of two parts in the same place coincide
        set(&mut w, Key::MateKind, "offset");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateAxis), "z");
        set(&mut w, Key::MateOffset, "10 mm");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateOffset), "10.000 mm");
        set(&mut w, Key::MateAxis, "w");
        assert!(problem(&w));
        set(&mut w, Key::MateAxis, "x");
        assert!(!problem(&w), "{:?}", w.status);
        // a symmetry has its plane
        set(&mut w, Key::MateKind, "symmetric");
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::MatePlane, "50 mm");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MatePlane), "50.000 mm");
        // a turn has its roll in degrees
        set(&mut w, Key::MateKind, "turn");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateTurn), "90");
        set(&mut w, Key::MateTurn, "45");
        assert!(problem(&w));
        set(&mut w, Key::MateTurn, "270");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.mech.version(), 6);
        // the roll of the placed part is now the one of the fixed part plus three quarters
        let rolls: Vec<u8> = w
            .enclosure()
            .placed_parts()
            .values()
            .map(|p| p.orientation.roll)
            .collect();
        assert!(rolls.contains(&3), "{rolls:?}");
    }

    #[test]
    fn the_section_panel_cuts_the_model_reports_in_the_language_and_writes_the_drawing() {
        use crate::panels::{Panel, PanelOptions, SketchFormat};
        let mut w = fresh();
        let none = PanelOptions::default();
        assert_eq!(w.panel_text(Panel::Section, &none), "");
        // the box is 104 x 64 mm outside and 100 x 60 inside: the wall holds 656 mm2 at 15 mm
        let t = w.section_panel_text(Dim::Z, "15");
        assert!(t.starts_with("section plane: z = 15 mm\n"), "{t}");
        assert!(t.contains("area of the material: 656.000 mm2"), "{t}");
        assert_eq!(t, w.section_panel_text(Dim::Z, "15 mm"));
        w.lang = Lang::Es;
        let es = w.section_panel_text(Dim::Z, "15");
        assert!(es.contains("área del material: 656.000 mm2"), "{es}");
        w.lang = Lang::En;
        // a plane outside the model and a position that is not a length are told as text
        assert!(w.section_panel_text(Dim::X, "500").contains("does not cut"));
        assert!(w
            .section_panel_text(Dim::X, "far")
            .starts_with("PHOENIX-CAD-008"));
        assert_eq!(
            w.section_file_name(Dim::Y, "12.5", SketchFormat::Svg),
            "section-y-12_5.svg"
        );
        assert_eq!(
            w.section_file_name(Dim::Z, "far", SketchFormat::Dxf),
            "section-z-0.dxf"
        );
        // the drawing is written next to the project, never over a file that exists, never into
        // another folder
        let dir = Scratch::new("section-file");
        let project = dir.0.join("box.phoenixproj");
        assert!(w.save_to(&project), "{:?}", w.status);
        assert!(w.write_section_drawing(Dim::Z, "15", SketchFormat::Dxf, "cut.dxf", false));
        let text = std::fs::read_to_string(dir.0.join("cut.dxf")).unwrap();
        assert!(text.contains("CONTORNO"));
        assert!(!w.write_section_drawing(Dim::Z, "15", SketchFormat::Dxf, "cut.dxf", false));
        assert!(w.write_section_drawing(Dim::Z, "15", SketchFormat::Dxf, "cut.dxf", true));
        assert!(!w.write_section_drawing(Dim::Z, "15", SketchFormat::Svg, "../cut.svg", true));
        assert!(!w.write_section_drawing(Dim::Z, "500", SketchFormat::Svg, "empty.svg", false));
        assert!(!dir.0.join("empty.svg").exists());
        assert_eq!(w.model_name(), "box");
    }

    #[test]
    fn the_mates_panel_tries_a_new_mate_on_a_copy_and_tells_the_conflicts_it_would_leave() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = two_tubes_in_the_window();
        let mut draft = w.mate_draft_new();
        assert_eq!(
            (draft.kind.as_str(), draft.fixed, draft.placed),
            ("stack", 0, 1)
        );
        assert_eq!(w.mate_choices().len(), 2);
        assert_eq!(w.panel_text(Panel::Mates, &PanelOptions::default()), "");
        // no mate yet; the stack would put the second tube on the first one without a conflict
        let t = w.mates_panel_text(&draft);
        assert!(
            t.starts_with(
                "No mate is in the model.
"
            ),
            "{t}"
        );
        assert!(t.contains("New mate: Part 2 on Part 1: stack"), "{t}");
        assert!(t.contains("Part 2 would be at"), "{t}");
        assert!(t.contains("no pair of parts would share volume"), "{t}");
        // the trial left the project as it was
        assert_eq!(w.mech.steps.len(), 2);
        assert!(w.enclosure().mates().is_empty());
        // an alignment of the lower faces in x puts the tubes one over the other
        draft.kind = "align".into();
        draft.axis = "x".into();
        let t = w.mates_panel_text(&draft);
        assert!(
            t.contains("New mate: Part 2 on Part 1: align x lower"),
            "{t}"
        );
        assert!(t.contains("1 pairs of parts would share volume"), "{t}");
        assert!(t.contains("Part 1"), "{t}");
        assert_eq!(w.mech.steps.len(), 2);
        // the same part twice, a part that is not there and a value that is not a length
        draft.placed = 0;
        assert!(w.mates_panel_text(&draft).contains("two different parts"));
        draft.placed = 5;
        assert!(w.mates_panel_text(&draft).contains("The mate is refused"));
        draft.placed = 1;
        draft.kind = "offset".into();
        draft.distance = "far".into();
        assert!(w.mates_panel_text(&draft).contains("The mate is refused"));
        draft.kind = "diagonal".into();
        assert!(w.mates_panel_text(&draft).contains("The mate is refused"));
        // the new kinds are written in words
        draft.kind = "offset".into();
        draft.distance = "50".into();
        let mate = w.mate_from_draft(&draft).unwrap();
        assert_eq!(w.mate_words(&mate), "offset x 50 mm");
        draft.kind = "symmetric".into();
        draft.plane = "10 mm".into();
        assert_eq!(
            w.mate_words(&w.mate_from_draft(&draft).unwrap()),
            "symmetric x 10 mm"
        );
        draft.kind = "turn".into();
        draft.turn = "270".into();
        assert_eq!(
            w.mate_words(&w.mate_from_draft(&draft).unwrap()),
            "turn 270"
        );
        draft.turn = "45".into();
        assert!(w.mate_from_draft(&draft).is_err());
        draft.kind = "gap".into();
        draft.direction = "+z".into();
        draft.distance = "5".into();
        assert_eq!(
            w.mate_words(&w.mate_from_draft(&draft).unwrap()),
            "gap +z 5 mm"
        );
        // the text follows the language
        w.lang = Lang::Es;
        draft.kind = "stack".into();
        let es = w.mates_panel_text(&draft);
        assert!(
            es.starts_with("No hay ninguna restricción de montaje"),
            "{es}"
        );
        w.lang = Lang::En;
    }

    #[test]
    fn the_section_panel_cuts_several_planes_at_once_and_pictures_each_cut() {
        let w = fresh();
        // the planes: the one asked for and the others, separated by commas or semicolons
        let planes = w.section_planes(Dim::Z, "15", "x=10, y = 5 mm; ,").unwrap();
        assert_eq!(
            planes,
            vec![
                (Dim::Z, "15".to_string()),
                (Dim::X, "10".to_string()),
                (Dim::Y, "5 mm".to_string())
            ]
        );
        assert_eq!(w.section_planes(Dim::Z, "15", "").unwrap().len(), 1);
        assert!(w.section_planes(Dim::Z, "15", "w=3").is_err());
        assert!(w.section_planes(Dim::Z, "15", "x").is_err());
        let seven = "x=1, x=2, x=3, x=4, x=5, x=6";
        assert!(w.section_planes(Dim::Z, "15", seven).is_err());
        assert_eq!(
            w.section_planes(Dim::Z, "15", "x=1, x=2, x=3, x=4, x=5")
                .unwrap()
                .len(),
            6
        );
        // the reports come one after the other; one plane reads as before
        assert_eq!(
            w.sections_panel_text(Dim::Z, "15", ""),
            w.section_panel_text(Dim::Z, "15")
        );
        let t = w.sections_panel_text(Dim::Z, "15", "x=0");
        let first = t.find("section plane: z = 15 mm").unwrap();
        let second = t.find("section plane: x = 0 mm").unwrap();
        assert!(
            first < second && t.contains("\n\nsection plane: x = 0 mm"),
            "{t}"
        );
        assert!(w
            .sections_panel_text(Dim::Z, "15", "w=3")
            .starts_with("PHOENIX-CAD-"));
        assert!(w
            .sections_panel_text(Dim::Z, "far", "")
            .starts_with("PHOENIX-CAD-008"));
        // a picture for each plane, from the size of the settings; a plane that cuts nothing is
        // pictured with no line
        let pictures = w.section_pictures(Dim::Z, "15", "x=500");
        assert_eq!(pictures.len(), 2);
        assert_eq!(pictures[0].0, "section plane: z = 15 mm");
        assert_eq!(pictures[0].1.len(), 8);
        assert!(pictures[1].1.is_empty());
        let side = f64::from(w.ui.panels.section_preview_size);
        assert!(pictures[0]
            .1
            .iter()
            .all(|l| l.a.0 >= 0.0 && l.a.0 <= side && l.a.1 >= 0.0 && l.a.1 <= side));
        assert!(w.section_pictures(Dim::Z, "far", "").is_empty());
        assert!(w.section_pictures(Dim::Z, "15", "q=1").is_empty());
    }

    #[test]
    fn the_drawings_of_several_planes_are_written_next_to_the_project_each_in_its_own_file() {
        use crate::panels::SketchFormat;
        let mut w = fresh();
        let dir = Scratch::new("section-set");
        assert!(w.save_to(&dir.0.join("box.phoenixproj")), "{:?}", w.status);
        assert_eq!(
            w.write_section_set(Dim::Z, "15", "x=50", SketchFormat::Dxf, false),
            2
        );
        assert!(dir.0.join("section-z-15.dxf").exists());
        assert!(dir.0.join("section-x-50.dxf").exists());
        // the files that exist are not written over unless the box says so
        assert_eq!(
            w.write_section_set(Dim::Z, "15", "x=50", SketchFormat::Dxf, false),
            0
        );
        assert!(w.status.is_problem());
        assert_eq!(
            w.write_section_set(Dim::Z, "15", "x=50", SketchFormat::Dxf, true),
            2
        );
        // a plane that cuts nothing stops the set after the planes before it
        assert_eq!(
            w.write_section_set(Dim::Y, "20", "x=500", SketchFormat::Svg, false),
            1
        );
        assert!(dir.0.join("section-y-20.svg").exists());
        assert!(!dir.0.join("section-x-500.svg").exists());
        // a plane that is not understood writes nothing
        assert_eq!(
            w.write_section_set(Dim::Z, "15", "w=1", SketchFormat::Svg, false),
            0
        );
        assert!(w.status.is_problem());
    }

    #[test]
    fn the_history_panel_lists_the_changes_marks_the_present_and_goes_to_any_of_them() {
        use crate::panels::{Panel, PanelOptions};
        let mut w = fresh();
        // the layout of the list alone: the fields of each change have a test of their own
        w.ui.panels.history_fields = 0;
        assert_eq!(w.history_text(), "No change has been made yet.");
        assert_eq!(w.history_counts(), (0, 0));
        for _ in 0..3 {
            w.add_step(NewStep::Hole);
            assert!(!w.status.is_problem(), "{:?}", w.status);
        }
        assert_eq!(w.history_counts(), (3, 3));
        let t = w.history_text();
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].starts_with("Changes kept: 3 of at most "), "{t}");
        assert!(
            lines[1].starts_with("1. ") && lines[3].starts_with("3. "),
            "{t}"
        );
        assert_eq!(lines[4], "--- the project is here ---");
        assert_eq!(lines.len(), 5);
        assert_eq!(w.panel_text(Panel::History, &PanelOptions::default()), t);
        // undone changes come after the line of the present, the next one first
        w.undo();
        w.undo();
        assert_eq!(w.history_counts(), (1, 3));
        let t = w.history_text();
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[2], "--- the project is here ---");
        assert!(
            lines[3].starts_with("2. ") && lines[4].starts_with("3. "),
            "{t}"
        );
        // going to a state undoes or redoes as many changes as it takes, in one move
        assert!(w.history_goto(0));
        assert_eq!(w.history_counts(), (0, 3));
        assert!(w.mech.steps.is_empty());
        assert!(w.history_goto_text(" 3 "));
        assert_eq!(w.history_counts(), (3, 3));
        assert_eq!(w.mech.steps.len(), 3);
        assert!(w.history_goto(2));
        assert_eq!(w.mech.steps.len(), 2);
        // a number that is not in the list, and a word, change nothing
        assert!(!w.history_goto(4));
        assert!(w.status.is_problem());
        assert!(!w.history_goto_text("two"));
        assert_eq!(w.history_counts(), (2, 3));
        assert_eq!(w.mech.steps.len(), 2);
        // the list shows the newest changes before the present and the next ones after it
        w.ui.panels.history_shown = 1;
        let t = w.history_text();
        assert!(t.contains("(1 older changes are not shown)"), "{t}");
        assert!(t.contains("\n2. ") && !t.contains("\n1. "), "{t}");
        w.history_goto(0);
        let t = w.history_text();
        assert!(t.contains("(2 more changes to redo are not shown)"), "{t}");
        // and in the language of the window
        w.lang = Lang::Es;
        assert!(w.history_text().contains("--- el proyecto está aquí ---"));
        w.lang = Lang::En;
    }

    #[test]
    fn the_history_panel_names_the_fields_each_change_touched() {
        let mut w = fresh();
        w.add_step(NewStep::Hole);
        w.add_step(NewStep::Hole);
        let t = w.history_text();
        let lines: Vec<&str> = t.lines().collect();
        // every change is followed by the line of the fields it touched
        assert!(lines[1].starts_with("1. "), "{t}");
        assert!(lines[2].starts_with("    fields: step "), "{t}");
        assert!(
            lines[2].contains(" added") && lines[2].contains("the tip changed"),
            "{t}"
        );
        assert!(
            lines[3].starts_with("2. ") && lines[4].starts_with("    fields: "),
            "{t}"
        );
        assert_eq!(lines[5], "--- the project is here ---");
        // the undone changes name theirs too
        w.undo();
        let t = w.history_text();
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[3], "--- the project is here ---", "{t}");
        assert!(
            lines[4].starts_with("2. ") && lines[5].starts_with("    fields: "),
            "{t}"
        );
        // the setting says how many fields are named and how many are left out
        w.ui.panels.history_fields = 1;
        let t = w.history_text();
        assert!(
            t.contains("(and 1 more)") && !t.contains("the tip changed"),
            "{t}"
        );
        w.ui.panels.history_fields = 0;
        let t = w.history_text();
        assert!(!t.contains("fields:") && !t.contains("added"), "{t}");
        // the words come in the language of the window
        w.ui.panels.history_fields = 6;
        w.lang = Lang::Es;
        let t = w.history_text();
        assert!(t.contains("campos: paso ") && t.contains("añadido"), "{t}");
        assert!(t.contains("la punta cambiado"), "{t}");
        w.lang = Lang::Pt;
        assert!(w.history_text().contains("a ponta alterado"));
        // a state against itself names nothing
        let same = w.mech.clone();
        assert!(w.history_fields_of(&same, &same).is_empty());
    }

    #[test]
    fn every_word_of_the_fields_of_a_change_is_in_the_eight_languages() {
        for l in Lang::ALL {
            for m in [
                Msg::HistoryFields,
                Msg::ChangeAdded,
                Msg::ChangeRemoved,
                Msg::ChangeChanged,
                Msg::ChangeParameter,
                Msg::ChangeVariable,
                Msg::ChangeStep,
                Msg::ChangeSketch,
                Msg::ChangeTip,
                Msg::ChangeBoard,
                Msg::ChangeMore,
            ] {
                assert!(!m.tr(l).is_empty(), "{m:?} in {}", l.code());
            }
            for m in [
                Msg::ChangeAdded,
                Msg::ChangeRemoved,
                Msg::ChangeChanged,
                Msg::ChangeParameter,
                Msg::ChangeVariable,
                Msg::ChangeStep,
                Msg::ChangeSketch,
                Msg::HistoryFields,
                Msg::ChangeMore,
            ] {
                assert!(m.tr(l).contains("{0}"), "{m:?} in {}", l.code());
            }
        }
    }

    #[test]
    fn a_mate_written_in_the_panel_is_added_listed_and_refused_like_one_of_the_tree() {
        let mut w = two_tubes_in_the_window();
        let mut draft = w.mate_draft_new();
        assert!(w.add_mate_from_draft(&draft), "{:?}", w.status);
        assert_eq!(w.enclosure().mates().len(), 1);
        assert_eq!(placed_at(&w, "Part 2"), [24, 0, 300]);
        assert!(w
            .mates_panel_text(&draft)
            .contains("1. Part 2 on Part 1: stack"));
        // a second mate along the same axis is refused and the project stays as it was
        let steps = w.mech.steps.len();
        draft.kind = "gap".into();
        draft.distance = "10".into();
        assert!(!w.add_mate_from_draft(&draft));
        assert!(w.status.text(Lang::En).contains("PHOENIX-CAD-046"));
        assert_eq!(w.mech.steps.len(), steps);
        // a mate along another axis is added
        draft.kind = "offset".into();
        draft.axis = "x".into();
        draft.distance = "40".into();
        assert!(w.add_mate_from_draft(&draft), "{:?}", w.status);
        assert_eq!(placed_at(&w, "Part 2"), [40, 0, 300]);
        let t = w.mates_panel_text(&draft);
        assert!(t.contains("2. Part 2 on Part 1: offset x 40 mm"), "{t}");
        // and it is one step of the history
        w.undo();
        assert_eq!(w.enclosure().mates().len(), 1);
        // a model with one part has nothing to mate
        let one = fresh();
        assert!(one
            .mates_panel_text(&one.mate_draft_new())
            .contains("A mate needs two parts in the model."));
    }

    #[test]
    fn the_mates_panel_tries_an_inset_and_puts_it_in_words_and_in_the_recipe() {
        use crate::panels::Panel;
        let mut w = two_tubes_in_the_window();
        let mut draft = w.mate_draft_new();
        draft.kind = "inset".into();
        draft.axis = "x".into();
        draft.edge = "min".into();
        draft.distance = "5".into();
        let mate = w.mate_from_draft(&draft).unwrap();
        assert_eq!(w.mate_words(&mate), "inset x lower 5 mm");
        let t = w.mates_panel_text(&draft);
        assert!(
            t.contains("New mate: Part 2 on Part 1: inset x lower 5 mm"),
            "{t}"
        );
        assert!(t.contains("Part 2 would be at"), "{t}");
        // the middles have no inside: the trial says it is refused and nothing is changed
        draft.edge = "center".into();
        assert!(w.mates_panel_text(&draft).contains("The mate is refused"));
        assert!(w.enclosure().mates().is_empty());
        assert_eq!(w.mech.steps.len(), 2);
        draft.edge = "max".into();
        draft.axis = "w".into();
        assert!(w.mate_from_draft(&draft).is_err());
        // the words of the language of the window
        w.lang = Lang::Es;
        draft.axis = "x".into();
        draft.edge = "max".into();
        let es = w.mate_words(&w.mate_from_draft(&draft).unwrap());
        assert!(es.starts_with("con margen x "), "{es}");
        w.lang = Lang::En;
        let _ = Panel::Mates;
    }

    #[test]
    fn an_overlap_has_its_fields_its_words_and_its_place_in_the_mates_panel() {
        let mut w = two_tubes_in_the_window();
        w.add_step(NewStep::Mate);
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::MateKind, "overlap");
        assert!(!problem(&w), "{:?}", w.status);
        assert!(!text_of(&w, Key::MateDirection).is_empty());
        set(&mut w, Key::MateDirection, "-x");
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::MateDistance, "3");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateDirection), "-x");
        assert_eq!(w.mech.version(), 6);
        // a direction that is not one and a distance below zero are refused
        set(&mut w, Key::MateDirection, "w");
        assert!(problem(&w));
        set(&mut w, Key::MateDistance, "-1");
        assert!(problem(&w));
        // the panel tries it on a copy and puts it in words of the language
        let mut w = two_tubes_in_the_window();
        let mut draft = w.mate_draft_new();
        draft.kind = "overlap".into();
        draft.direction = "+x".into();
        draft.distance = "3".into();
        let mate = w.mate_from_draft(&draft).unwrap();
        assert_eq!(w.mate_words(&mate), "overlap +x 3 mm");
        let t = w.mates_panel_text(&draft);
        assert!(
            t.contains("New mate: Part 2 on Part 1: overlap +x 3 mm"),
            "{t}"
        );
        assert!(w.enclosure().mates().is_empty());
        draft.direction = "w".into();
        assert!(w.mate_from_draft(&draft).is_err());
        draft.direction = "+x".into();
        w.lang = Lang::Es;
        assert_eq!(w.mate_words(&mate), "solape +x 3 mm");
        w.lang = Lang::En;
        for l in Lang::ALL {
            assert!(!Msg::MateOverlap.tr(l).is_empty());
        }
    }

    #[test]
    fn a_proportion_has_its_fields_its_words_and_its_place_in_the_mates_panel() {
        let mut w = two_tubes_in_the_window();
        w.add_step(NewStep::Mate);
        assert!(!problem(&w), "{:?}", w.status);
        set(&mut w, Key::MateKind, "proportion");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateAxis), "z");
        assert_eq!(text_of(&w, Key::MateProportion), "500");
        set(&mut w, Key::MateProportion, "250");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(text_of(&w, Key::MateProportion), "250");
        // more than the whole and what is not a number are refused
        for bad in ["1001", "-1", "abc", "2.5"] {
            set(&mut w, Key::MateProportion, bad);
            assert!(problem(&w), "{bad}");
        }
        set(&mut w, Key::MateProportion, "1000");
        assert!(!problem(&w), "{:?}", w.status);
        assert_eq!(w.mech.version(), 6);
        // the panel tries it on a copy and puts it in words of the language
        let mut w = two_tubes_in_the_window();
        let mut draft = w.mate_draft_new();
        draft.kind = "proportion".into();
        draft.axis = "x".into();
        draft.proportion = "250".into();
        let mate = w.mate_from_draft(&draft).unwrap();
        assert_eq!(w.mate_words(&mate), "proportion x 250/1000");
        let t = w.mates_panel_text(&draft);
        assert!(
            t.contains("New mate: Part 2 on Part 1: proportion x 250/1000"),
            "{t}"
        );
        assert!(w.enclosure().mates().is_empty());
        for bad in ["1001", "", "x"] {
            draft.proportion = bad.into();
            assert!(w.mate_from_draft(&draft).is_err(), "{bad:?}");
        }
        draft.proportion = "250".into();
        draft.axis = "w".into();
        assert!(w.mate_from_draft(&draft).is_err());
        w.lang = Lang::Es;
        draft.axis = "x".into();
        let es = w.mate_words(&w.mate_from_draft(&draft).unwrap());
        assert_eq!(es, "proporción x 250/1000");
        w.lang = Lang::En;
    }

    #[test]
    fn a_project_keeps_the_unit_it_was_given_and_it_comes_back_when_the_file_is_opened() {
        let dir = Scratch::new("project-units");
        let mut w = fresh();
        assert_eq!(w.project_units(), None);
        assert_eq!(w.fields[0].text, "100.000 mm");
        let inches = ProjectUnits {
            unit: Unit::Inch,
            decimals: 3,
        };
        assert!(w.set_project_units(Some(inches)));
        assert_eq!(w.project_units(), Some(inches));
        assert_eq!(w.fields[0].text, "3.937 in");
        assert!(w.dirty);
        assert_eq!(
            w.status,
            Status::Done(Msg::UnitsSetDone, vec!["in".to_string(), "3".to_string()])
        );
        assert!(w.status.text(Lang::En).contains("Undo does not"));
        // a length typed with no unit is in the unit of the project
        assert_eq!(w.parse_text("2").unwrap(), parse_length("2 in").unwrap());
        let path = dir.0.join("inches.phoenixproj");
        assert!(w.save_to(&path));
        // a window whose settings are in millimetres opens it in inches
        let mut other = fresh();
        assert_eq!(other.fields[0].text, "100.000 mm");
        assert!(other.open(&path));
        assert_eq!(other.project_units(), Some(inches));
        assert_eq!(other.fields[0].text, "3.937 in");
        assert_eq!(
            other.status,
            Status::Done(Msg::Opened, vec!["inches.phoenixproj".to_string()])
        );
        // a new project goes back to the settings
        other.new_project();
        assert_eq!(other.project_units(), None);
        assert_eq!(other.fields[0].text, "100.000 mm");
        // so does a project that has no units of its own, opened after one that has
        let plain = dir.0.join("plain.phoenixproj");
        let mut third = fresh();
        assert!(third.save_to(&plain));
        assert!(other.open(&path));
        assert_eq!(other.fields[0].text, "3.937 in");
        assert!(other.open(&plain));
        assert_eq!(other.fields[0].text, "100.000 mm");
    }

    #[test]
    fn the_units_of_a_project_can_be_taken_away_and_the_project_follows_the_settings_again() {
        let dir = Scratch::new("project-units-clear");
        let mut w = fresh();
        assert!(w.set_project_units(Some(ProjectUnits {
            unit: Unit::Centimetre,
            decimals: 1
        })));
        assert_eq!(w.fields[0].text, "10.0 cm");
        assert!(w.set_project_units(None));
        assert_eq!(w.status, Status::Done(Msg::UnitsClearedDone, Vec::new()));
        assert_eq!(w.fields[0].text, "100.000 mm");
        let path = dir.0.join("cleared.phoenixproj");
        assert!(w.save_to(&path));
        let mut other = fresh();
        assert!(other.open(&path));
        assert_eq!(other.project_units(), None);
        // the settings of the window are the ones it was made with, not the last project's
        let mut inch_settings = Settings::defaults();
        inch_settings.unit = Unit::Mil;
        inch_settings.decimals = 0;
        let mut mils = Window::new(Lang::En, inch_settings, UiSettings::defaults()).unwrap();
        assert!(mils.open(&path));
        assert_eq!(mils.fields[0].text, "3937 mil");
        assert!(mils.set_project_units(Some(ProjectUnits {
            unit: Unit::Metre,
            decimals: 2
        })));
        mils.new_project();
        assert_eq!(mils.fields[0].text, "3937 mil");
    }

    #[test]
    fn units_that_cannot_be_read_leave_the_project_open_in_the_units_of_the_settings() {
        let dir = Scratch::new("project-units-lost");
        let mut doc = Document::new();
        doc.set_mechanical(&fresh().mech, &Settings::defaults().mechanical)
            .unwrap();
        doc.set(crate::project::UNITS_DOMAIN, false, b"garbage".to_vec())
            .unwrap();
        let path = dir.0.join("lost.phoenixproj");
        std::fs::write(&path, doc.to_bytes()).unwrap();
        let mut w = fresh();
        assert!(w.open(&path));
        assert_eq!(w.status, Status::Problem(Msg::UnitsIgnored, Vec::new()));
        assert!(!w.read_only);
        assert_eq!(w.project_units(), None);
        assert_eq!(w.fields[0].text, "100.000 mm");
        // it can be given units, which replace the ones that were lost
        assert!(w.set_project_units(Some(ProjectUnits {
            unit: Unit::Millimetre,
            decimals: 1
        })));
        assert_eq!(w.fields[0].text, "100.0 mm");
    }

    #[test]
    fn units_are_not_set_on_a_read_only_project_nor_with_too_many_decimals() {
        let dir = Scratch::new("project-units-refused");
        let mut doc = Document::new();
        doc.set_mechanical(&fresh().mech, &Settings::defaults().mechanical)
            .unwrap();
        doc.set("thermal", true, b"something newer".to_vec())
            .unwrap();
        let path = dir.0.join("newer.phoenixproj");
        std::fs::write(&path, doc.to_bytes()).unwrap();
        let mut w = fresh();
        assert!(w.open(&path) && w.read_only);
        let before = w.fields[0].text.clone();
        assert!(!w.set_project_units(Some(ProjectUnits {
            unit: Unit::Inch,
            decimals: 3
        })));
        assert_eq!(w.fields[0].text, before);
        assert_eq!(w.project_units(), None);
        let mut v = fresh();
        assert!(!v.set_project_units(Some(ProjectUnits {
            unit: Unit::Inch,
            decimals: MAX_UNIT_DECIMALS + 1
        })));
        assert!(matches!(v.status, Status::Error(_)));
        assert!(!v.dirty);
        assert_eq!(v.fields[0].text, "100.000 mm");
    }

    #[test]
    fn a_new_project_and_an_opened_one_start_without_the_readings_of_the_last() {
        let dir = crate::testfolder::TestFolder::new("readings");
        let file = dir.join("job.phoenixproj");
        let mut w = example();
        assert!(w.save_to(&file), "{:?}", w.status);
        let measure = |w: &mut Window| {
            w.set_measure_tool(MeasureTool::Distance);
            let usb = drawn(w, ViewKind::Plan, [30.0, 0.0, 17.0]);
            let vent = drawn(w, ViewKind::Plan, [52.0, 64.0, 17.0]);
            w.measure_click(ViewKind::Plan, pane(), usb);
            w.measure_click(ViewKind::Plan, pane(), vent);
            w.measure_click(ViewKind::Plan, pane(), usb);
            assert_eq!((w.measurements().len(), w.picked()), (1, 1));
        };
        measure(&mut w);
        w.new_project();
        assert!(w.measurements().is_empty() && w.picked() == 0);
        let mut w = example();
        measure(&mut w);
        assert!(w.open(&file), "{:?}", w.status);
        assert!(w.measurements().is_empty() && w.picked() == 0);
    }

    #[test]
    fn a_new_pattern_of_parts_keeps_the_decimals_of_the_angle_of_the_settings() {
        let (mut w, _) = pattern_window();
        w.ui.new_step.pattern_angle = crate::units::Angle::new(22_500_000_000).unwrap();
        let mut draft = w.part_pattern_draft_new();
        assert_eq!(draft.angle, "22.5");
        draft.kind = "circular".into();
        assert!(w.part_pattern_layout(&draft).is_ok());
    }
}
