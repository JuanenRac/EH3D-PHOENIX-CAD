// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/toolbox.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The window of the tools: a form for every command of the program (`crate::toolbox`), the editor of every setting
//! (`crate::settingsedit`) and the list of what does not exist yet, shown off. A command runs the program itself, apart from the window, and
//! what it prints is shown.

use super::*;
use crate::settingsedit::{self, Key};
use crate::sketch::settings::SketchSettings;
use crate::toolbox::{self, say, Command, Group, Kind, Words};
use eh3d_dock::controls::{self, NOT_AVAILABLE};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

const TITLE: Words = [
    "Tools and settings",
    "Herramientas y ajustes",
    "Strumenti e impostazioni",
    "Werkzeuge und Einstellungen",
    "Outils et réglages",
    "Ferramentas e definições",
    "工具与设置",
    "ツールと設定",
];
const TAB_COMMANDS: Words = [
    "Commands",
    "Órdenes",
    "Comandi",
    "Befehle",
    "Commandes",
    "Comandos",
    "命令",
    "コマンド",
];
const TAB_SETTINGS: Words = [
    "Settings",
    "Ajustes",
    "Impostazioni",
    "Einstellungen",
    "Réglages",
    "Definições",
    "设置",
    "設定",
];
const RUN: Words = [
    "Run",
    "Ejecutar",
    "Esegui",
    "Ausführen",
    "Exécuter",
    "Executar",
    "运行",
    "実行",
];
const CONFIRM: Words = [
    "It writes the suite file and may take signatures away: run it",
    "Escribe el archivo de la suite y puede quitar firmas: ejecutar",
    "Scrive il file della suite e può togliere firme: esegui",
    "Schreibt die Suite-Datei, Signaturen können wegfallen: ausführen",
    "Écrit le fichier de la suite et peut ôter des signatures : exécuter",
    "Escreve o ficheiro da suite e pode retirar assinaturas: executar",
    "将写入套件文件并可能去除签名:运行",
    "スイートファイルを書き換え署名が失われる場合があります:実行",
];
const COPY: Words = [
    "Copy the answer",
    "Copiar la respuesta",
    "Copia la risposta",
    "Antwort kopieren",
    "Copier la réponse",
    "Copiar a resposta",
    "复制结果",
    "結果をコピー",
];
const RUNNING: Words = [
    "Running...",
    "Ejecutando...",
    "In esecuzione...",
    "Läuft...",
    "En cours...",
    "A executar...",
    "运行中...",
    "実行中...",
];
const MISSING: Words = [
    "Fill in",
    "Falta",
    "Manca",
    "Es fehlt",
    "À remplir",
    "Falta",
    "请填写",
    "未入力",
];
const TIMED_OUT: Words = [
    "Stopped: it took longer than the time limit",
    "Detenido: tardó más que el plazo",
    "Interrotto: ha superato il tempo limite",
    "Abgebrochen: die Zeitgrenze wurde überschritten",
    "Arrêté : le délai maximal a été dépassé",
    "Interrompido: demorou mais do que o tempo limite",
    "已停止：超过了时间限制",
    "停止しました：制限時間を超えました",
];
/// The mark, in place of the exit code, of a command stopped for taking too long.
const STOPPED: &str = "!";
const EXIT: Words = [
    "Exit code",
    "Código de salida",
    "Codice di uscita",
    "Rückgabewert",
    "Code de sortie",
    "Código de saída",
    "退出码",
    "終了コード",
];
const UNSAVED_NOTE: Words = [
    "Changes not saved are not seen by the command",
    "La orden no ve los cambios sin guardar",
    "Il comando non vede le modifiche non salvate",
    "Ungespeichertes sieht der Befehl nicht",
    "La commande ne voit pas les changements non enregistrés",
    "O comando não vê as alterações não guardadas",
    "命令看不到未保存的更改",
    "未保存の変更は反映されません",
];
const BROWSE: Words = [
    "Browse",
    "Examinar",
    "Sfoglia",
    "Durchsuchen",
    "Parcourir",
    "Procurar",
    "浏览",
    "参照",
];
const SECTION: Words = [
    "Section",
    "Sección",
    "Sezione",
    "Abschnitt",
    "Section",
    "Secção",
    "分区",
    "セクション",
];
const SAVE: Words = [
    "Save the settings",
    "Guardar los ajustes",
    "Salva le impostazioni",
    "Einstellungen speichern",
    "Enregistrer les réglages",
    "Guardar as definições",
    "保存设置",
    "設定を保存",
];
const DEFAULTS: Words = [
    "Default",
    "Por defecto",
    "Predefinito",
    "Vorgabe",
    "Par défaut",
    "Predefinição",
    "默认值",
    "既定値",
];
const APPLIES: Words = [
    "The window reads them the next time it opens; the commands here use them at once",
    "La ventana los lee al volver a abrirse; las órdenes de aquí los usan ya",
    "La finestra le legge alla prossima apertura; i comandi le usano subito",
    "Das Fenster liest sie beim nächsten Start; die Befehle sofort",
    "La fenêtre les lit à la prochaine ouverture ; les commandes tout de suite",
    "A janela lê-as na próxima abertura; os comandos usam-nas já",
    "窗口下次打开时读取;此处命令立即使用",
    "画面は次回起動時に読込、ここのコマンドは即時に使用",
];
const SAVED: Words = [
    "Saved",
    "Guardado",
    "Salvato",
    "Gespeichert",
    "Enregistré",
    "Guardado",
    "已保存",
    "保存しました",
];

