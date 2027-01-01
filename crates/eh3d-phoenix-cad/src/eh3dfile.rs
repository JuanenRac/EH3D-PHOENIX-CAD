// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/eh3dfile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The branch `cad/` of a `.eh3d` project file of the suite, over the shared crate
//! `eh3d-project` (the format is described in the shared repository, `docs/FORMAT_EH3D.md`).
//!
//! This program writes only its own branches: `cad/` (the project file of this program, the
//! snapshot of the board it was derived from, the files it hands to other programs and the
//! originals of imports) and `docs/cad/` (documents about the box), besides the metadata of the
//! shared branch `common/`. Every other branch is read and kept byte for byte. Saving a branch
//! keeps the files of it that were not written again. A project, a branch or a file that cannot
//! be used is refused with `PHOENIX-CAD-064` (the file) or `PHOENIX-CAD-065` (the branch).
//! Nothing here reads the clock: times are given by the caller.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use eh3d_container::{to_canonical_file_bytes, AtomicOptions, ContainerError, PkgCode};
use eh3d_project::appbranch::{self, Conversion};
use eh3d_project::meta::{
    ConversionReport, Counted, DocIndex, DocKind, Document as DocEntry, LocalText, Metadata,
    DOC_INDEX_FILE, META_FILE, REPORT_FILE,
};
use eh3d_project::suiteview;
use eh3d_project::{
    BranchUpdate, Checks, Dependency, Ed25519Keyring, Finding, NewProject, OpenOptions, Password,
    Project, SaveOptions, Seal, SignatureStatus, Verifier, Writer,
};
use zeroize::Zeroizing;

use crate::{store, CadError};

/// The branch of this program.
pub const BRANCH: &str = "cad";

/// The branch of the documents of this program.
pub const DOCS_BRANCH: &str = "docs/cad";

/// The branch of the project as a whole.
pub const COMMON_BRANCH: &str = "common";

/// The name this program writes in the records of its branches.
pub const APP: &str = "cad";

/// The format of the branch `cad` that this program writes, as `major.minor`.
pub const FORMAT: &str = "1.0";

/// The project file of this program inside the branch `cad`.
pub const PROJECT_ENTRY: &str = "project.phoenixproj";

/// The extension of a project file of the suite.
pub const EXTENSION: &str = "eh3d";

/// The largest file of a branch that is read to be written back, in bytes.
const MAX_CARRIED: u64 = 1 << 30;

/// Whether a path names a project file of the suite (by its extension, in any letter case).
pub fn is_eh3d(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

pub(crate) fn suite(error: ContainerError) -> CadError {
    match error {
        ContainerError::Rejected(v) => {
            CadError::SuiteFile(format!("{} {}", v.code.code(), v.detail))
        }
        ContainerError::Io(e) => CadError::Io(format!("the project file of the suite: {e}")),
    }
}

fn branch_error(code: PkgCode, why: &str) -> CadError {
    CadError::SuiteBranch(format!("{} {why}", code.code()))
}

/// A password of an encrypted branch that the person typed for a file that is open. It lives in memory only: it is wiped when
/// it is forgotten, never written anywhere and never put in a message.
struct Unlocked {
    file: PathBuf,
    branch: String,
    text: Zeroizing<String>,
}

static UNLOCKED: Mutex<Vec<Unlocked>> = Mutex::new(Vec::new());

fn unlocked() -> MutexGuard<'static, Vec<Unlocked>> {
    UNLOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The full name of a file, also of one that was removed since, as long as its folder is there.
fn file_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        let folder = match path.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        match (std::fs::canonicalize(folder), path.file_name()) {
            (Ok(folder), Some(name)) => folder.join(name),
            _ => path.to_path_buf(),
        }
    })
}

/// The password the person gave for a branch of a file, when they did.
fn remembered(file: &Path, branch: &str) -> Option<Password> {
    let key = file_key(file);
    unlocked()
        .iter()
        .find(|u| u.file == key && u.branch == branch)
        .map(|u| Password::new(u.text.as_str().to_owned()))
}

/// The branches of this program (`cad`, `docs/cad`) that a file holds encrypted.
pub fn encrypted_branches(path: &Path) -> Result<Vec<String>, CadError> {
    let project = open_project(path)?;
    let mut found = Vec::new();
    for id in [BRANCH, DOCS_BRANCH] {
        if project.branch(id).is_some_and(|b| b.is_encrypted()) {
            found.push(id.to_owned());
        }
    }
    Ok(found)
}

/// The encrypted branches of this program in a file that have no password yet in this session.
pub fn locked_branches(path: &Path) -> Result<Vec<String>, CadError> {
    let mut found = encrypted_branches(path)?;
    found.retain(|id| remembered(path, id).is_none());
    Ok(found)
}

/// Opens the encrypted branch `branch` of a file with the password `text` and keeps the password in memory (and only there) until it is forgotten, so
/// that the branch can be read and written back encrypted again. A password that does not open it is refused and nothing is kept.
pub fn unlock(path: &Path, branch: &str, text: String) -> Result<(), CadError> {
    let text = Zeroizing::new(text);
    if branch != BRANCH && branch != DOCS_BRANCH {
        return Err(branch_error(
            PkgCode::BranchRef,
            &format!("{branch} is not a branch of this program"),
        ));
    }
    let mut project = open_project(path)?;
    let password = Password::new(text.as_str().to_owned());
    let wrong = || {
        branch_error(
            PkgCode::EncryptedBranch,
            &format!("the password does not open the branch {branch}"),
        )
    };
    // a branch with a password check refuses a wrong password here, also when it has no file
    let key = project.branch_key(branch, &password).map_err(|e| match e {
        ContainerError::Rejected(v) if v.code == PkgCode::EncryptedBranch => wrong(),
        other => suite(other),
    })?;
    // a branch written without the check: a wrong password shows when a file is opened
    let first = project.branch(branch).and_then(|b| {
        b.files
            .keys()
            .find(|name| name.as_str() != "branch.json")
            .cloned()
    });
    if let Some(name) = first {
        if project.read_entry_decrypted(&key, &name).is_err() {
            return Err(wrong());
        }
    }
    let file = file_key(path);
    let mut all = unlocked();
    all.retain(|u| !(u.file == file && u.branch == branch));
    all.push(Unlocked {
        file,
        branch: branch.to_owned(),
        text,
    });
    Ok(())
}

