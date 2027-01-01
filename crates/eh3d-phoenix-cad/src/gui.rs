// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The window itself (built with the `gui` feature): it draws the state of `window::Window` and
//! passes on what the person does. Everything that can be decided without a screen is decided
//! there, in code that is tested.

use crate::assembly::Dim;
use crate::body::StepState;
use crate::browse::{self, Browser};
use crate::catalog;
use crate::config::Settings;
use crate::consent::{self, Write};
use crate::dockui::{self, Cmd, LayoutWatch, MenuFacts};
use crate::eh3dfile::SaveSettings;
use crate::enclosure::Face;
use crate::export::Format;
use crate::lang::{fill, Lang, Msg};
use crate::panels::{default_drawing_name, Panel, PanelState, SketchFormat};
use crate::plans::panel::{FormAction, PlanForm, PlanState, SheetItem, Tone as PlanTone};
use crate::plans::prim::{Anchor as PlanAnchor, Shape as PlanShape};
use crate::scene::{Kind, Line2};
use crate::shot::{ShotRequest, ShotTheme, StartView, PATIENCE_FRAMES};
use crate::sketch::file as sketch_file;
use crate::sketch::settings::SketchSettings;
use crate::sketch_ui::{
    ConstraintTool, DimTool, Prim, RowMark, SketchEditor, SketchUiSettings, Stroke as SketchStroke,
    Tone, Tool,
};
use crate::sketchcheck;
use crate::suitewin::{self, BoardWork, Branches, Saved};
use crate::toolpath::ToolSide;
use crate::uiconfig::UiSettings;
use crate::userkeys;
use crate::vars::VarKind;
use crate::window::{
    error_text, face_msg, Input, Mark, MeasureTool, NewStep, Selection, Status, ViewKind, Window,
    PROJECT_EXTENSIONS,
};
use crate::CadError;
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, Pos2, Rect, Stroke, Vec2,
};
use eh3d_attachpanel::{AttachPanel, Program};
use eh3d_dock::about::Phoenix;
use eh3d_dock::controls;
use eh3d_dock::core::AboutInfo;
use eh3d_dock::gui::Dock;
use eh3d_dock::icons::Icon;
use eh3d_dock::key_store::KeyStore;
use eh3d_dock::menu::{Chosen as MenuChosen, DockAction, Entry, Item, Label, MenuBar, StdAction};
use eh3d_dock::palette;
use eh3d_dock::style;
use eh3d_dock::texts::{tr as dock_word, DockText, Text8};
use eh3d_dock::tokens::ThemeMode;
use eh3d_project::suitetext::{Said, S};
use eh3d_project::suiteview;
use eh3d_update_notice::{words, Notifier};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use zeroize::Zeroize;

mod leave;
mod modelview;
#[cfg(test)]
mod paneltests;
mod recovery;
mod ribbon;
mod serverwait;
mod signing;
mod texts;
mod themefile;
mod toolbox;
mod variants;

/// The extensions of the public key files that check signatures.
const KEY_EXTENSIONS: [&str; 1] = ["pub"];

/// The extension offered for the secret key files; every file can be listed too.
const SECRET_EXTENSIONS: [&str; 1] = ["key"];

// the colours of the canvases of the drawings, which keep a dark ground in both looks; the words of the panels take theirs from the look
// in use (see `text_ink` and its neighbours)
const BACKGROUND: Color32 = Color32::from_rgb(0x13, 0x14, 0x17);
const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe6, 0xea);
const DIM: Color32 = Color32::from_rgb(0x9e, 0xa4, 0xae);
const ACCENT: Color32 = Color32::from_rgb(0xf2, 0xb5, 0x44);
const OK: Color32 = Color32::from_rgb(0x6f, 0xcf, 0x7a);
const DANGER: Color32 = Color32::from_rgb(0xff, 0x7a, 0x7a);

/// Whether the window is in the light look.
static LIGHT: AtomicBool = AtomicBool::new(false);

