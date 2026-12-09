// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/ribbon.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The ribbon of the window: the tools of the mode in use (model or sketch) in captioned groups, the lists of exports, reports and
//! suite entries, and the functions that do not exist yet, shown off. A button does what the entry of the menus or of the panel does.

use super::*;
use crate::dockui::SUITE_ENTRIES;
use crate::export::Format;
use crate::window::format_msg;
use eh3d_dock::controls::{self, Big, Tint, NOT_AVAILABLE};
use eh3d_dock::texts::Text8;
use eh3d_dock::tokens::TOOL;

// the captions of the groups, in the order English, Spanish, Italian, German, French, Portuguese, Chinese, Japanese
const FILE: Text8 = Text8([
    "File",
    "Archivo",
    "File",
    "Datei",
    "Fichier",
    "Ficheiro",
    "文件",
    "ファイル",
]);
const MODE: Text8 = Text8([
    "Mode",
    "Modo",
    "Modo",
    "Modus",
    "Mode",
    "Modo",
    "模式",
    "モード",
]);
const FEATURES: Text8 = Text8([
    "Features",
    "Operaciones",
    "Lavorazioni",
    "Features",
    "Fonctions",
    "Operações",
    "特征",
    "フィーチャー",
]);
const ASSEMBLY: Text8 = Text8([
    "Parts and solids",
    "Piezas y sólidos",
    "Parti e solidi",
    "Teile und Körper",
    "Pièces et solides",
    "Peças e sólidos",
    "零件与实体",
    "部品と立体",
]);
const INSPECT: Text8 = Text8([
    "Inspect",
    "Revisar",
    "Controlla",
    "Prüfen",
    "Contrôler",
    "Verificar",
    "检查",
    "確認",
]);
const VIEW: Text8 = Text8([
    "View",
    "Vista",
    "Vista",
    "Ansicht",
    "Affichage",
    "Vista",
    "视图",
    "表示",
]);
const DRAW: Text8 = Text8([
    "Draw", "Dibujar", "Disegna", "Zeichnen", "Dessiner", "Desenhar", "绘制", "作図",
]);
const MODIFY: Text8 = Text8([
    "Modify",
    "Modificar",
    "Modifica",
    "Ändern",
    "Modifier",
    "Modificar",
    "修改",
    "修正",
]);
const SKETCH: Text8 = Text8([
    "Sketch",
    "Croquis",
    "Schizzo",
    "Skizze",
    "Esquisse",
    "Esboço",
    "草图",
    "スケッチ",
]);

