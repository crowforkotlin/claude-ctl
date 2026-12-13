mod disk;
mod json_patch;
mod models;
mod paths;
mod preview;
pub mod providers;
mod schema;
mod view;

use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};
use view::View;

pub const SUPPORTED_CLI: &str = "2.1.345";
pub type Result<T, E = Error> = std::result::Result<T, E>;
pub use view::Snapshot;
pub use models::SourceModels;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ConflictReason {
    FileContents,
    FileMetadata,
    FileRead,
    ManagedInventory,
    Project,
    Snapshot,
    Profile,
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Error {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict_reason: Option<ConflictReason>,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), path: None, conflict_reason: None }
    }
    pub(crate) fn at(mut self, path: &Path) -> Self {
        // Match the paths presented by Source even for non-UTF-8 filenames.
        self.path = Some(path.to_string_lossy().into_owned());
        self
    }
    pub(crate) fn conflict_because(reason: ConflictReason) -> Self {
        let message = match reason {
            ConflictReason::FileContents => "The file was created, removed, or edited after loading.",
            ConflictReason::FileMetadata => "The file was replaced or its timestamp or permissions changed after loading.",
            ConflictReason::FileRead => "Could not compare the current file to the loaded copy.",
            ConflictReason::ManagedInventory => "The list of managed settings files changed after loading.",
            ConflictReason::Project => "The project or its settings paths changed after loading.",
            ConflictReason::Snapshot => "This view is no longer the loaded configuration.",
            ConflictReason::Profile => "The provider profile no longer exists in the loaded catalogue.",
        };
        let mut error = Self::new("conflict", message);
        error.conflict_reason = Some(reason);
        error
    }
    pub(crate) fn io(action: &str, error: &io::Error) -> Self {
        Self::new("unreadable", format!("{action}: {error}."))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Scope {
    User,
    Project,
    LegacyLocal,
    Local,
    Managed,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Settings,
    Mcp,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Set { path: Vec<String>, json: String },
    Append { path: Vec<String>, json: String },
    Remove { path: Vec<String> },
    Batch { changes: Vec<Change> },
}

impl Change {
    fn parts(&self) -> Result<(&[String], json_patch::Edit<'_>)> {
        match self {
            Self::Set { path, json } => Ok((path, json_patch::Edit::Set(json))),
            Self::Append { path, json } => Ok((path, json_patch::Edit::Append(json))),
            Self::Remove { path } => Ok((path, json_patch::Edit::Remove)),
            Self::Batch { .. } => Err(Error::new("invalidValue", "Nested settings batches are not supported.")),
        }
    }

    fn edits(&self) -> Result<Vec<(&[String], json_patch::Edit<'_>)>> {
        match self {
            Self::Batch { changes } => {
                if changes.is_empty() || changes.len() > 32 {
                    return Err(Error::new("invalidValue", "A settings batch must contain 1 to 32 field edits."));
                }
                let edits = changes.iter().map(Self::parts).collect::<Result<Vec<_>>>()?;
                for (index, (path, _)) in edits.iter().enumerate() {
                    if path.is_empty() || edits[..index].iter().any(|(other, _)| path.starts_with(other) || other.starts_with(path)) {
                        return Err(Error::new("invalidValue", "Settings batches require distinct, non-overlapping field paths."));
                    }
                }
                Ok(edits)
            }
            _ => Ok(vec![self.parts()?]),
        }
    }
}

pub struct Store {
    roots: paths::Roots,
    project: PathBuf,
    revision: u64,
    loaded: Option<View>,
}

impl Store {
    pub fn system(launch: PathBuf) -> Result<Self> {
        Self::with_roots(paths::Roots::system()?, launch)
    }

    /// Construct an isolated store without changing process-wide environment variables.
    pub fn isolated(
        home: PathBuf,
        config_dir: Option<PathBuf>,
        policy_dir: PathBuf,
        launch: PathBuf,
    ) -> Result<Self> {
        Self::with_roots(
            paths::Roots::new(paths::canonical_dir(&home)?, config_dir, policy_dir),
            launch,
        )
    }

    fn with_roots(roots: paths::Roots, launch: PathBuf) -> Result<Self> {
        let project = paths::canonical_dir(&launch)?;
        Ok(Self {
            roots,
            project,
            revision: 0,
            loaded: None,
        })
    }

    pub fn project(&self) -> &Path {
        &self.project
    }

    pub fn inspect(&mut self) -> Result<Snapshot> {
        self.select(self.project.clone())
    }

    pub fn select(&mut self, directory: PathBuf) -> Result<Snapshot> {
        let project = paths::Project::resolve(&directory, &self.roots)?;
        Ok(self.load(project))
    }

    fn load(&mut self, project: paths::Project) -> Snapshot {
        self.revision += 1;
        self.project = project.launch.clone();
        let view = View::load(project, &self.roots, self.revision);
        let snapshot = view.snapshot(&self.roots);
        self.loaded = Some(view);
        snapshot
    }

    pub fn reveal(
        &self,
        generation: u64,
        source_id: &str,
        path: &[String],
    ) -> Result<Option<String>> {
        let view = self.view(generation)?;
        let doc = view.document(source_id)?;
        doc.reveal(path)
    }

    pub fn save(&mut self, generation: u64, source_id: &str, change: &Change) -> Result<Snapshot> {
        let view = self.view(generation)?;
        let doc = view.document(source_id)?;
        let project = self.unchanged_project(view)?;
        let edits = change.edits()?;
        if matches!(change, Change::Batch { .. }) && doc.kind != Kind::Settings {
            return Err(Error::new("blocked", "Batches are supported only for settings files."));
        }
        doc.save(&edits).map_err(|error| error.at(&doc.path))?;
        Ok(self.load(project))
    }

    pub fn change_provider(&mut self, generation: u64, change: providers::ProfileChange) -> Result<Snapshot> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        view.providers.change(change)?;
        Ok(self.load(project))
    }

    pub fn preview_provider_target(&self, generation: u64, source_id: &str, action: &providers::TargetAction) -> Result<providers::TargetPreview> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        self.check_provider_policy(view, &project, action)?;
        view.providers.target_preview(view, view.document(source_id)?, action)
    }

    pub fn update_provider_target(&mut self, generation: u64, source_id: &str, action: &providers::TargetAction) -> Result<Snapshot> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        self.check_provider_policy(view, &project, action)?;
        view.providers.update_target(view, view.document(source_id)?, action)?;
        Ok(self.load(project))
    }

    fn check_provider_policy(&self, view: &View, project: &paths::Project, action: &providers::TargetAction) -> Result<()> {
        if !matches!(action, providers::TargetAction::Apply { .. }) {
            return Ok(());
        }
        if project.git_unknown {
            return Err(Error::new("providerRouting", "Cannot confirm the project settings paths. Provider not applied."));
        }
        let (managed, complete) = self.roots.managed_settings();
        if !complete || !view.managed_directory_read {
            return Err(Error::new("providerRouting", "Cannot read the managed settings directory. Provider not applied."));
        }
        if view.settings().filter(|doc| doc.scope == Scope::Managed).map(|doc| &doc.path).ne(managed.iter()) {
            return Err(Error::conflict_because(ConflictReason::ManagedInventory).at(&self.roots.policy));
        }
        Ok(())
    }

    pub fn provider_address(&self, generation: u64, input: providers::AddressInput) -> Result<providers::Address> {
        self.view(generation)?.providers.address(input)
    }

    pub fn prepare_provider_probe(&self, generation: u64, input: providers::ProbeInput) -> Result<providers::Probe> {
        self.view(generation)?.providers.prepare_probe(input)
    }

    pub fn source_models(&self, generation: u64, source_id: &str) -> Result<SourceModels> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        models::catalogue(view, view.document(source_id)?, self.model_probe_policy(view, &project))
    }

    pub fn prepare_source_model_probe(&self, generation: u64, source_id: &str) -> Result<providers::Probe> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        self.model_probe_policy(view, &project)?;
        models::prepare(view, view.document(source_id)?)
    }

    fn model_probe_policy(&self, view: &View, project: &paths::Project) -> Result<()> {
        if project.git_unknown {
            return Err(Error::new("modelDiscovery", "Cannot confirm the project settings paths. No model request was sent.").at(&project.launch));
        }
        let (managed, complete) = self.roots.managed_settings();
        if !complete || !view.managed_directory_read {
            return Err(Error::new("modelDiscovery", "Cannot read the managed settings directory. No model request was sent.").at(&self.roots.policy));
        }
        if view.settings().filter(|doc| doc.scope == Scope::Managed).map(|doc| &doc.path).ne(managed.iter()) {
            return Err(Error::conflict_because(ConflictReason::ManagedInventory).at(&self.roots.policy));
        }
        Ok(())
    }

    fn unchanged_project(&self, view: &View) -> Result<paths::Project> {
        let error = || Error::conflict_because(ConflictReason::Project).at(&view.project.launch);
        let project = paths::Project::resolve(&self.project, &self.roots).map_err(|_| error())?;
        if view.project.launch != project.launch
            || view.project.local_base != project.local_base
            || view.project.state_key != project.state_key
            || view.project.git_root != project.git_root
            || view.project.main_checkout != project.main_checkout
            || view.project.git_unknown != project.git_unknown
        {
            return Err(error());
        }
        Ok(project)
    }

    fn view(&self, generation: u64) -> Result<&View> {
        self.loaded
            .as_ref()
            .filter(|_| self.revision == generation)
            .ok_or_else(|| Error::conflict_because(ConflictReason::Snapshot))
    }
}
