# The 2D drawing sheets

This page describes `eh3d_phoenix_cad::plans` (the sheet, its views, dimensions, balloons and layers, and its files), the commands `drawing-check` and `drawing-export`, the panel «Planos» of the window and the optional domain `drawing` of the project file. Nothing here has been opened in a drawing program, and the views have been tried on solids made by the tests only.

## What a sheet is

A **sheet** is a format of paper (the ISO series A4 to A0 and any format the settings add), an orientation, a scale (a ratio `n:d`, or `auto`) and a projection (first angle, the default, or third angle; `sheet.projection`). On it there are:

* **views** of the solids of the history, in millimetres on the sheet: the **front** (from the side of the lowest `y`: `x` to the right, `z` up), the **top** (`x` to the right, `y` up), the **right** (from the side of the highest `x`: `y` to the right, `z` up) and the **isometric** (from the front, the right and above), each with its visible edges and, when the view says so, its hidden ones; and the **sketch** view, a sketch of the project drawn in its own plane (a **section** or a **detail** is a view of the front, top, right or isometric kind that says more, below). A view looks at the result of the history (`source tip`), at the solid of one node (`source node ID`) or at a sketch (`source sketch NAME`).
* **section and detail views** of other views (below).
* **dimensions** tied to the model (below).
* **balloons** tied to the bill of materials (below).
* a **title block** and the **layers** the lines are drawn on.

The top and the side views are aligned with the front one by the coordinates of the world they share: in the third angle the top is over the front and the side to its right, in the first angle the top is under it and the side to its left; the isometric view takes the corner the top and the side views leave free; any other view goes in a row to the right. The group is centred in the room the frame leaves. A view can be put by hand (`at X Y`, the lower left corner of its box in micrometres). With the scale `auto` the largest of the standard scales of the settings at which the views fit is taken; with a fixed scale a view that does not fit the frame is a problem (`PHOENIX-CAD-054`).

### Sections and details

A **section** is a view of the front, top or right kind with a cut: `section PARENT LETTERS POSITION`. The plane is across the axis the view looks along (`y` for the front, `z` for the top, `x` for the right) at the position given in nanometres. The half of the solid that lies away from the viewer stays (for the front view the part with `y` above the cut, for the top and the right the part with `z` or `x` below it), its edges are the edges of the view, and the faces the plane leaves open, the **cut faces**, are hatched. The **line of the cut** is drawn in the view named by `PARENT`: a chain line over the whole view and a little past it (`sheet.section.overshoot`), a thick mark at each end (`end_length`), a stem with an arrow that shows where the cut is looked at from (`arrow_length`) and the letters (one to three capitals or digits, used once on the sheet; the next free letters, skipping `I`, `O` and `Q`, are `A`, `B`...). The caption `A-A` goes under the view. The parent has to show the axis of the cut across its picture: a cut across `x` is drawn in the front or the top view, across `y` in the top, across `z` in the front or the right one; the isometric and the sketch views show none (`PHOENIX-CAD-059`). A plane that does not cut the solid, or leaves nothing of it, is a problem of the view, and the rest of the sheet is drawn. A **broken section** (an offset section) is a section whose cut is made of several parallel planes joined by steps: after the `section` line come `cutstep FROM POSITION` lines (nanometres; up to 15), and each plane holds from its `FROM`, along the first axis of the picture of the section (`x` for the front and the top view, `y` for the right one), to the `FROM` of the next; the first plane holds up to the first `FROM`, which must grow. The section is the ordinary one at each plane, cut to its stretch, so the hatched faces add up to the material the planes go through and the step between two planes is not material. The line of the cut shows a chain line along each plane and a thick line for each step, with the marks and the letters at both ends; it is drawn in the view that shows both the axis of the cut and the axis along which the planes follow each other (the top view for a front or a right section, the front view for a top section; another view is `PHOENIX-CAD-059`). The line of a broken cut is not dragged by the pointer; `move_cut` moves every plane by the same distance. A sheet with no broken section is written exactly as before; a program from before the broken section does not know the `cutstep` line and refuses the sheet that has one (`PHOENIX-CAD-054`, the line is not understood), so the sheet is not shown by it.

