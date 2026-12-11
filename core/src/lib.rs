mod disk;
mod json_patch;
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

#[derive(Clone, Serialize, Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    pub(crate) fn io(action: &str, error: &io::Error) -> Self {
        Self::new("unreadable", format!("{action}: {error}."))
    }
    pub(crate) fn conflict() -> Self {
        Self::new(
            "conflict",
            "The file or destination changed after loading. Reload before editing again.",
        )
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
}

impl Change {
    fn parts(&self) -> (&[String], json_patch::Edit<'_>) {
        match self {
            Self::Set { path, json } => (path, json_patch::Edit::Set(json)),
            Self::Append { path, json } => (path, json_patch::Edit::Append(json)),
            Self::Remove { path } => (path, json_patch::Edit::Remove),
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
        let (path, edit) = change.parts();
        doc.save(path, edit)?;
        Ok(self.load(project))
    }

    pub fn change_provider(&mut self, generation: u64, change: providers::ProfileChange) -> Result<Snapshot> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        view.providers.change(change)?;
        Ok(self.load(project))
    }

    pub fn apply_provider(&mut self, generation: u64, source_id: &str, id: &str) -> Result<Snapshot> {
        let view = self.view(generation)?;
        let project = self.unchanged_project(view)?;
        if project.git_unknown {
            return Err(Error::new("providerRouting", "Cannot confirm the project settings paths. Provider not applied."));
        }
        let (managed, complete) = self.roots.managed_settings();
        if !complete || !view.managed_directory_read {
            return Err(Error::new("providerRouting", "Cannot read the managed settings directory. Provider not applied."));
        }
        if view.settings().filter(|doc| doc.scope == Scope::Managed).map(|doc| &doc.path).ne(managed.iter()) {
            return Err(Error::conflict());
        }
        view.providers.apply(view, view.document(source_id)?, id)?;
        Ok(self.load(project))
    }

    pub fn provider_address(&self, generation: u64, input: providers::AddressInput) -> Result<providers::Address> {
        self.view(generation)?.providers.address(input)
    }

    pub fn prepare_provider_probe(&self, generation: u64, input: providers::ProbeInput) -> Result<providers::Probe> {
        self.view(generation)?.providers.prepare_probe(input)
    }

    fn unchanged_project(&self, view: &View) -> Result<paths::Project> {
        let project =
            paths::Project::resolve(&self.project, &self.roots).map_err(|_| Error::conflict())?;
        if view.project.launch != project.launch
            || view.project.local_base != project.local_base
            || view.project.state_key != project.state_key
            || view.project.git_root != project.git_root
            || view.project.main_checkout != project.main_checkout
            || view.project.git_unknown != project.git_unknown
        {
            return Err(Error::conflict());
        }
        Ok(project)
    }

    fn view(&self, generation: u64) -> Result<&View> {
        self.loaded
            .as_ref()
            .filter(|_| self.revision == generation)
            .ok_or_else(Error::conflict)
    }
}