const BOOLEAN: Text8 = Text8([
    "Join, cut and intersect solids",
    "Unir, restar e intersecar sólidos",
    "Unisci, sottrai e interseca solidi",
    "Körper vereinen, abziehen und schneiden",
    "Unir, soustraire et intersecter des solides",
    "Unir, subtrair e intersetar sólidos",
    "实体合并、相减与相交",
    "立体の結合・差・交差",
]);
const FILLET: Text8 = Text8([
    "Round the edges of the box",
    "Redondear las aristas de la caja",
    "Raccorda gli spigoli della scatola",
    "Kanten des Gehäuses verrunden",
    "Arrondir les arêtes du boîtier",
    "Arredondar as arestas da caixa",
    "盒体棱边倒圆",
    "箱の稜線を丸める",
]);
const THREAD: Text8 = Text8([
    "Threads",
    "Roscas",
    "Filettature",
    "Gewinde",
    "Filetages",
    "Roscas",
    "螺纹",
    "ねじ山",
]);
const SCRIPT: Text8 = Text8([
    "Scripting",
    "Guiones",
    "Script",
    "Skripte",
    "Scripts",
    "Guiões",
    "脚本",
    "スクリプト",
]);
const SPLINE: Text8 = Text8([
    "Spline",
    "Spline",
    "Spline",
    "Spline",
    "Spline",
    "Spline",
    "样条曲线",
    "スプライン",
]);
const ELLIPSE: Text8 = Text8([
    "Ellipse", "Elipse", "Ellisse", "Ellipse", "Ellipse", "Elipse", "椭圆", "楕円",
]);
const TO_COME: Text8 = NOT_AVAILABLE;
const TOOLS: Text8 = Text8([
    "All tools",
    "Todo",
    "Tutto",
    "Alles",
    "Tout",
    "Tudo",
    "全部工具",
    "全ツール",
]);
const COMMANDS: Text8 = Text8([
    "Commands",
    "Órdenes",
    "Comandi",
    "Befehle",
    "Commandes",
    "Comandos",
    "命令",
    "コマンド",
]);
const SETTINGS: Text8 = Text8([
    "Settings",
    "Ajustes",
    "Opzioni",
    "Optionen",
    "Réglages",
    "Definições",
    "设置",
    "設定",
]);
const OPEN_W: Text8 = Text8([
    "Open", "Abrir", "Apri", "Öffnen", "Ouvrir", "Abrir", "打开", "開く",
]);
const SAVE_W: Text8 = Text8([
    "Save",
    "Guardar",
    "Salva",
    "Speichern",
    "Enreg.",
    "Guardar",
    "保存",
    "保存",
]);
const EXPORT_W: Text8 = Text8([
    "Export", "Exportar", "Esporta", "Ausgeben", "Exporter", "Exportar", "导出", "出力",
]);
const MODEL_W: Text8 = Text8([
    "Model",
    "Modelo",
    "Modello",
    "Modell",
    "Modèle",
    "Modelo",
    "模型",
    "モデル",
]);
const HOLE_W: Text8 = Text8([
    "Hole", "Agujero", "Foro", "Bohrung", "Trou", "Furo", "孔", "穴",
]);
const POST_W: Text8 = Text8([
    "Post", "Poste", "Colonna", "Dom", "Plot", "Pilar", "支柱", "ボス",
]);
const EXTRUDE_W: Text8 = Text8([
    "Extrude",
    "Extruir",
    "Estrudi",
    "Extrusion",
    "Extruder",
    "Extrudir",
    "拉伸",
    "押出し",
]);
const POCKET_W: Text8 = Text8([
    "Pocket",
    "Vaciado",
    "Tasca",
    "Tasche",
    "Poche",
    "Cavidade",
    "挖槽",
    "ポケット",
]);
const PART_W: Text8 = Text8([
    "Part", "Pieza", "Parte", "Teil", "Pièce", "Peça", "零件", "部品",
]);
const MATE_W: Text8 = Text8([
    "Mate",
    "Unir",
    "Vincolo",
    "Fügen",
    "Assembler",
    "Unir",
    "配合",
    "合致",
]);
const CHECK_W: Text8 = Text8([
    "Check",
    "Revisar",
    "Verifica",
    "Prüfen",
    "Vérifier",
    "Verificar",
    "检查",
    "検査",
]);
const KEEP_W: Text8 = Text8([
    "Keep", "Guardar", "Conserva", "Behalten", "Garder", "Manter", "保留", "保持",
]);
const SELECT_W: Text8 = Text8([
    "Select", "Elegir", "Scegli", "Wählen", "Choisir", "Escolher", "选择", "選択",
]);
const LINE_W: Text8 = Text8([
    "Line", "Línea", "Linea", "Linie", "Ligne", "Linha", "直线", "線",
]);
const RECT_W: Text8 = Text8([
    "Rectangle",
    "Rectángulo",
    "Rettangolo",
    "Rechteck",
    "Rectangle",
    "Retângulo",
    "矩形",
    "長方形",
]);
const CIRCLE_W: Text8 = Text8([
    "Circle", "Círculo", "Cerchio", "Kreis", "Cercle", "Círculo", "圆", "円",
]);
const CONSTRAIN: Text8 = Text8([
    "Constrain and measure",
    "Restringir y acotar",
    "Vincola e quota",
    "Bedingen und bemaßen",
    "Contraindre et coter",
    "Restringir e cotar",
    "约束与标注",
    "拘束と寸法",
]);

/// A step of the model that a button adds, with its words and its drawing.
type Step = (NewStep, Msg, Icon);

