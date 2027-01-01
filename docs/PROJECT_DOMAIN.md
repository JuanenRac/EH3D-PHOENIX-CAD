# EH3D-PHOENIX-CAD: the mechanical domain of the project file

This page is the contract between the mechanical tool (this repository) and the board tool (EH3D-PHOENIX-PCB) for the part of the shared project that holds the enclosure. The decision behind it is record `adr/0011-mechanical-domain-recipe.md`. The code is `eh3d_phoenix_cad::mechanical`; the golden texts of this page are tests in that module.

## What the domain keeps

The domain `mechanical` keeps the **recipe** of the enclosure, never the enclosure:

* the parameters, with their variables and expressions;
* the ordered steps (holes, edge treatments, posts, the fixing of the lid, and the extrusions and pockets of a sketch), each with its name and its suppressed flag;
* the tip (how many steps are active);
* the **interface of the board**: its outline, its mounting holes, its thickness and the height of its tallest part, which the board tool writes and the mechanical tool reads.

The final state (the box with its holes, posts and lid) is always derived: `Mechanical::build` makes it again from the recipe, so a recipe can be edited, reordered, suppressed and recalculated, and the same recipe always gives the same box. No result is stored: not a resolved size, not the holes of the lid, not a mesh.

## Where it sits in the file

The file is the envelope of `project.rs` (a header and named domains, each critical or optional, with its length). The domain is named `mechanical` and is **critical**: a program that does not understand it opens the project read-only, because a step changes the geometry.

The free attributes of the parts are not in this domain: they are in the domain `history`, which is version 2 when a node has one (see [HISTORY.md](HISTORY.md)).

The older domain `mechanical-parameters` (only the parameters) is still read. A project that has only that one is read as a recipe without steps and without a board; the first time the new domain is written the older one is taken away. When both are in a file the new one counts.

A domain this program does not know (another name, or this name in a newer version) is read, kept and written back **byte for byte**; the program never edits or rewrites it. The sketches of the project are in one of those domains, `sketch`, which this program does know: see *The domain `sketch`* below.

## The version of the domain

The first line of the domain is `mechanical <version>`, a whole number without a sign or leading zeros, not zero. This program reads versions 1, 2, 3, 4, 5, 6, 7, 8 and 9.

* **Version 1** is the grammar below without `extrude`, `pocket`, `remove-feature`, `add-pattern`, `remove-pattern`, `add-fins` and `remove-fins`. **Version 2** adds the first three, which refer to a sketch of the project by its name. **Version 3** adds the next four: a hole or a post repeated along a line or round a centre, and a set of cooling fins. **Version 4** adds `add-part` and `remove-part`: a part of a library of the catalog placed in the model. **Version 5** adds `add-mate` and `remove-mate`: a part placed relative to another along one axis (see [ASSEMBLY.md](ASSEMBLY.md)). **Version 6** also holds a mate of the kinds `offset`, `symmetric`, `turn`, `inset`, `proportion`, `overlap`, `tangent` and `angle` (see [ASSEMBLY.md](ASSEMBLY.md)), and adds `add-turned` and `remove-turned` (a sketch of the project turned about one of its axes) and `add-swept` and `remove-swept` (the profile of a sketch swept along the path of another), each as a body of its own (see [SKETCH.md](SKETCH.md)). **Version 7** adds no step: it is the version of a recipe that has a variable that holds a **number** or an **angle** (until then a variable was always a length), see *The variables* below. **Version 8** adds no step either: an `extrude` or a `pocket` may end with `only=e1,e9`, the elements of its sketch (in rising order, each once) that name the outer outlines it takes.
* This program **writes the lowest version that can hold the recipe**: version 9 when a step has a draft angle, else version 8 when a step takes only some outlines, else version 7 when a variable holds a number or an angle, else version 6 when it has a step of version 6, else version 5 when it has a step of version 5, else version 4 when it has a step of version 4, else version 3 when it has a step of version 3, else version 2 when it has an extrusion, a pocket or the removal of one, else version 1. A project without those steps is, byte for byte, the file it was before and is read by programs that only know version 1 (or 2). The spellings are not interchangeable: a text whose version is not the one its steps need, higher or lower, is not valid (`PHOENIX-CAD-018`).
* A program that finds a **higher** version does not read the domain and does not write over it. `Document::mechanical_version` tells the number without reading the rest, so the project can be opened read-only; `Document::set_mechanical` refuses and leaves the bytes as they are. A program that only knows version 1 meets a project with extrusions as a domain of a newer version, one that knows version 2 meets a project with a pattern or cooling fins the same way, one that knows version 3 meets a project with a placed part the same way, one that knows version 4 meets a project with a mate the same way, and one that knows version 6 meets a project with a variable that holds a number or an angle the same way. The domain is critical, so such a program opens the project read-only and says that the domain was written by a newer version (`PHOENIX-CAD-018`, in the eight languages); it never reads the domain wrongly and never writes over it.
* A domain of a lower version is migrated when it is read and written in the current one (and, as above, a recipe is written in the lowest version that can hold it). The migration that exists besides is from `mechanical-parameters`.
* A change that older programs cannot ignore raises the version. Nothing in a version is an "extension line": any line that is not in the grammar below makes the domain not valid.

