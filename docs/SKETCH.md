# EH3D-PHOENIX-CAD: the 2D sketch

A sketch is a drawing on a plane of the box (points, lines, circles, arcs, ellipses and spans of a spline) that is held together by constraints. The person says what must be true (this line is horizontal, that circle is tangent to these two lines, this side is 40 mm) and the solver moves the drawing until it is. The library part is `eh3d_phoenix_cad::sketch`; it needs no window. The window draws it (see *The window*), the sketches of a project are kept in the project file (see *The sketches in the project file*), and a closed outline can be raised from a face or cut into it (see *Extrusions and pockets*).

## The plane

A sketch lives on a **plane**: one of the six faces of the box, an origin given as a distance along the two axes of the face (`u0`, `v0`) and an offset along the normal of the face, positive outwards. The axes are the ones of the frame of the face (`datum::Datum::of_face`), so a point of the sketch becomes a point of the model with `SketchPlane::to_model`, and a point of the model that lies in the plane becomes a point of the sketch with `from_model` (a point off the plane is refused). All coordinates are `Length`, integer nanometres, like the rest of the model.

## The geometry

| Element | Made of | Unknowns of the solver |
|---|---|---|
| Point | two coordinates | `x`, `y` |
| Line | two points | none: it follows its points |
| Circle | a centre point and a radius | `radius` |
| Arc | a centre and a start and an end point, counter-clockwise from the start to the end | none; the end is kept as far from the centre as the start is |
| Ellipse | a centre point, a point at the end of the first semi-axis (it gives that semi-axis and the turn of the ellipse) and the length of the second semi-axis, at a right angle to the first (it may be the longer one) | `semi_minor`; five degrees of freedom with the two points |
| Spline | one span of a uniform cubic B-spline: four different control points; the curve runs from `(P0 + 4 P1 + P2) / 6` to `(P1 + 4 P2 + P3) / 6`, and a chain of spans that share three control points with the next one is smooth (the second derivative is continuous), a closed one too | none; the control points are points |
| Polyline | points and the lines between them (the last back to the first when closed); the lines share their points, so nothing has to be glued | the points |
| Rectangle | four points, four lines and four constraints (two horizontal, two vertical) | the points; four degrees of freedom are left (the position of a corner, the width and the height) |

Any element can be marked as **construction**: it guides the drawing and takes part in the constraints, and it is not part of the profile.

The identifiers are counters inside the sketch (`e1`, `e2` for elements and `c1`, `c2` for constraints). The same steps give the same identifiers and an identifier that has been removed is never given again. An element that another element or a constraint is made of cannot be removed.

## The constraints

Geometric:

| Constraint | Holds when | Rows |
|---|---|---|
| Coincident | two points are the same | 2 |
| Point on object | a point lies on a line (the whole line, not only the segment), a circle or the circle of an arc, an ellipse or a span of a spline | 1 |
| Horizontal / Vertical | a line, or two points, share the second / first coordinate | 1 |
| Parallel | two lines are parallel | 1 |
| Perpendicular | two lines are perpendicular | 1 |
| Tangent | a line touches a circle or an arc, or two of those touch; a line, a circle or an arc touches an ellipse or a span of a spline; a line and an arc, or two arcs, that share an end are tangent there | 1 |
| Equal | two lines have the same length, two circles or arcs the same radius, or two ellipses the same two semi-axes | 1 (2 for ellipses) |
| Equal second semi-axis | two ellipses have the same second semi-axis (the copy of a mirror image or a pattern) | 1 |
| Collinear | two lines lie on one and the same line | 2 |
| Concentric | two circles, arcs or ellipses have the same centre | 2 |
| Collinear points | three points lie on one line | 1 |
| Equal distance | the distance from the first point to the second is the one from the third to the fourth | 1 |
| Equidistant | a point is as far from a second point as it is from a third (it lies on the perpendicular bisector of the two) | 1 |
| Equal angle | the angle from the first line to the second is the angle from the third line to the fourth (a pair is read in its order, so the same two lines in the other order make the opposite angle) | 1 |
| Symmetric about a line | two points are mirror images across a line | 2 |
| Symmetric about a point | two points are mirror images through a point | 2 |
| Symmetric lines | two lines are mirror images across a line (start to start, end to end) | 4 |
| Symmetric circles | two circles or arcs are mirror images across a line: their centres are, and their radii are equal; two ellipses, with the ends of their first semi-axes mirrored too | 3 (5 for ellipses) |
| Midpoint | a point is the midpoint of a line | 2 |
| Fixed | a point is held where it was when the constraint was added | 2 |

Dimensional (each has a value):

| Dimension | Value |
|---|---|
| Distance | between two points, positive |
| Distance X / Y | the coordinate of the second point minus the one of the first (it has a sign) |
| Length | of a line, positive |
| Radius / Diameter | of a circle or an arc, positive |
| First / second semi-axis | of an ellipse, positive (the first is the one towards its point) |
| Angle | from the direction of the first line to the direction of the second, counter-clockwise |
| Angle to the horizontal | from the first axis to the direction of a line, counter-clockwise (a half turn is the same line) |
| Distance from a point to a line | from a point to the whole line through a line, positive; the point keeps the side of the line it is on when the solver starts |

A constraint is checked when it is added: the elements must exist and be of the right kind, the same element cannot be tied to itself, and a dimension that must be positive is positive (`PHOENIX-CAD-032`). A constraint can be turned off without removing it; the solver ignores it.

Two choices that the solver makes from where the drawing is when it starts, because the equations hold on both sides: a **tangent** keeps the side of the line the centre is on (or whether two circles touch from outside or one lies inside the other), a **distance from a point to a line** keeps the side the point is on, and an **angle** (between two lines or to the horizontal) is a direction, so an angle and the same angle plus a half turn are the same constraint and the one nearer to the drawing is kept. Draw the sketch roughly as it should be and the solver keeps it that way. The constraints collinear, distance from a point to a line and angle to the horizontal are written in the sketch file as `collinear`, `point_line_distance` and `line_angle`; a program that does not know them refuses the file and names the kind, so a sketch that uses them should not be shared with an older program.

