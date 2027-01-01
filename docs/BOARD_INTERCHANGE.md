# EH3D-PHOENIX-CAD: the board and the box in a project of the suite

A project of the suite is one `.eh3d` file with a branch for each program (the format is described in the shared repository, `docs/FORMAT_EH3D.md`). This page says what this program keeps in its branch, what it reads from the branch of the board program and what it hands back.

**State:** the files below are defined and read by this repository only. The board program writes `outline2d.json`, but no file written by it has been read here: everything has been tried with boards made up by tests. The contract should move to the shared repository.

## What this program writes

| Where | What |
|---|---|
| `cad/project.phoenixproj` | the project of this program, byte for byte |
| `cad/board/outline2d.json` | the copy of the board the box was made from or last updated to |
| `cad/export/solid.stl`, `cad/export/panels.dxf`, `cad/export/panels.svg` | the solid and the flat faces (`eh3d-publish`) |
| `cad/mounts2d.json` | the posts in the frame of the board (`eh3d-publish`) |
| `cad/origin/` | the original of an import and its report (`eh3d-import`) |
| `docs/cad/` | the report and the bill, with the index of documents |
| `common/meta/meta.json` | title and description (`eh3d-meta`) |

No other branch is written. The record of `cad` states the reference `pcb`, artifact `outline2d`, the version of the board it took, with the content hash `pcb` had; when `pcb` changes, the reference no longer matches and the shared checks report `EH3D-PKG-019` until the box takes the board again (`eh3d-board`).

## `pcb/outline2d.json` (read)

JSON with every length a whole number of nanometres in the frame of the board, `y` upwards as seen from the component side.

```json
{
  "artifact": "outline2d",
  "version": 1,
  "units": "nm",
  "outline": [[0, 0], [80000000, 0], [80000000, 50000000], [0, 50000000]],
  "thickness": 1600000,
  "tallest": 12000000,
  "holes": [{"id": "00000000-0000-7000-8000-000000000001", "name": "H1", "x": 4000000, "y": 4000000, "diameter": 4000000}],
  "parts": [{"name": "C1", "x": 20000000, "y": 20000000, "width": 10000000, "depth": 10000000, "height": 12000000, "side": "top"}],
  "connectors": [{"name": "J1", "edge": "front", "at": 40000000, "width": 10000000, "height": 5000000, "above": 0}]
}
```

* `artifact`, `version`, `units`, `outline` (three points or more) and `thickness` are required.
* `cutouts` (version 2) lists the openings inside the outline, each a polygon of three points or more: `"cutouts": [[[10000000, 10000000], [15000000, 10000000], [15000000, 15000000]]]`.
* `keepouts` (version 2) lists the areas where something is forbidden: `{"kind": "route", "side": "both", "outline": [...]}`. `kind` is `route` (copper: tracks, vias and pours), `via` or `place` (parts); `side` is `top`, `bottom`, `both` (the two faces), `inner` or `all` (the default); a `place` keep-out may give `height`, the tallest part allowed (without it no part is).
* A board with a cutout or a keep-out is written with `"version": 2`, so a program that knows only version 1 refuses it and cannot make a board without its cutouts. A board with neither is written as version 1, byte for byte as before; both versions are read.
* A hole without `id` gets one worked out from its name and position; with an `id` (a UUID v7) the post follows the hole when it moves or is renamed.
* `tallest` may be left out: the tallest part of the top face counts.
* `parts` are the rectangle each part covers (`x`, `y` its lower left corner) and its height above its face; `side` is `top` (the default) or `bottom`.
* `connectors` name the side they look out of (`front` and `back` are the smallest and largest `y`, `left` and `right` the smallest and largest `x`), where their centre is along it, the size of the opening and how far above the top face it starts.
* The limits of the mechanical settings (points, holes, name length, bytes) apply, with at most 10,000 parts and 1,000 connectors. Unknown fields are ignored; another version than 1 or 2 is refused with `PHOENIX-CAD-066`. At most 10,000 cutouts and 10,000 keep-outs are read.

## IDF 3.0 board and library files