fn look() -> ThemeMode {
    if LIGHT.load(Ordering::Relaxed) {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

fn ink([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn text_ink() -> Color32 {
    ink(look().tokens().text)
}

fn dim_ink() -> Color32 {
    ink(look().tokens().dim)
}

fn warn_ink() -> Color32 {
    ink(look().tokens().warn)
}

fn ok_ink() -> Color32 {
    ink(look().tokens().good)
}

fn danger_ink() -> Color32 {
    ink(look().tokens().bad)
}

const OUTER: Color32 = Color32::from_rgb(0xc9, 0xbf, 0xb0);
const CAVITY: Color32 = Color32::from_rgb(0x6e, 0x64, 0x58);
const HOLE: Color32 = Color32::from_rgb(0x4c, 0xc9, 0xf0);
const SCREW: Color32 = Color32::from_rgb(0xb4, 0x8c, 0xf0);
const POST: Color32 = Color32::from_rgb(0xf0, 0x8a, 0x4c);
const MEASURE: Color32 = Color32::from_rgb(0xff, 0xe0, 0x66);

/// The extensions of the sketch files that the window opens and writes.
const SKETCH_EXTENSIONS: [&str; 1] = [sketch_file::EXTENSION];

/// The extensions of the library files that the window opens.
const LIBRARY_EXTENSIONS: [&str; 1] = [catalog::EXTENSION];

/// The extensions of the drawings that the window imports into a sketch.
const DXF_EXTENSIONS: [&str; 1] = ["dxf"];

enum Outcome {
    Cancel,
    Pick(PathBuf),
}

/// What a dialog of the project file of the suite asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SuiteAsk {
    /// The file to open.
    Open,
    /// The name to save the project under.
    SaveAs,
    /// The file of another program whose original is kept.
    Import,
    /// A public key file that checks the signatures.
    Key,
    /// A 3D file or a flat drawing to look at.
    ViewFile,
    /// The secret key file that signs.
    SignKey,
    /// The name of a new secret key.
    NewKey,
}

/// The window that opens a project or asks for the name of the file to write.
struct Dialog {
    /// What the dialog is for when it is one of the project file of the suite.
    suite: Option<SuiteAsk>,
    browser: Browser,
    /// The name being typed when the window asks for a file to write.
    save: Option<String>,
    /// Whether the files are sketches (otherwise they are projects).
    sketch: bool,
    /// The format of the file being exported, when the window asks for a file to export.
    export: Option<Format>,
    /// Whether the file is written over when it exists (the box of the export window).
    overwrite: bool,
    /// Whether the files are libraries of parts (otherwise they are projects or sketches).
    library: bool,
    /// Whether the files are DXF drawings to import (the choice goes to the import panel).
    dxf: bool,
}

struct App {
    win: Window,
    /// The sketch.
    sketch: SketchEditor,
    /// The part of the window that shows.
    workspace: StartView,
    /// Whether the sketch is to be fitted to the canvas as soon as the canvas has its size.
    fit_next: bool,
    /// The text being typed in the value of each dimension of the sketch, by the number of the
    /// constraint.
    dim_edits: HashMap<u32, String>,
    /// The picture mode, while the window is there only to be photographed.
    shot: Option<ShotState>,
    dialog: Option<Dialog>,
    /// The text being typed in the value of each row of the sheet of variables.
    var_edits: HashMap<String, String>,
    /// The name and the value being typed for a new variable, and what it holds.
    new_name: String,
    new_value: String,
    new_kind: VarKind,
    /// The sketch and the reference dimension a variable is about to follow.
    follow_sketch: String,
    follow_constraint: String,
    /// True from the moment a drag of a hole or a post is cancelled with Esc until the button
    /// is let go, so that the rest of that drag does not turn or move the view.
    ignore_drag: bool,
    /// Whether the window with the text of the fit report is open.
    report_open: bool,
    /// The panels of the Reports menu: which one is open and what is chosen in it.
    panels: PanelState,
    /// The panel of the settings of the server, made the first time the server panel opens.
    link: Option<crate::linkpane::LinkPane>,
    /// The call to the server that is waited for.
    server_wait: Option<serverwait::ServerWait>,
    /// What the frame has to do with the panels, asked by the commands of the menus.
    pending_dock: Vec<DockAction>,
    /// The panels that are to be the tab on show of their group.
    pending_active: Vec<&'static str>,
    /// The files opened or written since the frame last looked, for the list of recent files.
    recent_added: Vec<String>,
    /// The files of the suite among the recent ones, as the frame keeps them.
    recent_suite: Vec<String>,
    /// The panel of the attachments of the project of the suite.
    attachments: AttachPanel,
    /// The window of the branches of the suite file, while it is open: what was read of it.
    branches: Option<Result<Branches, String>>,
    /// The password being typed for an encrypted branch. It is wiped when it is used or the question is cancelled.
    unlock_text: String,
    /// The window that tells what an import or the board did.
    suite_note: Option<(Msg, Vec<String>)>,
    /// The window of the variants, while it is open.
    variants: Option<variants::VariantsForm>,
    /// The window of the title and the description of the suite project, while it is open.
    texts: Option<texts::TextsForm>,
    /// The public key files chosen while the program runs, besides those of the settings.
    chosen_keys: Vec<String>,
    /// The window of a file of another program, while it is open.
    viewer: Option<modelview::ViewerState>,
    /// The window that signs the project of the suite, while it is open.
    signing: Option<signing::SignForm>,
    /// A write that waits for the person, with what it would take away.
    asking: Option<(Write, Vec<Said>)>,
    /// The file of that question as it was when it was asked.
    asked_mark: Option<(PathBuf, String)>,
    /// Where the path of the signing key used last is kept; none keeps nothing.
    key_store: Option<KeyStore>,
    /// The settings file given with `--config`, where the arrangement of the panels is kept.
    config_path: Option<PathBuf>,
    /// Where the look chosen is kept; none keeps nothing.
    theme_path: Option<PathBuf>,
    /// Where the language chosen is kept; none keeps nothing.
    language_path: Option<PathBuf>,
    /// What was asked for while there is unsaved work, waiting for the answer.
    leaving: Option<leave::Leave>,
    /// True once the person agreed to close the program.
    quit_agreed: bool,
    /// The file of another project a save was about to replace: the second order writes it.
    name_asked: Option<PathBuf>,
    /// The window of the tools and the settings, while it is open.
    toolbox: Option<toolbox::Toolbox>,
    /// What a picture of the window was asked to show unfolded.
    show_asked: Option<String>,
    /// The view of the ribbon in use (one for each task of the model or of the sketch).
    ribbon_view: ribbon::RibbonView,
    /// Whether the 3D view and the sketch were drawn in this frame.
    drew_view3d: bool,
    drew_sketch: bool,
    /// The panel of the drawing sheets, and the project it was last read from.
    plans: PlanState,
    plans_form: PlanForm,
    plans_seen: Option<PathBuf>,
    /// The notice of a new version: only in the window a person runs, never in the picture mode.
    notice: Option<Notifier>,
    /// What the notice does is shown after it was turned on, until the person closes it.
    notice_explain: bool,
    /// The recovery copies of work that is not saved; none in the picture mode.
    autosave: Option<crate::autosave::Autosave>,
}

/// What the notice of a new version says about this program.
const THIS_PROGRAM: eh3d_update_notice::App = eh3d_update_notice::App {
    repository: "EH3D-PHOENIX-CAD",
    program: "eh3d-phoenix-cad",
    version: env!("CARGO_PKG_VERSION"),
};

/// The id of the entry of the menu Tools that turns the notice on or off.
const NOTICE_ENTRY: &str = "tools.update_notice";

/// The menu bar with the switch of the notice at the end of Tools, in the words every program of the suite uses.
fn menu_bar_with_notice() -> MenuBar<Cmd> {
    let mut bar = dockui::menu_bar();
    let [en, es, de, fr, it, ja, zh, pt] = words::SWITCH;
    // the order of the texts of the frame
    let label = Label::Own(Text8([en, es, it, de, fr, pt, zh, ja]));
    if let Some(menu) = bar.menus.iter_mut().find(|m| m.id == "tools") {
        menu.items.push(Item::Entry(Entry::app(
            NOTICE_ENTRY,
            label,
            Cmd::UpdateNotice,
        )));
    }
    bar
}

/// The language of the shared words for a language of the window.
fn notice_lang(lang: Lang) -> eh3d_i18n::Lang {
    eh3d_i18n::Lang::from_code(lang.code()).unwrap_or(eh3d_i18n::Lang::En)
}

impl App {
    /// Turns the notice of a new version on or off.
    fn turn_notice(&mut self) {
        if let Some(notice) = self.notice.as_mut() {
            let on = !notice.enabled();
            // a settings folder that cannot be written keeps the switch for this run only
            let _ = notice.set_enabled(on);
            self.notice_explain = on;
        }
    }

    /// The line with the new version, when the notice is on and there is one, or with what the notice does when it was just turned on.
    fn notice_strip(&mut self, ui: &mut egui::Ui) {
        let lang = notice_lang(self.win.lang);
        let Some(notice) = self.notice.as_mut() else {
            return;
        };
        if notice.poll() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        let message = notice.message(lang);
        let explain = self.notice_explain.then(|| words::explain(lang));
        if message.is_none() && explain.is_none() {
            return;
        }
        let mut close = false;
        egui::Panel::bottom("new_version").show(ui, |ui| {
            if let Some(text) = &message {
                let shown = egui::RichText::new(text).color(title_colour(ui.visuals()));
                ui.add(egui::Label::new(shown).selectable(true).wrap());
            }
            if let Some(text) = explain {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(text).color(dim_ink()));
                    close = ui.small_button("\u{d7}").clicked();
                });
            }
        });
        if close {
            self.notice_explain = false;
        }
    }

    fn new(win: Window, sketch: SketchEditor, workspace: StartView) -> App {
        let mut panels = PanelState::new(&win.ui.panels, win.ui.export.overwrite);
        panels.mate = win.mate_draft_new();
        panels.title_enabled = win.settings.title_block.enabled;
        panels.title_fields = win.title_block_fields();
        panels.part_pattern = win.part_pattern_draft_new();
        App {
            win,
            panels,
            fit_next: !sketch.sketch.elements().is_empty(),
            sketch,
            workspace,
            dim_edits: HashMap::new(),
            shot: None,
            leaving: None,
            quit_agreed: false,
            name_asked: None,
            toolbox: None,
            show_asked: None,
            ribbon_view: ribbon::RibbonView::default(),
            dialog: None,
            var_edits: HashMap::new(),
            new_name: String::new(),
            new_value: String::new(),
            new_kind: VarKind::Length,
            follow_sketch: String::new(),
            follow_constraint: String::new(),
            ignore_drag: false,
            report_open: false,
            link: None,
            server_wait: None,
            pending_dock: Vec::new(),
            pending_active: Vec::new(),
            recent_added: Vec::new(),
            recent_suite: Vec::new(),
            attachments: AttachPanel::new(Program::new(
                crate::eh3dfile::BRANCH,
                env!("CARGO_PKG_VERSION"),
            )),
            branches: None,
            unlock_text: String::new(),
            suite_note: None,
            variants: None,
            texts: None,
            chosen_keys: Vec::new(),
            viewer: None,
            signing: None,
            asking: None,
            asked_mark: None,
            key_store: None,
            config_path: None,
            theme_path: None,
            language_path: None,
            drew_view3d: false,
            drew_sketch: false,
            plans: PlanState::with_defaults(),
            plans_form: PlanForm::default(),
            plans_seen: None,
            notice: None,
            notice_explain: false,
            autosave: None,
        }
    }

    fn folder(&self) -> PathBuf {
        self.win
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(browse::start_dir)
    }

    fn open_dialog(&mut self) {
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.folder(), &PROJECT_EXTENSIONS),
            save: None,
            sketch: false,
            export: None,
            overwrite: false,
            library: false,
            dxf: false,
        });
    }

    /// Asks for a file of the suite, a name to save one or a file to import into one.
    fn suite_dialog(&mut self, ask: SuiteAsk) {
        let extensions: &[&'static str] = match ask {
            SuiteAsk::Import | SuiteAsk::ViewFile => &suitewin::IMPORT_EXTENSIONS,
            SuiteAsk::SignKey | SuiteAsk::NewKey => &SECRET_EXTENSIONS,
            SuiteAsk::Open | SuiteAsk::SaveAs => &suitewin::SUITE_EXTENSIONS,
            SuiteAsk::Key => &KEY_EXTENSIONS,
        };
        let save = match ask {
            SuiteAsk::SaveAs => Some(suitewin::suggested_name(&self.win)),
            SuiteAsk::NewKey => Some(signing::NEW_KEY_NAME.to_owned()),
            _ => None,
        };
        self.dialog = Some(Dialog {
            suite: Some(ask),
            browser: Browser::new(self.folder(), extensions),
            save,
            sketch: false,
            export: None,
            overwrite: false,
            library: false,
            dxf: false,
        });
    }

    /// Does what was chosen in a dialog of the suite file; false leaves the dialog open.
    fn suite_pick(&mut self, ask: SuiteAsk, path: &Path, overwrite: bool) -> bool {
        let done = match ask {
            SuiteAsk::Open => suitewin::open(&mut self.win, path) != suitewin::Opened::Refused,
            SuiteAsk::SaveAs => {
                let write = Write::SaveAs {
                    target: path.to_path_buf(),
                    overwrite,
                };
                !self.ask_first(write) && suitewin::save_as(&mut self.win, path, overwrite)
            }
            SuiteAsk::Import => {
                !self.ask_first(Write::Import(path.to_path_buf())) && self.suite_import(path)
            }
            SuiteAsk::Key => {
                let key = path.display().to_string();
                if !self.chosen_keys.contains(&key) {
                    self.chosen_keys.push(key);
                }
                true
            }
            SuiteAsk::ViewFile => {
                self.open_viewer(crate::modelview::Origin::File(path.to_path_buf()));
                true
            }
            SuiteAsk::SignKey => self.take_sign_key(path),
            SuiteAsk::NewKey => self.make_sign_key(path),
        };
        self.refresh_branches();
        done
    }

    /// Keeps the original of a file in the suite file and tells what was read of it.
    fn suite_import(&mut self, foreign: &Path) -> bool {
        let lang = self.win.lang;
        let Some(target) = suitewin::current_file(&self.win) else {
            self.suite_note = Some((
                Msg::SuiteImportTitle,
                vec![Msg::SuiteNeedFile.tr(lang).into()],
            ));
            return false;
        };
        let how = SaveSettings {
            keep_backup: self.win.settings.backups > 0,
            ..SaveSettings::default()
        };
        match suitewin::import_into(&mut self.win, &target, foreign, &how) {
            Ok(done) => {
                let mut lines = vec![fill(
                    Msg::SuiteImported.tr(lang),
                    &[
                        &done.name,
                        &done.solids.to_string(),
                        &done.triangles.to_string(),
                    ],
                )];
                if done.open > 0 {
                    lines.push(fill(
                        Msg::SuiteImportedOpen.tr(lang),
                        &[&done.open.to_string()],
                    ));
                }
                lines.extend(suitewin::report_lines(&done.report, lang));
                self.suite_note = Some((Msg::SuiteImportTitle, lines));
                true
            }
            // the window of a project that another program saved tells it
            Err(suitewin::ImportError::Changed(_)) => false,
            Err(e) => {
                self.suite_note = Some((Msg::SuiteImportTitle, vec![e.text(lang)]));
                false
            }
        }
    }

    /// Takes the board of the branch `pcb` into the box and tells what changed.
    fn suite_board(&mut self) {
        if !self.ask_first(Write::TakeBoard) {
            self.take_board_now();
        }
    }

    fn take_board_now(&mut self) {
        let lines = match suitewin::take_board(&mut self.win) {
            Ok(taken) => taken.text.lines().map(str::to_owned).collect(),
            Err(why) => vec![why],
        };
        if self.win.changed.is_none() {
            self.suite_note = Some((Msg::SuiteMenuBoard, lines));
        }
        self.refresh_branches();
    }

    /// Checks the fit, cuts the openings or hands the box back, and shows the answer.
    fn suite_work(&mut self, work: BoardWork) {
        if !self.ask_first(Write::Board(work)) {
            self.board_work_now(work);
        }
    }

    fn board_work_now(&mut self, work: BoardWork) {
        let title = match work {
            BoardWork::CheckFit => Msg::SuiteMenuCheck,
            BoardWork::CutOpenings => Msg::SuiteMenuOpenings,
            BoardWork::HandBack => Msg::SuiteMenuHandBack,
        };
        let lines = match suitewin::board_work(&mut self.win, work) {
            Ok(done) => done.text.lines().map(str::to_owned).collect(),
            Err(why) => vec![why],
        };
        if self.win.changed.is_none() || work == BoardWork::CheckFit {
            self.suite_note = Some((title, lines));
        }
        self.refresh_branches();
    }

    /// Asks before a write that would remove a signature of the project of the suite. True when
    /// it is not to be done now: the question is open, or the project could not be looked at
    /// and the status line says why.
    fn ask_first(&mut self, write: Write) -> bool {
        match consent::question(&self.win, &write) {
            Ok(lines) if lines.is_empty() => false,
            Ok(lines) => {
                self.asked_mark = consent::mark(&self.win, &write);
                self.asking = Some((write, lines));
                true
            }
            Err(why) => {
                match suitewin::current_file(&self.win) {
                    Some(file) if suiteview::is_changed_refusal(&why) => {
                        self.win.refuse_changed(&file);
                    }
                    _ => self.win.status = Status::Error(CadError::SuiteFile(why)),
                }
                true
            }
        }
    }

    /// The person agreed: the write that was waiting is done. Nothing happens when nothing was
    /// asked.
    fn confirm_write(&mut self) {
        let Some((write, _)) = self.asking.take() else {
            return;
        };
        // the person may have taken long to answer: when another program saved the file
        // meanwhile, what is there now is asked about, or refused
        if let Some((file, mark)) = self.asked_mark.take() {
            if suiteview::check_unchanged(&file, &mark).is_err() && self.ask_first(write.clone()) {
                return;
            }
        }
        match write {
            Write::Save(path) => {
                if self.win.save_to(&path) {
                    self.recent_added.push(path.display().to_string());
                }
            }
            Write::SaveAs { target, overwrite } => {
                let before = self.win.path.clone();
                if suitewin::save_as(&mut self.win, &target, overwrite) {
                    self.sheet_follows(&before);
                    self.recent_added.push(target.display().to_string());
                }
            }
            Write::Import(foreign) => {
                self.suite_import(&foreign);
            }
            Write::Texts {
                language,
                title,
                description,
            } => self.write_texts_now(language, &title, &description),
            Write::TakeBoard => self.take_board_now(),
            Write::Board(work) => self.board_work_now(work),
        }
        self.refresh_branches();
    }

    /// The question before a write that would remove a signature. Escape, a click outside and
    /// Cancel write nothing, and no button has the keyboard, so Enter does not write either.
    fn consent_window(&mut self, ctx: &egui::Context) {
        let Some((_, asked)) = &self.asking else {
            return;
        };
        let lang = self.win.lang;
        let lines: Vec<String> = asked.iter().map(|w| w.text(lang.code())).collect();
        let (mut write, mut cancel) = (false, false);
        let answer = egui::Modal::new(egui::Id::unique("confirm_signature")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(
                egui::RichText::new(S::ConfirmTitle.tr(lang.code()))
                    .strong()
                    .color(warn_ink()),
            );
            ui.separator();
            for line in &lines {
                ui.colored_label(danger_ink(), line.as_str());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                write = ui.button(S::Write.tr(lang.code())).clicked();
                cancel = ui.button(Msg::Cancel.tr(lang)).clicked();
            });
        });
        if write {
            self.confirm_write();
        } else if cancel || answer.should_close() {
            self.asking = None;
        }
    }

    /// The question for the password of an encrypted branch of the file that is being opened. Escape, a click outside and Cancel open nothing; the
    /// password is typed in a field that shows dots, goes to the library once and is wiped here at once.
    fn unlock_window(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.win.pending_unlock else {
            return;
        };
        let lang = self.win.lang;
        let branch = pending.branches.first().cloned().unwrap_or_default();
        let name = pending
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let error = pending.error.clone();
        let (mut open, mut cancel) = (false, false);
        let answer = egui::Modal::new(egui::Id::unique("unlock_branch")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.label(egui::RichText::new(Msg::UnlockTitle.tr(lang)).strong());
            ui.separator();
            ui.label(fill(Msg::UnlockAsk.tr(lang), &[&branch, &name]));
            if let Some(why) = &error {
                ui.colored_label(danger_ink(), why.as_str());
            }
            ui.horizontal(|ui| {
                ui.label(Msg::UnlockPassword.tr(lang));
                let field =
                    ui.add(egui::TextEdit::singleline(&mut self.unlock_text).password(true));
                field.request_focus();
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    open = true;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                open |= ui.button(Msg::UnlockDo.tr(lang)).clicked();
                cancel = ui.button(Msg::Cancel.tr(lang)).clicked();
            });
        });
        if open {
            let text = std::mem::take(&mut self.unlock_text);
            if let Some(file) = suitewin::unlock_pending(&mut self.win, text) {
                self.recent_added.push(file.display().to_string());
                self.refresh_branches();
            }
        } else if cancel || answer.should_close() {
            self.unlock_text.zeroize();
            suitewin::cancel_unlock(&mut self.win);
        }
    }

    /// What is offered when a write was refused because another program saved the project: read it
    /// again, save under another name or close. Escape closes; nothing here writes the file.
    fn changed_window(&mut self, ctx: &egui::Context) {
        if self.win.changed.is_none() {
            return;
        }
        let lang = self.win.lang;
        let code = lang.code();
        let name = self
            .win
            .changed
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let line = fill(Msg::SuiteChanged.tr(lang), &[&name]);
        let (mut again, mut save_as, mut close) = (false, false, false);
        egui::Window::new(Msg::SuiteMenu.tr(lang))
            .id(egui::Id::unique("suite-changed"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.colored_label(danger_ink(), line.as_str());
                if self.win.dirty {
                    ui.colored_label(warn_ink(), Msg::Unsaved.tr(lang));
                }
                ui.horizontal_wrapped(|ui| {
                    again = ui.button(S::ReadAgain.tr(code)).clicked();
                    save_as = ui.button(S::MenuSaveAs.tr(code)).clicked();
                    close = ui.button(S::Close.tr(code)).clicked();
                });
            });
        close |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if again {
            self.read_changed_again();
        } else if save_as {
            self.win.changed = None;
            self.suite_dialog(SuiteAsk::SaveAs);
        } else if close {
            self.win.changed = None;
        }
    }

    /// Reads the project another program saved in the place of what the window holds.
    fn read_changed_again(&mut self) {
        suitewin::reopen(&mut self.win);
        self.refresh_branches();
    }

    /// Checks the sketch that is being drawn and shows what it found.
    fn check_sketch(&mut self) {
        let lang = self.win.lang;
        let lines = match sketchcheck::check(&self.sketch.sketch, &self.win.sketch_settings) {
            Ok(report) => report.lines(lang),
            Err(e) => vec![error_text(&e, lang)],
        };
        self.suite_note = Some((Msg::CheckMenu, lines));
    }

    /// Reads the branches of the suite file again.
    fn read_branches(&self) -> Result<Branches, String> {
        let lang = self.win.lang;
        let file = suitewin::current_file(&self.win)
            .ok_or_else(|| Msg::SuiteNeedFile.tr(lang).to_owned())?;
        let mut keys = self.win.ui.suite.trusted_keys.clone();
        keys.extend(self.chosen_keys.iter().cloned());
        suitewin::branches_with(&file, &keys).map_err(|e| error_text(&e, lang))
    }

    /// Reads the branches again when their window is open.
    fn refresh_branches(&mut self) {
        if self.branches.is_some() {
            self.branches = Some(self.read_branches());
        }
    }

    /// The window with the branches of the suite file, their state and the recent suite files.
    fn branches_window(&mut self, ctx: &egui::Context) {
        let Some(read) = &self.branches else {
            return;
        };
        let lang = self.win.lang;
        let editable = !self.win.read_only;
        let mut open = true;
        let mut again = false;
        let mut board = false;
        let mut trust = false;
        let mut pick: Option<PathBuf> = None;
        let mut original: Option<PathBuf> = None;
        egui::Window::new(Msg::SuiteBranchesTitle.tr(lang))
            .open(&mut open)
            .default_size([640.0, 360.0])
            .show(ctx, |ui| {
                match read {
                    Ok(found) => {
                        ui.label(found.file.display().to_string());
                        egui::Grid::new("suite-branches")
                            .striped(true)
                            .show(ui, |ui| {
                                for head in [
                                    Msg::SuiteColBranch,
                                    Msg::SuiteColApp,
                                    Msg::SuiteColFormat,
                                    Msg::SuiteColFiles,
                                    Msg::SuiteColState,
                                ] {
                                    ui.label(egui::RichText::new(head.tr(lang)).strong());
                                }
                                ui.end_row();
                                for line in &found.summary.branches {
                                    ui.label(line.id.as_str());
                                    ui.label(line.app.as_str());
                                    ui.label(line.format.as_str());
                                    ui.label(line.files.to_string());
                                    let colour = if line.stale.is_empty() {
                                        text_ink()
                                    } else {
                                        warn_ink()
                                    };
                                    let state = suitewin::state_text(line, lang);
                                    ui.colored_label(colour, state);
                                    ui.end_row();
                                }
                            });
                        let signature =
                            suitewin::signature_text(&found.summary.project_signature, lang);
                        if let Some(words) = signature {
                            ui.label(fill(Msg::SuiteProjectSignature.tr(lang), &[&words]));
                        }
                        if found.summary.any_wrong_signature() {
                            ui.colored_label(danger_ink(), Msg::SuiteSigInvalid.tr(lang));
                        }
                        for problem in &found.key_problems {
                            ui.colored_label(danger_ink(), problem.as_str());
                        }
                        if !found.summary.findings.is_empty() {
                            let count = found.summary.findings.len().to_string();
                            ui.colored_label(
                                danger_ink(),
                                fill(Msg::SuiteFindings.tr(lang), &[&count]),
                            );
                            for f in &found.summary.findings {
                                ui.label(format!("{} {}", f.code.code(), f.detail));
                            }
                        }
                        if let Some(report) = &found.original {
                            for text in suitewin::report_lines(report, lang) {
                                ui.label(text);
                            }
                            let shown = report
                                .original
                                .as_deref()
                                .is_some_and(crate::modelview::can_show);
                            if shown && ui.button(Msg::MvOriginal.tr(lang)).clicked() {
                                original = Some(found.file.clone());
                            }
                        }
                    }
                    Err(why) => {
                        ui.colored_label(danger_ink(), why.as_str());
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(Msg::SuiteRefresh.tr(lang)).clicked() {
                        again = true;
                    }
                    if ui.button(Msg::SuiteTrustKey.tr(lang)).clicked() {
                        trust = true;
                    }
                    let take = egui::Button::new(Msg::SuiteMenuBoard.tr(lang));
                    if ui.add_enabled(editable && read.is_ok(), take).clicked() {
                        board = true;
                    }
                });
                if !self.recent_suite.is_empty() {
                    ui.separator();
                    ui.label(Msg::SuiteRecent.tr(lang));
                    for p in &self.recent_suite {
                        if ui.selectable_label(false, p.as_str()).clicked() {
                            pick = Some(PathBuf::from(p));
                        }
                    }
                }
            });
        if !open {
            self.branches = None;
            return;
        }
        if let Some(file) = original {
            self.view_original(&file);
        }
        if let Some(path) = pick {
            self.leave(leave::Leave::File(path), ctx);
            again = true;
        }
        if trust {
            self.suite_dialog(SuiteAsk::Key);
        }
        if board {
            self.suite_board();
        } else if again {
            self.refresh_branches();
        }
    }

    /// The window that tells what an import or the board did.
    fn suite_note_window(&mut self, ctx: &egui::Context) {
        let Some((title, lines)) = &self.suite_note else {
            return;
        };
        let lang = self.win.lang;
        let mut open = true;
        egui::Window::new(title.tr(lang))
            .id(egui::Id::unique("suite-note"))
            .open(&mut open)
            .default_size([520.0, 240.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for line in lines {
                        ui.label(line.as_str());
                    }
                });
            });
        if !open {
            self.suite_note = None;
        }
    }

    /// Asks which library of parts to open.
    fn open_library_dialog(&mut self) {
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.folder(), &LIBRARY_EXTENSIONS),
            save: None,
            sketch: false,
            export: None,
            overwrite: false,
            library: true,
            dxf: false,
        });
    }

    /// Asks which DXF drawing to import; the file chosen goes to the import panel.
    fn open_dxf_dialog(&mut self) {
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.folder(), &DXF_EXTENSIONS),
            save: None,
            sketch: false,
            export: None,
            overwrite: false,
            library: false,
            dxf: true,
        });
    }

    /// Asks where to write the model in a format. The box to write over a file that exists
    /// starts as the settings say, and the name suggested follows the project.
    fn export_dialog(&mut self, format: Format) {
        self.win.export_format = format;
        self.win.export_fabrication = false;
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.folder(), &[format.extension()]),
            save: Some(self.win.export_name(format)),
            sketch: false,
            export: Some(format),
            overwrite: self.win.export_overwrite,
            library: false,
            dxf: false,
        });
    }

    fn save_dialog(&mut self) {
        let name = self
            .win
            .path
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("box.{}", PROJECT_EXTENSIONS[0]));
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.folder(), &PROJECT_EXTENSIONS),
            save: Some(name),
            sketch: false,
            export: None,
            overwrite: false,
            library: false,
            dxf: false,
        });
    }

    /// Saves to the file the project has, or asks for a name when it has none.
    fn save_or_ask(&mut self) {
        match self.win.path.clone() {
            None => self.save_dialog(),
            Some(path) => {
                if !self.ask_first(Write::Save(path)) {
                    self.win.save();
                }
            }
        }
    }

    fn panel_model_tree(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        let editable = !self.win.read_only;
        let has_step = self.win.selection.step().is_some();
        let mut remove = false;
        let mut break_now = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let can_remove = editable && has_step;
            let words = Msg::RemoveStep.tr(lang);
            remove = style::tool_button(ui, Icon::Delete, words, false, can_remove);
            if matches!(self.win.selection, Selection::Pattern(_)) {
                let words = Msg::PatternBreak.tr(lang);
                break_now = style::tool_button(ui, Icon::Break, words, false, editable);
            }
        });
        if break_now {
            self.win.break_pattern();
        }
        if remove {
            self.win.remove_step();
        }
        ui.separator();
        let mut picked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for group in self.win.tree() {
                style::section(ui, group.title.tr(lang));
                for item in group.items {
                    let (suffix, colour) = match item.mark {
                        Mark::Normal => ("", text_ink()),
                        Mark::Suppressed => ("  [off]", dim_ink()),
                        Mark::Failed => ("  [!]", danger_ink()),
                        Mark::AfterTip => ("  [-]", dim_ink()),
                    };
                    let text = egui::RichText::new(format!("{}{suffix}", item.label)).color(colour);
                    let selected = self.win.selection == item.selection;
                    if ui.selectable_label(selected, text).clicked() {
                        picked = Some(item.selection);
                    }
                }
            }
        });
        if let Some(selection) = picked {
            self.win.select(selection);
        }
    }

    fn panel_properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.properties_body(ui);
        });
    }

    /// The sheet of variables: one row for each, with the value or formula to type, what it
    /// calculates to and the parameters that use it, and a line to add another.
    fn sheet_body(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        let editable = !self.win.read_only;
        ui.label(egui::RichText::new(Msg::SheetHint.tr(lang)).color(dim_ink()));
        ui.add_space(6.0);
        let mut edited: Option<(String, String)> = None;
        let mut removed: Option<String> = None;
        let mut unfollowed: Option<String> = None;
        let links = self.win.link_rows();
        for row in self.win.sheet() {
            let used = self.win.used_by_text(&row);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(row.name.as_str())
                        .strong()
                        .color(title_colour(ui.visuals())),
                );
                ui.label(egui::RichText::new(format!("= {}", row.text)).color(text_ink()));
                if row.kind != VarKind::Length {
                    ui.label(
                        egui::RichText::new(format!("({})", var_kind_msg(row.kind).tr(lang)))
                            .color(dim_ink()),
                    );
                }
            });
            ui.label(
                egui::RichText::new(format!("{}: {used}", Msg::VariableUsedBy.tr(lang)))
                    .color(dim_ink()),
            );
            let link = links.iter().find(|l| l.variable == row.name);
            if let Some(link) = link {
                let words = fill(Msg::FollowRow.tr(lang), &[&link.constraint, &link.sketch]);
                ui.label(egui::RichText::new(words).color(dim_ink()));
                if let Some(why) = &link.broken {
                    ui.colored_label(danger_ink(), fill(Msg::FollowBroken.tr(lang), &[why]));
                }
                let stop = egui::Button::new(Msg::FollowStopButton.tr(lang));
                if ui.add_enabled(editable, stop).clicked() {
                    unfollowed = Some(row.name.clone());
                }
            }
            let free = editable && link.is_none();
            let mut text = self
                .var_edits
                .remove(&row.name)
                .unwrap_or_else(|| row.text.clone());
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut text).desired_width(150.0);
                let response = ui.add_enabled(free, edit);
                if response.lost_focus() && text != row.text {
                    edited = Some((row.name.clone(), text.clone()));
                }
                if !response.has_focus() {
                    text.clone_from(&row.text);
                }
                if ui
                    .add_enabled(editable, egui::Button::new(Msg::RemoveVariable.tr(lang)))
                    .clicked()
                {
                    removed = Some(row.name.clone());
                }
            });
            self.var_edits.insert(row.name.clone(), text);
        }
        if let Some((name, text)) = edited {
            self.win.set_variable(&name, &text);
        }
        if let Some(name) = removed {
            self.win.remove_variable(&name);
            self.var_edits.remove(&name);
        }
        if let Some(name) = unfollowed {
            self.win.stop_following(&name);
            self.var_edits.remove(&name);
        }
        ui.separator();
        ui.label(egui::RichText::new(Msg::AddVariable.tr(lang)).color(dim_ink()));
        let mut add = false;
        ui.horizontal(|ui| {
            let name = egui::TextEdit::singleline(&mut self.new_name)
                .hint_text(Msg::VariableName.tr(lang))
                .desired_width(90.0);
            ui.add_enabled(editable, name);
            let value = egui::TextEdit::singleline(&mut self.new_value)
                .hint_text(Msg::VariableValue.tr(lang))
                .desired_width(120.0);
            ui.add_enabled(editable, value);
        });
        // the kind and the button go on their own row: one row with the two boxes is wider than a narrow panel
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("new-variable-kind")
                .selected_text(var_kind_msg(self.new_kind).tr(lang))
                .show_ui(ui, |ui| {
                    for kind in [VarKind::Length, VarKind::Number, VarKind::Angle] {
                        ui.selectable_value(&mut self.new_kind, kind, var_kind_msg(kind).tr(lang));
                    }
                });
            let ready = editable && !self.new_name.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(Msg::AddVariable.tr(lang)))
                .clicked()
            {
                add = true;
            }
        });
        if add {
            self.win
                .add_variable_kind(&self.new_name, &self.new_value, self.new_kind);
            if !self.win.status.is_problem() {
                self.new_name.clear();
                self.new_value.clear();
            }
        }
        // the variable named above can follow a reference dimension of a sketch
        let sketches = self.win.sketch_names();
        if sketches.is_empty() {
            return;
        }
        ui.separator();
        ui.label(egui::RichText::new(Msg::FollowHeading.tr(lang)).color(dim_ink()));
        let mut follow = false;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("follow-sketch")
                .selected_text(if self.follow_sketch.is_empty() {
                    Msg::FollowSketchField.tr(lang)
                } else {
                    self.follow_sketch.as_str()
                })
                .show_ui(ui, |ui| {
                    for name in &sketches {
                        ui.selectable_value(&mut self.follow_sketch, name.clone(), name);
                    }
                });
            let constraint = egui::TextEdit::singleline(&mut self.follow_constraint)
                .hint_text(Msg::FollowConstraintField.tr(lang))
                .desired_width(110.0);
            ui.add_enabled(editable, constraint);
            let ready = editable
                && !self.new_name.trim().is_empty()
                && !self.follow_sketch.is_empty()
                && !self.follow_constraint.trim().is_empty();
            let button = egui::Button::new(Msg::FollowButton.tr(lang));
            follow = ui.add_enabled(ready, button).clicked();
        });
        if follow
            && self.win.follow_dimension(
                &self.new_name,
                &self.follow_sketch,
                &self.follow_constraint,
            )
        {
            self.var_edits.remove(self.new_name.trim());
            self.new_name.clear();
            self.follow_constraint.clear();
        }
    }

    fn properties_body(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        if self.win.selection == Selection::Sheet {
            self.sheet_body(ui);
            return;
        }
        if self.win.fields.is_empty() && self.win.selection.step().is_none() {
            ui.label(egui::RichText::new(Msg::NothingSelected.tr(lang)).color(dim_ink()));
            return;
        }
        let hint = match self.win.selection {
            Selection::Body => Some(Msg::EditHint),
            Selection::Screw(_) => Some(Msg::DerivedNote),
            Selection::Fit if self.win.info.fit_from_board => Some(Msg::FromBoard),
            _ => None,
        };
        if let Some(hint) = hint {
            ui.label(egui::RichText::new(hint.tr(lang)).color(dim_ink()));
            ui.add_space(6.0);
        }
        egui::Grid::new("properties")
            .num_columns(2)
            .spacing(egui::vec2(10.0, 6.0))
            .max_col_width((ui.available_width() * 0.55).max(110.0))
            .show(ui, |ui| {
                for i in 0..self.win.fields.len() {
                    let field = self.win.fields[i].clone();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(field.label.tr(lang)).color(dim_ink()),
                        )
                        .wrap(),
                    );
                    ui.vertical(|ui| match &field.input {
                        Input::Text => {
                            let mut text = field.text.clone();
                            let edit =
                                egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY);
                            let response = ui.add_enabled(field.editable, edit);
                            if response.changed() {
                                self.win.type_in(i, text);
                            }
                            if response.lost_focus() {
                                self.win.commit(i);
                            }
                            if !field.note.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("= {}", field.note))
                                        .color(dim_ink()),
                                );
                            }
                        }
                        Input::Choice(choices) => {
                            let current = choices
                                .iter()
                                .find(|(value, _)| *value == field.text)
                                .map_or("", |(_, msg)| msg.tr(lang));
                            let mut picked: Option<&'static str> = None;
                            ui.add_enabled_ui(field.editable, |ui| {
                                egui::ComboBox::from_id_salt(("choice", i))
                                    .selected_text(current)
                                    .show_ui(ui, |ui| {
                                        for (value, msg) in choices {
                                            let chosen = *value == field.text;
                                            if ui.selectable_label(chosen, msg.tr(lang)).clicked() {
                                                picked = Some(*value);
                                            }
                                        }
                                    });
                            });
                            if let Some(value) = picked {
                                self.win.choose(i, value);
                            }
                        }
                    });
                    ui.end_row();
                }
            });
        self.step_state(ui);
    }

    /// The state of the selected step and the switch that suppresses it.
    fn step_state(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        let Some(state) = self.win.selected_state().cloned() else {
            return;
        };
        ui.separator();
        let (word, colour) = match &state {
            StepState::Valid => (Msg::StateValid, ok_ink()),
            StepState::Suppressed => (Msg::StateSuppressed, dim_ink()),
            StepState::Failed(_) => (Msg::StateFailed, danger_ink()),
            StepState::AfterTip => (Msg::StateAfterTip, dim_ink()),
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(Msg::StateLabel.tr(lang)).color(dim_ink()));
            ui.label(egui::RichText::new(word.tr(lang)).color(colour));
        });
        if let StepState::Failed(error) = &state {
            ui.colored_label(danger_ink(), error_text(error, lang));
        }
        let mut suppressed = self.win.selected_suppressed();
        let editable = !self.win.read_only;
        let changed = ui
            .add_enabled_ui(editable, |ui| {
                controls::toggle(ui, &mut suppressed, Msg::SuppressStep.tr(lang)).changed()
            })
            .inner;
        if changed {
            self.win.toggle_suppressed();
        }
    }

    fn panel_console_model(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        if self.win.status.is_problem() {
            ui.label(egui::RichText::new(self.win.status.text(lang)).color(danger_ink()));
        }
        // each sentence on its own line, so that a narrow panel wraps it instead of cutting it
        egui::ScrollArea::vertical()
            .id_salt("console_model")
            .show(ui, |ui| {
                ui.label(egui::RichText::new(self.win.measures_text()).color(text_ink()));
                let fit = &self.win.info.fit;
                let colour = if fit.fits {
                    ok_ink()
                } else if fit.fits_turned {
                    warn_ink()
                } else {
                    danger_ink()
                };
                ui.label(egui::RichText::new(self.win.fit_text()).color(colour));
                if let Some(failed) = self.win.failed_text() {
                    ui.label(egui::RichText::new(failed).color(danger_ink()));
                }
            });
    }

    /// The tools of the views: the two measurements, the grid a dragged hole or post snaps to,
    /// and the readings kept.
    fn panel_tasks(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(Msg::MeasureTitle.tr(lang))
                    .strong()
                    .color(title_colour(ui.visuals())),
            );
            for (tool, msg) in [
                (MeasureTool::Distance, Msg::MeasureDistanceTool),
                (MeasureTool::Angle, Msg::MeasureAngleTool),
            ] {
                let on = self.win.measure_tool == tool;
                if ui.selectable_label(on, msg.tr(lang)).clicked() {
                    self.win
                        .set_measure_tool(if on { MeasureTool::Off } else { tool });
                }
            }
            if ui.button(Msg::MeasureClear.tr(lang)).clicked() {
                self.win.clear_measurements();
            }
        });
        // on their own rows: a switch at the end of a row that wraps does not go to the next one, and its words fell outside the panel
        controls::toggle(ui, &mut self.win.snap_to_grid, Msg::GridSnap.tr(lang));
        let hint = if self.win.measure_tool == MeasureTool::Off {
            Msg::DragHint
        } else {
            Msg::MeasureHint
        };
        ui.label(egui::RichText::new(hint.tr(lang)).color(dim_ink()));
        let rows: Vec<String> = self
            .win
            .measurements()
            .iter()
            .map(|m| self.win.reading_text(m))
            .collect();
        let mut removed = None;
        egui::ScrollArea::vertical()
            .max_height(84.0)
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(egui::RichText::new(Msg::NoMeasurements.tr(lang)).color(dim_ink()));
                }
                for (i, row) in rows.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button(Msg::DeleteSelection.tr(lang)).clicked() {
                            removed = Some(i);
                        }
                        ui.label(egui::RichText::new(row.as_str()).color(MEASURE));
                    });
                }
            });
        if let Some(i) = removed {
            self.win.remove_measurement(i);
        }
    }

    fn panel_view3d(&mut self, ui: &mut egui::Ui) {
        self.drew_view3d = true;
        let total = ui.available_size();
        let gap = 6.0;
        let first = ((total.x - gap) * 0.62).max(120.0);
        let second = (total.x - gap - first).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            self.pane(ui, ViewKind::Iso, Vec2::new(first, total.y));
            self.pane(ui, ViewKind::Plan, Vec2::new(second, total.y));
        });
    }

    fn pane(&mut self, ui: &mut egui::Ui, view: ViewKind, size: Vec2) {
        let lang = self.win.lang;
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, BACKGROUND);
        let pane = (f64::from(rect.width()), f64::from(rect.height()));
        let local = |p: Pos2| (f64::from(p.x - rect.min.x), f64::from(p.y - rect.min.y));
        // a press on a hole or a post drags it; anywhere else the drag turns or moves the view
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p) = response.interact_pointer_pos() {
                self.win.drag_begin(view, pane, local(p));
            }
        }
        if self.win.dragging() {
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(p) = response.interact_pointer_pos() {
                    self.win.drag_move(pane, local(p));
                }
            }
            if response.drag_stopped() {
                self.win.drag_end();
            }
        } else if response.drag_stopped() {
            self.ignore_drag = false;
        } else if response.dragged() && !self.ignore_drag {
            let d = response.drag_delta();
            match view {
                ViewKind::Iso => self.win.rotate_3d(f64::from(d.x), f64::from(d.y)),
                ViewKind::Plan => self
                    .win
                    .control_mut(ViewKind::Plan)
                    .pan_by(f64::from(d.x), f64::from(d.y)),
            }
        }
        if response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                self.win.measure_click(view, pane, local(p));
            }
        }
        if response.double_clicked() {
            self.win.control_mut(view).reset();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.win.wheel(view, f64::from(scroll));
            }
        }
        let painter = painter.with_clip_rect(rect);
        let mut lines = self
            .win
            .lines(view, (f64::from(rect.width()), f64::from(rect.height())));
        lines.sort_by_key(|l| rank(l.kind));
        let board = if self.win.info.fit.fits {
            OK
        } else if self.win.info.fit.fits_turned {
            ACCENT
        } else {
            DANGER
        };
        for line in &lines {
            let (colour, width) = style_of(line, board);
            let at = |p: (f64, f64)| Pos2::new(rect.min.x + p.0 as f32, rect.min.y + p.1 as f32);
            painter.line_segment([at(line.a), at(line.b)], Stroke::new(width, colour));
        }
        let (title, hint) = match view {
            ViewKind::Iso => (Msg::View3d, Msg::ViewHint3d),
            ViewKind::Plan => (Msg::ViewPlan, Msg::ViewHintPlan),
        };
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.min.y + 10.0),
            egui::Align2::LEFT_TOP,
            title.tr(lang),
            egui::FontId::proportional(14.0),
            canvas_title_colour(),
        );
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.max.y - 10.0),
            egui::Align2::LEFT_BOTTOM,
            hint.tr(lang),
            egui::FontId::proportional(12.0),
            DIM,
        );
        if view == ViewKind::Iso {
            let mut y = rect.min.y + 34.0;
            for (colour, msg) in [
                (OUTER, Msg::GroupBox),
                (HOLE, Msg::GroupHoles),
                (POST, Msg::GroupPosts),
                (SCREW, Msg::GroupScrews),
                (board, Msg::LegendBoard),
            ] {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(rect.min.x + 12.0, y), Vec2::new(12.0, 12.0)),
                    2.0,
                    colour,
                );
                painter.text(
                    Pos2::new(rect.min.x + 30.0, y + 6.0),
                    egui::Align2::LEFT_CENTER,
                    msg.tr(lang),
                    egui::FontId::proportional(12.0),
                    TEXT,
                );
                y += 18.0;
            }
        }
    }

    /// The window with the text of the fit report, which can be selected and copied, or put in a
    /// file from the same window.
    fn report_window(&mut self, ctx: &egui::Context) {
        if !self.report_open {
            return;
        }
        let lang = self.win.lang;
        let text = self.win.report_text();
        let mut open = true;
        let mut copy = false;
        let mut write = false;
        egui::Window::new(Msg::ReportTitle.tr(lang))
            .open(&mut open)
            .default_size([620.0, 320.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(Msg::ReportCopy.tr(lang)).clicked() {
                        copy = true;
                    }
                    if ui.button(Msg::ExportReport.tr(lang)).clicked() {
                        write = true;
                    }
                });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // a text that is shown and can be selected but not changed
                    let mut shown: &str = text.as_str();
                    ui.add(
                        egui::TextEdit::multiline(&mut shown)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
        if copy {
            ctx.copy_text(text);
            self.win.report_copied();
        } else if write {
            self.export_dialog(Format::Report);
        }
        self.report_open = open;
    }

    /// The window of the open panel of the Reports menu: its choices and its report as text that
    /// can be selected and copied, in the language of the window. The panel of the drawing of a
    /// sketch writes a file next to the project instead (never over one that exists unless its box
    /// is ticked).
    fn panel_window(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.panels.open else {
            return;
        };
        let lang = self.win.lang;
        let names = self.win.sketch_names();
        let materials: Vec<String> = self.win.settings.materials.keys().cloned().collect();
        if self.panels.sketch >= names.len() {
            self.panels.sketch = 0;
        }
        let mut open = true;
        let mut copy = false;
        let mut write = false;
        let mut choose = false;
        let mut import = false;
        let mut look = false;
        let mut add_mate = false;
        let mut add_pattern = false;
        let mut write_all = false;
        let mut undo_now = false;
        let mut redo_now = false;
        let mut goto_now = false;
        let mut units_apply = false;
        let mut units_follow = false;
        let mut server_save = false;
        let mut server_open = false;
        let mut server_list = false;
        let mut server_check = false;
        let mut server_report = false;
        let mut title_apply = false;
        let mut compare_file = false;
        let mut compare_server = false;
        let choices: Vec<String> = self
            .win
            .mate_choices()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        let part_choices: Vec<String> = self
            .win
            .part_pattern_choices()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        let mut text = String::new();
        let title = panel.title().tr(lang).trim_end_matches("...");
        egui::Window::new(title)
            .open(&mut open)
            .default_size([620.0, 320.0])
            .show(ctx, |ui| {
                match panel {
                    Panel::Holes => {
                        ui.checkbox(&mut self.panels.holes_tools, Msg::PanelHolesTools.tr(lang));
                    }
                    Panel::Placements => {
                        ui.checkbox(&mut self.panels.explode, Msg::PanelExplode.tr(lang));
                        if self.panels.explode {
                            ui.horizontal(|ui| {
                                ui.label(Msg::PanelExplodePercent.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.panels.explode_text)
                                        .desired_width(60.0),
                                );
                            });
                        }
                    }
                    Panel::Bom => {
                        ui.checkbox(
                            &mut self.panels.bom_by_assembly,
                            Msg::PanelBomByAssembly.tr(lang),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(
                                &mut self.panels.bom_group,
                                None,
                                Msg::BomGroupNone.tr(lang),
                            );
                            ui.selectable_value(
                                &mut self.panels.bom_group,
                                Some(crate::bom::GroupBy::Material),
                                Msg::BomByMaterial.tr(lang),
                            );
                            ui.selectable_value(
                                &mut self.panels.bom_group,
                                Some(crate::bom::GroupBy::Kind),
                                Msg::BomByKind.tr(lang),
                            );
                            ui.selectable_value(
                                &mut self.panels.bom_group,
                                Some(crate::bom::GroupBy::Name),
                                Msg::BomByName.tr(lang),
                            );
                        });
                    }
                    Panel::History => {
                        ui.horizontal(|ui| {
                            let undo = egui::Button::new(Msg::Undo.tr(lang));
                            if ui.add_enabled(self.win.can_undo(), undo).clicked() {
                                undo_now = true;
                            }
                            let redo = egui::Button::new(Msg::Redo.tr(lang));
                            if ui.add_enabled(self.win.can_redo(), redo).clicked() {
                                redo_now = true;
                            }
                            ui.label(Msg::HistoryGoto.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.history_goto)
                                    .desired_width(50.0),
                            );
                            if ui.button(Msg::HistoryGo.tr(lang)).clicked() {
                                goto_now = true;
                            }
                        });
                    }
                    Panel::Mates if choices.len() >= 2 => {
                        let draft = &mut self.panels.mate;
                        if draft.fixed >= choices.len() {
                            draft.fixed = 0;
                        }
                        if draft.placed >= choices.len() {
                            draft.placed = 1;
                        }
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldMateA.tr(lang));
                            egui::ComboBox::from_id_salt("panel-mate-fixed")
                                .selected_text(choices[draft.fixed].clone())
                                .show_ui(ui, |ui| {
                                    for (i, n) in choices.iter().enumerate() {
                                        ui.selectable_value(&mut draft.fixed, i, n.as_str());
                                    }
                                });
                            ui.label(Msg::FieldMateB.tr(lang));
                            egui::ComboBox::from_id_salt("panel-mate-placed")
                                .selected_text(choices[draft.placed].clone())
                                .show_ui(ui, |ui| {
                                    for (i, n) in choices.iter().enumerate() {
                                        ui.selectable_value(&mut draft.placed, i, n.as_str());
                                    }
                                });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(Msg::FieldMateKind.tr(lang));
                            for (word, msg) in [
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
                            ] {
                                ui.selectable_value(
                                    &mut draft.kind,
                                    word.to_string(),
                                    msg.tr(lang),
                                );
                            }
                        });
                        let kind = draft.kind.clone();
                        if kind == "gap" || kind == "overlap" || kind == "tangent" {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(Msg::FieldMateDirection.tr(lang));
                                for a in catalog::Axis::ALL {
                                    ui.selectable_value(
                                        &mut draft.direction,
                                        a.name().to_string(),
                                        a.name(),
                                    );
                                }
                            });
                        }
                        if [
                            "align",
                            "offset",
                            "symmetric",
                            "inset",
                            "proportion",
                            "angle",
                        ]
                        .contains(&kind.as_str())
                        {
                            ui.horizontal(|ui| {
                                ui.label(Msg::FieldMateAxis.tr(lang));
                                for name in ["x", "y", "z"] {
                                    ui.selectable_value(&mut draft.axis, name.to_string(), name);
                                }
                            });
                        }
                        if kind == "align" || kind == "inset" {
                            ui.horizontal(|ui| {
                                ui.label(Msg::FieldMateEdge.tr(lang));
                                for (word, msg) in [
                                    ("min", Msg::MateEdgeMin),
                                    ("max", Msg::MateEdgeMax),
                                    ("center", Msg::MateEdgeCenter),
                                ] {
                                    ui.selectable_value(
                                        &mut draft.edge,
                                        word.to_string(),
                                        msg.tr(lang),
                                    );
                                }
                            });
                        }
                        if ["gap", "offset", "inset", "overlap"].contains(&kind.as_str()) {
                            ui.horizontal(|ui| {
                                ui.label(if kind != "offset" {
                                    Msg::FieldMateDistance.tr(lang)
                                } else {
                                    Msg::FieldMateOffset.tr(lang)
                                });
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.distance)
                                        .desired_width(80.0),
                                );
                            });
                        }
                        if kind == "symmetric" {
                            ui.horizontal(|ui| {
                                ui.label(Msg::FieldMatePlane.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.plane)
                                        .desired_width(80.0),
                                );
                            });
                        }
                        if kind == "proportion" {
                            ui.horizontal(|ui| {
                                ui.label(Msg::FieldMateProportion.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.proportion)
                                        .desired_width(80.0),
                                );
                            });
                        }
                        if kind == "turn" || kind == "angle" {
                            ui.horizontal(|ui| {
                                ui.label(Msg::FieldMateTurn.tr(lang));
                                for degrees in ["0", "90", "180", "270"] {
                                    ui.selectable_value(
                                        &mut draft.turn,
                                        degrees.to_string(),
                                        degrees,
                                    );
                                }
                            });
                        }
                        if ui.button(Msg::MatesAddDo.tr(lang)).clicked() {
                            add_mate = true;
                        }
                    }
                    Panel::PartPattern if !part_choices.is_empty() => {
                        let draft = &mut self.panels.part_pattern;
                        if draft.part >= part_choices.len() {
                            draft.part = 0;
                        }
                        ui.horizontal(|ui| {
                            ui.label(Msg::PartPatPart.tr(lang));
                            egui::ComboBox::from_id_salt("panel-pattern-part")
                                .selected_text(part_choices[draft.part].clone())
                                .show_ui(ui, |ui| {
                                    for (i, n) in part_choices.iter().enumerate() {
                                        ui.selectable_value(&mut draft.part, i, n.as_str());
                                    }
                                });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(Msg::PartPatKind.tr(lang));
                            for (word, msg) in [
                                ("linear", Msg::PartPatLinear),
                                ("grid", Msg::PartPatGrid),
                                ("circular", Msg::PartPatCircular),
                            ] {
                                ui.selectable_value(
                                    &mut draft.kind,
                                    word.to_string(),
                                    msg.tr(lang),
                                );
                            }
                        });
                        let kind = draft.kind.clone();
                        ui.horizontal(|ui| {
                            ui.label(Msg::PartPatCount.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.count).desired_width(60.0),
                            );
                            if kind == "grid" {
                                ui.label(Msg::PartPatRows.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.rows).desired_width(60.0),
                                );
                            }
                        });
                        if kind == "circular" {
                            ui.horizontal(|ui| {
                                ui.label(Msg::PartPatCenter.tr(lang));
                                for value in draft.center.iter_mut() {
                                    ui.add(egui::TextEdit::singleline(value).desired_width(60.0));
                                }
                                ui.label(Msg::PartPatAngle.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.angle)
                                        .desired_width(60.0),
                                );
                            });
                        } else {
                            let used = if kind == "grid" { 2 } else { 3 };
                            ui.horizontal(|ui| {
                                ui.label(Msg::PartPatStep.tr(lang));
                                for value in draft.step.iter_mut().take(used) {
                                    ui.add(egui::TextEdit::singleline(value).desired_width(60.0));
                                }
                            });
                        }
                        let side = self.win.ui.panels.pattern_preview_size as f64;
                        let lines = self.win.part_pattern_lines(&self.panels.part_pattern, side);
                        if !lines.is_empty() {
                            let (response, painter) = ui.allocate_painter(
                                Vec2::new(side as f32, side as f32),
                                egui::Sense::hover(),
                            );
                            let rect = response.rect;
                            painter.rect_filled(rect, 0.0, BACKGROUND);
                            for l in &lines {
                                let at = |p: (f64, f64)| {
                                    Pos2::new(rect.min.x + p.0 as f32, rect.min.y + p.1 as f32)
                                };
                                let colour = if l.hole { ACCENT } else { OK };
                                painter.line_segment([at(l.a), at(l.b)], Stroke::new(1.5, colour));
                            }
                        }
                        if ui.button(Msg::PartPatAddDo.tr(lang)).clicked() {
                            add_pattern = true;
                        }
                    }
                    Panel::Revolve if !names.is_empty() => {
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldSketch.tr(lang));
                            egui::ComboBox::from_id_salt("panel-revolve-sketch")
                                .selected_text(names[self.panels.sketch].clone())
                                .show_ui(ui, |ui| {
                                    for (i, n) in names.iter().enumerate() {
                                        ui.selectable_value(&mut self.panels.sketch, i, n.as_str());
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelAxis.tr(lang));
                            ui.selectable_value(
                                &mut self.panels.revolve_axis,
                                crate::revolve::Axis::X,
                                "x",
                            );
                            ui.selectable_value(
                                &mut self.panels.revolve_axis,
                                crate::revolve::Axis::Y,
                                "y",
                            );
                            ui.label(Msg::PanelAngle.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.revolve_angle)
                                    .desired_width(60.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelMaterial.tr(lang));
                            let shown = if self.panels.revolve_material.is_empty() {
                                Msg::PanelNoMaterial.tr(lang).to_string()
                            } else {
                                self.panels.revolve_material.clone()
                            };
                            egui::ComboBox::from_id_salt("panel-revolve-material")
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.panels.revolve_material,
                                        String::new(),
                                        Msg::PanelNoMaterial.tr(lang),
                                    );
                                    for m in &materials {
                                        ui.selectable_value(
                                            &mut self.panels.revolve_material,
                                            m.clone(),
                                            m.as_str(),
                                        );
                                    }
                                });
                        });
                    }
                    Panel::ImportDxf => {
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelImportFile.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.import_file)
                                    .desired_width(320.0),
                            );
                            if ui.button(Msg::PanelImportChoose.tr(lang)).clicked() {
                                choose = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelImportName.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.import_name)
                                    .desired_width(160.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelImportFace.tr(lang));
                            egui::ComboBox::from_id_salt("panel-import-face")
                                .selected_text(face_msg(self.panels.import_face).tr(lang))
                                .show_ui(ui, |ui| {
                                    for face in Face::ALL {
                                        ui.selectable_value(
                                            &mut self.panels.import_face,
                                            face,
                                            face_msg(face).tr(lang),
                                        );
                                    }
                                });
                            ui.label(Msg::PanelImportUnit.tr(lang));
                            for unit in crate::dxf_import::UNITS {
                                ui.selectable_value(
                                    &mut self.panels.import_unit,
                                    unit.to_string(),
                                    unit,
                                );
                            }
                            ui.selectable_value(
                                &mut self.panels.import_unit,
                                "auto".to_string(),
                                "auto",
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelImportLayers.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.import_layers)
                                    .desired_width(200.0),
                            );
                        });
                        if self.panels.import_file.trim().is_empty() {
                            ui.label(
                                egui::RichText::new(Msg::PanelImportNone.tr(lang)).color(dim_ink()),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                if ui.button(Msg::PanelImportPreview.tr(lang)).clicked() {
                                    look = true;
                                }
                                if ui.button(Msg::PanelImportDo.tr(lang)).clicked() {
                                    import = true;
                                }
                            });
                        }
                        if !self.panels.import_look.is_empty() {
                            ui.label(
                                egui::RichText::new(self.panels.import_look.as_str())
                                    .color(dim_ink()),
                            );
                        }
                        if !self.panels.import_lines.is_empty() {
                            let side = self.win.ui.panels.import_preview_size as f32;
                            let (response, painter) =
                                ui.allocate_painter(Vec2::new(side, side), egui::Sense::hover());
                            let rect = response.rect;
                            painter.rect_filled(rect, 0.0, BACKGROUND);
                            for l in &self.panels.import_lines {
                                let at = |p: (f64, f64)| {
                                    Pos2::new(rect.min.x + p.0 as f32, rect.min.y + p.1 as f32)
                                };
                                let colour = if l.hole { ACCENT } else { OK };
                                painter.line_segment([at(l.a), at(l.b)], Stroke::new(1.5, colour));
                            }
                        }
                    }
                    Panel::Section => {
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelSectionAxis.tr(lang));
                            for (axis, name) in [(Dim::X, "x"), (Dim::Y, "y"), (Dim::Z, "z")] {
                                ui.selectable_value(&mut self.panels.section_axis, axis, name);
                            }
                            ui.label(Msg::PanelSectionAt.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.section_at)
                                    .desired_width(80.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelSectionMore.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.section_extra)
                                    .desired_width(200.0),
                            );
                        });
                        let pictures = self.win.section_pictures(
                            self.panels.section_axis,
                            &self.panels.section_at,
                            &self.panels.section_extra,
                        );
                        let side = self.win.ui.panels.section_preview_size as f32;
                        if !pictures.is_empty() {
                            ui.label(
                                egui::RichText::new(Msg::PanelSectionPictures.tr(lang))
                                    .color(dim_ink()),
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (title, lines) in &pictures {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(title.as_str()).color(dim_ink()));
                                    let (response, painter) = ui.allocate_painter(
                                        Vec2::new(side, side),
                                        egui::Sense::hover(),
                                    );
                                    let rect = response.rect;
                                    painter.rect_filled(rect, 0.0, BACKGROUND);
                                    for l in lines {
                                        let at = |p: (f64, f64)| {
                                            Pos2::new(
                                                rect.min.x + p.0 as f32,
                                                rect.min.y + p.1 as f32,
                                            )
                                        };
                                        let colour = if l.hole { ACCENT } else { OK };
                                        painter.line_segment(
                                            [at(l.a), at(l.b)],
                                            Stroke::new(1.5, colour),
                                        );
                                    }
                                });
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::PanelFormat.tr(lang));
                            ui.selectable_value(&mut self.panels.format, SketchFormat::Dxf, "DXF");
                            ui.selectable_value(&mut self.panels.format, SketchFormat::Svg, "SVG");
                        });
                        let suggested = self.win.section_file_name(
                            self.panels.section_axis,
                            &self.panels.section_at,
                            self.panels.format,
                        );
                        ui.horizontal(|ui| {
                            ui.label(Msg::FileName.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.file)
                                    .hint_text(suggested.as_str())
                                    .desired_width(260.0),
                            );
                        });
                        ui.checkbox(&mut self.panels.overwrite, Msg::ExportOverwrite.tr(lang));
                        ui.horizontal(|ui| {
                            if ui.button(Msg::PanelWrite.tr(lang)).clicked() {
                                write = true;
                            }
                            if ui.button(Msg::PanelSectionWriteAll.tr(lang)).clicked() {
                                write_all = true;
                            }
                        });
                    }
                    Panel::Units => {
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldUnitsUnit.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.units_unit)
                                    .desired_width(60.0),
                            );
                            ui.label(Msg::FieldUnitsDecimals.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.units_decimals)
                                    .desired_width(40.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button(Msg::UnitsApplyDo.tr(lang)).clicked() {
                                units_apply = true;
                            }
                            if ui.button(Msg::UnitsFollowDo.tr(lang)).clicked() {
                                units_follow = true;
                            }
                        });
                    }
                    Panel::TitleBlock => {
                        ui.checkbox(&mut self.panels.title_enabled, Msg::TitleBlockUse.tr(lang));
                        for (msg, value) in [
                            Msg::TbOrganisation,
                            Msg::TbTitle,
                            Msg::TbNumber,
                            Msg::TbRevision,
                            Msg::TbAuthor,
                        ]
                        .into_iter()
                        .zip(self.panels.title_fields.iter_mut())
                        {
                            ui.horizontal(|ui| {
                                ui.label(msg.tr(lang));
                                ui.add(egui::TextEdit::singleline(value).desired_width(300.0));
                            });
                        }
                        if ui.button(Msg::TitleBlockApplyDo.tr(lang)).clicked() {
                            title_apply = true;
                        }
                    }
                    Panel::Compare => {
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldCompareFile.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.compare_file)
                                    .desired_width(300.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button(Msg::CompareFileDo.tr(lang)).clicked() {
                                compare_file = true;
                            }
                            if ui
                                .add_enabled(
                                    self.server_wait.is_none(),
                                    egui::Button::new(Msg::CompareServerDo.tr(lang)),
                                )
                                .clicked()
                            {
                                compare_server = true;
                            }
                        });
                    }
                    Panel::Server => {
                        // one call at a time: nothing is ordered while one is waited for
                        if self.server_wait.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(Msg::ServerWaiting.tr(lang));
                            });
                            ui.disable();
                        }
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldServerName.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.server_name)
                                    .desired_width(200.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldServerComment.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.server_comment)
                                    .desired_width(300.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button(Msg::ServerSaveDo.tr(lang)).clicked() {
                                server_save = true;
                            }
                            if ui.button(Msg::ServerOpenDo.tr(lang)).clicked() {
                                server_open = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldServerQuery.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.server_query)
                                    .desired_width(160.0),
                            );
                            if ui.button(Msg::ServerListDo.tr(lang)).clicked() {
                                server_list = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button(Msg::ServerCheckDo.tr(lang)).clicked() {
                                server_check = true;
                            }
                            if ui.button(Msg::ServerReportDo.tr(lang)).clicked() {
                                server_report = true;
                            }
                        });
                        if !self.panels.server_list.is_empty() {
                            let mut shown: &str = self.panels.server_list.as_str();
                            ui.add(
                                egui::TextEdit::multiline(&mut shown)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                        // the panel of the settings of the server that every program of the suite shows
                        ui.separator();
                        let pane = self.link.get_or_insert_with(|| {
                            crate::linkpane::LinkPane::new(&self.win.settings.server)
                        });
                        pane.refresh();
                        if let Some(action) = eh3d_view::server_gui::show(
                            ui,
                            &mut pane.panel,
                            crate::linkpane::view_lang(lang),
                        ) {
                            pane.handle(action, &mut self.win.settings.server);
                        }
                    }
                    _ => {}
                }
                if panel == Panel::SketchExport {
                    if names.is_empty() {
                        ui.label(egui::RichText::new(Msg::PanelNoSketch.tr(lang)).color(dim_ink()));
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(Msg::FieldSketch.tr(lang));
                            egui::ComboBox::from_id_salt("panel-sketch")
                                .selected_text(names[self.panels.sketch].clone())
                                .show_ui(ui, |ui| {
                                    for (i, n) in names.iter().enumerate() {
                                        ui.selectable_value(&mut self.panels.sketch, i, n.as_str());
                                    }
                                });
                            ui.label(Msg::PanelFormat.tr(lang));
                            ui.selectable_value(&mut self.panels.format, SketchFormat::Dxf, "DXF");
                            ui.selectable_value(&mut self.panels.format, SketchFormat::Svg, "SVG");
                        });
                        let suggested =
                            default_drawing_name(&names[self.panels.sketch], self.panels.format);
                        ui.horizontal(|ui| {
                            ui.label(Msg::FileName.tr(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.file)
                                    .hint_text(suggested.as_str())
                                    .desired_width(260.0),
                            );
                        });
                        ui.checkbox(&mut self.panels.overwrite, Msg::ExportOverwrite.tr(lang));
                        ui.checkbox(&mut self.panels.tool_on, Msg::ToolCompensate.tr(lang));
                        if self.panels.tool_on {
                            ui.horizontal(|ui| {
                                ui.label(Msg::ToolDiameter.tr(lang));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.panels.tool_diameter)
                                        .hint_text("3 mm")
                                        .desired_width(90.0),
                                );
                                ui.selectable_value(
                                    &mut self.panels.tool_side,
                                    Some(ToolSide::Outside),
                                    Msg::ToolOutside.tr(lang),
                                );
                                ui.selectable_value(
                                    &mut self.panels.tool_side,
                                    Some(ToolSide::Inside),
                                    Msg::ToolInside.tr(lang),
                                );
                            });
                            ui.label(egui::RichText::new(Msg::ToolHelp.tr(lang)).color(dim_ink()));
                        }
                        if ui.button(Msg::PanelWrite.tr(lang)).clicked() {
                            write = true;
                        }
                        if self.panels.tool_on {
                            egui::ScrollArea::vertical()
                                .max_height(220.0)
                                .show(ui, |ui| {
                                    for line in &self.panels.tool_report {
                                        ui.label(line);
                                    }
                                });
                        }
                    }
                } else {
                    text = if panel == Panel::ImportDxf {
                        self.panels.import_report.clone()
                    } else if panel == Panel::Mates {
                        self.win.mates_panel_text(&self.panels.mate)
                    } else if panel == Panel::Compare {
                        self.panels.compare_text.clone()
                    } else if panel == Panel::PartPattern {
                        self.win.part_pattern_text(&self.panels.part_pattern)
                    } else if panel == Panel::Section {
                        self.win.sections_panel_text(
                            self.panels.section_axis,
                            &self.panels.section_at,
                            &self.panels.section_extra,
                        )
                    } else if panel == Panel::Revolve && !names.is_empty() {
                        let material = (!self.panels.revolve_material.is_empty())
                            .then_some(self.panels.revolve_material.as_str());
                        self.win.revolve_panel_text(
                            &names[self.panels.sketch],
                            self.panels.revolve_axis,
                            &self.panels.revolve_angle,
                            material,
                        )
                    } else {
                        self.win.panel_text(panel, &self.panels.options())
                    };
                    if ui.button(Msg::ReportCopy.tr(lang)).clicked() {
                        copy = true;
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        // a text that is shown and can be selected but not changed
                        let mut shown: &str = text.as_str();
                        ui.add(
                            egui::TextEdit::multiline(&mut shown)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                }
            });
        if undo_now {
            self.win.undo();
        } else if redo_now {
            self.win.redo();
        } else if goto_now {
            let target = self.panels.history_goto.clone();
            self.win.history_goto_text(&target);
        }
        if add_mate {
            let draft = self.panels.mate.clone();
            self.win.add_mate_from_draft(&draft);
        }
        if add_pattern {
            let draft = self.panels.part_pattern.clone();
            self.win.add_part_pattern(&draft);
        }
        if units_apply {
            let (unit, decimals) = (
                self.panels.units_unit.clone(),
                self.panels.units_decimals.clone(),
            );
            self.win.apply_units_text(&unit, &decimals);
        }
        if units_follow {
            self.win.set_project_units(None);
        }
        if server_save {
            let (name, comment) = (
                self.panels.server_name.clone(),
                self.panels.server_comment.clone(),
            );
            if let Some(ask) = self.win.server_save_ask(&name, &comment) {
                self.server_start(ask, ctx);
            }
        }
        if server_open {
            let name = self.panels.server_name.clone();
            self.leave(leave::Leave::Server(name), ctx);
        }
        if compare_file {
            let file = self.panels.compare_file.clone();
            self.panels.compare_text = self.win.compare_with_file_text(&file);
        }
        if compare_server {
            let name = self.panels.server_name.clone();
            match self.win.server_name_for(&name) {
                Some(name) => self.server_start(crate::window::ServerAsk::Compare { name }, ctx),
                None => {
                    self.panels.compare_text = Msg::CompareNoFile.tr(self.win.lang).to_string();
                }
            }
        }
        if server_list {
            let query = self.panels.server_query.clone();
            let query = query.trim().to_string();
            self.server_start(crate::window::ServerAsk::List { query }, ctx);
        }
        if server_check || server_report {
            let kind = if server_check { "check" } else { "report" };
            let name = self.panels.server_name.clone();
            match self.win.server_station_ask(kind, &name) {
                Ok(ask) => self.server_start(ask, ctx),
                Err(text) => self.panels.server_list = text,
            }
        }
        if title_apply {
            let fields = self.panels.title_fields.clone();
            self.win
                .apply_title_block(self.panels.title_enabled, &fields);
        }
        if choose {
            self.open_dxf_dialog();
        }
        if import {
            let file = PathBuf::from(self.panels.import_file.trim());
            let name = self.panels.import_name.clone();
            let unit = self.panels.import_unit.clone();
            let layers = self.panels.import_layers.clone();
            self.panels.import_report = self
                .win
                .import_dxf_layers(&file, &name, self.panels.import_face, &unit, &layers)
                .unwrap_or_default();
        }
        if look {
            let file = PathBuf::from(self.panels.import_file.trim());
            let unit = self.panels.import_unit.clone();
            let layers = self.panels.import_layers.clone();
            let (text, lines) = self
                .win
                .dxf_preview(&file, &unit, &layers)
                .unwrap_or_default();
            self.panels.import_look = text;
            self.panels.import_lines = lines;
        }
        if copy {
            ctx.copy_text(text);
            self.win.report_copied();
        } else if write_all && panel == Panel::Section {
            self.win.write_section_set(
                self.panels.section_axis,
                &self.panels.section_at,
                &self.panels.section_extra,
                self.panels.format,
                self.panels.overwrite,
            );
        } else if write && panel == Panel::Section {
            let file = if self.panels.file.trim().is_empty() {
                self.win.section_file_name(
                    self.panels.section_axis,
                    &self.panels.section_at,
                    self.panels.format,
                )
            } else {
                self.panels.file.clone()
            };
            self.win.write_section_drawing(
                self.panels.section_axis,
                &self.panels.section_at,
                self.panels.format,
                &file,
                self.panels.overwrite,
            );
        } else if write {
            let sketch = names[self.panels.sketch].clone();
            let format = self.panels.format;
            let file = if self.panels.file.trim().is_empty() {
                default_drawing_name(&sketch, format)
            } else {
                self.panels.file.clone()
            };
            if self.panels.tool_on {
                self.panels.tool_report = self
                    .win
                    .write_tool_drawing(
                        &sketch,
                        format,
                        &file,
                        self.panels.overwrite,
                        &self.panels.tool_diameter,
                        self.panels.tool_side,
                    )
                    .unwrap_or_default();
            } else {
                self.panels.tool_report.clear();
                self.win
                    .write_sketch_drawing(&sketch, format, &file, self.panels.overwrite);
            }
        }
        if !open {
            self.panels.open = None;
        }
    }

    fn dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        match show_dialog(
            ctx,
            &mut dialog,
            &mut self.win.export_fabrication,
            self.win.lang,
        ) {
            None => self.dialog = Some(dialog),
            Some(Outcome::Cancel) => self.name_asked = None,
            Some(Outcome::Pick(path)) => {
                let before = self.win.path.clone();
                // the box to write over a file that exists is ticked again only by the settings
                // or by the person: an order to write over is for one file
                let done = if let Some(ask) = dialog.suite {
                    self.suite_pick(ask, &path, dialog.overwrite)
                } else if let Some(format) = dialog.export {
                    self.win.export_to(format, &path, dialog.overwrite)
                } else if dialog.dxf {
                    self.panels.import_file = path.display().to_string();
                    self.panels.open = Some(Panel::ImportDxf);
                    true
                } else if dialog.library {
                    self.win.open_library(&path)
                } else {
                    match (dialog.sketch, dialog.save.is_some()) {
                        (false, true) => {
                            if self.name_is_free(&path, before.as_deref()) {
                                !self.ask_first(Write::Save(path.clone()))
                                    && self.win.save_to(&path)
                            } else {
                                let name = path.display().to_string();
                                self.win.status = Status::Problem(Msg::NameTaken, vec![name]);
                                false
                            }
                        }
                        (false, false) => suitewin::open_any(&mut self.win, &path),
                        (true, true) => {
                            let own = self.sketch.path.clone();
                            if self.name_is_free(&path, own.as_deref()) {
                                self.sketch.save_to(&path)
                            } else {
                                let name = path.display().to_string();
                                self.sketch.status = Status::Problem(Msg::NameTaken, vec![name]);
                                false
                            }
                        }
                        (true, false) => {
                            let opened = self.sketch.open_file(&path);
                            self.fit_next = opened;
                            opened
                        }
                    }
                };
                // a write that waits for the person closes the window that asked for it, and so does
                // a project that another program saved
                if self.asking.is_some() || self.win.changed.is_some() {
                    return;
                }
                // a file to import and a key are not projects to open again
                let imported = matches!(
                    dialog.suite,
                    Some(
                        SuiteAsk::Import
                            | SuiteAsk::Key
                            | SuiteAsk::ViewFile
                            | SuiteAsk::SignKey
                            | SuiteAsk::NewKey
                    )
                );
                // the sheet that is not saved goes with a project that takes another name
                if done && dialog.save.is_some() && !dialog.sketch {
                    self.sheet_follows(&before);
                }
                if done && dialog.export.is_none() && !dialog.dxf && !imported {
                    self.recent_added.push(path.display().to_string());
                }
                if !done {
                    // the window stays open so that another name can be tried
                    self.dialog = Some(dialog);
                }
            }
        }
    }
}