## Dimensions that follow the variables

A dimension holds a value and, if wanted, an **expression**: a variable of the project (`width`), or a formula over variables and the constants of the settings (`width / 2 + 2 mm`, `30 deg + 15 deg`), in the language described in `EXPRESSIONS.md`. `Sketch::resolve_dimensions(variables, settings)` calculates every expression and sets the values. It is all or nothing: when one expression fails (an unknown name, a length where an angle is wanted, a result that must be positive and is not) nothing changes and the error names the dimension.

## The solver

Every constraint gives one or two **residuals**, numbers that are zero when the constraint holds (a distance minus its value; for two lines that must be parallel, the offset of the second end of one from the other line). The unknowns are the coordinates of the points, the radii of the circles and the second semi-axes of the ellipses, in millimetres. The solver looks for the values that make every residual zero:

A point on an ellipse is one row: the point taken into the axes of the ellipse, put in `x^2/a^2 + y^2/b^2 - 1` and multiplied by `a b / (a + b)` so that it is a length (for a circle it is the distance to the circle to the first order; it is smooth also at the centre). A point on a span of a spline is one row: the distance from the point to the nearest point of the span, with the sign of the side of the curve it is on (the nearest point is the best of `spline_samples + 1` samples of the span refined by `spline_steps` steps of Newton, kept inside the span, so a point beyond an end of the span is not on it).

A **tangent with an ellipse or a span of a spline** looks for the point of contact too: the parameter of a span, or the cosine and the sine of the parameter of an ellipse held on the unit circle by a row of its own, is an unknown of the solver, which starts from the best of a fixed set of samples of the curve. Two rows say that the point is on the line (or at the radius of the circle) and that the curve runs along the line (or square to the radius). A solution that needs a point beyond an end of a span is reported as not converged. Two curves cannot be tangent to each other, and a spline takes no equality, centre or dimension (refused with `PHOENIX-CAD-032`).

A sketch that has a semi-axis dimension, an equal second semi-axis, or a tangent, equality, concentricity or symmetry of a curve is written as version 5 of the sketch file.

1. it starts from the positions of the sketch;
2. at each step it builds the Jacobian by central differences and solves `(J'J + lambda I) d = -J'r` (damped least squares, Levenberg and Marquardt) by Cholesky; the step is cut to the largest step of the settings;
3. the step is kept when the sum of squares goes down, and the damping then shrinks; otherwise the damping grows, until a step is kept or the damping passes its maximum;
4. it stops when no residual is larger than the tolerance, when it has used all its steps, or when no step gets nearer.

When it succeeds the points and radii are rounded to the nanometre and written into the sketch. For the sketch of a rectangle of 40 by 25 mm with its centre held at the origin, the corners come out at exactly (-20, -12.5), (20, -12.5), (20, 12.5) and (-20, 12.5) mm.

The result is one of three:

| Outcome | Meaning | The sketch |
|---|---|---|
| Solved | The constraints hold. The **degrees of freedom** left are the unknowns minus the rank of the Jacobian; zero means fully constrained. | moved to the solution |
| Over-constrained | Some constraints add nothing to the ones before them (their rows of the Jacobian are a combination of earlier rows). **Redundant**: the sketch has a solution and the constraint repeats others. **In conflict**: it has none and the solver stopped at the least bad place. Each is listed with the earlier constraints it depends on. | unchanged |
| Not converged | The solver used all its steps, or could not get nearer without being at a conflict. The message gives the steps and the largest residual. | unchanged |

`Outcome::into_result` turns the last two into the errors `PHOENIX-CAD-033` and `PHOENIX-CAD-034`. `Sketch::degrees_of_freedom` counts the degrees of freedom of the sketch where it is, without moving anything.

The solver is deterministic bit for bit: it uses only sums, products, quotients and square roots (which every platform computes the same way, with no fused operations) and, for angles, the integer table of sines of `units::Angle`; the loops run in a fixed order. Solving the same sketch with the same settings gives the same bits on every computer; solving a solved sketch changes nothing. The one exception is a search that takes longer than `time_limit_ms`: it stops there and leaves the sketch as it was.

Limits to know: the matrices are dense, so a sketch is limited by the settings to a few hundred elements; the solver finds a solution near the drawing and does not look for the other ones; a conflict is found by comparing rows of the Jacobian, so two constraints that are nearly but not exactly dependent (closer than the rank tolerance) are treated as dependent.

The numeric part of all this (the steps above, the rank of the rows and the list of the redundant and the conflicting constraints) is the crate `eh3d-phoenix-cad-solver`, which knows nothing of sketches: `Sketch::solve` builds the residual rows of its constraints, hands them to the engine and writes the solution back (see `docs/HISTORY.md` for the contract of the crate).

## The settings

All tuned values are in `phoenix-cad-sketch.default.cfg` (section `[sketch]`), read with `SketchSettings::with_user_config`; the code holds none. A user file only needs the keys it changes, and can be the same file as the other settings.