`idf-import BOARD.emn OUT.json [--library LIB.emp] [--holes mtg|npth|all] [--project OUT.phoenixproj]` reads the files that many electronic design programs write (IDF 3.0, the Intermediate Data Format; written from the public text of the specification) into the `outline2d.json` above (which holds the cutouts and keep-outs but no routing and placement outlines: those are counted, and `--drawing OUT.dxf` writes the outline, the cutouts and those areas in millimetres on the layers `BOARD`, `CUTOUT`, `ROUTE_KEEPOUT`, `VIA_KEEPOUT`, `PLACE_KEEPOUT`, `ROUTE_OUTLINE`, `PLACE_OUTLINE` and `OTHER_OUTLINE`, to be taken with `sketch-import --layers`), and `idf-export BOARD.json OUT.emn [--library OUT.emp]` writes one back.

* **Read:** the units (`MM` or `THOU`), the first loop of `.BOARD_OUTLINE` with its thickness (arcs and circles become chords that sag no more than `sketch.profile_chord`), the drilled holes of type `MTG` (with `--holes npth` also every unplated one, with `all` every one; they are named `H1`, `H2`...), and every placed component whose outline is in the library, as the rectangle that holds it and the height of the library plus its mounting offset. A component under the board is turned and then mirrored about its `y` axis, as the figure of the specification draws it.
* **Cutouts and keep-outs:** the other loops of the outline are the cutouts; a cutout that cannot be read stops the import. `.ROUTE_KEEPOUT`, `.VIA_KEEPOUT` and `.PLACE_KEEPOUT` become keep-outs with their layers and height (a layer word that is not known forbids every layer).
* **Left out and counted:** holes of other kinds, components that are not placed, and components with no outline or height. Routes, regions and notes are not looked at; IDF has no connectors, so the openings have to be added by hand.
* **Written:** the outline counter-clockwise, the cutouts as further loops running clockwise, the keep-outs as their sections (a `place` keep-out of the inner or all layers is written for both faces), the holes as unplated mounting holes (`NPTH BOARD MTG`), and one component per part with a rectangle; the date of the header is fixed so that the same board gives the same bytes. Connectors are not written.
* The files have been read and written only by this program and in its tests: no file of another program has been tried.

## `cad/mounts2d.json` (written)

`{"artifact": "mounts2d", "version": 1, "units": "nm", "mounts": [...]}` with, for each post, its `id`, `name`, `x`, `y` in the frame of the board, `bore_diameter`, `outer_diameter`, `height` and, for a post made for a mounting hole, `board_hole`. The board program may read it and move its holes in its own branch; this program never writes `pcb`.

## Commands

```
eh3d-save PROJECT FILE.eh3d        eh3d-open FILE.eh3d --out PROJECT     eh3d-info FILE.eh3d
eh3d-new FILE.eh3d                 eh3d-board FILE.eh3d                  eh3d-check FILE.eh3d
eh3d-openings FILE.eh3d [--apply]  eh3d-publish FILE.eh3d                eh3d-import FILE.eh3d OTHER
eh3d-meta FILE.eh3d --title TEXT --lang CODE
eh3d-keygen --out SECRET_KEY [--password-stdin]
eh3d-sign FILE.eh3d --key SECRET_KEY [--branch NAMES] [--project] [--password-stdin] [--replace-signature]
eh3d-encrypt FILE.eh3d --password-stdin [--branch cad|docs/cad] [--key-id NAME]
eh3d-decrypt FILE.eh3d --password-stdin [--branch cad|docs/cad]
```

**Encrypting a branch.** `eh3d-encrypt` puts the branch `cad` (or `docs/cad`) under the password of the first line of the standard input, at least 12 characters, with the encryption of the shared format (Argon2id and XChaCha20-Poly1305, the record `docs/adr/0005-eh3d-branch-encryption.md` of the shared repository); `--key-id` is a name to remember which password it was, `cad` when it is not given, never the password. The names, the sizes and the number of the files stay visible, the signature of the branch is removed (sign again) and a forgotten password cannot be recovered. While the branch is encrypted the commands of this program refuse to read it (`PHOENIX-CAD-065`) unless `--password-stdin` gives the password as the first line of the standard input (any command that names the `.eh3d` file, except the ones of the server, which would send it in clear; the password opens the branches `cad` and `docs/cad` it fits, stays in memory for that run, and what is saved is encrypted again), and nothing writes over it in clear; `eh3d-decrypt` writes it in clear again. A wrong password is refused at once, also for a branch that has no file yet: the record of the branch holds a password check of the shared format. A branch encrypted before has no check; the next save adds it, and until then, if it has no file, a wrong password cannot be told from the right one. **The window** opens a file with an encrypted branch (`cad`, `docs/cad`) by asking for the password in a box that shows dots; a wrong password asks again and Cancel opens nothing. The password is kept in memory only while that project is open (wiped with the memory it is in when another project takes its place, when the program closes, or when it is not needed), is never written to a file, a temporary file, an autosave, a copy, a log or the settings, and saving writes the branch encrypted again with the same label of the key and a new salt; saving the project as another `.eh3d` file carries the encrypted branch and its password in memory to the new file. A project saved as a plain project file (not `.eh3d`) is written in clear, as asked. The other branches are not touched. Not reviewed independently.

