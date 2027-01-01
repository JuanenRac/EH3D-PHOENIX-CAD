// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The mechanical model of EH3D-PHOENIX-CAD.
//!
//! * [`Length`]: a length in integer nanometres inside the mechanical range (2^40 nm, about 1100 m,
//!   so a chassis larger than a board is representable: the board model has its own, smaller range);
//! * [`enclosure`]: a parametric box with round, countersunk, counterbored, rectangular and oval holes in its faces (each with the object identity of
//!   the suite, a UUID v7), rounded or chamfered edges, and the structured operations that change it, among them raising the outline of a sketch from a face (extrusion) and cutting it into one (pocket). An operation that is refused leaves the model exactly as it was;
//! * [`scad`]: the model as an OpenSCAD-style script, the same text for the same model;
//! * [`step`]: the model as a STEP file (a boundary representation with the inner space as a void),
//!   the same text for the same model, checked for its structure only;
//! * [`step_import`]: STEP files of solids made of flat faces read into triangles (a prism of a sketch is written by `step::prism_to_step`), with the unit of the file, limits from the settings and what cannot be read refused by the entity and its name;
//! * [`units`]: angles, counts and ratios in integers, exact rounding, and lengths read and shown in mm, um, in and mil;
//! * [`names`]: stable names of the faces, the edges and the walls of the holes, which do not depend on the order of anything;
//! * [`body`]: the recipe of an enclosure (base parameters and ordered steps) with a tip, suppressed steps, the state of each step and an undo and redo history in named transactions;
//! * [`config`]: the settings file, the one place for tuned values (copies kept, undo depth, unit shown, printer compensation, table of screws);
//! * [`printer`]: the profile of a 3D printer and the model for fabrication with compensated holes;
//! * [`store`]: saving a file atomically with numbered copies, and loading a file under a size limit;
//! * [`mass`]: the volume of the material and of the holes, the mass for a density, the centre of mass and the moments of inertia, in integers (pi as a ratio of twelve decimals);
//! * [`mount`]: posts that rise from the floor (made from the mounting holes of a board, with a bore for an insert or a self-tapping screw and an optional foot) and a lid that is screwed onto them, with the checks of collisions and heights;
//! * [`pattern`]: rows, grids and circles of holes with exact positions, batches of operations that apply all or nothing, and the pattern as one step of the history (a hole or a post repeated along a line or round a centre, each position checked like a hole or a post of its own);
//! * [`catalog`]: libraries of parts in a plain text file (profiles cut to a length, screws and angle brackets, with a material each), parts placed in the model by their position, orientation on the axes and cut, the bill of materials with the volume and the mass for the density of the material, and the cut list;
//! * [`assembly`]: simple assemblies of the parts of the catalog: mates that place a part relative to another along one axis (a gap, an alignment or a stack, solved in whole nanometres, a chain solved from its free end, a cycle refused) and the check of which parts share volume (bounding boxes, then the exact shapes of profiles, brackets and screws, with a screw through the hole of a bracket allowed when its shank fits), with a report of the pairs in conflict;
//! * [`nesting`]: the cutting plan of the profiles: the pieces of the cut list fitted into bars with the kerf of the saw and the trimmed ends, longest piece first into the bar with the least room left, with the offcuts and how much of the bars is used;
//! * [`interchange`]: the solids of the model as a Wavefront OBJ file and as a 3MF package (a zip file without compression, the model as XML), in millimetres and with the same bytes for the same model;
//! * [`clearance`]: the check of the room between the placed parts: the pairs that do not touch and are closer than a minimum, from the distance between their bounding boxes compared as squares in integers;
//! * [`placement`]: the table of where the placed parts are with the box of the whole assembly, and an exploded view that pulls the parts away from the middle of the assembly by a percentage;
//! * [`schedule`]: the hole schedule for the person who drills: every hole by face and position with a stable tag, its diameter and shape, and the list of tools grouped by diameter and shape;
//! * [`dxf_import`]: a flat DXF drawing (lines, circles, arcs and polylines with bulges, in any unit) read into the elements of a sketch, with the ends that meet joined into one point and a count of what was left out;
//! * [`sketch_export`]: a sketch as a flat DXF or SVG drawing of its closed outlines (outer outlines and holes on their own layers, lines, arcs and circles kept as such), for a laser or a router;
//! * [`toolpath`]: the path of the centre of a round tool along the outlines of a sketch (off unless a diameter and a side are given), with a warning for every corner, narrow place or outline the tool cannot make;
//! * [`balance`]: the mass of the placed parts and their centre of mass, in integers (exact for profiles, an estimate from the middle of the box for screws and brackets, and the report counts the estimated ones);
//! * [`panels`]: the reports of the window (cutting plan, hole schedule and tools, clearance, placements, mass and centre of mass) as text in the eight languages, the state of their panels and the safe name of the file of a sketch drawing;
//! * [`section`]: the section of the model by a plane across one of the axes, cut from the triangles of every solid (the box, the parts and the turned and swept bodies) into closed outlines with their area, as a DXF or SVG drawing and as a report;
//! * [`titleblock`]: the title block of a drawing (organisation, title, number, revision, author and scale in a table under the box), written into the DXF and SVG drawings when the settings ask for it, with the names of its cells in the eight languages;
//! * [`bom`]: the bill of materials with cost, the placed parts and the turned and swept bodies grouped into lines with quantity, material, mass and the cost worked out from the price of a kilogram of each material in the settings, with a markup, as comma separated values safe to open in a spreadsheet or as text in the eight languages;
//! * [`partlist`]: the list of the placed parts with their properties (kind, material, density, volume, mass, corner and size of the box) and its totals, as comma separated values or as text in the eight languages;
//! * [`revolve`]: the volume, the surface and the mass of the solid that a sketch makes when it is turned about one of its axes (by the theorems of Pappus, with the circular segments of its arcs), refused when the profile crosses the axis;
//! * [`turned`]: a sketch turned about one of its axes kept in the model as a body of its own (its sketch, axis, angle, position and material), with its volume, mass, box, triangles and centre of mass, and its place in the bill, the balance and the files of triangles;
//! * [`sweep`]: the volume and the surface of a profile swept along a path of lines and arcs of a sketch (a bend, a mitred corner, a closed path), by the theorems of Pappus with the first moments of the profile, refused when the path branches or the profile reaches the centre of a bend;
//! * [`swept`]: a profile swept along a path, each a sketch of the project, kept in the model as a body of its own like a turned body, with its volume, mass, box, triangles and centre of mass;
//! * [`fins`]: sets of cooling fins that rise from a face (how many, how thick, how tall, how far apart, where they start and how long they run), checked against the limits of the settings, the edges and the holes of the face and the other sets, and an estimate, marked as one, of the heat they give to still air from a coefficient of the settings;
//! * [`solidquery`]: exact questions about a solid of prisms on the grid of its planes: the thickness of the material along an axis, the walls thinner than a limit, the area of the surface and the centre of mass, in whole nanometres;
//! * [`stlsolid`]: the surface of a solid of prisms as a binary STL file, only the faces with material on one side, joined into rectangles in a fixed order, with the exact volume and area of the rectangles;
//! * [`coordentry`]: points typed as text (`10,5`, `@3,-2`, `20<45`, `@20<45`) placed from the origin or from the last point;
//! * [`graph`]: the graph of dependencies between objects, with a deterministic order of calculation, refused cycles, a recalculation that reuses what did not change, and a Graphviz dump;
//! * [`vars`]: named variables for the master dimensions, the binding of the parameters of an enclosure to them, and families of variants (small, medium, large);
//! * [`expr`]: the language of expressions for the parameters (`2 * wall + 1 mm`, `if(width > 80 mm, 3 mm, 2 mm)`): exact rational numbers of 128 bits with checked overflow, units and angles, functions, limits read from the settings, and errors that say where;
//! * [`parametric`]: the parameters of an enclosure as values, variables or expressions that refer to variables, to constants of the settings and to each other, calculated through the graph of dependencies;
//! * [`datum`]: reference frames with an origin and one of the 24 axis-aligned rotations, and the frame of each face of the box;
//! * [`project`]: the envelope of a project file with a format version, named domains kept byte for byte when unknown, read-only opening when a critical domain is not understood, and migrations from older versions;
//! * [`mechanical`]: the mechanical domain of the project file: the recipe of steps (version 9 when it has a draft, 8 when it has the outlines of sketches, 7 when a variable is not a length, 6 when it has a turned body, version 5 when it has a mate, version 4 when it places a part, version 3 when it has a pattern or cooling fins, version 2 when it has an extrusion or a pocket), the parameters and expressions, and the interface of the board, read again to the same enclosure, with a migration from the domain of the parameters;
//! * [`messages`]: the text of every diagnostic in the eight languages of the suite;
//! * [`fit`]: whether an envelope (the outline of a board and its tallest part) fits inside;
//! * [`sketch`]: the 2D sketch on a face of the box: points, lines, circles, arcs, polylines and rectangles, geometric and dimensional constraints (a dimension may be an expression over the variables), a numeric solver that reports the degrees of freedom left, the constraints that repeat or contradict each other, or that it did not converge, its settings file, the sketch file (the way in and out of a sketch) and the domain `sketch` of the project file, where the sketches of a project are kept;
//! * [`profile`]: the closed outlines of a sketch (chains of lines and arcs and circles, with the holes found by containment), checked for being closed, simple and large enough, with their area; the extrusions and pockets of the enclosure are made from them;
//! * [`projection`], [`drag`] and [`measure`]: the lines of the drawing put on a pane and the way back from a point of the pane to a point of a plane of the model, the picking and the snapping of what is dragged with the mouse, and the distances and angles between points and edges of the model;
//! * [`eh3dfile`] and [`suite_cli`]: the branch `cad` of a `.eh3d` project file of the suite (only this program's branches are written, the others keep their bytes) and the commands that work with it;
//! * [`boardart`] and [`boardfit`]: the board that the branch `pcb` tells (`docs/BOARD_INTERCHANGE.md`), a box made round it, the posts that follow it, the room of its parts and the openings of its connectors, and the posts handed back;
//! * [`flatpanels`], [`select`] and [`paramreport`]: the faces as flat templates in DXF or SVG, selectors over the stable names, and the table of the parameters against their limits;
//! * [`server`] and [`serverfake`]: the way to the EH3D server, a project saved on it as a new version of its file and read back, and the reports of a project sent to it, over the client of the suite (`eh3d-serverclient`), with the keys `server_address`, `server_token`, `server_machine`, `server_timeout_s`, `server_retries`, `server_mdns` and `server_max_answer_mib` in the section `[server]` of the settings and a store in memory for the tests;
//! * [`export`]: writing the script, the STEP file and the text of the fit report to a file chosen from the window, with the checks that nothing is written over a file unless it was ordered, nor over the project that is open;
//! * [`window`], [`scene`], [`history`], [`uiconfig`], [`lang`], [`shot`] and [`browse`]: the state of the window (the tree of the model, the properties, the
//!   views, the history of the changes), the lines it draws, its settings, its texts in the eight languages, the picture mode and the list of files; the window itself is
//!   `gui` (built with `--features gui`).
//!
//! # Example
//!
//! ```
//! use eh3d_phoenix_cad::units::parse_length;
//! use eh3d_phoenix_cad::{Enclosure, EnclosureParams, Length};
//!
//! let mm = |v| Length::from_mm(v).unwrap();
//! let enclosure = Enclosure::new(EnclosureParams {
//!     inner_length: mm(100),
//!     inner_width: mm(60),
//!     inner_height: mm(30),
//!     wall: mm(2),
//!     floor: mm(2),
//!     lid: mm(3),
//!     edge_margin: mm(3),
//!     min_web: mm(2),
//! })
//! .unwrap();
//! // the outer length is the inner one plus two walls
//! assert_eq!(enclosure.params().outer().0, parse_length("104 mm").unwrap());
//! ```
//!
//! Every failure has a stable code `PHOENIX-CAD-<NNN>` ([`CadError::code`], [`REGISTRY`]).
//! The lines of the window are a drawing and decide nothing about the model. The STEP file has not been opened in a CAD program.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod assembly;
pub mod autosave;
pub mod balance;
pub mod boardart;
pub mod boardfit;
pub mod body;
pub mod bolt;
pub mod bom;
pub mod bomcosts;
pub mod brokensection;
pub mod browse;
pub mod catalog;
pub mod changes;
pub mod cjkfont;
pub mod clearance;
pub mod compare;
pub mod config;
pub mod configdiff;
pub mod consent;
pub mod convert;
pub mod coordentry;
pub mod curves;
pub mod datum;
pub mod demould;
pub mod dockui;
pub mod draft;
pub mod drag;
pub mod drawing;
pub mod dxf_import;
pub mod dxf_mesh;
pub mod eh3dfile;
pub mod enclosure;
pub mod export;
pub mod expr;
pub mod featuredag;
pub mod fins;
pub mod fit;
pub mod flatpanels;
pub mod follow;
pub mod glb;
pub mod glbread;
pub mod glbscene;
pub mod graph;
#[cfg(feature = "gui")]
pub mod gui;
pub mod history;
pub mod history_cli;
pub mod idf;
pub mod idf_cli;
pub mod inflate;
pub mod interchange;
pub mod iso286;
pub mod kernel_cli;
pub mod lang;
#[cfg(test)]
mod later_tests;
#[cfg(feature = "gui")]
pub mod linkpane;
pub mod mass;
pub mod measure;
pub mod measurecmd;
pub mod mechanical;
pub mod mesh;
pub mod mesh_cli;
pub mod meshbool;
pub mod meshcheck;
pub mod meshops;
pub mod meshprint;
pub mod messages;
pub mod modelview;
pub mod mount;
pub mod names;
pub mod nesting;
pub mod off;
pub mod ordersheet;
pub mod outside;
pub mod panels;
pub mod parametric;
pub mod paramreport;
pub mod partlist;
pub mod partpattern;
pub mod pattern;
pub mod pdf;
pub mod placement;
pub mod plans;
pub mod plans_cli;
pub mod ply;
pub mod printer;
pub mod prism;
pub mod profile;
pub mod project;
pub mod projection;
#[cfg(test)]
mod readerfuzz;
pub mod revolve;
pub mod roundedge;
pub mod scad;
pub mod scene;
pub mod schedule;
pub mod script;
pub mod section;
pub mod select;
pub mod server;
pub mod server_cli;
pub mod servercad;
pub mod serverfake;
pub mod settingsedit;
pub mod shapes;
pub mod shop_cli;
pub mod shopcalc;
pub mod shot;
pub mod signing;
pub mod sketch;
pub mod sketch_export;
pub mod sketch_ui;
pub mod sketchcheck;
pub mod sketchinfo;
pub mod solid;
pub mod solidquery;
#[cfg(test)]
mod standing_tests;
pub mod step;
mod step_curved;
pub mod step_faceted;
pub mod step_import;
pub mod step_round;
pub mod step_spline;
pub mod stlread;
pub mod stlsolid;
pub mod store;
pub mod suite_cli;
pub mod suitewin;
pub mod svg_import;
pub mod sweep;
pub mod swept;
pub mod symbols;
pub mod templates;
#[cfg(test)]
mod testfolder;
pub mod thread;
pub mod threemf;
pub mod titleblock;
pub mod tolstack;
pub mod toolbox;
pub mod toolpath;
pub mod tools_cli;
pub mod triangulate;
pub mod turned;
pub mod uiconfig;
pub mod units;
pub mod userkeys;
pub mod variants;
pub mod variants_cli;
pub mod vars;
pub mod window;
pub mod zipread;