/// The order lines are drawn in: the box first and the selection on top.
fn rank(kind: Kind) -> u8 {
    match kind {
        Kind::LidPlane => 0,
        Kind::Cavity => 1,
        Kind::Outer => 2,
        Kind::Board => 3,
        Kind::Post => 4,
        Kind::Hole => 5,
        Kind::Screw => 6,
        Kind::Conflict => 7,
        Kind::Selected => 8,
        Kind::Measure => 9,
    }
}

/// The colour and the width of a line.
fn style_of(line: &Line2, board: Color32) -> (Color32, f32) {
    match line.kind {
        Kind::Outer => (OUTER, 1.4),
        Kind::Cavity => (CAVITY, 1.0),
        Kind::LidPlane => (CAVITY, 0.8),
        Kind::Hole => (HOLE, 1.3),
        Kind::Screw => (SCREW, 1.3),
        Kind::Post => (POST, 1.3),
        Kind::Board => (board, 1.2),
        Kind::Selected => (ACCENT, 2.4),
        Kind::Measure => (MEASURE, 1.8),
        Kind::Conflict => (DANGER, 2.0),
    }
}

/// Draws the window that opens a file (or asks for the name of the file to write) and says what
/// the person chose.
fn show_dialog(
    ctx: &egui::Context,
    d: &mut Dialog,
    fabrication: &mut bool,
    lang: Lang,
) -> Option<Outcome> {
    let mut outcome = None;
    let mut open = true;
    let title = match (d.sketch, d.save.is_some()) {
        _ if d.suite == Some(SuiteAsk::Open) => Msg::SuiteOpenTitle,
        _ if d.suite == Some(SuiteAsk::SaveAs) => Msg::SuiteSaveTitle,
        _ if d.suite == Some(SuiteAsk::Import) => Msg::SuiteImportTitle,
        _ if d.suite == Some(SuiteAsk::Key) => Msg::SuiteTrustKey,
        _ if d.suite == Some(SuiteAsk::ViewFile) => Msg::MvMenu,
        _ if d.suite == Some(SuiteAsk::SignKey) => Msg::SignChoose,
        _ if d.suite == Some(SuiteAsk::NewKey) => Msg::SignNewKey,
        _ if d.export.is_some() => Msg::ExportTitle,
        _ if d.dxf => Msg::ImportDxfTitle,
        _ if d.library => Msg::OpenLibraryTitle,
        (false, true) => Msg::SaveTitle,
        (false, false) => Msg::OpenTitle,
        (true, true) => Msg::SaveSketchTitle,
        (true, false) => Msg::OpenSketchTitle,
    };
    let export_extension = d.export.map(Format::extension);
    let export_extensions: Vec<&str> = export_extension.into_iter().collect();
    let extensions: &[&str] = if matches!(d.suite, Some(SuiteAsk::Import | SuiteAsk::ViewFile)) {
        &suitewin::IMPORT_EXTENSIONS
    } else if matches!(d.suite, Some(SuiteAsk::SignKey | SuiteAsk::NewKey)) {
        &SECRET_EXTENSIONS
    } else if d.suite == Some(SuiteAsk::Key) {
        &KEY_EXTENSIONS
    } else if d.suite.is_some() {
        &suitewin::SUITE_EXTENSIONS
    } else if d.export.is_some() {
        &export_extensions
    } else if d.dxf {
        &DXF_EXTENSIONS
    } else if d.library {
        &LIBRARY_EXTENSIONS
    } else if d.sketch {
        &SKETCH_EXTENSIONS
    } else {
        &PROJECT_EXTENSIONS
    };
    egui::Window::new(title.tr(lang))
        .open(&mut open)
        .collapsible(false)
        .default_size([620.0, 460.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(Msg::Up.tr(lang)).clicked() {
                    d.browser.up();
                }
                let edit = egui::TextEdit::singleline(&mut d.browser.path_text)
                    .desired_width(ui.available_width());
                let response = ui.add(edit);
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(p) = d.browser.go_typed() {
                        if d.save.is_none() {
                            outcome = Some(Outcome::Pick(p));
                        }
                    }
                }
            });
            if let Some(e) = &d.browser.error {
                ui.colored_label(danger_ink(), e.as_str());
            }
            if ui
                .checkbox(&mut d.browser.show_all, Msg::AllFiles.tr(lang))
                .changed()
            {
                d.browser.refresh();
            }
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    if d.browser.entries.is_empty() {
                        ui.label(egui::RichText::new(Msg::EmptyFolder.tr(lang)).color(dim_ink()));
                    }
                    for e in d.browser.entries.clone() {
                        let label = if e.is_dir {
                            format!("{}/", e.name)
                        } else {
                            format!("{}    ({})", e.name, browse::size_text(e.size))
                        };
                        if !ui.selectable_label(false, label).clicked() {
                            continue;
                        }
                        if e.is_dir {
                            d.browser.enter(&e.name);
                        } else if d.save.is_some() {
                            d.save = Some(e.name.clone());
                        } else if let Some(p) = d.browser.enter(&e.name) {
                            outcome = Some(Outcome::Pick(p));
                        }
                    }
                });
            ui.separator();
            if d.export.is_some() || d.suite == Some(SuiteAsk::SaveAs) {
                ui.checkbox(&mut d.overwrite, Msg::ExportOverwrite.tr(lang));
            }
            if d.export.is_some_and(Format::takes_fabrication) {
                ui.checkbox(fabrication, Msg::ExportFabrication.tr(lang));
            }
            ui.horizontal(|ui| {
                if let Some(name) = d.save.as_mut() {
                    ui.label(Msg::FileName.tr(lang));
                    ui.add(egui::TextEdit::singleline(name).desired_width(260.0));
                    if ui.button(Msg::Save.tr(lang)).clicked() && !name.trim().is_empty() {
                        outcome = Some(Outcome::Pick(
                            d.browser.dir.join(with_extension_of(name, extensions)),
                        ));
                    }
                }
                if ui.button(Msg::Cancel.tr(lang)).clicked() {
                    outcome = Some(Outcome::Cancel);
                }
            });
        });
    if !open && outcome.is_none() {
        outcome = Some(Outcome::Cancel);
    }
    outcome
}