A **half section** is a section whose `section` line is followed by `half FROM` (nanometres along the first axis of its picture): before `FROM` the solid is seen from outside, with its hidden lines when the view shows them, and from `FROM` on it is the section, without hidden lines; a centre line separates the two, the cut faces are hatched and no cutting line or letters are drawn. A half section has one plane, and `FROM` must lie inside the picture (`PHOENIX-CAD-059`).

The **hatching** is made of parallel lines at an angle from the first axis of the view and a distance apart that are measured on the sheet (`sheet.hatch.angle`, `sheet.hatch.spacing`), numbered from the origin of the sheet so that two views of one part are hatched alike, joined where two cut faces touch and broken by every hole. Each material has its own angle and distance (`sheet.hatch.materials` and `sheet.hatch.material.NAME.*`); the material is the one named by the line `hatch MATERIAL` of the view, or the material of the part when the view looks at one node, or else the default style. A hatching of more lines than `sheet.hatch.max_lines` is a problem of the view. The lines are on the layer `HATCH`, the marks on `SECTION`, the thick marks of the cut on `OUTLINE`, the letters and the captions on `TEXT`.

A **detail** is a view that is the part of another view inside a circle or a rectangle, drawn larger: `detail PARENT LETTER circle U V RADIUS` or `detail PARENT LETTER rect U V WIDTH HEIGHT`, the centre in nanometres in the picture of the parent, which has to be a view of a solid that comes before it and has the same kind. The lines of the parent are cut at the shape; the shape is drawn as the border of the detail and again in the parent, with its letter, on the layer `DETAIL`; the scale of the detail is the `scale` of the view, and the caption is `B (4:1)`. A section and a detail are not the views of the projection: they are not aligned with the others (they go in the row to the right, or where `at` puts them). A **broken view** is not done (`docs/NOT_YET.md`).

### The edges

The coordinates of the prisms cut space into a grid. A line of the grid is an edge of the solid where the four cells round it are one inside, three inside, or two inside across a diagonal. An axis view finds, for each cell of the picture, how near the first material is; an edge is visible when nothing is nearer on either side of it, and a hidden edge that lies on a visible one is left out. The isometric view tests points of each edge against the prisms along the line of sight (the direction `1 -1 1`) and finds where the answer changes to the nanometre. The work is limited by `sheet.max_cells`, `sheet.max_edges` and `sheet.max_iso_tests`; beyond them the view is refused with `PHOENIX-CAD-053`.

## Associative dimensions

A dimension names the things of the model it measures by ids that do not change, and its value is worked out from the model every time the sheet is evaluated, so editing a parameter of the history changes the value and the drawing and nothing else has to be done.

| Kind | References | Value |
|---|---|---|
| `linear` | two faces of a node, across the same axis | the distance between them |
| `cumulative` | three or more faces across the same axis; the first is the datum | the distance from the datum to each of the others, stacked |
| `chain` | three or more faces across the same axis | the distance from each face to the next one, on one line, with an arrow at each end of each run |
| `ordinate` | three or more faces across the same axis; the first is the origin | the coordinate of each of the others from the origin, written at the end of its extension line under a line with no arrows; the origin is written `0` |
| `radius`, `diameter` | a circle or an arc of a sketch | the radius, or twice it |
| `angle` | two lines of a sketch | the angle between their directions, from 0 to 180 degrees |

A face is `ref face NODE-ID x|y|z min|max`: the lowest or the highest face of the box that holds the solid of the node. An element of a sketch is `ref element NUMBER SKETCH-NAME`. A length is drawn in the front, top and right views (in the one that shows its axis), a radius, a diameter and an angle in a sketch view. The style (text height, arrows, distances, decimals) is in the section `[sheet]` of the settings (`sheet.dim.*`).

The kind `cumulative` is the parallel (baseline) dimension: every distance from the datum, one line for each, stacked `sheet.dim.step` apart (or the `step` of the dimension).

**Placing.** A dimension with no `offset` is put by the sheet: the dimensions of one view that run along the same side are taken in the order of the file and each goes on the first line, counted outward from the view, where it does not meet another along its line (with `sheet.dim.clearance` of room between them), so that dimensions that overlap are stacked and the ones that do not share the line; at most `sheet.max_auto_dims` of a sheet are placed this way. A dimension with an `offset` stays where it was put.

