// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/window/link.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The panels of the window that look beyond the file: the units the project keeps and the
//! project on the EH3D server. Both are thin: the units are those of `project-units` and the
//! server is the store of [`crate::server`], the same one the five `server-*` commands use.

use std::sync::mpsc::{channel, Receiver};

use super::*;
use crate::server::{Remote, Store};
use crate::servercad::Answer;

/// What the window asks of the server. Everything it needs is in it, so the call can be made away
/// from the thread that draws the window.
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) enum ServerAsk {
    /// Keep the project, unless somebody else saved a version that was not seen here.
    Save {
        name: String,
        bytes: Vec<u8>,
        comment: String,
        seen: Option<(String, String)>,
        contract: crate::servercad::ContractOptions,
    },
    /// Read a project.
    Open { name: String },
    /// The projects whose name holds the text.
    List { query: String },
    /// A check or a report of the station.
    Station {
        kind: String,
        name: String,
        project: String,
    },
    /// Read a project to compare it with the open one.
    Compare { name: String },
}

/// What the server told.
#[derive(Debug, Clone)]
pub(crate) enum ServerTold {
    /// Why nothing was done.
    Refused(String),
    /// Somebody else saved a version: nothing was sent.
    Newer {
        name: String,
        version: u64,
        tag: String,
    },
    /// The project is on the server.
    Saved {
        name: String,
        version: u64,
        unchanged: bool,
        seen: Option<(String, String)>,
    },
    /// The bytes of a project that was asked to be opened.
    Loaded {
        name: String,
        bytes: Vec<u8>,
        seen: Option<(String, String)>,
    },
    /// The projects of a list.
    Listed(Vec<Remote>),
    /// The answer of the station.
    Answered { name: String, answer: Box<Answer> },
    /// The bytes of a project to compare.
    Compared(Vec<u8>),
}

/// The version of the server that holds these bytes, when one does.
fn seen_in(store: &mut Store, name: &str, bytes: &[u8]) -> Option<(String, String)> {
    store
        .held(name, bytes)
        .ok()
        .flatten()
        .filter(|held| held.same)
        .map(|held| (name.to_string(), held.tag))
}

/// Makes the calls of one order. It touches nothing of the window.
pub(crate) fn ask_server(store: &mut Store, ask: ServerAsk) -> ServerTold {
    let told = match ask {
        ServerAsk::Save {
            name,
            bytes,
            comment,
            seen,
            contract,
        } => {
            store.set_contract(contract);
            // a version somebody else saved is not replaced without a second order to save
            match store.held(&name, &bytes) {
                Ok(Some(held)) => {
                    let known = Some((name.clone(), held.tag.clone()));
                    if !held.same && seen != known {
                        return ServerTold::Newer {
                            name,
                            version: held.version,
                            tag: held.tag,
                        };
                    }
                }
                Ok(None) => {}
                Err(e) => return ServerTold::Refused(e.text),
            }
            store
                .save(&name, &bytes, &comment)
                .map(|w| ServerTold::Saved {
                    seen: seen_in(store, &name, &bytes),
                    name,
                    version: w.version,
                    unchanged: w.unchanged,
                })
        }
        ServerAsk::Open { name } => store.load(&name).map(|bytes| ServerTold::Loaded {
            seen: seen_in(store, &name, &bytes),
            name,
            bytes,
        }),
        ServerAsk::List { query } => store.projects(&query).map(ServerTold::Listed),
        ServerAsk::Station {
            kind,
            name,
            project,
        } => store
            .station(&kind, &name, &project)
            .map(|answer| ServerTold::Answered {
                name,
                answer: Box::new(answer),
            }),
        ServerAsk::Compare { name } => store.load(&name).map(ServerTold::Compared),
    };
    told.unwrap_or_else(|e| ServerTold::Refused(e.text))
}

/// [`ask_server`] on a thread of its own, over the link of the settings: the call returns at once
/// and the answer arrives on the channel, after which `wake` is called.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) fn ask_in_background(
    link: eh3d_serverclient::Settings,
    lang: Lang,
    max_bytes: usize,
    ask: ServerAsk,
    wake: impl FnOnce() + Send + 'static,
) -> Receiver<ServerTold> {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let answer = match Store::connect(&link, lang, max_bytes) {
            Ok(mut store) => ask_server(&mut store, ask),
            Err(e) => ServerTold::Refused(e.text),
        };
        // nobody waits any more when the window is closed
        let _ = tell.send(answer);
        wake();
    });
    told
}

impl Window {
    // -----------------------------------------------------------------------------------------
    // The units of the project
    // -----------------------------------------------------------------------------------------

    /// The text of the units panel in the language of the window: the unit and the decimals the
    /// project keeps, or the ones of the settings that it follows.
    pub fn units_panel_text(&self) -> String {
        let lang = self.lang;
        match self.project_units() {
            Some(u) => fill(
                Msg::UnitsSet.tr(lang),
                &[u.unit.suffix(), &u.decimals.to_string()],
            ),
            None => fill(
                Msg::UnitsNone.tr(lang),
                &[
                    self.settings.unit.suffix(),
                    &self.settings.decimals.to_string(),
                ],
            ),
        }
    }