/// A file name typed to save a file: it gets the first of the extensions when it has none of them.
fn with_extension_of(name: &str, extensions: &[&str]) -> String {
    let name = name.trim();
    if browse::matches_extension(name, extensions) {
        name.to_string()
    } else {
        format!("{name}.{}", extensions[0])
    }
}

// the colours of the sketch
const GRID_MINOR: Color32 = Color32::from_rgba_premultiplied(14, 10, 0, 14);
const GRID_MAJOR: Color32 = Color32::from_rgba_premultiplied(34, 23, 0, 34);
const AXIS: Color32 = Color32::from_rgba_premultiplied(120, 83, 0, 120);
const PREVIEW: Color32 = Color32::from_rgba_premultiplied(60, 158, 188, 200);

/// The colour and the width of a primitive of the sketch.
fn sketch_style(stroke: SketchStroke) -> (Color32, f32) {
    match stroke {
        SketchStroke::GridMinor => (GRID_MINOR, 1.0),
        SketchStroke::GridMajor => (GRID_MAJOR, 1.0),
        SketchStroke::Axis => (AXIS, 1.3),
        SketchStroke::Normal => (OUTER, 1.8),
        SketchStroke::Construction => (HOLE, 1.2),
        SketchStroke::Selected => (ACCENT, 2.8),
        SketchStroke::Related => (HOLE, 2.6),
        SketchStroke::Conflict => (DANGER, 2.6),
        SketchStroke::Redundant => (POST, 2.6),
        SketchStroke::Preview => (PREVIEW, 1.4),
        SketchStroke::Dimension => (DIM, 1.0),
        SketchStroke::Marker => (SCREW, 1.0),
    }
}