**Dragging.** The picture of the sheet in the panel takes the pointer: pressing on a dimension line takes it (`PlanState::begin_drag`, the nearest line under the pointer within two millimetres), moving drags it and the `offset` follows the pointer on a multiple of `sheet.dim.drag_snap` within a metre (`drag_to`); a locked layer refuses. The logic, `DimLine::hit` and `DimLine::offset_for`, is tested without a window; the drawing of the pointer in the window has not been opened on a screen.

**Tolerances.** A dimension of lengths (not an angle) can carry a tolerance, written next to every value: `tol class H7`, `tol class g6` or a fit `tol class H7/g6` (a hole over a shaft), worked out from the table of `iso286` at the value of the dimension, or `tol dev UPPER LOWER` in nanometres. The text follows `sheet.dim.tol_style` (`class`: `25.00 H7`; `deviation`: `25.00 +0.021/0`, a fit `... | -0.007/-0.020`; `both`: `25.00 H7 (+0.021/0)`) with `sheet.dim.tol_decimals` decimals (`limits`: the two limits of the size, `25.021/25.000`, in place of the value), and `+-` when the two deviations are alike. A class that is not in the table, a hole over a hole, a class on an angle, or deviations the wrong way round are `PHOENIX-CAD-058` when the dimension is set or read; a combination only the size can tell (a `k` above IT7, a size beyond 500 mm or not above nothing) makes the dimension a problem of the evaluation with the same code, and it is not drawn. The table that ships says `verified = false`, and the panel says so in a note until a checked table replaces it.

**Orphans.** A dimension whose thing is gone (the node was removed or is not a feature, it failed to build or has no solid, the project has no history, the sketch or its element is not in the project) is an orphan: `PHOENIX-CAD-055` with the reason. It is neither drawn with an old value nor dropped. A dimension that cannot be made (faces across different axes, lines that are parallel, a kind of dimension that its view cannot show, a view that could not be made) is `PHOENIX-CAD-056`.

## The bill of materials and the balloons

The bill is derived from the history. The parts are the boxes that end up in the result: the walk starts at the tip (or at every feature no other one takes), goes through a move to its input, through a union to both inputs and through a difference to the first input only (what is cut away is a tool, not a part); an array of `n` copies multiplies the quantity of what is below it by `n`; an intersection is one part of its own; a suppressed feature gives what its first input gave. A line has the item number, the quantity, the description (the name of the node unless the drawing says otherwise) and the material (`sheet.default_material` unless the drawing says otherwise).

**Stable numbers.** A part is a node and keeps its item number when the history is edited: a number is given the first time a part is seen, in the order the walk finds it, and is kept in the drawing (`item NODE-ID NUMBER`); it is never taken back or given to another part. The balloon (`balloon ID NAME`, `part NODE-ID`, `at`, `to`) shows the number of its part; a balloon whose part is not in the bill is `PHOENIX-CAD-057`. The bill is written as comma separated values (`drawing-export ... --format bom`), safe to open in a spreadsheet, and drawn as a table above the title block (`sheet.bom.*`).

## Stacks of tolerances

A **stack** is a chain of linear dimensions of the sheet: each link adds to the gap (`+`) or takes from it (`-`). Every evaluation reads the measured size and the tolerance of each dimension and writes a table at the upper left corner of the frame with the nominal gap, the worst case, the root sum square and the share of each link (the same sums as `tolerance-stack`). With a required gap (`required MIN MAX`, `-` for a free side) it says whether it is met. A link that is not a measured linear dimension, a dimension with no tolerance or with a fit, and a gap that the worst case takes outside what is required are problems of the sheet (`PHOENIX-CAD-058`). The panel adds one from a text such as `Gap: +width; -hole; min=0.1; max=0.5`, and `drawing-export PROJECT OUT.csv --format stack` writes the results. The size of the tables is `sheet.stack.width` and `sheet.stack.row`.

## Revisions and title blocks