| Key | Default | Meaning |
|---|---|---|
| `tolerance` | 0.00000001 | mm: the largest residual of a solution |
| `max_iterations` | 100 | steps before the solver gives up |
| `max_step` | 50 | mm: the largest move of any coordinate in one step |
| `fd_step` | 0.0001 | mm: the step of the central differences |
| `rank_tolerance` | 0.000001 | relative size under which a row adds nothing |
| `damping_start`, `damping_factor`, `damping_max` | 0.001, 10, 1e12 | the damping of the least squares |
| `stall_tolerance` | 0.0000001 | the gradient under which the solver is at a minimum that is not a solution |
| `time_limit_ms` | 15000 | ms after which the search for a solution stops and says that it did not converge; 0 for no limit |
| `spline_samples`, `spline_steps` | 16, 8 | the samples of a span of a spline from which the search for its nearest point starts, and the steps of Newton that refine it |
| `max_elements`, `max_constraints` | 500, 1000 | the most of each in a sketch |
| `max_file_bytes` | 1048576 | the largest sketch file read |
| `max_sketches` | 64 | the most sketches a project keeps in its file |
| `profile_join` | 0.001 | mm: two ends of lines and arcs this near (on each axis) are the same corner of an outline |
| `profile_min_area` | 0.01 | mm2: an outline, or a hole in it, with less area than this is refused |
| `profile_chord` | 0.005 | mm: the most an arc or a circle sags from the straight lines that stand for it in the checks and in the drawing |
| `check_near` | 0.1 | mm: `sketch-check` names two points nearer than this that no constraint joins |
| `check_angle` | 1 | degrees: `sketch-check` names a line nearer than this to horizontal or vertical without being so |

## The sketches in the project file

The sketches of a project are kept **inside the project file**, in a domain of their own named `sketch`, beside the domain `mechanical`. The envelope of the project does not change: a domain is a name, `optional` or `critical`, its length in bytes and its bytes. The domain `sketch` is `optional` and has its own version in its first line, so a program that does not know it opens the project, keeps the domain byte for byte and writes it back as it was. A project that has no sketch has no such domain and is the same file as before. The code is `sketch::domain` and the contract is in `PROJECT_DOMAIN.md`.

```text
sketch 1
[sketch]
phoenix-sketch 1
name plate
plane top 0 0 0
next 5 3
e1 point 0 0
e2 point 40000000 0
e3 line e1 e2
c1 on horizontal e3
c2 on distance_x e1 e2 40000000 = width / 2
[sketch]
phoenix-sketch 1
name ...
```

Each `[sketch]` is followed by the text of one sketch in the form below (its first line is `phoenix-sketch 1`, or `phoenix-sketch 2` when the sketch has one of the kinds of constraint that came with the second version: `collinear`, `point_line_distance`, `line_angle`, `concentric`, `symmetric_lines` and `symmetric_circles`; this program reads both, writes the lowest version that can hold the sketch, refuses a file of version 1 that has one of those kinds, and a program that reads only version 1 refuses a file of version 2 with the two versions in the message, so a sketch that does not use the newer kinds is still read by it), and the sketches come in the order of their names (a name is used once). Lengths are integer nanometres and angles integer nano-degrees. The line of an element may end with `construction`; a constraint is `on` or `off` (`ref` and `refoff` for a reference dimension, which need `phoenix-sketch 3`); a dimension may end with ` = ` and its expression. An ellipse is written `ellipse CENTRE AXIS_END SEMI_MINOR` and a span of a spline `spline P0 P1 P2 P3`; a sketch that has either is written as `phoenix-sketch 4` (a file of an older version that has one is refused, and a program that reads only the older versions refuses the file with its version). The text written is always the same for the same sketches. A text that is not in that one form, a sketch that does not hold together, two sketches of one name or more sketches than `max_sketches` allows is refused with `PHOENIX-CAD-035`, and the message names the sketch.

* **Old projects**: a project without the domain opens as it always did, with no sketch, and saving it writes no domain.
* **A domain this program does not know to read**: of a newer version, or damaged, the project opens **read-only** with the error in the status bar, the steps that need the sketch are shown as failed, and nothing can be written over it; the bytes stay as they were.
* **The sketch file** (`.phoenixsketch`, `sketch::file`) is the same text of one sketch in a file of its own, with its own version, written atomically with numbered copies and read under `max_file_bytes`. It is no longer where a project keeps its sketch: it is the way **in** (a file is opened in the window and kept in the project with *Keep in project*, or `Window::import_sketch_file` does both in one step, as one entry of the history) and the way **out** (*Save* writes the sketch being edited, `Window::export_sketch_file` one of the project). Opening a project that has no sketch of its own, with `--view sketch`, opens the file of that name next to it (`box.phoenixproj` goes with `box.phoenixsketch`) when there is one, so that the sketches that were kept that way can be migrated: keep the sketch in the project, save the project, and the file next to it is no longer needed.
* **The name** of the sketch is what the steps refer to. The box beside the button *Keep in project* gives the sketch the name typed (letters, digits, `_` and `-`); keeping a sketch under a name that the project already has replaces that sketch, and the steps that use it are built again from the new one.

## The window

The sketch is drawn in panels of the docking frame of the window beside the panels of the model: the canvas is a tab of the same place as the 3D view, and the tools, the constraints and the dimensions are panels of their own (the entry Sketch of the menu Tools, or a click on a tab, makes the sketch the mode of the window; the file commands of the menus then act on the sketch). `eh3d-phoenix-cad SKETCH.phoenixsketch` opens it on a sketch file at once, and `eh3d-phoenix-cad PROJECT.phoenixproj --view sketch` opens the project and, in the Sketch part, the first sketch of the project (or the file next to the project when the project has none). Everything the window decides is in `eh3d_phoenix_cad::sketch_ui` and is tested without a screen; `gui` only draws the primitives that `SketchEditor::scene` returns and passes on the clicks, drags, wheel and keys.