/// The colour of the indicator of the state of the sketch.
fn tone_colour(tone: Tone) -> Color32 {
    match tone {
        Tone::Green => OK,
        Tone::Amber => ACCENT,
        Tone::Red => DANGER,
    }
}

/// Draws the primitives of the sketch on a canvas whose upper left corner is `rect.min`.
fn paint_sketch(painter: &egui::Painter, rect: Rect, prims: &[Prim]) {
    let at = |p: (f64, f64)| Pos2::new(rect.min.x + p.0 as f32, rect.min.y + p.1 as f32);
    for prim in prims {
        match prim {
            Prim::Segment { a, b, stroke } => {
                let (colour, width) = sketch_style(*stroke);
                let points = [at(*a), at(*b)];
                if *stroke == SketchStroke::Construction {
                    painter.extend(egui::Shape::dashed_line(
                        &points,
                        Stroke::new(width, colour),
                        6.0,
                        4.0,
                    ));
                } else {
                    painter.line_segment(points, Stroke::new(width, colour));
                }
            }
            Prim::Polyline { points, stroke } => {
                let (colour, width) = sketch_style(*stroke);
                let points: Vec<Pos2> = points.iter().map(|p| at(*p)).collect();
                if *stroke == SketchStroke::Construction {
                    painter.extend(egui::Shape::dashed_line(
                        &points,
                        Stroke::new(width, colour),
                        6.0,
                        4.0,
                    ));
                } else {
                    painter.add(egui::Shape::line(points, Stroke::new(width, colour)));
                }
            }
            Prim::Dot { at: p, stroke } => {
                let (colour, _) = sketch_style(*stroke);
                let radius = match stroke {
                    SketchStroke::Normal => 3.0,
                    SketchStroke::Selected => 5.0,
                    _ => 4.0,
                };
                painter.circle_filled(at(*p), radius, colour);
            }
            Prim::Ring { at: p, stroke } => {
                let (colour, width) = sketch_style(*stroke);
                painter.circle_stroke(at(*p), 8.0, Stroke::new(width, colour));
            }
            Prim::Text {
                at: p,
                text,
                stroke,
            } => {
                let (colour, _) = sketch_style(*stroke);
                painter.text(
                    at(*p),
                    egui::Align2::CENTER_CENTER,
                    text,
                    egui::FontId::proportional(12.0),
                    colour,
                );
            }
        }
    }
}

/// What the person chose in the menu of the canvas.
enum Chosen {
    Constraint(ConstraintTool),
    Dimension(DimTool),
}

impl App {
    fn sketch_folder(&self) -> PathBuf {
        self.sketch
            .path
            .as_ref()
            .or(self.win.path.as_ref())
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(browse::start_dir)
    }

    fn open_sketch_dialog(&mut self) {
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.sketch_folder(), &SKETCH_EXTENSIONS),
            save: None,
            sketch: true,
            export: None,
            overwrite: false,
            library: false,
            dxf: false,
        });
    }

    fn save_sketch_dialog(&mut self) {
        let name = self
            .sketch
            .path
            .clone()
            .or_else(|| self.win.path.as_deref().map(sketch_file::sibling_path))
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("sketch.{}", SKETCH_EXTENSIONS[0]));
        self.dialog = Some(Dialog {
            suite: None,
            browser: Browser::new(self.sketch_folder(), &SKETCH_EXTENSIONS),
            save: Some(name),
            sketch: true,
            export: None,
            overwrite: false,
            library: false,
            dxf: false,
        });
    }

    /// Saves to the file the sketch has, or asks for a name when it has none.
    fn save_sketch_or_ask(&mut self) {
        if self.sketch.path.is_none() {
            self.save_sketch_dialog();
        } else {
            self.sketch.save();
        }
    }

    fn panel_sketch_tools(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        controls::toggle(
            ui,
            &mut self.sketch.construction_mode,
            Msg::ConstructionMode.tr(lang),
        );
        controls::toggle(ui, &mut self.sketch.grid_snap, Msg::GridSnap.tr(lang));
        controls::toggle(
            ui,
            &mut self.sketch.auto_constraints,
            Msg::AutoConstraints.tr(lang),
        );
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.add(egui::TextEdit::singleline(&mut self.sketch.name_input).desired_width(110.0));
            let words = Msg::KeepSketch.tr(lang);
            let writable = !self.win.read_only;
            if style::tool_button_labelled(ui, Icon::Save, words, false, writable) {
                self.keep_sketch();
            }
        });
    }

    /// The constraints that tie the geometry, the buttons that add one to the selection and the
    /// elements of the sketch.
    fn panel_constraints(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        ui.label(egui::RichText::new(Msg::AddConstraintHint.tr(lang)).color(dim_ink()));
        let available = self.sketch.available();
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for tool in ConstraintTool::ALL {
                let enabled = available.contains(&tool);
                let words = tool.msg().tr(lang);
                if style::tool_button(ui, constraint_icon(tool), words, false, enabled) {
                    add = Some(tool);
                }
            }
        });
        if let Some(tool) = add {
            self.sketch.add_constraint(tool);
        }
        ui.separator();
        let extend = ui.input(|i| i.modifiers.command);
        let rows: Vec<_> = self
            .sketch
            .constraint_rows()
            .into_iter()
            .filter(|r| r.value.is_none())
            .collect();
        let mut toggled = None;
        let mut picked = None;
        let mut removed = None;
        egui::ScrollArea::vertical()
            .id_salt("sketch_constraint_rows")
            .max_height(ui.available_height() * 0.55)
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(egui::RichText::new(Msg::NoConstraints.tr(lang)).color(dim_ink()));
                }
                for row in &rows {
                    ui.horizontal(|ui| {
                        let mut on = row.enabled;
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text(Msg::ConstraintEnabled.tr(lang))
                            .changed()
                        {
                            toggled = Some((row.id, on));
                        }
                        let colour = match (row.enabled, row.mark) {
                            (false, _) => dim_ink(),
                            (true, RowMark::Ok) => text_ink(),
                            (true, RowMark::Redundant) => POST,
                            (true, RowMark::Conflict) => danger_ink(),
                        };
                        let text = egui::RichText::new(format!(
                            "{}  {}  {}",
                            row.id,
                            row.label.tr(lang),
                            row.elements
                        ))
                        .color(colour);
                        if ui.selectable_label(row.selected, text).clicked() {
                            picked = Some(row.id);
                        }
                        if ui.small_button("x").clicked() {
                            removed = Some(row.id);
                        }
                    });
                }
            });
        if let Some((id, on)) = toggled {
            self.sketch.set_enabled(id, on);
        }
        if let Some(id) = picked {
            self.sketch.select_constraint(id, extend);
        }
        if let Some(id) = removed {
            self.sketch.select_constraint(id, false);
            self.sketch.delete_selection();
        }
        ui.separator();
        ui.label(
            egui::RichText::new(Msg::ElementsTitle.tr(lang))
                .strong()
                .color(title_colour(ui.visuals())),
        );
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("sketch_element_rows")
            .show(ui, |ui| {
                for row in self.sketch.element_rows() {
                    let marker = if row.construction { " *" } else { "" };
                    let text = egui::RichText::new(format!(
                        "{}  {}  {}{marker}",
                        row.id,
                        row.label.tr(lang),
                        row.detail
                    ))
                    .color(if row.construction { HOLE } else { text_ink() });
                    if ui.selectable_label(row.selected, text).clicked() {
                        chosen = Some(row.id);
                    }
                }
            });
        if let Some(id) = chosen {
            self.sketch.select_element(id, extend);
        }
    }

    /// The dimensions: the value (or variable) to type, the buttons that add one to the selection
    /// and the dimensions of the sketch with their values to edit.
    fn panel_dimensions(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        ui.label(egui::RichText::new(Msg::DimensionsHint.tr(lang)).color(dim_ink()));
        ui.add(
            egui::TextEdit::singleline(&mut self.sketch.dim_input)
                .hint_text(Msg::DimValueHint.tr(lang))
                .desired_width(f32::INFINITY),
        );
        let names: Vec<String> = self
            .win
            .mech
            .vars
            .names()
            .into_iter()
            .map(str::to_owned)
            .collect();
        if !names.is_empty() {
            ui.label(
                egui::RichText::new(format!(
                    "{}: {}",
                    Msg::GroupVariables.tr(lang),
                    names.join(", ")
                ))
                .color(dim_ink()),
            );
        }
        let available = self.sketch.dimensions_available();
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for tool in DimTool::ALL {
                let enabled = available.contains(&tool);
                let words = tool.msg().tr(lang);
                if style::tool_button(ui, dimension_icon(tool), words, false, enabled) {
                    add = Some(tool);
                }
            }
        });
        if let Some(tool) = add {
            self.sketch.add_dimension(tool);
        }
        let extend = ui.input(|i| i.modifiers.command);
        let rows: Vec<_> = self
            .sketch
            .constraint_rows()
            .into_iter()
            .filter(|r| r.value.is_some())
            .collect();
        let mut edited = None;
        let mut toggled = None;
        let mut referred = None;
        let mut picked = None;
        let mut removed = None;
        egui::ScrollArea::vertical()
            .id_salt("sketch_dimension_rows")
            .show(ui, |ui| {
                for row in &rows {
                    ui.separator();
                    ui.horizontal(|ui| {
                        let mut on = row.enabled;
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text(Msg::ConstraintEnabled.tr(lang))
                            .changed()
                        {
                            toggled = Some((row.id, on));
                        }
                        let colour = match (row.enabled, row.mark) {
                            (false, _) => dim_ink(),
                            (true, RowMark::Ok) => text_ink(),
                            (true, RowMark::Redundant) => POST,
                            (true, RowMark::Conflict) => danger_ink(),
                        };
                        let text = egui::RichText::new(format!(
                            "{}  {}  {}",
                            row.id,
                            row.label.tr(lang),
                            row.elements
                        ))
                        .color(colour);
                        if ui.selectable_label(row.selected, text).clicked() {
                            picked = Some(row.id);
                        }
                        if ui.small_button("x").clicked() {
                            removed = Some(row.id);
                        }
                    });
                    let shown = row.edit.clone().unwrap_or_default();
                    let mut text = self
                        .dim_edits
                        .remove(&row.id.0)
                        .unwrap_or_else(|| shown.clone());
                    ui.horizontal(|ui| {
                        let edit = egui::TextEdit::singleline(&mut text).desired_width(170.0);
                        let response = ui.add_enabled(row.enabled && !row.reference, edit);
                        if response.lost_focus() && text != shown {
                            edited = Some((row.id, text.clone()));
                        }
                        if !response.has_focus() {
                            text.clone_from(&shown);
                        }
                        let value = row.value.clone().unwrap_or_default();
                        ui.label(egui::RichText::new(format!("= {value}")).color(dim_ink()));
                    });
                    let mut reference = row.reference;
                    if ui
                        .checkbox(&mut reference, Msg::ReferenceDimension.tr(lang))
                        .changed()
                    {
                        referred = Some((row.id, reference));
                    }
                    self.dim_edits.insert(row.id.0, text);
                }
            });
        if let Some((id, on)) = toggled {
            self.sketch.set_enabled(id, on);
        }
        if let Some((id, reference)) = referred {
            self.dim_edits.remove(&id.0);
            self.sketch.set_reference(id, reference);
        }
        if let Some(id) = picked {
            self.sketch.select_constraint(id, extend);
        }
        if let Some(id) = removed {
            self.sketch.select_constraint(id, false);
            self.sketch.delete_selection();
        }
        if let Some((id, text)) = edited {
            self.sketch.edit_dimension(id, &text);
            self.dim_edits.remove(&id.0);
        }
    }

    /// The indicator of the state of the sketch, the constraints that repeat or contradict the
    /// others with the button that switches them off, and the status line.
    fn panel_sketch_status(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        ui.horizontal(|ui| {
            let colour = tone_colour(self.sketch.report.tone());
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 6.0, colour);
            let words = match self.sketch.report.tone() {
                Tone::Green => ok_ink(),
                Tone::Amber => warn_ink(),
                Tone::Red => danger_ink(),
            };
            ui.label(egui::RichText::new(self.sketch.state_text()).color(words));
        });
        if self.sketch.status.is_problem() {
            ui.label(egui::RichText::new(self.sketch.status.text(lang)).color(danger_ink()));
        }
        let lines = self.sketch.problem_lines();
        if !lines.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for line in &lines {
                    ui.colored_label(danger_ink(), line.as_str());
                }
                if !self.sketch.report.problems().is_empty()
                    && ui.button(Msg::DisableProblems.tr(lang)).clicked()
                {
                    self.sketch.disable_problems();
                }
            });
        }
        ui.label(egui::RichText::new(self.sketch.tool.hint().tr(lang)).color(dim_ink()));
        // the entry line: a point typed as text is placed as a click would place it
        ui.horizontal(|ui| {
            ui.label(Msg::PointEntryLabel.tr(lang));
            let line = ui.add(
                egui::TextEdit::singleline(&mut self.sketch.point_input)
                    .hint_text(Msg::PointEntryHint.tr(lang))
                    .desired_width(f32::INFINITY),
            );
            if line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.sketch.type_point();
                line.request_focus();
            }
        });
    }

    /// The canvas: the grid, the axes and the geometry, and what the pointer does on them.
    fn panel_sketch(&mut self, ui: &mut egui::Ui) {
        self.drew_sketch = true;
        let lang = self.win.lang;
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, BACKGROUND);
        self.sketch
            .set_canvas((f64::from(rect.width()), f64::from(rect.height())));
        if self.fit_next {
            self.fit_next = false;
            self.sketch.fit();
        }
        let local = |p: Pos2| (f64::from(p.x - rect.min.x), f64::from(p.y - rect.min.y));
        let (space, extend) = ui.input(|i| (i.key_down(egui::Key::Space), i.modifiers.command));
        let pointer = response.hover_pos().or(response.interact_pointer_pos());
        if let Some(p) = pointer {
            self.sketch.pointer_move(local(p));
        } else if !self.sketch.is_dragging() {
            self.sketch.pointer_leave();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                if let Some(p) = pointer {
                    self.sketch.wheel(local(p), f64::from(scroll));
                }
            }
        }
        let panning = response.dragged_by(egui::PointerButton::Middle)
            || (space && response.dragged_by(egui::PointerButton::Primary));
        if panning {
            let d = response.drag_delta();
            self.sketch.pan(f64::from(d.x), f64::from(d.y));
        } else if self.sketch.tool == Tool::Select {
            if response.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p) = response.interact_pointer_pos() {
                    self.sketch.begin_drag(local(p));
                }
            }
            if response.dragged_by(egui::PointerButton::Primary) && self.sketch.is_dragging() {
                if let Some(p) = pointer {
                    self.sketch.drag_to(local(p));
                }
            }
            if response.drag_stopped() {
                self.sketch.end_drag();
            }
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    self.sketch.select_at(local(p), extend);
                }
            }
            if response.secondary_clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let under = self.sketch.hit(local(p));
                    if under.is_some_and(|id| !self.sketch.picked.elements.contains(&id)) {
                        self.sketch.select_at(local(p), false);
                    }
                }
            }
        } else {
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    self.sketch.place(local(p));
                }
            }
            if response.secondary_clicked() {
                self.sketch.finish();
            }
        }
        if response.double_clicked() {
            if self.sketch.tool == Tool::Polyline {
                self.sketch.finish();
            } else if self.sketch.tool == Tool::Select {
                self.sketch.fit();
            }
        }
        let mut chosen = None;
        if self.sketch.tool == Tool::Select {
            response.context_menu(|ui| {
                let constraints = self.sketch.available();
                let dimensions = self.sketch.dimensions_available();
                if constraints.is_empty() && dimensions.is_empty() {
                    ui.label(egui::RichText::new(Msg::AddConstraintHint.tr(lang)).color(dim_ink()));
                }
                for tool in constraints {
                    if ui.button(tool.msg().tr(lang)).clicked() {
                        chosen = Some(Chosen::Constraint(tool));
                        ui.close();
                    }
                }
                if !dimensions.is_empty() {
                    ui.separator();
                }
                for tool in dimensions {
                    if ui.button(tool.msg().tr(lang)).clicked() {
                        chosen = Some(Chosen::Dimension(tool));
                        ui.close();
                    }
                }
            });
        }
        match chosen {
            Some(Chosen::Constraint(tool)) => self.sketch.add_constraint(tool),
            Some(Chosen::Dimension(tool)) => self.sketch.add_dimension(tool),
            None => {}
        }
        let painter = painter.with_clip_rect(rect);
        paint_sketch(&painter, rect, &self.sketch.scene());
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.min.y + 10.0),
            egui::Align2::LEFT_TOP,
            Msg::WorkspaceSketch.tr(lang),
            egui::FontId::proportional(14.0),
            canvas_title_colour(),
        );
        if let Some(hint) = self.sketch.proposal() {
            painter.text(
                Pos2::new(rect.min.x + 12.0, rect.min.y + 30.0),
                egui::Align2::LEFT_TOP,
                hint.tr(lang),
                egui::FontId::proportional(12.0),
                HOLE,
            );
        }
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.max.y - 10.0),
            egui::Align2::LEFT_BOTTOM,
            Msg::CanvasHint.tr(lang),
            egui::FontId::proportional(12.0),
            DIM,
        );
    }
}