The table of revisions (`revision NUMBER`, `date TEXT`, `description TEXT`, `author TEXT`) is drawn at the upper right corner of the frame, the oldest first, and the views leave room for it (`sheet.revisions.*`: row, width, the most revisions, and whether the mark is a letter, `A`, `B` ... `AA`, or a number). The date and the author are free texts that the program never fills in or reads (no clock), and may be empty. A number is given when the revision is added and is never given again, even when a revision is taken away (`nextrevision`); a table out of order, a text of more than one line or an empty description is `PHOENIX-CAD-060`.

The settings can hold more than one title block: `sheet.titleblock.*` is `default` and `sheet.titleblock.templates` names others, each with `sheet.titleblock.template.NAME.width|row|columns|fields`; `sheet.titleblock.template` says which a new sheet has, and a sheet chooses its own with `titleblock NAME`.

## Broken views

A long part can be drawn without the middle of its length. A front, top or right view of a solid (not a section, not a detail, not a sketch and not the isometric view) takes the line `break u|v FROM TO` (nanometres, in the coordinates of the picture: `u` runs across it, `v` up it). The range from `FROM` to `TO` is left out; what is left of the part on both sides is drawn `sheet.break.gap` apart (a length of the part, before the scale), and a zigzag mark (`sheet.break.teeth`, `sheet.break.amplitude`, `sheet.break.overshoot`) closes each side on the layer `BREAK`. The dimensions are worked out from the model, so a dimension across the break still says the **real** length (`200.00` for a bar of 200 mm drawn 140 mm long); only its line is as long as the picture. A face that lies inside the range is drawn on the first mark. The views of the projection are aligned by the world coordinates they share, so a view that is broken is no longer aligned with the others along the axis of the break. A cut line drawn in a broken view follows the squeeze and is not dragged.

`PHOENIX-CAD-061` says when a break is not valid: a range that ends before it starts or is not longer than the gap, a range outside the picture of the view (the sheet is worked out and the problem is reported), a break of a view that cannot have one, a detail of a broken view, or a broken view that does not fit the frame of the sheet even after the break.

## Notes with a leader

A note is a free text of one line (`sheet.note.max_chars`) with a leader to a view or to a face, on the layer `NOTE` (the sheet can lock or hide it like any other). Its anchor is either a point of the picture of a view (`anchor view VIEW U V`, nanometres, which moves with the view) or a face of the box of a node of the history as a view shows it (`anchor face VIEW NODE AXIS SIDE`, which follows the model and is reported with `PHOENIX-CAD-055` when the node is gone). `centre 1` ends the leader with the cross of a centre mark (`sheet.note.centre_mark`) instead of an arrow. A note can instead be a symbol (`symbol roughness any|required|prohibited` or `symbol weld fillet|square|v|u arrow|other ALL FIELD`, never with a centre mark): its text is what the symbol says (`Ra 1.6`, the size of the weld), the roughness V stands where the note is with a leader to the surface, and the arrow of a weld ends at the anchor with its reference line starting where the note is; the shapes are the ones of `drawing-symbol` (`symbols.rs`) and the arrow must be longer than the height of the text. `PHOENIX-CAD-062` says when a note is not valid (empty, more than one line, longer than the settings allow, an anchor that is not there, more notes than `sheet.max_notes`).

## Attributes of an object

A part of the history can carry free attributes, pairs of a key and a value (`attr KEY VALUE` in the record of its node of the history, sorted by key; see [HISTORY.md](HISTORY.md)). The limits are all in the settings: the number per part (`sheet.attr.max_per_node`), the length of a key and of a value (`attr.key_max`, `attr.value_max`) and the characters (`attr.key_charset` for the keys, `attr.value_charset` = `printable` or `ascii` for the values). They feed the sheet in two optional ways: `sheet.bom.attr_columns` adds a column for each key to the table of the bill and to the comma separated values, and `sheet.titleblock.from_attr` (`field:key` pairs) fills a field of the title block that the drawing leaves empty from that attribute of the part the first view looks at (the only part of the bill when no view names a node). A value that the drawing gives for the field wins. `PHOENIX-CAD-063` says when an attribute is not valid. The attributes are kept in the history, with the node, and not in the drawing. A drawing written before they moved (`drawing 2` with `attr` lines in the record `part`) is still read: the sheet shows those attributes, and the panel hands them over to the history when it keeps the project (the history is then written as version 2 and the drawing without them). An attribute that cannot be handed over (its node is not in the history, the history holds the key with another value, or the limits refuse it) stays in the drawing and is written back as it was, so none is lost; where the two disagree the history counts.