/// The commands that write the suite file: they ask first.
const WRITES_SUITE: [&str; 11] = [
    "eh3d-save",
    "eh3d-new",
    "eh3d-board",
    "eh3d-openings",
    "eh3d-publish",
    "eh3d-import",
    "eh3d-meta",
    "eh3d-feature",
    "eh3d-encrypt",
    "eh3d-decrypt",
    "eh3d-sign",
];
/// The commands that change the project: not while it is open read-only.
const WRITES_PROJECT: [&str; 11] = [
    "variables-add",
    "variables-set",
    "variables-follow",
    "variables-stop",
    "variants-keep",
    "variants-set",
    "variants-step",
    "variants-apply",
    "variants-remove",
    "variants-import",
    "project-units",
];
/// The most characters of an answer that are shown.
const MAX_ANSWER: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Commands,
    Settings,
    NotYet,
}

/// What the window of the tools holds.
pub(super) struct Toolbox {
    tab: Tab,
    group: Group,
    command: &'static Command,
    values: Vec<String>,
    /// The password typed again, for the commands that put a new lock on something.
    again: String,
    /// The password of an encrypted branch, for a command with no password field of its own.
    branch_password: String,
    /// The field that is being browsed for, and its folder.
    browse: Option<(usize, Browser)>,
    confirm: bool,
    running: Option<Receiver<String>>,
    answer: String,
    section: String,
    /// What is typed for each key that was changed, by section and name.
    edits: HashMap<(String, String), String>,
    keys: Vec<Key>,
    note: String,
}

impl Toolbox {
    fn new() -> Option<Toolbox> {
        let command = toolbox::COMMANDS.first()?;
        let keys = settingsedit::keys(&settingsedit::default_text());
        Some(Toolbox {
            tab: Tab::Commands,
            group: command.group,
            command,
            values: toolbox::blank(command),
            again: String::new(),
            branch_password: String::new(),
            browse: None,
            confirm: false,
            running: None,
            answer: String::new(),
            section: keys.first().map(|k| k.section.clone()).unwrap_or_default(),
            edits: HashMap::new(),
            keys,
            note: String::new(),
        })
    }

    fn choose(&mut self, command: &'static Command) {
        self.command = command;
        self.group = command.group;
        self.values = toolbox::blank(command);
        self.again.clear();
        self.branch_password.clear();
        self.browse = None;
        self.confirm = false;
        self.answer.clear();
    }
}

/// Whether a command puts a new password on something: a typing slip there cannot be recovered.
fn sets_a_password(command: &Command) -> bool {
    matches!(command.id, "eh3d-encrypt" | "eh3d-keygen")
}

/// False while the password of a new lock and its repetition differ.
fn password_repeated(command: &Command, values: &[String], again: &str) -> bool {
    !sets_a_password(command)
        || command
            .args
            .iter()
            .zip(values)
            .filter(|(arg, _)| arg.kind == Kind::KeyPassword)
            .all(|(_, value)| value == again)
}