pub use enclosure::{
    Edging, Enclosure, EnclosureParams, Face, Feature, FeatureKind, Hole, HoleStyle, Id, Operation,
    Treatment,
};
pub use fins::{FinAxis, FinSet};
pub use fit::{check_fit, Envelope, FitReport};
pub use mount::{Lid, LidFixing, Post};

use std::fmt;

/// The largest absolute value of a length, in nanometres (2^40).
pub const LENGTH_LIMIT_NM: i64 = 1 << 40;

/// A length in integer nanometres, strictly inside plus or minus [`LENGTH_LIMIT_NM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Length(i64);

impl Length {
    /// Zero.
    pub const ZERO: Length = Length(0);

    /// A length from nanometres, refused when it is outside the range.
    pub fn new(nm: i64) -> Result<Length, CadError> {
        if nm > -LENGTH_LIMIT_NM && nm < LENGTH_LIMIT_NM {
            Ok(Length(nm))
        } else {
            Err(CadError::LengthOutOfRange(nm))
        }
    }

    /// A length from micrometres.
    pub fn from_um(um: i64) -> Result<Length, CadError> {
        Length::new(
            um.checked_mul(1_000)
                .ok_or(CadError::LengthOutOfRange(um))?,
        )
    }

    /// A length from whole millimetres.
    pub fn from_mm(mm: i64) -> Result<Length, CadError> {
        Length::new(
            mm.checked_mul(1_000_000)
                .ok_or(CadError::LengthOutOfRange(mm))?,
        )
    }