* **Tools**: select, point, line, polyline, rectangle, circle, arc, ellipse, spline and tangent line, and a switch that draws the next lines, circles, arcs, ellipses and splines as construction geometry. A line takes two clicks, a polyline one click for each corner (Enter, a right click, a double click or a click on its first corner ends it, and the whole polyline is one step of the history), a rectangle two opposite corners, a circle its centre and a point of it, an arc its centre, its start and its end (the end is brought to the circle of the start). An ellipse takes its centre, the end of its first semi-axis and a point whose distance to that axis is the second one. A spline takes its control points one click each and is made with Enter or a right click (four at least; a click back on the first one closes it): every four in a row are one span. A tangent line takes a point and then a circle, an arc, an ellipse or a span of a spline, and of the two tangents from the point it draws the one on the side clicked; clicking a circle or an arc first and another one second draws the line that touches both, an outer one when both clicks are on the same side of the line of the centres and a crossed one when they are not. The ends of a tangent line start at the points of contact and are not tied to the curve. Without the window, `sketch-edit FILE --op ellipse --points "CX,CY;AX,AY" --distance B`, `--op spline --points "X,Y;X,Y;X,Y;X,Y"` and `--op tangent --items e3 --points "FX,FY;SX,SY"` (or `--items e3,e7 --points "SX,SY;SX,SY"`) make the same.
* **Snaps**: a click lands on a point that exists, else on a line, circle or arc that exists (the new point is then tied to it with *point on object*), else on the grid, else where the pointer is. A line that ends on a point uses that point, so nothing has to be glued. A corner of a rectangle clicked on a point is made *coincident* with it.
* **Proposed constraints**: a new line within a few degrees of horizontal or vertical is made so, and the window says it before the second click; nothing is added when it would make the sketch unsolvable. The angle and every other tuned value are in the `[sketch_ui]` section of the settings.
* **Selection**: a click picks a point first and then the nearest line, circle or arc; Ctrl adds or takes away; the lists of elements and constraints pick too. A selected constraint draws what it is about in its own colour.
* **Constraints from the selection** (the buttons of the left panel and the menu of a right click on the canvas offer only what fits):

| Selection | Constraints offered |
|---|---|
| two points | coincident, horizontal, vertical |
| lines | horizontal, vertical (each line), parallel and collinear (two or more: each one is made parallel to, or collinear with, the first), perpendicular (two lines) and equal (two or more: each one is made equal to the first) |
| a point and a line, circle or arc | point on object; with a line also midpoint |
| a line and a circle or arc, or two of those | tangent; for two circles or arcs also concentric, and for two or more concentric and equal (each one with the first) |
| three points, or two points and a line | symmetric about a point, or about the line; for three points also collinear and equidistant (the first point picked is as far from the second as from the third) |
| four points | equal distance (the first pair of points as far apart as the second) |
| four lines | equal angle (the angle from the first line to the second is the one from the third to the fourth), as well as equal for their lengths |
| two lines, or two circles or arcs | proportional (the first is to the second as `num` is to `den`, whole numbers from 1 to 1000 typed in the box of the dimensions as `3:2`, `3/2` or `3` for `3:1`; the lengths of the lines, the radii of the circles or arcs), offered once the ratio is typed |
| three lines | bisector (the first line picked halves the angle from the second to the third: the angle from the second to it is the one from it to the third) |
| three lines, or two circles or arcs and a line | symmetric lines, or symmetric circles, across the line picked last |
| points | fixed (each one where it is) |

* **Dimensions** (the right panel): the distance, the horizontal and vertical distance of two points, the length of a line, the radius or diameter of a circle or arc, the angle of two lines, the angle of one line to the horizontal and the distance from a point to a line. A dimension starts with the value the drawing has, or with the text typed in the box above the buttons; the value of a dimension that exists is edited in its own line. The text is a number (millimetres, or degrees for an angle), a length with its unit, a variable of the project (`width`) or a formula (`width / 2 + 2 mm`); a number stays a plain value and anything else is kept as the expression of the dimension and follows the variables. A text the model refuses leaves the sketch as it was.
* **Rounding a corner**: with two lines that share a point selected, the button *Round the corner* (under the dimensions) shortens both lines to the points where an arc touches them and adds that arc, with a radius dimension that can be edited later (`Sketch::round_corner`). The radius is the number typed in the box of the dimensions, in the unit of the project, or `sketch_ui.fillet_radius` (2 mm) when the box is empty. It is refused, and the sketch left as it was, when the lines do not meet in exactly one point, are on one line, are too short for the radius (a millimetre of each must be left), when the corner point belongs to something else or has a constraint, or when a line has a constraint other than horizontal, vertical, parallel, perpendicular or collinear (shortening the line would break it). A tangent constraint between the arc and each line is added, so the arc stays tangent when its radius is edited. One change of the history.
* **Mirror**: with something selected and, picked last, a line, the button *Mirror across the line* makes copies of the selected points, lines, circles and arcs on the other side of the line (`Sketch::mirror`). An arc keeps its turn (its start and end change places), a point of the selection that lies on the line is its own copy, so the copy is joined to the original there, and what would be drawn on top of itself (a line along the axis, a circle centred on it) gets no copy. Each copied point is tied to its original with a symmetric constraint and each copied circle with an equal radius, so the copies follow the originals when the sketch is solved again; the copies become the selection and the whole mirror is one change of the history.
* **Chamfering a corner**: with two lines that share a point selected, the button *Chamfer the corner* shortens both lines by a distance and joins the new ends with a straight line (`Sketch::chamfer_corner`). The distance is the number typed in the box of the dimensions (in the unit of the project) or, when the box is empty, `sketch_ui.chamfer_distance`. The same conditions as for rounding a corner hold: the lines share exactly one point, which belongs to nothing else and has no constraint, a line with a constraint other than horizontal, vertical, parallel, perpendicular or collinear is refused, two lines on one line have no corner and a millimetre of each line is always left. A refused chamfer leaves the sketch as it was.
* **Trim and extend**: with two lines selected, *Trim the line* cuts the first one where the second crosses it (`Sketch::trim_line`) and *Extend the line* moves the end of the first one that is nearer to the meeting point onto the second (`Sketch::extend_line`). A trim removes the shorter side, or the side of the end picked third; the cutter must cross the line a millimetre away from its ends and inside itself, and an extension needs the meeting point to lie beyond an end of the line and inside the other line (lines that are parallel, or that already meet, are refused). The new end is tied to the other line with a point-on-object constraint, so it follows it; the old end is removed unless something else uses it. A line with a constraint that fixes its length or its ends is refused.
* **Patterns**: with something selected and, picked last, a line, *Linear pattern* repeats the selection along that line (the step is the vector from its first end to its second); with a point picked last, *Circular pattern* repeats it round that point, sharing a full turn between the positions (`Sketch::linear_pattern`, `Sketch::circular_pattern`). The number of positions, the original included, is the number typed in the box of the dimensions or `sketch_ui.pattern_count` (2 to 1000). The copies are free geometry that shares points where the originals share them (a circle keeps an equal-radius constraint with its original, and a point that does not move, such as the centre, is its own copy); the turns use the integer sine and cosine of the units module, so the same sketch gives the same positions on every system. The copies become the selection and the whole pattern is one change of the history.
* **Offset**: with circles, or the lines of one closed outline, selected, *Offset the outline* draws a parallel copy at the distance typed in the box of the dimensions (negative goes inwards) or at `sketch_ui.offset_distance` outwards (`Sketch::offset_outline`). A circle gets a circle about the same centre with the radius changed by the distance; an outline of lines gets a new outline whose corners are mitred. A corner whose mitre would be more than six times the distance long, a distance that makes a side turn round or the outline cross itself, an open chain, an arc and a distance of zero are refused.
* **Dragging**: a point, a line (both its points), a circle or an arc (its centre) is dragged with the solver running at each move, with the dragged points held at the pointer, so what is tied to them follows and what cannot move stays. When the constraints between the dragged points forbid holding all of them, only the first is held. A point dropped on another point is made coincident with it. The whole drag is one step of the history, and Escape puts everything back.
* **State of the sketch**: an indicator and a sentence after every change. *Green*: fully constrained. *Amber*: degrees of freedom left (or nothing drawn). *Red*: over-constrained (the constraints that repeat or contradict the others are listed, drawn in the colours of the list, and one button switches them off, the latest named one first, until the sketch holds together) or no solution found. A constraint that makes the sketch red is kept so that it can be seen; each constraint has a switch to turn it off and a button to remove it.
* **History and file**: undo and redo go back and forward through the changes of the window (`undo.depth` changes are kept); the sketch is opened and saved as a `.phoenixsketch` file, by name, by the buttons, with Ctrl+O and Ctrl+S, or by dropping the file on the window; the button *Keep in project* puts the sketch in the project under the name typed beside it.
* **Canvas**: the grid (lines every `grid` millimetres, drawn every tenth line when they would crowd each other), the axes, the wheel to zoom around the pointer, the middle button or Space with a drag to pan, a double click to fit the drawing. The signs of the constraints (`H`, `V`, `//`, `+`, `T`, `=`, `:`, `B`, `CL`, `CN`, `C`, `O`, `S`, `M`, `F`) and the dimensions are drawn beside what they are about.