`eh3d-save` replaces the project of the branch `cad` with another one only with `--overwrite`. `eh3d-publish` writes nothing of a box with a step that fails, and names the step.

The exit code is 0 when everything agrees, 1 when the verification did not pass (something out of date, a part without room, a post that could not follow or holds nothing, a hole with no post, a step that fails, an export refused) or the command could not run, and 2 for a wrong use. Run `eh3d-phoenix-cad help` for every option.

## The window

The File menu has the submenu *Suite project (.eh3d)*, in the eight languages:

| Entry | What it does |
|---|---|
| Open suite project | Opens a `.eh3d` file. A file that holds only the branches of other programs gives a new box that is saved into it; opening writes nothing. |
| Save suite project | Writes the branch `cad` of the file of the window; a project that is not in a `.eh3d` file yet is asked for a name. |
| Save suite project as | Takes every branch of the open file to the new name. A file that holds the box of another project is written over only with the box *Write over an existing file* ticked. |
| Import a file and keep the original | As `eh3d-import`: the original in `cad/origin/` byte for byte with the report; the warnings of the reader are listed as not read. |
| Branches of the project | Each branch with its program, format, files and state (current, out of date and which branch changed, signature, sealed, encrypted), the findings of the checks, the report of the original and the suite files opened last; a button chooses a public key that checks the signatures. |
| Title and description | The title and the description of the project in each language (below). |
| Take the board from the branch pcb | As `eh3d-new` when there is no box and as `eh3d-board` when there is one; refused while there are changes that are not saved. |
| Check the fit with the board | As `eh3d-check`; it writes nothing. |
| Cut the openings of the connectors | As `eh3d-openings --apply`. |
| Hand the box to the other programs | As `eh3d-publish`. |

The plain *Save as* of the File menu keeps every branch too. A file that was opened, saved or picked is added to the recent files only when that worked, and a recent file that is gone is taken out of the list; the list is kept between sessions in the settings folder of the user (`%APPDATA%\EH3D\recent-phoenix-cad.txt`, or `~/.config/eh3d/`), with or without `--config`. All of this is decided in `suitewin`, which is tested without a screen; the window has never been opened on a screen.

## The box made from a board

`eh3d-new` takes what it is not told, and the window takes everything, from the section `[suite]` of `phoenix-cad-window.default.cfg`:

| Key | Default | Meaning |
|---|---|---|
| `board_gap` | 2 mm | the room between the board and the walls |
| `board_headroom` | 3 mm | the room above the tallest part |
| `post_height` | 8 mm | the height of the post under each mounting hole |
| `post_screw` | M3 | the screw of the posts, from the table of screws |
| `post_kind` | insert | `insert` or `self-tapping` |
| `part_clearance` | 0 mm | the room every part must have when the fit is checked |
| `opening_clearance` | 0.5 mm | the room round a connector in its opening |
| `sheet_width`, `sheet_gap` | 600 mm, 5 mm | the sheet of the flat faces that are handed back |

## Selectors, parameters and flat faces

`select PROJECT SELECTOR` answers with stable names: `>X <X >Y <Y >Z <Z` (one face), `|X |Y |Z` (the faces along an axis), `#X #Y #Z` (the faces across it), `faces`, `edges|X|Y|Z`, `holes`, `holes@` followed by a face selector and `holes[d<3mm]` with `<`, `<=`, `=`, `>=` or `>`.

`params PROJECT [--limits FILE]` reads limits written one to a line as `parameter.min`, `parameter.max` or `parameter.step` `= length`.

`panels PROJECT OUT.dxf|OUT.svg` draws each face as seen from outside at its outer size, with its holes; extrusions and pockets are not drawn, and there are no joints or kerf allowance.

## The attachments of the project

