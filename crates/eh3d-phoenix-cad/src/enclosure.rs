// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/enclosure.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A parametric enclosure and the operations that change it.
//!
//! The box has an inner space of `inner_length` (X) by `inner_width` (Y) by `inner_height` (Z),
//! walls of `wall`, a floor of `floor` below and a lid of `lid` above, so the outer box is
//! `inner_length + 2 wall` by `inner_width + 2 wall` by `inner_height + floor + lid`.
//!
//! Holes are in one face, placed by the position of their centre measured from the lower
//! left corner of the face as seen from outside (`u` to the right, `v` up). A hole is round unless
//! its [`HoleStyle`] says otherwise (countersunk, counterbored, rectangular or oval). A hole must
//! lie inside its face at least `edge_margin` from every edge and at least `min_web` from the other
//! holes of the face. A refused operation leaves the model exactly as it was.
//!
//! A sketch of the project can be raised from a face (`Extrude`, which adds material) or cut into
//! it (`Pocket`, which takes it away to a depth or through the whole face). The plane of the
//! sketch is the face, or the end of an extrusion or the floor of a pocket that holds all its
//! outlines. The enclosure keeps
//! only what is asked (the sketch by its name and the height or depth); the outline is taken from
//! the sketch every time the enclosure is built, so a change of the sketch changes the feature.

use std::collections::BTreeMap;

use eh3d_container::ObjectId;

use crate::assembly::{interference, place, Mate, MateKind, Report};
use crate::catalog::{check_overlap, Orientation, Part, PartInstance, Shape};
use crate::config::DesignLimits;
use crate::fins::{FinContext, FinSet};
use crate::mount::{lid_holes_of, Lid, Post};
use crate::pattern::{PatternOp, Seed};
use crate::profile::{Profile, ProfileLimits, Region};
use crate::sketch::{ElementId, Sketch, SketchPlane};
use crate::swept::{SweptBody, SweptSpec};
use crate::turned::{Turned, TurnedSpec};
use crate::units::{isqrt_u128, Angle};
use crate::{CadError, Length};

/// The largest draft angle of an extrusion or a pocket, in nano-degrees.
pub const MAX_TAPER_NDEG: i64 = 60_000_000_000;

/// The identity of a hole: the object identity (UUID v7) that the whole suite uses.
pub type Id = ObjectId;

/// Moves the position of a body by a shift in nanometres; a shift that would leave the range of
/// lengths is not applied.
fn shift_position(at: &mut [Length; 3], shift: [i64; 3]) {
    let moved: Option<Vec<Length>> = (0..3)
        .map(|k| {
            at[k]
                .get()
                .checked_add(shift[k])
                .and_then(|v| Length::new(v).ok())
        })
        .collect();
    if let Some(v) = moved {
        *at = [v[0], v[1], v[2]];
    }
}

/// The six faces of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Face {
    /// The face at the smallest Y.
    Front,
    /// The face at the largest Y.
    Back,
    /// The face at the smallest X.
    Left,
    /// The face at the largest X.
    Right,
    /// The face at the largest Z (the lid).
    Top,
    /// The face at the smallest Z (the floor).
    Bottom,
}

impl Face {
    /// The six faces in their fixed order.
    pub const ALL: [Face; 6] = [
        Face::Front,
        Face::Back,
        Face::Left,
        Face::Right,
        Face::Top,
        Face::Bottom,
    ];

    /// The face on the other side of the box.
    pub fn opposite(self) -> Face {
        match self {
            Face::Front => Face::Back,
            Face::Back => Face::Front,
            Face::Left => Face::Right,
            Face::Right => Face::Left,
            Face::Top => Face::Bottom,
            Face::Bottom => Face::Top,
        }
    }

    /// The faces that meet this one at its four sides, in the order: the side at the smallest `u`,
    /// the side at the largest `u`, the side at the smallest `v` and the side at the largest `v`
    /// (`u` to the right and `v` up as seen from outside).
    pub fn neighbours(self) -> [Face; 4] {
        match self {
            Face::Front => [Face::Left, Face::Right, Face::Bottom, Face::Top],
            Face::Back => [Face::Right, Face::Left, Face::Bottom, Face::Top],
            Face::Left => [Face::Back, Face::Front, Face::Bottom, Face::Top],
            Face::Right => [Face::Front, Face::Back, Face::Bottom, Face::Top],
            Face::Top => [Face::Left, Face::Right, Face::Front, Face::Back],
            Face::Bottom => [Face::Left, Face::Right, Face::Back, Face::Front],
        }
    }

    /// The face with a name given by [`Face::name`], or `None`.
    pub fn from_name(name: &str) -> Option<Face> {
        Face::ALL.into_iter().find(|f| f.name() == name)
    }

    /// A stable lower-case name.
    pub fn name(self) -> &'static str {
        match self {
            Face::Front => "front",
            Face::Back => "back",
            Face::Left => "left",
            Face::Right => "right",
            Face::Top => "top",
            Face::Bottom => "bottom",
        }
    }
}

/// The parameters of an enclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnclosureParams {
    /// Inner size along X.
    pub inner_length: Length,
    /// Inner size along Y.
    pub inner_width: Length,
    /// Inner size along Z.
    pub inner_height: Length,
    /// Thickness of the four walls.
    pub wall: Length,
    /// Thickness of the floor.
    pub floor: Length,
    /// Thickness of the lid.
    pub lid: Length,
    /// The least distance from a hole to the edge of its face.
    pub edge_margin: Length,
    /// The least material between two holes of a face.
    pub min_web: Length,
}

impl EnclosureParams {
    fn check(&self) -> Result<(), CadError> {
        for (name, v) in [
            ("inner_length", self.inner_length),
            ("inner_width", self.inner_width),
            ("inner_height", self.inner_height),
            ("wall", self.wall),
            ("floor", self.floor),
            ("lid", self.lid),
        ] {
            if v.get() <= 0 {
                return Err(CadError::NotPositive(name));
            }
        }
        for (name, v) in [("edge_margin", self.edge_margin), ("min_web", self.min_web)] {
            if v.get() < 0 {
                return Err(CadError::NotPositive(name));
            }
        }
        // the outer sizes must stay in range
        Length::new(self.inner_length.get() + 2 * self.wall.get())?;
        Length::new(self.inner_width.get() + 2 * self.wall.get())?;
        Length::new(self.inner_height.get() + self.floor.get() + self.lid.get())?;
        Ok(())
    }

    /// The outer size along X, Y and Z.
    pub fn outer(&self) -> (Length, Length, Length) {
        let len = |v: i64| Length::new(v).expect("checked when the enclosure was made");
        (
            len(self.inner_length.get() + 2 * self.wall.get()),
            len(self.inner_width.get() + 2 * self.wall.get()),
            len(self.inner_height.get() + self.floor.get() + self.lid.get()),
        )
    }
}

/// What is done to the edges of the box that form a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Treatment {
    /// The edge is left sharp.
    #[default]
    Sharp,
    /// The edge is rounded with a quarter of a circle of this radius.
    Round(Length),
    /// The edge is cut flat; the cut is this far from the edge along both faces.
    Chamfer(Length),
}

impl Treatment {
    /// The radius or the size of the cut; zero for a sharp edge.
    pub fn size(self) -> Length {
        match self {
            Treatment::Sharp => Length::ZERO,
            Treatment::Round(s) | Treatment::Chamfer(s) => s,
        }
    }

    /// Whether the edge is left sharp.
    pub fn is_sharp(self) -> bool {
        self == Treatment::Sharp
    }

    /// Whether a point of the inner space that is `a` and `b` away from the two faces of an edge
    /// stays inside the material once the edge is treated.
    fn keeps_material(self, a: i128, b: i128) -> bool {
        match self {
            Treatment::Sharp => true,
            Treatment::Chamfer(s) => a + b > i128::from(s.get()),
            Treatment::Round(s) => {
                let r = i128::from(s.get());
                a >= r || b >= r || (r - a) * (r - a) + (r - b) * (r - b) < r * r
            }
        }
    }
}

/// The treatment of the three groups of edges of the box: the four vertical edges, the four edges
/// around the lid and the four edges around the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edging {
    /// The four edges along Z (between two side faces).
    pub vertical: Treatment,
    /// The four edges between the lid and the side faces.
    pub top: Treatment,
    /// The four edges between the floor and the side faces.
    pub bottom: Treatment,
}

impl Edging {
    /// The treatment of the edge between two faces (which must not be opposite faces).
    pub fn treatment_of(&self, a: Face, b: Face) -> Treatment {
        if a == Face::Top || b == Face::Top {
            self.top
        } else if a == Face::Bottom || b == Face::Bottom {
            self.bottom
        } else {
            self.vertical
        }
    }

    /// Whether every edge is left sharp.
    pub fn is_sharp(&self) -> bool {
        self.vertical.is_sharp() && self.top.is_sharp() && self.bottom.is_sharp()
    }

    /// Checks the treatments against the box: every size is positive, no treatment is larger than
    /// half of the box, the treatments of the lid and of the floor fit in its height, and none of
    /// them reaches the inner space.
    pub fn check(&self, p: &EnclosureParams) -> Result<(), CadError> {
        let (x, y, z) = p.outer();
        let plan = i128::from(x.get().min(y.get()));
        let (wall, floor, lid) = (
            i128::from(p.wall.get()),
            i128::from(p.floor.get()),
            i128::from(p.lid.get()),
        );
        for (what, t, a, b) in [
            ("vertical edges", self.vertical, wall, wall),
            ("edges of the lid", self.top, wall, lid),
            ("edges of the floor", self.bottom, wall, floor),
        ] {
            if t.is_sharp() {
                continue;
            }
            if t.size().get() <= 0 {
                return Err(CadError::NotPositive("edge treatment"));
            }
            if 2 * i128::from(t.size().get()) > plan {
                return Err(CadError::Edging(format!(
                    "{what}: larger than half the box"
                )));
            }
            if !t.keeps_material(a, b) {
                return Err(CadError::Edging(format!("{what}: reach the inner space")));
            }
        }
        if i128::from(self.top.size().get()) + i128::from(self.bottom.size().get())
            > i128::from(z.get())
        {
            return Err(CadError::Edging(
                "lid and floor: higher than the box".into(),
            ));
        }
        Ok(())
    }
}

/// The size of a face of a box with these parameters: its width (along u) and its height (along v).
fn face_size_of(params: &EnclosureParams, face: Face) -> (Length, Length) {
    let (x, y, z) = params.outer();
    match face {
        Face::Front | Face::Back => (x, z),
        Face::Left | Face::Right => (y, z),
        Face::Top | Face::Bottom => (x, y),
    }
}

/// The shape of a hole. The size across of the hole is [`Hole::diameter`]: the diameter of a round
/// hole, the width (along `u`) of a rectangular hole and the width of an oval one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoleStyle {
    /// A straight round hole.
    #[default]
    Plain,
    /// A round hole with a conical countersink of 90 degrees at the outer face for the head of a
    /// flat screw: the cone starts at this diameter on the face and ends at the diameter of the hole.
    Countersunk {
        /// The diameter of the cone on the outer face.
        head_diameter: Length,
    },
    /// A round hole with a flat-bottomed cylindrical recess at the outer face for a socket head.
    Counterbored {
        /// The diameter of the recess.
        head_diameter: Length,
        /// The depth of the recess, which must stay inside the material.
        depth: Length,
    },
    /// A rectangular hole whose width along `u` is the diameter of the hole.
    Rectangular {
        /// The size along `v`.
        height: Length,
    },
    /// A slot with round ends whose width is the diameter of the hole.
    Oval {
        /// The whole length of the slot, which is not less than its width.
        length: Length,
        /// Whether the length runs along `v` instead of `u`.
        vertical: bool,
    },
}

impl HoleStyle {
    /// Whether the opening on the outer face is a circle.
    pub fn is_round(&self) -> bool {
        matches!(
            self,
            HoleStyle::Plain | HoleStyle::Countersunk { .. } | HoleStyle::Counterbored { .. }
        )
    }

    /// The size along `u` and along `v` of the smallest rectangle that holds the opening on the
    /// outer face, for a hole of this diameter.
    pub fn footprint(&self, diameter: Length) -> (i128, i128) {
        let d = i128::from(diameter.get());
        match self {
            HoleStyle::Plain => (d, d),
            HoleStyle::Countersunk { head_diameter }
            | HoleStyle::Counterbored { head_diameter, .. } => {
                let h = i128::from(head_diameter.get());
                (h, h)
            }
            HoleStyle::Rectangular { height } => (d, i128::from(height.get())),
            HoleStyle::Oval { length, vertical } => {
                let l = i128::from(length.get());
                if *vertical {
                    (d, l)
                } else {
                    (l, d)
                }
            }
        }
    }

    /// Checks the style against the diameter of the hole and the thickness of the material that
    /// it crosses.
    pub fn check(&self, diameter: Length, thickness: Length) -> Result<(), CadError> {
        let (d, t) = (i128::from(diameter.get()), i128::from(thickness.get()));
        match self {
            HoleStyle::Plain => Ok(()),
            HoleStyle::Countersunk { head_diameter } => {
                let h = i128::from(head_diameter.get());
                if h <= d {
                    return Err(CadError::HoleStyle(
                        "the countersink is not wider than the hole".into(),
                    ));
                }
                // the cone is (h - d) / 2 deep and must leave material below it
                if h - d >= 2 * t {
                    return Err(CadError::HoleStyle(
                        "the countersink is deeper than the material".into(),
                    ));
                }
                Ok(())
            }
            HoleStyle::Counterbored {
                head_diameter,
                depth,
            } => {
                if depth.get() <= 0 {
                    return Err(CadError::NotPositive("counterbore depth"));
                }
                if head_diameter.get() <= diameter.get() {
                    return Err(CadError::HoleStyle(
                        "the counterbore is not wider than the hole".into(),
                    ));
                }
                if i128::from(depth.get()) >= t {
                    return Err(CadError::HoleStyle(
                        "the counterbore is as deep as the material".into(),
                    ));
                }
                Ok(())
            }
            HoleStyle::Rectangular { height } => {
                if height.get() <= 0 {
                    return Err(CadError::NotPositive("rectangular hole height"));
                }
                Ok(())
            }
            HoleStyle::Oval { length, .. } => {
                if length.get() < diameter.get() {
                    return Err(CadError::HoleStyle(
                        "the slot is shorter than it is wide".into(),
                    ));
                }
                Ok(())
            }
        }
    }

    /// The same style with every size across made larger by `by` (the compensation of a printer
    /// widens a hole in every direction); depths are not changed.
    pub fn grown(&self, by: Length) -> Result<HoleStyle, CadError> {
        Ok(match *self {
            HoleStyle::Plain => HoleStyle::Plain,
            HoleStyle::Countersunk { head_diameter } => HoleStyle::Countersunk {
                head_diameter: head_diameter.checked_add(by)?,
            },
            HoleStyle::Counterbored {
                head_diameter,
                depth,
            } => HoleStyle::Counterbored {
                head_diameter: head_diameter.checked_add(by)?,
                depth,
            },
            HoleStyle::Rectangular { height } => HoleStyle::Rectangular {
                height: height.checked_add(by)?,
            },
            HoleStyle::Oval { length, vertical } => HoleStyle::Oval {
                length: length.checked_add(by)?,
                vertical,
            },
        })
    }
}