`eh3d-phoenix-cad sketch-edit SKETCH.phoenixsketch --op chamfer|trim|extend|linear|circular|offset ...` makes the same edits as the buttons on a sketch file, without the window: the elements are named as in the file (`e5`) and lengths are in millimetres or with a unit. `chamfer --lines e5,e6 --distance 3`, `trim --line e5 --cutter e6 [--drop e1]`, `extend --line e5 --to e6`, `linear --items e1,e2 --step DX,DY --count N`, `circular --items e1 --center e3 --count N [--step DEGREES]` (a full turn shared between the positions without `--step`) and `offset --items e5,e6,e7,e8 --distance D` (negative goes inwards). The solver runs after the edit, as in the window. The edited sketch is written to `--out`, or over the file itself; an existing file is never written over unless `--overwrite` is given, and an edit that is refused writes nothing and exits with 1.

The picture mode takes a sketch: `eh3d-phoenix-cad gui box.phoenixsketch --view sketch --shot sketch.png`. `eh3d-phoenix-cad config` writes the settings of the solver and of the sketch window with the other settings.

## Extrusions and pockets

A closed outline of a sketch can be **raised** from the face of its plane (`Extrude`, which adds material outwards) or **cut** into it (`Pocket`, which takes it away inwards, down to a depth or through the whole thickness of the face). Both are steps of the recipe, so they are in the history (undo and redo), in the tree of the model (the group *Extrusions and pockets*), in the volume of the status bar, in the lines of the 3D view and the plan, and in the project file (`PROJECT_DOMAIN.md`). A step names the sketch and a height or a depth; **the outline is taken from the sketch every time the box is built**, so a change of the sketch changes the extrusion, and a sketch that no longer closes makes the step fail with its code while the other steps still run.

The profile (`eh3d_phoenix_cad::profile`) is taken from what is not construction geometry:

1. lines and arcs are joined end to end into chains (two ends within `profile_join` on each axis are one corner); every corner must have exactly two ends, a chain must close, and a line or an arc that ends where it starts is refused; a circle is an outline of its own; points alone are ignored;
2. each outline is checked: at least three corners, no crossing or touching itself (exact in integers; an arc or a circle stands in the check for straight lines that sag by at most `profile_chord`), no folding back over a line, and an area of at least `profile_min_area`;
3. two outlines may not cross or touch; the outlines are then sorted by containment: the outermost ones bound **regions**, the ones inside them are **holes**, the ones inside a hole are islands that bound regions again, and so on. Outer outlines run counter-clockwise and holes clockwise, whatever way they were drawn.

Every failure is `PHOENIX-CAD-036` and says where (the corner, in millimetres). A rectangle of 40 by 25 mm with a circle of diameter 6 mm inside it is one region with one hole; raised 10 mm it adds `40 * 25 * 10 - pi * 3^2 * 10` = 9717.2567 mm3.

A step takes every outline of its sketch unless it names some: the field **Outlines** of the step in the window holds the names of lines, arcs or circles (`e1, e9`, or the word for all), and each takes the outer outline it is part of, with the holes of that outline. Names of the sketch do not change when the drawing is moved or other outlines are added. A name that draws no outer outline refuses the step. In the project file the step ends with `only=e1,e9` and the recipe is written as version 8 of the mechanical domain.