impl App {
    /// The keys of the sketch: select all, Escape, Enter and Delete (open, save, undo and redo are
    /// the shortcuts of the menus of the frame). They are ignored while a text is being typed.
    fn sketch_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let keys = ctx.input(|i| {
            [
                i.modifiers.command && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            ]
        });
        let [all, escape, enter, delete] = keys;
        if all {
            self.sketch.select_all();
        }
        if escape {
            self.sketch.cancel();
        }
        if enter {
            self.sketch.finish();
        }
        if delete && !self.sketch.picked.is_empty() {
            self.sketch.delete_selection();
        }
    }
}

impl App {
    /// What is done at the start of every frame: a file dropped on the window is opened, the keys
    /// of the model or of the sketch are read.
    fn begin_frame(&mut self, ctx: &egui::Context) {
        self.server_poll(ctx);
        self.drew_view3d = false;
        self.drew_sketch = false;
        // the limits of the attachments follow the settings; a file dropped on their panel is
        // attached there
        self.attachments.set_limits(self.win.ui.attachments.clone());
        let dropped = self.attachments.take_drop(ctx, suitewin::opens_file);
        // a file dropped while a question waits is not opened
        let waiting = self.asking.is_some() || self.leaving.is_some() || self.recovery_waits();
        if let Some(p) = dropped.first().filter(|_| !waiting) {
            self.leave(leave::Leave::File(p.to_path_buf()), ctx);
        }
        if self.workspace == StartView::Sketch {
            self.sketch.lang = self.win.lang;
            self.sketch.set_variables(&self.win.mech.vars);
            if self.asking.is_none() && self.leaving.is_none() && !self.recovery_waits() {
                self.sketch_keys(ctx);
            }
        } else if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            if self.win.dragging() {
                self.win.drag_cancel();
                self.ignore_drag = true;
            } else if self.win.measure_tool != MeasureTool::Off {
                self.win.set_measure_tool(MeasureTool::Off);
            }
        }
    }

    /// What is done at the end of every frame: the mode follows the panel on show, and the windows
    /// that float over the frame are drawn.
    fn finish_frame(&mut self, ctx: &egui::Context) {
        self.toolbox_window(ctx);
        self.workspace =
            dockui::mode_after_frame(self.workspace, self.drew_view3d, self.drew_sketch);
        self.report_window(ctx);
        self.panel_window(ctx);
        self.branches_window(ctx);
        self.suite_note_window(ctx);
        self.variants_window(ctx);
        self.texts_window(ctx);
        self.viewer_window(ctx);
        self.signing_window(ctx);
        self.dialog_window(ctx);
        self.consent_window(ctx);
        self.unlock_window(ctx);
        self.changed_window(ctx);
        self.leave_window(ctx);
        self.recovery_window(ctx);
        self.autosave_tick(ctx, std::time::Instant::now());
        self.shot_tick(ctx);
    }

    /// What the window knows when it decides which entries of the menus can be chosen.
    /// Shows what a picture of the window was asked for: a panel, the window of the tools or a list held unfolded.
    fn show(&mut self, what: Option<String>) {
        let Some(what) = what else {
            return;
        };
        let panel = match what.as_str() {
            "constraints" => Some(dockui::id::CONSTRAINTS),
            "dimensions" => Some(dockui::id::DIMENSIONS),
            _ => None,
        };
        if let Some(panel) = panel {
            self.pending_dock
                .push(DockAction::ShowPanel(panel.to_string()));
            self.pending_active.push(panel);
        } else if what.starts_with("tools") || what.starts_with("settings") || what == "notyet" {
            self.open_toolbox(&what);
        }
        self.show_asked = Some(what);
    }

    fn menu_facts(&self) -> MenuFacts {
        let sketch = self.workspace == StartView::Sketch;
        MenuFacts {
            sketch_mode: sketch,
            can_undo: if sketch {
                self.sketch.can_undo()
            } else {
                self.win.can_undo()
            },
            can_redo: if sketch {
                self.sketch.can_redo()
            } else {
                self.win.can_redo()
            },
            can_save: !self.win.read_only,
            suite_file: suitewin::current_file(&self.win).is_some(),
        }
    }

    /// The tool bar under the menus: the file, the changes, the two ways of working, the view and the look. The answer is the command
    /// of the button pressed, which is done as the same entry of the menus.
    /// The status bar at the foot: the file in use with what is said about it, what the last action answered and the units.
    fn status_strip(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        let sketch = self.workspace == StartView::Sketch;
        style::status_bar(ui, "status", |ui| {
            let (path, dirty) = if sketch {
                (self.sketch.path.as_ref(), self.sketch.dirty)
            } else {
                (self.win.path.as_ref(), self.win.dirty)
            };
            let name = path
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            ui.label(egui::RichText::new(name).strong());
            if dirty {
                ui.colored_label(warn_ink(), Msg::Unsaved.tr(lang));
            }
            if self.win.read_only {
                ui.colored_label(danger_ink(), Msg::ReadOnlyBadge.tr(lang));
            }
            ui.separator();
            let status = if sketch {
                &self.sketch.status
            } else {
                &self.win.status
            };
            let colour = if status.is_problem() {
                danger_ink()
            } else {
                ok_ink()
            };
            ui.colored_label(colour, status.text(lang));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new("mm").color(dim_ink()));
            });
        });
    }

    /// The attachments of the project of the suite that the window works on; after a write the
    /// list of the branches is read again.
    fn panel_attachments(&mut self, ui: &mut egui::Ui) {
        let file = suitewin::current_file(&self.win);
        self.attachment_view_button(ui);
        if self
            .attachments
            .show(ui, file.as_deref(), self.win.lang.code())
        {
            self.refresh_branches();
        }
    }

    /// The panel of the status and the measures: the one of the model or the one of the sketch.
    fn panel_console(&mut self, ui: &mut egui::Ui) {
        if self.workspace == StartView::Sketch {
            self.panel_sketch_status(ui);
        } else {
            self.panel_console_model(ui);
        }
    }

    /// The drawing sheets: the lines of the sheet of the project (views, dimensions, balloons, the
    /// bill, the layers and the problems), the buttons that make it, update it, keep it and write it
    /// as SVG, and a small picture of the sheet. What it does is in `crate::plans::panel`.
    fn panel_drawing(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        // the project that is open is read when it changes
        if self.plans_seen != self.win.path {
            self.plans_seen = self.win.path.clone();
            self.plans = self.win.plan_state();
            if let Some(path) = self.win.path.clone() {
                if let Err(e) = self.plans.load(&path, lang) {
                    self.plans.note = Some(PlanState::error_line(&e, lang));
                }
            }
        }
        let mut action: Option<&'static str> = None;
        let mut form_action: Option<FormAction> = None;
        let mut removed: Option<SheetItem> = None;
        let mut undo = false;
        let items = self.plans.removable(lang);
        let choices = self.plans.view_choices();
        let kinds = self.plans_form.kinds(&self.plans);
        let mut toggles: Vec<(String, bool)> = Vec::new();
        // the pointer on the picture of the sheet, in micrometres: 0 pressed, 1 moved, 2 released
        let mut pointer_events: Vec<(u8, (i64, i64))> = Vec::new();
        let have_file = self.win.path.is_some();
        let has_sheet = self.plans.has_sheet();
        ui.horizontal_wrapped(|ui| {
            if !has_sheet
                && ui
                    .add_enabled(have_file, egui::Button::new(Msg::PlCreate.tr(lang)))
                    .clicked()
            {
                action = Some("create");
            }
            if has_sheet {
                if ui.button(Msg::PlRefresh.tr(lang)).clicked() {
                    action = Some("refresh");
                }
                if ui
                    .add_enabled(self.plans.dirty, egui::Button::new(Msg::PlSave.tr(lang)))
                    .clicked()
                {
                    action = Some("save");
                }
                if ui.button(Msg::PlExport.tr(lang)).clicked() {
                    action = Some("svg");
                }
                if ui
                    .add_enabled(self.plans.can_undo(), egui::Button::new(Msg::Undo.tr(lang)))
                    .clicked()
                {
                    undo = true;
                }
            }
        });
        let lines = self.plans.lines(lang);
        let tone = |t: PlanTone| match t {
            PlanTone::Plain => text_ink(),
            PlanTone::Good => ok_ink(),
            PlanTone::Bad => danger_ink(),
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Some(h) = &lines.head {
                ui.label(egui::RichText::new(&h.text).color(tone(h.tone)).strong());
            }
            if let Some(n) = &self.plans.note {
                ui.label(egui::RichText::new(&n.text).color(tone(n.tone)));
            }
            if has_sheet && !choices.is_empty() {
                // one set of buttons, with no modes: the sheet is changed from here and by dragging
                let form = &mut self.plans_form;
                egui::CollapsingHeader::new(Msg::RemoveVariable.tr(lang))
                    .id_salt("plans_remove")
                    .show(ui, |ui| {
                        for (item, name) in &items {
                            ui.horizontal(|ui| {
                                if ui.small_button("x").clicked() {
                                    removed = Some(*item);
                                }
                                ui.label(name.as_str());
                            });
                        }
                    });
                egui::CollapsingHeader::new(Msg::PlEditSheet.tr(lang))
                    .default_open(true)
                    .show(ui, |ui| {
                        let name_of = |i: usize| {
                            choices
                                .get(i)
                                .or_else(|| choices.last())
                                .map(|(_, n)| n.clone())
                                .unwrap_or_default()
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(Msg::PlViewOne.tr(lang));
                            egui::ComboBox::from_id_salt("plans_view")
                                .selected_text(name_of(form.view))
                                .show_ui(ui, |ui| {
                                    for (i, (_, n)) in choices.iter().enumerate() {
                                        ui.selectable_value(&mut form.view, i, n);
                                    }
                                });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut form.date)
                                    .hint_text(Msg::TbDate.tr(lang))
                                    .desired_width(70.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut form.description)
                                    .hint_text(Msg::PlDescription.tr(lang))
                                    .desired_width(130.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut form.author)
                                    .hint_text(Msg::TbAuthor.tr(lang))
                                    .desired_width(70.0),
                            );
                            if ui.button(Msg::PlAddRevision.tr(lang)).clicked() {
                                form_action = Some(FormAction::Revision);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(Msg::PlAddDims.tr(lang)).clicked() {
                                form_action = Some(FormAction::Dims);
                            }
                            if ui.button(Msg::PlAddDimsAll.tr(lang)).clicked() {
                                form_action = Some(FormAction::DimsAll);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let shown = kinds
                                .get(form.kind)
                                .or_else(|| kinds.first())
                                .map_or("-", |k| k.name());
                            egui::ComboBox::from_id_salt("plans_kind")
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    for (i, k) in kinds.iter().enumerate() {
                                        ui.selectable_value(&mut form.kind, i, k.name());
                                    }
                                });
                            ui.add(
                                egui::TextEdit::singleline(&mut form.position)
                                    .hint_text(Msg::PlPosition.tr(lang))
                                    .desired_width(80.0),
                            );
                            if ui
                                .add_enabled(
                                    !kinds.is_empty(),
                                    egui::Button::new(Msg::PlAddSection.tr(lang)),
                                )
                                .clicked()
                            {
                                form_action = Some(FormAction::Section);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut form.steps)
                                    .hint_text(Msg::PlSteps.tr(lang))
                                    .desired_width(160.0),
                            );
                            if ui
                                .add_enabled(
                                    !kinds.is_empty(),
                                    egui::Button::new(Msg::PlAddBrokenSection.tr(lang)),
                                )
                                .clicked()
                            {
                                form_action = Some(FormAction::BrokenSection);
                            }
                            if ui
                                .add_enabled(
                                    !kinds.is_empty(),
                                    egui::Button::new(Msg::PlAddHalfSection.tr(lang)),
                                )
                                .clicked()
                            {
                                form_action = Some(FormAction::HalfSection);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut form.text)
                                    .hint_text(Msg::PlText.tr(lang))
                                    .desired_width(200.0),
                            );
                            if ui.button(Msg::PlAddNote.tr(lang)).clicked() {
                                form_action = Some(FormAction::Note);
                            }
                            if ui.button(Msg::PlAddChain.tr(lang)).clicked() {
                                form_action = Some(FormAction::Chain);
                            }
                            for (label, what, how) in [
                                (Msg::PlSetField, FormAction::Field, "title=Bracket"),
                                (
                                    Msg::PlSetPart,
                                    FormAction::Part,
                                    "part: material; description",
                                ),
                                (Msg::PlAddBalloon, FormAction::Balloon, "part"),
                                (Msg::PlSetTol, FormAction::Tolerance, "d1: +0.1 -0.05"),
                            ] {
                                if ui.button(label.tr(lang)).on_hover_text(how).clicked() {
                                    form_action = Some(what);
                                }
                            }
                            if ui
                                .button(Msg::PlAddStack.tr(lang))
                                .on_hover_text("NAME: +d1; -d2; min=0.1; max=0.5")
                                .clicked()
                            {
                                form_action = Some(FormAction::Stack);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            // the signs are drawings, so they need no words
                            for (i, glyph) in ["V", "\u{25BD}", "V\u{25CB}"].into_iter().enumerate()
                            {
                                ui.selectable_value(&mut form.machining, i, glyph);
                            }
                            egui::ComboBox::from_id_salt("plans_lay")
                                .selected_text(form.marks.lay.map_or("-", |l| l.name()))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut form.marks.lay, None, "-");
                                    for l in crate::symbols::Lay::ALL {
                                        ui.selectable_value(&mut form.marks.lay, Some(l), l.name());
                                    }
                                });
                            ui.checkbox(&mut form.marks.around, "\u{25CE}");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.marks.allowance)
                                    .hint_text(Msg::PlAllowance.tr(lang))
                                    .desired_width(60.0),
                            );
                            if ui.button(Msg::PlAddRoughness.tr(lang)).clicked() {
                                form_action = Some(FormAction::Roughness);
                            }
                            egui::ComboBox::from_id_salt("plans_weld")
                                .selected_text(
                                    crate::symbols::Weld::ALL
                                        .get(form.weld)
                                        .map_or("-", |w| w.name()),
                                )
                                .show_ui(ui, |ui| {
                                    for (i, w) in crate::symbols::Weld::ALL.iter().enumerate() {
                                        ui.selectable_value(&mut form.weld, i, w.name());
                                    }
                                });
                            ui.checkbox(&mut form.other_side, "\u{21C5}");
                            ui.checkbox(&mut form.all_around, "\u{25CB}");
                            ui.checkbox(&mut form.field, "\u{2691}");
                            ui.checkbox(&mut form.marks.both, "\u{2195}");
                            egui::ComboBox::from_id_salt("plans_contour")
                                .selected_text(form.marks.contour.map_or("-", |c| c.name()))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut form.marks.contour, None, "-");
                                    for c in crate::symbols::Contour::ALL {
                                        ui.selectable_value(
                                            &mut form.marks.contour,
                                            Some(c),
                                            c.name(),
                                        );
                                    }
                                });
                            ui.add(
                                egui::TextEdit::singleline(&mut form.marks.tail)
                                    .hint_text(Msg::PlTail.tr(lang))
                                    .desired_width(70.0),
                            );
                            if ui.button(Msg::PlAddWeld.tr(lang)).clicked() {
                                form_action = Some(FormAction::Weld);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut form.along_u, "u");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.from)
                                    .hint_text(Msg::PlFrom.tr(lang))
                                    .desired_width(70.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut form.to)
                                    .hint_text(Msg::PlTo.tr(lang))
                                    .desired_width(70.0),
                            );
                            if ui.button(Msg::PlAddBreak.tr(lang)).clicked() {
                                form_action = Some(FormAction::Break);
                            }
                            if ui.button("×").clicked() {
                                form_action = Some(FormAction::Unbreak);
                            }
                        });
                    });
            }
            for (title, list) in [
                (Msg::PlViews, &lines.views),
                (Msg::PlDims, &lines.dims),
                (Msg::PlBalloons, &lines.balloons),
                (Msg::PlNotes, &lines.note_items),
                (Msg::PlStacks, &lines.stacks),
                (Msg::PlBomHead, &lines.bom),
                (Msg::TbRevision, &lines.revisions),
            ] {
                if list.is_empty() {
                    continue;
                }
                let name = if title == Msg::PlBomHead {
                    crate::lang::fill(title.tr(lang), &[&list.len().to_string()])
                } else {
                    title.tr(lang).to_string()
                };
                ui.label(egui::RichText::new(name).color(title_colour(ui.visuals())));
                for l in list {
                    ui.label(egui::RichText::new(&l.text).color(tone(l.tone)));
                }
            }
            for l in &lines.notes {
                ui.label(egui::RichText::new(&l.text).color(tone(l.tone)));
            }
            if !lines.layers.is_empty() {
                ui.label(
                    egui::RichText::new(Msg::PlLayers.tr(lang)).color(title_colour(ui.visuals())),
                );
                for l in &lines.layers {
                    let mut visible = l.visible;
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut visible, &l.text).changed() {
                            toggles.push((l.name.clone(), false));
                        }
                        let mut locked = l.locked;
                        if ui.checkbox(&mut locked, Msg::PlLocked.tr(lang)).changed() {
                            toggles.push((l.name.clone(), true));
                        }
                    });
                }
            }
            if !lines.issues.is_empty() {
                ui.label(egui::RichText::new(Msg::PlIssues.tr(lang)).color(warn_ink()));
                for l in &lines.issues {
                    ui.label(egui::RichText::new(&l.text).color(tone(l.tone)));
                }
            } else if has_sheet {
                ui.label(egui::RichText::new(Msg::PlClean.tr(lang)).color(ok_ink()));
            }
            if let Some(eval) = &self.plans.eval {
                let width = ui.available_width().max(120.0);
                let scale = width / eval.scene.width_um as f32;
                let size = Vec2::new(width, eval.scene.height_um as f32 * scale);
                let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
                let rect = response.rect;
                // a dimension line is taken with the pointer and dragged; the distance is worked
                // out by `PlanState`
                let to_sheet = |p: Pos2| -> (i64, i64) {
                    (
                        ((p.x - rect.left()) / scale) as i64,
                        ((rect.bottom() - p.y) / scale) as i64,
                    )
                };
                if let Some(p) = response.interact_pointer_pos() {
                    if response.drag_started() {
                        pointer_events.push((0, to_sheet(p)));
                    } else if response.dragged() {
                        pointer_events.push((1, to_sheet(p)));
                    }
                }
                if response.drag_stopped() {
                    pointer_events.push((2, (0, 0)));
                }
                painter.rect_filled(rect, 0.0, Color32::WHITE);
                let at = |p: (i64, i64)| {
                    Pos2::new(
                        rect.left() + p.0 as f32 * scale,
                        rect.bottom() - p.1 as f32 * scale,
                    )
                };
                for prim in &eval.scene.prims {
                    let Some((hex, _, _)) = eval.scene.layers.get(&prim.layer) else {
                        continue;
                    };
                    let rgb = u32::from_str_radix(hex, 16).unwrap_or(0);
                    let colour = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                    let stroke = Stroke::new(1.0, colour);
                    match &prim.shape {
                        PlanShape::Line { a, b } => {
                            painter.line_segment([at(*a), at(*b)], stroke);
                        }
                        PlanShape::Circle { c, r } => {
                            painter.circle_stroke(at(*c), *r as f32 * scale, stroke);
                        }
                        PlanShape::Arc { c, r, a0, a1 } => {
                            let steps = 24;
                            let points: Vec<Pos2> = (0..=steps)
                                .map(|k| {
                                    let a = (a0 + (a1 - a0) * f64::from(k) / f64::from(steps))
                                        .to_radians();
                                    at((
                                        c.0 + (*r as f64 * a.cos()) as i64,
                                        c.1 + (*r as f64 * a.sin()) as i64,
                                    ))
                                })
                                .collect();
                            painter.add(egui::Shape::line(points, stroke));
                        }
                        PlanShape::Text {
                            at: p,
                            h,
                            text,
                            anchor,
                            ..
                        } => {
                            let align = if *anchor == PlanAnchor::Middle {
                                egui::Align2::CENTER_BOTTOM
                            } else {
                                egui::Align2::LEFT_BOTTOM
                            };
                            let size = (*h as f32 * scale).max(5.0);
                            painter.text(
                                at(*p),
                                align,
                                text,
                                egui::FontId::proportional(size),
                                colour,
                            );
                        }
                    }
                }
            }
        });
        // what was asked is done after the lines are drawn
        for (kind, point) in pointer_events {
            let r = match kind {
                0 => {
                    self.plans.begin_drag(point);
                    Ok(None)
                }
                1 => self.plans.drag_to(point, lang),
                _ => {
                    self.plans.end_drag();
                    Ok(None)
                }
            };
            if let Err(e) = r {
                self.plans.note = Some(PlanState::error_line(&e, lang));
            }
        }
        if let Some(item) = removed {
            if let Err(e) = self.plans.remove(item, lang) {
                self.plans.note = Some(PlanState::error_line(&e, lang));
            }
        }
        if undo {
            if let Err(e) = self.plans.undo(lang) {
                self.plans.note = Some(PlanState::error_line(&e, lang));
            }
        }
        let before = self.plans.plan.clone();
        for (name, lock) in toggles {
            let r = if lock {
                self.plans.toggle_locked(&name, lang)
            } else {
                self.plans.toggle_visible(&name, lang)
            };
            if let Err(e) = r {
                self.plans.note = Some(PlanState::error_line(&e, lang));
            }
        }
        if let Some(fa) = form_action {
            match self.plans_form.apply(&mut self.plans, fa, lang) {
                Ok(l) => self.plans.note = Some(l),
                Err(e) => self.plans.note = Some(PlanState::error_line(&e, lang)),
            }
        }
        let result = match action {
            Some("create") => self.plans.create_sheet(lang),
            Some("refresh") => self.plans.refresh(lang),
            Some("save") => self.win.keep_sheet(&mut self.plans),
            Some("svg") => match self.win.path.clone() {
                Some(path) => self
                    .plans
                    .export_svg_asking(&path.with_extension("svg"), lang),
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(e) = result {
            self.plans.note = Some(PlanState::error_line(&e, lang));
        }
        // a save is where the history of the sheet starts again
        if action != Some("save") {
            self.plans.remember(before);
        }
    }

    /// The sheet of variables as a panel of its own.
    fn panel_variables(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.sheet_body(ui);
        });
    }

    /// The fit report as a panel: the text can be selected and copied.
    fn panel_report(&mut self, ui: &mut egui::Ui) {
        let lang = self.win.lang;
        let text = self.win.report_text();
        let mut copy = false;
        let mut write = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(Msg::ReportCopy.tr(lang)).clicked() {
                copy = true;
            }
            if ui.button(Msg::ExportReport.tr(lang)).clicked() {
                write = true;
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            // a text that is shown and can be selected but not changed
            let mut shown: &str = text.as_str();
            ui.add(
                egui::TextEdit::multiline(&mut shown)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY),
            );
        });
        if copy {
            ui.ctx().copy_text(text);
            self.win.report_copied();
        } else if write {
            self.export_dialog(Format::Report);
        }
    }

    /// Does what a command of the menus says.
    fn run_cmd(&mut self, cmd: Cmd, ctx: &egui::Context) {
        // while a question waits for the person, only leaving the program is listened to
        if (self.asking.is_some() || self.leaving.is_some())
            && !matches!(cmd, Cmd::Std(StdAction::Quit))
        {
            return;
        }
        let sketch = self.workspace == StartView::Sketch;
        match cmd {
            Cmd::Std(StdAction::New) => self.leave(leave::Leave::New, ctx),
            Cmd::Std(StdAction::Open) => self.leave(leave::Leave::Open, ctx),
            Cmd::Std(StdAction::Save) => {
                if sketch {
                    self.save_sketch_or_ask();
                } else if !self.win.read_only {
                    self.save_or_ask();
                }
            }
            Cmd::Std(StdAction::SaveAs) => {
                if sketch {
                    self.save_sketch_dialog();
                } else if !self.win.read_only {
                    self.save_dialog();
                }
            }
            Cmd::Std(StdAction::Undo) => {
                if sketch {
                    self.sketch.undo();
                } else {
                    self.win.undo();
                }
            }
            Cmd::Std(StdAction::Redo) => {
                if sketch {
                    self.sketch.redo();
                } else {
                    self.win.redo();
                }
            }
            Cmd::Std(StdAction::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Std(_) => {}
            Cmd::OpenLibrary => self.open_library_dialog(),
            Cmd::ImportDxf => self.panels.open = Some(Panel::ImportDxf),
            Cmd::SuiteOpen => self.leave(leave::Leave::SuiteOpen, ctx),
            Cmd::SuiteSave => self.suite_save(),
            Cmd::SuiteSaveAs => self.suite_dialog(SuiteAsk::SaveAs),
            Cmd::SuiteImport => self.suite_dialog(SuiteAsk::Import),
            Cmd::SuiteBranches => self.branches = Some(self.read_branches()),
            Cmd::SuiteTexts => self.open_texts(),
            Cmd::SuiteSign => self.open_signing(),
            Cmd::ViewFile => self.suite_dialog(SuiteAsk::ViewFile),
            Cmd::SuiteBoard => self.suite_board(),
            Cmd::SuiteCheck => self.suite_work(BoardWork::CheckFit),
            Cmd::SuiteOpenings => self.suite_work(BoardWork::CutOpenings),
            Cmd::SuiteHandBack => self.suite_work(BoardWork::HandBack),
            Cmd::CheckSketch => self.check_sketch(),
            Cmd::Variants => self.open_variants(),
            Cmd::Export(format) => self.export_dialog(format),
            Cmd::FitReport => self.report_open = true,
            Cmd::EditModel => {
                self.workspace = StartView::Model;
                for p in [
                    dockui::id::VIEW3D,
                    dockui::id::MODEL_TREE,
                    dockui::id::PROPERTIES,
                ] {
                    self.pending_dock.push(DockAction::ShowPanel(p.to_string()));
                    self.pending_active.push(p);
                }
            }
            Cmd::EditSketch => {
                self.workspace = StartView::Sketch;
                for p in [
                    dockui::id::SKETCH,
                    dockui::id::SKETCH_TOOLS,
                    dockui::id::CONSTRAINTS,
                    dockui::id::DIMENSIONS,
                ] {
                    self.pending_dock.push(DockAction::ShowPanel(p.to_string()));
                    self.pending_active.push(p);
                }
            }
            Cmd::KeepSketch => self.keep_sketch(),
            Cmd::ShowDrawings => {
                self.pending_dock
                    .push(DockAction::ShowPanel(dockui::id::DRAWING.to_string()));
                self.pending_active.push(dockui::id::DRAWING);
            }
            Cmd::FitView => {
                if sketch {
                    self.sketch.fit();
                } else {
                    self.win.control_mut(ViewKind::Iso).reset();
                    self.win.control_mut(ViewKind::Plan).reset();
                }
            }
            Cmd::Report(panel) => self.panels.open = Some(panel),
            Cmd::Language(lang) => self.choose_language(lang),
            Cmd::Theme(mode) => self.choose_look(ctx, mode),
            Cmd::UpdateNotice => self.turn_notice(),
        }
    }

    /// The entry that saves the suite project: into its file, or a name is asked for.
    fn suite_save(&mut self) {
        let file = suitewin::current_file(&self.win);
        if file.is_some_and(|file| self.ask_first(Write::Save(file))) {
            return;
        }
        match suitewin::save(&mut self.win) {
            Saved::NeedsName => self.suite_dialog(SuiteAsk::SaveAs),
            Saved::Written(written) => {
                if let Some(path) = self.win.path.as_ref().filter(|_| written) {
                    self.recent_added.push(path.display().to_string());
                }
                self.refresh_branches();
            }
        }
    }

    /// Keeps the sketch in the project under the name typed.
    fn keep_sketch(&mut self) {
        if self.win.read_only {
            return;
        }
        if let Some(kept) = self.sketch.sketch_for_project() {
            if self.win.keep_sketch(kept) {
                self.sketch.mark_kept();
                // what came encrypted stays so, whichever of the two took it from the other
                let sealed = self.win.from_encrypted || self.sketch.from_encrypted;
                self.win.from_encrypted = sealed;
                self.sketch.from_encrypted = sealed;
            } else {
                // refused by the model: the sketch panel says why and keeps its unsaved mark
                self.sketch.status = self.win.status.clone();
            }
        }
    }

    /// Changes the look of the window and keeps the choice for the next time.
    fn choose_look(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        apply_look(ctx, mode);
        let Some(path) = self.theme_path.as_ref() else {
            return;
        };
        if let Err(e) = themefile::save(path, mode) {
            self.win.status = Status::Error(CadError::Io(format!("{}: {e}", path.display())));
        }
    }

    /// Changes the language of the window and keeps the choice for the next time.
    fn choose_language(&mut self, lang: Lang) {
        self.win.lang = lang;
        let Some(path) = self.language_path.as_ref() else {
            return;
        };
        if let Err(e) = themefile::save_language(path, lang) {
            self.win.status = Status::Error(CadError::Io(format!("{}: {e}", path.display())));
        }
    }

    /// Keeps the arrangement of the panels in the settings file, when the person gave one (a
    /// picture keeps nothing).
    fn save_layout(&mut self, pairs: &[(String, String)]) {
        if self.shot.is_some() {
            return;
        }
        let Some(path) = self.config_path.clone() else {
            return;
        };
        // a settings file that cannot be read is left alone: writing it would keep the panels and lose the rest
        let text = match toolbox::read_settings(&path) {
            Ok(text) => text,
            Err(e) => {
                self.win.status = Status::Error(CadError::Io(e));
                return;
            }
        };
        let merged = dockui::with_dock_section(&text, pairs);
        if let Err(e) = crate::store::save_atomic(&path, merged.as_bytes(), 0) {
            self.win.status = Status::Error(e);
        }
    }
}