The panel «Attachments» of the window (View, or *File > Suite project*) is the shared panel `eh3d-attachpanel` of EH3D-COMMON (its guide is `docs/ATTACHMENTS_PANEL.md` there). It works on the `.eh3d` file the window has open; with a project of this program alone (`.phoenixproj`) it says there is no project of the suite. It writes only the branch `attachments/`: `cad/` and the other branches keep their bytes, and the window reads the list of branches again after a write. A write that removes a signature is asked about first. Dangerous files and kinds the suite does not know are extracted or opened only after a confirmation, programs and scripts are never opened, nothing is downloaded and a settings file that holds `server_token` is not attached. A file dropped on the panel is attached there; the window keeps the projects and sketches it opens.

The limits are the sections `[attachments]` (`max_mb`) and `[viewer]` (`max_attachment_mb`, `max_pdf_mb`, `max_image_mb`, `max_text_mb`, `max_office_mb`) of the settings file given with `--config`, each a whole number of megabytes from 1 to 4096. PDF pages need the PDF library beside the program, which the packages carry with its licences; a build from source gets it with `python ../EH3D-COMMON/tools/fetch_pdfium.py --out target/release`.

## The title, the description and the signatures

**Title and description** (File, Suite project) reads and writes the two texts of `common/meta/meta.json` in each of the eight languages; only the branch `common` is written. A text needs its English version before another language, and an empty field takes the language away (`eh3d-meta --title ""` too).

**Signatures** are checked with the public key files that the person trusts: `suite.trusted_keys` (full paths separated by `;`, `none` by default), `eh3d-info --key FILE` or the button of the list of branches, which holds for the time the program runs. Each signature is told as valid with the identifier of its key, wrong, of a key that is not trusted, or only seen when no key is given; `eh3d-info` ends with code 1 on a wrong one and its comma separated values have a last column `signature`. To check, only public keys are read (a secret key is refused), and a valid signature says who signed the branch, not that the design is right.

Opening a file of the suite whose branch `cad` or project record is signed adds to the status line what is known about it with the keys of `suite.trusted_keys` (a wrong signature, or a key that is not trusted, as a problem).

## Signing from this program

*File, Suite project, Sign the suite project* signs the branch `cad`, the record of the whole project or both, with the Ed25519 code of the suite. The secret key is a file that the person chooses; it is read to sign and nothing else, it is never written into a project and what it holds is never shown. The window remembers the **path** of the key used last, and nothing else, in a file of its own in the settings folder of the user (`eh3d_dock::key_store`), and offers it the next time while the file is there. Signing is refused while there are changes that are not saved, since the signature is of what is in the file. `eh3d-sign` signs the branch `cad`, or the branches of `--branch`, and with `--project` the whole project (alone when no branch is named); every branch is checked before the first signature, so a refusal (a branch that is not there or is sealed) leaves the file as it was.

**Keys under a password.** A new key of the window is always under a password typed twice (at least 12 characters, which the window tells when it is too short; a key already under a password of 8 to 11 characters keeps opening); the secret file never replaces one and is readable by its owner only, and the public one has `.pub` added. The window asks for the password of a protected key, warns about a key without one and offers to protect it (copies made before stay without). A password is taken out of its box and wiped as soon as it is used, and is not written to the status line, a message or a settings file. On the command line `--password-stdin` reads it as the first line of the standard input (never from the arguments, where others could read it); a new password given to `eh3d-keygen` this way has at least 12 characters too; `eh3d-keygen` without that switch still makes a key without a password, and both commands warn about such a key.

**Replacing a signature.** When a branch or the project has a signature of another key (or one that does not verify), the window asks before it replaces it and writes nothing until *Replace the signature* is pressed; `eh3d-sign` refuses with `EH3D-PKG-026` unless `--replace-signature` is given. Signing again with the same key asks nothing.

A signature covers what was there: saving the box removes the signature of the branch `cad` and of the project, and writing any branch removes the one of the project.

## A project saved by another program

The window keeps a mark of the content of the `.eh3d` file from the moment it opens or saves it (not of its date). Before it writes into that file (save, the texts, the import, taking the board, the openings, handing back and signing), and again after a question was answered, it looks at the file: when another program saved it meanwhile, or it is gone, **nothing is written** (`EH3D-PKG-025`), the window says so and offers *Read again* (what is in the file replaces what the window holds, changes that were not saved included), *Save suite project as* (a copy under another name takes every branch as it is now) or *Close*. Its own writes, those of the panel of the attachments included, do not count as another program. Two programs that write at the very same instant are not covered by a lock: the last look is just before the replacement of the file. The commands of the command line read the file when they run and keep no mark.