A step is accepted when:

* the sketch exists and the plane of the sketch is on its face, or off it on the end of an extrusion or the floor of a pocket that holds all the outlines (see below); a plane anywhere else is refused;
* the outline lies inside the face, in the frame of the face (`u0`, `v0` of the plane and then the coordinates of the sketch); for a pocket it also keeps the `edge_margin` of the box from the edges, like a hole;
* the height or depth is positive and a pocket is not deeper than the material of the face (the wall, the lid or the floor); a pocket **through** has the thickness of the face and follows it when the thickness changes;
* when the parameters of the box change, the extrusions and the pockets are checked again with them and a change that no longer fits is refused like any other.

Those are `PHOENIX-CAD-037` (and `PHOENIX-CAD-005` for an id used twice). A refused step leaves the box as it was.

The volume is the area of the profile (the polygon of the corners with the circular segments of the arcs, or pi r2 for a circle) times the height or depth, rounded to a cubic nanometre. It is a floating point figure, so the volume of a model that has an extrusion or a pocket is marked as not exact; the extrusions are added to the material and the pockets taken away, and where a pocket meets a hole of the same face both are counted.

The STEP and STL files and the OpenSCAD script hold the extrusions and pockets (`docs/EXPORT.md`). The model for fabrication **refuses** a box that has them (`PHOENIX-CAD-022`) unless the setting `printer.sketch_outlines` is 1 (0 by default): then it takes their outlines as drawn, with no compensation of the printer. The 3D view and the plan draw each outline where it starts and where it ends, joined by a line at each corner (an extrusion in the colour of the posts, a pocket in the one of the holes).

### Draft angle

The sides of an extrusion or a pocket can lean: the **draft angle** of the step, from 0 (straight, the default) to 60 degrees, narrows the shape on the way up from the face or down into it. At a distance `depth` the sides of the outline have moved `depth * tan(angle)` into the material, with mitred corners; the holes of an extrusion and the islands of a pocket grow by as much. In the window it is the field *Draft angle (degrees)* of the step, and from the command line `eh3d-feature ... --taper DEGREES`.

* Arcs and circles of a drafted shape are the straight lines that stand for them (`profile_chord`), so the mesh, the STEP file and the script hold flat sides there.
* The volume is the one of that solid, worked out from the areas at its two ends and halfway.
* A sketch on the end of a drafted shape has to lie on the narrower end.
* A pocket through the face has none, a pocket as deep as the face is refused with one, and an angle that would make a side of an outline vanish, or two outlines cross or touch, is refused (`PHOENIX-CAD-036` or `-037`).
* A recipe with a draft angle is written as version 9 of the mechanical domain (`taper=` and the angle in nano-degrees at the end of the step).

### Sketches on the end of another shape

The **end** of an extrusion (its top) and the **floor** of a pocket with a floor are planes where another sketch can be drawn. Its plane is the face of the box with an offset equal to the level of that end (positive outwards: the height of an extrusion; negative: the depth of a pocket), and its coordinates are those of the face, from the origin of its own plane. The end is named `feature:<id>:cap` after the id of its step, so the name does not change when other steps are added, removed or reordered; a pocket through the face and an end that is level with the face of the box have no such name.

* Every outline has to lie inside the material of one region of that end, farther from its sides than `profile_chord` plus `profile_join`: not on a hole of the outline below (a shape may stand round such a hole) and not on an island of a pocket.
* A pocket cut there has a floor: it does not reach the level its host extrusion starts at, or the inner face under a pocket, and it cannot be `through`.
* A shape that something stands on is not removed (`PHOENIX-CAD-037`): remove what stands on it first.
* A sketch keeps the offset, not the name: when the height or depth below changes, the step on it is refused until the offset of its sketch is moved to the new end.

From the command line, `eh3d-feature` does the same on a project of the suite:

```
eh3d-feature box.eh3d --sketch-file holes.phoenixsketch --extrude 3 --only e5
eh3d-feature box.eh3d --sketch holes --extrude 5 --taper 3
eh3d-feature box.eh3d --pocket through --sketch holes
eh3d-feature box.eh3d --sketch-file boss.phoenixsketch --on feature:<id>:cap --extrude 2
eh3d-feature box.eh3d --list
eh3d-feature box.eh3d --remove 2
```

`--sketch-file` puts a sketch in the project (a name it already has is refused), and `--sketch` can be left out when the project has one sketch or one is being put in. The new step goes at the tip of the history. `--list` prints `step,kind,sketch,millimetres,only,state,name,face,draft` (`face` is the name of the end, when it has one, and `draft` the draft angle in degrees), `--on` moves the plane of the sketch of `--sketch-file` to the named end, and `--remove` takes the number of its first column. The box is built before the file is written: a step that would be refused, or a removal that would make a built step fail, leaves the file as it was.

## Turning a sketch about an axis

`eh3d_phoenix_cad::revolve` gives the figures of the solid that a sketch makes when it is turned about its first axis (`x`) or its second axis (`y`) by an angle up to a full turn: a spacer, a knob, a washer. The command is `eh3d-phoenix-cad revolve PROJECT|SKETCH --axis x|y [--angle DEGREES] [--sketch NAME] [--material NAME] [--lang CODE]` (a full turn without `--angle`). It prints the area of the profile, the volume, the surface, the extent along the axis and the least and the greatest distance from the axis, and with a material of the settings (`[materials]`, as for the bill) the mass.

