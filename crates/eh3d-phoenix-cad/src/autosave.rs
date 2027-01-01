// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/autosave.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Recovery copies of work that is not saved.
//!
//! While a drawing has changes that are not saved, a copy of it is written every so often (the
//! setting `autosave.minutes`; 0 writes none). The drawing itself is never written: the copy goes
//! next to it (`box.phoenixproj.autosave`, `part.phoenixsketch.autosave`, and for the sketch being
//! edited inside a project `box.phoenixproj.sketch.autosave`), or, for a drawing that has no file
//! yet, into a folder of the settings of the user. A copy is written whole or not at all. When the
//! cad branch of a file of the suite is encrypted, its copy is a file of the suite with the work in
//! that branch, encrypted with the same password: never in clear. Work that came from an encrypted
//! branch stays so wherever the window takes it (another project, a new one, a save under a plain
//! name): where its copy cannot be encrypted, no copy is written.
//!
//! When a drawing is opened and has a copy newer than itself, the copy is offered. Saving or
//! discarding the work removes it. The window only asks and shows; what is decided is here, with
//! the time given by the caller.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::eh3dfile::{self, SaveSettings, BRANCH, PROJECT_ENTRY};
use crate::{store, CadError};

/// What the name of a copy ends in.
pub const SUFFIX: &str = ".autosave";

/// The folder, inside the settings folder of the user, of the copies of drawings without a file.
pub const FOLDER: &str = "recovery-phoenix-cad";

/// The largest copy that is read back.
pub const MAX_COPY_BYTES: u64 = 256 << 20;

/// The sketch being edited, as an entry of the branch `cad` of a copy of a file of the suite.
const SKETCH_ENTRY: &str = "recovery/sketch.phoenixsketch";

/// The two things of the window that can hold work that is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// The project (with its drawing sheet).
    Project,
    /// The sketch being edited.
    Sketch,
}

impl Slot {
    fn index(self) -> usize {
        match self {
            Slot::Project => 0,
            Slot::Sketch => 1,
        }
    }
}

/// Where the work of a slot comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// The project, with the file it has.
    Project(Option<PathBuf>),
    /// A sketch opened from or saved to a file of its own.
    SketchFile(PathBuf),
    /// A sketch without a file of its own, edited with the project of this file open.
    SketchIn(Option<PathBuf>),
}

impl Origin {
    /// The slot it belongs to.
    pub fn slot(&self) -> Slot {
        match self {
            Origin::Project(_) => Slot::Project,
            Origin::SketchFile(_) | Origin::SketchIn(_) => Slot::Sketch,
        }
    }

    /// The file of the drawing, when it has one.
    pub fn file(&self) -> Option<&Path> {
        match self {
            Origin::Project(file) | Origin::SketchIn(file) => file.as_deref(),
            Origin::SketchFile(file) => Some(file),
        }
    }

    fn entry(&self) -> &'static str {
        match self.slot() {
            Slot::Project => PROJECT_ENTRY,
            Slot::Sketch => SKETCH_ENTRY,
        }
    }

    /// The file of the suite whose encryption the copy has to keep.
    fn suite_file(&self) -> Option<&Path> {
        match self {
            Origin::SketchFile(_) => None,
            _ => self.file().filter(|f| eh3dfile::is_eh3d(f)),
        }
    }
}

/// A copy that is newer than its drawing (or has none) and waits for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// What the copy is of.
    pub origin: Origin,
    /// The copy.
    pub copy: PathBuf,
}

#[derive(Default)]
struct Held {
    origin: Option<Origin>,
    /// The copy that holds the work of this slot.
    owned: Option<PathBuf>,
    /// What was written into it.
    last: Option<Vec<u8>>,
    /// When the work became unsaved, or when the last copy was due.
    since: Option<Instant>,
    dirty: bool,
    /// A copy of the drawing that was just taken is still to be looked for.
    look: bool,
    now: bool,
    /// The work came from an encrypted branch: it is never written in clear.
    sealed: bool,
}