    /// Sets the units of the project from the two texts of the panel: a unit (`nm`, `um`, `mm`,
    /// `cm`, `m`, `in` or `mil`) and the decimals (0 to 12). An empty text keeps what the project
    /// shows now. A unit that is not one, or decimals that are not a whole number, are refused
    /// and the status says so; nothing changes then.
    pub fn apply_units_text(&mut self, unit: &str, decimals: &str) -> bool {
        let unit = unit.trim();
        let decimals = decimals.trim();
        let now = self.project_units();
        let shown_unit = now.map_or(self.settings.unit, |u| u.unit);
        let shown_decimals = now.map_or(self.settings.decimals, |u| u.decimals);
        let unit = if unit.is_empty() {
            shown_unit
        } else {
            match Unit::from_suffix(unit) {
                Some(u) => u,
                None => {
                    self.status = Status::Error(CadError::UnknownName(format!(
                        "{unit} is not nm, um, mm, cm, m, in or mil"
                    )));
                    return false;
                }
            }
        };
        let decimals = if decimals.is_empty() {
            shown_decimals
        } else {
            match decimals.parse::<u32>() {
                Ok(d) => d,
                Err(_) => {
                    self.status = Status::Error(CadError::ValueOutOfRange("decimals"));
                    return false;
                }
            }
        };
        self.set_project_units(Some(ProjectUnits { unit, decimals }))
    }

    // -----------------------------------------------------------------------------------------
    // The title block of the drawings
    // -----------------------------------------------------------------------------------------

    /// The five texts of the title block (organisation, title, number, revision and author), as
    /// the settings hold them: what the panel starts with.
    pub fn title_block_fields(&self) -> [String; 5] {
        let t = &self.settings.title_block;
        [
            t.organisation.clone(),
            t.title.clone(),
            t.number.clone(),
            t.revision.clone(),
            t.author.clone(),
        ]
    }

    /// The text of the title block panel in the language of the window: whether the drawings carry
    /// it and its five texts (an empty title is the name of the project).
    pub fn title_block_panel_text(&self) -> String {
        let lang = self.lang;
        let t = &self.settings.title_block;
        let state = if t.enabled {
            Msg::TitleBlockOn
        } else {
            Msg::TitleBlockOff
        };
        let title = if t.title.is_empty() {
            Msg::TitleBlockEmptyTitle.tr(lang)
        } else {
            t.title.as_str()
        };
        let mut lines = vec![fill(Msg::TitleBlockHead.tr(lang), &[state.tr(lang)])];
        for (msg, value) in [
            (Msg::TbOrganisation, t.organisation.as_str()),
            (Msg::TbTitle, title),
            (Msg::TbNumber, t.number.as_str()),
            (Msg::TbRevision, t.revision.as_str()),
            (Msg::TbAuthor, t.author.as_str()),
        ] {
            lines.push(format!("{}: {value}", msg.tr(lang)));
        }
        lines.join("\n")
    }

    /// Keeps a title block for the drawings of this window: whether it is drawn and its five
    /// texts, each checked like the same key of the settings (at most 80 characters on one line).
    /// All or nothing: when one text is refused the status says which and the title block stays
    /// as it was. It is not kept in the project file.
    pub fn apply_title_block(&mut self, enabled: bool, fields: &[String; 5]) -> bool {
        let mut block = self.settings.title_block.clone();
        for (key, value) in ["organisation", "title", "number", "revision", "author"]
            .iter()
            .zip(fields)
        {
            if let Err(e) = block.set_field(key, value.trim()) {
                self.status = Status::Error(e);
                return false;
            }
        }
        block.enabled = enabled;
        self.settings.title_block = block;
        let state = if enabled {
            Msg::TitleBlockOn
        } else {
            Msg::TitleBlockOff
        };
        self.status = Status::Done(Msg::TitleBlockSaved, vec![state.tr(self.lang).to_string()]);
        true
    }

    // -----------------------------------------------------------------------------------------
    // The project on the server
    // -----------------------------------------------------------------------------------------

    /// The text of the server panel in the language of the window: where the link points to, or
    /// that no address is set.
    pub fn server_panel_text(&self) -> String {
        let lang = self.lang;
        let link = &self.settings.server;
        if !link.is_configured() {
            return Msg::ServerNotSet.tr(lang).to_string();
        }
        fill(Msg::ServerAddress.tr(lang), &[&link.server_address])
    }

    /// A store over the link of the settings, or the sentence that says why there is none.
    pub fn server_store(&self) -> Result<Store, String> {
        Store::connect(
            &self.settings.server,
            self.lang,
            self.settings.mechanical.max_bytes,
        )
        .map_err(|e| e.text)
    }