/// Forgets (and wipes) the passwords of this session that belong to a file.
pub fn forget_file(path: &Path) {
    let file = file_key(path);
    unlocked().retain(|u| u.file != file);
}

/// Forgets (and wipes) every password of this session.
pub fn forget_all() {
    unlocked().clear();
}

/// Whether two paths are the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    file_key(a) == file_key(b)
}

/// Whether this session holds a password for a branch of a file.
pub fn is_unlocked(path: &Path, branch: &str) -> bool {
    remembered(path, branch).is_some()
}

/// How a branch is written.
#[derive(Debug, Clone, Default)]
pub struct SaveSettings {
    /// The time of this write, as the caller writes it; `None` keeps the one of the file.
    pub modified: Option<String>,
    /// When given, a line with this time is added to the audit log.
    pub audit_at: Option<String>,
    /// Keep the file that is replaced as `<name>.bak`.
    pub keep_backup: bool,
    /// Seals the branch read-only with this write.
    pub seal: Option<Seal>,
}

impl SaveSettings {
    fn atomic(&self) -> AtomicOptions {
        AtomicOptions {
            keep_backup: self.keep_backup,
            ..AtomicOptions::default()
        }
    }

    fn options(&self) -> SaveOptions<'static> {
        SaveOptions {
            modified: self.modified.clone(),
            audit_at: self.audit_at.clone(),
            atomic: self.atomic(),
            signer: None,
        }
    }
}

/// Opens a project file of the suite, with every entry checked against its integrity record.
pub fn open_project(path: &Path) -> Result<Project, CadError> {
    Project::open(path, &OpenOptions::default()).map_err(suite)
}