## Layers

The layers are `OUTLINE` (visible edges), `HIDDEN`, `CENTER`, `DIMENSION`, `TEXT`, `BALLOON`, `FRAME`, `SECTION`, `HATCH`, `DETAIL`, `BREAK` (the marks of a broken view) and `NOTE` (the notes with a leader), with a colour, a width, a type of line (continuous, dashed, dash-dot), and whether they are shown and whether they are locked, all from the settings (`sheet.layer.*`; the width is `thick`, `thin` or a length, from `sheet.line_group`). The drawing can change them for itself (`layer NAME visible|locked|color|width VALUE`). A layer that is hidden is left out of every file. A locked layer cannot be changed: a view cannot be added to or taken from a locked `OUTLINE`, a dimension on a locked layer cannot be added or removed, a locked `BALLOON` or `FRAME` refuses balloons and fields of the title block. The type of line follows ISO 128 in spirit (dashes for hidden edges, dash-dot for centre lines).

**Groups of lines.** The thick line of the sheet is one of the groups of the standard in `sheet.line_groups` (0.25, 0.35, 0.5, 0.7, 1, 1.4 and 2 mm); the thin line is half of it and the extra thick one (`extra`) twice. A layer whose width is `thick`, `thin` or `extra` follows the group, so a sheet that says `linegroup 500` is drawn with the 0.5 mm group whatever the settings say; a width in micrometres stays. The pattern of the broken lines (the dash and the gap, and for the dash-dot the dot and the second gap, in tenths of the width of the line) is `sheet.linetype.dashed` and `sheet.linetype.dashdot`.

## The title block

`sheet.titleblock.*` says which fields it has (`organisation title number revision author scale sheet material` by default), in how many columns, how wide and how tall, and the values the fields have unless the drawing says otherwise (`field KEY TEXT`). The words that name the fields are words of the window in the language asked for (`--lang`), a field with another name shows its key; `scale` and `sheet` are worked out. A value goes in as it is typed, in any language.

## Symbols of roughness and of welding

A note can be a symbol (above). A **weld** has one of the signs `fillet`, `square`, `v`, `u`, `bevel`, `j`, `spot`, `seam`, `plug` or `back`, on the side of the arrow, on the other side or, with the line `both 1`, on both; `contour flush|convex|concave` adds the shape of the finished weld and `tail TEXT` a text in the tail of the reference line. A **roughness** can carry `lay parallel|perpendicular|crossed|multi|circular|radial|particulate`, `around 1` (every surface round the outline) and `allowance TEXT` (the machining allowance). The shapes are those of `symbols.rs`: they follow the usual look of the symbols and have not been compared with a standard. `drawing-symbol` takes the same choices.

## The file: the domain `drawing`

The domain is optional (a program that does not know it keeps it byte for byte) and its text is in one canonical form with a version; the lines it does not know, those that start with `x-`, are kept where they were (in the head, or after the record they belong to). A text that is not in the canonical form is refused (`PHOENIX-CAD-054`), so what is read is what is written. The grammar is in the documentation of `plans::model`.

```text
drawing 1                          (drawing 2 when the sheet has a break, a note or, in a drawing written before the attributes moved to the history, an attribute)
format A4
orientation landscape
scale auto
projection third
nextitem 2
nextrevision 2
titleblock compact
linegroup 500
field title Bracket
layer CENTER visible 0
item <node id> 1
part <node id>
material aluminium
description Base plate
attr partno A-100
view <id> front front
source tip
hidden 1
section <view id> A 15000000
cutstep 25000000 10000000
hatch steel
detail <view id> B circle 10000000 0 3000000
break u 60000000 140000000
dim <id> linear width
ref face <node id> x min
ref face <node id> x max
view <view id>
step 9000
tol class H7/g6
layer DIMENSION
revision 1
date 2026-01-05
description First issue
author A. Author
balloon <id> b1
part <node id>
at 50000 50000
to 60000 60000
note <id> Deburr all edges
anchor face <view id> <node id> x min
at 150000 120000
centre 1
layer NOTE
```