## The text

The domain is text in one canonical form. The same content always gives the same bytes, and a text that is not written in that form is refused with `PHOENIX-CAD-018`, so there are never two spellings of one recipe. The line end is a single line feed and the last line ends with it.

```text
mechanical 1
[parameters]
<the text of the parameters>
[steps]
tip <number of active steps>
step <flag> <name> <operation> <words...>
...
[board]                      (only when the board tool has written it)
thickness <nm>
tallest <nm>                 (optional)
place <x> <y>                (optional)
point <x> <y>                (three or more)
hole <id> <name> <x> <y> <diameter>
```

The sections come in this order, each once; `[board]` may be absent. Words are separated by one space.

* **Lengths** are whole numbers of nanometres in plain decimal (`-5` and `1500000` are written; `+5`, `05`, `-0` and `1.5` are not), inside plus or minus 2^40. The board tool's own range (2^30) fits inside it.
* **Names** (of a step, a hole, a post, a screw) are one word: every byte that is not a letter, a digit, `.`, `_` or `-` is written as `%` and two capital hexadecimal digits, and an empty name is `~`. A byte that is never escaped is not written escaped.
* **Ids** are the canonical text of the object identity of the suite (UUID v7, lower case).
* **Flags** are `0` or `1`.

### `[parameters]`

The text of `mechanical-parameters`, line for line: the header `parameters 1` (or `parameters 2`, see below), the eight `base` values, the `variable` lines and the `param` lines (a value, a variable or an expression in canonical form). See `EXPRESSIONS.md` for the language of the expressions. The base values are the ones a parameter without a definition keeps.

#### The variables

A variable holds a length, a plain number or an angle, always as a whole number (the sheet of variables of the window adds one of each kind and keeps the kind of a variable when its value is changed): a length in nanometres, a number in billionths (`2500000000` is 2.5) and an angle in nano-degrees. A variable that holds a length is the line `variable <name> <nm>` of every version. One that holds a number or an angle is the line `variable <name> number <billionths>` or `variable <name> angle <nano-degrees>`, which only the text `parameters 2` has. The text is `parameters 2` exactly when at least one variable holds a number or an angle, and then the domain is version 7; a recipe whose variables are all lengths is written as `parameters 1` in the version its steps need, byte for byte what it was before. The whole numbers are written without a sign that is not a minus, without leading zeros and inside plus or minus 10^15 (a number: a million; an angle: a million degrees), and any other spelling is refused with `PHOENIX-CAD-018`. A name holds one kind at a time. The older domain `mechanical-parameters` has the same two texts.

### `[steps]`

`tip` is the first line. A step is `step <flag> <name> <operation>`; the flag is 1 when the step is suppressed. The operations are those of `Operation`:

| Operation | Words |
|---|---|
| `add-hole <id>` / `replace-hole <id>` | `<name> <face> <u> <v> <diameter> <shape>` |
| `remove-hole <id>` | |
| `set-params` | the eight parameters in the fixed order, each as `<name>=<nm>` |
| `set-edging` | three treatments: the vertical edges, the edges of the lid, the edges of the floor |
| `add-post <id>` / `replace-post <id>` | `<name> <board hole id or -> <x> <y> <outer diameter> <height> <insert or self-tapping> <bore diameter> <bore depth> <none or foot:<diameter>:<height>>` |
| `remove-post <id>` | |
| `set-lid none` | takes the fixing away |
| `set-lid` | `<fixing> <screw> <hole diameter> <shape> <clearance> <nolip or lip:<thickness>:<depth>>` with the fixing `posts`, `corners:<inset>` or `auto:<inset>` |
| `extrude <id>` (version 2) | `<sketch> <height>`: the outline of the sketch raised outwards from its face; `only=e1,e9` may follow (version 8) to take only the outlines those elements are part of; `taper=N` may follow (version 9), the draft angle in nano-degrees, above zero |
| `pocket <id>` (version 2) | `<sketch> <depth or through>`: the outline of the sketch cut into its face to the depth (a whole number of nanometres) or through the whole thickness; `only=...` may follow as for `extrude` |
| `remove-feature <id>` (version 2) | takes away the extrusion or the pocket of that id |
| `add-pattern <id>` (version 3) | `hole <name> <face> <u> <v> <diameter> <shape> <layout>` or `post <name> <board hole id or -> <x> <y> <outer diameter> <height> <insert or self-tapping> <bore diameter> <bore depth> <none or foot:<diameter>:<height>> <layout>`: the hole or the post (the seed, which is also the first position) repeated along a line or round a centre |
| `remove-pattern <id>` (version 3) | takes away the pattern and every hole or post it made |
| `add-fins <id>` (version 3) | `<name> <face> <u or v> <count> <thickness> <height> <pitch> <first> <start> <length>`: a set of cooling fins rising outwards from a face, running along `u` or `v` |
| `remove-fins <id>` (version 3) | takes away the set of fins of that id |
| `add-part <id>` (version 4) | `<name> <library> <part name> <kind> <material> <values...> <x> <y> <z> <orientation> <cut or ->`: a part of the catalog placed in the model |
| `remove-part <id>` (version 4) | takes away the part of that id (refused while a mate uses it) |
| `add-mate <id>` (version 5) | `<fixed part id> <placed part id> stack`, `<fixed part id> <placed part id> gap <direction> <distance>` or `<fixed part id> <placed part id> align <axis> <min or max or center>`, and (version 6) `<fixed part id> <placed part id> offset <axis> <distance>`, `<fixed part id> <placed part id> symmetric <axis> <plane>`, `<fixed part id> <placed part id> turn <quarters 0 to 3>` or `<fixed part id> <placed part id> inset <axis> <min or max> <distance>` or `<fixed part id> <placed part id> proportion <axis> <thousandths 0 to 1000>` `<fixed part id> <placed part id> overlap <direction> <distance>`, `<fixed part id> <placed part id> tangent <direction>` or `<fixed part id> <placed part id> angle <axis x, y or z> <quarters 0 to 3>`: the placed part is put relative to the fixed one along one axis (a turn changes its roll, an angle the direction of its length); the position typed for it stays in the step of the part |
| `remove-mate <id>` (version 5) | takes away the mate of that id |
| `add-turned <id>` (version 6) | `<name> <sketch> <axis> <angle> <x> <y> <z> <material>`: the sketch of that name turned about its first (`x`) or second (`y`) axis by the angle in whole nano-degrees (above zero, up to 360 degrees), with the origin of its plane put at the position in nanometres, of a material of the table of densities; a body of its own, next to the box |
| `remove-turned <id>` (version 6) | takes away the turned body of that id |
| `add-swept <id>` (version 6) | `<name> <profile sketch> <path sketch> <x> <y> <z> <material>`: the closed outlines of the profile sketch swept along the lines and arcs of the path sketch, with the origin of their plane put at the position in nanometres, of a material of the table of densities; a body of its own, next to the box |
| `remove-swept <id>` (version 6) | takes away the swept body of that id |

A **shape** is `plain`, `countersunk:<head>`, `counterbored:<head>:<depth>`, `rectangular:<height>` or `oval:<length>:<u or v>`. A **treatment** is `sharp`, `round:<size>` or `chamfer:<size>`. A **face** is `front`, `back`, `left`, `right`, `top` or `bottom`. Positions of holes are measured on the face as seen from outside (`u` to the right, `v` up); the position of a post is its centre in the inner space, measured from the inner face of the left wall (`x`) and of the front wall (`y`).

A **sketch** word is the name of a sketch of the project (letters, digits, `_` and `-`, up to 64 bytes), so nothing in it is escaped. The outline is **not** in the step: it is taken from the sketch, in the domain `sketch`, every time the recipe is built (`SKETCH.md`, *Extrusions and pockets*). The face, the origin of the plane and the position of the outline come from the sketch too; a step that names a sketch the project does not have, or whose outline does not close or does not fit the face, is failed with `PHOENIX-CAD-036` or `PHOENIX-CAD-037` like any other step the box refuses.