/// The `major.minor` of a text, when it is one.
fn major_minor(text: &str) -> Option<(u64, u64)> {
    let (major, minor) = text.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Refuses a branch that this version cannot read or write back: encrypted, or (for the branches
/// of this program) of a newer format.
fn usable(project: &Project, id: &str) -> Result<(), CadError> {
    let Some(branch) = project.branch(id) else {
        return Ok(());
    };
    if branch.is_encrypted() && remembered(project.path(), id).is_none() {
        return Err(branch_error(
            PkgCode::EncryptedBranch,
            &format!("the branch {id} is encrypted"),
        ));
    }
    if id != BRANCH && id != DOCS_BRANCH {
        return Ok(());
    }
    let Some(record) = &branch.record else {
        return Err(branch_error(
            PkgCode::BranchRecord,
            &format!("the branch {id} has no record that can be read"),
        ));
    };
    match major_minor(&record.format) {
        Some((1, 0)) => Ok(()),
        _ => Err(branch_error(
            PkgCode::BranchVersion,
            &format!(
                "the branch {id} has the format {}, newer than {FORMAT}",
                record.format
            ),
        )),
    }
}

/// The bytes of one file of any branch, which every program may read, or `None` when the branch
/// or the file is not there. A file larger than `max_bytes` is refused.
pub fn read_file(
    project: &mut Project,
    branch: &str,
    entry: &str,
    max_bytes: u64,
) -> Result<Option<Vec<u8>>, CadError> {
    let Some(size) = project
        .branch(branch)
        .and_then(|b| b.files.get(entry))
        .map(|f| f.size)
    else {
        return Ok(None);
    };
    if size > max_bytes {
        return Err(CadError::Io(format!(
            "{branch}/{entry} has {size} bytes, more than the {max_bytes} allowed"
        )));
    }
    if project.branch(branch).is_some_and(|b| b.is_encrypted()) {
        if let Some(password) = remembered(project.path(), branch) {
            let key = project.branch_key(branch, &password).map_err(suite)?;
            return project
                .read_entry_decrypted(&key, entry)
                .map(Some)
                .map_err(suite);
        }
    }
    project.read_entry(branch, entry).map(Some).map_err(suite)
}

/// The project file of this program that a project of the suite holds.
pub fn read_cad_project(path: &Path, max_bytes: u64) -> Result<Vec<u8>, CadError> {
    let mut project = open_project(path)?;
    usable(&project, BRANCH)?;
    read_file(&mut project, BRANCH, PROJECT_ENTRY, max_bytes)?.ok_or_else(|| {
        branch_error(
            PkgCode::BranchRef,
            "the file has no project in the branch cad (save one with eh3d-save)",
        )
    })
}

/// The bytes of a project: of the branch `cad` of a `.eh3d` file, or of the file itself.
pub fn load_project_bytes(path: &Path, max_bytes: u64) -> Result<Vec<u8>, CadError> {
    if is_eh3d(path) {
        read_cad_project(path, max_bytes)
    } else {
        store::load_limited(path, max_bytes)
    }
}

/// Every file of a branch but its record, with its bytes. A branch that is not there is empty.
pub fn branch_files(
    project: &mut Project,
    id: &str,
) -> Result<BTreeMap<String, Vec<u8>>, CadError> {
    usable(project, id)?;
    if project.branch(id).is_some_and(|b| b.is_encrypted()) {
        if let Some(password) = remembered(project.path(), id) {
            let key = project.branch_key(id, &password).map_err(suite)?;
            return project.read_branch_decrypted(&key).map_err(suite);
        }
    }
    let names: Vec<String> = match project.branch(id) {
        Some(branch) => branch
            .files
            .keys()
            .filter(|n| n.as_str() != "branch.json")
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    let mut out = BTreeMap::new();
    for name in names {
        if let Some(bytes) = read_file(project, id, &name, MAX_CARRIED)? {
            out.insert(name, bytes);
        }
    }
    Ok(out)
}

/// Writes changes into a branch of this program (or the shared one): `Some` writes a file, `None`
/// takes it away, and every file that is not named stays. `depends` replaces the references of
/// the branch; `None` keeps the ones it has. The project file must exist.
pub fn write_branch(
    path: &Path,
    id: &str,
    changes: BTreeMap<String, Option<Vec<u8>>>,
    depends: Option<Vec<Dependency>>,
    settings: &SaveSettings,
) -> Result<(), CadError> {
    let mut project = open_project(path)?;
    let mut entries = branch_files(&mut project, id)?;
    for (name, change) in changes {
        match change {
            Some(bytes) => {
                entries.insert(name, bytes);
            }
            None => {
                entries.remove(&name);
            }
        }
    }
    let old = project.branch(id).and_then(|b| b.record.clone());
    // a branch that was encrypted is written encrypted again, under the same label of the key and the password of this session
    let sealed_with = old
        .as_ref()
        .and_then(|r| r.encryption.as_ref())
        .map(|e| e.key_id.clone());
    let format = old
        .as_ref()
        .map_or_else(|| FORMAT.to_owned(), |r| r.format.clone());
    let mut update = BranchUpdate::new(id, &format, env!("CARGO_PKG_VERSION"));
    update.entries = entries;
    update.depends = depends.unwrap_or_else(|| {
        old.as_ref()
            .map_or_else(Vec::new, |record| record.depends.clone())
    });
    update.seal = settings.seal.clone();
    update.extra = old.map_or_else(BTreeMap::new, |record| record.extra);
    if let Some(key_id) = sealed_with {
        let password = remembered(path, id).ok_or_else(|| {
            branch_error(
                PkgCode::EncryptedBranch,
                &format!("the branch {id} is encrypted and its password was not given"),
            )
        })?;
        update = update.encrypted(&password, &key_id).map_err(suite)?;
    }
    project
        .save_branch(&Writer::for_app(APP), update, &settings.options())
        .map_err(suite)?;
    Ok(())
}

/// Makes the project file of the suite when it does not exist. Its identifier is a new UUID of
/// version 7 and its name comes from the file name.
pub fn ensure_project(path: &Path, settings: &SaveSettings) -> Result<(), CadError> {
    if path.exists() {
        return Ok(());
    }
    let name = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let new = NewProject {
        id: appbranch::new_project_id().map_err(|e| CadError::Io(e.to_string()))?,
        name: if name.trim().is_empty() {
            "project".to_owned()
        } else {
            name
        },
        units: "millimetres".to_owned(),
        created: settings.modified.clone(),
    };
    Project::create(path, new, &OpenOptions::default(), &settings.atomic()).map_err(suite)?;
    Ok(())
}

/// Whether the branch `cad` of a project file of the suite holds a project of this program. A
/// project of another program only (just a board, say) answers no.
pub fn has_project(path: &Path) -> Result<bool, CadError> {
    let project = open_project(path)?;
    Ok(project
        .branch(BRANCH)
        .is_some_and(|b| b.files.contains_key(PROJECT_ENTRY)))
}

/// Copies a project file of the suite under another name, with every branch as it is, so that
/// saving under a new name loses nothing. The source is checked first and a file that exists is
/// never written over.
pub fn copy_project(from: &Path, to: &Path) -> Result<(), CadError> {
    if to.exists() {
        return Err(CadError::ExportExists(to.display().to_string()));
    }
    open_project(from)?;
    let bytes = store::load_limited(from, MAX_CARRIED)?;
    store::save_atomic(to, &bytes, 0)?;
    // the passwords the person gave for the branches go along with them, in memory
    carry_passwords(from, to);
    Ok(())
}

/// Gives a copy of a file the passwords of this session that belong to the file it was made from
/// (in memory only).
pub(crate) fn carry_passwords(from: &Path, to: &Path) {
    let (source, target) = (file_key(from), file_key(to));
    let mut all = unlocked();
    let carried: Vec<Unlocked> = all
        .iter()
        .filter(|u| u.file == source)
        .map(|u| Unlocked {
            file: target.clone(),
            branch: u.branch.clone(),
            text: u.text.clone(),
        })
        .collect();
    all.retain(|u| u.file != target);
    all.extend(carried);
}

/// The report of the original that the branch `cad` keeps, when there is one.
pub fn origin_report(path: &Path) -> Result<Option<ConversionReport>, CadError> {
    let mut project = open_project(path)?;
    usable(&project, BRANCH)?;
    read_file(&mut project, BRANCH, REPORT_FILE, 1 << 24)?
        .map(|bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|e| CadError::SuiteFile(format!("{REPORT_FILE}: {e}")))
        })
        .transpose()
}

/// The original of the last import that the branch `cad` keeps, with its name, to look at it.
/// `None` when the branch keeps none; one larger than `max_bytes` is refused.
pub fn kept_original(path: &Path, max_bytes: u64) -> Result<Option<(String, Vec<u8>)>, CadError> {
    let Some(entry) = origin_report(path)?.and_then(|report| report.original) else {
        return Ok(None);
    };
    let mut project = open_project(path)?;
    let name = entry.rsplit('/').next().unwrap_or(&entry).to_owned();
    Ok(read_file(&mut project, BRANCH, &entry, max_bytes)?.map(|bytes| (name, bytes)))
}

/// Saves the project file of this program in the branch `cad`, making the file of the suite when
/// it is not there. The other branches keep their bytes, and so do the other files of `cad`.
pub fn save_cad_project(
    path: &Path,
    document: &[u8],
    settings: &SaveSettings,
) -> Result<(), CadError> {
    ensure_project(path, settings)?;
    let changes = BTreeMap::from([(PROJECT_ENTRY.to_owned(), Some(document.to_vec()))]);
    write_branch(path, BRANCH, changes, None, settings)
}

/// One branch of a project, as `eh3d-info` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchLine {
    /// The name of the branch.
    pub id: String,
    /// The program that wrote it.
    pub app: String,
    /// The format of the branch.
    pub format: String,
    /// How many files it holds, without its record.
    pub files: usize,
    /// How many bytes they are.
    pub bytes: u64,
    /// Whether it is sealed read-only.
    pub sealed: bool,
    /// Whether it is encrypted.
    pub encrypted: bool,
    /// What is known about its signature: without a public key a signature is only seen
    /// ([`SignatureStatus::Unchecked`]).
    pub signature: SignatureStatus,
    /// The branches it was derived from that have changed since.
    pub stale: Vec<String>,
}