The text is written as `drawing 1` and stays readable by a program that knows that version only, until a break or a note is used (or a drawing written before the attributes moved still holds one); then it is `drawing 2`. A text that says `drawing 1` and has one of them, or `drawing 2` and has none, is not in the one canonical form and is refused.

## The commands

`eh3d-phoenix-cad drawing-check PROJECT [--text] [--lang CODE] [--config FILE]` builds the history and the sketches, evaluates the sheet and reports every view, dimension and balloon as comma separated values (`record,name,state,code,detail`) or as lines for a person in the language of `--lang`. Exit 0: the sheet agrees with the model (a project without a sheet passes). Exit 1: the verification did not pass, or the command could not run (a file that cannot be read, a drawing that is not one). Exit 2: a wrong use.

`eh3d-phoenix-cad drawing-export PROJECT OUT [--format svg|pdf|dxf|bom] [--create] [--sheet NAME] [--portrait] [--scale auto|N:D] [--force] [--overwrite]` writes the sheet as SVG, PDF (the writer of the drawings of the box, with no dependency) or a simple DXF (R12 text: lines, circles, arcs and texts on the layers), or the bill as comma separated values (the format follows the extension when `--format` is not given). The files are the same bytes for the same project: no date, no host, no version. `--hide A,B` leaves layers out and `--only A,B` keeps those alone. `--view NAME` writes the edges of one view in the true size of the part (DXF or SVG, the lower left corner of the picture at the origin, no frame, dimensions or words); a broken view and a detail are refused. A PDF has one optional content group for each layer, so a viewer can switch them off, and a title with other letters than ASCII is kept; a DXF has its line types from the settings and the size of the paper as its extents. It writes nothing while the check does not pass (exit 1) unless `--force` is given, and never over a file that exists unless `--overwrite` is given. `--create` makes the four views of the result of the history for a project that has no sheet; the project file is not touched.

## The panel «Planos»

What was added to a sheet can be removed one by one (the list "Remove") and the last changes undone; a view that a section, a detail or a note points at is not removed. The panel uses the settings of the window and reads and keeps the sheet of a project of the suite (`.eh3d`).

The window has a panel `drawing` (title in the eight languages) in the arrangement of the Model and Review workspaces and in the menu Tools. It reads the sheet of the project that is open: the head line, the views, the dimensions with their values, the balloons, the bill, the layers (shown and locked from check boxes), the problems in red, and a small picture of the sheet. The buttons create the sheet from the history, update it from the model, keep it in the project file (the numbers of the items are fixed then; the other domains are written back as they are, and a later save of the project keeps the sheet) and write it as SVG next to the project (a file that is there is replaced when the order is given a second time). One set of buttons, with no modes (the panel has a single view): a list of the views of the sheet and, under «Edit the sheet», **Add revision** (date, description and author), **Dimension the view** (the two overall sizes of the part, tied to the faces of its node), **Dimension the sheet** (the same for every front, top and right view that has no dimension yet, in one pass), **Add section** (the kind and the position in millimetres, with the next free letters), **Add broken section** (the same position for the first plane and the steps as `FROM:POSITION` in millimetres, apart by semicolons), **Add note** (the text, to the middle of the chosen view), **Add roughness symbol** and **Add weld symbol** (the text is what the symbol says; the kind of sign and the side, all round and on-site marks are chosen beside the buttons) and **Break the view** (the range in millimetres, `u` ticked when it runs across the picture) with a button to make it whole again. Four buttons take what they need from the text field: **Fill title block field** (`field=value`, no value takes it away), **Set part material** (`part: material; description`, the part by the name of its node), **Add balloon** (the name of the part; it lands beside the chosen view and is dragged from there) and **Set tolerance** (`dimension: tolerance`, where the tolerance is a class of ISO 286, one deviation in millimetres for both sides, two for the upper and the lower one, or nothing). The pointer takes what is under it, in this order: a balloon (the circle, or the end of its leader when that is nearer), the text of a note, the line of a cut and the line of a dimension, and drags it; the cut lands on a multiple of `sheet.note.drag_snap` of the sheet and the plane of the section is moved in the model, the balloons and the notes land on the same grid, and the lines of the dimensions on `sheet.dim.drag_snap`. A locked layer refuses (`PHOENIX-CAD-054`). The lines and the actions are `plans::panel`, `plans::drag` and `plans::brk`, tested without a screen. An arrangement saved before the panel existed loads whole and the panel is brought back from the menu. The window has never been opened on a screen.

