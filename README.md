<!-- =============================================================================
EH3D-PHOENIX-CAD
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_PHOENIX_CAD_BANNER.svg" alt="EH3D-PHOENIX-CAD banner" width="100%">
</p>

# <img src="images/brand/icon-64.png" alt="" width="40" height="40" align="absmiddle"> EH3D-PHOENIX-CAD
<p align="center">🇺🇸 <b>English</b> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### EH3D-PHOENIX-CAD: planned as a parametric mechanical CAD focused on the design of enclosures, chassis and heat sinks. A first model of enclosures exists as a library with a window that has never been opened on a screen; nothing has been run on a machine.

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Markdown%20%2B%20Python-blue.svg" alt="Rust, Markdown and Python">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Tests-2412-2EA043.svg" alt="Tests">
  <img src="https://img.shields.io/badge/Version-0.2.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-scaffolding-FFB020.svg" alt="Maturity">
</p>

---

**Honesty check - what actually runs today:** a Rust library with a parametric enclosure: lengths in integer nanometres with their own range, holes in the faces (round, countersunk, counterbored, rectangular and oval), rounded and chamfered edges, parameters that are formulas with units over variables, constants and other parameters (exact fractions, checked overflow), structured change operations that report conflicts and leave the model unchanged, posts under the mounting holes of a board with a lid screwed onto them, the recipe of the box kept in the mechanical domain of the project file, an OpenSCAD-style script and a fit check against the envelope of a board. A window (egui, built with `--features gui`) shows the tree of the model, the properties of each item, a 3D view and a plan (where a hole or a post is dragged with the mouse and distances and angles are measured; the script, the STEP file and the fit report are written to a file from a menu, never over a file that exists unless the box for it is ticked; a Reports menu shows the cutting plan, the hole schedule, the clearance between parts, the placements, the mass and the centre of mass and the drawing of a sketch as text in the eight languages), and a `check` command reads a project and prints its measures, its fit and the state of every step; the logic of the window is tested without a screen. It has 2412 tests of its own and they pass on a computer. It has only been tried on models made by its own tests; the window has never been opened on a screen and nothing has been run on a machine, and the STEP file it writes has only been read back by this program, and the 2D sketch (geometry, constraints, a solver and a window to draw and measure it), which is kept in the project file and whose closed outlines can be raised from a face or cut into it as steps of the recipe, has only been tried on sketches made by its own tests, and its window has not been opened on a screen yet, while patterns of holes and posts and sets of cooling fins (with a simple estimate of the heat they give to still air, compared with no measurement) exist but have only been tried on models made by its own tests, and so have the parts of a catalog (profiles cut to a length, screws and angle brackets read from library files and placed in the model, with a bill of materials, a cut list, and the volume and mass for the density of each material; the library of the examples is made up), and so have the simple assemblies of those parts (a part placed against another along one axis with a gap, an alignment or a stack, and a check of which parts share volume with the exact shapes of profiles, brackets and screws, a screw being allowed through the hole of a bracket; the two example assemblies are made up). The solid of the model can be written as an STL file (binary or text, with a closed surface checked against the exact volume; some shapes are refused), and the plan, the front and the side as DXF and SVG drawings, from the Export menu or with the command `export`; none of these files has been opened in a slicer, a CAD program or a drawing program. STEP files of solids made of flat faces, cylinders, cones and spheres can be read (the profile of a sketch raised to a prism is written as one), the mass and the inertia of what is read are worked out from its triangles, and a DXF drawing of the box can carry the sheet of a paper size at a standard scale; no CAD program has opened these files. A mesh can be checked for printing from the command line (shells, genus, open edges, inside-out surfaces, radii of gyration), welded and turned right; values and angles can be converted (inches as fractions, degrees-minutes-seconds), bolt circles listed, the cost of a bill shared out with a tax, points measured, settings compared with the defaults, sketches summarised and new projects started from templates; none of this has been tried on a machine. Files of other programs can be read and written (compressed 3MF packages, tolerant STL, PLY, OFF, DXF faces, faceted STEP and SVG drawings), solids can be converted, scaled, turned, mirrored, repeated in patterns, cut by a plane or a box and sectioned, and limits and fits of ISO 286 are worked out from a table checked against published tables of manufacturers (not against the text of the standard); none of this has been tried with the files of other programs or on a machine. The history of a design is a graph of dependencies (parameters with formulas and units, operations on boxes aligned with the axes with exact booleans, a rebuild that only does what an edit touches, an error with a code for each node, and the command `history-check`), the numeric engine of the sketch solver is a crate of its own, and the window is laid out with the docking frame of the suite (panels that can be taken away, put back, moved, floated and folded, workspaces and a menu bar); this has only been tried on histories made by its own tests and the window has never been opened on a screen. The 2D drawing sheets (views of the solids of the history with visible and hidden edges, dimensions tied by ids to the nodes of the history and the sketches that follow an edit and name an orphan, layers, balloons tied to the bill of materials derived from the history with item numbers that never change, sections with hatching and details, ISO 286 tolerances, chain and ordinate dimensions, a table of revisions, a title block, broken views, notes with a leader, free attributes of the parts, SVG, PDF and DXF files, the commands `drawing-check` and `drawing-export` and a panel of the window) have only been tried on solids and sketches made by their own tests, and no file has been opened in a drawing program. A project can also live in the branch `cad` of one `.eh3d` file of the suite, where every program keeps its own branch: this program makes a box round the board that the branch `pcb` describes, says when the board changed, moves the posts with their holes, checks that the footprints of the parts have room, cuts the openings of the connectors and hands back the STL, the flat faces and the posts; selectors over the stable names and a table of the parameters against limits complete it. The board program writes that description, but none written by it has been read here: this has only been tried with boards made up by the tests. The File menu of the window opens, saves and lists the branches of such a file, keeps the original of an import and takes the board for the box, and the command `sketch-check` reports what is wrong or almost right in a sketch file; neither has been seen on a screen or tried on a real design. A project can keep variants (named values of its variables) that are applied, checked and exported one file each, a dimension of a sketch can be a reference that is read and holds nothing, and the window edits the title and the description of a `.eh3d` project and checks the signatures of its branches with public keys the person trusts; this has only been tried by the tests, and the new windows have not been seen on a screen. A variant can also switch steps off and on, a variable can follow a reference dimension of a sketch, and the variants are written and read back as a table with their figures; this too has only been tried by the tests. The STEP file holds the whole model: the extrusions, pockets and cooling fins as part of the box, and the placed parts and the turned and swept bodies with their exact faces (what cannot be written so, such as a turned circle that touches the axis, as solids of flat faces; a sphere swept by part of a turn is read back, and the colours of binary STL and DXF files are shown); no CAD program has opened it. Files are also exchanged with other programs: a DXF drawing with ellipses, splines and blocks is read as a sketch, solids are read from and written to binary glTF, IDF 3.0 board files are read into a board and written back, and `mesh-draft-check` says whether a solid comes out of a mould of two halves. All of it has only been tried by the tests, with files the program made itself or written by hand. The sketch window has tools for the ellipse, the spline and the tangent line, and an extrusion or a pocket can take only some outlines of a sketch; neither has been seen on a screen.