/// What a project of the suite holds.
#[derive(Debug, Clone)]
pub struct Summary {
    /// The name of the project.
    pub name: String,
    /// The branches, by name.
    pub branches: Vec<BranchLine>,
    /// What the checks of the format found (errors and warnings).
    pub findings: Vec<Finding>,
    /// What is known about the signature of the project record, which holds every branch.
    pub project_signature: SignatureStatus,
}

impl Summary {
    /// True when a signature that was checked is wrong.
    pub fn any_wrong_signature(&self) -> bool {
        std::iter::once(&self.project_signature)
            .chain(self.branches.iter().map(|b| &b.signature))
            .any(|s| *s == SignatureStatus::Invalid)
    }
}

/// The public keys of the files named, and why each file that could not be used was not. Only
/// public key files are taken: a secret key given here is refused.
pub fn keyring(paths: &[String]) -> (Ed25519Keyring, Vec<String>) {
    let mut ring = Ed25519Keyring::new();
    let mut problems = Vec::new();
    for path in paths {
        if let Err(e) = ring.read_file(Path::new(path)) {
            problems.push(format!("{path}: {e}"));
        }
    }
    (ring, problems)
}

/// Lists the branches of a project and checks it.
pub fn summary(path: &Path) -> Result<Summary, CadError> {
    summary_with(path, None)
}

/// [`summary`], with the signatures judged by the public keys given. With no key (or `None`) a
/// signature is only seen, not checked.
pub fn summary_with(path: &Path, keys: Option<&Ed25519Keyring>) -> Result<Summary, CadError> {
    let mut project = open_project(path)?;
    let signatures = project.signatures(keys.filter(|k| !k.is_empty()).map(|k| k as &dyn Verifier));
    // what each branch is and its state, as every program of the suite sees them; this program
    // adds the sizes and the verdicts on the signatures
    let view = suiteview::view(path, BRANCH).map_err(CadError::SuiteFile)?;
    let branches = view
        .branches
        .into_iter()
        .map(|state| {
            let files: Vec<u64> = project
                .branch(&state.id)
                .map(|b| {
                    b.files
                        .iter()
                        .filter(|(n, _)| n.as_str() != "branch.json")
                        .map(|(_, f)| f.size)
                        .collect()
                })
                .unwrap_or_default();
            BranchLine {
                files: files.len(),
                bytes: files.iter().sum(),
                signature: signatures
                    .branches
                    .get(&state.id)
                    .cloned()
                    .unwrap_or(SignatureStatus::Unsigned),
                id: state.id,
                app: state.app,
                format: state.format,
                sealed: state.sealed,
                encrypted: state.encrypted,
                stale: state.stale,
            }
        })
        .collect();
    let name = project.record().name.clone();
    let findings = project.diagnose(&Checks::default());
    Ok(Summary {
        name,
        branches,
        findings,
        project_signature: signatures.project,
    })
}

/// The code of the language of a text of the project (`pt` is written `pt-PT`).
pub fn language_key(code: &str) -> &str {
    if code == "pt" {
        "pt-PT"
    } else {
        code
    }
}

fn record_bytes<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, CadError> {
    to_canonical_file_bytes(value).map_err(|e| CadError::SuiteFile(e.to_string()))
}

/// The metadata of a project of the suite (empty when it has none).
pub fn read_metadata(path: &Path) -> Result<Metadata, CadError> {
    let mut project = open_project(path)?;
    metadata_of(&mut project)
}

fn metadata_of(project: &mut Project) -> Result<Metadata, CadError> {
    match read_file(project, COMMON_BRANCH, META_FILE, 1 << 24)? {
        Some(bytes) => serde_json::from_slice::<Metadata>(&bytes)
            .map_err(|e| CadError::SuiteFile(format!("{META_FILE}: {e}"))),
        None => Ok(Metadata {
            schema: 1,
            ..Metadata::default()
        }),
    }
}