/// The settings file of the user, used when none was given with `--config`.
fn user_settings() -> Option<PathBuf> {
    eh3d_dock::recent_store::user_dir(&|name| std::env::var(name).ok())
        .map(|dir| dir.join("settings-phoenix-cad.cfg"))
}

fn run_line(line: toolbox::Line, folder: Option<PathBuf>) -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let answer = answer_of(line, folder).unwrap_or_else(|e| e.to_string());
        // the window may be gone: then nobody waits
        drop(send.send(answer));
    });
    receive
}

fn answer_of(line: toolbox::Line, folder: Option<PathBuf>) -> std::io::Result<String> {
    let mut program = std::process::Command::new(std::env::current_exe()?);
    program.args(&line.args);
    if let Some(folder) = folder {
        program.current_dir(folder);
    }
    if let Some(password) = &line.server_password {
        program.env("PHOENIX_CAD_SERVER_PASSWORD", password);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window of its own
        program.creation_flags(0x0800_0000);
    }
    let ran = toolbox::run_bounded(
        &mut program,
        line.key_password.as_deref(),
        toolbox::ANSWER_BYTES,
        toolbox::RUN_TIME_LIMIT,
    )?;
    let mut text = String::from_utf8_lossy(&ran.output).into_owned();
    if text.chars().count() > MAX_ANSWER {
        text = text.chars().take(MAX_ANSWER).collect();
        text.push_str("\n...");
    }
    let code = if ran.timed_out {
        STOPPED.to_string()
    } else {
        ran.code.map_or_else(|| "-".to_string(), |c| c.to_string())
    };
    Ok(format!("{code}\n{text}"))
}

impl App {
    /// Opens the window of the tools; `what` is `tools:<command>`, `settings:<section>` or `notyet`.
    pub(super) fn open_toolbox(&mut self, what: &str) {
        let Some(mut form) = Toolbox::new() else {
            return;
        };
        if let Some(id) = what.strip_prefix("tools:") {
            if let Some(command) = toolbox::command(id) {
                form.choose(command);
            }
        } else if let Some(section) = what.strip_prefix("settings") {
            form.tab = Tab::Settings;
            let section = section.trim_start_matches(':');
            if form.keys.iter().any(|k| k.section == section) {
                form.section = section.to_string();
            }
        } else if what == "notyet" {
            form.tab = Tab::NotYet;
        }
        self.toolbox = Some(form);
    }

    /// The settings file that the editor writes and the commands read.
    fn settings_file(&self) -> Option<PathBuf> {
        self.config_path.clone().or_else(user_settings)
    }