## Recovery copies

While the project or the sketch has changes that are not saved, the window writes a copy of it every `autosave.minutes` minutes (5; 0 writes none), never into the drawing: `box.phoenixproj.autosave`, `box.eh3d.autosave`, `part.phoenixsketch.autosave`, and `box.phoenixproj.sketch.autosave` for a sketch edited inside a project. A drawing that has no file yet is copied into `recovery-phoenix-cad` in the settings folder of the user (`%APPDATA%\EH3D`, or `~/.config/eh3d`) and offered at the next start, once the window that wrote it is not running. Opening a drawing with a copy newer than itself asks *Recover* or *Delete the copy*; a recovered drawing is not saved until the person saves it. Saving or discarding the work removes the copy. When the branch `cad` of a `.eh3d` file is encrypted, the copy is a whole `.eh3d` file with the work in that branch, encrypted with the same password, which is asked for when the file is opened; when it cannot be written so, no copy is written. The window remembers that its project or sketch came from an encrypted branch: when another project is opened or a new one started with the sketch still unsaved, or the work is saved under a plain name, no copy in clear is written either (an encrypted copy already there is kept, and the window says that the new copy was not written). The command line writes no copies. All of this is decided in `autosave`, which is tested without a screen.

## Writes and signatures

**The window asks before it removes a signature.** Save and Save as (a copy under a new name takes the signatures along and then writes over them), the import that keeps an original, the title and the description, taking the board, cutting the openings and handing the box back first show what would be removed, with *Write* and *Cancel*; nothing is written unless *Write* is pressed. Escape and a click outside say no, and no button has the keyboard, so Enter does not write. Nothing is asked when nothing is signed or when the write would be refused anyway, and the check of the fit writes nothing. A project that cannot be looked at is not written. The panel of the attachments asks as well. The commands of the suite file do not ask: they write and say that the signature was removed. All of this is decided in `consent`, which is tested without a screen.

## Looking at the files of other programs

A button over the panel of the attachments shows the chosen attachment when it is a STL, OBJ, 3MF, STEP, PLY, OFF, DXF or binary glTF (GLB) file; a button of the list of branches shows the original that the last import kept in `cad/origin/`; *File, View a 3D or DXF file* and the option `--viewer FILE` of the window take a file of the disk. Nothing is written or taken out of the project: an attachment is read from inside it and checked against its SHA-256 as it is read. The file is read on its own thread with the readers of the import and their limits (`[mesh]`), and those of `[model_view]`: `max_mb` (64), `max_triangles` (150000; a larger file is measured and not drawn), `edge_angle` (30 degrees), `smooth` (1), `cut_face` (1), `samples` (2) and `threads` (0).

A file of triangles is told with its solids, triangles, size, volume when every surface is closed and wound one way (otherwise the open edges), the warnings of the reader and whether its bounding box fits inside the box of the project as it is, turned by quarter turns or not at all. It is drawn as shaded triangles with the sharp edges, worked out pixel by pixel so that what is behind is hidden (also where two parts pass through each other), with straight views, and the distance between two corners that are seen, clicked on it. When it is cut to see inside, the plane is square to an axis or leans from it (up to 80 degrees in two directions), the width, the height, the length of the outline and, for a closed surface, the area of the section are told, and the distance can also be taken between the corners of the section or points of its sides. With *Smooth* (`smooth`) the light follows the surface across the sides that are not sharp, so a round part looks round; while nothing is dragged `samples` points are looked at along each side of a pixel, which softens the edges; the picture is drawn by `threads` threads (0 takes what the computer has) and is the same whatever their number. A closed file wound inside out is turned the right way for the picture. A cut along x, y or z hides what is beyond a coordinate chosen with a slider. With *Closed at the cut* (`cut_face`) a closed solid is closed again by a hatched face where the plane goes through its material, with its outline, and the area of that section is told in mm2; without it the inside is painted in a colour of its own. An open surface is never closed. A DXF without faces is drawn as its lines, arcs and circles on a flat sheet. STEP faces on cylinders, cones and spheres (a cap or a belt) are shown as flat pieces; tori and free surfaces are refused by the reader, as in the import. The picture of the window has been looked at on a virtual screen; it has not been tried by hand.