/// Sets the title and the description of the project in one language, keeping the other
/// languages and the other metadata. An empty text takes that language away. A text needs its
/// English version, so a project without one is given English first.
pub fn set_metadata(
    path: &Path,
    language: &str,
    title: Option<&str>,
    description: Option<&str>,
    settings: &SaveSettings,
) -> Result<Metadata, CadError> {
    let mut project = open_project(path)?;
    let mut metadata = metadata_of(&mut project)?;
    let key = language_key(language).to_owned();
    for (text, into) in [
        (title, &mut metadata.title),
        (description, &mut metadata.description),
    ] {
        match text {
            Some("") => {
                into.remove(&key);
            }
            Some(text) => {
                into.insert(key.clone(), text.to_owned());
            }
            None => {}
        }
    }
    metadata.validate().map_err(CadError::SuiteFile)?;
    let changes = BTreeMap::from([(META_FILE.to_owned(), Some(record_bytes(&metadata)?))]);
    write_branch(path, COMMON_BRANCH, changes, None, settings)?;
    Ok(metadata)
}

/// A document about the box to keep in `docs/cad`.
#[derive(Debug, Clone)]
pub struct DocFile {
    /// The name inside the branch; its extension says the kind.
    pub name: String,
    /// The title in the languages of the project.
    pub title: LocalText,
    /// The content.
    pub bytes: Vec<u8>,
}

/// Writes documents into `docs/cad` and their index. A document of the same name is replaced and
/// the others stay listed.
pub fn write_documents(
    path: &Path,
    documents: &[DocFile],
    settings: &SaveSettings,
) -> Result<(), CadError> {
    let mut project = open_project(path)?;
    usable(&project, DOCS_BRANCH)?;
    let mut index = match read_file(&mut project, DOCS_BRANCH, DOC_INDEX_FILE, 1 << 24)? {
        Some(bytes) => serde_json::from_slice::<DocIndex>(&bytes)
            .map_err(|e| CadError::SuiteFile(format!("{DOC_INDEX_FILE}: {e}")))?,
        None => DocIndex {
            schema: 1,
            ..DocIndex::default()
        },
    };
    let mut changes: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
    for document in documents {
        let kind = DocKind::of_name(&document.name).ok_or_else(|| {
            CadError::SuiteFile(format!("{}: not a kind of document", document.name))
        })?;
        index.documents.retain(|d| d.path != document.name);
        index.documents.push(DocEntry {
            path: document.name.clone(),
            kind,
            title: document.title.clone(),
            lang: None,
            translation_of: None,
            extra: BTreeMap::new(),
        });
        changes.insert(document.name.clone(), Some(document.bytes.clone()));
    }
    index.documents.sort_by(|a, b| a.path.cmp(&b.path));
    changes.insert(DOC_INDEX_FILE.to_owned(), Some(record_bytes(&index)?));
    write_branch(path, DOCS_BRANCH, changes, None, settings)
}

/// What an import read and did not read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportCount {
    /// What was read, with how many.
    pub read: Vec<(String, u64)>,
    /// What was left out, with how many.
    pub not_read: Vec<(String, u64)>,
}

fn counted(list: &[(String, u64)], reason: Option<&str>) -> Vec<Counted> {
    list.iter()
        .map(|(item, count)| {
            let count = usize::try_from(*count).unwrap_or(usize::MAX);
            appbranch::counted(item, count, reason)
        })
        .collect()
}