    pub(super) fn toolbox_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.toolbox.take() else {
            return;
        };
        let lang = self.win.lang;
        if let Some(receive) = &form.running {
            match receive.try_recv() {
                Ok(text) => {
                    let (code, rest) = text.split_once('\n').unwrap_or(("", &text));
                    let head = if code == STOPPED {
                        say(&TIMED_OUT, lang).to_string()
                    } else {
                        format!("{}: {code}", say(&EXIT, lang))
                    };
                    form.answer = format!("{head}\n{rest}");
                    form.running = None;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => form.running = None,
            }
        }
        let mut open = true;
        // never larger than the window of the program, whatever its size
        let room = ctx.content_rect().size();
        let size = [
            (room.x - 40.0).clamp(300.0, 940.0),
            (room.y - 70.0).clamp(200.0, 620.0),
        ];
        egui::Window::new(say(&TITLE, lang))
            .open(&mut open)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(size)
            .show(ctx, |ui| {
                let not_yet = NOT_AVAILABLE.get(dockui::view_lang(lang));
                ui.horizontal(|ui| {
                    for (tab, words) in [
                        (Tab::Commands, say(&TAB_COMMANDS, lang)),
                        (Tab::Settings, say(&TAB_SETTINGS, lang)),
                        (Tab::NotYet, not_yet),
                    ] {
                        ui.selectable_value(&mut form.tab, tab, words);
                    }
                });
                ui.separator();
                match form.tab {
                    Tab::Commands => self.commands_tab(ui, &mut form),
                    Tab::Settings => self.settings_tab(ui, &mut form),
                    Tab::NotYet => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for words in toolbox::NOT_YET {
                                    ui.add_enabled(false, egui::Button::new(say(words, lang)))
                                        .on_disabled_hover_text(not_yet);
                                }
                            });
                        });
                    }
                }
            });
        if open {
            self.toolbox = Some(form);
        }
    }

    fn commands_tab(&mut self, ui: &mut egui::Ui, form: &mut Toolbox) {
        let lang = self.win.lang;
        let room = ui.available_size();
        let list_width = (room.x * 0.32).clamp(160.0, 300.0);
        let form_width = (room.x - list_width - 24.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(list_width);
                egui::ComboBox::from_id_salt("toolbox_group")
                    .width(list_width - 10.0)
                    .selected_text(say(form.group.words(), lang))
                    .show_ui(ui, |ui| {
                        for group in Group::ALL {
                            ui.selectable_value(&mut form.group, group, say(group.words(), lang));
                        }
                    });
                let mut chosen = None;
                egui::ScrollArea::vertical()
                    .id_salt("toolbox_list")
                    .max_height((room.y - 40.0).max(80.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for command in toolbox::COMMANDS.iter().filter(|c| c.group == form.group) {
                            let on = command.id == form.command.id;
                            if ui.selectable_label(on, say(command.title, lang)).clicked() {
                                chosen = Some(command);
                            }
                        }
                    });
                if let Some(command) = chosen {
                    form.choose(command);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(form_width);
                // in a small window the form is scrolled, so that the run button is never lost
                egui::ScrollArea::both()
                    .id_salt("toolbox_command")
                    .max_height(room.y)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.command_form(ui, form));
            });
        });
    }

    fn command_form(&mut self, ui: &mut egui::Ui, form: &mut Toolbox) {
        let lang = self.win.lang;
        let command = form.command;
        style::section(ui, say(command.title, lang));
        // the project of the window is proposed for a field that reads one
        let project = self.win.path.clone();
        let mut browse = None;
        // the boxes take what the labels and the button beside them leave
        let box_width = (ui.available_width() - 260.0).clamp(140.0, 360.0);
        egui::Grid::new(("toolbox_form", command.id))
            .num_columns(2)
            .spacing(egui::vec2(10.0, 5.0))
            .show(ui, |ui| {
                for (i, a) in command.args.iter().enumerate() {
                    let star = if a.required { " *" } else { "" };
                    let option = if a.flag.is_empty() {
                        String::new()
                    } else {
                        format!("  {}", a.flag)
                    };
                    ui.label(format!("{}{star}", say(a.label, lang)))
                        .on_hover_text(option.trim());
                    let Some(value) = form.values.get_mut(i) else {
                        continue;
                    };
                    ui.horizontal(|ui| match a.kind {
                        Kind::File(extension) => {
                            if value.is_empty() && a.required {
                                let mine = project.as_ref().filter(|p| {
                                    p.extension()
                                        .is_some_and(|e| e.to_string_lossy() == extension)
                                });
                                if let Some(path) = mine {
                                    *value = path.display().to_string();
                                }
                            }
                            ui.add(egui::TextEdit::singleline(value).desired_width(box_width));
                            if ui.button(say(&BROWSE, lang)).clicked() {
                                browse = Some(i);
                            }
                        }
                        Kind::Out => {
                            ui.add(egui::TextEdit::singleline(value).desired_width(box_width));
                        }
                        Kind::Text | Kind::Several => {
                            ui.add(egui::TextEdit::singleline(value).desired_width(box_width));
                        }
                        Kind::Files => {
                            ui.add(
                                egui::TextEdit::multiline(value)
                                    .desired_rows(3)
                                    .desired_width(box_width),
                            );
                            if ui.button(say(&BROWSE, lang)).clicked() {
                                browse = Some(i);
                            }
                        }
                        Kind::Quantity(unit) => {
                            controls::unit_field(ui, value, unit, 0.5, 140.0);
                        }
                        Kind::Count(low, high) => {
                            fill_count(value, a.required, low);
                            let mut number = value.parse::<i64>().unwrap_or(low);
                            let mut drag = egui::DragValue::new(&mut number).range(low..=high);
                            // an optional field that is left alone sends nothing and shows none
                            if value.is_empty() {
                                drag = drag.custom_formatter(|_, _| "-".to_owned());
                            }
                            if ui.add(drag).changed() {
                                *value = number.to_string();
                            }
                            if !a.required && !value.is_empty() && ui.small_button("x").clicked() {
                                value.clear();
                            }
                        }
                        Kind::Choice(values) => {
                            let names: Vec<&str> = values
                                .iter()
                                .map(|v| if v.is_empty() { "-" } else { *v })
                                .collect();
                            controls::combo(
                                ui,
                                ("toolbox_choice", i),
                                value,
                                values,
                                &names,
                                160.0,
                            );
                        }
                        Kind::Flag(_) => {
                            let mut on = value == "on";
                            if controls::toggle(ui, &mut on, "").changed() {
                                *value = if on { "on".to_string() } else { String::new() };
                            }
                        }
                        Kind::ServerPassword | Kind::KeyPassword => {
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .password(true)
                                    .desired_width(220.0),
                            );
                        }
                    });
                    ui.end_row();
                }
                if toolbox::takes_branch_password(command, &form.values) {
                    ui.label(say(toolbox::password_label(), lang));
                    ui.add(
                        egui::TextEdit::singleline(&mut form.branch_password)
                            .password(true)
                            .desired_width(220.0),
                    );
                    ui.end_row();
                }
                if sets_a_password(command) {
                    ui.label(Msg::PasswordAgain.tr(lang));
                    ui.add(
                        egui::TextEdit::singleline(&mut form.again)
                            .password(true)
                            .desired_width(220.0),
                    );
                    ui.end_row();
                }
            });
        let repeated = password_repeated(command, &form.values, &form.again);
        if !repeated && !form.again.is_empty() {
            ui.colored_label(danger_ink(), Msg::PasswordDiffers.tr(lang));
        }
        if let Some(i) = browse {
            let start = project
                .as_ref()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_else(browse::start_dir);
            let mut files = Browser::new(start, &[]);
            files.show_all = true;
            files.refresh();
            form.browse = Some((i, files));
        }
        let mut picked = None;
        if let Some((i, files)) = form.browse.as_mut() {
            ui.horizontal(|ui| {
                if ui.button(Msg::Up.tr(lang)).clicked() {
                    files.up();
                }
                ui.label(files.dir.display().to_string());
            });
            egui::ScrollArea::vertical()
                .id_salt("toolbox_files")
                .max_height(150.0)
                .show(ui, |ui| {
                    for entry in files.entries.clone() {
                        let slash = if entry.is_dir { "/" } else { "" };
                        if ui
                            .selectable_label(false, format!("{}{slash}", entry.name))
                            .clicked()
                        {
                            if entry.is_dir {
                                files.enter(&entry.name);
                            } else {
                                picked = Some((*i, files.dir.join(&entry.name)));
                            }
                        }
                    }
                });
        }
        if let Some((i, path)) = picked {
            if let Some(value) = form.values.get_mut(i) {
                let chosen = path.display().to_string();
                if command.args.get(i).is_some_and(|a| a.kind == Kind::Files) {
                    // a file that is picked is added to the list, on a line of its own
                    if !value.is_empty() && !value.ends_with('\n') {
                        value.push('\n');
                    }
                    value.push_str(&chosen);
                } else {
                    *value = chosen;
                }
            }
            form.browse = None;
        }
        ui.add_space(6.0);
        if self.win.dirty {
            ui.colored_label(warn_ink(), say(&UNSAVED_NOTE, lang));
        }
        let allowed =
            self.asking.is_none() && !(self.win.read_only && WRITES_PROJECT.contains(&command.id));
        let config = self
            .settings_file()
            .filter(|p| p.is_file())
            .map(|p| p.display().to_string());
        let typed = if toolbox::takes_branch_password(command, &form.values) {
            form.branch_password.as_str()
        } else {
            ""
        };
        let line = toolbox::line(command, &form.values, lang.code(), config.as_deref())
            .map(|line| toolbox::with_branch_password(line, typed));
        ui.horizontal(|ui| {
            let ready = allowed && repeated && line.is_ok() && form.running.is_none();
            let asks = WRITES_SUITE.contains(&command.id);
            let words = if form.confirm {
                say(&CONFIRM, lang)
            } else {
                say(&RUN, lang)
            };
            let button = eh3d_dock::gui::primary_button(Phoenix::Cad, words);
            if ui.add_enabled(ready, button).clicked() {
                if asks && !form.confirm {
                    form.confirm = true;
                } else if let Ok(line) = &line {
                    form.confirm = false;
                    form.answer.clear();
                    let folder = project
                        .as_ref()
                        .and_then(|p| p.parent().map(Path::to_path_buf));
                    form.running = Some(run_line(line.clone(), folder));
                }
            }
            if let Err(i) = &line {
                if let Some(a) = command.args.get(*i) {
                    ui.colored_label(
                        dim_ink(),
                        format!("{}: {}", say(&MISSING, lang), say(a.label, lang)),
                    );
                }
            }
            if form.running.is_some() {
                ui.spinner();
                ui.label(say(&RUNNING, lang));
            }
            if !form.answer.is_empty() && ui.button(say(&COPY, lang)).clicked() {
                ui.ctx().copy_text(form.answer.clone());
            }
        });
        egui::ScrollArea::both()
            .id_salt("toolbox_answer")
            .auto_shrink([false, false])
            .max_height(ui.available_height().max(120.0))
            .show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(&form.answer).monospace()).extend());
            });
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui, form: &mut Toolbox) {
        let lang = self.win.lang;
        let path = self.settings_file();
        // a file that cannot be read is not the same as no file: writing over it would lose every other setting
        let read = path.as_ref().map(|p| read_settings(p));
        let unreadable = matches!(read, Some(Err(_)));
        if let Some(Err(e)) = &read {
            form.note = e.clone();
        }
        let current = read.and_then(Result::ok).unwrap_or_default();
        let mine = settingsedit::keys(&current);
        let mut sections: Vec<&str> = Vec::new();
        for key in &form.keys {
            if !sections.contains(&key.section.as_str()) {
                sections.push(&key.section);
            }
        }
        let mut section = form.section.clone();
        ui.horizontal(|ui| {
            ui.label(say(&SECTION, lang));
            controls::combo(
                ui,
                "toolbox_section",
                &mut section,
                &sections,
                &sections,
                220.0,
            );
            if let Some(path) = &path {
                ui.label(egui::RichText::new(path.display().to_string()).color(dim_ink()));
            }
        });
        form.section = section;
        let Toolbox {
            keys,
            edits,
            section,
            ..
        } = form;
        // room is left under the list for the note and the button that saves
        let below = 90.0;
        egui::ScrollArea::both()
            .id_salt("toolbox_settings")
            .max_height((ui.available_height() - below).clamp(80.0, 500.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new(("settings", section.as_str()))
                    .num_columns(3)
                    .striped(true)
                    .spacing(egui::vec2(12.0, 5.0))
                    .show(ui, |ui| {
                        for key in keys.iter().filter(|k| &k.section == section) {
                            let id = (key.section.clone(), key.name.clone());
                            let saved = mine
                                .iter()
                                .find(|k| k.section == key.section && k.name == key.name)
                                .map_or(&key.value, |k| &k.value);
                            let mut value = edits.get(&id).unwrap_or(saved).clone();
                            ui.label(&key.name).on_hover_text(&key.note);
                            if setting_field(ui, key, &mut value) {
                                edits.insert(id, value);
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}: {}",
                                    say(&DEFAULTS, lang),
                                    key.value
                                ))
                                .color(dim_ink()),
                            )
                            .on_hover_text(&key.note);
                            ui.end_row();
                        }
                    });
            });
        ui.label(egui::RichText::new(say(&APPLIES, lang)).color(dim_ink()));
        ui.horizontal(|ui| {
            let button = eh3d_dock::gui::primary_button(Phoenix::Cad, say(&SAVE, lang));
            if ui
                .add_enabled(
                    !form.edits.is_empty() && path.is_some() && !unreadable,
                    button,
                )
                .clicked()
            {
                if let Some(path) = &path {
                    let mut text = current.clone();
                    for ((section, name), value) in &form.edits {
                        text = settingsedit::with_value(&text, section, name, value);
                    }
                    match save_settings(path, &text) {
                        Ok(()) => {
                            form.edits.clear();
                            form.note = say(&SAVED, lang).to_string();
                        }
                        Err(e) => form.note = e,
                    }
                }
            }
            ui.label(&form.note);
        });
    }
}