/// The thickness of the material that a hole of this face crosses where the face is thin: the
/// wall for the four sides, the lid for the top and the floor for the bottom.
fn thickness_of(params: &EnclosureParams, face: Face) -> Length {
    match face {
        Face::Front | Face::Back | Face::Left | Face::Right => params.wall,
        Face::Top => params.lid,
        Face::Bottom => params.floor,
    }
}

/// A hole in a face: round unless its style says otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hole {
    /// The name shown to people; an attribute, it never identifies the hole.
    pub name: String,
    /// The face.
    pub face: Face,
    /// The position of the centre to the right, from the lower left corner of the face.
    pub u: Length,
    /// The position of the centre upwards, from the lower left corner of the face.
    pub v: Length,
    /// The diameter; for a rectangular hole or a slot, its width.
    pub diameter: Length,
    /// The shape.
    pub style: HoleStyle,
}

/// A structured change to an enclosure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// Adds a hole under an id that is not used yet.
    AddHole {
        /// The id of the new hole.
        id: Id,
        /// The hole.
        hole: Hole,
    },
    /// Removes a hole.
    RemoveHole {
        /// The id of the hole.
        id: Id,
    },
    /// Replaces a hole by another (same id).
    ReplaceHole {
        /// The id of the hole.
        id: Id,
        /// The new hole.
        hole: Hole,
    },
    /// Replaces the parameters of the enclosure. Every hole must still be valid.
    SetParams(EnclosureParams),
    /// Replaces the treatment of the edges. It must fit the box and every hole must still be valid.
    SetEdging(Edging),
    /// Adds a post under an id that no post has yet.
    AddPost {
        /// The id of the new post.
        id: Id,
        /// The post.
        post: Post,
    },
    /// Removes a post.
    RemovePost {
        /// The id of the post.
        id: Id,
    },
    /// Replaces a post by another (same id).
    ReplacePost {
        /// The id of the post.
        id: Id,
        /// The new post.
        post: Post,
    },
    /// Sets how the lid is fixed, or takes the fixing away (`None`).
    SetLid(Option<Lid>),
    /// Raises the outline of a sketch from the face of its plane, outwards, by `height`: adds
    /// material.
    Extrude {
        /// The id of the new feature.
        id: Id,
        /// The name of the sketch.
        sketch: String,
        /// How far it is raised.
        height: Length,
        /// The outlines that are raised, each named by one of its lines, arcs or circles; every
        /// outline of the sketch when none is named.
        outlines: Vec<ElementId>,
        /// The draft angle: how much the sides lean inwards on the way up, from zero (straight)
        /// to [`MAX_TAPER_NDEG`].
        taper: Angle,
    },
    /// Cuts the outline of a sketch into the face of its plane, inwards, down to `depth` or, when
    /// there is none, through the whole thickness of the face.
    Pocket {
        /// The id of the new feature.
        id: Id,
        /// The name of the sketch.
        sketch: String,
        /// How deep it is cut; `None` goes through.
        depth: Option<Length>,
        /// The outlines that are cut, as for an extrusion.
        outlines: Vec<ElementId>,
        /// The draft angle: how much the sides lean inwards on the way down, as for an
        /// extrusion. A pocket through the face has none.
        taper: Angle,
    },
    /// Removes an extrusion or a pocket.
    RemoveFeature {
        /// The id of the feature.
        id: Id,
    },
    /// Adds a pattern: a hole or a post repeated along a line or round a centre. Every position
    /// becomes a hole or a post of its own, checked like one added by hand, and either all of them
    /// are added or none. The id is the one of the first position; the others follow from it.
    AddPattern {
        /// The id of the pattern.
        id: Id,
        /// The seed and the layout.
        pattern: PatternOp,
    },
    /// Removes a pattern and every hole or post it made.
    RemovePattern {
        /// The id of the pattern.
        id: Id,
    },
    /// Adds a set of cooling fins that rise outwards from a face. The fins are checked against the
    /// edges of the face, the holes of the face and the other sets on it.
    AddFins {
        /// The id of the set.
        id: Id,
        /// The fins.
        fins: FinSet,
    },
    /// Removes a set of fins.
    RemoveFins {
        /// The id of the set.
        id: Id,
    },
    /// Places a part of a library in the model: a profile cut to a length, a screw or a bracket,
    /// at a position and turned onto the axes. The part is checked against the limits of the
    /// settings and, when they say so, against the profiles that are already there.
    AddPart {
        /// The id of the instance.
        id: Id,
        /// The part, its position, its orientation and its cut.
        part: PartInstance,
    },
    /// Takes a placed part away. A part that a mate uses is refused.
    RemovePart {
        /// The id of the instance.
        id: Id,
    },
    /// Places a part relative to another along one axis. The mate is a constraint: the position
    /// typed for the part stays in the model and [`Enclosure::placed_parts`] applies the mates. It
    /// is refused when it cannot be solved together with the mates that are already there.
    AddMate {
        /// The id of the mate.
        id: Id,
        /// What it asks for.
        mate: Mate,
    },
    /// Takes a mate away; the part goes back to the position typed for it.
    RemoveMate {
        /// The id of the mate.
        id: Id,
    },
    /// Adds a turned body: a sketch of the project turned about one of its axes, as a body of its
    /// own next to the box (see [`crate::turned`]). The sketch is taken by its name every time the
    /// model is built.
    AddTurned {
        /// The id of the body.
        id: Id,
        /// What is turned, how, where and of what material.
        turned: TurnedSpec,
    },
    /// Takes a turned body away.
    RemoveTurned {
        /// The id of the body.
        id: Id,
    },
    /// Adds a swept body: the profile of a sketch swept along the path of another, as a body of
    /// its own next to the box (see [`crate::swept`]). The sketches are taken by their names every
    /// time the model is built.
    AddSwept {
        /// The id of the body.
        id: Id,
        /// The two sketches, where they are put and the material.
        swept: SweptSpec,
    },
    /// Takes a swept body away.
    RemoveSwept {
        /// The id of the body.
        id: Id,
    },
}

/// What a feature does to the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureKind {
    /// Adds material outside the face.
    Extrude,
    /// Takes material away inside the face.
    Pocket,
}

/// An extrusion or a pocket, with the outline it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    /// What it does.
    pub kind: FeatureKind,
    /// The name of the sketch it comes from.
    pub sketch: String,
    /// The face of the plane of the sketch.
    pub face: Face,
    /// The origin of the plane along `u` of the face.
    pub u0: Length,
    /// The origin of the plane along `v` of the face.
    pub v0: Length,
    /// The outline.
    pub profile: Profile,
    /// The elements that name the outlines taken from the sketch; empty when all of them are.
    pub outlines: Vec<ElementId>,
    /// The height of an extrusion or the depth of a pocket; `None` for a pocket through the face.
    pub depth: Option<Length>,
    /// Where it starts along the normal of the face, outwards: zero on the face of the box, and
    /// otherwise the end of the extrusion or the floor of the pocket it stands on.
    pub level: Length,
    /// The extrusion or pocket it stands on; `None` on the face of the box.
    pub host: Option<Id>,
    /// For one that stands on an extrusion, the level that extrusion starts at, which a pocket
    /// does not reach.
    pub host_base: Option<Length>,
    /// The draft angle of its sides; zero for straight ones.
    pub taper: Angle,
    /// The outlines at its end when it has a draft angle.
    pub end: Option<Profile>,
}

impl Feature {
    /// The outlines at its end: those of the start when the sides are straight.
    pub fn end_profile(&self) -> &Profile {
        self.end.as_ref().unwrap_or(&self.profile)
    }

    /// The height or depth, which for a pocket through is the thickness of the face.
    pub fn depth_in(&self, params: &EnclosureParams) -> Length {
        self.depth
            .unwrap_or_else(|| thickness_of(params, self.face))
    }

    /// The level of its end along the normal of the face, outwards: the top of an extrusion or
    /// the floor of a pocket; `None` for a pocket with no floor.
    pub fn end_level(&self, params: &EnclosureParams) -> Option<Length> {
        let depth = self.depth_in(params);
        match self.kind {
            FeatureKind::Extrude => self.level.checked_add(depth).ok(),
            FeatureKind::Pocket => {
                let floor = self.level.checked_sub(depth).ok()?;
                let through = -floor.get() >= thickness_of(params, self.face).get();
                (!through).then_some(floor)
            }
        }
    }

    /// The region of the profile whose end holds `region`, drawn with its origin at `(u0, v0)`
    /// on the face.
    pub(crate) fn region_holding(
        &self,
        u0: Length,
        v0: Length,
        region: &Region,
        gap: i64,
    ) -> Option<usize> {
        let shift = (
            u0.get().saturating_sub(self.u0.get()),
            v0.get().saturating_sub(self.v0.get()),
        );
        self.end_profile()
            .regions
            .iter()
            .position(|mine| mine.holds(region, shift, gap))
    }

    /// The volume of material it adds or takes away, in cubic nanometres, rounded.
    pub fn volume_nm3(&self, params: &EnclosureParams) -> i128 {
        let depth = self.depth_in(params).get();
        let Some(end) = &self.end else {
            return self.profile.volume_nm3(depth);
        };
        // the area changes as the square of the way up, so Simpson's rule is exact
        let area = |share| self.profile.flat_area_nm2(end, share);
        ((area(0.0) + 4.0 * area(0.5) + area(1.0)) * depth as f64 / 6.0).round() as i128
    }
}

fn feature_error(why: impl Into<String>) -> CadError {
    CadError::Feature(why.into())
}

/// The enclosure: its parameters, its holes by id, its posts by id and the fixing of its lid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enclosure {
    params: EnclosureParams,
    edging: Edging,
    holes: BTreeMap<Id, Hole>,
    posts: BTreeMap<Id, Post>,
    lid: Option<Lid>,
    features: BTreeMap<Id, Feature>,
    sketches: Vec<Sketch>,
    limits: Option<ProfileLimits>,
    patterns: BTreeMap<Id, PatternOp>,
    pattern_members: BTreeMap<Id, Id>,
    fins: BTreeMap<Id, FinSet>,
    parts: BTreeMap<Id, PartInstance>,
    mates: BTreeMap<Id, Mate>,
    turned: BTreeMap<Id, Turned>,
    swept: BTreeMap<Id, SweptBody>,
    design: Option<DesignLimits>,
}

impl Enclosure {
    /// A new enclosure without holes.
    pub fn new(params: EnclosureParams) -> Result<Enclosure, CadError> {
        params.check()?;
        Ok(Enclosure {
            params,
            edging: Edging::default(),
            holes: BTreeMap::new(),
            posts: BTreeMap::new(),
            lid: None,
            features: BTreeMap::new(),
            sketches: Vec::new(),
            limits: None,
            patterns: BTreeMap::new(),
            pattern_members: BTreeMap::new(),
            fins: BTreeMap::new(),
            parts: BTreeMap::new(),
            mates: BTreeMap::new(),
            turned: BTreeMap::new(),
            swept: BTreeMap::new(),
            design: None,
        })
    }

    /// The turned bodies by id (ordered by id). They are separate bodies, like the parts: they are
    /// not part of the volume of the box.
    pub fn turned(&self) -> &BTreeMap<Id, Turned> {
        &self.turned
    }

    /// The swept bodies by id (ordered by id). They are separate bodies, like the parts.
    pub fn swept(&self) -> &BTreeMap<Id, SweptBody> {
        &self.swept
    }

    /// How many turned and how many swept bodies the OpenSCAD script leaves out: it draws
    /// neither of the two.
    pub fn bodies_not_in_script(&self) -> (usize, usize) {
        (self.turned.len(), self.swept.len())
    }

    /// The parts placed in the model by id (ordered by id). They are separate bodies: they are not
    /// part of the volume of the box.
    pub fn parts(&self) -> &BTreeMap<Id, PartInstance> {
        &self.parts
    }

    /// The mates by id (ordered by id).
    pub fn mates(&self) -> &BTreeMap<Id, Mate> {
        &self.mates
    }

    /// The placed parts with the mates applied: the positions the parts really have. They are the
    /// positions typed for them where no mate places them.
    pub fn placed_parts(&self) -> BTreeMap<Id, PartInstance> {
        self.try_placed_parts()
            .unwrap_or_else(|_| self.parts.clone())
    }

    /// The placed parts with the mates applied, refused with `PHOENIX-CAD-046` when the mates
    /// cannot be solved (see [`crate::assembly::place`]). The mates that join a part to a turned
    /// or a swept body are solved too, with the box of the body.
    pub fn try_placed_parts(&self) -> Result<BTreeMap<Id, PartInstance>, CadError> {
        let mut all = self.try_placed_all()?;
        all.retain(|id, _| self.parts.contains_key(id));
        Ok(all)
    }

    /// The placed parts and the boxes of the turned and swept bodies, with the mates applied.
    pub fn try_placed_all(&self) -> Result<BTreeMap<Id, PartInstance>, CadError> {
        place(&self.assembled()?, &self.mates)
    }

    /// The parts, and the box of each turned and swept body as a part (see
    /// [`Enclosure::body_boxes`]), in one map: the things the mates and the check of the
    /// interferences work on.
    pub fn assembled(&self) -> Result<BTreeMap<Id, PartInstance>, CadError> {
        let mut all = self.parts.clone();
        all.extend(self.body_boxes()?);
        Ok(all)
    }

    /// Whether an id is the one of a turned or a swept body.
    pub fn is_body(&self, id: &Id) -> bool {
        self.turned.contains_key(id) || self.swept.contains_key(id)
    }

    /// The name of a part or of a turned or swept body.
    pub fn name_of(&self, id: &Id) -> Option<String> {
        self.parts
            .get(id)
            .map(|p| p.name.clone())
            .or_else(|| self.turned.get(id).map(|b| b.spec.name.clone()))
            .or_else(|| self.swept.get(id).map(|b| b.spec.name.clone()))
    }

    /// The box that holds each turned and swept body, as a part that is a solid bar of a
    /// rectangular section with the size of the box. The bodies take part in the mates and in the
    /// check of the interferences by these boxes (the shape inside the box is not looked at). A
    /// body whose box is flat in some direction has none.
    fn body_boxes(&self) -> Result<BTreeMap<Id, PartInstance>, CadError> {
        let mut out = BTreeMap::new();
        let mut add = |id: Id,
                       name: &str,
                       material: &str,
                       bounds: ([i64; 3], [i64; 3])|
         -> Result<(), CadError> {
            let (lo, hi) = bounds;
            let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            if size.iter().any(|s| *s <= 0) {
                return Ok(());
            }
            out.insert(
                id,
                PartInstance {
                    name: name.to_string(),
                    library: "body".to_string(),
                    part: Part {
                        name: name.to_string(),
                        material: material.to_string(),
                        shape: Shape::Profile {
                            width: Length::new(size[0])?,
                            height: Length::new(size[1])?,
                            wall: Length::ZERO,
                            default_cut: Length::new(size[2])?,
                            max_cut: Length::new(size[2])?,
                        },
                    },
                    at: [
                        Length::new(lo[0])?,
                        Length::new(lo[1])?,
                        Length::new(lo[2])?,
                    ],
                    orientation: Orientation::default(),
                    cut: None,
                },
            );
            Ok(())
        };
        for (id, body) in &self.turned {
            add(*id, &body.spec.name, &body.spec.material, body.bounds()?)?;
        }
        for (id, body) in &self.swept {
            add(*id, &body.spec.name, &body.spec.material, body.bounds()?)?;
        }
        Ok(out)
    }