/// Keeps the original file of another program in `cad/origin/` with the report of what was read
/// of it. The branch holds one original: an older one is taken away.
pub fn keep_origin(
    path: &Path,
    format: &str,
    file_name: &str,
    bytes: &[u8],
    count: &ImportCount,
    settings: &SaveSettings,
) -> Result<ConversionReport, CadError> {
    ensure_project(path, settings)?;
    let mut project = open_project(path)?;
    usable(&project, BRANCH)?;
    let mut changes: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
    if let Some(old) = read_file(&mut project, BRANCH, REPORT_FILE, 1 << 24)? {
        if let Some(original) = serde_json::from_slice::<ConversionReport>(&old)
            .ok()
            .and_then(|r| r.original)
        {
            changes.insert(original, None);
        }
    }
    let original = format!("origin/{file_name}");
    let report = appbranch::conversion_report(
        "eh3d-phoenix-cad",
        env!("CARGO_PKG_VERSION"),
        format,
        file_name,
        bytes,
        Conversion {
            read: counted(&count.read, None),
            not_read: counted(&count.not_read, Some("not understood by this program")),
            export_losses: Vec::new(),
        },
    );
    changes.insert(original, Some(bytes.to_vec()));
    changes.insert(REPORT_FILE.to_owned(), Some(record_bytes(&report)?));
    write_branch(path, BRANCH, changes, None, settings)?;
    Ok(report)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    pub(crate) struct Scratch(pub(crate) PathBuf);

    impl Scratch {
        pub(crate) fn new(tag: &str) -> Scratch {
            static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "phoenix-cad-suite-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        pub(crate) fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A small generator with a fixed seed.
    pub(crate) struct Seeded(pub(crate) u64);

    impl Seeded {
        pub(crate) fn below(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n.max(1)
        }

        pub(crate) fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.below(256) as u8).collect()
        }
    }

    /// Writes a branch of another program, as that program would.
    pub(crate) fn other_branch(path: &Path, id: &str, name: &str, bytes: &[u8]) {
        ensure_project(path, &SaveSettings::default()).unwrap();
        let project = open_project(path).unwrap();
        let update = BranchUpdate::new(id, "1.0", "0.1.0").with_entry(name, bytes);
        project
            .save_branch(&Writer::for_app(id), update, &SaveOptions::default())
            .unwrap();
    }

    fn snapshot(path: &Path, id: &str) -> BTreeMap<String, Vec<u8>> {
        let mut project = open_project(path).unwrap();
        branch_files(&mut project, id).unwrap()
    }

    #[test]
    fn the_extension_is_seen_in_any_letter_case() {
        assert!(is_eh3d(Path::new("a.eh3d")));
        assert!(is_eh3d(Path::new("dir/a.EH3D")));
        assert!(!is_eh3d(Path::new("a.phoenixproj")));
        assert!(!is_eh3d(Path::new("eh3d")));
        assert_eq!(language_key("pt"), "pt-PT");
        assert_eq!(language_key("es"), "es");
    }

    #[test]
    fn saving_the_project_of_this_program_keeps_every_other_branch_byte_for_byte() {
        let dir = Scratch::new("keep");
        let file = dir.path("p.eh3d");
        let mut random = Seeded(0x00CA_DB01);
        for id in ["pcb", "laser", "3dp"] {
            other_branch(&file, id, "data.bin", &random.bytes(200));
        }
        let before: Vec<_> = ["pcb", "laser", "3dp"]
            .iter()
            .map(|id| snapshot(&file, id))
            .collect();
        for round in 0..12 {
            let document = random.bytes(1 + round * 37);
            save_cad_project(&file, &document, &SaveSettings::default()).unwrap();
            assert_eq!(read_cad_project(&file, 1 << 20).unwrap(), document);
            let extra = BTreeMap::from([(format!("export/{round}.bin"), Some(random.bytes(9)))]);
            write_branch(&file, BRANCH, extra, None, &SaveSettings::default()).unwrap();
        }
        let after: Vec<_> = ["pcb", "laser", "3dp"]
            .iter()
            .map(|id| snapshot(&file, id))
            .collect();
        assert_eq!(before, after);
        // the project and the twelve files handed to other programs are all still there
        assert_eq!(snapshot(&file, BRANCH).len(), 13);
        let found = summary(&file).unwrap();
        assert!(found.findings.is_empty(), "{:?}", found.findings);
        assert_eq!(found.branches.len(), 4);
    }

    #[test]
    fn a_new_project_gets_a_uuid_of_version_7_and_keeps_it() {
        let dir = Scratch::new("uuid");
        let (a, b) = (dir.path("a.eh3d"), dir.path("b.eh3d"));
        for file in [&a, &b] {
            save_cad_project(file, b"text", &SaveSettings::default()).unwrap();
        }
        let id_of = |file: &Path| open_project(file).unwrap().record().id.clone();
        let id = id_of(&a);
        let text: Vec<char> = id.chars().collect();
        assert_eq!(text.len(), 36, "{id}");
        for (at, c) in text.iter().enumerate() {
            if [8, 13, 18, 23].contains(&at) {
                assert_eq!(*c, '-', "{id}");
            } else {
                assert!(matches!(c, '0'..='9' | 'a'..='f'), "{id}");
            }
        }
        assert_eq!(text[14], '7', "{id}");
        assert!(matches!(text[19], '8' | '9' | 'a' | 'b'), "{id}");
        assert_ne!(id, id_of(&b));
        save_cad_project(&a, b"other", &SaveSettings::default()).unwrap();
        assert_eq!(id_of(&a), id);
    }

    #[test]
    fn a_file_without_the_branch_or_not_of_the_suite_is_refused_with_its_code() {
        let dir = Scratch::new("refuse");
        let file = dir.path("p.eh3d");
        other_branch(&file, "pcb", "a.txt", b"a");
        let error = read_cad_project(&file, 100).unwrap_err();
        assert_eq!(error.code(), "PHOENIX-CAD-065", "{error}");
        save_cad_project(&file, b"0123456789", &SaveSettings::default()).unwrap();
        assert_eq!(
            read_cad_project(&file, 9).unwrap_err().code(),
            "PHOENIX-CAD-012"
        );
        let junk = dir.path("junk.eh3d");
        fs::write(&junk, b"not a zip").unwrap();
        assert_eq!(
            read_cad_project(&junk, 100).unwrap_err().code(),
            "PHOENIX-CAD-064"
        );
    }

    #[test]
    fn damaged_project_files_never_panic() {
        let dir = Scratch::new("damaged");
        let file = dir.path("p.eh3d");
        save_cad_project(&file, b"some project", &SaveSettings::default()).unwrap();
        other_branch(&file, "pcb", "outline2d.json", b"{}");
        let good = fs::read(&file).unwrap();
        let mut random = Seeded(0x00CA_DB02);
        let broken = dir.path("broken.eh3d");
        for _ in 0..250 {
            let mut bytes = good.clone();
            for _ in 0..=random.below(4) {
                let at = random.below(bytes.len() as u64) as usize;
                bytes[at] ^= 1 << random.below(8);
            }
            if random.below(4) == 0 {
                bytes.truncate(random.below(bytes.len() as u64) as usize);
            }
            fs::write(&broken, &bytes).unwrap();
            // an answer or a refusal, never a panic; what is read is what was saved
            if let Ok(read) = read_cad_project(&broken, 1 << 20) {
                assert_eq!(read, b"some project");
            }
            let _ = summary(&broken);
        }
    }

    #[test]
    fn a_sealed_branch_is_not_written_again() {
        let dir = Scratch::new("seal");
        let file = dir.path("p.eh3d");
        let sealed = SaveSettings {
            seal: Some(Seal {
                by: "tester".to_owned(),
                at: "T1".to_owned(),
                reason: None,
            }),
            ..SaveSettings::default()
        };
        save_cad_project(&file, b"final", &sealed).unwrap();
        let again = save_cad_project(&file, b"later", &SaveSettings::default()).unwrap_err();
        assert_eq!(again.code(), "PHOENIX-CAD-064", "{again}");
        assert!(again.to_string().contains("EH3D-PKG-020"), "{again}");
        assert_eq!(read_cad_project(&file, 100).unwrap(), b"final");
        assert!(summary(&file).unwrap().branches[0].sealed);
    }

    #[test]
    fn the_audit_log_and_the_backup_are_written_only_when_asked() {
        let dir = Scratch::new("audit");
        let file = dir.path("p.eh3d");
        save_cad_project(&file, b"one", &SaveSettings::default()).unwrap();
        assert!(open_project(&file).unwrap().audit_entries().is_empty());
        assert!(!dir.path("p.eh3d.bak").exists());
        let asked = SaveSettings {
            audit_at: Some("T2".to_owned()),
            keep_backup: true,
            ..SaveSettings::default()
        };
        save_cad_project(&file, b"two", &asked).unwrap();
        assert_eq!(open_project(&file).unwrap().audit_entries().len(), 1);
        assert!(dir.path("p.eh3d.bak").exists());
    }

    #[test]
    fn metadata_keeps_the_other_languages_and_needs_english() {
        let dir = Scratch::new("meta");
        let file = dir.path("p.eh3d");
        save_cad_project(&file, b"one", &SaveSettings::default()).unwrap();
        let none = SaveSettings::default();
        assert!(set_metadata(&file, "es", Some("Caja"), None, &none).is_err());
        set_metadata(&file, "en", Some("Box"), Some("A box"), &none).unwrap();
        set_metadata(&file, "es", Some("Caja"), None, &none).unwrap();
        let all = set_metadata(&file, "pt", Some("Caixa"), None, &none).unwrap();
        assert_eq!(all.title.get("en").map(String::as_str), Some("Box"));
        assert_eq!(all.title.get("es").map(String::as_str), Some("Caja"));
        assert_eq!(all.title.get("pt-PT").map(String::as_str), Some("Caixa"));
        assert_eq!(all.description.get("en").map(String::as_str), Some("A box"));
        assert!(summary(&file).unwrap().findings.is_empty());
    }

    #[test]
    fn documents_are_listed_once_and_the_origin_of_an_import_is_replaced() {
        let dir = Scratch::new("docs");
        let file = dir.path("p.eh3d");
        let none = SaveSettings::default();
        save_cad_project(&file, b"one", &none).unwrap();
        let title: LocalText = BTreeMap::from([("en".to_owned(), "Bill".to_owned())]);
        let document = |bytes: &[u8]| DocFile {
            name: "bill.txt".to_owned(),
            title: title.clone(),
            bytes: bytes.to_vec(),
        };
        write_documents(&file, &[document(b"1")], &none).unwrap();
        write_documents(&file, &[document(b"2")], &none).unwrap();
        let docs = snapshot(&file, DOCS_BRANCH);
        assert_eq!(docs.get("bill.txt").map(Vec::as_slice), Some(&b"2"[..]));
        assert_eq!(docs.len(), 2);
        let count = ImportCount {
            read: vec![("triangles".to_owned(), 12)],
            not_read: Vec::new(),
        };
        keep_origin(&file, "stl", "a.stl", b"first", &count, &none).unwrap();
        let report = keep_origin(&file, "stl", "b.stl", b"second", &count, &none).unwrap();
        assert_eq!(report.source.size, 6);
        let cad = snapshot(&file, BRANCH);
        assert!(cad.contains_key("origin/b.stl") && !cad.contains_key("origin/a.stl"));
        assert!(cad.contains_key(PROJECT_ENTRY));
        let found = summary(&file).unwrap();
        assert!(found.findings.is_empty(), "{:?}", found.findings);
    }

    fn holds(bytes: &[u8], needle: &[u8]) -> bool {
        bytes.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn an_encrypted_branch_is_read_and_written_with_the_password_of_the_session_and_stays_encrypted(
    ) {
        let dir = Scratch::new("unlock");
        let file = dir.path("u.eh3d");
        let none = SaveSettings::default();
        save_cad_project(&file, b"the first words of the box", &none).unwrap();
        let secret = "made up words 31";
        open_project(&file)
            .unwrap()
            .encrypt_branch(
                BRANCH,
                &Password::new(secret.to_owned()),
                "cad",
                &SaveOptions::default(),
            )
            .unwrap();
        assert_eq!(locked_branches(&file).unwrap(), [BRANCH]);
        assert!(read_cad_project(&file, 1 << 20).is_err());
        // a wrong password opens nothing and keeps nothing
        assert!(unlock(&file, BRANCH, "another made up words".to_owned()).is_err());
        assert!(!is_unlocked(&file, BRANCH));
        // a branch of another program, or one that is not encrypted, is not unlocked
        assert!(unlock(&file, "pcb", secret.to_owned()).is_err());
        assert!(unlock(&file, DOCS_BRANCH, secret.to_owned()).is_err());
        unlock(&file, BRANCH, secret.to_owned()).unwrap();
        assert!(locked_branches(&file).unwrap().is_empty());
        assert_eq!(
            read_cad_project(&file, 1 << 20).unwrap(),
            b"the first words of the box"
        );
        // saved again, the branch is still encrypted: the new text is nowhere in clear
        save_cad_project(&file, b"the second words of the box", &none).unwrap();
        assert_eq!(encrypted_branches(&file).unwrap(), [BRANCH]);
        let on_disk = fs::read(&file).unwrap();
        assert!(!holds(&on_disk, b"second words"));
        assert!(!holds(&on_disk, secret.as_bytes()));
        assert_eq!(
            read_cad_project(&file, 1 << 20).unwrap(),
            b"the second words of the box"
        );
        for entry in fs::read_dir(&dir.0).unwrap() {
            let bytes = fs::read(entry.unwrap().path()).unwrap();
            assert!(!holds(&bytes, secret.as_bytes()));
        }
        // forgotten, it asks again
        forget_file(&file);
        assert!(!is_unlocked(&file, BRANCH));
        assert!(read_cad_project(&file, 1 << 20).is_err());
        assert!(save_cad_project(&file, b"in clear", &none).is_err());
        assert!(!holds(&fs::read(&file).unwrap(), b"in clear"));
    }

    #[test]
    fn an_encrypted_branch_with_no_file_refuses_a_wrong_password_and_takes_the_right_one() {
        let dir = Scratch::new("empty-encrypted");
        let file = dir.path("e.eh3d");
        let none = SaveSettings::default();
        ensure_project(&file, &none).unwrap();
        write_branch(&file, BRANCH, BTreeMap::new(), None, &none).unwrap();
        let secret = "made up words 47";
        open_project(&file)
            .unwrap()
            .encrypt_branch(
                BRANCH,
                &Password::new(secret.to_owned()),
                "cad",
                &SaveOptions::default(),
            )
            .unwrap();
        assert_eq!(locked_branches(&file).unwrap(), [BRANCH]);
        let refused = unlock(&file, BRANCH, "another made up words".to_owned()).unwrap_err();
        assert!(
            matches!(&refused, CadError::SuiteBranch(why) if why.contains("EH3D-PKG-023")),
            "{refused}"
        );
        assert!(!is_unlocked(&file, BRANCH));
        unlock(&file, BRANCH, secret.to_owned()).unwrap();
        // what is written into it is sealed under that password, and only that one opens it again
        save_cad_project(&file, b"the first words of the box", &none).unwrap();
        forget_file(&file);
        assert!(unlock(&file, BRANCH, "another made up words".to_owned()).is_err());
        unlock(&file, BRANCH, secret.to_owned()).unwrap();
        assert_eq!(
            read_cad_project(&file, 1 << 20).unwrap(),
            b"the first words of the box"
        );
        forget_file(&file);
    }

    #[test]
    fn another_command_opens_an_encrypted_branch_with_the_password_of_the_standard_input() {
        let dir = Scratch::new("command-password");
        let file = dir.path("locked.eh3d");
        save_cad_project(&file, b"the text", &SaveSettings::default()).unwrap();
        let password = "a password of twelve";
        open_project(&file)
            .unwrap()
            .encrypt_branch(
                BRANCH,
                &Password::new(password.to_owned()),
                "key",
                &SaveOptions::default(),
            )
            .unwrap();
        assert!(read_cad_project(&file, 1024).is_err());
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let name = file.display().to_string();
        let args = words(&["history-check", &name, "--password-stdin"]);
        let line = |text: &str| std::io::Cursor::new(format!("{text}\n").into_bytes());
        let open = crate::suite_cli::open_encrypted;
        // a wrong password opens nothing
        assert!(open(&args, &mut line("another password here")).is_err());
        assert!(!is_unlocked(&file, BRANCH));
        assert_eq!(
            open(&args, &mut line(password)).unwrap(),
            Some(words(&["history-check", &name]))
        );
        assert_eq!(read_cad_project(&file, 1024).unwrap(), b"the text");
        // what is saved into it is encrypted again
        save_cad_project(&file, b"another text", &SaveSettings::default()).unwrap();
        assert_eq!(encrypted_branches(&file).unwrap(), [BRANCH]);
        forget_file(&file);
        assert!(read_cad_project(&file, 1024).is_err());
        // the commands with a password of their own and the ones of the server are left alone, and
        // the switch needs a project file
        for command in ["eh3d-decrypt", "server-save"] {
            let args = words(&[command, &name, "--password-stdin"]);
            assert_eq!(open(&args, &mut line(password)).unwrap(), None, "{command}");
        }
        assert!(open(&words(&["check", "--password-stdin"]), &mut line(password)).is_err());
        assert!(!is_unlocked(&file, BRANCH));
    }

    #[test]
    fn the_password_goes_along_when_the_project_is_copied_and_the_documents_branch_is_encrypted_too(
    ) {
        let dir = Scratch::new("unlock-docs");
        let file = dir.path("a.eh3d");
        let none = SaveSettings::default();
        save_cad_project(&file, b"one", &none).unwrap();
        let title: LocalText = BTreeMap::from([("en".to_owned(), "Bill".to_owned())]);
        let document = |bytes: &[u8]| DocFile {
            name: "bill.txt".to_owned(),
            title: title.clone(),
            bytes: bytes.to_vec(),
        };
        write_documents(&file, &[document(b"first bill")], &none).unwrap();
        let secret = "made up words 32";
        for id in [BRANCH, DOCS_BRANCH] {
            let project = open_project(&file).unwrap();
            project
                .encrypt_branch(
                    id,
                    &Password::new(secret.to_owned()),
                    "cad",
                    &SaveOptions::default(),
                )
                .unwrap();
        }
        assert_eq!(locked_branches(&file).unwrap(), [BRANCH, DOCS_BRANCH]);
        unlock(&file, BRANCH, secret.to_owned()).unwrap();
        unlock(&file, DOCS_BRANCH, secret.to_owned()).unwrap();
        write_documents(&file, &[document(b"second bill")], &none).unwrap();
        assert_eq!(encrypted_branches(&file).unwrap(), [BRANCH, DOCS_BRANCH]);
        assert!(!holds(&fs::read(&file).unwrap(), b"second bill"));
        let copy = dir.path("b.eh3d");
        copy_project(&file, &copy).unwrap();
        assert!(locked_branches(&copy).unwrap().is_empty());
        save_cad_project(&copy, b"two", &none).unwrap();
        assert_eq!(read_cad_project(&copy, 1 << 20).unwrap(), b"two");
        assert_eq!(encrypted_branches(&copy).unwrap(), [BRANCH, DOCS_BRANCH]);
        forget_file(&file);
        forget_file(&copy);
        assert_eq!(locked_branches(&copy).unwrap(), [BRANCH, DOCS_BRANCH]);
    }
}