* The volume is the angle times the first moment of the area about the axis, and the surface is the angle times the first moment of the boundary (the outer outlines and the holes) plus, for less than a full turn, the two flat ends of the profile (the theorems of Pappus). The moments of lines, arcs and circles are worked out in floating point with the circular segment of each arc (its area and its centroid), so the figures are rounded to a cubic or square nanometre and are not exact integers; they are checked against a rectangle, a torus, a sphere, a notch cut with a clockwise arc and a profile with a hole.
* The profile must lie on one side of the axis and may touch it. One that crosses the axis would sweep through itself and is refused with `PHOENIX-CAD-036`; an angle that is not above zero and up to 360 degrees is refused with `PHOENIX-CAD-007`.
* `revolve ... --out FILE.stl|.obj|.3mf` also writes the triangles of the turned solid (`eh3d_phoenix_cad::revolve::mesh`): a full turn is `mesh.circle_segments` steps, a part of a turn the part of them its angle needs with a flat face at each end, the surface is closed and faces away from the material, and its volume is the one above up to the sides of the circles. The command writes no STEP file of the turned solid. The turn can be a step of the recipe of the box (see below). The Reports menu of the window has a panel for it: it asks for the sketch, the axis, the angle and a material and shows the same lines in the language of the window (`[panels]` `revolve_axis` and `revolve_angle` of the window settings are what it starts with).
* **A turned body in the model.** `Operation::AddTurned` (the step `add-turned`, version 6 of the mechanical domain, see [PROJECT_DOMAIN.md](PROJECT_DOMAIN.md)) keeps a sketch turned about its first or second axis as a body of its own, next to the box: the sketch by its name (the outline is taken from it every time the model is built, so a change of the sketch changes the body), the axis, the angle, where the origin of the plane of the sketch is put in the model and the material. It is refused, and the model left as it was, when the sketch does not exist, when the profile crosses the axis, when the angle is not above zero and up to a full turn, when the name or the material is empty or too long and when it lies farther from the origin than `catalog.max_dimension`; it counts with the placed parts against `catalog.max_instances`. The volume is the one of the figures above and the mass is that volume times the density of its material; the box that holds it is the extent along the axis by the greatest distance from the axis on both sides (for less than a full turn the body is smaller than its box). The body is in the list of parts (kind `turned`), in the balance (with the centre of mass of its closed surface) and in the files STL, OBJ and 3MF; the views and the drawings show its box, the script leaves it out with a comment, the STEP file holds it as a solid of flat faces, one for each triangle (`docs/EXPORT.md`), and the model for fabrication keeps it where it is. In the window the button **Add turned body** adds one from the sketch that is active (the first one when none is), with the axis and the turn of `[panels]` `revolve_axis` and `revolve_angle`, the material of `[new_step]` `turned_material` and the position of `part_x`, `part_y` and `part_z` in `phoenix-cad-window.default.cfg`; its fields (name, sketch, axis, turn in degrees, material, position) are edited like those of a part, and a sketch that a turned body uses cannot be removed.

## Sweeping a profile along a path

`eh3d_phoenix_cad::sweep` gives the figures of the solid that the profile of a sketch makes when it is swept along a path drawn in another sketch: a pipe, a rail, a gasket. The command is `eh3d-phoenix-cad sweep PROFILE --path PATH [--profile-sketch NAME] [--path-sketch NAME] [--material NAME] [--lang CODE]`, where each of the two is a project (and the name of a sketch of it) or a sketch file. It prints the length of the path, the area and the perimeter of the profile, the volume, the surface and, with a material of the settings, the mass.

* The path is the lines, arcs and spans of splines of its sketch (construction geometry left out) joined end to end, or one circle or ellipse. A span or an ellipse is walked as straight chords that sag no more than `profile_chord`, mitred like lines, so an arc that meets such a chord at an angle is refused. It is walked from the free end of its first element, or from the start of the first element when it closes on itself. The profile is kept at right angles to the path with its origin on the path and its first axis pointing to the left of the way the path is walked, so a profile that is not centred has a side towards the inside of the bends and the result depends on the direction the path is drawn.
* Along an arc of radius `R` a point of the profile at `x` to the left sweeps the radius `R - x` when the arc turns left and `R + x` when it turns right. At a corner between two lines the pieces are cut by the plane that halves the corner (a mitre). With the area `A`, the first moment `Mx` of the profile across the path, its perimeter `P` (the holes included), the first moment `Mb` of its boundary, the length `L` of the path and the signed turn `T` (the angles of the arcs plus `2 tan(f / 2)` for each corner of turn `f`, left turns positive), the volume is `A L - Mx T` and the sides are `P L - Mb T`; an open path adds the two flat ends, `A` each. The figures are checked against a tube, a torus, a quarter bend, an L-shaped path and a closed square.
* Refused with `PHOENIX-CAD-036`: a path where three pieces meet or that is in more than one piece, an arc that meets the next piece at a corner (draw them tangent), a path that turns back on itself, a profile that reaches the centre of a bend and a piece too short for the mitres next to it with this profile.
* `sweep ... --out FILE.stl|.obj|.3mf` also writes the triangles of the swept solid (`eh3d_phoenix_cad::sweep::mesh`): the profile is put at the ends of the pieces, at every side of the circle table along an arc and in the plane that halves each corner, the surface is closed with a flat face at each end of an open path, and its volume is the one above up to the sides of the circles (exact for a profile of straight lines). The command writes no STEP file of the swept solid. The sweep can be a step of the recipe of the box (see below).
* **A swept body in the model.** `Operation::AddSwept` (the step `add-swept`, version 6 of the mechanical domain, the same version as the turned bodies) keeps the profile of a sketch swept along the path of another as a body of its own, next to the box: the two sketches by their names (taken from them every time the model is built), where the origin of their plane is put in the model and the material. It is refused, and the model left as it was, for what `sweep` refuses and when a sketch does not exist, when the name or the material is empty or too long and when it lies farther from the origin than `catalog.max_dimension`; it counts with the placed parts and the turned bodies against `catalog.max_instances`. The volume is the one of the figures above, the mass is that volume times the density, the centre of mass comes from the closed surface of its triangles and the box that holds it is the box of the vertices of that surface (made with 64 sides to a circle, whatever `mesh.circle_segments` says). It is in the list of parts (kind `swept`, the path sketch as the part), in the balance and in the files STL, OBJ and 3MF; the views and the drawings show its box, the script leaves it out with a comment, the STEP file holds it as a solid of flat faces, one for each triangle (`docs/EXPORT.md`), and the model for fabrication keeps it where it is. In the window the button **Add swept body** takes the active sketch (the first one when none is) as the profile and the first other sketch as the path (it is refused with fewer than two), with the material of `[new_step]` `turned_material` and the position of `part_x`, `part_y` and `part_z`; its fields are edited like those of a turned body, and neither of its sketches can be removed while it uses them.