/// The window: the frame of the suite with the panels of the program in it and the menu bar above.
struct Shell {
    app: Rc<RefCell<App>>,
    dock: Dock,
    bar: MenuBar<Cmd>,
    watch: LayoutWatch,
    /// How many frames were drawn, so the arrangement is looked at a few times a second and not at
    /// every frame.
    ticks: u32,
}

/// How a panel of the window is drawn: with the program and the room the frame gives it.
type PanelDraw = fn(&mut App, &mut egui::Ui);

/// How often the arrangement of the panels is compared with what was written, in frames.
const LAYOUT_CHECK_EVERY: u32 = 20;

impl Shell {
    /// `window`: the workspace the window opens in (`--window`), `settings`: the text of the
    /// settings file that holds the arrangement.
    fn new(mut app: App, window: Option<&str>, settings: &str, config: Option<PathBuf>) -> Shell {
        let lang = app.win.lang;
        let start_sketch = app.workspace == StartView::Sketch;
        app.config_path = config;
        let app = Rc::new(RefCell::new(app));
        let mut dock = Dock::new(dockui::defs(), dockui::workspaces());
        let draw: [(&str, PanelDraw); 13] = [
            (dockui::id::VIEW3D, App::panel_view3d),
            (dockui::id::MODEL_TREE, App::panel_model_tree),
            (dockui::id::PROPERTIES, App::panel_properties),
            (dockui::id::TASKS, App::panel_tasks),
            (dockui::id::REPORT, App::panel_report),
            (dockui::id::CONSOLE, App::panel_console),
            (dockui::id::VARIABLES, App::panel_variables),
            (dockui::id::SKETCH, App::panel_sketch),
            (dockui::id::SKETCH_TOOLS, App::panel_sketch_tools),
            (dockui::id::CONSTRAINTS, App::panel_constraints),
            (dockui::id::DIMENSIONS, App::panel_dimensions),
            (dockui::id::DRAWING, App::panel_drawing),
            (dockui::id::ATTACHMENTS, App::panel_attachments),
        ];
        for (name, f) in draw {
            let a = app.clone();
            dock.register(name, move |ui| f(&mut a.borrow_mut(), ui));
        }
        dock.load_config(&dockui::dock_text_of(settings));
        dock.set_language(dockui::view_lang(lang));
        if let Some(w) = window {
            let _ = dock.apply(DockAction::SwitchWorkspace(w.to_string()));
        }
        if start_sketch {
            for p in [dockui::id::SKETCH, dockui::id::SKETCH_TOOLS] {
                let _ = dock.apply(DockAction::ShowPanel(p.to_string()));
                let _ = dock.core_mut().layout_mut().set_active(p);
            }
        }
        let watch = LayoutWatch::new(&dock.core().config_pairs());
        let mut bar = menu_bar_with_notice();
        let frame = userkeys::frame_keys(&dockui::dock_text_of(settings));
        let refused = userkeys::apply(&mut bar, &userkeys::lines_of(settings), &frame);
        if let Some(first) = refused.first() {
            app.borrow_mut().win.status =
                Status::Problem(first.why.msg(), vec![first.line.clone()]);
        }
        for r in &refused {
            eprintln!("warning: {}", fill(r.why.msg().tr(lang), &[&r.line]));
        }
        Shell {
            app,
            dock,
            bar,
            watch,
            ticks: 0,
        }
    }

    /// What the program says about itself in the window «About».
    fn about() -> AboutInfo {
        AboutInfo {
            app_name: "EH3D-PHOENIX-CAD".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            license: "GPL-3.0-or-later".to_string(),
            extra: Vec::new(),
        }
    }

    /// Does what was chosen in the menus and what the menus asked of the frame, and keeps the
    /// list of recent files.
    fn after(&mut self, chosen: Option<MenuChosen<Cmd>>, ctx: &egui::Context) {
        let mut app = self.app.borrow_mut();
        match chosen {
            Some(MenuChosen::App(cmd)) => app.run_cmd(cmd, ctx),
            Some(MenuChosen::Recent(path)) => {
                let path = PathBuf::from(path);
                if !path.exists() {
                    // a file that is gone is taken out of the list
                    let gone = path.display().to_string();
                    self.dock.core_mut().recent_mut().remove(&gone);
                }
                app.leave(leave::Leave::File(path), ctx);
            }
            Some(MenuChosen::Dock(_)) | None => {}
        }
        for action in std::mem::take(&mut app.pending_dock) {
            let _ = self.dock.apply(action);
        }
        for id in std::mem::take(&mut app.pending_active) {
            let _ = self.dock.core_mut().layout_mut().set_active(id);
        }
        for path in std::mem::take(&mut app.recent_added) {
            self.dock.core_mut().recent_mut().push(&path);
        }
        app.recent_suite = suitewin::recent_projects(self.dock.core().recent().items());
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl Shell {
    /// One frame of the window.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // the passwords of encrypted branches live in memory only while the window is open
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.app.borrow_mut().may_close() {
                self.app.borrow_mut().close_copies();
                crate::eh3dfile::forget_all();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        let (lang, facts) = {
            let mut app = self.app.borrow_mut();
            app.begin_frame(&ctx);
            (app.win.lang, app.menu_facts())
        };
        self.dock.set_language(dockui::view_lang(lang));
        self.dock.set_about(Shell::about());
        self.dock.set_brand(dockui::about_brand());
        let mut ticked = dockui::checks(lang);
        ticked.extend(dockui::theme_checks(look()));
        let notice_on = self
            .app
            .borrow()
            .notice
            .as_ref()
            .is_some_and(Notifier::enabled);
        ticked.push((NOTICE_ENTRY.to_string(), notice_on));
        self.dock
            .set_menu_state(dockui::disabled_entries(&facts), ticked);
        // the menu bar, then the name of the file, then the panels
        let mut chosen = None;
        egui::Panel::top("menu").show(ui, |ui| {
            chosen = self.dock.menu_bar(ui, &self.bar);
        });
        let tool = {
            let mut app = self.app.borrow_mut();
            let tool = app.tool_strip(ui);
            app.status_strip(ui);
            app.notice_strip(ui);
            tool
        };
        let chosen = chosen.or_else(|| tool.map(MenuChosen::App));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.dock.show(ui));
        self.after(chosen, &ctx);
        self.app.borrow_mut().finish_frame(&ctx);
        // the arrangement is kept in the settings file when it changed
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(LAYOUT_CHECK_EVERY) {
            let pairs = self.dock.core().config_pairs();
            if self.watch.changed(&pairs) {
                self.app.borrow_mut().save_layout(&pairs);
            }
        }
    }
}

/// The icon of the program for the window, from the file of the brand.
fn window_icon() -> Option<egui::IconData> {
    let bytes: &[u8] = include_bytes!("../../../images/brand/icon-256.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buf.truncate(info.buffer_size());
    Some(egui::IconData {
        rgba: buf,
        width: info.width,
        height: info.height,
    })
}

/// The fonts of the system that draw Japanese and Chinese are added to the ones of egui, which
/// have no such letters.
fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/YuGothM.ttc",
        "C:/Windows/Fonts/meiryo.ttc",
        "C:/Windows/Fonts/simsun.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/System/Library/Fonts/PingFang.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("cjk".into(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Monospace, FontFamily::Proportional] {
                fonts.families.entry(family).or_default().push("cjk".into());
            }
            ctx.set_fonts(fonts);
            return;
        }
    }
}

/// Sets the look of the whole window.
fn apply_theme(ctx: &egui::Context, theme: ShotTheme) {
    apply_look(ctx, theme_mode(theme));
}

fn apply_look(ctx: &egui::Context, mode: ThemeMode) {
    LIGHT.store(mode == ThemeMode::Light, Ordering::Relaxed);
    style::apply(ctx, Phoenix::Cad, mode);
}