## The settings

The section `[sheet]` of `phoenix-cad-drawing.default.cfg` (printed by `eh3d-phoenix-cad config`, read from the file given with `--config`) holds every tuned value: the formats (`sheet.format.NAME = 210 mm x 297 mm`, short side by long side), the default format, orientation and scale, the standard scales, the projection, the margin and the gap between views, the style of the dimensions, the balloons, the title block, the table of the bill, the groups of lines and the pattern of the broken lines, the hatching (`sheet.hatch.*`), the marks of sections and details (`sheet.section.*`), the tolerances and the placing and dragging of dimensions (`sheet.dim.tol_style`, `tol_decimals`, `clearance`, `drag_snap`), the table of revisions (`sheet.revisions.*`), the broken view (`sheet.break.*`), the notes (`sheet.note.*`), the free attributes (`sheet.attr.*`, `sheet.bom.attr_columns`, `sheet.titleblock.from_attr`), the other title blocks, the layers and the limits (`sheet.max_file_bytes`, `max_views`, `max_dims`, `max_auto_dims`, `max_balloons`, `max_notes`, `max_parts`, `max_extra_lines`, `max_extra_bytes`, `max_text`, `max_cells`, `max_edges`, `max_iso_tests`).

## Limits of what is done

* The views are of solids of aligned prisms; a broken view is cut along one axis of the picture at a time, a section along planes that are not parallel is only the command `section-broken --path`, no section across an axis that is not one of the three, and a section or a detail of a sketch view is not made. A section is cut across one axis at a time and its hatching is by material, not by pattern.
* The tolerance is written on one line next to the value (`25.00 H7`), not stacked, and the table of ISO 286 that ships agrees with published tables of manufacturers but has not been compared with the text of the standard (`docs/EXPORT.md`).
* The dimension lines, the cut lines, the balloons and the notes are dragged in the picture of the panel; the views are not dragged. The symbols of roughness and of welding are notes with a symbol and are dragged like them; the button "Add tolerance chain" turns the links typed in the text (as for `tolerance-stack`, apart by semicolons) into a note with the gap, the worst case and the statistical estimate of the moment (it is not tied to the model). The attributes belong to the part, so they are in the history and follow its node when it is copied into another project.
* The angle of a dimension and the isometric projection use floating point, rounded to a micrometre on the sheet; the same program on another system could differ in the last micrometre.
* The extension lines start at the box of the node, not at the edge of the face.
* The isometric view decides what is hidden by testing four places along each edge and then finding where two of them differ. A part narrow enough to cover an edge only between two of those places is not noticed, and that stretch is drawn as visible.
* The PDF uses the font Helvetica of the viewer for the Latin words. When the language is Japanese or Chinese, a text with a character that Helvetica lacks is set in an embedded font: a subset of Noto Sans CJK (SIL Open Font License 1.1, in `docs/THIRD_PARTY_NOTICES`) that the program carries and cuts down again to the glyphs of the sheet, written into the file as hexadecimal text (so the file stays ASCII and the same sheet gives the same bytes). The words of the program and the text a person typed are set the same way; a character that the carried font lacks (it has those of the texts of the program and the usual punctuation, about 1200 characters, not every Han character) is written as a question mark. The text can be copied out of the PDF (the file has the table that gives the characters back). The font has been read back by the tests and by a PDF reader program used for the check here; no viewer of the owner has opened it.
* Nothing has been compared with a drawing program; every state in `REQUIREMENTS.md` stays `prototype` and `evidence=simulator`.
