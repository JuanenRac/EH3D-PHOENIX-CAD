// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/gui/texts.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The window of the title and the description of the project of the suite, in each of the eight
//! languages. Reading and writing are decided in [`crate::suitewin`]; this only draws them.

use super::*;

/// What is typed in the window of the texts.
pub(super) struct TextsForm {
    /// The file the texts were read from.
    file: Option<std::path::PathBuf>,
    /// The language of the texts shown.
    language: Lang,
    title: String,
    description: String,
    /// The title and the description as the file has them for this language.
    read: (String, String),
    /// What was typed in other languages and not written yet.
    drafts: Vec<(Lang, String, String)>,
    /// What the last reading or writing said, and whether all was in order.
    said: Option<(String, bool)>,
}

impl TextsForm {
    fn read(win: &Window, language: Lang) -> TextsForm {
        let lang = win.lang;
        let read = suitewin::current_file(win)
            .ok_or_else(|| Msg::SuiteNeedFile.tr(lang).to_owned())
            .and_then(|file| {
                suitewin::read_texts(&file, language).map_err(|e| error_text(&e, lang))
            });
        let (title, description, said) = match read {
            Ok((title, description)) => (title, description, None),
            Err(why) => (String::new(), String::new(), Some((why, false))),
        };
        TextsForm {
            file: suitewin::current_file(win),
            language,
            read: (title.clone(), description.clone()),
            drafts: Vec::new(),
            title,
            description,
            said,
        }
    }

    /// Shows the form read for another language: what was typed and not written is kept, and comes
    /// back with its language.
    fn switch(&mut self, mut next: TextsForm) {
        let mut drafts = std::mem::take(&mut self.drafts);
        drafts.retain(|d| d.0 != self.language);
        if self.title != self.read.0 || self.description != self.read.1 {
            let title = std::mem::take(&mut self.title);
            let description = std::mem::take(&mut self.description);
            drafts.push((self.language, title, description));
        }
        if let Some((_, title, description)) = drafts.iter().find(|d| d.0 == next.language) {
            next.title.clone_from(title);
            next.description.clone_from(description);
        }
        next.drafts = drafts;
        *self = next;
    }

    /// The texts of `language` are in the file now.
    fn written(&mut self, language: Lang, title: &str, description: &str) {
        self.drafts.retain(|d| d.0 != language);
        if self.language == language {
            self.read = (title.to_owned(), description.to_owned());
        }
    }
}

impl App {
    /// Opens the window of the texts in the language of the program.
    pub(super) fn open_texts(&mut self) {
        self.texts = Some(TextsForm::read(&self.win, self.win.lang));
    }

    /// The window of the title and the description, while it is open.
    pub(super) fn texts_window(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.texts else {
            return;
        };
        // another project was opened: its own texts are shown
        if form.file != suitewin::current_file(&self.win) {
            *form = TextsForm::read(&self.win, form.language);
        }
        let lang = self.win.lang;
        let editable = !self.win.read_only;
        let mut open = true;
        let mut chosen = None;
        let mut write = false;
        egui::Window::new(Msg::SuiteTextsMenu.tr(lang))
            .id(egui::Id::unique("suite-texts"))
            .open(&mut open)
            .default_size([520.0, 300.0])
            .show(ctx, |ui| {
                egui::ComboBox::from_label(Msg::SuiteLanguageField.tr(lang))
                    .selected_text(form.language.name())
                    .show_ui(ui, |ui| {
                        for l in Lang::ALL {
                            if ui.selectable_label(l == form.language, l.name()).clicked() {
                                chosen = Some(l);
                            }
                        }
                    });
                ui.label(Msg::SuiteTitleField.tr(lang));
                ui.add(egui::TextEdit::singleline(&mut form.title).desired_width(f32::INFINITY));
                ui.label(Msg::SuiteDescriptionField.tr(lang));
                ui.add(
                    egui::TextEdit::multiline(&mut form.description).desired_width(f32::INFINITY),
                );
                ui.label(egui::RichText::new(Msg::SuiteTextsEnglish.tr(lang)).color(dim_ink()));
                let button = egui::Button::new(Msg::SuiteTextsWrite.tr(lang));
                if ui.add_enabled(editable, button).clicked() {
                    write = true;
                }
                if let Some((text, ok)) = &form.said {
                    if *ok {
                        ui.label(text);
                    } else {
                        ui.colored_label(danger_ink(), text);
                    }
                }
            });
        if let Some(language) = chosen {
            form.switch(TextsForm::read(&self.win, language));
        }
        let asked = write.then(|| (form.language, form.title.clone(), form.description.clone()));
        if !open {
            self.texts = None;
        }
        if let Some((language, title, description)) = asked {
            let write = Write::Texts {
                language,
                title: title.clone(),
                description: description.clone(),
            };
            if !self.ask_first(write) {
                self.write_texts_now(language, &title, &description);
            }
        }
    }

    /// Writes the title and the description and says how it went in the window of the texts.
    pub(super) fn write_texts_now(&mut self, language: Lang, title: &str, description: &str) {
        let read_from = self.texts.as_ref().and_then(|form| form.file.clone());
        let said = suitewin::write_texts_of(
            &mut self.win,
            read_from.as_deref(),
            language,
            title,
            description,
        );
        if let Some(form) = &mut self.texts {
            if said.is_ok() {
                form.written(language, title, description);
            }
            form.said = Some(match said {
                Ok(text) => (text, true),
                Err(why) => (why, false),
            });
        }
        self.refresh_branches();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(language: Lang, title: &str) -> TextsForm {
        TextsForm {
            file: None,
            language,
            title: title.to_owned(),
            description: String::new(),
            read: (title.to_owned(), String::new()),
            drafts: Vec::new(),
            said: None,
        }
    }

    #[test]
    fn what_is_typed_stays_while_another_language_is_looked_at() {
        let mut shown = form(Lang::En, "Box");
        shown.title = "Box of tools".into();
        shown.switch(form(Lang::Es, "Caja"));
        assert_eq!(shown.title, "Caja");
        shown.switch(form(Lang::En, "Box"));
        assert_eq!(shown.title, "Box of tools");
        shown.written(Lang::En, "Box of tools", "");
        shown.switch(form(Lang::Es, "Caja"));
        shown.switch(form(Lang::En, "Box of tools"));
        assert_eq!(shown.title, "Box of tools");
        assert!(shown.drafts.is_empty());
    }
}