/// The recovery copies of one window.
pub struct Autosave {
    folder: Option<PathBuf>,
    tag: String,
    lock: Option<File>,
    held: [Held; 2],
    offers: Vec<Offer>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Whether `copy` is there and is newer than the drawing, or the drawing is gone.
fn newer(copy: &Path, drawing: &Path) -> bool {
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    match (time(copy), time(drawing)) {
        (Some(copy), Some(drawing)) => copy > drawing,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Holds the lock file of a window while it runs.
#[cfg(windows)]
fn hold(lock: &Path) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    // shared with nobody: another window cannot open it while this one lives
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(lock)
        .ok()
}

#[cfg(not(windows))]
fn hold(lock: &Path) -> Option<File> {
    File::create(lock).ok()
}

/// Whether the window that made a lock file is still running.
#[cfg(windows)]
fn in_use(lock: &Path, _process: Option<u32>) -> bool {
    lock.exists() && File::open(lock).is_err()
}

// where the system does not list its processes this way, every copy is taken as left behind
#[cfg(not(windows))]
fn in_use(lock: &Path, process: Option<u32>) -> bool {
    lock.exists() && process.is_some_and(|id| Path::new("/proc").join(id.to_string()).exists())
}

impl Autosave {
    /// Starts with the folder for drawings without a file, and offers what windows that are not
    /// running any more left in it.
    pub fn new(folder: Option<PathBuf>) -> Autosave {
        static WINDOWS: AtomicU32 = AtomicU32::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        let n = WINDOWS.fetch_add(1, Ordering::Relaxed);
        let mut out = Autosave {
            folder,
            tag: format!("unnamed-{}-{time}-{n}", std::process::id()),
            lock: None,
            held: Default::default(),
            offers: Vec::new(),
        };
        out.look_in_the_folder();
        out
    }

    fn look_in_the_folder(&mut self) {
        let Some(folder) = &self.folder else {
            return;
        };
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        let mut found: Vec<(SystemTime, Offer)> = Vec::new();
        for entry in entries.flatten() {
            let copy = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(SUFFIX) else {
                continue;
            };
            let Some((tag, kind)) = stem.split_once('.') else {
                continue;
            };
            let origin = match kind {
                "phoenixproj" => Origin::Project(None),
                "phoenixsketch" => Origin::SketchIn(None),
                _ => continue,
            };
            let process = tag.split('-').nth(1).and_then(|id| id.parse().ok());
            if in_use(&folder.join(format!("{tag}.lock")), process) {
                continue;
            }
            let time = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            found.push((time, Offer { origin, copy }));
        }
        found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        self.offers.extend(found.into_iter().map(|(_, o)| o));
    }

    /// Where the copy of a drawing goes; none for a drawing without a file when there is no folder.
    pub fn copy_path(&self, origin: &Origin) -> Option<PathBuf> {
        match origin {
            Origin::Project(Some(file)) | Origin::SketchFile(file) => {
                Some(with_suffix(file, SUFFIX))
            }
            Origin::SketchIn(Some(file)) => Some(with_suffix(file, &format!(".sketch{SUFFIX}"))),
            Origin::Project(None) => self.unnamed("phoenixproj"),
            Origin::SketchIn(None) => self.unnamed("phoenixsketch"),
        }
    }

    fn unnamed(&self, kind: &str) -> Option<PathBuf> {
        self.folder
            .as_ref()
            .map(|f| f.join(format!("{}.{kind}{SUFFIX}", self.tag)))
    }

    fn waits(&self, copy: &Path) -> bool {
        self.offers.iter().any(|o| o.copy == copy)
    }

    fn remove(&mut self, slot: Slot) {
        let held = &mut self.held[slot.index()];
        held.last = None;
        if let Some(copy) = held.owned.take() {
            let _ = fs::remove_file(copy);
        }
    }

    /// Whether the slot has a copy of its work.
    pub fn has_copy(&self, slot: Slot) -> bool {
        self.held[slot.index()].owned.is_some()
    }

    /// Makes the copy of a slot due at once (its work was handed to the other one).
    pub fn due_now(&mut self, slot: Slot) {
        self.held[slot.index()].now = true;
    }

    /// Says whether the work a slot holds came from an encrypted branch. The window knows that
    /// of its work; the file the work has now does not tell it.
    pub fn came_from_encrypted(&mut self, slot: Slot, sealed: bool) {
        self.held[slot.index()].sealed = sealed;
    }

    /// Takes note of what a slot holds now. Removes the copy of work that was saved or replaced,
    /// looks for the copy of a drawing that was just taken and answers whether a copy is due;
    /// `every` is none when no copies are to be written.
    pub fn observe(
        &mut self,
        origin: Origin,
        dirty: bool,
        every: Option<Duration>,
        now: Instant,
    ) -> bool {
        let slot = origin.slot();
        let i = slot.index();
        if self.held[i].origin.as_ref() != Some(&origin) {
            // a sketch that is not saved goes on being edited when another project is opened
            if self.held[i].origin.is_some()
                && (slot == Slot::Project || !dirty || matches!(origin, Origin::SketchFile(_)))
            {
                self.remove(slot);
            }
            let held = &mut self.held[i];
            held.origin = Some(origin.clone());
            held.since = None;
            held.last = None;
            // what was unsaved before was not saved here: nothing of this drawing is removed
            held.dirty = false;
            held.look = true;
            // what was offered for a drawing that is not on show any more is not offered
            self.offers.retain(|o| {
                o.origin.file().is_none() || o.origin.slot() != slot || o.origin == origin
            });
        }
        let was_dirty = std::mem::replace(&mut self.held[i].dirty, dirty);
        let look = self.held[i].look
            && (!dirty || slot == Slot::Project || matches!(origin, Origin::SketchFile(_)));
        if look {
            self.held[i].look = false;
            if let (Some(file), Some(copy)) = (origin.file(), self.copy_path(&origin)) {
                if newer(&copy, file)
                    && self.held[i].owned.as_ref() != Some(&copy)
                    && !self.waits(&copy)
                {
                    self.offers.insert(
                        0,
                        Offer {
                            origin: origin.clone(),
                            copy,
                        },
                    );
                }
            }
        }
        if !dirty {
            if was_dirty {
                // saved: a copy of an earlier run that was left next to the drawing goes too
                if let Some(copy) = self.copy_path(&origin).filter(|c| !self.waits(c)) {
                    let _ = fs::remove_file(copy);
                }
            }
            if !look {
                self.remove(slot);
            }
            let held = &mut self.held[i];
            held.since = None;
            held.now = false;
            return false;
        }
        let held = &mut self.held[i];
        let since = *held.since.get_or_insert(now);
        let due =
            every.is_some_and(|every| held.now || now.saturating_duration_since(since) >= every);
        if due {
            held.since = Some(now);
            held.now = false;
        }
        due
    }

    /// How long until the next copy is due, when some work is not saved.
    pub fn wait(&self, every: Option<Duration>, now: Instant) -> Option<Duration> {
        let every = every?;
        self.held
            .iter()
            .filter(|h| h.dirty)
            .filter_map(|h| h.since)
            .map(|since| every.saturating_sub(now.saturating_duration_since(since)))
            .min()
    }

    /// Writes the copy of the work of a slot: the bytes its file would have.
    pub fn write(&mut self, slot: Slot, bytes: &[u8]) -> Result<(), CadError> {
        let i = slot.index();
        let Some(origin) = self.held[i].origin.clone() else {
            return Ok(());
        };
        let Some(copy) = self.copy_path(&origin) else {
            return Ok(());
        };
        // a copy that waits for an answer is not written over
        if self.waits(&copy) {
            return Ok(());
        }
        let held = &self.held[i];
        // the same work again is not written, unless the drawing was saved since
        if held.owned.as_ref() == Some(&copy)
            && held.last.as_deref() == Some(bytes)
            && copy.is_file()
            && origin.file().is_none_or(|file| newer(&copy, file))
        {
            return Ok(());
        }
        if origin.file().is_none() {
            self.take_folder()?;
        }
        write_copy(&origin, &copy, bytes, self.held[i].sealed)?;
        if self.held[i].owned.as_ref() != Some(&copy) {
            self.remove(slot);
        }
        self.held[i].owned = Some(copy);
        self.held[i].last = Some(bytes.to_vec());
        Ok(())
    }

    fn take_folder(&mut self) -> Result<(), CadError> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        fs::create_dir_all(folder)
            .map_err(|e| CadError::Io(format!("{}: {e}", folder.display())))?;
        if self.lock.is_none() {
            self.lock = hold(&folder.join(format!("{}.lock", self.tag)));
        }
        Ok(())
    }

    /// The copy that is to be asked about now.
    pub fn offer(&self) -> Option<&Offer> {
        self.offers.iter().find(|o| {
            // a drawing of the folder does not take the place of work that is not saved
            o.origin.file().is_some() || !self.held[o.origin.slot().index()].dirty
        })
    }

    /// The work of an offered copy is in the window now: the copy is the one of its slot, kept
    /// until that work is saved or discarded.
    pub fn adopt(&mut self, offer: &Offer) {
        self.offers.retain(|o| o.copy != offer.copy);
        let slot = offer.origin.slot();
        if self.held[slot.index()].owned.as_ref() != Some(&offer.copy) {
            self.remove(slot);
        }
        let held = &mut self.held[slot.index()];
        held.origin = Some(offer.origin.clone());
        held.owned = Some(offer.copy.clone());
        held.last = None;
        held.since = None;
        held.dirty = true;
        held.look = false;
    }

    /// The person does not want the copy: it is removed.
    pub fn delete(&mut self, offer: &Offer) {
        self.offers.retain(|o| o.copy != offer.copy);
        let _ = fs::remove_file(&offer.copy);
    }

    /// A copy that cannot be read is renamed, so that it is kept and nothing writes over it.
    pub fn set_aside(&mut self, offer: &Offer) -> PathBuf {
        self.offers.retain(|o| o.copy != offer.copy);
        let aside = with_suffix(&offer.copy, ".unreadable");
        match fs::rename(&offer.copy, &aside) {
            Ok(()) => aside,
            Err(_) => offer.copy.clone(),
        }
    }

    /// The work of a slot was discarded: its copy is removed.
    pub fn discard(&mut self, slot: Slot) {
        self.remove(slot);
        let held = &mut self.held[slot.index()];
        held.since = None;
        held.dirty = false;
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        // the copies stay (only saving or discarding removes them); the lock goes
        if self.lock.take().is_some() {
            if let Some(folder) = &self.folder {
                let _ = fs::remove_file(folder.join(format!("{}.lock", self.tag)));
            }
        }
    }
}

/// Whether the cad branch of the file of the suite is encrypted, so that its copy has to be. Any
/// doubt is an error, so that nothing is written in clear.
fn sealed(file: &Path) -> Result<bool, CadError> {
    if file.exists() {
        Ok(eh3dfile::encrypted_branches(file)?
            .iter()
            .any(|id| id == BRANCH))
    } else if eh3dfile::is_unlocked(file, BRANCH) {
        Err(CadError::SuiteBranch(format!(
            "{} was encrypted and is not there any more: no copy is written in clear",
            file.display()
        )))
    } else {
        Ok(false)
    }
}

/// Whether what was read from `file` came from an encrypted branch. Any doubt counts as yes.
pub(crate) fn read_from_encrypted(file: &Path) -> bool {
    eh3dfile::is_eh3d(file) && sealed(file).unwrap_or(true)
}

/// Writes a copy whole or not at all. Work that `came_encrypted` is written encrypted or not at
/// all.
fn write_copy(
    origin: &Origin,
    copy: &Path,
    bytes: &[u8],
    came_encrypted: bool,
) -> Result<(), CadError> {
    let file = match origin.suite_file() {
        Some(file) if sealed(file)? => file,
        _ if came_encrypted => {
            return Err(CadError::SuiteBranch(
                "the work came from an encrypted branch: no copy is written in clear".to_owned(),
            ))
        }
        _ => return store::save_atomic(copy, bytes, 0),
    };
    // the whole file is copied, its encrypted branches as they are, and the work goes into the
    // cad branch of that copy, which is written encrypted again
    let making = with_suffix(copy, ".new");
    let _ = fs::remove_file(&making);
    let made = eh3dfile::copy_project(file, &making).and_then(|()| {
        let changes = BTreeMap::from([(origin.entry().to_owned(), Some(bytes.to_vec()))]);
        eh3dfile::write_branch(&making, BRANCH, changes, None, &SaveSettings::default())
    });
    eh3dfile::forget_file(&making);
    let placed = made.and_then(|()| {
        fs::rename(&making, copy).map_err(|e| CadError::Io(format!("{}: {e}", copy.display())))
    });
    if placed.is_err() {
        let _ = fs::remove_file(&making);
    }
    placed
}

/// The work that a copy holds: the bytes the file of the drawing would have. The copy of an
/// encrypted file is read with the password the session has for that file.
pub fn read_copy(offer: &Offer) -> Result<Vec<u8>, CadError> {
    let bytes = store::load_limited(&offer.copy, MAX_COPY_BYTES)?;
    let Some(file) = offer
        .origin
        .suite_file()
        .filter(|_| bytes.starts_with(b"PK"))
    else {
        return Ok(bytes);
    };
    eh3dfile::carry_passwords(file, &offer.copy);
    let read = eh3dfile::open_project(&offer.copy).and_then(|mut project| {
        eh3dfile::read_file(&mut project, BRANCH, offer.origin.entry(), MAX_COPY_BYTES)
    });
    eh3dfile::forget_file(&offer.copy);
    read?.ok_or_else(|| CadError::SuiteFile("the copy holds no work".to_owned()))
}

#[cfg(test)]
mod tests;
