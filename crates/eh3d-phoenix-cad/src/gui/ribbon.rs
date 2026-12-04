// SPDX-License-Identifier: GPL-3.0-or-later
//! The ribbon of the window: the tools of the mode in use (model or sketch) in captioned groups, the lists of exports, reports and
//! suite entries, and the functions that do not exist yet, shown off. A button does what the entry of the menus or of the panel does.

use super::*;
use crate::dockui::SUITE_ENTRIES;
use crate::export::Format;
use crate::window::format_msg;
use eh3d_dock::controls::{self, NOT_AVAILABLE};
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
const EDIT: Text8 = Text8([
    "Edit",
    "Editar",
    "Modifica",
    "Bearbeiten",
    "Édition",
    "Editar",
    "编辑",
    "編集",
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
const PATTERNS: Text8 = Text8([
    "Patterns",
    "Patrones",
    "Serie",
    "Muster",
    "Répétitions",
    "Padrões",
    "阵列",
    "パターン",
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
const INSERT: Text8 = Text8([
    "Insert",
    "Insertar",
    "Inserisci",
    "Einfügen",
    "Insérer",
    "Inserir",
    "插入",
    "挿入",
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
const VALUE: Text8 = Text8([
    "Value", "Valor", "Valore", "Wert", "Valeur", "Valor", "数值", "値",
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
            let lang = self.win.lang;
            let words = dockui::view_lang(lang);
            controls::group(ui, VIEW.get(words), 3, |ui| {
                if style::tool_button(ui, Icon::Fit, Msg::FitView.tr(lang), false, true) {
                    cmd = Some(Cmd::FitView);
                }
                if style::tool_button(ui, Icon::Layers, Msg::PlTitle.tr(lang), false, true) {
                    cmd = Some(Cmd::ShowDrawings);
                }
                let other = look().toggled().label().get(words);
                toggle = style::tool_button(ui, Icon::Theme, other, false, true);
            });
        });
        if toggle {
            self.choose_look(ui.ctx(), look().toggled());
        }
        cmd
    }

    /// The files, undo and redo, and the two modes.
    fn common_groups(&mut self, ui: &mut egui::Ui, facts: &MenuFacts, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let sketch = facts.sketch_mode;
        let off = dockui::disabled_entries(facts);
        controls::group(ui, FILE.get(words), 5, |ui| {
            let std = |a: StdAction| Some(Cmd::Std(a));
            if style::tool_button(ui, Icon::New, dock_word(words, DockText::New), false, true) {
                *cmd = std(StdAction::New);
            }
            let open = dock_word(words, DockText::Open);
            if style::tool_button(ui, Icon::Open, open, false, true) {
                *cmd = std(StdAction::Open);
            }
            let save = dock_word(words, DockText::Save);
            if style::tool_button(ui, Icon::Save, save, false, facts.can_save || sketch) {
                *cmd = std(StdAction::Save);
            }
            controls::tool_menu(ui, Icon::Export, Msg::ExportMenu.tr(lang), !sketch, |ui| {
                for format in Format::ALL {
                    if ui.button(format_msg(format).tr(lang)).clicked() {
                        *cmd = Some(Cmd::Export(format));
                        ui.close();
                    }
                }
            });
            controls::tool_menu(ui, Icon::Suite, Msg::SuiteMenu.tr(lang), !sketch, |ui| {
                for (id, msg, entry) in SUITE_ENTRIES {
                    let enabled = !off.iter().any(|x| x == id);
                    if ui
                        .add_enabled(enabled, egui::Button::new(msg.tr(lang)))
                        .clicked()
                    {
                        *cmd = Some(entry);
                        ui.close();
                    }
                }
            });
        });
        controls::group(ui, EDIT.get(words), 2, |ui| {
            let undo = dock_word(words, DockText::Undo);
            if style::tool_button(ui, Icon::Undo, undo, false, facts.can_undo) {
                *cmd = Some(Cmd::Std(StdAction::Undo));
            }
            let redo = dock_word(words, DockText::Redo);
            if style::tool_button(ui, Icon::Redo, redo, false, facts.can_redo) {
                *cmd = Some(Cmd::Std(StdAction::Redo));
            }
        });
        controls::group(ui, MODE.get(words), 2, |ui| {
            if style::tool_button(ui, Icon::Cube, Msg::ModelTitle.tr(lang), !sketch, true) {
                *cmd = Some(Cmd::EditModel);
            }
            let drawing = Msg::WorkspaceSketch.tr(lang);
            if style::tool_button(ui, Icon::Sketch, drawing, sketch, true) {
                *cmd = Some(Cmd::EditSketch);
            }
        });
    }

    /// The groups of the model: the steps that can be added, what is inserted, the checks and what is to come.
    fn model_groups(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let editable = !self.win.read_only && self.asking.is_none();
        let mut add = None;
        let steps: [(Text8, &[Step]); 3] = [
            (
                FEATURES,
                &[
                    (NewStep::Hole, Msg::AddHole, Icon::Hole),
                    (NewStep::Post, Msg::AddPost, Icon::Post),
                    (NewStep::Edging, Msg::AddEdging, Icon::Edging),
                    (NewStep::Extrude, Msg::AddExtrude, Icon::Extrude),
                    (NewStep::Pocket, Msg::AddPocket, Icon::Pocket),
                ],
            ),
            (
                PATTERNS,
                &[
                    (NewStep::HolePattern, Msg::AddHolePattern, Icon::HolePattern),
                    (NewStep::PostPattern, Msg::AddPostPattern, Icon::PostPattern),
                ],
            ),
            (
                ASSEMBLY,
                &[
                    (NewStep::Part, Msg::AddPart, Icon::Part),
                    (NewStep::Mate, Msg::AddMate, Icon::Mate),
                    (NewStep::Fins, Msg::AddFins, Icon::Fins),
                    (NewStep::Turned, Msg::AddTurned, Icon::Turned),
                    (NewStep::Swept, Msg::AddSwept, Icon::Swept),
                ],
            ),
        ];
        for (caption, tools) in steps {
            controls::group(ui, caption.get(words), tools.len(), |ui| {
                for (kind, msg, icon) in tools {
                    if style::tool_button(ui, *icon, msg.tr(lang), false, editable) {
                        add = Some(*kind);
                    }
                }
            });
        }
        if let Some(kind) = add {
            self.win.add_step(kind);
        }
        controls::group(ui, INSERT.get(words), 3, |ui| {
            if style::tool_button(ui, Icon::Folder, Msg::OpenLibrary.tr(lang), false, true) {
                *cmd = Some(Cmd::OpenLibrary);
            }
            let dxf = Msg::PanelImportDxf.tr(lang);
            if style::tool_button(ui, Icon::Polyline, dxf, false, editable) {
                *cmd = Some(Cmd::ImportDxf);
            }
            if style::tool_button(ui, Icon::Open, Msg::MvMenu.tr(lang), false, true) {
                *cmd = Some(Cmd::ViewFile);
            }
        });
        controls::group(ui, INSPECT.get(words), 5, |ui| {
            for (tool, msg, icon) in [
                (
                    MeasureTool::Distance,
                    Msg::MeasureDistanceTool,
                    Icon::Measure,
                ),
                (MeasureTool::Angle, Msg::MeasureAngleTool, Icon::DimAngle),
            ] {
                let on = self.win.measure_tool == tool;
                if style::tool_button(ui, icon, msg.tr(lang), on, true) {
                    self.win
                        .set_measure_tool(if on { MeasureTool::Off } else { tool });
                }
            }
            if style::tool_button(ui, Icon::Info, Msg::ReportShow.tr(lang), false, true) {
                *cmd = Some(Cmd::FitReport);
            }
            controls::tool_menu(ui, Icon::Report, Msg::ReportsMenu.tr(lang), true, |ui| {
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
        let not_yet = NOT_AVAILABLE.get(words);
        controls::group(ui, TO_COME.get(words), 4, |ui| {
            for (icon, name) in [
                (Icon::Boolean, BOOLEAN),
                (Icon::Fillet, FILLET),
                (Icon::Thread, THREAD),
                (Icon::Script, SCRIPT),
            ] {
                controls::unavailable_tool(ui, icon, name.get(words), not_yet);
            }
        });
    }

    /// The groups of the sketch: the drawing tools, the changes with the value they use, the sketch itself and what is to come.
    fn sketch_groups(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) {
        let lang = self.win.lang;
        let words = dockui::view_lang(lang);
        let idle = self.asking.is_none();
        controls::group(ui, DRAW.get(words), Tool::ALL.len(), |ui| {
            for tool in Tool::ALL {
                let on = self.sketch.tool == tool;
                if style::tool_button(ui, tool_icon(tool), tool.msg().tr(lang), on, true) {
                    self.sketch.set_tool(tool);
                }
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
        controls::group(ui, MODIFY.get(words), can.len(), |ui| {
            for (i, (icon, name, hint)) in change_icons().into_iter().enumerate() {
                let tip = format!("{}: {}", name.tr(lang), hint.tr(lang));
                if style::tool_button(ui, icon, &tip, false, idle && can[i]) {
                    change = Some(i);
                }
            }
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
        controls::group(ui, VALUE.get(words), 4, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.sketch.dim_input)
                    .hint_text(Msg::DimValueHint.tr(lang))
                    .desired_width(4.0 * TOOL)
                    .min_size(Vec2::new(4.0 * TOOL, TOOL))
                    .align(egui::Align2::LEFT_CENTER),
            );
        });
        controls::group(ui, SKETCH.get(words), 4, |ui| {
            let words = Msg::ToggleConstruction.tr(lang);
            let elements = !self.sketch.picked.elements.is_empty();
            if style::tool_button(ui, Icon::Construction, words, false, idle && elements) {
                self.sketch.toggle_construction();
            }
            let words = Msg::DeleteSelection.tr(lang);
            let any = !self.sketch.picked.is_empty();
            if style::tool_button(ui, Icon::Delete, words, false, idle && any) {
                self.sketch.delete_selection();
            }
            if style::tool_button(ui, Icon::Info, Msg::CheckMenu.tr(lang), false, true) {
                *cmd = Some(Cmd::CheckSketch);
            }
            let words = Msg::KeepSketch.tr(lang);
            if style::tool_button(ui, Icon::Save, words, false, !self.win.read_only) {
                *cmd = Some(Cmd::KeepSketch);
            }
        });
        let not_yet = NOT_AVAILABLE.get(words);
        controls::group(ui, TO_COME.get(words), 2, |ui| {
            for (icon, name) in [(Icon::Spline, SPLINE), (Icon::Ellipse, ELLIPSE)] {
                controls::unavailable_tool(ui, icon, name.get(words), not_yet);
            }
        });
    }
}