    /// Moves each turned and swept body to where its mates put its box: the position of the body
    /// (`at` of its spec) in this enclosure becomes the position the mates give it, so that the
    /// views, the files and the figures of the model see the body where it is. The recipe keeps the
    /// position that was typed. Mates that cannot be solved leave the bodies where they were typed.
    pub fn place_bodies(&mut self) {
        if self.mates.is_empty() {
            return;
        }
        let (Ok(boxes), Ok(placed)) = (self.body_boxes(), self.try_placed_all()) else {
            return;
        };
        for (id, before) in &boxes {
            let Some(after) = placed.get(id) else {
                continue;
            };
            let shift: [i64; 3] = std::array::from_fn(|k| after.at[k].get() - before.at[k].get());
            if let Some(body) = self.turned.get_mut(id) {
                shift_position(&mut body.spec.at, shift);
            } else if let Some(body) = self.swept.get_mut(id) {
                shift_position(&mut body.spec.at, shift);
            }
        }
    }

    /// The pairs of placed parts and bodies that share volume (see
    /// [`crate::assembly::interference`]); a turned or swept body is looked at by its box.
    pub fn interference(&self) -> Result<Report, CadError> {
        let placed = self.try_placed_all().or_else(|_| self.assembled())?;
        interference(&placed, &self.design_limits().assembly)
    }

    /// Refuses with `PHOENIX-CAD-046` to take away a body that a mate uses.
    fn refuse_if_mated(&self, id: Id) -> Result<(), CadError> {
        if self.mates.values().any(|m| m.a == id || m.b == id) {
            let name = self.name_of(&id).unwrap_or_default();
            return Err(CadError::Mate(format!(
                "{name} is used by a mate (remove the mate first)"
            )));
        }
        Ok(())
    }

    /// The sets of cooling fins by id (ordered by id).
    pub fn fins(&self) -> &BTreeMap<Id, FinSet> {
        &self.fins
    }

    /// The holes of the faces and the holes that the fixing of the lid derives, for the given
    /// state.
    fn holes_of_state(
        params: &EnclosureParams,
        holes: &BTreeMap<Id, Hole>,
        posts: &BTreeMap<Id, Post>,
        lid: Option<&Lid>,
    ) -> Vec<Hole> {
        let mut all: Vec<Hole> = holes.values().cloned().collect();
        if let Some(lid) = lid {
            if let Ok(derived) = lid_holes_of(
                params.wall,
                params.inner_length,
                params.inner_width,
                posts,
                lid,
            ) {
                all.extend(derived);
            }
        }
        all
    }

    /// Every set of fins against the box in the given state: the edges of the face with the
    /// margin and the treatment of the edges, the holes of the face (the derived ones of the lid
    /// among them) and the other sets.
    fn check_fins_in(
        &self,
        params: &EnclosureParams,
        edging: &Edging,
        holes: &BTreeMap<Id, Hole>,
        posts: &BTreeMap<Id, Post>,
        lid: Option<&Lid>,
        fins: &BTreeMap<Id, FinSet>,
    ) -> Result<(), CadError> {
        if fins.is_empty() {
            return Ok(());
        }
        let limits = self.design_limits();
        let all = Self::holes_of_state(params, holes, posts, lid);
        for (id, set) in fins {
            let (w, h) = face_size_of(params, set.face);
            let [u_low, u_high, v_low, v_high] = set.face.neighbours();
            let margin = |side: Face| {
                i128::from(
                    params
                        .edge_margin
                        .get()
                        .max(edging.treatment_of(set.face, side).size().get()),
                )
            };
            let on_face: Vec<Hole> = all
                .iter()
                .filter(|hole| hole.face == set.face)
                .cloned()
                .collect();
            let others: Vec<&FinSet> = fins
                .iter()
                .filter(|(other, s)| *other != id && s.face == set.face)
                .map(|(_, s)| s)
                .collect();
            set.check(&FinContext {
                limits,
                width: i128::from(w.get()),
                height: i128::from(h.get()),
                margins: [margin(u_low), margin(u_high), margin(v_low), margin(v_high)],
                min_web: i128::from(params.min_web.get()),
                holes: &on_face,
                others: &others,
            })?;
        }
        Ok(())
    }

    /// Gives the enclosure the limits of the operations that repeat things (the shipped ones when
    /// there are none). Like the sketches they are the context the operations are applied in, not
    /// part of them.
    pub fn set_design_limits(&mut self, design: DesignLimits) {
        self.design = Some(design);
    }

    fn design_limits(&self) -> DesignLimits {
        self.design.unwrap_or_else(DesignLimits::shipped)
    }

    /// The patterns by id (ordered by id).
    pub fn patterns(&self) -> &BTreeMap<Id, PatternOp> {
        &self.patterns
    }

    /// The pattern a hole or a post belongs to, when it was made by one.
    pub fn pattern_of(&self, id: &Id) -> Option<Id> {
        self.pattern_members.get(id).copied()
    }

    /// Refuses a change to one position of a pattern: the pattern is edited as a whole.
    fn not_in_a_pattern(&self, id: &Id) -> Result<(), CadError> {
        if self.pattern_members.contains_key(id) {
            return Err(CadError::Pattern(
                "a position of a pattern is changed through the pattern".into(),
            ));
        }
        Ok(())
    }

    /// Adds every position of a pattern, all or nothing.
    fn add_pattern(&mut self, id: Id, pattern: PatternOp) -> Result<Operation, CadError> {
        if self.patterns.contains_key(&id) || self.pattern_members.contains_key(&id) {
            return Err(CadError::HoleId(id));
        }
        let operations = pattern.operations(id, self.design_limits().pattern_max)?;
        self.apply_all(operations)?;
        for member in pattern.instance_ids(id) {
            self.pattern_members.insert(member, id);
        }
        self.patterns.insert(id, pattern);
        Ok(Operation::RemovePattern { id })
    }

    /// Takes a pattern and every hole or post it made away.
    fn remove_pattern(&mut self, id: Id) -> Result<Operation, CadError> {
        let pattern = self.patterns.get(&id).ok_or(CadError::HoleId(id))?.clone();
        let members = pattern.instance_ids(id);
        let mut holes = self.holes.clone();
        let mut posts = self.posts.clone();
        for member in &members {
            holes.remove(member);
            posts.remove(member);
        }
        if matches!(pattern.seed, Seed::Post(_)) {
            Self::check_state(
                &self.params,
                &self.edging,
                &holes,
                &posts,
                self.lid.as_ref(),
            )?;
        }
        self.holes = holes;
        self.posts = posts;
        for member in &members {
            self.pattern_members.remove(member);
        }
        self.patterns.remove(&id);
        Ok(Operation::AddPattern { id, pattern })
    }

    /// Gives the enclosure the sketches that its extrusions and pockets are made from and the
    /// limits of their profiles (the shipped ones when there are none). The sketches are not
    /// part of the operations: they are the context the operations are applied in.
    pub fn set_sketches(&mut self, sketches: Vec<Sketch>, limits: Option<ProfileLimits>) {
        self.sketches = sketches;
        self.limits = limits;
    }

    /// How many parts and bodies of sketches the model has: what the limit of instances counts.
    fn bodies_count(&self) -> usize {
        self.parts.len() + self.turned.len() + self.swept.len()
    }

    /// The sketches the enclosure was given (see [`Enclosure::set_sketches`]).
    pub fn sketches(&self) -> &[Sketch] {
        &self.sketches
    }

    /// The limits of the profiles the enclosure was given, or `None` for the shipped ones.
    pub fn profile_limits(&self) -> Option<ProfileLimits> {
        self.limits
    }

    /// The extrusions and pockets by id (ordered by id).
    pub fn features(&self) -> &BTreeMap<Id, Feature> {
        &self.features
    }

    /// The volume added by the extrusions and the cooling fins and the volume taken away by the
    /// pockets, in cubic nanometres. Where a pocket meets a hole of the same face the volume of
    /// both is counted.
    pub fn features_volume_nm3(&self) -> (i128, i128) {
        let (mut added, mut removed) = (0i128, 0i128);
        for set in self.fins.values() {
            added += set.volume_nm3();
        }
        for f in self.features.values() {
            let v = f.volume_nm3(&self.params);
            match f.kind {
                FeatureKind::Extrude => added += v,
                FeatureKind::Pocket => removed += v,
            }
        }
        (added, removed)
    }

    /// The feature of a sketch, with its outline taken now.
    fn make_feature(
        &self,
        kind: FeatureKind,
        sketch: &str,
        depth: Option<Length>,
        outlines: &[ElementId],
        taper: Angle,
    ) -> Result<Feature, CadError> {
        let found = self
            .sketches
            .iter()
            .find(|s| s.name() == sketch)
            .ok_or_else(|| feature_error(format!("the sketch {sketch} does not exist")))?;
        let plane = found.plane();
        let limits = self.limits.unwrap_or_else(ProfileLimits::shipped);
        let mut profile = Profile::from_sketch(found, &limits)?;
        profile.keep_outlines(found, outlines, &limits)?;
        // a plane off the face has to be the end of an extrusion or the floor of a pocket that
        // holds every outline
        let (mut host, mut host_base) = (None, None);
        if plane.offset != Length::ZERO {
            let gap = self.holding_gap();
            let under = self.features.iter().find(|(_, f)| {
                f.face == plane.face
                    && f.end_level(&self.params) == Some(plane.offset)
                    && profile
                        .regions
                        .iter()
                        .all(|r| f.region_holding(plane.u0, plane.v0, r, gap).is_some())
            });
            let Some((id, under)) = under else {
                return Err(feature_error(format!(
                    "the plane of the sketch {sketch} is off its face and no end of an extrusion \
                     or floor of a pocket there holds its outlines"
                )));
            };
            host = Some(*id);
            host_base = (under.kind == FeatureKind::Extrude).then_some(under.level);
        }
        if let Some(d) = depth {
            if d.get() <= 0 {
                return Err(feature_error("the height or depth is not positive"));
            }
        }
        let end = if taper == Angle::ZERO {
            None
        } else {
            if !(0..=MAX_TAPER_NDEG).contains(&taper.get()) {
                return Err(feature_error("the draft angle is not from 0 to 60 degrees"));
            }
            let Some(depth) = depth else {
                return Err(feature_error("a pocket through has no draft angle"));
            };
            let by = (depth.get() as f64 * taper.sin() as f64 / taper.cos() as f64).round();
            Some(profile.narrowed(by as i64, &limits)?)
        };
        let feature = Feature {
            taper,
            end,
            kind,
            sketch: sketch.to_string(),
            face: plane.face,
            u0: plane.u0,
            v0: plane.v0,
            profile,
            outlines: outlines.to_vec(),
            depth,
            level: plane.offset,
            host,
            host_base,
        };
        Self::check_feature(&self.params, &feature)?;
        Ok(feature)
    }

    /// The least distance between the sides of an outline and those of the end it stands on.
    fn holding_gap(&self) -> i64 {
        let limits = self.limits.unwrap_or_else(ProfileLimits::shipped);
        limits.chord_nm.saturating_add(limits.join_nm)
    }

    /// The plane of a sketch on the end of an extrusion or the floor of a pocket, the element
    /// `feature:<id>:cap`. A feature that does not exist, a pocket with no floor and an end that
    /// is level with the face of the box are refused.
    pub fn cap_plane(&self, id: &Id) -> Result<SketchPlane, CadError> {
        let name = format!("feature:{id}:cap");
        let feature = self
            .features
            .get(id)
            .ok_or_else(|| CadError::Reference(name.clone()))?;
        let offset = feature
            .end_level(&self.params)
            .filter(|level| *level != Length::ZERO)
            .ok_or(CadError::Reference(name))?;
        Ok(SketchPlane {
            face: feature.face,
            u0: feature.u0,
            v0: feature.v0,
            offset,
        })
    }

    /// The extrusions and pockets that stand on one region of the end of a feature.
    pub(crate) fn standing_on(&self, host: &Id, region: usize) -> Vec<(Id, &Feature)> {
        let Some(under) = self.features.get(host) else {
            return Vec::new();
        };
        let gap = self.holding_gap();
        self.features
            .iter()
            .filter(|(_, f)| f.host == Some(*host))
            .filter(|(_, f)| {
                f.profile
                    .regions
                    .first()
                    .and_then(|r| under.region_holding(f.u0, f.v0, r, gap))
                    == Some(region)
            })
            .map(|(id, f)| (*id, f))
            .collect()
    }

    /// Takes the extrusions and pockets of another model with the same parameters and sketches.
    pub(crate) fn copy_features_from(&mut self, other: &Enclosure) {
        self.features = other.features.clone();
    }

    /// Whether a feature fits the box with these parameters: its outline inside the face (inside
    /// the margin of the edges for a pocket) and a pocket no deeper than the material.
    fn check_feature(params: &EnclosureParams, feature: &Feature) -> Result<(), CadError> {
        let (w, h) = face_size_of(params, feature.face);
        // the margin of the edges is for what is cut into the face of the box; what stands on
        // another shape lies inside it
        let margin = match feature.kind {
            FeatureKind::Pocket if feature.level == Length::ZERO => {
                i128::from(params.edge_margin.get())
            }
            _ => 0,
        };
        let (lo, hi) = feature.profile.bounds();
        let u0 = i128::from(feature.u0.get());
        let v0 = i128::from(feature.v0.get());
        let inside = u0 + i128::from(lo.0) >= margin
            && v0 + i128::from(lo.1) >= margin
            && u0 + i128::from(hi.0) <= i128::from(w.get()) - margin
            && v0 + i128::from(hi.1) <= i128::from(h.get()) - margin;
        if !inside {
            return Err(feature_error(format!(
                "the outline of the sketch {} does not lie inside the face {}",
                feature.sketch,
                feature.face.name()
            )));
        }
        if feature.level != Length::ZERO {
            return Self::check_standing(params, feature);
        }
        if let (FeatureKind::Pocket, Some(d)) = (feature.kind, feature.depth) {
            if feature.end.is_some() && d >= thickness_of(params, feature.face) {
                return Err(feature_error(format!(
                    "the pocket of the sketch {} has a draft angle and needs a floor",
                    feature.sketch
                )));
            }
            if d > thickness_of(params, feature.face) {
                return Err(feature_error(format!(
                    "the pocket of the sketch {} is deeper than the material of the face {}",
                    feature.sketch,
                    feature.face.name()
                )));
            }
        }
        Ok(())
    }

    /// The rules of a feature that stands on another one: what it stands on is still there, and
    /// a pocket has a floor that stays inside the material under it.
    fn check_standing(params: &EnclosureParams, feature: &Feature) -> Result<(), CadError> {
        let thickness = thickness_of(params, feature.face).get();
        let refused = |why: &str| {
            Err(feature_error(format!(
                "the sketch {}: {why}",
                feature.sketch
            )))
        };
        if -feature.level.get() >= thickness {
            return refused("the floor it stands on is gone");
        }
        if feature.kind == FeatureKind::Pocket {
            let Some(depth) = feature.depth else {
                return refused("a pocket through cannot start on another shape");
            };
            let floor = feature.level.get().saturating_sub(depth.get());
            let limit = feature.host_base.map_or(-thickness, Length::get);
            if floor <= limit {
                return refused("the pocket is deeper than the material under it");
            }
        }
        Ok(())
    }