/// The text of a settings file; a file that is not there is an empty one, one that cannot be read is told.
pub(super) fn read_settings(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes a settings file after the program has read it without complaint.
fn save_settings(path: &Path, text: &str) -> Result<(), String> {
    let read = Settings::with_user_config(text).map_err(|e| e.to_string())?;
    // the token of the server goes to the keychain of the system and stays out of the file (unless there is none or the switch is off)
    let vault = eh3d_serverclient::program_vault();
    let text = &crate::server::text_for_file(&read.server, text, vault.as_deref());
    UiSettings::with_user_config(text).map_err(|e| e.to_string())?;
    SketchSettings::with_user_config(text).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::store::save_atomic(path, text.as_bytes(), 0).map_err(|e| e.to_string())
}

/// The control of a setting after what its default holds. The answer is whether it changed.
fn setting_field(ui: &mut egui::Ui, key: &Key, value: &mut String) -> bool {
    let default = key.value.as_str();
    let on_off = default == "on" || default == "off";
    let one_zero = (default == "0" || default == "1") && key.note.starts_with("1 ");
    if on_off || one_zero {
        let (yes, no) = if on_off { ("on", "off") } else { ("1", "0") };
        let mut on = value == yes;
        let changed = controls::toggle(ui, &mut on, "").changed();
        if changed {
            *value = if on { yes } else { no }.to_string();
        }
        return changed;
    }
    if key.section == "units" && key.name == "display" {
        let units = ["nm", "um", "mm", "cm", "m", "in", "mil"];
        return controls::combo(ui, "setting_unit", value, &units, &units, 120.0);
    }
    if key.name == "markup_percent" || key.name == "emissivity" {
        let top = if key.name == "emissivity" {
            1.0
        } else {
            1000.0
        };
        let mut number = value.parse::<f64>().unwrap_or(0.0);
        let changed = controls::slider(ui, &mut number, 0.0..=top, "");
        if changed {
            *value = controls::join_unit(number, "", 2);
        }
        return changed;
    }
    match controls::split_unit(default) {
        Some((_, unit)) => controls::unit_field(ui, value, unit, 0.1, 140.0),
        None => ui
            .add(egui::TextEdit::singleline(value).desired_width(180.0))
            .changed(),
    }
}

/// The number a required count starts with: the one that is shown is the one that is sent.
fn fill_count(value: &mut String, required: bool, low: i64) {
    if required && value.is_empty() {
        *value = low.to_string();
    }
}

#[cfg(test)]
mod password_tests {
    use super::*;

    #[test]
    fn a_new_password_is_typed_twice_before_the_command_runs() {
        for id in ["eh3d-encrypt", "eh3d-keygen"] {
            let command = toolbox::command(id).unwrap();
            assert!(command.args.iter().any(|a| a.kind == Kind::KeyPassword));
            let mut values = toolbox::blank(command);
            for (arg, value) in command.args.iter().zip(values.iter_mut()) {
                if arg.kind == Kind::KeyPassword {
                    *value = "correct horse staple".to_string();
                }
            }
            assert!(!password_repeated(command, &values, "correct horse stable"));
            assert!(!password_repeated(command, &values, ""));
            assert!(password_repeated(command, &values, "correct horse staple"));
        }
        let decrypt = toolbox::command("eh3d-decrypt").unwrap();
        assert!(password_repeated(decrypt, &toolbox::blank(decrypt), ""));
    }

    #[test]
    fn every_command_that_rewrites_the_file_of_the_suite_asks_first() {
        for id in [
            "eh3d-feature",
            "eh3d-encrypt",
            "eh3d-decrypt",
            "eh3d-sign",
            "eh3d-save",
        ] {
            assert!(toolbox::command(id).is_some(), "{id}");
            assert!(WRITES_SUITE.contains(&id), "{id}");
        }
    }
}

#[cfg(test)]
mod count_tests {
    use super::fill_count;

    #[test]
    fn the_number_a_required_count_shows_is_its_value_and_an_optional_one_stays_empty() {
        let (mut required, mut optional) = (String::new(), String::new());
        fill_count(&mut required, true, 8);
        fill_count(&mut optional, false, 8);
        assert_eq!((required.as_str(), optional.as_str()), ("8", ""));
    }
}