/// The theme Forge, the one the window starts with, is the dark look of the programs.
fn theme_mode(theme: ShotTheme) -> ThemeMode {
    match theme {
        ShotTheme::Forge | ShotTheme::Dark => ThemeMode::Dark,
        ShotTheme::Light => ThemeMode::Light,
    }
}

/// The drawing of a tool of the sketch.
fn tool_icon(tool: Tool) -> Icon {
    match tool {
        Tool::Select => Icon::Select,
        Tool::Point => Icon::Point,
        Tool::Line => Icon::Segment,
        Tool::Polyline => Icon::Polyline,
        Tool::Rectangle => Icon::Rectangle,
        Tool::Circle => Icon::Circle,
        Tool::Arc => Icon::Arc,
        Tool::Ellipse => Icon::Circle,
        Tool::Spline => Icon::Arc,
        Tool::Tangent => Icon::Tangent,
    }
}

/// The drawing of a constraint.
fn constraint_icon(tool: ConstraintTool) -> Icon {
    match tool {
        ConstraintTool::Coincident => Icon::Coincident,
        ConstraintTool::PointOnObject => Icon::OnObject,
        ConstraintTool::Horizontal => Icon::Horizontal,
        ConstraintTool::Vertical => Icon::Vertical,
        ConstraintTool::Parallel => Icon::Parallel,
        ConstraintTool::Perpendicular => Icon::Perpendicular,
        ConstraintTool::Tangent => Icon::Tangent,
        ConstraintTool::Equal => Icon::Equal,
        ConstraintTool::Collinear => Icon::Collinear,
        ConstraintTool::Concentric => Icon::Concentric,
        ConstraintTool::Symmetric => Icon::Symmetric,
        ConstraintTool::Midpoint => Icon::Midpoint,
        ConstraintTool::Equidistant => Icon::Equidistant,
        ConstraintTool::EqualAngle => Icon::EqualAngle,
        ConstraintTool::Proportional => Icon::Ratio,
        ConstraintTool::Bisector => Icon::Bisector,
        ConstraintTool::Fixed => Icon::Fixed,
    }
}

/// The drawing of a dimension.
fn dimension_icon(tool: DimTool) -> Icon {
    match tool {
        DimTool::Distance => Icon::DimDistance,
        DimTool::DistanceX => Icon::DimX,
        DimTool::DistanceY => Icon::DimY,
        DimTool::Length => Icon::DimLength,
        DimTool::Radius | DimTool::SemiAxisFirst | DimTool::SemiAxisSecond => Icon::DimRadius,
        DimTool::Diameter => Icon::DimDiameter,
        DimTool::Angle => Icon::DimAngle,
        DimTool::LineAngle => Icon::DimLineAngle,
        DimTool::PointLine => Icon::DimPointLine,
    }
}

/// The word for what a variable holds.
fn var_kind_msg(kind: VarKind) -> Msg {
    match kind {
        VarKind::Length => Msg::VarKindLength,
        VarKind::Number => Msg::VarKindNumber,
        VarKind::Angle => Msg::VarKindAngle,
    }
}

/// The colour of the titles and highlighted names of the window: the one of the program (ice
/// blue), in the tone that reads on every ground of these visuals, light or dark. Amber is left to
/// warnings.
fn title_colour(visuals: &egui::Visuals) -> Color32 {
    let [r, g, b] = eh3d_dock::gui::accents_of(Phoenix::Cad, visuals).link;
    Color32::from_rgb(r, g, b)
}

/// [`title_colour`] for the titles painted on the canvas of the drawings, which keeps its dark
/// ground in every theme.
fn canvas_title_colour() -> Color32 {
    let ground = [BACKGROUND.r(), BACKGROUND.g(), BACKGROUND.b()];
    let [r, g, b] = palette::readable(Phoenix::Cad.tones().main, ground);
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
fn theme_visuals(theme: ShotTheme) -> egui::Visuals {
    style::visuals(Phoenix::Cad, theme_mode(theme))
}

/// What the window needs to start.
pub struct Start {
    /// The language of the texts.
    pub lang: Lang,
    /// The settings of the library.
    pub settings: Settings,
    /// The settings of the window.
    pub ui: UiSettings,
    /// The settings of the solver of the sketch.
    pub solver: SketchSettings,
    /// The settings of the sketch window.
    pub sketch_ui: SketchUiSettings,
    /// A project to open at once.
    pub project: Option<PathBuf>,
    /// A sketch file to open at once.
    pub sketch: Option<PathBuf>,
    /// The part of the window that shows first.
    pub view: StartView,
    /// The workspace of the frame that the window opens in; none takes the one of the settings
    /// file.
    pub window: Option<&'static str>,
    /// The settings file given with `--config`, where the arrangement of the panels is kept.
    pub config: Option<PathBuf>,
    /// A 3D file or a flat drawing of another program to look at as the window opens.
    pub viewer: Option<PathBuf>,
    /// The axis along which that file is cut at its middle as it opens.
    pub viewer_cut: Option<usize>,
    /// How the plane of that cut leans from the axis, in degrees.
    pub viewer_tilt: [i8; 2],
    /// The window that signs the project of the suite opens with the window.
    pub sign_window: bool,
    /// What a picture shows unfolded (`--show`).
    pub show: Option<String>,
}

/// Opens what the command line asked to see besides the project.
fn open_asked(app: &mut App, viewer: Option<PathBuf>, cut: Option<(usize, [i8; 2])>, sign: bool) {
    if let Some(file) = viewer {
        app.open_viewer(crate::modelview::Origin::File(file));
        if let Some((axis, tilt)) = cut {
            app.cut_viewer(axis, tilt.map(f64::from));
        }
    }
    if sign {
        app.open_signing();
    }
}

fn make_window(start: Start) -> Result<(Window, SketchEditor, StartView), String> {
    let mut sketch = SketchEditor::new(
        start.lang,
        start.settings.clone(),
        start.solver.clone(),
        start.sketch_ui,
    );
    let mut win = Window::new(start.lang, start.settings, start.ui).map_err(|e| e.to_string())?;
    win.sketch_settings = start.solver;
    if let Some(path) = &start.config {
        win.use_history_config(path)?;
        win.use_sheet_config(path)?;
    }
    if let Some(path) = start.project {
        // a file of the suite opens as it does from the menu, signatures told
        suitewin::open_any(&mut win, &path);
    }
    sketch.set_variables(&win.mech.vars);
    if let Some(path) = &start.sketch {
        sketch.open_file(path);
    } else if let Some(first) = win.mech.sketches.first() {
        // the sketches of a project are in its file; the one next to it is only an import
        sketch.load_from_project(first.clone());
        sketch.from_encrypted = win.from_encrypted;
    } else if start.view == StartView::Sketch {
        // the sketch of a project is the file next to it
        let next_to = win.path.as_deref().map(sketch_file::sibling_path);
        if let Some(path) = next_to.filter(|p| p.is_file()) {
            sketch.open_file(&path);
        }
    }
    Ok((win, sketch, start.view))
}

/// Opens the window. A project given here is opened at once.
pub fn run(start: Start) -> Result<(), String> {
    let (size, minimum) = (start.ui.window_size, start.ui.window_min);
    let (window, config) = (start.window, start.config.clone());
    let cut = start.viewer_cut.map(|axis| (axis, start.viewer_tilt));
    let (viewer, sign) = (start.viewer.clone(), start.sign_window);
    let settings = config
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let (win, sketch, view) = make_window(start)?;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([size.0 as f32, size.1 as f32])
        .with_min_inner_size([minimum.0 as f32, minimum.1 as f32])
        .with_title("EH3D-PHOENIX-CAD");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "EH3D-PHOENIX-CAD",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, ShotTheme::Forge);
            let mut app = App::new(win, sketch, view);
            // the look chosen the last time
            app.theme_path = themefile::for_user();
            if let Some(mode) = app.theme_path.as_deref().and_then(themefile::load) {
                apply_look(&cc.egui_ctx, mode);
            }
            app.language_path = themefile::language_for_user();
            // the copies of drawings without a file go to the folder of the user too
            let folder = eh3d_dock::recent_store::user_dir(&|name| std::env::var(name).ok())
                .map(|dir| dir.join(crate::autosave::FOLDER));
            app.autosave = Some(crate::autosave::Autosave::new(folder));
            // the path of the signing key used last lives in the folder of the user too
            app.key_store = KeyStore::for_user(Phoenix::Cad);
            open_asked(&mut app, viewer, cut, sign);
            let mut notice = Notifier::new(THIS_PROGRAM);
            // nothing is asked while the notice is off
            notice.start();
            app.notice = Some(notice);
            let mut shell = Shell::new(app, window, &settings, config);
            // the list of recent projects lives in the folder of the user, with or without `--config`
            shell.dock.keep_user_recent(Phoenix::Cad);
            Ok(Box::new(shell))
        }),
    )
    .map_err(|e| e.to_string())
}

/// The language chosen in the window the last time, when one was chosen.
pub fn saved_language() -> Option<Lang> {
    themefile::language_for_user().and_then(|p| themefile::load_language(&p))
}

/// How the picture mode ended: nothing yet, the file was written, or the reason it was not.
type ShotOutcome = Arc<Mutex<Option<Result<(), String>>>>;

/// The picture being taken.
struct ShotState {
    request: ShotRequest,
    frame: u32,
    outcome: ShotOutcome,
}

impl App {
    /// Counts the frames, asks for the picture after the frames waited, writes it and closes the
    /// window when it is written or when it does not come.
    fn shot_tick(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        shot.frame += 1;
        ctx.request_repaint();
        let due = 3 + shot.request.wait;
        let finished = match shot.outcome.lock() {
            Ok(slot) => slot.is_some(),
            Err(_) => true,
        };
        if finished {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if shot.frame == due {
            let (output, replace) = (shot.request.output.clone(), shot.request.replace);
            let (outcome, repaint) = (shot.outcome.clone(), ctx.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let result = save_shot_png(&image, &output, replace);
                    if let Ok(mut slot) = outcome.lock() {
                        *slot = Some(result);
                    }
                    repaint.request_repaint();
                }),
            ));
        } else if shot.frame > due + PATIENCE_FRAMES {
            if let Ok(mut slot) = shot.outcome.lock() {
                *slot = Some(Err(
                    "the picture did not come back from the window".to_owned()
                ));
            }
        }
    }
}

/// Writes the picture the window gave back as a PNG file, a new file unless `replace` is true.
fn save_shot_png(image: &egui::ColorImage, path: &Path, replace: bool) -> Result<(), String> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true);
    if replace {
        open.create(true).truncate(true);
    } else {
        open.create_new(true);
    }
    let file = open
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        image.size[0] as u32,
        image.size[1] as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let data: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    writer.write_image_data(&data).map_err(|e| e.to_string())?;
    // the end of the file is written here, so that a failure is reported and not lost in a drop
    writer.finish().map_err(|e| e.to_string())
}

/// Opens the window at the size asked, shows the project, saves the picture as the request says
/// and closes by itself. The window keeps no settings. The answer is the reason when the picture
/// could not be written.
pub fn run_shot(start: Start, request: ShotRequest) -> Result<(), String> {
    if !request.replace && request.output.exists() {
        return Err(format!(
            "{} exists; give --replace to write over it",
            request.output.display()
        ));
    }
    let folder = request
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf);
    if folder.is_some_and(|dir| !dir.is_dir()) {
        return Err(format!(
            "the folder of {} does not exist",
            request.output.display()
        ));
    }
    let missing = start
        .project
        .iter()
        .chain(start.sketch.iter())
        .chain(start.viewer.iter())
        .find(|f| !f.is_file());
    if let Some(missing) = missing {
        return Err(format!("{} is not a file", missing.display()));
    }
    let (window, config) = (start.window, start.config.clone());
    let cut = start.viewer_cut.map(|axis| (axis, start.viewer_tilt));
    let (viewer, sign) = (start.viewer.clone(), start.sign_window);
    let show = start.show.clone();
    let settings = config
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let (win, sketch, view) = make_window(start)?;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([request.size.0 as f32, request.size.1 as f32])
        .with_title("EH3D-PHOENIX-CAD");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let outcome: ShotOutcome = Arc::new(Mutex::new(None));
    let outcome_for_app = outcome.clone();
    let theme = request.theme;
    eframe::run_native(
        "EH3D-PHOENIX-CAD",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, theme);
            let mut app = App::new(win, sketch, view);
            open_asked(&mut app, viewer, cut, sign);
            app.settle_viewer();
            app.show(show);
            app.shot = Some(ShotState {
                request,
                frame: 0,
                outcome: outcome_for_app,
            });
            Ok(Box::new(Shell::new(app, window, &settings, config)))
        }),
    )
    .map_err(|e| e.to_string())?;
    let taken = outcome.lock().map_err(|e| e.to_string())?.take();
    match taken {
        Some(result) => result,
        None => Err("the window closed before the picture was taken".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_of_the_attachments_follows_the_suite_file_and_the_settings_of_the_window() {
        let mut ui_settings = UiSettings::defaults();
        assert!(ui_settings.attachments.apply("attachments.max_mb", "16"));
        let win = Window::new(Lang::En, crate::config::Settings::defaults(), ui_settings).unwrap();
        let sketch = SketchEditor::new(
            Lang::En,
            crate::config::Settings::defaults(),
            SketchSettings::defaults(),
            SketchUiSettings::defaults(),
        );
        let mut app = App::new(win, sketch, StartView::Model);
        let folder =
            std::env::temp_dir().join(format!("phoenix-cad-attach-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("box.eh3d");
        let _ = std::fs::remove_file(&file);
        assert!(suitewin::save_as(&mut app.win, &file, false));
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            app.begin_frame(&ctx);
            app.panel_attachments(ui);
        });
        out.drop_without_applying_deltas();
        assert_eq!(app.attachments.model.project(), Some(file.as_path()));
        assert_eq!(
            app.attachments.limits().attachments.max_attachment_bytes,
            16 << 20
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A frame of the question alone, with one key pressed (or none).
    fn consent_frame(app: &mut App, ctx: &egui::Context, key: Option<egui::Key>) {
        let mut input = egui::RawInput::default();
        if let Some(key) = key {
            input.events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let out = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            app.consent_window(&ctx);
        });
        out.drop_without_applying_deltas();
    }

    #[test]
    fn a_write_that_removes_a_signature_waits_and_enter_and_escape_write_nothing() {
        let win = Window::new(
            Lang::En,
            crate::config::Settings::defaults(),
            UiSettings::defaults(),
        )
        .unwrap();
        let sketch = SketchEditor::new(
            Lang::En,
            crate::config::Settings::defaults(),
            SketchSettings::defaults(),
            SketchUiSettings::defaults(),
        );
        let mut app = App::new(win, sketch, StartView::Model);
        let folder =
            std::env::temp_dir().join(format!("phoenix-cad-consent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("box.eh3d");
        let key = folder.join("mine.key");
        crate::signing::new_key(&key).unwrap();
        assert!(suitewin::save_as(&mut app.win, &file, false));
        crate::signing::sign(&file, &key, &crate::signing::Request::own()).unwrap();
        let before = std::fs::read(&file).unwrap();
        let ctx = egui::Context::default();

        app.save_or_ask();
        assert!(app.asking.is_some());
        consent_frame(&mut app, &ctx, None);
        consent_frame(&mut app, &ctx, Some(egui::Key::Enter));
        consent_frame(&mut app, &ctx, None);
        assert!(app.asking.is_some(), "Enter does not answer");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        // no command goes behind the question
        app.run_cmd(Cmd::Std(StdAction::New), &ctx);
        assert_eq!(app.win.path.as_deref(), Some(file.as_path()));
        consent_frame(&mut app, &ctx, Some(egui::Key::Escape));
        assert!(app.asking.is_none(), "Escape says no");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        app.confirm_write();
        assert_eq!(std::fs::read(&file).unwrap(), before);

        // every other entry that writes asks too, and agreeing does it
        app.suite_work(BoardWork::HandBack);
        assert!(app.asking.is_some());
        app.suite_board();
        assert!(app.asking.is_some());
        app.asking = None;
        app.suite_save();
        assert!(app.asking.is_some());
        app.confirm_write();
        assert!(app.asking.is_none());
        assert!(matches!(
            app.win.status,
            Status::Done(Msg::SignatureRemoved, _)
        ));
        // with no signature left there is nothing to ask
        app.suite_save();
        assert!(app.asking.is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_sketch_the_project_refuses_stays_unsaved() {
        let win = Window::new(
            Lang::En,
            crate::config::Settings::defaults(),
            UiSettings::defaults(),
        )
        .unwrap();
        let sketch = SketchEditor::new(
            Lang::En,
            crate::config::Settings::defaults(),
            SketchSettings::defaults(),
            SketchUiSettings::defaults(),
        );
        let mut app = App::new(win, sketch, StartView::Sketch);
        app.win.sketch_settings.max_sketches = 0;
        app.sketch.dirty = true;
        app.keep_sketch();
        assert!(app.sketch.dirty && app.sketch.status.is_problem());
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_left_as_it_is_by_the_layout() {
        let win = Window::new(
            Lang::En,
            crate::config::Settings::defaults(),
            UiSettings::defaults(),
        )
        .unwrap();
        let sketch = SketchEditor::new(
            Lang::En,
            crate::config::Settings::defaults(),
            SketchSettings::defaults(),
            SketchUiSettings::defaults(),
        );
        let mut app = App::new(win, sketch, StartView::Sketch);
        let path =
            std::env::temp_dir().join(format!("phoenix-cad-layout-{}.ini", std::process::id()));
        let bytes = b"language = es\n\xff\xfe\n";
        std::fs::write(&path, bytes).unwrap();
        app.config_path = Some(path.clone());
        app.save_layout(&[("dock.layout".to_string(), "x".to_string())]);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_name_typed_to_save_gets_the_extension_of_the_projects_or_of_the_sketches() {
        let with_extension = |name: &str| with_extension_of(name, &PROJECT_EXTENSIONS);
        assert_eq!(with_extension("box"), "box.phoenixproj");
        assert_eq!(with_extension(" box.phoenixproj "), "box.phoenixproj");
        assert_eq!(with_extension("BOX.PHOENIXPROJ"), "BOX.PHOENIXPROJ");
        assert_eq!(with_extension("box.txt"), "box.txt.phoenixproj");
        let sketch = |name: &str| with_extension_of(name, &SKETCH_EXTENSIONS);
        assert_eq!(sketch("plate"), "plate.phoenixsketch");
        assert_eq!(sketch("plate.phoenixsketch"), "plate.phoenixsketch");
        assert_eq!(
            sketch("plate.phoenixproj"),
            "plate.phoenixproj.phoenixsketch"
        );
    }

    #[test]
    fn every_kind_of_stroke_of_the_sketch_has_a_colour_and_a_width() {
        use SketchStroke::*;
        for stroke in [
            GridMinor,
            GridMajor,
            Axis,
            Normal,
            Construction,
            Selected,
            Related,
            Conflict,
            Redundant,
            Preview,
            Dimension,
            Marker,
        ] {
            let (_, width) = sketch_style(stroke);
            assert!(width > 0.0, "{stroke:?}");
        }
        assert_ne!(tone_colour(Tone::Green), tone_colour(Tone::Red));
        assert_ne!(tone_colour(Tone::Amber), tone_colour(Tone::Red));
    }

    #[test]
    fn titles_take_the_colour_of_the_program_and_read_in_every_theme() {
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        for theme in [ShotTheme::Forge, ShotTheme::Dark, ShotTheme::Light] {
            let v = theme_visuals(theme);
            let title = title_colour(&v);
            assert_ne!(title, ACCENT);
            assert!(title.b() > title.r(), "{theme:?}: not a blue");
            for ground in [v.panel_fill, v.window_fill, v.extreme_bg_color] {
                let contrast = palette::contrast(rgb(title), rgb(ground));
                assert!(contrast >= palette::TEXT_CONTRAST, "{theme:?}: {contrast}");
            }
        }
        let canvas = canvas_title_colour();
        assert!(palette::contrast(rgb(canvas), rgb(BACKGROUND)) >= palette::TEXT_CONTRAST);
        // what asks for attention stays amber
        assert_eq!(tone_colour(Tone::Amber), ACCENT);
    }

    #[test]
    fn the_selection_is_drawn_last() {
        let kinds = [
            Kind::LidPlane,
            Kind::Cavity,
            Kind::Outer,
            Kind::Board,
            Kind::Post,
            Kind::Hole,
            Kind::Screw,
            Kind::Conflict,
            Kind::Selected,
        ];
        for (k, kind) in kinds.into_iter().enumerate() {
            assert_eq!(usize::from(rank(kind)), k);
        }
    }
}