    /// The name a project gets on the server: the one typed, or the name of its file without the
    /// extension when nothing is typed.
    pub fn server_name_for(&self, typed: &str) -> Option<String> {
        let typed = typed.trim();
        if !typed.is_empty() {
            return Some(typed.to_string());
        }
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
    }

    fn server_problem(&mut self, text: String) -> bool {
        self.status = Status::Problem(Msg::ServerText, vec![text]);
        false
    }

    /// The order to save the project on the server, or nothing when it is refused here (the
    /// status says why): no name, what is encrypted, or a project that cannot be written.
    pub(crate) fn server_save_ask(&mut self, typed: &str, comment: &str) -> Option<ServerAsk> {
        // what is encrypted on this computer is never sent in clear (the command line refuses it too)
        if self.unlocked_file.is_some() {
            self.server_problem(Msg::ServerEncrypted.tr(self.lang).to_string());
            return None;
        }
        let Some(name) = self.server_name_for(typed) else {
            self.server_problem(Msg::ServerBadName.tr(self.lang).replace("{0}", ""));
            return None;
        };
        let mut document = self.document.clone();
        let bytes = match document
            .set_mechanical(&self.mech, &self.settings.mechanical)
            .and_then(|()| document.set_sketches(&self.mech.sketches, &self.sketch_settings))
            .and_then(|()| document.set_variants(&self.mech.variants, &self.settings.variants))
            .and_then(|()| document.set_variable_links(&self.mech.links))
        {
            Ok(()) => document.to_bytes(),
            Err(e) => {
                self.status = Status::Error(e);
                return None;
            }
        };
        Some(ServerAsk::Save {
            name,
            bytes,
            comment: comment.to_string(),
            seen: self.server_seen.clone(),
            contract: crate::servercad::ContractOptions::from_settings(&self.settings),
        })
    }

    /// The order to check or report the project at the station, or why there is none.
    pub(crate) fn server_station_ask(
        &mut self,
        kind: &str,
        typed: &str,
    ) -> Result<ServerAsk, String> {
        let Some(name) = self.server_name_for(typed) else {
            let text = Msg::ServerBadName.tr(self.lang).replace("{0}", "");
            self.server_problem(text.clone());
            return Err(text);
        };
        match self.station_project_text(&name) {
            Ok(project) => Ok(ServerAsk::Station {
                kind: kind.to_string(),
                name,
                project,
            }),
            Err(e) => {
                let text = e.to_string();
                self.status = Status::Error(e);
                Err(text)
            }
        }
    }

    /// Puts into the window what the server told: whether it was done, and the text the panel
    /// shows for a list, an answer of the station or a comparison.
    pub(crate) fn server_take(&mut self, told: ServerTold) -> (bool, String) {
        match told {
            ServerTold::Refused(text) => {
                self.server_problem(text.clone());
                (false, text)
            }
            ServerTold::Newer { name, version, tag } => {
                self.server_seen = Some((name.clone(), tag));
                self.status = Status::Problem(Msg::ServerNewer, vec![name, version.to_string()]);
                (false, String::new())
            }
            ServerTold::Saved {
                name,
                version,
                unchanged,
                seen,
            } => {
                self.server_seen = seen;
                let msg = if unchanged {
                    Msg::ServerUnchanged
                } else {
                    Msg::ServerSaved
                };
                self.status = Status::Done(msg, vec![name, version.to_string()]);
                (true, String::new())
            }
            ServerTold::Loaded { name, bytes, seen } => {
                match self.read_project_bytes(&bytes, None) {
                    Ok(()) => {
                        // the password of the file that was open before does not belong to this project
                        self.release_passwords();
                        self.server_seen = seen;
                        self.status =
                            Status::Done(Msg::ServerLoaded, vec![name, bytes.len().to_string()]);
                        (true, String::new())
                    }
                    Err(status) => {
                        self.status = status;
                        (false, String::new())
                    }
                }
            }
            ServerTold::Listed(list) => (true, self.server_lines(&list)),
            ServerTold::Answered { name, answer } => {
                let v = &answer.verdict;
                let word = if v.pass {
                    Msg::ServerPass
                } else {
                    Msg::ServerFail
                };
                self.status = Status::Done(
                    Msg::ServerCheckHead,
                    vec![
                        name.clone(),
                        word.tr(self.lang).to_string(),
                        v.errors.to_string(),
                        v.warnings.to_string(),
                    ],
                );
                (true, crate::server_cli::describe(self.lang, &name, &answer))
            }
            ServerTold::Compared(bytes) => (true, self.compare_with_bytes_text(&bytes)),
        }
    }

    /// Saves the project on the server as a new version of its file (nothing is written when it is
    /// the version already there). The project keeps its own file, its unsaved mark and its
    /// history: the server is one more place to keep it, not a save. False, and the status says
    /// why, when there is no name, the link refuses or the project cannot be written.
    pub fn server_save_with(&mut self, store: &mut Store, typed: &str, comment: &str) -> bool {
        match self.server_save_ask(typed, comment) {
            Some(ask) => self.server_take(ask_server(store, ask)).0,
            None => false,
        }
    }