---

> **Safety and security status:** this repository is at its first steps and is not a safety system. Nothing written here replaces the limits, interlocks and emergency stop of the machine and its controller.

## 📋 At a glance

| | |
|---|---|
| Version | `0.2.7` |
| Maturity | Scaffolding |
| Tests | 2412 |
| Stack | Rust, Markdown, Python 3.10+ |
| On real hardware | Not run on hardware yet |

**Jump to:** [Overview](#-overview) · [Architecture](#-architecture) · [Quick start](#-quick-start) · [Testing](#-testing) · [Repository Structure](#-repository-structure) · [Related Projects](#-related-projects)

## 🚦 Project status

Each line is one part of this repository and the light says how far it is today. It is written from what the repository can show (tests, builds, runs), not from what is planned.

🟢 Done and verified · 🟡 Works, with known limits · 🟠 Partly done or not verified yet · 🔴 Not done or not working

| Area | State | What it means here |
|---|---|---|
| Repository checks | 🟡 | The repository check, the check of the pictures and the 4 tests of the base run in CI and pass. |
| Tests | 🟡 | The 2412 tests of the Rust library and the 4 of the base pass on a computer. They use only models made by the tests themselves. |
| Real hardware | 🟠 | Not run on any machine or board: nothing here has been tried on hardware. |
| Planned function | 🟠 | Partly done: a parametric enclosure with holes, posts and a screwed lid, an OpenSCAD-style script, a fit check and the recipe of the box in the project file exist, and so does a first STEP writer whose files only this program has read; a 2D sketch with constraints, a solver and a window to draw it exists, is kept in the project file and can be raised from a face or cut into it, but its window has not been opened on a screen yet; patterns of holes and posts and sets of cooling fins with an estimate of their heat exist, tried only on models made by the tests; parts of a catalog (profiles, screws and brackets from library files) placed in the model with a bill of materials and the mass of each material exist, tried only on made-up parts; simple assemblies of those parts (a part placed against another along one axis, and a check of which parts share volume) exist, tried only on made-up parts. 2D drawing sheets with views, dimensions that follow the model, layers and balloons tied to the bill exist, tried only on solids made by the tests. |
| Requirements | 🟠 | 45 requirements are at prototype (FCAD-001 to FCAD-045, see docs/REQUIREMENTS.md) and none is validated. |

## 🎯 Overview

* **Planned:** EH3D-PHOENIX-CAD is meant to be a parametric mechanical CAD focused on the design of enclosures, chassis and heat sinks, as a library with a window, a command-line interface and, when it applies, a kind of server task. The library exists with a first parametric enclosure, a window that shows its tree, its properties, a 3D view and a plan, where holes and posts are dragged with the mouse and distances and angles are measured (never opened on a screen yet) and a `check` command; the server task does not exist yet, the cooling fins (with an estimate of their heat) are not in the STEP file, and the STEP file has only been read back by this program.
* **Attachments of the project:** the window has the panel «Attachments» of the suite (View, or *File > Suite project*): the data sheets, manuals and other files of the `.eh3d` project are listed, attached (a file or only a link), linked to a part, extracted and removed after a question, and shown beside the list; programs, scripts and unknown kinds ask before they leave the project, nothing is downloaded and the packages carry the PDF library (PDFium) with its licences. It has only been tried by tests, never on a screen.
* **Files of other programs seen inside:** a 3D or flat DXF attachment of the project, the original that an import kept or any file of the disk (*File > View a 3D or DXF file*, `--viewer FILE`) is shown as a shaded solid or as its lines, with its size, its volume when it is closed, whether it fits inside the box, straight views and the distance between two corners. Nothing is written; the limits are the section `[model_view]`. The surface can be smoothed between its sharp edges and, when it is cut to see inside, closed again with a hatched face whose area is told. The cut can lean from its axis, and the section is measured (width, height, outline, area and distances on it).
* **Signing the suite project:** *Suite project > Sign the suite project* and the commands `eh3d-keygen` and `eh3d-sign` sign the branch `cad` or the whole project with an Ed25519 secret key file that is only read; before the window writes anything that would remove a signature it asks (Enter and Escape write nothing); the commands do not ask, they say that it was removed. A key file may be under a password (the window makes new keys that way and offers to protect an old one; a new password has at least 12 characters, and a key already under a shorter one still opens), only the path of the key is remembered, and a signature of another key is replaced only when agreed.
* **Encrypting a branch:** the commands `eh3d-encrypt` and `eh3d-decrypt` (also in the window, with a password box) put the branch `cad` or `docs/cad` of the suite project under a password of at least 12 characters and write it in clear again. The window opens a file with an encrypted branch by asking for its password, which it keeps in memory only while the project is open (never in a file, a log or the settings) and wipes when the project is closed, and saving writes the branch encrypted again; the other commands read and save an encrypted branch with `--password-stdin` (not the server ones); the names and sizes of its files stay visible and a forgotten password cannot be recovered. No independent review of the encryption has been made.
* **Projects with a history of features:** the window edits the box of a project that has one and saves it without touching the history; a history of a newer version or damaged opens the project read-only and says why.
* **A project saved by another program is not written over:** the window keeps a mark of what it opened or saved; when another program wrote the `.eh3d` file meanwhile it writes nothing and offers to read it again or to save under another name.
* **Recovery copies of work that is not saved:** every 5 minutes (`autosave.minutes`, 0 turns it off) the window writes a copy next to the drawing, never over it, and offers it the next time when it is newer; saving or discarding removes it. The copy of an encrypted `.eh3d` file is encrypted too. A drawing without a name is copied into the settings folder of the user. Only tried by the tests, never on a screen.

## 🧩 Role in EH3D

EH3D-PHOENIX-CAD is part of the PHOENIX family of the EH3D Fabrication Suite. What it will do, what it will not do yet, its requirements and its relations with other repositories are written in the `docs/` folder.

<p align="center">
  <img src="images/screens/en/phoenix-cad-01-box.png" alt="EH3D-PHOENIX-CAD window" width="49%">
  <img src="images/screens/en/phoenix-cad-02-sketch.png" alt="EH3D-PHOENIX-CAD sketch" width="49%">
  <img src="images/screens/en/phoenix-cad-03-view.png" alt="EH3D-PHOENIX-CAD view of a 3D file cut open" width="49%">
  <img src="images/screens/en/phoenix-cad-04-signature.png" alt="EH3D-PHOENIX-CAD signing the suite project" width="49%">
</p>

## 🏛️ Architecture

<p align="center">
  <img src="images/architecture.svg" alt="EH3D-PHOENIX-CAD architecture: who uses it, what it holds and what it depends on" width="100%">
</p>

How the parts of this repository fit together: who uses it, what it holds and what it depends on. The picture is drawn from `docs/architecture.json` and checked against the code.

## 🚀 Quick start

You need Python 3.10 or newer; there is nothing to install.

```bash
python -I tools/ci_validate.py
python -I tools/make_architecture.py --check
python -I tools/make_structure.py --check --readmes
python -I -m unittest discover -s tools -p "test_*.py"
```

To try the program (it needs Rust; the window needs `--features gui`):

```bash
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run -p eh3d-phoenix-cad -- eh3d-save crates/eh3d-phoenix-cad/examples/box.phoenixproj job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-info job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-keygen --out mine.key
cargo run -p eh3d-phoenix-cad -- eh3d-sign job.eh3d --key mine.key
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --check --text
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --figures
cargo run -p eh3d-phoenix-cad -- variables job.eh3d --text
cargo run -p eh3d-phoenix-cad -- select job.eh3d "edges|Z"
cargo run -p eh3d-phoenix-cad -- params job.eh3d --text
cargo run -p eh3d-phoenix-cad -- panels job.eh3d faces.svg
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/plate.phoenixproj
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- bill crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- library crates/eh3d-phoenix-cad/examples/chassis.phoenixlib
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- interference crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --out box-sketch.dxf
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --tool-diameter "1 mm" --tool-side inside --out box-path.dxf
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --tools
cargo run -p eh3d-phoenix-cad -- placements crates/eh3d-phoenix-cad/examples/assembly.phoenixproj --explode 50
cargo run -p eh3d-phoenix-cad -- clearance crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- cutplan crates/eh3d-phoenix-cad/examples/frame.phoenixproj --text
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --text --lang es
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj --lang de
cargo run -p eh3d-phoenix-cad -- revolve crates/eh3d-phoenix-cad/examples/plate.phoenixproj --axis y --angle 90 --material PLA
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format stl --out box.stl
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format svg --view front --out box-front.svg
cargo run --release -p eh3d-phoenix-cad --features gui -- crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixproj --shot box.png
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixsketch --view sketch --shot sketch.png
```

In the window, a section `[key]` of the settings file (`--config`, or `settings-phoenix-cad.cfg` in the folder of the user) changes the keys of the menu entries, for example `tools.variants = Ctrl+K` or `none`; a line that takes the key of another entry, could be typed into a text box or uses Escape, Enter, Delete, Backspace or Ctrl+A is refused and the status line says why. A plain project or a sketch file that another program changed is not written over without a second save. **Tools > Tell me about new versions** (off until you turn it on) asks GitHub at most once a day for the latest release and checks its signed record; it downloads and installs nothing and sends nothing about you or your files.

## 🧪 Testing

The Rust library has 2412 tests (`cargo test`) and the base has 4 (`python -I -m unittest discover -s tools -p "test_*.py"`); all pass on a computer. The CI runs the repository check, the check of the pictures, the tests of the base and, for the Rust code, the format check, clippy with warnings as errors and the tests on Linux and Windows, and it also lints the window with clippy (`--features gui`). The figure above counts the examples of the documentation too, and the CI fails when the README files state another one.

## 🏗️ Build & Release

The version lives in the `VERSION` file and in `eh3d.project.json`, and each version has its entry in [CHANGELOG.md](CHANGELOG.md). The program is built with `cargo build --release` (the window with `--features gui`); releases are published on GitHub.

## 📂 Repository Structure

<p align="center">
  <img src="images/repository-structure.svg" alt="Repository structure of EH3D-PHOENIX-CAD" width="100%">
</p>

<details>
<summary>Text version of the tree</summary>

```text
EH3D-PHOENIX-CAD/
├── docs/
│   ├── architecture.json structure.json         the data of the two pictures
│   ├── SCOPE.md REQUIREMENTS.md                 what is planned and its requirements
│   ├── DEPENDENCIES.md THREAT_MODEL.md          relations with other repositories and the threat model
│   ├── DECISIONS.md STATUS.md                   decisions that apply here and the honest status
│   ├── NOT_YET.md RULES.md                      ideas left for later and rules for writing code
│   ├── ERROR_CODES.md                           the diagnostic codes PHOENIX-<AREA>-<NNN>
│   ├── EXPRESSIONS.md                           the language of the formulas of the parameters
│   ├── PROJECT_DOMAIN.md                        the recipe of the box in the project file
│   ├── SKETCH.md                                the 2D sketch: constraints, solver, project file and extrusions
│   ├── HISTORY.md                               the history as a graph, the prism solids and the solver crate
│   ├── DRAWING.md                               the drawing sheets: views, dimensions, balloons, layers
│   ├── CATALOG.md                               the catalog of parts: libraries, bill of materials, cut list
│   ├── ASSEMBLY.md                              simple assemblies: mates and the check of interference
│   ├── BOARD_INTERCHANGE.md                     the board and the box in a .eh3d file
│   ├── EXPORT.md                                the exports: STL solid, DXF and SVG drawings
│   └── adr/                                     the accepted decision records
├── Cargo.toml Cargo.lock                        the Rust workspace and its locked dependencies
├── rust-toolchain.toml                          the pinned Rust toolchain
├── crates/                                      model: enclosure, parts, sketches, history, solver, script, window
├── AGENTS.md                                    rules for anyone who changes the repository
├── tools/                                       the repository check, its tests and the picture tools
├── images/                                      banner and the Architecture and Repository Structure pictures
├── .github/                                     CI and dashboard workflows, issue and pull-request templates
├── eh3d.project.json                            manifest: version, role, maturity and build command
├── VERSION                                      the version of the repository
├── CHANGELOG.md                                 what changed in each version
├── SECURITY.md SUPPORT.md                       how to report a vulnerability and where to ask
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   how to contribute, the code of conduct and the licence
```

</details>

## 🗺️ Roadmap & Known limits

**Known limits today**

* Early code: the model of an enclosure with its sketches, extrusions and pockets, tried on models made by its own tests; nothing has been run on a machine and no requirement is validated.

**Next**

* Have the board tool read and write the mechanical domain of the project format, open the STEP file in a CAD program, and then extend the assemblies beyond mates along one axis and compare the estimate of the cooling fins with a measurement, each with its tests.

## 🌍 Languages

README and texts exist in English, Spanish, French, Italian, German, Chinese, Japanese and European Portuguese.

## 🔗 Related Projects

* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): the map of the suite, its architecture, the conventions and the shared checks
* [EH3D-COMMON](https://github.com/JuanenRac/EH3D-COMMON): the object identity (UUID v7) that the holes use; later the project container and the diagnostic crate
* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): the 2D geometry whose offset compensates the radius of a tool in the drawing of a sketch
* Planned relations, not built yet (EH3D-PHOENIX-PCB, EH3D-THERMAL-LAB): see [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md)

## 📚 Documentation

* [The conventions of the suite](https://github.com/JuanenRac/EH3D-DOCS/blob/main/docs/CONVENTIONS.md)
* [Changelog](CHANGELOG.md)
* [Scope, requirements, dependencies, threat model and decisions](docs/SCOPE.md)
* [The link to the EH3D server: projects and reports kept on it](docs/SERVER.md)
* [The board and the box in a project of the suite (`.eh3d`)](docs/BOARD_INTERCHANGE.md)

## 🤝 Contributing & Community

* Before a pull request run `python -I tools/ci_validate.py` and the tests of the base: all must pass. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md).
* The README exists in eight languages: a change to the text is made in all eight files, and the two pictures are drawn from `docs/architecture.json` and `docs/structure.json` by `tools/make_architecture.py` and `tools/make_structure.py`.
* Report a vulnerability privately: [SECURITY.md](SECURITY.md). Questions, ideas and reports: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTHOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENSE

Software: GPL-3.0-or-later. See [LICENSE](LICENSE). Hardware designs of the suite use CERN OHL-S.