/// The changes of a sketch: the drawing, the words and what to pick first, in the order of `sketch_groups`.
fn change_icons() -> [(Icon, Msg, Msg); 8] {
    [
        (Icon::RoundCorner, Msg::RoundCorner, Msg::RoundCornerHint),
        (Icon::ChamferCorner, Msg::ChamferCorner, Msg::ChamferHint),
        (Icon::Mirror, Msg::MirrorSelection, Msg::MirrorHint),
        (Icon::Trim, Msg::TrimLine, Msg::TrimHint),
        (Icon::ExtendLine, Msg::ExtendLine, Msg::ExtendHint),
        (
            Icon::LinearPattern,
            Msg::LinearPattern,
            Msg::LinearPatternHint,
        ),
        (
            Icon::CircularPattern,
            Msg::CircularPattern,
            Msg::CircularPatternHint,
        ),
        (Icon::Offset, Msg::OffsetOutline, Msg::OffsetHint),
    ]
}

/// The width of a group of big buttons with these words and `columns` of small tools.
fn width_of(ui: &egui::Ui, big: &[&str], columns: usize) -> f32 {
    let wide: f32 = big
        .iter()
        .map(|w| {
            let font = egui::FontId::proportional(eh3d_dock::tokens::SMALL);
            let words = ui
                .painter()
                .layout_no_wrap((*w).to_string(), font, Color32::PLACEHOLDER);
            (words.size().x + 8.0).max(controls::BIG_WIDTH) + 2.0
        })
        .sum();
    wide + columns as f32 * (TOOL + 2.0)
}

/// A list under a big button; `held` keeps it unfolded for a picture.
fn big_list(ui: &mut egui::Ui, big: Big<'_>, held: bool, add: impl FnOnce(&mut egui::Ui)) {
    let response = big.show(ui);
    let popup = egui::Popup::menu(&response);
    if held {
        popup.open(true).show(add);
    } else if response.enabled() {
        popup.show(add);
    }
}

impl App {
    pub(super) fn tool_strip(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let facts = self.menu_facts();
        let mut cmd = None;
        let mut toggle = false;
        controls::ribbon(ui, "tools", |ui| {
            self.common_groups(ui, &facts, &mut cmd);
            if facts.sketch_mode {
                self.sketch_groups(ui, &mut cmd);
            } else {
                self.model_groups(ui, &mut cmd);
            }
            toggle = self.last_groups(ui, &mut cmd);
        });
        if toggle {
            self.choose_look(ui.ctx(), look().toggled());
        }
        cmd
    }

    /// The tools and the settings, what is to come and the view. The answer asks for the other look.
    fn last_groups(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) -> bool {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let (commands, settings) = (COMMANDS.get(words), SETTINGS.get(words));
        let width = width_of(ui, &[commands, settings], 0);
        let mut open = None;
        controls::tall_group(ui, TOOLS.get(words), width, |ui| {
            if Big::new(Icon::Suite, commands, Tint::Accent)
                .show(ui)
                .clicked()
            {
                open = Some("tools");
            }
            if Big::new(Icon::Settings, settings, Tint::Plain)
                .show(ui)
                .clicked()
            {
                open = Some("settings");
            }
        });
        if let Some(what) = open {
            self.open_toolbox(what);
        }
        let not_yet = NOT_AVAILABLE.get(words);
        let sketch = self.workspace == StartView::Sketch;
        let pending: &[(Icon, Text8)] = if sketch {
            &[(Icon::Spline, SPLINE), (Icon::Ellipse, ELLIPSE)]
        } else {
            &[
                (Icon::Boolean, BOOLEAN),
                (Icon::Fillet, FILLET),
                (Icon::Thread, THREAD),
                (Icon::Script, SCRIPT),
            ]
        };
        let mut more = false;
        let columns = pending.len().div_ceil(2) + 1;
        controls::tall_group(ui, TO_COME.get(words), width_of(ui, &[], columns), |ui| {
            let (top, bottom) = pending.split_at(pending.len().div_ceil(2));
            controls::two_rows(
                ui,
                |ui| {
                    for (icon, name) in top {
                        controls::unavailable_tool(ui, *icon, name.get(words), not_yet);
                    }
                    more = style::tool_button(ui, Icon::Add, not_yet, false, true);
                },
                |ui| {
                    for (icon, name) in bottom {
                        controls::unavailable_tool(ui, *icon, name.get(words), not_yet);
                    }
                },
            );
        });
        if more {
            self.open_toolbox("notyet");
        }
        let mut toggle = false;
        controls::tall_group(ui, VIEW.get(words), width_of(ui, &[], 2), |ui| {
            controls::two_rows(
                ui,
                |ui| {
                    let fit = Msg::FitView.tr(lang);
                    if controls::tinted_tool(ui, Icon::Fit, fit, Tint::Blue, false, true) {
                        *cmd = Some(Cmd::FitView);
                    }
                    let sheets = Msg::PlTitle.tr(lang);
                    if controls::tinted_tool(ui, Icon::Layers, sheets, Tint::Violet, false, true) {
                        *cmd = Some(Cmd::ShowDrawings);
                    }
                },
                |ui| {
                    let other = look().toggled().label().get(words);
                    toggle = style::tool_button(ui, Icon::Theme, other, false, true);
                },
            );
        });
        toggle
    }