    /// Opens the project of this name from the server, as a project with no file yet (saving asks
    /// for one). False, and the status says why, when the server has none of that name, the link
    /// refuses or what it holds is not a project of this program.
    pub fn server_open_with(&mut self, store: &mut Store, name: &str) -> bool {
        let name = name.trim().to_string();
        self.server_take(ask_server(store, ServerAsk::Open { name }))
            .0
    }

    /// The project of this window as the station `cad` of the server reads it (unsaved changes
    /// included), under the name it has on the server.
    pub fn station_project_text(&self, name: &str) -> Result<String, CadError> {
        if self.unlocked_file.is_some() {
            return Err(CadError::SuiteBranch(
                Msg::ServerEncrypted.tr(self.lang).to_string(),
            ));
        }
        let mut document = self.document.clone();
        document.set_mechanical(&self.mech, &self.settings.mechanical)?;
        document.set_sketches(&self.mech.sketches, &self.sketch_settings)?;
        document.set_variants(&self.mech.variants, &self.settings.variants)?;
        document.set_variable_links(&self.mech.links)?;
        let options = crate::servercad::ContractOptions::from_settings(&self.settings);
        crate::servercad::project_json_with(&document, name, &options)
    }

    /// Asks the station of the server for a `check` or a `report` of the project and tells the
    /// answer in the language of the window (or why there is none). The status says the verdict.
    pub fn server_station_with(&mut self, store: &mut Store, kind: &str, typed: &str) -> String {
        match self.server_station_ask(kind, typed) {
            Ok(ask) => self.server_take(ask_server(store, ask)).1,
            Err(text) => text,
        }
    }

    /// [`Window::server_station_with`] over the link of the settings.
    pub fn server_station_now(&mut self, kind: &str, typed: &str) -> String {
        match self.server_store() {
            Ok(mut store) => self.server_station_with(&mut store, kind, typed),
            Err(text) => {
                self.server_problem(text.clone());
                text
            }
        }
    }

    /// [`Window::server_save_with`] over the link of the settings (the sentence that says why there
    /// is none is the status when there is no address).
    pub fn server_save_now(&mut self, typed: &str, comment: &str) -> bool {
        match self.server_store() {
            Ok(mut store) => self.server_save_with(&mut store, typed, comment),
            Err(text) => self.server_problem(text),
        }
    }

    /// [`Window::server_open_with`] over the link of the settings.
    pub fn server_open_now(&mut self, name: &str) -> bool {
        match self.server_store() {
            Ok(mut store) => self.server_open_with(&mut store, name),
            Err(text) => self.server_problem(text),
        }
    }

    /// [`Window::server_list_with`] over the link of the settings.
    pub fn server_list_now(&self, query: &str) -> String {
        match self.server_store() {
            Ok(mut store) => self.server_list_with(&mut store, query),
            Err(text) => text,
        }
    }

    /// The projects of the server whose name holds the text, one to a line, in the language of the
    /// window (or the sentence that says why they cannot be listed).
    pub fn server_list_with(&self, store: &mut Store, query: &str) -> String {
        match store.projects(query.trim()) {
            Ok(list) => self.server_lines(&list),
            Err(e) => e.text,
        }
    }