    /// The parameters.
    pub fn params(&self) -> &EnclosureParams {
        &self.params
    }

    /// The treatment of the edges.
    pub fn edging(&self) -> &Edging {
        &self.edging
    }

    /// The holes by id (ordered by id, so every listing is the same).
    pub fn holes(&self) -> &BTreeMap<Id, Hole> {
        &self.holes
    }

    /// The posts by id (ordered by id, so every listing is the same).
    pub fn posts(&self) -> &BTreeMap<Id, Post> {
        &self.posts
    }

    /// The fixing of the lid, if there is one.
    pub fn lid(&self) -> Option<&Lid> {
        self.lid.as_ref()
    }

    /// Whether the enclosure has posts or a fixing of the lid.
    pub fn has_mounting(&self) -> bool {
        !self.posts.is_empty() || self.lid.is_some()
    }

    /// The holes that the fixing of the lid has over the posts or at the corners, in the top face.
    /// They are derived every time and never stored.
    pub fn lid_holes(&self) -> Vec<Hole> {
        self.derived_lid_holes().unwrap_or_default()
    }

    /// The holes of the faces and then the holes of the lid fixing.
    pub fn all_holes(&self) -> Vec<Hole> {
        let mut all: Vec<Hole> = self.holes.values().cloned().collect();
        all.extend(self.lid_holes());
        all
    }

    pub(crate) fn derived_lid_holes(&self) -> Result<Vec<Hole>, CadError> {
        match &self.lid {
            Some(lid) => lid_holes_of(
                self.params.wall,
                self.params.inner_length,
                self.params.inner_width,
                &self.posts,
                lid,
            ),
            None => Ok(Vec::new()),
        }
    }

    /// The size of a face: its width (along u) and its height (along v).
    pub fn face_size(&self, face: Face) -> (Length, Length) {
        face_size_of(&self.params, face)
    }

    /// The volume of material of the empty box in cubic nanometres: the outer box minus the inner
    /// space. Holes and the treatment of the edges are not subtracted.
    pub fn material_volume_nm3(&self) -> i128 {
        let (x, y, z) = self.params.outer();
        let outer = i128::from(x.get()) * i128::from(y.get()) * i128::from(z.get());
        let inner = i128::from(self.params.inner_length.get())
            * i128::from(self.params.inner_width.get())
            * i128::from(self.params.inner_height.get());
        outer - inner
    }

    fn check_hole(&self, hole: &Hole, ignoring: Option<Id>) -> Result<(), CadError> {
        let derived = self.derived_lid_holes()?;
        Self::check_hole_in(
            &self.params,
            &self.edging,
            &self.holes,
            &derived,
            hole,
            ignoring,
        )
    }

    /// Everything against the given parameters and edging: the holes one after the other, then the
    /// holes of the lid fixing, the posts and the lid.
    fn check_all(&self, params: &EnclosureParams, edging: &Edging) -> Result<(), CadError> {
        Self::check_state(params, edging, &self.holes, &self.posts, self.lid.as_ref())
    }

    /// The whole state: every hole against the others, the holes that the lid fixing derives
    /// against the holes and each other, every post against the walls, the other posts and the
    /// holes of the floor, and the lid itself.
    fn check_state(
        params: &EnclosureParams,
        edging: &Edging,
        holes: &BTreeMap<Id, Hole>,
        posts: &BTreeMap<Id, Post>,
        lid: Option<&Lid>,
    ) -> Result<(), CadError> {
        let derived = match lid {
            Some(lid) => lid_holes_of(
                params.wall,
                params.inner_length,
                params.inner_width,
                posts,
                lid,
            )?,
            None => Vec::new(),
        };
        let mut accepted: BTreeMap<Id, Hole> = BTreeMap::new();
        for (id, hole) in holes {
            Self::check_hole_in(params, edging, &accepted, &derived, hole, None)?;
            accepted.insert(*id, hole.clone());
        }
        let mut earlier: Vec<Hole> = Vec::new();
        for hole in &derived {
            Self::check_hole_in(params, edging, holes, &earlier, hole, None)?;
            earlier.push(hole.clone());
        }
        Self::check_posts(params, holes, posts)?;
        if let Some(lid) = lid {
            Self::check_lid(params, posts, lid)?;
        }
        Ok(())
    }

    /// Every post against the box: its own shape, its height, the walls, the other posts and the
    /// holes of the floor. A post may touch a wall or another post; it may not overlap them.
    fn check_posts(
        params: &EnclosureParams,
        holes: &BTreeMap<Id, Hole>,
        posts: &BTreeMap<Id, Post>,
    ) -> Result<(), CadError> {
        let (il, iw, ih) = (
            i128::from(params.inner_length.get()),
            i128::from(params.inner_width.get()),
            i128::from(params.inner_height.get()),
        );
        let wall = i128::from(params.wall.get());
        let outer_y = i128::from(params.outer().1.get());
        let mut seen: Vec<&Post> = Vec::new();
        for post in posts.values() {
            post.check_shape()?;
            if i128::from(post.height.get()) >= ih {
                return Err(CadError::PostHeight(format!(
                    "post {}: not lower than the inner height",
                    post.name
                )));
            }
            let d = i128::from(post.footprint_diameter().get());
            let (x, y) = (i128::from(post.x.get()), i128::from(post.y.get()));
            // twice the distance from the centre to each wall is at least the footprint
            if 2 * x < d || 2 * (il - x) < d || 2 * y < d || 2 * (iw - y) < d {
                return Err(CadError::PostPlace(format!(
                    "post {}: meets a wall",
                    post.name
                )));
            }
            for other in &seen {
                let od = i128::from(other.footprint_diameter().get());
                let (dx, dy) = (x - i128::from(other.x.get()), y - i128::from(other.y.get()));
                if 4 * (dx * dx + dy * dy) < (d + od) * (d + od) {
                    return Err(CadError::PostPlace(format!(
                        "posts {} and {}: overlap",
                        post.name, other.name
                    )));
                }
            }
            for hole in holes.values().filter(|h| h.face == Face::Bottom) {
                let (su, sv) = hole.style.footprint(hole.diameter);
                let across = if hole.style.is_round() {
                    su
                } else {
                    let sq = u128::try_from(su * su + sv * sv).unwrap_or(0);
                    i128::try_from(isqrt_u128(sq) + 1).unwrap_or(i128::MAX)
                };
                // the hole of the floor in the frame of the inner space
                let hx = i128::from(hole.u.get()) - wall;
                let hy = outer_y - i128::from(hole.v.get()) - wall;
                let (dx, dy) = (x - hx, y - hy);
                if 4 * (dx * dx + dy * dy) < (d + across) * (d + across) {
                    return Err(CadError::PostPlace(format!(
                        "post {}: meets the hole {} of the floor",
                        post.name, hole.name
                    )));
                }
            }
            seen.push(post);
        }
        Ok(())
    }