    /// The files, undo and redo, and the two modes.
    fn common_groups(&mut self, ui: &mut egui::Ui, facts: &MenuFacts, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let sketch = facts.sketch_mode;
        let off = dockui::disabled_entries(facts);
        let (open, save, export) = (OPEN_W.get(words), SAVE_W.get(words), EXPORT_W.get(words));
        let held = self.show_asked.as_deref() == Some("export");
        let width = width_of(ui, &[open, save, export], 2);
        controls::tall_group(ui, FILE.get(words), width, |ui| {
            if Big::new(Icon::Open, open, Tint::Amber).show(ui).clicked() {
                *cmd = Some(Cmd::Std(StdAction::Open));
            }
            let mut keep = Big::new(Icon::Save, save, Tint::Blue);
            keep.enabled = facts.can_save || sketch;
            if keep.show(ui).clicked() {
                *cmd = Some(Cmd::Std(StdAction::Save));
            }
            // the main action of the model: getting it out
            let mut out = Big::new(Icon::Export, export, Tint::Accent);
            out.primary = !sketch;
            out.enabled = !sketch;
            big_list(ui, out, held, |ui| {
                for format in Format::ALL {
                    if ui.button(format_msg(format).tr(lang)).clicked() {
                        *cmd = Some(Cmd::Export(format));
                        ui.close();
                    }
                }
            });
            let mut below_cmd = None;
            controls::two_rows(
                ui,
                |ui| {
                    let new = dock_word(words, DockText::New);
                    if style::tool_button(ui, Icon::New, new, false, true) {
                        *cmd = Some(Cmd::Std(StdAction::New));
                    }
                    let name = Msg::SuiteMenu.tr(lang);
                    controls::tool_menu(ui, Icon::Suite, name, !sketch, |ui| {
                        for (id, msg, entry) in SUITE_ENTRIES {
                            let enabled = !off.iter().any(|x| x == id);
                            let button = egui::Button::new(msg.tr(lang));
                            if ui.add_enabled(enabled, button).clicked() {
                                *cmd = Some(entry);
                                ui.close();
                            }
                        }
                    });
                },
                |ui| {
                    let undo = dock_word(words, DockText::Undo);
                    if style::tool_button(ui, Icon::Undo, undo, false, facts.can_undo) {
                        below_cmd = Some(Cmd::Std(StdAction::Undo));
                    }
                    let redo = dock_word(words, DockText::Redo);
                    if style::tool_button(ui, Icon::Redo, redo, false, facts.can_redo) {
                        below_cmd = Some(Cmd::Std(StdAction::Redo));
                    }
                },
            );
            if below_cmd.is_some() {
                *cmd = below_cmd;
            }
        });
        let (model, drawing) = (MODEL_W.get(words), SKETCH.get(words));
        let width = width_of(ui, &[model, drawing], 0);
        controls::tall_group(ui, MODE.get(words), width, |ui| {
            let mut first = Big::new(Icon::Cube, model, Tint::Blue);
            first.on = !sketch;
            if first.show(ui).clicked() {
                *cmd = Some(Cmd::EditModel);
            }
            let mut second = Big::new(Icon::Sketch, drawing, Tint::Green);
            second.on = sketch;
            if second.show(ui).clicked() {
                *cmd = Some(Cmd::EditSketch);
            }
        });
    }