    fn server_lines(&self, list: &[Remote]) -> String {
        list.iter()
            .map(|p| {
                fill(
                    Msg::ServerProjectLine.tr(self.lang),
                    &[&p.id, &p.name, &p.files.to_string()],
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serverfake::MemoryStore;
    use eh3d_serverclient as sc;

    const TOKEN: &str = "t0ken-of-the-tests";

    fn frame() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/frame.phoenixproj"
        ))
    }

    fn fresh(lang: Lang) -> Window {
        Window::new(lang, Settings::defaults(), UiSettings::defaults()).unwrap()
    }

    #[test]
    fn a_server_that_does_not_answer_does_not_hold_the_caller() {
        // the connection is taken and nothing is ever said
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut link = sc::Settings::default();
        let address = silent.local_addr().unwrap().to_string();
        link.set("server_address", &address).unwrap();
        link.set("server_token", TOKEN).unwrap();
        link.set("server_retries", "0").unwrap();
        link.set("server_timeout_s", "5").unwrap();
        let ask = ServerAsk::List {
            query: String::new(),
        };
        let told = ask_in_background(link, Lang::En, 1 << 20, ask, || {});
        assert!(told.try_recv().is_err(), "the answer came within the call");
        let answer = told
            .recv_timeout(std::time::Duration::from_secs(60))
            .unwrap();
        assert!(matches!(answer, ServerTold::Refused(_)), "{answer:?}");
    }

    fn store_over(mem: &MemoryStore, lang: Lang) -> Store {
        let mut link = sc::Settings::default();
        link.set("server_address", "memory:1").unwrap();
        link.set("server_token", TOKEN).unwrap();
        link.set("server_retries", "0").unwrap();
        Store::over(sc::Client::new(link, Box::new(mem.clone())), lang, 1 << 20)
    }

    #[test]
    fn the_units_panel_says_what_the_project_keeps_and_sets_them_from_two_texts() {
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()), "{:?}", w.status);
        let follows = w.units_panel_text();
        assert!(
            follows.starts_with("The project has no units of its own"),
            "{follows}"
        );
        // an empty text keeps what is shown now
        assert!(w.apply_units_text("", ""), "{:?}", w.status);
        assert_eq!(
            w.units_panel_text(),
            fill(
                Msg::UnitsSet.tr(Lang::En),
                &[
                    Settings::defaults().unit.suffix(),
                    &Settings::defaults().decimals.to_string()
                ]
            )
        );
        assert!(w.apply_units_text(" in ", "3"), "{:?}", w.status);
        assert_eq!(w.units_panel_text(), "Units of the project: in, 3 decimals");
        assert_eq!(
            w.project_units(),
            Some(ProjectUnits {
                unit: Unit::from_suffix("in").unwrap(),
                decimals: 3
            })
        );
        // only the decimals change when the unit is left empty
        assert!(w.apply_units_text("", "1"));
        assert_eq!(w.units_panel_text(), "Units of the project: in, 1 decimals");
    }

    #[test]
    fn units_that_are_not_units_are_refused_and_nothing_changes() {
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()));
        let before = w.units_panel_text();
        for (unit, decimals) in [("furlong", "2"), ("mm", "x"), ("mm", "-1"), ("mm", "13")] {
            assert!(!w.apply_units_text(unit, decimals), "{unit} {decimals}");
            assert!(matches!(w.status, Status::Error(_)), "{:?}", w.status);
            assert_eq!(w.units_panel_text(), before);
        }
    }

    #[test]
    fn the_server_panel_tells_the_address_or_that_there_is_none_in_each_language() {
        for lang in Lang::ALL {
            let w = fresh(lang);
            assert_eq!(w.server_panel_text(), Msg::ServerNotSet.tr(lang));
        }
        let mut settings = Settings::defaults();
        settings
            .server
            .set("server_address", "10.20.30.40:18200")
            .unwrap();
        let w = Window::new(Lang::De, settings, UiSettings::defaults()).unwrap();
        assert_eq!(w.server_panel_text(), "Server: 10.20.30.40:18200");
        assert!(w.server_store().is_ok());
        assert!(fresh(Lang::En).server_store().is_err());
    }

    #[test]
    fn a_project_is_saved_on_the_server_and_opened_from_it_without_a_file() {
        let mem = MemoryStore::new(TOKEN);
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()), "{:?}", w.status);
        let mut store = store_over(&mem, Lang::En);
        // the name of the file is the name on the server unless one is typed
        assert_eq!(w.server_name_for(""), Some("frame".to_string()));
        assert_eq!(w.server_name_for(" mine "), Some("mine".to_string()));
        assert!(
            w.server_save_with(&mut store, "", "first"),
            "{:?}",
            w.status
        );
        assert_eq!(
            w.status,
            Status::Done(Msg::ServerSaved, vec!["frame".into(), "1".into()])
        );
        // the same project again writes nothing
        assert!(w.server_save_with(&mut store, "", "again"));
        assert_eq!(
            w.status,
            Status::Done(Msg::ServerUnchanged, vec!["frame".into(), "1".into()])
        );
        assert_eq!(mem.project_names(), vec!["frame".to_string()]);
        // the server is not a save: the window keeps its file and its mark
        assert_eq!(w.path, Some(frame()));
        assert!(!w.dirty);
        let list = w.server_list_with(&mut store, "fra");
        assert!(list.contains("frame"), "{list}");
        assert_eq!(w.server_list_with(&mut store, "zzz"), "");
        // another window opens it from the server and has no file
        let mut other = fresh(Lang::En);
        assert!(
            other.server_open_with(&mut store, "frame"),
            "{:?}",
            other.status
        );
        assert!(matches!(other.status, Status::Done(Msg::ServerLoaded, _)));
        assert_eq!(other.path, None);
        assert!(!other.dirty);
        assert_eq!(other.part_list_text().unwrap(), w.part_list_text().unwrap());
        assert_eq!(other.server_name_for(""), None);
        assert!(!other.server_save_with(&mut store, "", ""));
        assert!(matches!(other.status, Status::Problem(Msg::ServerText, _)));
    }

    #[test]
    fn a_version_saved_by_somebody_else_is_replaced_only_by_a_second_order() {
        let mem = MemoryStore::new(TOKEN);
        let mut store = store_over(&mem, Lang::En);
        let mut ana = fresh(Lang::En);
        assert!(ana.open(&frame()));
        assert!(
            ana.server_save_with(&mut store, "shared", ""),
            "{:?}",
            ana.status
        );
        let mut luis = fresh(Lang::En);
        assert!(
            luis.server_open_with(&mut store, "shared"),
            "{:?}",
            luis.status
        );
        assert!(ana.apply_units_text("in", "3"));
        assert!(
            ana.server_save_with(&mut store, "shared", ""),
            "{:?}",
            ana.status
        );
        assert!(luis.apply_units_text("cm", "2"));
        assert!(!luis.server_save_with(&mut store, "shared", ""));
        assert!(
            matches!(luis.status, Status::Problem(Msg::ServerNewer, _)),
            "{:?}",
            luis.status
        );
        assert!(
            luis.server_save_with(&mut store, "shared", ""),
            "{:?}",
            luis.status
        );
    }

    #[test]
    fn a_project_of_an_encrypted_file_is_not_sent_to_the_server() {
        let mem = MemoryStore::new(TOKEN);
        let mut store = store_over(&mem, Lang::En);
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()));
        // what unlocking an encrypted branch leaves in the window
        w.unlocked_file = Some(frame());
        assert!(!w.server_save_with(&mut store, "secret", ""));
        w.server_station_with(&mut store, "check", "secret");
        assert!(w.status.is_problem(), "{:?}", w.status);
        assert!(mem.project_names().is_empty());
        // another project takes its place and the block goes with the password
        w.new_project();
        assert!(
            w.server_save_with(&mut store, "fresh", ""),
            "{:?}",
            w.status
        );
    }

    #[test]
    fn opening_a_project_of_the_server_forgets_the_password_of_the_file_that_was_open() {
        let mem = MemoryStore::new(TOKEN);
        let mut store = store_over(&mem, Lang::En);
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()));
        assert!(
            w.server_save_with(&mut store, "plain", ""),
            "{:?}",
            w.status
        );
        // what unlocking an encrypted branch leaves in the window
        w.unlocked_file = Some(frame());
        assert!(w.server_open_with(&mut store, "plain"), "{:?}", w.status);
        assert_eq!(w.unlocked_file, None);
    }

    #[test]
    fn what_the_server_cannot_do_is_told_in_the_language_of_the_window() {
        let mem = MemoryStore::new(TOKEN);
        let mut w = fresh(Lang::Es);
        let mut store = store_over(&mem, Lang::Es);
        assert!(!w.server_open_with(&mut store, "nothing-here"));
        match &w.status {
            Status::Problem(Msg::ServerText, v) => {
                assert_eq!(
                    v[0],
                    "El servidor no tiene ningún proyecto llamado nothing-here"
                )
            }
            other => panic!("{other:?}"),
        }
        // a name the server cannot take
        assert!(w.open(&frame()));
        assert!(!w.server_save_with(&mut store, "bad\u{1}name", ""));
        assert!(matches!(w.status, Status::Problem(Msg::ServerText, _)));
        assert!(mem.project_names().is_empty());
    }

    #[test]
    fn random_units_and_names_are_taken_or_refused_without_harm_with_a_fixed_seed() {
        let mut state = 0xA076_1D64_78BD_642Fu64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let units = [
            "", "mm", "cm", "in", "mil", "um", "nm", "m", "km", "x", " mm ",
        ];
        let decimals = ["", "0", "3", "12", "13", "-1", "x", "1.5", " 2 "];
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()));
        let (mut kept, mut refused) = (0, 0);
        for _ in 0..400 {
            let unit = units[(next() % units.len() as u64) as usize];
            let dec = decimals[(next() % decimals.len() as u64) as usize];
            let before = (w.project_units(), w.dirty);
            if w.apply_units_text(unit, dec) {
                kept += 1;
                let now = w.project_units().unwrap();
                if let Ok(d) = dec.trim().parse::<u32>() {
                    assert_eq!(now.decimals, d, "{unit:?} {dec:?}");
                }
                if !unit.trim().is_empty() {
                    assert_eq!(now.unit.suffix(), unit.trim(), "{unit:?} {dec:?}");
                }
            } else {
                refused += 1;
                assert_eq!((w.project_units(), w.dirty), before, "{unit:?} {dec:?}");
            }
        }
        assert!(kept > 50 && refused > 50, "{kept} {refused}");
        // names: a name the server takes comes back with the project it was saved with, and one it
        // does not take writes nothing
        let mem = MemoryStore::new(TOKEN);
        let mut store = store_over(&mem, Lang::En);
        let letters = b"abcXYZ019 _-.";
        let (mut saved, mut turned_down) = (0usize, 0usize);
        for _ in 0..60 {
            let len = (next() % 14) as usize;
            let name: String = (0..len)
                .map(|_| char::from(letters[(next() % letters.len() as u64) as usize]))
                .collect();
            let before = mem.project_names().len();
            if w.server_save_with(&mut store, &name, "") {
                saved += 1;
                let mut other = fresh(Lang::En);
                let kept_as = w.server_name_for(&name).unwrap();
                assert!(
                    other.server_open_with(&mut store, &kept_as),
                    "{name:?} {:?}",
                    other.status
                );
                assert_eq!(other.part_list_text().unwrap(), w.part_list_text().unwrap());
            } else {
                turned_down += 1;
                assert_eq!(mem.project_names().len(), before, "{name:?}");
            }
        }
        assert!(saved > 20 && turned_down > 0, "{saved} {turned_down}");
    }

    const PLATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/plate.phoenixproj");

    fn station_over(mem: &MemoryStore, lang: Lang, machine: &str) -> Store {
        let mut link = sc::Settings::default();
        link.set("server_address", "memory:1").unwrap();
        link.set("server_token", TOKEN).unwrap();
        link.set("server_retries", "0").unwrap();
        link.set("server_machine", machine).unwrap();
        link.set("server_timeout_s", "5").unwrap();
        Store::over(sc::Client::new(link, Box::new(mem.clone())), lang, 1 << 22)
    }

    #[test]
    fn the_title_block_panel_says_what_the_drawings_carry_and_keeps_a_new_one_all_or_nothing() {
        use crate::export::Format;
        let mut w = fresh(Lang::En);
        assert!(w.open(&frame()), "{:?}", w.status);
        assert_eq!(
            w.title_block_panel_text(),
            "Title block: off\nOrganisation: \nTitle: (the name of the project)\nDrawing number: \nRevision: A\nAuthor: "
        );
        // the shipped settings start the revision at A
        assert_eq!(
            w.title_block_fields(),
            ["", "", "", "A", ""].map(str::to_string)
        );
        let plain = w.export_text(Format::DxfTop).unwrap();
        assert!(!plain.contains("ROTULO"));
        let fields = [
            " Electro Hobby 3D ".to_string(),
            "Frame".to_string(),
            "EH-001".to_string(),
            "B".to_string(),
            "Ana".to_string(),
        ];
        assert!(w.apply_title_block(true, &fields), "{:?}", w.status);
        assert_eq!(
            w.status,
            Status::Done(Msg::TitleBlockSaved, vec!["on".to_string()])
        );
        let text = w.title_block_panel_text();
        assert!(
            text.starts_with("Title block: on\nOrganisation: Electro Hobby 3D\nTitle: Frame\n"),
            "{text}"
        );
        assert_eq!(w.title_block_fields()[0], "Electro Hobby 3D");
        // the drawings carry it now
        let dxf = w.export_text(Format::DxfTop).unwrap();
        assert!(
            dxf.contains("ROTULO") && dxf.contains("1\nEH-001\n"),
            "{dxf}"
        );
        // a text that is too long, or on two lines, refuses all of them and leaves the block as it was
        let before = (w.title_block_panel_text(), w.settings.title_block.clone());
        for bad in ["x".repeat(81), "two\nlines".to_string()] {
            let mut other = fields.clone();
            other[3] = bad;
            other[0] = "Changed".to_string();
            assert!(!w.apply_title_block(false, &other));
            assert!(matches!(w.status, Status::Error(_)), "{:?}", w.status);
            assert_eq!(
                (w.title_block_panel_text(), w.settings.title_block.clone()),
                before
            );
        }
        // switched off, it keeps its texts and the drawings go back to having none
        assert!(w.apply_title_block(false, &fields));
        assert!(w.title_block_panel_text().starts_with("Title block: off\n"));
        assert!(!w.export_text(Format::DxfTop).unwrap().contains("ROTULO"));
        // the panel is listed, with its title, in the eight languages
        assert!(crate::panels::Panel::ALL.contains(&crate::panels::Panel::TitleBlock));
        for lang in Lang::ALL {
            let mut w = fresh(lang);
            assert!(!w.apply_title_block(
                true,
                &[
                    "x".repeat(81),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new()
                ]
            ));
            assert!(w.title_block_panel_text().contains(Msg::TbAuthor.tr(lang)));
            for m in [
                Msg::PanelTitleBlock,
                Msg::TitleBlockHead,
                Msg::TitleBlockOn,
                Msg::TitleBlockOff,
                Msg::TitleBlockEmptyTitle,
                Msg::TitleBlockSaved,
                Msg::TitleBlockApplyDo,
                Msg::TitleBlockUse,
                Msg::ServerCheckDo,
                Msg::ServerReportDo,
            ] {
                assert!(!m.tr(lang).is_empty());
            }
        }
    }

    #[test]
    fn the_station_of_the_server_checks_the_project_of_the_window_as_it_is_now() {
        let mem = MemoryStore::new(TOKEN);
        let mut w = fresh(Lang::En);
        assert!(w.open(&PathBuf::from(PLATE)), "{:?}", w.status);
        let mut store = station_over(&mem, Lang::En, "cad1");
        let told = w.server_station_with(&mut store, "check", "");
        assert!(
            told.starts_with("plate: pass (0 errors, 0 warnings)\n"),
            "{told}"
        );
        assert_eq!(
            w.status,
            Status::Done(
                Msg::ServerCheckHead,
                vec!["plate".into(), "pass".into(), "0".into(), "0".into()]
            )
        );
        let told = w.server_station_with(&mut store, "report", "Other name");
        assert!(told.starts_with("Other name: pass"), "{told}");
        assert!(told.contains("1 parts, 1 sketches, 1 features"), "{told}");
        // what the window has now is what is sent, with no save: a suppressed extrusion is not a feature
        assert!(w
            .station_project_text("plate")
            .unwrap()
            .contains("\"kind\":\"extrude\""));
        w.mech.steps.last_mut().unwrap().suppressed = true;
        let text = w.station_project_text("plate").unwrap();
        assert!(!text.contains("extrude"), "{text}");
        let told = w.server_station_with(&mut store, "report", "");
        assert!(told.contains("0 parts, 1 sketches, 0 features"), "{told}");
        assert!(!w.dirty || w.path.is_some());
    }

    #[test]
    fn the_station_that_is_not_there_is_told_in_the_language_of_the_window() {
        // no address: the sentence of the link, as the status and as the text
        for lang in Lang::ALL {
            let mut w = fresh(lang);
            assert!(w.open(&PathBuf::from(PLATE)));
            let told = w.server_station_now("check", "");
            assert_eq!(told, Msg::ServerNotSet.tr(lang));
            assert!(
                matches!(w.status, Status::Problem(Msg::ServerText, _)),
                "{:?}",
                w.status
            );
            // an address but no machine
            let mem = MemoryStore::new(TOKEN);
            let mut store = station_over(&mem, lang, "");
            let told = w.server_station_with(&mut store, "check", "");
            assert_eq!(told, Msg::ServerNoMachine.tr(lang));
        }
        // no name to give the project, and a station that fails
        let mem = MemoryStore::new(TOKEN);
        let mut w = fresh(Lang::Es);
        let mut store = station_over(&mem, Lang::Es, "cad1");
        let told = w.server_station_with(&mut store, "check", "");
        assert!(told.starts_with("El nombre") || !told.is_empty(), "{told}");
        assert!(matches!(w.status, Status::Problem(Msg::ServerText, _)));
        assert!(w.open(&PathBuf::from(PLATE)));
        let mut broken = station_over(&mem, Lang::Es, "broken");
        let told = w.server_station_with(&mut broken, "check", "");
        assert!(
            told.starts_with("La estación no terminó el trabajo check"),
            "{told}"
        );
        // a project the station finds wrong is a verdict, not a failure, and the status says it
        w.mech.sketches.clear();
        let mut ok = station_over(&mem, Lang::Es, "cad1");
        let told = w.server_station_with(&mut ok, "check", "");
        assert!(
            told.starts_with("plate: con fallos (1 errores, 0 avisos)\n"),
            "{told}"
        );
        assert!(
            told.contains("  error: 018bcfe5-6800-7008-8000-000000001008 apunta a algo"),
            "{told}"
        );
        assert!(matches!(w.status, Status::Done(Msg::ServerCheckHead, _)));
    }

    #[test]
    fn the_window_sends_the_features_and_the_title_block_its_settings_ask_for() {
        let station = |w: &mut Window, mem: &MemoryStore, name: &str| {
            let mut store = store_over(mem, Lang::En);
            assert!(w.server_save_with(&mut store, name, ""), "{:?}", w.status);
            mem.file(name, "project.json").unwrap()
        };
        let mem = MemoryStore::new(TOKEN);
        let mut w = fresh(Lang::En);
        assert!(
            w.open(&PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/examples/box.phoenixproj"
            ))),
            "{:?}",
            w.status
        );
        // the settings as shipped: the structure the station reads today
        let plain = station(&mut w, &mem, "plain");
        assert!(!plain.contains("titleblock") && !plain.contains("\"kind\":\"face_hole\""));
        // the features of the enclosure
        w.settings.contract.enclosure_features = true;
        w.settings.title_block.number = "W-1".into();
        let features = station(&mut w, &mem, "features");
        assert!(!features.contains("titleblock"));
        assert_eq!(features.matches("\"kind\":\"face_hole\"").count(), 2);
        assert_eq!(features, w.station_project_text("features").unwrap());
        // the title block of the window, as it is now
        w.settings.contract.title_block = true;
        let titled = station(&mut w, &mem, "titled");
        assert!(titled.contains("\"number\":\"W-1\"") && titled.contains("\"title\":\"titled\""));
        assert_eq!(titled, w.station_project_text("titled").unwrap());
        // a change of the title block in the window is in the next save: a new version of project.json
        w.settings.title_block.revision = "C".into();
        let again = station(&mut w, &mem, "titled");
        assert!(again.contains("\"revision\":\"C\"") && again != titled);
        assert_eq!(mem.versions("titled", "project.json"), 2);
        // the file of the program is the same whatever the contract carries
        assert_eq!(
            mem.file("plain", "project.phoenixproj"),
            mem.file("titled", "project.phoenixproj")
        );
    }
}