    /// The fixing of the lid against the box: the screw hole and its recess, and the lip.
    fn check_lid(
        params: &EnclosureParams,
        posts: &BTreeMap<Id, Post>,
        lid: &Lid,
    ) -> Result<(), CadError> {
        if lid.hole_diameter.get() <= 0 {
            return Err(CadError::NotPositive("lid screw hole"));
        }
        if lid.clearance.get() < 0 {
            return Err(CadError::NotPositive("lid clearance"));
        }
        if !lid.style.is_round() {
            return Err(CadError::LidFixing(
                "the head of a lid screw is round: use a plain hole, a countersink or a counterbore"
                    .into(),
            ));
        }
        lid.style.check(lid.hole_diameter, params.lid)?;
        if let Some(lip) = &lid.lip {
            if lip.thickness.get() <= 0 {
                return Err(CadError::NotPositive("lip thickness"));
            }
            if lip.depth.get() <= 0 {
                return Err(CadError::NotPositive("lip depth"));
            }
            let (il, iw, ih) = (
                i128::from(params.inner_length.get()),
                i128::from(params.inner_width.get()),
                i128::from(params.inner_height.get()),
            );
            let depth = i128::from(lip.depth.get());
            if depth >= ih {
                return Err(CadError::LidFixing(
                    "the lip is as deep as the inner space".into(),
                ));
            }
            // the ring starts one clearance inside the walls and is one thickness wide
            let ring = i128::from(lid.clearance.get()) + i128::from(lip.thickness.get());
            if 2 * ring >= il.min(iw) {
                return Err(CadError::LidFixing("the lip leaves no opening".into()));
            }
            for post in posts.values() {
                // a post that reaches the height of the lip must stay inside the ring
                if i128::from(post.height.get()) > ih - depth {
                    let d = i128::from(post.outer_diameter.get());
                    let (x, y) = (i128::from(post.x.get()), i128::from(post.y.get()));
                    if 2 * x < d + 2 * ring
                        || 2 * (il - x) < d + 2 * ring
                        || 2 * y < d + 2 * ring
                        || 2 * (iw - y) < d + 2 * ring
                    {
                        return Err(CadError::LidFixing(format!(
                            "post {}: meets the centring lip",
                            post.name
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn check_hole_in(
        params: &EnclosureParams,
        edging: &Edging,
        holes: &BTreeMap<Id, Hole>,
        extra: &[Hole],
        hole: &Hole,
        ignoring: Option<Id>,
    ) -> Result<(), CadError> {
        if hole.diameter.get() <= 0 {
            return Err(CadError::NotPositive("hole diameter"));
        }
        hole.style
            .check(hole.diameter, thickness_of(params, hole.face))?;
        let (w, h) = face_size_of(params, hole.face);
        let (su, sv) = hole.style.footprint(hole.diameter);
        let (u, v) = (i128::from(hole.u.get()), i128::from(hole.v.get()));
        // the distance to an edge that is rounded or chamfered is at least the size of the
        // treatment, because the face is not flat there
        let [u_low, u_high, v_low, v_high] = hole.face.neighbours();
        let margin_to = |side: Face| {
            i128::from(
                params
                    .edge_margin
                    .get()
                    .max(edging.treatment_of(hole.face, side).size().get()),
            )
        };
        // 2 * (distance from the centre to an edge) >= size + 2 * margin
        let inside = |c: i128, size: i128, extent: i128, low: Face, high: Face| {
            2 * c >= extent + 2 * margin_to(low) && 2 * (size - c) >= extent + 2 * margin_to(high)
        };
        if !inside(u, i128::from(w.get()), su, u_low, u_high)
            || !inside(v, i128::from(h.get()), sv, v_low, v_high)
        {
            return Err(CadError::HoleOutsideFace(hole.name.clone()));
        }
        // the lid and the floor have the rounded or chamfered corners of the vertical edges; the
        // circle that holds the opening (and its margin) must stay inside the corner
        if matches!(hole.face, Face::Top | Face::Bottom) {
            let (wu, hv) = (i128::from(w.get()), i128::from(h.get()));
            let across = if hole.style.is_round() {
                su
            } else {
                let sq = u128::try_from(su * su + sv * sv).unwrap_or(0);
                i128::try_from(isqrt_u128(sq) + 1).unwrap_or(i128::MAX)
            };
            let r2 = across + 2 * i128::from(params.edge_margin.get());
            let s = i128::from(edging.vertical.size().get());
            for (cu, cv) in [(u, v), (wu - u, v), (u, hv - v), (wu - u, hv - v)] {
                let clear = match edging.vertical {
                    Treatment::Sharp => true,
                    // the circle of radius r2 / 2 inside the arc of radius s centred at (s, s)
                    Treatment::Round(_) => {
                        cu >= s
                            || cv >= s
                            || (2 * s >= r2
                                && 4 * ((s - cu) * (s - cu) + (s - cv) * (s - cv))
                                    <= (2 * s - r2) * (2 * s - r2))
                    }
                    // at least r2 / 2 from the line u + v = s
                    Treatment::Chamfer(_) => {
                        let d = cu + cv - s;
                        d > 0 && 2 * d * d >= r2 * r2
                    }
                };
                if !clear {
                    return Err(CadError::HoleOutsideFace(hole.name.clone()));
                }
            }
        }
        let web = i128::from(params.min_web.get());
        let apart = |other: &Hole| -> bool {
            let (du, dv) = (u - i128::from(other.u.get()), v - i128::from(other.v.get()));
            let (ou, ov) = other.style.footprint(other.diameter);
            if hole.style.is_round() && other.style.is_round() {
                // 4 * distance^2 >= (size + other size + 2 * web)^2
                let need = su + ou + 2 * web;
                4 * (du * du + dv * dv) >= need * need
            } else {
                // the rectangles that hold the openings do not come within the web of each other
                2 * du.abs() >= su + ou + 2 * web || 2 * dv.abs() >= sv + ov + 2 * web
            }
        };
        for (other_id, other) in holes {
            if other.face != hole.face || Some(*other_id) == ignoring {
                continue;
            }
            if !apart(other) {
                return Err(CadError::HolesOverlap(
                    hole.name.clone(),
                    other.name.clone(),
                ));
            }
        }
        for other in extra {
            if other.face == hole.face && !apart(other) {
                return Err(CadError::HolesOverlap(
                    hole.name.clone(),
                    other.name.clone(),
                ));
            }
        }
        Ok(())
    }

    /// Applies an operation and returns the operation that undoes it. When the operation is
    /// refused the enclosure is exactly as it was.
    pub fn apply(&mut self, op: Operation) -> Result<Operation, CadError> {
        match op {
            Operation::AddHole { id, hole } => {
                if self.holes.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                self.check_hole(&hole, None)?;
                self.check_floor_hole_against_posts(id, &hole)?;
                self.check_holes_against_fins(id, &hole)?;
                self.holes.insert(id, hole);
                Ok(Operation::RemoveHole { id })
            }
            Operation::RemoveHole { id } => {
                self.not_in_a_pattern(&id)?;
                match self.holes.remove(&id) {
                    Some(hole) => Ok(Operation::AddHole { id, hole }),
                    None => Err(CadError::HoleId(id)),
                }
            }
            Operation::ReplaceHole { id, hole } => {
                self.not_in_a_pattern(&id)?;
                let old = self.holes.get(&id).ok_or(CadError::HoleId(id))?.clone();
                self.check_hole(&hole, Some(id))?;
                self.check_floor_hole_against_posts(id, &hole)?;
                self.check_holes_against_fins(id, &hole)?;
                self.holes.insert(id, hole);
                Ok(Operation::ReplaceHole { id, hole: old })
            }
            Operation::SetParams(params) => {
                params.check()?;
                self.edging.check(&params)?;
                // every hole must still be valid against the new parameters, one after the other
                self.check_all(&params, &self.edging)?;
                for feature in self.features.values() {
                    Self::check_feature(&params, feature)?;
                }
                self.check_fins_in(
                    &params,
                    &self.edging,
                    &self.holes,
                    &self.posts,
                    self.lid.as_ref(),
                    &self.fins,
                )?;
                let old = self.params;
                self.params = params;
                Ok(Operation::SetParams(old))
            }
            Operation::SetEdging(edging) => {
                edging.check(&self.params)?;
                self.check_all(&self.params, &edging)?;
                self.check_fins_in(
                    &self.params,
                    &edging,
                    &self.holes,
                    &self.posts,
                    self.lid.as_ref(),
                    &self.fins,
                )?;
                let old = self.edging;
                self.edging = edging;
                Ok(Operation::SetEdging(old))
            }
            Operation::AddPost { id, post } => {
                if self.posts.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                let mut posts = self.posts.clone();
                posts.insert(id, post);
                self.check_posts_and_lid(&posts, self.lid.as_ref())?;
                self.posts = posts;
                Ok(Operation::RemovePost { id })
            }
            Operation::RemovePost { id } => {
                self.not_in_a_pattern(&id)?;
                let mut posts = self.posts.clone();
                let post = posts.remove(&id).ok_or(CadError::HoleId(id))?;
                self.check_posts_and_lid(&posts, self.lid.as_ref())?;
                self.posts = posts;
                Ok(Operation::AddPost { id, post })
            }
            Operation::ReplacePost { id, post } => {
                self.not_in_a_pattern(&id)?;
                let old = self.posts.get(&id).ok_or(CadError::HoleId(id))?.clone();
                let mut posts = self.posts.clone();
                posts.insert(id, post);
                self.check_posts_and_lid(&posts, self.lid.as_ref())?;
                self.posts = posts;
                Ok(Operation::ReplacePost { id, post: old })
            }
            Operation::SetLid(lid) => {
                self.check_posts_and_lid(&self.posts, lid.as_ref())?;
                let old = std::mem::replace(&mut self.lid, lid);
                Ok(Operation::SetLid(old))
            }
            Operation::Extrude {
                id,
                sketch,
                height,
                outlines,
                taper,
            } => {
                if self.features.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                let feature = self.make_feature(
                    FeatureKind::Extrude,
                    &sketch,
                    Some(height),
                    &outlines,
                    taper,
                )?;
                self.features.insert(id, feature);
                Ok(Operation::RemoveFeature { id })
            }
            Operation::Pocket {
                id,
                sketch,
                depth,
                outlines,
                taper,
            } => {
                if self.features.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                let feature =
                    self.make_feature(FeatureKind::Pocket, &sketch, depth, &outlines, taper)?;
                self.features.insert(id, feature);
                Ok(Operation::RemoveFeature { id })
            }
            Operation::AddPattern { id, pattern } => self.add_pattern(id, pattern),
            Operation::RemovePattern { id } => self.remove_pattern(id),
            Operation::AddFins { id, fins } => {
                if self.fins.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                let mut sets = self.fins.clone();
                sets.insert(id, fins);
                self.check_fins_in(
                    &self.params,
                    &self.edging,
                    &self.holes,
                    &self.posts,
                    self.lid.as_ref(),
                    &sets,
                )?;
                self.fins = sets;
                Ok(Operation::RemoveFins { id })
            }
            Operation::RemoveFins { id } => match self.fins.remove(&id) {
                Some(fins) => Ok(Operation::AddFins { id, fins }),
                None => Err(CadError::HoleId(id)),
            },
            Operation::AddPart { id, part } => {
                let limits = self.design_limits().catalog;
                if self.parts.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                if self.parts.len() >= limits.max_instances {
                    return Err(CadError::Part(format!(
                        "more than the {} parts the settings allow",
                        limits.max_instances
                    )));
                }
                part.check(&limits)?;
                check_overlap(&part, self.parts.iter(), &limits)?;
                self.parts.insert(id, part);
                Ok(Operation::RemovePart { id })
            }
            Operation::RemovePart { id } => {
                if self.mates.values().any(|m| m.a == id || m.b == id) {
                    let name = self
                        .parts
                        .get(&id)
                        .map_or_else(String::new, |p| p.name.clone());
                    return Err(CadError::Mate(format!(
                        "{name} is used by a mate (remove the mate first)"
                    )));
                }
                match self.parts.remove(&id) {
                    Some(part) => Ok(Operation::AddPart { id, part }),
                    None => Err(CadError::HoleId(id)),
                }
            }
            Operation::AddMate { id, mate } => {
                let limits = self.design_limits();
                if self.mates.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                if self.mates.len() >= limits.assembly.max_mates {
                    return Err(CadError::Mate(format!(
                        "more than the {} mates the settings allow",
                        limits.assembly.max_mates
                    )));
                }
                mate.check(limits.catalog.max_dimension)?;
                if matches!(mate.kind, MateKind::Turn { .. } | MateKind::Angle { .. })
                    && (self.is_body(&mate.a) || self.is_body(&mate.b))
                {
                    return Err(CadError::Mate(
                        "a turned or swept body cannot be turned by a mate: only its box takes part in the mates"
                            .to_string(),
                    ));
                }
                self.mates.insert(id, mate);
                let solved = self.try_placed_all().and_then(|placed| {
                    placed
                        .iter()
                        .filter(|(id, _)| self.parts.contains_key(id))
                        .try_for_each(|(_, p)| p.check(&limits.catalog))
                });
                match solved {
                    Ok(()) => Ok(Operation::RemoveMate { id }),
                    Err(e) => {
                        self.mates.remove(&id);
                        Err(e)
                    }
                }
            }
            Operation::RemoveMate { id } => match self.mates.remove(&id) {
                Some(mate) => Ok(Operation::AddMate { id, mate }),
                None => Err(CadError::HoleId(id)),
            },
            Operation::AddTurned { id, turned } => {
                let limits = self.design_limits().catalog;
                if self.turned.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                if self.bodies_count() >= limits.max_instances {
                    return Err(CadError::Part(format!(
                        "more than the {} parts and bodies the settings allow",
                        limits.max_instances
                    )));
                }
                turned.check(&limits)?;
                let profiles = self.limits.unwrap_or_else(ProfileLimits::shipped);
                let body = Turned::resolve(&turned, &self.sketches, &profiles)?;
                self.turned.insert(id, body);
                Ok(Operation::RemoveTurned { id })
            }
            Operation::RemoveTurned { id } => {
                self.refuse_if_mated(id)?;
                match self.turned.remove(&id) {
                    Some(body) => Ok(Operation::AddTurned {
                        id,
                        turned: body.spec,
                    }),
                    None => Err(CadError::HoleId(id)),
                }
            }
            Operation::AddSwept { id, swept } => {
                let limits = self.design_limits().catalog;
                if self.swept.contains_key(&id) {
                    return Err(CadError::HoleId(id));
                }
                if self.bodies_count() >= limits.max_instances {
                    return Err(CadError::Part(format!(
                        "more than the {} parts and bodies the settings allow",
                        limits.max_instances
                    )));
                }
                swept.check(&limits)?;
                let profiles = self.limits.unwrap_or_else(ProfileLimits::shipped);
                let body = SweptBody::resolve(&swept, &self.sketches, &profiles)?;
                self.swept.insert(id, body);
                Ok(Operation::RemoveSwept { id })
            }
            Operation::RemoveSwept { id } => {
                self.refuse_if_mated(id)?;
                match self.swept.remove(&id) {
                    Some(body) => Ok(Operation::AddSwept {
                        id,
                        swept: body.spec,
                    }),
                    None => Err(CadError::HoleId(id)),
                }
            }
            Operation::RemoveFeature { id } => {
                if self.features.values().any(|f| f.host == Some(id)) {
                    return Err(feature_error(
                        "an extrusion or a pocket stands on it: remove that one first",
                    ));
                }
                let feature = self.features.remove(&id).ok_or(CadError::HoleId(id))?;
                Ok(match feature.kind {
                    FeatureKind::Extrude => Operation::Extrude {
                        id,
                        sketch: feature.sketch,
                        height: feature.depth.unwrap_or(Length::ZERO),
                        outlines: feature.outlines,
                        taper: feature.taper,
                    },
                    FeatureKind::Pocket => Operation::Pocket {
                        id,
                        sketch: feature.sketch,
                        depth: feature.depth,
                        outlines: feature.outlines,
                        taper: feature.taper,
                    },
                })
            }
        }
    }

    /// The whole state with other posts and another lid fixing.
    fn check_posts_and_lid(
        &self,
        posts: &BTreeMap<Id, Post>,
        lid: Option<&Lid>,
    ) -> Result<(), CadError> {
        Self::check_state(&self.params, &self.edging, &self.holes, posts, lid)?;
        self.check_fins_in(
            &self.params,
            &self.edging,
            &self.holes,
            posts,
            lid,
            &self.fins,
        )
    }

    /// The cooling fins against a hole that is added or replaced under `id`.
    fn check_holes_against_fins(&self, id: Id, hole: &Hole) -> Result<(), CadError> {
        if self.fins.is_empty() {
            return Ok(());
        }
        let mut holes = self.holes.clone();
        holes.insert(id, hole.clone());
        self.check_fins_in(
            &self.params,
            &self.edging,
            &holes,
            &self.posts,
            self.lid.as_ref(),
            &self.fins,
        )
    }

    /// A hole of the floor, added or replaced under `id`, against the posts.
    fn check_floor_hole_against_posts(&self, id: Id, hole: &Hole) -> Result<(), CadError> {
        if hole.face != Face::Bottom || self.posts.is_empty() {
            return Ok(());
        }
        let mut holes = self.holes.clone();
        holes.insert(id, hole.clone());
        Self::check_posts(&self.params, &holes, &self.posts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn params() -> EnclosureParams {
        EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(3),
            min_web: mm(2),
        }
    }

    /// A stable id made from a short name, so the tests can name their holes.
    fn id_of(name: &str) -> Id {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in name.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        ObjectId::from_parts(1_700_000_000_000, (h & 0x0fff) as u16, h).unwrap()
    }

    fn hole(face: Face, u: i64, v: i64, d: i64) -> Hole {
        Hole {
            name: String::new(),
            face,
            u: mm(u),
            v: mm(v),
            diameter: mm(d),
            style: HoleStyle::Plain,
        }
    }

    fn add(name: &str, mut h: Hole) -> Operation {
        h.name = name.into();
        Operation::AddHole {
            id: id_of(name),
            hole: h,
        }
    }

    #[test]
    fn the_outer_size_and_the_material_follow_from_the_parameters() {
        let e = Enclosure::new(params()).unwrap();
        let (x, y, z) = e.params().outer();
        assert_eq!(
            (x.get(), y.get(), z.get()),
            (104_000_000, 64_000_000, 35_000_000)
        );
        // 104*64*35 - 100*60*30 cubic millimetres, and one cubic millimetre is 10^18 cubic nanometres
        let mm3 = 104i128 * 64 * 35 - 100 * 60 * 30;
        assert_eq!(e.material_volume_nm3(), mm3 * 1_000_000_000_000_000_000);
        assert_eq!(e.face_size(Face::Front), (x, z));
        assert_eq!(e.face_size(Face::Left), (y, z));
        assert_eq!(e.face_size(Face::Top), (x, y));
    }

    #[test]
    fn bad_parameters_are_refused_with_the_name_of_the_parameter() {
        let mut p = params();
        p.wall = Length::ZERO;
        assert_eq!(
            Enclosure::new(p).unwrap_err(),
            CadError::NotPositive("wall")
        );
        let mut p = params();
        p.min_web = Length::new(-1).unwrap();
        assert_eq!(
            Enclosure::new(p).unwrap_err(),
            CadError::NotPositive("min_web")
        );
        let mut p = params();
        p.inner_length = Length::new((1 << 40) - 10).unwrap();
        assert!(matches!(
            Enclosure::new(p),
            Err(CadError::LengthOutOfRange(_))
        ));
    }

    #[test]
    fn holes_must_lie_inside_their_face_with_the_margin() {
        let mut e = Enclosure::new(params()).unwrap();
        // the front face is 104 x 35 mm; a 6 mm hole needs its centre 6 mm from every edge
        assert!(e.apply(add("a", hole(Face::Front, 6, 6, 6))).is_ok());
        let before = e.clone();
        assert_eq!(
            e.apply(add("b", hole(Face::Front, 5, 20, 6))).unwrap_err(),
            CadError::HoleOutsideFace("b".into())
        );
        assert_eq!(
            e.apply(add("c", hole(Face::Front, 50, 30, 6))).unwrap_err(),
            CadError::HoleOutsideFace("c".into())
        );
        assert_eq!(e, before, "a refused operation leaves the model unchanged");
        assert_eq!(
            e.apply(add("d", hole(Face::Top, 50, 20, 0))).unwrap_err(),
            CadError::NotPositive("hole diameter")
        );
    }

    #[test]
    fn holes_of_one_face_keep_their_web_and_other_faces_do_not_matter() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(add("a", hole(Face::Front, 20, 17, 6))).unwrap();
        // centres 8 mm apart, diameters 6 + 6 and a web of 2: the least distance is 8 mm
        assert!(e.apply(add("b", hole(Face::Front, 28, 17, 6))).is_ok());
        assert_eq!(
            e.apply(add("c", hole(Face::Front, 20, 24, 6))).unwrap_err(),
            CadError::HolesOverlap("c".into(), "a".into())
        );
        // the same place on the back face is free
        assert!(e.apply(add("c", hole(Face::Back, 20, 24, 6))).is_ok());
    }

    #[test]
    fn names_are_unique_and_must_exist_to_be_removed_or_replaced() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(add("a", hole(Face::Front, 20, 17, 6))).unwrap();
        assert_eq!(
            e.apply(add("a", hole(Face::Back, 20, 17, 6))).unwrap_err(),
            CadError::HoleId(id_of("a"))
        );
        assert_eq!(
            e.apply(Operation::RemoveHole { id: id_of("z") })
                .unwrap_err(),
            CadError::HoleId(id_of("z"))
        );
        assert_eq!(
            e.apply(Operation::ReplaceHole {
                id: id_of("z"),
                hole: hole(Face::Front, 20, 17, 6)
            })
            .unwrap_err(),
            CadError::HoleId(id_of("z"))
        );
    }

    #[test]
    fn every_operation_has_an_exact_inverse() {
        let mut e = Enclosure::new(params()).unwrap();
        let start = e.clone();
        let mut undo = Vec::new();
        undo.push(e.apply(add("a", hole(Face::Front, 20, 17, 6))).unwrap());
        undo.push(e.apply(add("b", hole(Face::Left, 30, 17, 8))).unwrap());
        // a hole may replace itself with a bigger one at the same place
        undo.push(
            e.apply(Operation::ReplaceHole {
                id: id_of("a"),
                hole: Hole {
                    name: "a".into(),
                    ..hole(Face::Front, 20, 17, 10)
                },
            })
            .unwrap(),
        );
        let mut wider = params();
        wider.inner_length = mm(120);
        undo.push(e.apply(Operation::SetParams(wider)).unwrap());
        undo.push(e.apply(Operation::RemoveHole { id: id_of("b") }).unwrap());
        assert_ne!(e, start);
        while let Some(op) = undo.pop() {
            e.apply(op).unwrap();
        }
        assert_eq!(e, start);
    }

    #[test]
    fn changing_the_parameters_cannot_leave_a_hole_outside() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(add("a", hole(Face::Front, 98, 17, 6))).unwrap();
        let before = e.clone();
        let mut narrower = params();
        narrower.inner_length = mm(80);
        assert_eq!(
            e.apply(Operation::SetParams(narrower)).unwrap_err(),
            CadError::HoleOutsideFace("a".into())
        );
        assert_eq!(e, before);
        let mut bad = params();
        bad.lid = Length::ZERO;
        assert_eq!(
            e.apply(Operation::SetParams(bad)).unwrap_err(),
            CadError::NotPositive("lid")
        );
        assert_eq!(e, before);
    }

    fn rounded(vertical: i64) -> Edging {
        Edging {
            vertical: Treatment::Round(mm(vertical)),
            ..Edging::default()
        }
    }

    #[test]
    fn an_edge_treatment_must_fit_the_box_and_stay_out_of_the_inner_space() {
        let mut e = Enclosure::new(params()).unwrap();
        let before = e.clone();
        // larger than half of the 64 mm width
        let err = e.apply(Operation::SetEdging(rounded(40))).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-019");
        // a chamfer of 5 mm cuts through a wall of 2 mm at the inner corner
        let cut = Edging {
            vertical: Treatment::Chamfer(mm(5)),
            ..Edging::default()
        };
        assert_eq!(
            e.apply(Operation::SetEdging(cut)).unwrap_err().code(),
            "PHOENIX-CAD-019"
        );
        // a size of zero is not a treatment
        let zero = Edging {
            top: Treatment::Chamfer(Length::ZERO),
            ..Edging::default()
        };
        assert_eq!(
            e.apply(Operation::SetEdging(zero)).unwrap_err(),
            CadError::NotPositive("edge treatment")
        );
        assert_eq!(e, before, "a refused operation leaves the model unchanged");
        // a rounding of 5 mm leaves the corner of the inner space inside the material
        assert!(e.apply(Operation::SetEdging(rounded(5))).is_ok());
        assert!(!e.edging().is_sharp());
    }

    #[test]
    fn the_treatments_of_the_lid_and_of_the_floor_must_fit_in_the_height() {
        let tall_wall = EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(10),
            wall: mm(20),
            floor: mm(2),
            lid: mm(2),
            edge_margin: mm(3),
            min_web: mm(2),
        };
        let mut e = Enclosure::new(tall_wall).unwrap();
        let both = Edging {
            top: Treatment::Chamfer(mm(10)),
            bottom: Treatment::Chamfer(mm(10)),
            ..Edging::default()
        };
        // each is valid alone, together they are higher than the 14 mm box
        let top_only = Edging {
            bottom: Treatment::Sharp,
            ..both
        };
        assert!(e.apply(Operation::SetEdging(top_only)).is_ok());
        assert_eq!(
            e.apply(Operation::SetEdging(both)).unwrap_err().code(),
            "PHOENIX-CAD-019"
        );
    }

    #[test]
    fn holes_keep_away_from_a_treated_edge_by_the_size_of_the_treatment() {
        let mut e = Enclosure::new(params()).unwrap();
        // 6 mm hole centred 7 mm from the left edge: fine with the margin of 3 mm
        e.apply(add("a", hole(Face::Front, 7, 17, 6))).unwrap();
        let before = e.clone();
        // once the vertical edges are rounded by 5 mm the hole would need 5 + 3 mm of room
        assert_eq!(
            e.apply(Operation::SetEdging(rounded(5))).unwrap_err(),
            CadError::HoleOutsideFace("a".into())
        );
        assert_eq!(e, before);
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(Operation::SetEdging(rounded(5))).unwrap();
        assert!(e.apply(add("a", hole(Face::Front, 7, 17, 6))).is_err());
        assert!(e.apply(add("a", hole(Face::Front, 8, 17, 6))).is_ok());
    }

    #[test]
    fn a_hole_of_the_lid_stays_inside_the_rounded_or_chamfered_corner() {
        let mut p = params();
        p.edge_margin = mm(1);
        let at = |u: i64, v: i64| {
            let mut h = hole(Face::Top, 0, 0, 6);
            h.name = "t".into();
            h.u = Length::new(u).unwrap();
            h.v = Length::new(v).unwrap();
            Operation::AddHole {
                id: id_of("t"),
                hole: h,
            }
        };
        let mut e = Enclosure::new(p).unwrap();
        e.apply(Operation::SetEdging(rounded(6))).unwrap();
        // a hole of 6 mm with 1 mm of margin has a radius of 4 mm to keep clear of the arc
        // of radius 6 mm whose centre is at (6, 6): 4.5 mm is too near the corner, 5 mm fits
        assert!(e.apply(at(4_500_000, 4_500_000)).is_err());
        assert!(e.apply(at(5_000_000, 5_000_000)).is_ok());
        let mut c = Enclosure::new(p).unwrap();
        c.apply(Operation::SetEdging(Edging {
            vertical: Treatment::Chamfer(mm(3)),
            ..Edging::default()
        }))
        .unwrap();
        // the cut runs through (3, 0) and (0, 3); the hole needs 4 mm from it, so u + v >= 3 + 4 * sqrt(2)
        assert!(c.apply(at(4_000_000, 4_000_000)).is_err());
        assert!(c.apply(at(4_400_000, 4_400_000)).is_ok());
    }

    #[test]
    fn the_edging_has_an_exact_inverse_and_the_parameters_cannot_break_it() {
        let mut e = Enclosure::new(params()).unwrap();
        let start = e.clone();
        let undo = e.apply(Operation::SetEdging(rounded(5))).unwrap();
        assert_eq!(undo, Operation::SetEdging(Edging::default()));
        // a thinner wall would let the rounding reach the inner space
        let mut thin = params();
        thin.wall = mm(1);
        let before = e.clone();
        assert_eq!(
            e.apply(Operation::SetParams(thin)).unwrap_err().code(),
            "PHOENIX-CAD-019"
        );
        assert_eq!(e, before);
        e.apply(undo).unwrap();
        assert_eq!(e, start);
    }

    #[test]
    fn the_neighbours_of_a_face_are_four_other_faces_that_are_not_opposite_to_each_other() {
        for face in Face::ALL {
            let n = face.neighbours();
            for f in n {
                assert_ne!(f, face);
                assert_ne!(f, face.opposite());
            }
            assert_eq!(n[0].opposite(), n[1]);
            assert_eq!(n[2].opposite(), n[3]);
        }
    }

    fn styled(name: &str, u: i64, v: i64, d: i64, style: HoleStyle) -> Operation {
        let mut h = hole(Face::Front, u, v, d);
        h.style = style;
        add(name, h)
    }

    fn um(v: i64) -> Length {
        Length::from_um(v).unwrap()
    }

    #[test]
    fn a_shape_that_does_not_fit_its_hole_or_the_material_is_refused_with_its_own_code() {
        let mut e = Enclosure::new(params()).unwrap();
        let before = e.clone();
        let refused = [
            // the countersink is not wider than the hole
            HoleStyle::Countersunk {
                head_diameter: mm(3),
            },
            // the cone would be as deep as the wall of 2 mm: (7 - 3) / 2
            HoleStyle::Countersunk {
                head_diameter: mm(7),
            },
            // the recess is as deep as the wall
            HoleStyle::Counterbored {
                head_diameter: mm(6),
                depth: mm(2),
            },
            // the recess is not wider than the hole
            HoleStyle::Counterbored {
                head_diameter: mm(3),
                depth: mm(1),
            },
            // a slot shorter than it is wide
            HoleStyle::Oval {
                length: mm(2),
                vertical: false,
            },
        ];
        for style in refused {
            let err = e.apply(styled("s", 30, 17, 3, style)).unwrap_err();
            assert_eq!(err.code(), "PHOENIX-CAD-020", "{style:?}");
        }
        assert_eq!(
            e.apply(styled(
                "s",
                30,
                17,
                3,
                HoleStyle::Counterbored {
                    head_diameter: mm(6),
                    depth: Length::ZERO
                }
            ))
            .unwrap_err(),
            CadError::NotPositive("counterbore depth")
        );
        assert_eq!(
            e.apply(styled(
                "s",
                30,
                17,
                3,
                HoleStyle::Rectangular {
                    height: Length::ZERO
                }
            ))
            .unwrap_err(),
            CadError::NotPositive("rectangular hole height")
        );
        assert_eq!(e, before);
        // a countersink just under the limit is accepted: (6.9 - 3) / 2 is less than 2
        assert!(e
            .apply(styled(
                "ok",
                30,
                17,
                3,
                HoleStyle::Countersunk {
                    head_diameter: um(6_900)
                }
            ))
            .is_ok());
    }

    #[test]
    fn the_opening_of_a_wide_head_or_a_slot_is_what_must_fit_the_face() {
        let mut e = Enclosure::new(params()).unwrap();
        let slot = |u: i64| {
            styled(
                "slot",
                u,
                17,
                4,
                HoleStyle::Oval {
                    length: mm(20),
                    vertical: false,
                },
            )
        };
        // 20 mm along u with 3 mm of margin needs the centre 13 mm from the edge
        assert_eq!(
            e.apply(slot(12)).unwrap_err(),
            CadError::HoleOutsideFace("slot".into())
        );
        assert!(e.apply(slot(13)).is_ok());
        // the same slot upright has 4 mm across and 20 mm along v, but the face is 35 mm high
        let mut up = Enclosure::new(params()).unwrap();
        let upright = |v: i64| {
            styled(
                "slot",
                30,
                v,
                4,
                HoleStyle::Oval {
                    length: mm(20),
                    vertical: true,
                },
            )
        };
        assert!(up.apply(upright(12)).is_err());
        assert!(up.apply(upright(13)).is_ok());
    }

    #[test]
    fn rectangles_and_slots_keep_the_web_with_the_rectangle_that_holds_them() {
        let mut e = Enclosure::new(params()).unwrap();
        // a rectangle 10 mm wide (the diameter) and 4 mm high
        e.apply(styled(
            "r",
            30,
            17,
            10,
            HoleStyle::Rectangular { height: mm(4) },
        ))
        .unwrap();
        // a round hole of 6 mm: 20 = 10 + 6 + 2 * 2 is the least distance of the centres along u
        assert!(e.apply(add("a", hole(Face::Front, 39, 17, 6))).is_err());
        assert!(e.apply(add("a", hole(Face::Front, 40, 17, 6))).is_ok());
        // above the rectangle only the heights count: 4 / 2 + 6 / 2 + 2 = 7 mm
        assert!(e.apply(add("b", hole(Face::Front, 30, 23, 6))).is_err());
        assert!(e.apply(add("b", hole(Face::Front, 30, 24, 6))).is_ok());
    }

    #[test]
    fn changing_the_shape_of_a_hole_has_an_exact_inverse() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(add("a", hole(Face::Front, 30, 17, 6))).unwrap();
        let start = e.clone();
        let mut oval = hole(Face::Front, 30, 17, 6);
        oval.name = "a".into();
        oval.style = HoleStyle::Oval {
            length: mm(12),
            vertical: true,
        };
        let undo = e
            .apply(Operation::ReplaceHole {
                id: id_of("a"),
                hole: oval,
            })
            .unwrap();
        assert_ne!(e, start);
        e.apply(undo).unwrap();
        assert_eq!(e, start);
    }

    #[test]
    fn a_style_grows_in_every_direction_and_keeps_its_depth() {
        let by = um(150);
        assert_eq!(HoleStyle::Plain.grown(by).unwrap(), HoleStyle::Plain);
        assert_eq!(
            HoleStyle::Counterbored {
                head_diameter: mm(6),
                depth: mm(1)
            }
            .grown(by)
            .unwrap(),
            HoleStyle::Counterbored {
                head_diameter: um(6_150),
                depth: mm(1)
            }
        );
        assert_eq!(
            HoleStyle::Oval {
                length: mm(10),
                vertical: true
            }
            .grown(by)
            .unwrap(),
            HoleStyle::Oval {
                length: um(10_150),
                vertical: true
            }
        );
        assert!(HoleStyle::Rectangular {
            height: Length::new((1 << 40) - 1).unwrap()
        }
        .grown(by)
        .is_err());
    }
}

#[cfg(test)]
mod feature_tests {
    use super::*;
    use crate::sketch::SketchPlane;

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn params() -> EnclosureParams {
        EnclosureParams {
            inner_length: mm(100),
            inner_width: mm(60),
            inner_height: mm(30),
            wall: mm(2),
            floor: mm(2),
            lid: mm(3),
            edge_margin: mm(3),
            min_web: mm(2),
        }
    }

    fn id(n: u64) -> Id {
        ObjectId::from_parts(1_700_000_000_000, n as u16, n).unwrap()
    }

    /// A sketch on the top face with the origin at (10, 10) mm: a rectangle of 40 by 25 mm and a
    /// circle of diameter 6 mm in it.
    fn plate(name: &str, u0: i64) -> Sketch {
        let plane = SketchPlane {
            face: Face::Top,
            u0: mm(u0),
            v0: mm(10),
            offset: Length::ZERO,
        };
        let mut k = Sketch::new(name, plane).unwrap();
        k.add_rectangle((mm(0), mm(0)), (mm(40), mm(25))).unwrap();
        let c = k.add_point(mm(20), mm(12)).unwrap();
        k.add_circle(c, mm(3)).unwrap();
        k
    }

    fn with_plate() -> Enclosure {
        let mut e = Enclosure::new(params()).unwrap();
        e.set_sketches(vec![plate("plate", 10)], None);
        e
    }

    fn extrude(n: u64, height: i64) -> Operation {
        Operation::Extrude {
            id: id(n),
            sketch: "plate".into(),
            height: mm(height),
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        }
    }

    fn code<T>(r: Result<T, CadError>) -> &'static str {
        r.err().expect("it is refused").code()
    }

    #[test]
    fn an_extrusion_adds_the_volume_worked_out_by_hand_and_is_undone_exactly() {
        // 40 * 25 * 10 - pi * 3^2 * 10 = 9717.2566 mm3 (python: 9717.256661176918...)
        let mut e = with_plate();
        let before = e.clone();
        let undo = e.apply(extrude(1, 10)).unwrap();
        assert_eq!(undo, Operation::RemoveFeature { id: id(1) });
        let (added, removed) = e.features_volume_nm3();
        assert_eq!(removed, 0);
        assert!(
            (added - 9_717_256_661_176_918_608_538i128).abs() < 10_000_000,
            "{added}"
        );
        let again = e.apply(undo).unwrap();
        assert_eq!(e, before);
        // removing gives back the operation that makes it again
        assert_eq!(again, extrude(1, 10));
        e.apply(again).unwrap();
        assert_eq!(e.features().len(), 1);
        assert_eq!(e.features()[&id(1)].kind, FeatureKind::Extrude);
    }

    #[test]
    fn a_pocket_to_a_depth_and_a_pocket_through_take_away_their_volume() {
        let mut e = with_plate();
        e.apply(Operation::Pocket {
            id: id(1),
            sketch: "plate".into(),
            depth: Some(mm(2)),
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        })
        .unwrap();
        // 971.7256661176918 mm2 * 2 mm
        let (_, two) = e.features_volume_nm3();
        assert!(
            (two - 1_943_451_332_235_383_721i128 * 1_000).abs() < 10_000_000 * 1_000,
            "{two}"
        );
        let mut through = with_plate();
        through
            .apply(Operation::Pocket {
                id: id(2),
                sketch: "plate".into(),
                depth: None,
                outlines: Vec::new(),
                taper: crate::units::Angle::ZERO,
            })
            .unwrap();
        // the lid is 3 mm thick: 971.7256661176918 * 3 = 2915.1769983530755 mm3
        let (_, all) = through.features_volume_nm3();
        assert!(
            (all - 2_915_176_998_353_075_582_561i128).abs() < 100_000_000,
            "{all}"
        );
        // the material of the model goes down by it
        let v = through.material_volume_with_holes().unwrap();
        assert!(!v.exact);
        assert_eq!(v.nm3, through.material_volume_nm3() - all);
    }

    #[test]
    fn what_does_not_fit_is_refused_and_leaves_the_model_as_it_was() {
        let mut e = with_plate();
        let before = e.clone();
        // a pocket deeper than the lid
        let deep = Operation::Pocket {
            id: id(1),
            sketch: "plate".into(),
            depth: Some(mm(4)),
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        };
        assert_eq!(code(e.apply(deep)), "PHOENIX-CAD-037");
        // no height
        assert_eq!(code(e.apply(extrude(1, 0))), "PHOENIX-CAD-037");
        // a sketch that does not exist
        let missing = Operation::Extrude {
            id: id(1),
            sketch: "nothing".into(),
            height: mm(5),
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        };
        assert_eq!(code(e.apply(missing)), "PHOENIX-CAD-037");
        assert_eq!(e, before);
        // out of the face (the lid is 104 mm long: 80 + 40 does not fit)
        let mut wide = with_plate();
        wide.set_sketches(vec![plate("plate", 80)], None);
        assert_eq!(code(wide.apply(extrude(1, 5))), "PHOENIX-CAD-037");
        // a pocket keeps the margin of the edges (3 mm): at 2 mm it is refused, at 3 mm it is not
        let mut near = with_plate();
        near.set_sketches(vec![plate("plate", 2)], None);
        let pocket = |n| Operation::Pocket {
            id: id(n),
            sketch: "plate".into(),
            depth: None,
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        };
        assert_eq!(code(near.apply(pocket(1))), "PHOENIX-CAD-037");
        assert!(near.apply(extrude(2, 5)).is_ok());
        near.set_sketches(vec![plate("plate", 3)], None);
        assert!(near.apply(pocket(3)).is_ok());
        // an id used twice and an id that is not there
        assert_eq!(code(near.apply(extrude(2, 5))), "PHOENIX-CAD-005");
        assert_eq!(
            code(near.apply(Operation::RemoveFeature { id: id(9) })),
            "PHOENIX-CAD-005"
        );
    }

    #[test]
    fn a_sketch_with_a_plane_off_its_face_or_without_a_closed_outline_is_refused() {
        let mut e = Enclosure::new(params()).unwrap();
        let plane = SketchPlane {
            face: Face::Top,
            u0: mm(10),
            v0: mm(10),
            offset: mm(1),
        };
        let mut off = Sketch::new("plate", plane).unwrap();
        off.add_rectangle((mm(0), mm(0)), (mm(10), mm(10))).unwrap();
        e.set_sketches(vec![off], None);
        assert_eq!(code(e.apply(extrude(1, 5))), "PHOENIX-CAD-037");
        let mut open = Sketch::new("plate", SketchPlane::on_face(Face::Top)).unwrap();
        let a = open.add_point(mm(10), mm(10)).unwrap();
        let b = open.add_point(mm(20), mm(10)).unwrap();
        open.add_line(a, b).unwrap();
        e.set_sketches(vec![open], None);
        assert_eq!(code(e.apply(extrude(1, 5))), "PHOENIX-CAD-036");
        assert!(e.features().is_empty());
    }

    #[test]
    fn the_features_are_checked_again_when_the_parameters_change() {
        let mut e = with_plate();
        e.apply(extrude(1, 5)).unwrap();
        let before = e.clone();
        // a lid 40 mm wide cannot hold a plate whose far edge is at 50 mm
        let mut small = params();
        small.inner_length = mm(40);
        assert_eq!(
            code(e.apply(Operation::SetParams(small))),
            "PHOENIX-CAD-037"
        );
        assert_eq!(e, before);
        let mut e2 = with_plate();
        e2.apply(Operation::Pocket {
            id: id(1),
            sketch: "plate".into(),
            depth: Some(mm(3)),
            outlines: Vec::new(),
            taper: crate::units::Angle::ZERO,
        })
        .unwrap();
        // a thinner lid than the pocket is deep
        let mut thin = params();
        thin.lid = mm(2);
        assert_eq!(
            code(e2.apply(Operation::SetParams(thin))),
            "PHOENIX-CAD-037"
        );
    }

    #[test]
    fn a_change_of_the_sketch_changes_the_feature_when_it_is_built_again() {
        let mut e = with_plate();
        e.apply(extrude(1, 10)).unwrap();
        let first = e.features_volume_nm3().0;
        let mut b = Enclosure::new(params()).unwrap();
        let mut bigger = plate("plate", 10);
        let c = bigger.add_point(mm(5), mm(5)).unwrap();
        bigger.add_circle(c, mm(2)).unwrap();
        b.set_sketches(vec![bigger], None);
        b.apply(extrude(1, 10)).unwrap();
        // one more hole of diameter 4 mm: pi * 2^2 * 10 = 125.6637 mm3 less
        let second = b.features_volume_nm3().0;
        let expect = 125.663_706_143_591_73 * 1e18;
        assert!(
            ((first - second) as f64 - expect).abs() < 1e7,
            "{}",
            first - second
        );
    }

    #[test]
    fn the_script_and_the_step_file_draw_the_extrusions_that_the_compensation_refuses() {
        let mut e = with_plate();
        assert!(crate::step::export_step(&e).is_ok());
        let printer = crate::config::Settings::defaults().printer;
        assert!(printer.for_fabrication(&e).is_ok());
        assert!(!crate::scad::to_scad(&e).contains("linear_extrude"));
        e.apply(extrude(1, 10)).unwrap();
        assert!(crate::step::export_step(&e).is_ok());
        assert_eq!(code(printer.for_fabrication(&e)), "PHOENIX-CAD-022");
        assert!(crate::scad::to_scad(&e).contains("linear_extrude"));
    }

    fn tube() -> crate::catalog::Part {
        use crate::catalog::{Part, Shape};
        Part {
            name: "tube-20x20".into(),
            material: "aluminium".into(),
            shape: Shape::Profile {
                width: mm(20),
                height: mm(20),
                wall: Length::ZERO,
                default_cut: mm(300),
                max_cut: mm(2000),
            },
        }
    }

    fn bolt() -> crate::catalog::Part {
        use crate::catalog::{Head, Part, Shape};
        Part {
            name: "bolt".into(),
            material: "steel".into(),
            shape: Shape::Screw {
                metric: "M3".into(),
                diameter: mm(3),
                length: mm(10),
                head: Head::Cylinder,
                head_diameter: Length::new(5_500_000).unwrap(),
                head_height: mm(3),
            },
        }
    }

    fn placed(n: u64, part: crate::catalog::Part, at: [i64; 3], cut: Option<i64>) -> Operation {
        Operation::AddPart {
            id: id(n),
            part: crate::catalog::PartInstance {
                name: format!("piece {n}"),
                library: "lib".into(),
                part,
                at: at.map(mm),
                orientation: crate::catalog::Orientation::default(),
                cut: cut.map(mm),
            },
        }
    }

    #[test]
    fn a_part_is_placed_removed_and_put_back_by_its_inverse() {
        let mut e = Enclosure::new(params()).unwrap();
        let before = e.clone();
        let undo = e.apply(placed(1, tube(), [0, 0, 0], Some(300))).unwrap();
        assert_eq!(undo, Operation::RemovePart { id: id(1) });
        assert_eq!(e.parts().len(), 1);
        // the box is not changed by a part: they are separate bodies
        assert_eq!(e.params(), before.params());
        assert_eq!(e.material_volume_nm3(), before.material_volume_nm3());
        let redo = e.apply(undo).unwrap();
        assert_eq!(redo, placed(1, tube(), [0, 0, 0], Some(300)));
        assert_eq!(e, before);
        e.apply(redo).unwrap();
        // an id that is used, and one that is not
        let e2 = e.apply(placed(1, bolt(), [100, 100, 100], None));
        assert_eq!(e2.unwrap_err().code(), "PHOENIX-CAD-005");
        assert_eq!(
            e.apply(Operation::RemovePart { id: id(9) })
                .unwrap_err()
                .code(),
            "PHOENIX-CAD-005"
        );
        assert_eq!(e.parts().len(), 1);
    }

    #[test]
    fn a_refused_part_leaves_the_model_as_it_was() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(placed(1, tube(), [0, 0, 0], Some(300))).unwrap();
        let before = e.clone();
        for op in [
            // a cut shorter than the least cut, and longer than the bar
            placed(2, tube(), [100, 0, 0], Some(0)),
            placed(2, tube(), [100, 0, 0], Some(2001)),
            // a profile with no cut, and a screw with one
            placed(2, tube(), [100, 0, 0], None),
            placed(2, bolt(), [100, 0, 0], Some(5)),
            // sharing volume with the profile that is there: it fills x from 0 to 20 mm
            placed(2, tube(), [19, 0, 0], Some(300)),
            // farther from the origin than the largest dimension of the settings
            placed(2, tube(), [6_001, 0, 0], Some(300)),
        ] {
            let e2 = e.apply(op);
            assert_eq!(e2.unwrap_err().code(), "PHOENIX-CAD-045");
            assert_eq!(e, before);
        }
        // touching is not sharing, and a screw may go where a profile is
        e.apply(placed(2, tube(), [20, 0, 0], Some(300))).unwrap();
        e.apply(placed(3, bolt(), [5, 5, 5], None)).unwrap();
        assert_eq!(e.parts().len(), 3);
    }

    #[test]
    fn the_settings_say_how_many_parts_there_can_be_and_whether_profiles_may_overlap() {
        let mut e = Enclosure::new(params()).unwrap();
        let mut design = DesignLimits::shipped();
        design.catalog.max_instances = 2;
        design.catalog.refuse_overlap = false;
        e.set_design_limits(design);
        e.apply(placed(1, tube(), [0, 0, 0], Some(300))).unwrap();
        // the overlap is allowed by these settings
        e.apply(placed(2, tube(), [10, 0, 0], Some(300))).unwrap();
        let third = e.apply(placed(3, bolt(), [100, 100, 100], None));
        let error = third.unwrap_err();
        assert_eq!(error.code(), "PHOENIX-CAD-045");
        assert!(
            error.to_string().contains("more than the 2 parts"),
            "{error}"
        );
        assert_eq!(e.parts().len(), 2);
    }

    #[test]
    fn the_parts_come_in_the_order_of_their_ids_and_are_not_part_of_the_box() {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(placed(5, bolt(), [100, 100, 100], None)).unwrap();
        e.apply(placed(2, tube(), [0, 0, 0], Some(300))).unwrap();
        let ids: Vec<Id> = e.parts().keys().copied().collect();
        assert_eq!(ids, vec![id(2), id(5)]);
        // a change of the box does not move or refuse the parts
        let mut wide = params();
        wide.inner_length = mm(120);
        e.apply(Operation::SetParams(wide)).unwrap();
        assert_eq!(e.parts().len(), 2);
    }

    fn mate(n: u64, a: u64, b: u64, kind: crate::assembly::MateKind) -> Operation {
        Operation::AddMate {
            id: id(n),
            mate: crate::assembly::Mate {
                a: id(a),
                b: id(b),
                kind,
            },
        }
    }

    fn two_tubes() -> Enclosure {
        let mut e = Enclosure::new(params()).unwrap();
        e.apply(placed(1, tube(), [0, 0, 0], Some(300))).unwrap();
        e.apply(placed(2, tube(), [100, 100, 100], Some(100)))
            .unwrap();
        e
    }

    #[test]
    fn a_mate_is_added_removed_and_put_back_by_its_inverse() {
        use crate::assembly::MateKind;
        let mut e = two_tubes();
        let before = e.clone();
        let undo = e.apply(mate(5, 1, 2, MateKind::Stack)).unwrap();
        assert_eq!(undo, Operation::RemoveMate { id: id(5) });
        assert_eq!(e.mates().len(), 1);
        // the second tube is 20 x 20 x 100: stacked on the first one (300 mm tall) it is at z = 300
        let placed = e.placed_parts();
        assert_eq!(placed[&id(2)].at[2], mm(300));
        assert_eq!(placed[&id(2)].at[0], mm(100));
        // the position typed for it is still in the model
        assert_eq!(e.parts()[&id(2)].at[2], mm(100));
        let redo = e.apply(undo).unwrap();
        assert_eq!(redo, mate(5, 1, 2, MateKind::Stack));
        assert_eq!(e, before);
        assert_eq!(e.placed_parts()[&id(2)].at[2], mm(100));
        e.apply(redo).unwrap();
        // an id that is used, and one that is not
        let again = e.apply(mate(5, 2, 1, MateKind::Stack));
        assert_eq!(again.unwrap_err().code(), "PHOENIX-CAD-005");
        assert_eq!(
            e.apply(Operation::RemoveMate { id: id(9) })
                .unwrap_err()
                .code(),
            "PHOENIX-CAD-005"
        );
        assert_eq!(e.mates().len(), 1);
    }

    #[test]
    fn a_refused_mate_leaves_the_model_as_it_was() {
        use crate::assembly::{Dim, Edge, MateKind};
        let mut e = two_tubes();
        e.apply(placed(3, bolt(), [200, 200, 200], None)).unwrap();
        e.apply(mate(5, 1, 2, MateKind::Stack)).unwrap();
        let before = e.clone();
        for op in [
            // a part that is not there, and a part joined to itself
            mate(6, 1, 9, MateKind::Stack),
            mate(6, 2, 2, MateKind::Stack),
            // the second tube placed twice along z
            mate(
                6,
                3,
                2,
                MateKind::Align {
                    axis: Dim::Z,
                    edge: Edge::Min,
                },
            ),
            // a cycle: the first tube on the second, which is on the first
            mate(6, 2, 1, MateKind::Stack),
        ] {
            let result = e.apply(op);
            assert_eq!(result.unwrap_err().code(), "PHOENIX-CAD-046");
            assert_eq!(e, before);
        }
        // a part a mate uses cannot be removed, the mate can, and then the part can
        let result = e.apply(Operation::RemovePart { id: id(2) });
        let error = result.unwrap_err();
        assert_eq!(error.code(), "PHOENIX-CAD-046");
        assert!(error.to_string().contains("used by a mate"), "{error}");
        assert_eq!(e, before);
        e.apply(Operation::RemoveMate { id: id(5) }).unwrap();
        e.apply(Operation::RemovePart { id: id(2) }).unwrap();
    }

    #[test]
    fn a_gap_that_leaves_the_largest_distance_is_refused_and_the_count_is_limited() {
        use crate::assembly::MateKind;
        use crate::catalog::Axis;
        let mut e = two_tubes();
        // the first tube ends at z = 300 mm and the farthest a part may lie is 6000 mm
        let far = MateKind::Gap {
            direction: Axis::PlusZ,
            distance: mm(5_800),
        };
        let result = e.apply(mate(5, 1, 2, far));
        assert_eq!(result.unwrap_err().code(), "PHOENIX-CAD-045");
        assert!(e.mates().is_empty());
        let near = MateKind::Gap {
            direction: Axis::PlusZ,
            distance: mm(5_000),
        };
        e.apply(mate(5, 1, 2, near)).unwrap();
        let mut e = two_tubes();
        let mut design = DesignLimits::shipped();
        design.assembly.max_mates = 1;
        e.set_design_limits(design);
        e.apply(mate(5, 1, 2, MateKind::Stack)).unwrap();
        let second = crate::assembly::MateKind::Gap {
            direction: Axis::PlusX,
            distance: mm(1),
        };
        let result = e.apply(mate(6, 1, 2, second));
        let error = result.unwrap_err();
        assert_eq!(error.code(), "PHOENIX-CAD-046");
        assert!(
            error.to_string().contains("more than the 1 mates"),
            "{error}"
        );
        assert_eq!(e.mates().len(), 1);
    }

    #[test]
    fn the_interference_is_found_in_the_positions_the_mates_give() {
        use crate::assembly::{Dim, Edge, MateKind};
        let mut e = two_tubes();
        // typed at (100, 100, 100) the second tube is clear of the first (x 0..20)
        assert!(e.interference().unwrap().conflicts.is_empty());
        // aligned by the lower face in x and y it is over the first one, which is 300 mm tall
        for (n, axis) in [(5, Dim::X), (6, Dim::Y)] {
            e.apply(mate(
                n,
                1,
                2,
                MateKind::Align {
                    axis,
                    edge: Edge::Min,
                },
            ))
            .unwrap();
        }
        let report = e.interference().unwrap();
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(
            (report.conflicts[0].a, report.conflicts[0].b),
            (id(1), id(2))
        );
        // the second tube is 20 x 20 x 100 and lies wholly in the first: 40000 mm3 shared
        assert_eq!(
            report.conflicts[0].shared_nm3,
            40_000_000_000_000_000_000_000
        );
        // stacked it only touches
        e.apply(mate(7, 1, 2, MateKind::Stack)).unwrap();
        assert!(e.interference().unwrap().conflicts.is_empty());
    }

    #[test]
    fn the_mates_are_kept_when_the_model_is_made_for_fabrication() {
        use crate::assembly::MateKind;
        let mut e = two_tubes();
        e.apply(mate(5, 1, 2, MateKind::Stack)).unwrap();
        let printer = crate::config::Settings::defaults().printer;
        let f = printer.for_fabrication(&e).unwrap();
        assert_eq!(f.mates(), e.mates());
        assert_eq!(f.placed_parts(), e.placed_parts());
    }

    #[test]
    fn the_bodies_the_script_leaves_out_are_counted() {
        let mut e = with_plate();
        assert_eq!(e.bodies_not_in_script(), (0, 0));
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        assert_eq!(e.bodies_not_in_script(), (1, 0));
    }

    fn turned_op(n: u64, name: &str, sketch: &str) -> Operation {
        Operation::AddTurned {
            id: id(n),
            turned: crate::turned::TurnedSpec::full_turn(name, sketch, "PLA").unwrap(),
        }
    }

    #[test]
    fn a_turned_body_is_added_and_removed_by_its_exact_inverse() {
        let mut e = with_plate();
        let before = e.clone();
        let undo = e.apply(turned_op(7, "ring", "plate")).unwrap();
        assert_eq!(undo, Operation::RemoveTurned { id: id(7) });
        assert_eq!(e.turned().len(), 1);
        assert_eq!(e.turned()[&id(7)].spec.name, "ring");
        // it is a body of its own: the box and its volume are what they were
        assert_eq!(e.features_volume_nm3(), before.features_volume_nm3());
        let redo = e.apply(undo).unwrap();
        assert_eq!(e, before);
        assert_eq!(redo, turned_op(7, "ring", "plate"));
        e.apply(redo).unwrap();
        assert_eq!(e.turned().len(), 1);
    }

    #[test]
    fn a_refused_turned_body_leaves_the_model_as_it_was() {
        let mut e = with_plate();
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        let before = e.clone();
        // the id is used, the sketch does not exist, the name is empty
        assert!(e.apply(turned_op(7, "again", "plate")).is_err());
        assert_eq!(
            e.apply(turned_op(8, "lost", "nothing")).unwrap_err().code(),
            "PHOENIX-CAD-037"
        );
        assert_eq!(
            e.apply(turned_op(8, "", "plate")).unwrap_err().code(),
            "PHOENIX-CAD-045"
        );
        // a turn of nothing, and a body farther from the origin than the settings allow
        let mut spec = crate::turned::TurnedSpec::full_turn("ring", "plate", "PLA").unwrap();
        spec.angle = crate::units::Angle::ZERO;
        let op = Operation::AddTurned {
            id: id(8),
            turned: spec.clone(),
        };
        assert_eq!(e.apply(op).unwrap_err().code(), "PHOENIX-CAD-007");
        spec.angle = crate::units::Angle::from_deg(90).unwrap();
        spec.at[0] = mm(6_001);
        let op = Operation::AddTurned {
            id: id(8),
            turned: spec,
        };
        assert_eq!(e.apply(op).unwrap_err().code(), "PHOENIX-CAD-045");
        assert!(e.apply(Operation::RemoveTurned { id: id(9) }).is_err());
        assert_eq!(e, before);
    }

    #[test]
    fn the_turned_bodies_count_with_the_parts_against_the_limit_of_the_settings() {
        let mut design = crate::config::DesignLimits::shipped();
        design.catalog.max_instances = 1;
        let mut e = with_plate();
        e.set_design_limits(design);
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        let err = e.apply(turned_op(8, "other", "plate")).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-045");
        assert!(err.to_string().contains("more than the 1 parts"), "{err}");
        assert_eq!(e.turned().len(), 1);
    }

    #[test]
    fn a_turned_body_follows_a_change_of_its_sketch() {
        let mut e = with_plate();
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        let tall = e.turned()[&id(7)].volume_nm3().unwrap();
        // the same steps over a sketch that is not the same one give another body
        let mut again = Enclosure::new(params()).unwrap();
        let mut small = Sketch::new("plate", SketchPlane::on_face(Face::Top)).unwrap();
        small
            .add_rectangle((mm(0), mm(0)), (mm(10), mm(5)))
            .unwrap();
        again.set_sketches(vec![small], None);
        again.apply(turned_op(7, "ring", "plate")).unwrap();
        assert!(again.turned()[&id(7)].volume_nm3().unwrap() < tall);
    }

    #[test]
    fn the_turned_bodies_are_kept_when_the_model_is_made_for_fabrication() {
        let mut e = with_plate();
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        let printer = crate::config::Settings::defaults().printer;
        let f = printer.for_fabrication(&e).unwrap();
        assert_eq!(f.turned(), e.turned());
    }

    fn swept_op(n: u64, name: &str) -> Operation {
        Operation::AddSwept {
            id: id(n),
            swept: crate::swept::SweptSpec {
                name: name.into(),
                profile: "section".into(),
                path: "rail".into(),
                at: [Length::ZERO; 3],
                material: "PLA".into(),
            },
        }
    }

    fn with_rail() -> Enclosure {
        let plane = || SketchPlane::on_face(Face::Front);
        let mut path = Sketch::new("rail", plane()).unwrap();
        let a = path.add_point(mm(0), mm(0)).unwrap();
        let b = path.add_point(mm(100), mm(0)).unwrap();
        path.add_line(a, b).unwrap();
        let mut section = Sketch::new("section", plane()).unwrap();
        section
            .add_rectangle((mm(0), mm(-1)), (mm(4), mm(1)))
            .unwrap();
        let mut e = Enclosure::new(params()).unwrap();
        e.set_sketches(vec![path, section], None);
        e
    }

    #[test]
    fn turned_and_swept_bodies_interfere_with_parts_and_with_each_other_by_their_boxes() {
        let mut e = with_plate();
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        let (lo, hi) = e.turned()[&id(7)].bounds().unwrap();
        let mm_of = |v: i64| v / 1_000_000;
        // a tube far from the body: no pair
        e.apply(placed(1, tube(), [3000, 0, 0], Some(100))).unwrap();
        assert!(e.interference().unwrap().conflicts.is_empty());
        // a tube with its corner a millimetre inside the box of the body
        e.apply(Operation::RemovePart { id: id(1) }).unwrap();
        let inside = [mm_of(lo[0]) + 1, mm_of(lo[1]) + 1, mm_of(lo[2]) + 1];
        e.apply(placed(1, tube(), inside, Some(100))).unwrap();
        let report = e.interference().unwrap();
        assert_eq!(report.conflicts.len(), 1);
        let pair = report.conflicting();
        assert!(pair.contains(&id(1)) && pair.contains(&id(7)), "{pair:?}");
        // a tube that only touches the box is not in conflict
        e.apply(Operation::RemovePart { id: id(1) }).unwrap();
        e.apply(placed(
            1,
            tube(),
            [mm_of(hi[0]), mm_of(lo[1]), mm_of(lo[2])],
            Some(100),
        ))
        .unwrap();
        assert!(e.interference().unwrap().conflicts.is_empty());
        // two bodies in the same place share volume
        e.apply(turned_op(8, "twin", "plate")).unwrap();
        let both = e.interference().unwrap().conflicting();
        assert!(both.contains(&id(7)) && both.contains(&id(8)) && !both.contains(&id(1)));
        // the name of a body is found by its id
        assert_eq!(e.name_of(&id(8)).as_deref(), Some("twin"));
        assert_eq!(e.name_of(&id(1)).as_deref(), Some("piece 1"));
        assert_eq!(e.name_of(&id(99)), None);
        assert!(e.is_body(&id(8)) && !e.is_body(&id(1)));
    }

    #[test]
    fn a_swept_body_is_checked_by_its_box_too() {
        let mut e = with_rail();
        e.apply(swept_op(7, "rail")).unwrap();
        let (lo, _) = e.swept()[&id(7)].bounds().unwrap();
        let at = lo.map(|v| v / 1_000_000 + 1);
        e.apply(placed(1, tube(), at, Some(50))).unwrap();
        let pair = e.interference().unwrap().conflicting();
        assert!(pair.contains(&id(1)) && pair.contains(&id(7)), "{pair:?}");
    }

    #[test]
    fn a_mate_places_a_body_by_its_box_and_a_body_cannot_be_turned_by_one() {
        use crate::assembly::MateKind;
        let mut e = with_plate();
        e.apply(placed(1, tube(), [0, 0, 0], Some(100))).unwrap();
        e.apply(turned_op(7, "ring", "plate")).unwrap();
        // the body stands on the tube: the lower face of its box on the upper face of the tube
        e.apply(mate(5, 1, 7, MateKind::Stack)).unwrap();
        // the position typed is what the recipe holds; the bodies are moved when the mates are
        // applied to the built model
        assert_eq!(e.turned()[&id(7)].spec.at, [Length::ZERO; 3]);
        e.place_bodies();
        let (lo, _) = e.turned()[&id(7)].bounds().unwrap();
        assert_eq!(lo[2], mm(100).get());
        assert_eq!(e.turned()[&id(7)].spec.at[0], Length::ZERO);
        assert!(e.interference().unwrap().conflicts.is_empty());
        // applying the mates again changes nothing
        let once = e.clone();
        e.place_bodies();
        assert_eq!(e, once);
        // a part is placed relative to a body in the same way
        e.apply(placed(2, tube(), [500, 500, 500], Some(40)))
            .unwrap();
        e.apply(mate(6, 7, 2, MateKind::Stack)).unwrap();
        let (_, hi) = e.turned()[&id(7)].bounds().unwrap();
        assert_eq!(e.placed_parts()[&id(2)].at[2].get(), hi[2]);
        assert_eq!(e.parts()[&id(2)].at[2], mm(500));
        // a body cannot be turned by a mate, and the mate is not kept
        let kept = e.mates().len();
        let turn = mate(8, 1, 7, MateKind::Turn { quarters: 1 });
        assert_eq!(code(e.apply(turn)), "PHOENIX-CAD-046");
        assert_eq!(e.mates().len(), kept);
        // a body that a mate uses is not taken away until the mate is
        assert_eq!(
            code(e.apply(Operation::RemoveTurned { id: id(7) })),
            "PHOENIX-CAD-046"
        );
        e.apply(Operation::RemoveMate { id: id(5) }).unwrap();
        e.apply(Operation::RemoveMate { id: id(6) }).unwrap();
        e.apply(Operation::RemoveTurned { id: id(7) }).unwrap();
        // a mate with a body that is not there is refused
        assert_eq!(
            code(e.apply(mate(9, 1, 7, MateKind::Stack))),
            "PHOENIX-CAD-046"
        );
    }

    #[test]
    fn a_swept_body_that_a_mate_uses_is_not_taken_away() {
        use crate::assembly::MateKind;
        let mut e = with_rail();
        e.apply(placed(1, tube(), [0, 0, 0], Some(100))).unwrap();
        e.apply(swept_op(7, "rail")).unwrap();
        e.apply(mate(5, 1, 7, MateKind::Stack)).unwrap();
        assert_eq!(
            code(e.apply(Operation::RemoveSwept { id: id(7) })),
            "PHOENIX-CAD-046"
        );
        e.place_bodies();
        let (lo, _) = e.swept()[&id(7)].bounds().unwrap();
        assert_eq!(lo[2], mm(100).get());
        e.apply(Operation::RemoveMate { id: id(5) }).unwrap();
        e.apply(Operation::RemoveSwept { id: id(7) }).unwrap();
    }

    #[test]
    fn a_swept_body_is_added_and_removed_by_its_exact_inverse_and_a_refused_one_changes_nothing() {
        let mut e = with_rail();
        let before = e.clone();
        let undo = e.apply(swept_op(7, "rail")).unwrap();
        assert_eq!(undo, Operation::RemoveSwept { id: id(7) });
        assert_eq!(e.swept().len(), 1);
        let redo = e.apply(undo).unwrap();
        assert_eq!(e, before);
        e.apply(redo).unwrap();
        let once = e.clone();
        // the id is used, the name is empty, a sketch is missing
        assert!(e.apply(swept_op(7, "again")).is_err());
        assert_eq!(
            e.apply(swept_op(8, "")).unwrap_err().code(),
            "PHOENIX-CAD-045"
        );
        let mut lost = swept_op(8, "lost");
        if let Operation::AddSwept { swept, .. } = &mut lost {
            swept.path = "nothing".into();
        }
        assert_eq!(e.apply(lost).unwrap_err().code(), "PHOENIX-CAD-037");
        assert!(e.apply(Operation::RemoveSwept { id: id(9) }).is_err());
        assert_eq!(e, once);
    }

    #[test]
    fn the_swept_bodies_count_with_the_parts_and_the_turned_bodies_against_the_limit() {
        let mut design = crate::config::DesignLimits::shipped();
        design.catalog.max_instances = 1;
        let mut e = with_rail();
        e.set_design_limits(design);
        e.apply(swept_op(7, "first")).unwrap();
        let err = e.apply(swept_op(8, "second")).unwrap_err();
        assert!(err.to_string().contains("more than the 1 parts"), "{err}");
        assert_eq!(e.swept().len(), 1);
    }

    #[test]
    fn the_swept_bodies_are_kept_when_the_model_is_made_for_fabrication() {
        let mut e = with_rail();
        e.apply(swept_op(7, "rail")).unwrap();
        let printer = crate::config::Settings::defaults().printer;
        let f = printer.for_fabrication(&e).unwrap();
        assert_eq!(f.swept(), e.swept());
    }
}