    /// The groups of the model: the steps that can be added, what is inserted and the checks.
    fn model_groups(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let editable = !self.win.read_only && self.asking.is_none();
        let mut add = None;
        let big = |ui: &mut egui::Ui, add: &mut Option<NewStep>, step: Step, name: &str, tint| {
            let (kind, msg, icon) = step;
            let mut button = Big::new(icon, name, tint);
            button.enabled = editable;
            if button.show(ui).on_hover_text(msg.tr(lang)).clicked() {
                *add = Some(kind);
            }
        };
        let small = |ui: &mut egui::Ui, add: &mut Option<NewStep>, steps: &[Step], tint| {
            for (kind, msg, icon) in steps {
                if controls::tinted_tool(ui, *icon, msg.tr(lang), tint, false, editable) {
                    *add = Some(*kind);
                }
            }
        };
        let names = [
            HOLE_W.get(words),
            POST_W.get(words),
            EXTRUDE_W.get(words),
            POCKET_W.get(words),
        ];
        controls::tall_group(ui, FEATURES.get(words), width_of(ui, &names, 3), |ui| {
            let hole = (NewStep::Hole, Msg::AddHole, Icon::Hole);
            big(ui, &mut add, hole, names[0], Tint::Red);
            let post = (NewStep::Post, Msg::AddPost, Icon::Post);
            big(ui, &mut add, post, names[1], Tint::Green);
            let extrude = (NewStep::Extrude, Msg::AddExtrude, Icon::Extrude);
            big(ui, &mut add, extrude, names[2], Tint::Green);
            let pocket = (NewStep::Pocket, Msg::AddPocket, Icon::Pocket);
            big(ui, &mut add, pocket, names[3], Tint::Red);
            let mut second = None;
            controls::two_rows(
                ui,
                |ui| {
                    let top = [
                        (NewStep::Edging, Msg::AddEdging, Icon::Edging),
                        (NewStep::HolePattern, Msg::AddHolePattern, Icon::HolePattern),
                        (NewStep::PostPattern, Msg::AddPostPattern, Icon::PostPattern),
                    ];
                    small(ui, &mut add, &top, Tint::Blue);
                },
                |ui| {
                    let bottom = [
                        (NewStep::Turned, Msg::AddTurned, Icon::Turned),
                        (NewStep::Swept, Msg::AddSwept, Icon::Swept),
                        (NewStep::Fins, Msg::AddFins, Icon::Fins),
                    ];
                    small(ui, &mut second, &bottom, Tint::Green);
                },
            );
            add = add.or(second);
        });
        let names = [PART_W.get(words), MATE_W.get(words)];
        controls::tall_group(ui, ASSEMBLY.get(words), width_of(ui, &names, 2), |ui| {
            let part = (NewStep::Part, Msg::AddPart, Icon::Part);
            big(ui, &mut add, part, names[0], Tint::Violet);
            let mate = (NewStep::Mate, Msg::AddMate, Icon::Mate);
            big(ui, &mut add, mate, names[1], Tint::Violet);
            let mut below_cmd = None;
            controls::two_rows(
                ui,
                |ui| {
                    let library = Msg::OpenLibrary.tr(lang);
                    if controls::tinted_tool(ui, Icon::Folder, library, Tint::Amber, false, true) {
                        *cmd = Some(Cmd::OpenLibrary);
                    }
                    let dxf = Msg::PanelImportDxf.tr(lang);
                    let tint = Tint::Amber;
                    if controls::tinted_tool(ui, Icon::Polyline, dxf, tint, false, editable) {
                        *cmd = Some(Cmd::ImportDxf);
                    }
                },
                |ui| {
                    let view = Msg::MvMenu.tr(lang);
                    if controls::tinted_tool(ui, Icon::Open, view, Tint::Amber, false, true) {
                        below_cmd = Some(Cmd::ViewFile);
                    }
                },
            );
            if below_cmd.is_some() {
                *cmd = below_cmd;
            }
        });
        if let Some(kind) = add {
            self.win.add_step(kind);
        }
        let check = CHECK_W.get(words);
        controls::tall_group(ui, INSPECT.get(words), width_of(ui, &[check], 2), |ui| {
            let button = Big::new(Icon::Info, check, Tint::Green);
            if button
                .show(ui)
                .on_hover_text(Msg::ReportShow.tr(lang))
                .clicked()
            {
                *cmd = Some(Cmd::FitReport);
            }
            let measure = |app: &mut App, ui: &mut egui::Ui, tool, msg: Msg, icon| {
                let on = app.win.measure_tool == tool;
                if controls::tinted_tool(ui, icon, msg.tr(lang), Tint::Blue, on, true) {
                    app.win
                        .set_measure_tool(if on { MeasureTool::Off } else { tool });
                }
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                ui.horizontal(|ui| {
                    let msg = Msg::MeasureDistanceTool;
                    measure(self, ui, MeasureTool::Distance, msg, Icon::Measure);
                    let msg = Msg::MeasureAngleTool;
                    measure(self, ui, MeasureTool::Angle, msg, Icon::DimAngle);
                });
                ui.horizontal(|ui| {
                    let reports = Msg::ReportsMenu.tr(lang);
                    controls::tool_menu(ui, Icon::Report, reports, true, |ui| {
                        for panel in Panel::ALL {
                            if ui.button(panel.title().tr(lang)).clicked() {
                                *cmd = Some(Cmd::Report(panel));
                                ui.close();
                            }
                        }
                    });
                    let variants = Msg::VariantsMenu.tr(lang);
                    if style::tool_button(ui, Icon::Grid, variants, false, true) {
                        *cmd = Some(Cmd::Variants);
                    }
                });
            });
        });
    }

    /// The groups of the sketch: the drawing tools, the changes with the value they use, the constraints and the sketch itself.
    fn sketch_groups(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let idle = self.asking.is_none();
        let names = [
            SELECT_W.get(words),
            LINE_W.get(words),
            RECT_W.get(words),
            CIRCLE_W.get(words),
        ];
        controls::tall_group(ui, DRAW.get(words), width_of(ui, &names, 2), |ui| {
            for (tool, name) in [Tool::Select, Tool::Line, Tool::Rectangle, Tool::Circle]
                .into_iter()
                .zip(names)
            {
                let mut button = Big::new(tool_icon(tool), name, Tint::Green);
                button.on = self.sketch.tool == tool;
                if button.show(ui).on_hover_text(tool.msg().tr(lang)).clicked() {
                    self.sketch.set_tool(tool);
                }
            }
            let mut picked = None;
            let small = |ui: &mut egui::Ui, picked: &mut Option<Tool>, tool: Tool, on: bool| {
                let tip = tool.msg().tr(lang);
                if controls::tinted_tool(ui, tool_icon(tool), tip, Tint::Green, on, true) {
                    *picked = Some(tool);
                }
            };
            let now = self.sketch.tool;
            let mut below = None;
            controls::two_rows(
                ui,
                |ui| {
                    small(ui, &mut picked, Tool::Polyline, now == Tool::Polyline);
                    small(ui, &mut picked, Tool::Arc, now == Tool::Arc);
                },
                |ui| small(ui, &mut below, Tool::Point, now == Tool::Point),
            );
            if let Some(tool) = picked.or(below) {
                self.sketch.set_tool(tool);
            }
        });
        let can = [
            self.sketch.can_round_corner(),
            self.sketch.can_chamfer_corner(),
            self.sketch.can_mirror(),
            self.sketch.can_trim_line(),
            self.sketch.can_extend_line(),
            self.sketch.can_linear_pattern(),
            self.sketch.can_circular_pattern(),
            self.sketch.can_offset_outline(),
        ];
        let mut change = None;
        controls::tall_group(ui, MODIFY.get(words), width_of(ui, &[], 4), |ui| {
            let row = |ui: &mut egui::Ui, change: &mut Option<usize>, from: usize| {
                for (i, (icon, name, hint)) in
                    change_icons().into_iter().enumerate().skip(from).take(4)
                {
                    let tip = format!("{}: {}", name.tr(lang), hint.tr(lang));
                    if controls::tinted_tool(ui, icon, &tip, Tint::Blue, false, idle && can[i]) {
                        *change = Some(i);
                    }
                }
            };
            let mut below = None;
            controls::two_rows(
                ui,
                |ui| row(ui, &mut change, 0),
                |ui| row(ui, &mut below, 4),
            );
            change = change.or(below);
        });
        match change {
            Some(0) => self.sketch.round_corner(),
            Some(1) => self.sketch.chamfer_corner(),
            Some(2) => self.sketch.mirror_selection(),
            Some(3) => self.sketch.trim_selected_line(),
            Some(4) => self.sketch.extend_selected_line(),
            Some(5) => self.sketch.linear_pattern_selection(),
            Some(6) => self.sketch.circular_pattern_selection(),
            Some(7) => self.sketch.offset_selection(),
            _ => {}
        }
        let constraints = self.sketch.available();
        let dimensions = self.sketch.dimensions_available();
        let mut constraint = None;
        let mut dimension = None;
        let held = self.show_asked.as_deref() == Some("constraint-list");
        controls::tall_group(ui, CONSTRAIN.get(words), 4.0 * TOOL + 8.0, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                ui.horizontal(|ui| {
                    let title = Msg::ConstraintsTitle.tr(lang);
                    controls::tool_menu_held(ui, Icon::Constraint, title, true, held, |ui| {
                        for tool in ConstraintTool::ALL {
                            let enabled = idle && constraints.contains(&tool);
                            let button = egui::Button::new(tool.msg().tr(lang));
                            if ui.add_enabled(enabled, button).clicked() {
                                constraint = Some(tool);
                                ui.close();
                            }
                        }
                    });
                    let title = Msg::DimensionsTitle.tr(lang);
                    controls::tool_menu(ui, Icon::DimLength, title, true, |ui| {
                        for tool in DimTool::ALL {
                            let enabled = idle && dimensions.contains(&tool);
                            let button = egui::Button::new(tool.msg().tr(lang));
                            if ui.add_enabled(enabled, button).clicked() {
                                dimension = Some(tool);
                                ui.close();
                            }
                        }
                    });
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.sketch.dim_input)
                        .hint_text(Msg::DimValueHint.tr(lang))
                        .desired_width(4.0 * TOOL),
                );
            });
        });
        if let Some(tool) = constraint {
            self.sketch.add_constraint(tool);
        }
        if let Some(tool) = dimension {
            self.sketch.add_dimension(tool);
        }
        let keep = KEEP_W.get(words);
        controls::tall_group(ui, SKETCH.get(words), width_of(ui, &[keep], 2), |ui| {
            let mut button = Big::new(Icon::Save, keep, Tint::Accent);
            button.primary = true;
            button.enabled = !self.win.read_only;
            if button
                .show(ui)
                .on_hover_text(Msg::KeepSketch.tr(lang))
                .clicked()
            {
                *cmd = Some(Cmd::KeepSketch);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                ui.horizontal(|ui| {
                    let tip = Msg::ToggleConstruction.tr(lang);
                    let elements = !self.sketch.picked.elements.is_empty();
                    if style::tool_button(ui, Icon::Construction, tip, false, idle && elements) {
                        self.sketch.toggle_construction();
                    }
                    let tip = Msg::DeleteSelection.tr(lang);
                    let any = !self.sketch.picked.is_empty();
                    let tint = Tint::Red;
                    if controls::tinted_tool(ui, Icon::Delete, tip, tint, false, idle && any) {
                        self.sketch.delete_selection();
                    }
                });
                ui.horizontal(|ui| {
                    let tip = Msg::CheckMenu.tr(lang);
                    if style::tool_button(ui, Icon::Info, tip, false, true) {
                        *cmd = Some(Cmd::CheckSketch);
                    }
                });
            });
        });
    }
}