## Typing points

`coordentry.rs` reads a point written as text, the way it is typed into a sketch: `10,5` (from the origin), `@3,-2` (from the last point), `20<45` (a distance and an angle from the origin) and `@20<45` (the same from the last point). A number without a unit is in millimetres; any unit of the program is read as it is anywhere else (`1/4 in`, `500 um`). A semicolon separates the two numbers when a comma is also the decimal mark (`0,5; 2,5`); a text with more than one comma and no semicolon is refused. The angle is in degrees counter-clockwise from the x axis, a negative distance points the other way, a quarter turn is exact and any other angle is rounded half away from zero to the nanometre. Text that is not a point is `PHOENIX-CAD-008`, a point outside the range of lengths `PHOENIX-CAD-001`, and a list that has a bad point places none.

`eh3d-phoenix-cad sketch-points [--start POINT] [--text] [--lang CODE] POINT...` places a list one after another (the first from `--start`, the origin without it) as `point,x_nm,y_nm` or as lines in the eight languages. The window uses the same logic in its entry line (below the tool hint of the sketch panel): the text is placed as a click of the active drawing tool would place it, `@` is measured from the last point placed by a click or by typing, the box is emptied when the point was placed, and a text that is not a point, a point out of range or the Select tool leave the text in the box and say why in the status line (`SketchEditor::type_point`). A typed point does not snap to an existing point or object; it is exactly the place that was typed. The entry line has been tested without a screen and has not been seen in a window.

## Checking a sketch

`eh3d-phoenix-cad sketch-check SKETCH.phoenixsketch|PROJECT [--sketch NAME] [--text] [--lang CODE] [--config FILE]` reads a sketch file, or the sketches kept in a project (`.phoenixproj` or `.eh3d`), and says, without changing anything:

| `kind` | What | Code |
|---|---|---|
| `conflicting`, `redundant` | constraints that contradict or repeat others | `PHOENIX-CAD-033` |
| `not-converged` | the solver ran out of steps | `PHOENIX-CAD-034` |
| `open-end` | an end of a line, an arc or a span of a spline of the profile that meets no other end within `profile_join` (the end of a span is named by the control point next to it) | `PHOENIX-CAD-036` |
| `near` | two points within `check_near` that no coincidence or concentricity joins | none |
| `horizontal`, `vertical` | a line of the profile within `check_angle` of an axis, not on it and not held by a horizontal, vertical or line angle constraint | none |

The output is `kind,subject,other,value,code` (and a line `freedom,,,N,` when the solver found a solution), or with `--text` a sentence for each in the eight languages. Construction geometry is not part of the profile and is not looked at for straight lines or open ends. The exit code is 0 when there is nothing to report, 1 when there is or the command could not run, and 2 for a wrong use. An open sketch can be meant, for example the path of a sweep: the check reports what it sees. For a project every line starts with the name of its sketch. In the window the entry *Check the sketch* of the Tools menu shows the same sentences for the sketch being drawn; it has not been seen on a screen.

## Codes

`PHOENIX-CAD-031` element not valid, `-032` constraint not valid, `-033` over-constrained, `-034` solver did not converge, `-035` sketch file not valid (the sketch file and the domain of the project), `-036` profile not valid and `-037` extrusion or pocket not valid. See `ERROR_CODES.md`; the text of each is in the eight languages.

## What is not here yet

A tangent constraint between two curves of which neither is a circle or an arc, the length of a span as a dimension, symmetric extrusions, a draft angle that widens a shape or keeps the true arcs of its sides, sketches on the side walls of an extrusion or a pocket, on a plane with an offset where no end is, or an offset that follows the height below it, pockets that cross the edge of a face or stop at a post or a hole, and a pocket checked against the holes and posts it meets. The sketch has only been tried on sketches made by its own tests, with values worked out by hand. The drawing code of the window of the sketch has never been opened on a screen: its look, its layout and its behaviour with the mouse are checked by no test.

## Reference dimensions

A dimension can be made a **reference**: it shows what the drawing measures, in brackets, and the solver ignores it, so a figure that is only to be read does not over-constrain the sketch. Making it a reference takes the value measured at that moment and removes its formula; making it drive again takes the value of that moment, so nothing moves either way. A reference cannot be given a value or a formula, and only a dimension can be one; a distance of zero is refused. An angle is shown from 0 to less than 180 degrees (a line has no preferred sense) and the distance from a point to a line without a side. In the window each line of the dimensions panel has a box for it; from the command line `sketch-edit FILE --op reference --constraint c3` and `--op driving --constraint c3`. A sketch with a reference dimension is written as version 3 of the sketch file, which a program that reads only the older versions refuses with the two versions in the message.

A variable of the project can follow a reference dimension of one of its sketches, so the box takes its size from the drawing (`PROJECT_DOMAIN.md`, the domain of the variable links).

## What keeps a sketch of the project

* A sketch follows the variables its driving dimensions use before the model is built again: after a variable or a variant changes, and when a project is opened (the project is then marked as not saved).
* A sketch with more elements or constraints than the limits is not kept in the project and `sketch-import` does not write it: it could not be read back.
* `sketch-edit` writes nothing when the sketch is left contradictory or does not solve.
* In the window, a DXF drawing whose sketch has the name of one in the project replaces it only when the same order is given twice.