    /// The value in nanometres.
    pub fn get(self) -> i64 {
        self.0
    }

    /// The sum, refused when it leaves the range.
    pub fn checked_add(self, other: Length) -> Result<Length, CadError> {
        Length::new(self.0 + other.0)
    }

    /// The difference, refused when it leaves the range.
    pub fn checked_sub(self, other: Length) -> Result<Length, CadError> {
        Length::new(self.0 - other.0)
    }
}

/// Why a model or an operation is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CadError {
    /// A length is outside the mechanical range.
    LengthOutOfRange(i64),
    /// A parameter that must be positive is not.
    NotPositive(&'static str),
    /// A hole does not lie inside its face with the margin from the edge.
    HoleOutsideFace(String),
    /// Two holes of one face are closer than the minimum web.
    HolesOverlap(String, String),
    /// A hole id is used twice, or an operation names a hole that does not exist.
    HoleId(eh3d_container::ObjectId),
    /// An angle is outside the range of angles.
    AngleOutOfRange(i64),
    /// A count or a ratio is outside its range.
    ValueOutOfRange(&'static str),
    /// A text with a number and a unit is not understood.
    UnitText(String),
    /// An integer calculation would overflow, or divides by zero.
    Overflow(&'static str),
    /// A name of a face, edge or hole wall that does not exist or is not written in the canonical way.
    Reference(String),
    /// A settings file or value that is not valid.
    Config(String),
    /// A file could not be read or written, or is larger than allowed.
    Io(String),
    /// A dependency that would make an object depend on itself.
    Cycle(String),
    /// A name or an id that no object, variable or domain has.
    UnknownName(String),
    /// A name or an id that is already taken.
    Duplicate(String),
    /// An object that others still depend on.
    InUse(String),
    /// A name of a variable or a variant that is not a plain word.
    InvalidName(String),
    /// A project file that is not well formed, too large or of a newer version.
    Format(String),
    /// A treatment of the edges that does not fit the box.
    Edging(String),
    /// A hole shape (countersink, counterbore, rectangle or slot) that does not fit its hole or
    /// the material.
    HoleStyle(String),
    /// A screw size that is not in the table of screws.
    Screw(String),
    /// A shape of the model that an export does not draw yet.
    NotExported(String),
    /// An expression that is not written in the language: `pos` is the column, counted from 0.
    ExprSyntax {
        /// Where the problem is.
        pos: usize,
        /// What is wrong.
        why: String,
    },
    /// An expression that cannot be calculated (a length added to a number, a division by zero,
    /// a square root that is not exact).
    ExprEval {
        /// Where the problem is.
        pos: usize,
        /// What is wrong.
        why: String,
    },
    /// An expression that goes beyond a limit of the settings (length, depth, steps, exponent).
    ExprLimit {
        /// Where the limit was reached.
        pos: usize,
        /// Which limit.
        what: &'static str,
    },
    /// An expression whose arithmetic does not fit in the numbers used.
    ExprOverflow {
        /// Where it happened.
        pos: usize,
    },
    /// A post whose sizes do not make a post.
    PostShape(String),
    /// A post that meets a wall, another post or a hole in the floor.
    PostPlace(String),
    /// A post that is not lower than the space above it.
    PostHeight(String),
    /// A fixing of the lid that does not fit the box.
    LidFixing(String),
    /// An element of a sketch that does not hold together (a line between two points that are
    /// not points, a circle without a positive radius, a point outside the plane).
    SketchElement(String),
    /// A constraint of a sketch about elements of the wrong kind, tied to itself, or with a
    /// dimension that is not valid.
    SketchConstraint(String),
    /// A sketch with constraints that repeat or contradict each other.
    SketchOverConstrained(String),
    /// A sketch that the solver could not bring to a solution.
    SketchNoConvergence(String),
    /// A sketch file that is not valid.
    SketchFile(String),
    /// A profile that cannot be taken from a sketch: not closed, crossing itself, too small.
    Profile(String),
    /// An extrusion or a pocket that does not fit the box.
    Feature(String),
    /// A measurement that cannot be made: an edge or a leg of an angle with no length, or too
    /// few or the wrong kind of references.
    Measure(String),
    /// A hole or a post that cannot be dragged where the pointer is: the view does not show where
    /// it is on the plane of the object.
    Drag(String),
    /// A file that is not written because one is already there and nothing ordered to write over
    /// it; the name of the file.
    ExportExists(String),
    /// A file that cannot be written from the window: a name that belongs to a project or a
    /// sketch, the project that is open, a folder, a folder that does not exist, a text larger
    /// than the settings allow or a writing that failed.
    Export(String),
    /// A pattern of holes or posts that is not valid: fewer than two positions, more than the
    /// settings allow, a step of nothing, or a change to one position of a pattern.
    Pattern(String),
    /// A set of cooling fins that does not fit: too many, too thin, too tall for their thickness,
    /// too close together, outside the face, in the way of a hole or of another set.
    Fins(String),
    /// A library file of parts that is not valid: not a library, of a newer version, a line that
    /// is not understood, a part that does not hold together, too large.
    Library(String),
    /// A part placed in the model that is not valid: a cut outside the bar, a cut on a part that is
    /// not a profile, too far away, sharing volume with another profile, a material that has no
    /// density, or more parts than the settings allow.
    Part(String),
    /// A mate that cannot be solved: it names a part that is not in the model, joins a part to
    /// itself, places a part twice along one axis, makes a cycle with other mates, leaves a part
    /// outside the range of lengths or puts the middles of two parts half a nanometre apart, or
    /// there are more mates than the settings allow.
    Mate(String),
    /// Parts that share volume: the pairs in conflict, as the check of the assembly reports them.
    Interference(String),
    /// A shape the solid of the STL file cannot be made of: a rounded or chamfered edge around the
    /// lid or the floor, a hole or a shape that is not where the material is, shapes that cross.
    MeshShape(String),
    /// A solid that does not match the model: a surface that is not closed, or a volume of the
    /// triangles that differs from the exact volume by more than the settings allow.
    MeshCheck(String),
    /// A solid or a drawing larger than the settings allow: more triangles or more entities.
    ExportLimit(String),
    /// A history of features that is not valid: a file that is not one, an operation or a
    /// reference that does not exist, the wrong number of inputs, a name used twice, more
    /// nodes than the settings allow.
    History(String),
    /// A node of the history whose operation could not be built: a size that is not
    /// positive, a value that is not a length, a result outside the range of lengths.
    FeatureFailed(String),
    /// A solid of aligned prisms beyond the limits of the settings.
    PrismLimit(String),
    /// A drawing sheet that is not valid: a file that is not one, a format, a scale, a layer or a
    /// view that does not exist, a layer that is locked, a view that cannot be made or does not fit
    /// the sheet, more records than the settings allow.
    Plan(String),
    /// A dimension whose references are gone: the node of the history or the element of the sketch it
    /// was tied to no longer exists, or has no solid.
    PlanOrphan(String),
    /// A dimension that cannot be made: the wrong number of references, faces across different axes,
    /// a kind of dimension that the view cannot show, lines that are parallel.
    PlanDim(String),
    /// A balloon whose part is not in the bill of the history.
    PlanBalloon(String),
    /// A tolerance of a dimension that is not valid: a class that is not in the table, a hole class
    /// over a hole class, a size outside the table, deviations the wrong way round, a tolerance on
    /// an angle.
    PlanTol(String),
    /// A section or a detail view that is not valid: letters used twice, a view of the line of the
    /// cut that is not there, a detail of a view that comes after it, a shape without size, a cut
    /// that the view it is drawn in cannot show.
    PlanSection(String),
    /// A revision of the table that is not valid: out of order, with a text of more than one line,
    /// or more revisions than the settings allow.
    PlanRevision(String),
    /// A broken view that is not valid: a range that is empty or lies outside the picture, a break
    /// of a view that cannot have one (a section, a detail, a sketch or the isometric view), a
    /// detail of a broken view, or a broken view that does not fit the frame of the sheet.
    PlanBreak(String),
    /// A note that is not valid: a text that is empty, longer than one line or longer than the
    /// settings allow, an anchor that is not there, or more notes than the settings allow.
    PlanNote(String),
    /// An attribute of an object that is not valid: a key or a value with a character the settings
    /// do not allow, one that is too long, a key twice, or more attributes than the settings allow.
    PlanAttr(String),
    /// A `.eh3d` file the shared format refuses: damaged, of a newer version, sealed or written by another program; the text carries the `EH3D-PKG` code.
    SuiteFile(String),
    /// A branch that is needed and is not there, is encrypted or has a newer format.
    SuiteBranch(String),
    /// An artifact `outline2d` that is not JSON, of another version or units, or with a value out of its range.
    BoardArtifact(String),
    /// A text that is not a selector of faces, edges or holes.
    Selector(String),
    /// Sizes that cannot make a box round a board.
    BoardFit(String),
    /// A sheet narrower than a face of the box, or a negative gap.
    FlatLayout(String),
    /// A STEP solid whose faces leave the side of the material undecided or on the wrong side.
    StepSide(String),
    /// A STEP face on a sphere or a torus that is not read as a whole or is not valid.
    StepRound(String),
    /// A STEP B-spline curve or surface whose degree, knots, weights or place do not make a curve or surface.
    StepSpline(String),
    /// A STEP B-spline curve or surface that goes over a limit of the settings.
    StepSplineLimit(String),
    /// A script that is off, has a line that is not in the language or names something that is not there.
    Script(String),
    /// A script that goes over a limit of the settings (its size, its steps, its loops).
    ScriptLimit(String),
}

impl CadError {
    /// The stable code.
    pub fn code(&self) -> &'static str {
        match self {
            CadError::LengthOutOfRange(_) => "PHOENIX-CAD-001",
            CadError::NotPositive(_) => "PHOENIX-CAD-002",
            CadError::HoleOutsideFace(_) => "PHOENIX-CAD-003",
            CadError::HolesOverlap(_, _) => "PHOENIX-CAD-004",
            CadError::HoleId(_) => "PHOENIX-CAD-005",
            CadError::AngleOutOfRange(_) => "PHOENIX-CAD-006",
            CadError::ValueOutOfRange(_) => "PHOENIX-CAD-007",
            CadError::UnitText(_) => "PHOENIX-CAD-008",
            CadError::Overflow(_) => "PHOENIX-CAD-009",
            CadError::Reference(_) => "PHOENIX-CAD-010",
            CadError::Config(_) => "PHOENIX-CAD-011",
            CadError::Io(_) => "PHOENIX-CAD-012",
            CadError::Cycle(_) => "PHOENIX-CAD-013",
            CadError::UnknownName(_) => "PHOENIX-CAD-014",
            CadError::Duplicate(_) => "PHOENIX-CAD-015",
            CadError::InUse(_) => "PHOENIX-CAD-016",
            CadError::InvalidName(_) => "PHOENIX-CAD-017",
            CadError::Format(_) => "PHOENIX-CAD-018",
            CadError::Edging(_) => "PHOENIX-CAD-019",
            CadError::HoleStyle(_) => "PHOENIX-CAD-020",
            CadError::Screw(_) => "PHOENIX-CAD-021",
            CadError::NotExported(_) => "PHOENIX-CAD-022",
            CadError::ExprSyntax { .. } => "PHOENIX-CAD-023",
            CadError::ExprEval { .. } => "PHOENIX-CAD-024",
            CadError::ExprLimit { .. } => "PHOENIX-CAD-025",
            CadError::ExprOverflow { .. } => "PHOENIX-CAD-026",
            CadError::PostShape(_) => "PHOENIX-CAD-027",
            CadError::PostPlace(_) => "PHOENIX-CAD-028",
            CadError::PostHeight(_) => "PHOENIX-CAD-029",
            CadError::LidFixing(_) => "PHOENIX-CAD-030",
            CadError::SketchElement(_) => "PHOENIX-CAD-031",
            CadError::SketchConstraint(_) => "PHOENIX-CAD-032",
            CadError::SketchOverConstrained(_) => "PHOENIX-CAD-033",
            CadError::SketchNoConvergence(_) => "PHOENIX-CAD-034",
            CadError::SketchFile(_) => "PHOENIX-CAD-035",
            CadError::Profile(_) => "PHOENIX-CAD-036",
            CadError::Feature(_) => "PHOENIX-CAD-037",
            CadError::Measure(_) => "PHOENIX-CAD-038",
            CadError::Drag(_) => "PHOENIX-CAD-039",
            CadError::ExportExists(_) => "PHOENIX-CAD-040",
            CadError::Export(_) => "PHOENIX-CAD-041",
            CadError::Pattern(_) => "PHOENIX-CAD-042",
            CadError::Fins(_) => "PHOENIX-CAD-043",
            CadError::Library(_) => "PHOENIX-CAD-044",
            CadError::Part(_) => "PHOENIX-CAD-045",
            CadError::Mate(_) => "PHOENIX-CAD-046",
            CadError::Interference(_) => "PHOENIX-CAD-047",
            CadError::MeshShape(_) => "PHOENIX-CAD-048",
            CadError::MeshCheck(_) => "PHOENIX-CAD-049",
            CadError::ExportLimit(_) => "PHOENIX-CAD-050",
            CadError::History(_) => "PHOENIX-CAD-051",
            CadError::FeatureFailed(_) => "PHOENIX-CAD-052",
            CadError::PrismLimit(_) => "PHOENIX-CAD-053",
            CadError::Plan(_) => "PHOENIX-CAD-054",
            CadError::PlanOrphan(_) => "PHOENIX-CAD-055",
            CadError::PlanDim(_) => "PHOENIX-CAD-056",
            CadError::PlanBalloon(_) => "PHOENIX-CAD-057",
            CadError::PlanTol(_) => "PHOENIX-CAD-058",
            CadError::PlanSection(_) => "PHOENIX-CAD-059",
            CadError::PlanRevision(_) => "PHOENIX-CAD-060",
            CadError::PlanBreak(_) => "PHOENIX-CAD-061",
            CadError::PlanNote(_) => "PHOENIX-CAD-062",
            CadError::PlanAttr(_) => "PHOENIX-CAD-063",
            CadError::SuiteFile(_) => "PHOENIX-CAD-064",
            CadError::SuiteBranch(_) => "PHOENIX-CAD-065",
            CadError::BoardArtifact(_) => "PHOENIX-CAD-066",
            CadError::Selector(_) => "PHOENIX-CAD-067",
            CadError::BoardFit(_) => "PHOENIX-CAD-068",
            CadError::FlatLayout(_) => "PHOENIX-CAD-069",
            CadError::StepSide(_) => "PHOENIX-CAD-070",
            CadError::StepRound(_) => "PHOENIX-CAD-071",
            CadError::StepSpline(_) => "PHOENIX-CAD-072",
            CadError::StepSplineLimit(_) => "PHOENIX-CAD-073",
            CadError::Script(_) => "PHOENIX-CAD-074",
            CadError::ScriptLimit(_) => "PHOENIX-CAD-075",
        }
    }
}

impl fmt::Display for CadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let title = REGISTRY
            .iter()
            .find(|(c, _)| *c == self.code())
            .map_or("", |(_, t)| *t);
        match self {
            CadError::LengthOutOfRange(v) => write!(f, "{title}: {v} nm"),
            CadError::NotPositive(what) => write!(f, "{title}: {what}"),
            CadError::HoleOutsideFace(h) => write!(f, "{title}: hole {h}"),
            CadError::HolesOverlap(a, b) => write!(f, "{title}: holes {a} and {b}"),
            CadError::HoleId(id) => write!(f, "{title}: {id}"),
            CadError::AngleOutOfRange(v) => write!(f, "{title}: {v} nano-degrees"),
            CadError::ValueOutOfRange(what) => write!(f, "{title}: {what}"),
            CadError::UnitText(text) => write!(f, "{title}: {text:?}"),
            CadError::Overflow(what) => write!(f, "{title}: {what}"),
            CadError::Reference(name) => write!(f, "{title}: {name:?}"),
            CadError::Config(why) => write!(f, "{title}: {why}"),
            CadError::Io(why) => write!(f, "{title}: {why}"),
            CadError::Cycle(what) => write!(f, "{title}: {what}"),
            CadError::UnknownName(what) => write!(f, "{title}: {what}"),
            CadError::Duplicate(what) => write!(f, "{title}: {what}"),
            CadError::InUse(what) => write!(f, "{title}: {what}"),
            CadError::InvalidName(what) => write!(f, "{title}: {what:?}"),
            CadError::Format(why) => write!(f, "{title}: {why}"),
            CadError::Edging(why) => write!(f, "{title}: {why}"),
            CadError::HoleStyle(why) => write!(f, "{title}: {why}"),
            CadError::Screw(name) => write!(f, "{title}: {name:?}"),
            CadError::NotExported(what) => write!(f, "{title}: {what}"),
            CadError::ExprSyntax { pos, why } | CadError::ExprEval { pos, why } => {
                write!(f, "{title}: {why} (column {})", pos + 1)
            }
            CadError::ExprLimit { pos, what } => {
                write!(f, "{title}: {what} (column {})", pos + 1)
            }
            CadError::ExprOverflow { pos } => write!(f, "{title} (column {})", pos + 1),
            CadError::PostShape(why)
            | CadError::PostPlace(why)
            | CadError::PostHeight(why)
            | CadError::LidFixing(why)
            | CadError::SketchElement(why)
            | CadError::SketchConstraint(why)
            | CadError::SketchOverConstrained(why)
            | CadError::SketchNoConvergence(why)
            | CadError::SketchFile(why)
            | CadError::Profile(why)
            | CadError::Feature(why)
            | CadError::Measure(why)
            | CadError::Drag(why)
            | CadError::ExportExists(why)
            | CadError::Export(why)
            | CadError::Pattern(why)
            | CadError::Fins(why)
            | CadError::Library(why)
            | CadError::Part(why)
            | CadError::Mate(why)
            | CadError::Interference(why)
            | CadError::MeshShape(why)
            | CadError::MeshCheck(why)
            | CadError::ExportLimit(why)
            | CadError::History(why)
            | CadError::FeatureFailed(why)
            | CadError::PrismLimit(why)
            | CadError::Plan(why)
            | CadError::PlanOrphan(why)
            | CadError::PlanDim(why)
            | CadError::PlanBalloon(why)
            | CadError::PlanTol(why)
            | CadError::PlanSection(why)
            | CadError::PlanRevision(why)
            | CadError::PlanBreak(why)
            | CadError::PlanNote(why)
            | CadError::PlanAttr(why)
            | CadError::SuiteFile(why)
            | CadError::SuiteBranch(why)
            | CadError::BoardArtifact(why)
            | CadError::Selector(why)
            | CadError::BoardFit(why)
            | CadError::FlatLayout(why)
            | CadError::StepSide(why)
            | CadError::StepRound(why)
            | CadError::StepSpline(why)
            | CadError::StepSplineLimit(why)
            | CadError::Script(why)
            | CadError::ScriptLimit(why) => write!(f, "{title}: {why}"),
        }
    }
}