A **layout** is `linear:<du>:<dv>:<count>` (each position `du` along `u` and `dv` along `v` after the previous one, in whole nanometres; along `x` and `y` for a post) or `circular:<cu>:<cv>:<angle>:<count>` (the seed turned about the centre `cu`, `cv` by the angle, in whole nano-degrees, once more for each position, counterclockwise as seen from outside the face or from above for a post). The count is a whole number with no leading zero, at most 1 000 000 in the text; the settings limit it further (`pattern.max_count`, 256 as shipped) and a pattern over the limit is a failed step, so a hostile count does no work. The positions are not in the step. They are worked out every time the recipe is built from the seed and the layout, each one becomes a hole or a post named `<name> 1`, `<name> 2`, ... with an id that follows from the id of the pattern (the pattern's own id for the first one), and each is checked like a hole or a post added by hand, in order: the margins to the edges, the distance to the others (the earlier positions of the same pattern among them), the walls and the lid. Either every position is accepted or the pattern is not added at all. A position of a pattern is never changed alone: `replace-hole`, `remove-hole`, `replace-post` and `remove-post` on one of its ids fail with `PHOENIX-CAD-042`. A set of fins is checked against the limits of the settings (`[fins]`), the margin and the treatment of the edges of its face, the holes of the face (the holes of the lid fixing among them) and the other sets on the face, and gives `PHOENIX-CAD-043` when it does not fit; a hole, a post, a lid fixing, a box or an edge treatment that would take its room away is refused with the same code.

A pattern can be **broken** into the single holes or posts it makes (the button **Break the pattern into single items** of the tree, `Window::break_pattern`): the step of the pattern is replaced by one `add-hole` or `add-post` step for each position, in the same place of the recipe, with the same id and name the position had, so the model does not change and each hole or post can be edited, moved or taken away on its own. It is one entry of the history, and a pattern one of whose positions the model refuses is left as it was.

A step is data, not a promise: a step that the box would refuse is kept in the recipe and reported as failed (with its code) when the recipe is built, and the steps after it still run. Nothing about the validity of a step is stored.

### `[board]`

Written by the board tool, read by the mechanical tool; the mechanical tool keeps it as it found it (it writes it back unchanged when it saves the domain).

* The coordinate frame is the board's: `x` to the right and `y` up as seen from the component side, origin anywhere; only differences matter.
* `thickness` is the thickness of the board and is positive. `tallest` is the height of the tallest part above the top face of the board, when known.
* `point` lines are the corners of the outline in order (the last joins the first); there are at least three. The rectangle that holds them is what is placed in the box.
* `hole` lines are the mounting holes: the id the board tool gives them, a name, the centre and the diameter. Ids are unique. The post made for a hole has the id `derived_id(hole id)` (the same time and counter, the last byte changed), so the same hole always gives the same post.
* `place` is where the lower left corner of the rectangle of the outline lies in the inner space of the box. Without it the board is centred.

The order of the lines is fixed: `thickness`, `tallest`, `place`, the points, the holes.

## Who writes what

| Part | Written by | Read by |
|---|---|---|
| `[parameters]`, `[steps]` | the mechanical tool; the board tool when it writes the box (see below) | both |
| `[board]` | the board tool | the mechanical tool |
| the domain `sketch` | the mechanical tool | the mechanical tool (the board tool keeps it as it is) |

The board tool writes the box by writing steps with the grammar above (for example one `add-post` for each mounting hole, or all of them through `mount::posts_for_board`, and a `set-lid`), and saves the whole domain in the canonical form. It must keep `[parameters]`, the steps it does not understand and the tip as it found them. The easiest way is to use `eh3d_phoenix_cad::mechanical` and not to write the text by hand.

## The domain `sketch`

The sketches of the project are in a domain of their own, **optional** (a program that does not know it opens the project and keeps it byte for byte), with its own version in its first line:

```text
sketch 1
[sketch]
<the text of one sketch, as in the sketch file: phoenix-sketch 1, name, plane, next, e1.., c1..>
[sketch]
<the next one>
```

* The sketches come in the order of their names, which are unique; the text is in one canonical form (the same sketches always give the same bytes) and a text that is not in it is refused with `PHOENIX-CAD-035`, which names the sketch and the line. The grammar of one sketch is in the header of `sketch::file`.
* A project **without** the domain has no sketch. Writing a project without sketches writes no domain, and takes away one that is there.
* The text of each sketch has its own version in its first line, `phoenix-sketch 1` or, when the sketch has a constraint of a kind that came with the second version (`collinear`, `point_line_distance`, `line_angle`, `concentric`, `symmetric_lines`, `symmetric_circles`), `phoenix-sketch 2`; the version of the domain stays 1, a program that reads only version 1 of the sketch opens a project whose sketch is of version 2 read-only with the two versions in the error, and the bytes stay as they were.
* A domain of a version higher than 1, or one that cannot be read, is **not** read or written: the project opens read-only with the error, the steps that need a sketch are failed, and the bytes stay as they were. The version is read by `Document::sketch_version`, the sketches by `Document::sketches` and written by `Document::set_sketches`.
* The sketch file `.phoenixsketch` next to a project is a way in and a way out, not a part of the format: see `SKETCH.md`.
* The limits are keys of the sketch settings (`phoenix-cad-sketch.default.cfg`, section `[sketch]`): `max_sketches` (64), `max_file_bytes` (1 MiB for each sketch written, and that times `max_sketches` for the whole domain read), `max_elements` and `max_constraints`.

### Compatibility and migration

| The file | A program of this version | A program that only knows version 1 of `mechanical` |
|---|---|---|
| written before the sketches existed (no `sketch`, `mechanical 1` or `mechanical-parameters`) | opens it as it always did; writing it again gives `mechanical 1` | the same |
| with sketches but no extrusion or pocket (`mechanical 1`, `sketch 1`) | opens it, edits it | opens it, edits it and keeps `sketch` as it found it |
| with extrusions or pockets (`mechanical 2`, `sketch 1`) | opens it, edits it | meets a domain of a newer version: does not read it and does not write over it |
| with a pattern or cooling fins (`mechanical 3`) | opens it, edits it | meets a domain of a newer version: does not read it and does not write over it |
| with a placed part (`mechanical 4`) | opens it, edits it | meets a domain of a newer version: does not read it and does not write over it |
| with a mate (`mechanical 5`) | opens it, edits it | meets a domain of a newer version: does not read it and does not write over it |
| with a turned or swept body (`mechanical 6`) | opens it, edits it | meets a domain of a newer version: does not read it and does not write over it |
| with a variable that holds a number or an angle (`mechanical 7`, `parameters 2`) | opens it, edits it | meets a domain of a newer version: opens the project read-only and tells why, never reading or writing over the domain |
| with variants that hold a number or an angle (`variants` in version 1 or 2, and `variants-scalars`) | opens it, edits it | edits the lengths and the steps of the variants and keeps `variants-scalars` byte for byte (the recipe itself is `mechanical 7` when it has a variable of those kinds: see above) |
| any of the files above, when the last number or angle is taken away | writes it again in the lowest version that holds the recipe | opens it as before |
| with a `sketch` domain of a version it does not know, or damaged | opens it read-only | (not applicable) |

A sketch that was kept in a `.phoenixsketch` file next to the project is migrated by opening it and keeping it in the project; nothing is converted behind the person's back.

## The domain `units`

The unit in which a project shows and reads lengths, and the decimals it shows, are kept in the optional domain `units` (never critical: a program that does not know it keeps it as it is and opens the project for editing). The text is three lines, in this order:

```
PHOENIX-CAD-UNITS 1
unit mm
decimals 3
```

`unit` is one of `nm`, `um`, `mm`, `cm`, `m`, `in` and `mil`, in lower case, and `decimals` is a whole number from 0 to 12. Anything else (another version, a unit that is not on the list, a line missing, repeated or out of order, a sign in front of the number) is refused when the domain is read; the project is then opened with the units of the settings and the status says that the units were ignored, and the next `set_project_units` writes a good domain over the bad one.

A project with the domain is shown in its unit, and a length typed with no unit is read in it, whatever `units.display` and `units.decimals` of the settings say (`Window::set_project_units`, `Document::project_units`). A project without it, a new project and a project opened after one that has units follow the settings again. The command `project-units` tells, sets (`--unit`, `--decimals`) and takes away (`--clear`) the units of a file.

## Limits

The limits are keys of the settings file, section `[mechanical]` (hard caps in brackets): `max_bytes` (the whole domain; 16 MiB by default, cap 256 MiB), `max_steps` (10 000, cap 1 000 000), `max_name_bytes` (256, cap 4096, counted before escaping), `max_outline_points` (10 000, cap 1 000 000) and `max_board_holes` (1 000, cap 100 000). A domain over a limit is refused when it is read **and** when it is written. The expressions are read under the limits of `[expr]`.

## Errors

Every defect of the text is `PHOENIX-CAD-018` (project file not valid). The message says what is wrong in words; it never copies a name, an id or a value from the file. A program must treat a domain that fails to read as read-only data and must not overwrite it.

## What the recipe builds

The geometry of the posts and the lid is written in `mount.rs` and is described here only as far as the contract needs it:

* A post is a cylinder on the floor with a bore for a threaded insert or a self-tapping screw (the sizes come from the `[fixing.<screw>]` tables of the settings), and an optional conical foot.
* The lid is fixed with screws into the posts: the lid has a through hole with a recess for the head over each post, or over the four corners when the box has no posts (`auto`), and optionally a lip on its underside that centres it with the clearance of the printer profile. The holes of the lid are derived from the posts, so they follow a post that moves.
* An extrusion or a pocket is the outline of a sketch of the project raised from a face or cut into it; it is checked when a step is applied (the sketch, its plane, the outline, the face, the margin of a pocket and the thickness) and gives `PHOENIX-CAD-036` or `PHOENIX-CAD-037`. Its volume goes to the material of the status bar. The STEP file draws them and the model for fabrication refuses such a box.
* A placed part is a profile cut to a length, a screw or an angle bracket of a library of parts (`docs/CATALOG.md`). The step keeps a copy of the part, so the project does not depend on the file of the library: the library name, then the words of the part as a line of the library file writes them (`<name> <kind> <material>` and the numbers of its kind), then the position (the smallest corner of the bounding box of the part, `x`, `y` and `z`, whole nanometres that may be negative), the orientation (`<+x, -x, +y, -y, +z or -z>/<roll 0 to 3>`, the direction of the length and the quarter turns of roll) and the cut of a profile in nanometres (`-` for a screw and a bracket). It is checked when the step is applied (the cut against the bar and the least cut, the distance from the origin, the profiles that share volume, the count) and gives `PHOENIX-CAD-045`. A placed part is a separate body: it adds nothing to the volume or the mass of the box, the STEP file holds it as a solid of its own and the model for fabrication keeps it where it is.
* Posts and lid are checked when a step is applied (collision with a wall, another post or a hole of the floor, the height against the board and its tallest part, the lip against the posts); the codes are `PHOENIX-CAD-027` to `PHOENIX-CAD-030`.

## Conformance

The tests of `mechanical.rs` hold the golden texts of this page: the smallest recipe, every kind of step, and the board section; the round trip of a whole recipe and of random recipes through the text and through the project file; every cut of a good domain refused; the non-canonical spellings refused; the limits on both sides; the migration from `mechanical-parameters`; a domain of a newer version kept byte for byte, the steps of version 2 (their golden text, the version that goes with them and the two ways a version and the steps can disagree), and, for the domain `sketch`, the round trip with other domains around it, the order of the names, the non-canonical spellings, a domain of a newer version and a damaged one kept as they are, and a project written before the sketches existed. The patterns and the cooling fins have tests of their own: version 3 with its golden text, the agreement between the version and the steps for the three versions, the words that are refused, and the limits of the settings applied to a step. The placed parts have tests of their own: version 4 with its golden text, the agreement between the version and the steps in both directions and for a domain of version 5, the words that are refused, the limits of the settings applied to a step, and a project written before the parts existed that keeps its version and its bytes. The turned bodies have tests of their own: version 6 with its golden text, the agreement between the version and the steps in both directions and for a domain of version 8, the words that are refused, a sketch that is not there, and the older recipes that keep their version and their bytes. The swept bodies have the same tests: the golden text, the words that are refused and a path that is not there. The variables of a number or an angle have tests of their own: version 7 with its golden text, the text of the parameters in both versions and every spelling of the numbers that is refused, the agreement between the version and the variables in both directions, a domain of version 8 kept as it is, the formulas that follow such a variable through the file, and the projects of the older versions (the examples and a saved project of version 6 kept as files of the repository) opened, written back byte for byte, moved to version 7 by a number or an angle and brought back to the version they came in by taking it away.

## Not decided yet

* How the board tool is told that a recipe step failed after it moved a mounting hole (the build reports the state of each step; the way it reaches the board tool is not written).
* Whether the posts of a board are regenerated when the board moves; today they are made once by `posts_for_board` and edited as steps.
* Several boards in one box.

## The domain of the variants

The variants of a project are kept in a domain of their own named `variants`, `optional`, so a program that does not know it keeps it byte for byte. Its text is the header `PHOENIX-CAD-VARIANTS 1` and then, for each variant in the order of the names, a line `variant NAME` followed by one line `set VARIABLE NANOMETRES` for each value, in the order of the variables. Names are plain words (as the names of variables), a variant holds at least one value or step and the section `[variants]` of the settings limits the variants (`max_count`) and the values of each and the steps of each (`max_values`). When a variant switches steps, the header is `PHOENIX-CAD-VARIANTS 2` and the lines `off KEY` and `on KEY` follow its values, in the order of the keys; a project without any keeps version 1. The numbers and angles that a variant gives to variables are **not** in this domain: they are in the optional domain `variants-scalars` (below), so that this one never goes past version 2 and every older program keeps reading and editing it. Version 3 of this text (`number VARIABLE BILLIONTHS` and `angle VARIABLE NANODEGREES` lines under the header `PHOENIX-CAD-VARIANTS 3`), which the versions 0.1.8 and 0.1.9 wrote, is still read, and the next write moves its numbers and angles to the second domain and writes this one in version 1 or 2; this program never writes version 3. A value must be of the kind the variable holds when the variant is applied, or the variant is refused with `PHOENIX-CAD-024`. A key is the operation of a step and the id it works on (`add-fins:ID`), or the operation alone for the steps without an id (`set-lid`), with `@2`, `@3` for a repeated one, so it does not depend on the place of the step. A project with no variant has no domain. A domain that cannot be read leaves the project read-only so that it is not lost.

A variant holds values for some variables; applying it writes them into the sheet of variables as one change of the project, and every parameter, step and dimension that follows a variable follows the variant. A variant that names a variable or a step the project no longer has is kept and refused with `PHOENIX-CAD-014`. The list marks the variant whose values and steps are those of the project now. The command `variants PROJECT` lists them as `variant,variable,value_nm`; (that table is of the lengths in nanometres; `--text` lists every value, a number as `2.5` and an angle as `45 deg`); `--keep NAME [--only V,V]` keeps the current values of every variable, whatever it holds, `--set NAME --variable V --value TEXT` changes one (read as the kind the variable holds), `--remove NAME` and `--apply NAME` write the project back. `--check` builds the box with each variant on a copy (exit code 1 when one cannot be built, has a refused step or does not fit its board) and `--export FOLDER --format FORMAT` writes `<project>-<variant>.<extension>` for each one, all of them or none: a variant that cannot be built, has a refused step or has a shape the format does not draw stops the export, and a file that exists is written over only with `--overwrite`.

`--steps` lists the steps as `number,key,step,state` and `--set NAME --step WHICH --state off|on|keep` says what the variant does with one, named by its number, its key or its name when only one step has it. `--figures` prints `variant,outer_x_mm,outer_y_mm,outer_z_mm,inner_x_mm,inner_y_mm,inner_z_mm,material_mm3,refused_steps,fits_board,error`. `--grid` prints the values as a table (`variant` and one column for each variable, each length in mm exactly, a number as `2.5` and an angle as `45 deg`, an empty cell where the variant leaves the variable alone) and `--import FILE` reads such a table, separated by commas or by semicolons, with values or formulas of the kind each variable holds; the variants it does not name stay, the steps are kept, and a table with any error changes nothing.

## The domain of the numbers and angles of the variants

The values that a variant gives to a variable that holds a number or an angle are kept in the optional domain `variants-scalars`, apart from `variants`. The text is the header `PHOENIX-CAD-VARIANT-SCALARS 1` and then, for each variant that holds at least one of them, in the order of the names, the line `variant NAME ANCHOR` and one line `number VARIABLE BILLIONTHS` or `angle VARIABLE NANODEGREES` for each value, in the order of the variables. The numbers are whole numbers in one spelling only (no plus sign, no leading zero, no minus zero), inside the range of a number or an angle, and a line is at most 512 bytes. A length is never in this domain: it stays `set VARIABLE NANOMETRES` in `variants`. The domain is written only when some variant holds a number or an angle, and a project without any is written byte for byte as before.

The **anchor** is `-` when the variant holds nothing but numbers and angles (the domain `variants` does not allow a variant with nothing in it, so such a variant has no text there), or else sixteen lower-case hexadecimal digits: the FNV-1a fingerprint, over 64 bits, of the text of the variant in `variants` as this program writes it (its `variant NAME` line, its `set` lines and its `off` and `on` lines). It is not a secret, only a way to tell that an older program changed the variant.

What each program does:

| Program | Reads | Writes |
|---|---|---|
| a program that knows `variants` 1 and 2 only (0.1.7 and older, and any that does not know `variants-scalars`) | the lengths and the steps of every variant; the second domain is an unknown optional domain | edits its own domain; the second domain stays **byte for byte** |
| versions 0.1.8 and 0.1.9 (they know version 3 of `variants`, not the second domain) | the same as the line above (they open the new files editable) | version 3 of `variants` when a variant of their own holds a number or an angle |
| this program | both domains and version 3 of the first | always the two domains, never version 3 |

Reading puts the two together by the name of the variant:

* A variant in both gets the lengths and steps of the first and the numbers and angles of the second. When the anchor is not the fingerprint of the text of the variant now, an older program changed the variant: the numbers and angles are still applied, the variant is **reported** (`VariantNotes::edited`, and the status says `An older program changed variants that hold numbers or angles: check their values` when the project is opened), and the next write gives the new fingerprint.
* An entry whose anchor is a fingerprint and whose variant has no text in `variants` any more was taken away by an older program: it is not read, it is **reported** (`VariantNotes::dropped`) and it is gone from the file the next time the variants are written. An entry whose anchor is `-` is a variant of its own and stays whatever an older program does; if an older program added a variant with the same name, the two are joined and the variant is reported as changed.
* When the first domain is of version 3 and the second domain is there too (0.1.8 or 0.1.9 saved version 3 over a project that has both), both are read, a value of a variable that is in both is the one of version 3 (the later one) and the variant is reported; the next write puts everything in the two domains.
* The limits of `[variants]` count the lengths, numbers and angles of a variant together (`max_values`) and the variants of both domains together (`max_count`). A domain that is not well formed, is out of order, repeats a name or a variable, holds a variant with nothing in it, has an anchor that is not `-` or sixteen lower-case hexadecimal digits, has a line over 512 bytes, is not text, is of another version or goes over a limit is refused with `PHOENIX-CAD-018`; the project is then open read-only and neither domain is written over (a refused write leaves **both** as they were, and a write is made on a copy and takes place for both domains or for none).

### Holes of a plain split into two domains, and what closes them

* *An older program keeps the second domain, but it also edits the first.* Without a mark, a variant taken away and added again under the same name would take the old numbers back without a word, and the numbers of a variant taken away would stay in the file for ever. The anchor and the two reports above close both.
* *A variant of numbers only cannot be in `variants`.* The domain does not allow a variant with nothing in it, and older programs would refuse the whole domain. Such a variant has the anchor `-` and lives in the second domain only.
* *Versions 0.1.8 and 0.1.9 write version 3 over a project that has the second domain.* A plain split does not say what to do with both; they are joined as above, and nothing is refused or lost.
* *Files of 0.1.8 and 0.1.9 exist.* Version 3 is read for good, and moved on the next write.
* *An older program that applies a variant applies its lengths and steps and not its numbers and angles* (it does not know them). The variant is then not "the one of the project now" in this program, which compares everything, so it is shown as not current, but nothing in the file is wrong.
* *A project that has a variable that holds a number or an angle is `mechanical 7`, which is critical and stays so.* A formula can use such a variable, and a program that cannot evaluate the formula must not edit the recipe. So a program older than 0.1.8 opens such a project read-only whatever the variants say; what this format guarantees is that the **variants** never make it worse: a project whose recipe holds lengths only (the number or the angle was taken away, or the variant names a variable the recipe lacks) is opened editable by every older program, with its variants of lengths and steps readable and its numbers and angles kept.

Tests (`variants.rs`): the golden texts of both domains and of a whole file in exact bytes; the round trip in both directions; an older program (a strict reader of versions 1 and 2) accepts the first domain of every project; the second domain kept byte for byte when an older program edits the first; the anchor reports for an edited, a removed and a re-added variant; version 3 read and moved; version 3 over a second domain; every non-canonical spelling and every cut refused with `PHOENIX-CAD-018`; the limits on both sides; a hostile domain stopped at the first line over the limit; unknown domains kept byte for byte; a newer second domain neither read nor written over, with both domains as they were.

## The domain of the variable links

A variable can follow a reference dimension of a sketch of the project (`docs/SKETCH.md`). The links are kept in the optional domain `variable-links`: the header `PHOENIX-CAD-LINKS 1` and one line `follow VARIABLE SKETCH CONSTRAINT` for each, in the order of the variables. The variable takes the length measured when the link is made and each time the sketch is kept in the project, in the same change. Only lengths and only reference dimensions are followed; a sketch whose formulas use the variable cannot be followed by it, and a followed variable is refused (`PHOENIX-CAD-016`) when it is set by hand or by a variant. A link that cannot be read from the drawing any more is broken: it is shown and the variable keeps its value. The command `variables PROJECT` lists `variable,value_nm,sketch,constraint,broken` for the variables that hold a length (exit code 1 with a broken link; with `--text` it lists every variable, a number as `2.5` and an angle as `45 deg`), `--follow NAME --sketch S --constraint c3` makes a link and `--stop NAME` takes it away. `--add NAME --value TEXT [--kind length|number|angle]` adds a variable (a length when no kind is given, a number as `2.5` or a formula, an angle as `45 deg`, a bare `45` or a formula that ends in an angle) and `--set NAME --value TEXT` changes one, read as the kind it holds; a result of another kind is refused with `PHOENIX-CAD-024`, a name that does not exist with `PHOENIX-CAD-014`, and each change is written to the project file as one change of its history.