impl std::error::Error for CadError {}

/// Every code with its title, in order.
pub const REGISTRY: &[(&str, &str)] = &[
    ("PHOENIX-CAD-001", "Length outside the mechanical range"),
    ("PHOENIX-CAD-002", "Parameter is not positive"),
    ("PHOENIX-CAD-003", "Hole outside its face"),
    ("PHOENIX-CAD-004", "Holes too close"),
    ("PHOENIX-CAD-005", "Hole or post id used twice or unknown"),
    ("PHOENIX-CAD-006", "Angle outside the range"),
    ("PHOENIX-CAD-007", "Count or ratio outside its range"),
    ("PHOENIX-CAD-008", "Number with a unit not understood"),
    ("PHOENIX-CAD-009", "Integer calculation overflows"),
    (
        "PHOENIX-CAD-010",
        "Reference to an element that does not exist",
    ),
    ("PHOENIX-CAD-011", "Settings not valid"),
    ("PHOENIX-CAD-012", "File cannot be read or written"),
    ("PHOENIX-CAD-013", "Dependency cycle"),
    ("PHOENIX-CAD-014", "Unknown name or id"),
    ("PHOENIX-CAD-015", "Name or id already used"),
    ("PHOENIX-CAD-016", "Object still in use"),
    ("PHOENIX-CAD-017", "Name not valid"),
    ("PHOENIX-CAD-018", "Project file not valid"),
    ("PHOENIX-CAD-019", "Edge treatment not valid"),
    ("PHOENIX-CAD-020", "Hole shape not valid"),
    ("PHOENIX-CAD-021", "Screw size not in the table"),
    ("PHOENIX-CAD-022", "Shape not drawn by this export"),
    ("PHOENIX-CAD-023", "Expression not valid"),
    ("PHOENIX-CAD-024", "Expression cannot be evaluated"),
    ("PHOENIX-CAD-025", "Expression limit exceeded"),
    ("PHOENIX-CAD-026", "Expression arithmetic overflows"),
    ("PHOENIX-CAD-027", "Post shape not valid"),
    ("PHOENIX-CAD-028", "Post meets a wall, a post or a hole"),
    ("PHOENIX-CAD-029", "Post too high for the space above it"),
    ("PHOENIX-CAD-030", "Lid fixing not valid"),
    ("PHOENIX-CAD-031", "Sketch element not valid"),
    ("PHOENIX-CAD-032", "Sketch constraint not valid"),
    ("PHOENIX-CAD-033", "Sketch over-constrained"),
    ("PHOENIX-CAD-034", "Sketch solver did not converge"),
    ("PHOENIX-CAD-035", "Sketch file not valid"),
    ("PHOENIX-CAD-036", "Profile of the sketch not valid"),
    ("PHOENIX-CAD-037", "Extrusion or pocket not valid"),
    ("PHOENIX-CAD-038", "Measurement not valid"),
    ("PHOENIX-CAD-039", "Drag not possible"),
    ("PHOENIX-CAD-040", "File exists and was not written over"),
    ("PHOENIX-CAD-041", "Export not possible"),
    ("PHOENIX-CAD-042", "Pattern not valid"),
    ("PHOENIX-CAD-043", "Cooling fins not valid"),
    ("PHOENIX-CAD-044", "Library of parts not valid"),
    ("PHOENIX-CAD-045", "Part not valid"),
    ("PHOENIX-CAD-046", "Assembly not valid"),
    ("PHOENIX-CAD-047", "Parts interfere"),
    ("PHOENIX-CAD-048", "Shape the solid cannot be made of"),
    ("PHOENIX-CAD-049", "Solid does not match the model"),
    ("PHOENIX-CAD-050", "Export above the limits"),
    ("PHOENIX-CAD-051", "History of features not valid"),
    ("PHOENIX-CAD-052", "Feature could not be built"),
    ("PHOENIX-CAD-053", "Solid of prisms beyond the limits"),
    ("PHOENIX-CAD-054", "Drawing sheet not valid"),
    ("PHOENIX-CAD-055", "Dimension without the thing it measures"),
    ("PHOENIX-CAD-056", "Dimension not valid"),
    ("PHOENIX-CAD-057", "Balloon without its part"),
    ("PHOENIX-CAD-058", "Tolerance not valid"),
    ("PHOENIX-CAD-059", "Section or detail not valid"),
    ("PHOENIX-CAD-060", "Revision not valid"),
    ("PHOENIX-CAD-061", "Broken view not valid"),
    ("PHOENIX-CAD-062", "Note not valid"),
    ("PHOENIX-CAD-063", "Attribute not valid"),
    ("PHOENIX-CAD-064", "Project file of the suite refused"),
    ("PHOENIX-CAD-065", "Branch of the suite file not usable"),
    ("PHOENIX-CAD-066", "Board data not valid"),
    ("PHOENIX-CAD-067", "Selector not valid"),
    ("PHOENIX-CAD-068", "Board does not fit the box"),
    ("PHOENIX-CAD-069", "Flat layout not possible"),
    (
        "PHOENIX-CAD-070",
        "STEP solid with the material on an undecided side",
    ),
    ("PHOENIX-CAD-071", "STEP round face not read as a whole"),
    (
        "PHOENIX-CAD-072",
        "STEP B-spline curve or surface not valid",
    ),
    ("PHOENIX-CAD-073", "STEP B-spline beyond the limits"),
    ("PHOENIX-CAD-074", "Script not valid or not allowed"),
    ("PHOENIX-CAD-075", "Script beyond the limits"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_have_their_own_larger_range() {
        assert!(Length::new(LENGTH_LIMIT_NM - 1).is_ok());
        assert!(Length::new(-(LENGTH_LIMIT_NM - 1)).is_ok());
        assert_eq!(
            Length::new(LENGTH_LIMIT_NM),
            Err(CadError::LengthOutOfRange(LENGTH_LIMIT_NM))
        );
        // a chassis of 5 m is far beyond the 2^30 nm of the board model and fine here
        assert!(Length::from_mm(5_000).is_ok());
        assert!(Length::from_mm(i64::MAX).is_err());
        assert!(Length::from_um(i64::MAX).is_err());
        let a = Length::from_mm(1).unwrap();
        assert_eq!(a.checked_add(a).unwrap().get(), 2_000_000);
        assert_eq!(a.checked_sub(a).unwrap(), Length::ZERO);
    }

    #[test]
    fn the_codes_are_unique_well_formed_and_documented() {
        let mut seen = std::collections::BTreeSet::new();
        let doc = include_str!("../../../docs/ERROR_CODES.md");
        for (code, title) in REGISTRY {
            let parts: Vec<&str> = code.split('-').collect();
            assert_eq!((parts.len(), parts[0], parts[1]), (3, "PHOENIX", "CAD"));
            assert!(parts[2].len() == 3 && parts[2].bytes().all(|b| b.is_ascii_digit()));
            assert!(seen.insert(*code));
            let row = doc
                .lines()
                .find(|l| l.starts_with(&format!("| {code} |")))
                .unwrap_or_else(|| panic!("{code} is not documented"));
            assert!(row.contains(title), "{code}: {row}");
        }
    }

    /// Regressions: each of these once looked like a place where a rule could slip.
    #[test]
    fn a_hole_exactly_at_the_margin_is_accepted_and_one_nanometre_nearer_is_refused() {
        let mm = |v| Length::from_mm(v).unwrap();
        let mut e = Enclosure::new(EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(3),
            min_web: mm(2),
        })
        .unwrap();
        let hole = |u: i64| Hole {
            name: "edge".into(),
            face: Face::Front,
            u: Length::new(u).unwrap(),
            v: mm(17),
            diameter: mm(6),
            style: crate::enclosure::HoleStyle::Plain,
        };
        let id = eh3d_container::ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap();
        let before = e.clone();
        assert!(e
            .apply(Operation::AddHole {
                id,
                hole: hole(6_000_000 - 1)
            })
            .is_err());
        assert_eq!(e, before);
        assert!(e
            .apply(Operation::AddHole {
                id,
                hole: hole(6_000_000)
            })
            .is_ok());
    }

    #[test]
    fn removing_the_same_hole_twice_is_an_error_the_second_time() {
        let mm = |v| Length::from_mm(v).unwrap();
        let mut e = Enclosure::new(EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(3),
            min_web: mm(2),
        })
        .unwrap();
        let id = eh3d_container::ObjectId::from_parts(1_700_000_000_000, 1, 1).unwrap();
        e.apply(Operation::AddHole {
            id,
            hole: Hole {
                name: "a".into(),
                face: Face::Top,
                u: mm(50),
                v: mm(30),
                diameter: mm(6),
                style: crate::enclosure::HoleStyle::Plain,
            },
        })
        .unwrap();
        assert!(e.apply(Operation::RemoveHole { id }).is_ok());
        assert_eq!(
            e.apply(Operation::RemoveHole { id }).unwrap_err(),
            CadError::HoleId(id)
        );
    }

    #[test]
    fn what_is_shown_in_any_unit_can_be_read_back_to_the_same_length() {
        use crate::units::{format_length, parse_length, Unit};
        for nm in [
            0i64,
            1,
            -1,
            1_587_500,
            25_400_000,
            -999_999_999,
            123_456_789_012,
        ] {
            let l = Length::new(nm).unwrap();
            for (unit, decimals) in [
                (Unit::Nanometre, 0),
                (Unit::Micrometre, 3),
                (Unit::Millimetre, 6),
                (Unit::Centimetre, 7),
                (Unit::Metre, 9),
            ] {
                // these decimals show every nanometre exactly in the unit
                let text = format_length(l, unit, decimals);
                assert_eq!(parse_length(&text).unwrap(), l, "{text}");
            }
        }
    }

    #[test]
    fn every_error_has_a_registered_code_and_a_message() {
        let errors = [
            CadError::LengthOutOfRange(1),
            CadError::NotPositive("wall"),
            CadError::HoleOutsideFace("a".into()),
            CadError::HolesOverlap("a".into(), "b".into()),
            CadError::HoleId(eh3d_container::ObjectId::from_parts(1, 2, 3).unwrap()),
            CadError::AngleOutOfRange(1),
            CadError::ValueOutOfRange("count"),
            CadError::UnitText("x".into()),
            CadError::Overflow("scale"),
            CadError::Reference("box:face:x".into()),
            CadError::Config("line 1".into()),
            CadError::Io("disk".into()),
            CadError::Cycle("x".into()),
            CadError::UnknownName("x".into()),
            CadError::Duplicate("x".into()),
            CadError::InUse("x".into()),
            CadError::InvalidName("x y".into()),
            CadError::Format("cut".into()),
            CadError::Edging("too big".into()),
            CadError::HoleStyle("deep".into()),
            CadError::Screw("M99".into()),
            CadError::NotExported("countersink".into()),
            CadError::ExprSyntax {
                pos: 3,
                why: "a value was expected".into(),
            },
            CadError::ExprEval {
                pos: 0,
                why: "division by zero".into(),
            },
            CadError::ExprLimit {
                pos: 9,
                what: "depth",
            },
            CadError::ExprOverflow { pos: 4 },
            CadError::PostShape("bore".into()),
            CadError::PostPlace("wall".into()),
            CadError::PostHeight("lid".into()),
            CadError::LidFixing("inset".into()),
            CadError::SketchElement("e1".into()),
            CadError::SketchConstraint("c1".into()),
            CadError::SketchOverConstrained("c1 c2".into()),
            CadError::SketchNoConvergence("100 steps".into()),
            CadError::SketchFile("line 3".into()),
            CadError::Profile("open".into()),
            CadError::Feature("depth".into()),
            CadError::Measure("edge".into()),
            CadError::Drag("view".into()),
            CadError::ExportExists("a.scad".into()),
            CadError::Export("folder".into()),
            CadError::Pattern("count".into()),
            CadError::Fins("thickness".into()),
            CadError::Library("line 2".into()),
            CadError::Part("cut".into()),
            CadError::Mate("cycle".into()),
            CadError::Interference("pairs".into()),
            CadError::MeshShape("rim".into()),
            CadError::MeshCheck("open".into()),
            CadError::ExportLimit("triangles".into()),
            CadError::History("node".into()),
            CadError::FeatureFailed("size".into()),
            CadError::PrismLimit("cells".into()),
            CadError::Plan("view".into()),
            CadError::PlanOrphan("node".into()),
            CadError::PlanDim("axes".into()),
            CadError::PlanBalloon("part".into()),
            CadError::PlanTol("class".into()),
            CadError::PlanSection("label".into()),
            CadError::PlanRevision("order".into()),
            CadError::PlanBreak("range".into()),
            CadError::PlanNote("text".into()),
            CadError::PlanAttr("key".into()),
            CadError::SuiteFile("x".into()),
            CadError::SuiteBranch("x".into()),
            CadError::BoardArtifact("x".into()),
            CadError::Selector("x".into()),
            CadError::BoardFit("x".into()),
            CadError::FlatLayout("x".into()),
            CadError::StepSide("x".into()),
            CadError::StepRound("x".into()),
            CadError::StepSpline("x".into()),
            CadError::StepSplineLimit("x".into()),
            CadError::Script("x".into()),
            CadError::ScriptLimit("x".into()),
        ];
        for e in errors {
            assert!(REGISTRY.iter().any(|(c, _)| *c == e.code()));
            assert!(e
                .to_string()
                .starts_with(REGISTRY.iter().find(|(c, _)| *c == e.code()).unwrap().1));
        }
    }
}
