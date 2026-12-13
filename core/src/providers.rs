mod binding;
mod targets;

use crate::{
    ConflictReason, Error, Result, Scope, disk,
    json_patch::{self, Edit},
    schema,
    view::{Document, View},
};
use binding::Record;
use targets::TargetSummary;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use url::{Host, Url};

const STORE_LIMIT: usize = 1024 * 1024;
const PROFILE_LIMIT: usize = 100;
const EMPTY: &str = "{\n  \"version\": 1,\n  \"providers\": {}\n}\n";
const BASE_URL: &str = "ANTHROPIC_BASE_URL";
const AUTH_TOKEN: &str = "ANTHROPIC_AUTH_TOKEN";
const API_KEY: &str = "ANTHROPIC_API_KEY";
const EFFORT_ENV: &str = "CLAUDE_CODE_EFFORT_LEVEL";
const ROUTE_ENV: &[&str] = &[
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
];

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Auth {
    Bearer,
    ApiKey,
}

impl Auth {
    fn key(self) -> &'static str {
        match self {
            Self::Bearer => AUTH_TOKEN,
            Self::ApiKey => API_KEY,
        }
    }

    fn other(self) -> &'static str {
        match self {
            Self::Bearer => API_KEY,
            Self::ApiKey => AUTH_TOKEN,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDraft {
    pub name: String,
    pub base_url: Option<String>,
    pub auth: Auth,
    pub credential: Option<String>,
    // `model` remains the default model on disk for legacy profiles.
    pub model: Option<String>,
    #[serde(default)]
    pub models: Vec<ProfileModel>,
    #[serde(default)]
    pub force_max_effort: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileModel {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behaves_as: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort_level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_compact_window: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TargetAction {
    Apply {
        id: String,
        /// Only an explicit confirmation may replace or adopt settings this app
        /// did not write. It never applies implicitly.
        #[serde(default, rename = "replaceExisting")]
        replace_existing: bool,
    },
    Disconnect,
    Finalize,
    Forget,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetPreview {
    pub settings_path: Option<String>,
    pub record_path: String,
    pub fields: Vec<PlannedField>,
}

#[derive(Serialize)]
pub struct PlannedField {
    pub path: Vec<String>,
    pub remove: bool,
    /// The file already had this value and the app did not own it. It is
    /// replaced (or adopted when equal) only after explicit confirmation;
    /// disconnect will then remove it and the previous value is not restored.
    pub replace: bool,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProfileChange {
    Save { id: Option<String>, draft: ProfileDraft },
    Delete { id: String },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeInput {
    pub id: Option<String>,
    pub base_url: Option<String>,
    pub auth: Auth,
    pub credential: Option<String>,
    pub confirmed_endpoint: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressInput {
    pub id: Option<String>,
    pub base_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    base_url: String,
    endpoint: String,
}

pub struct Probe {
    pub endpoint: Url,
    pub auth: Auth,
    pub credential: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    name: String,
    base_url: String,
    auth: Auth,
    credential: String,
    model: Option<String>,
    #[serde(default)]
    models: Vec<ProfileModel>,
    #[serde(default)]
    force_max_effort: bool,
}

#[derive(Deserialize)]
struct ProviderFile {
    version: u32,
    providers: BTreeMap<String, Profile>,
    #[serde(default)]
    applications: BTreeMap<String, Record>,
}

struct Contents {
    raw: Option<disk::FileContents>,
    profiles: BTreeMap<String, Profile>,
    applications: BTreeMap<String, Record>,
}

impl Contents {
    fn text(&self) -> &str {
        self.raw.as_ref().map_or(EMPTY, |file| file.text.as_str())
    }
}

pub(crate) struct Library {
    path: PathBuf,
    contents: Result<Contents>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Catalogue {
    path: String,
    issue: Option<Error>,
    writable: bool,
    profiles: Vec<ProfileSummary>,
    targets: Vec<TargetSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileSummary {
    id: String,
    name: String,
    auth: Auth,
    model: Option<String>,
    models: Vec<ProfileModel>,
    force_max_effort: bool,
    matching_files: Vec<String>,
    recorded: bool,
}

impl Library {
    pub(crate) fn load(path: PathBuf) -> Self {
        let contents = Self::read(&path);
        Self { path, contents }
    }

    fn read(path: &Path) -> Result<Contents> {
        if let Some(parent) = path.parent() {
            disk::check_private(parent, true)?;
        }
        disk::check_private(path, false)?;
        let raw = disk::read(path, STORE_LIMIT)?;
        let Some(file) = raw.as_ref() else {
            return Ok(Contents { raw, profiles: BTreeMap::new(), applications: BTreeMap::new() });
        };
        let object = disk::parse_object(&file.text)?;
        let ProviderFile { version, mut providers, applications } = serde_json::from_str(&file.text)
            .map_err(|_| invalid("Invalid provider store structure."))?;
        if version != 1 {
            return Err(invalid("Unsupported provider file version."));
        }
        if providers.len() > PROFILE_LIMIT || applications.len() > binding::LIMIT {
            return Err(invalid("The provider store has too many entries."));
        }
        json_patch::raw_at(&file.text, &["providers".into()])?;
        for (id, profile) in &mut providers {
            if !valid_id(id) {
                return Err(invalid("Invalid provider profile ID."));
            }
            json_patch::raw_at(&file.text, &["providers".into(), id.clone()])?;
            profile.base_url = normalized_base(&checked_base(&profile.base_url)?).to_owned();
            profile.include_legacy_model();
            profile.validate()?;
        }
        if object.get("applications").is_some() {
            json_patch::raw_at(&file.text, &["applications".into()])?;
        }
        for (path, record) in &applications {
            if path.len() > 16_384 || path.contains('\0') || !Path::new(path).is_absolute() {
                return Err(invalid("Invalid provider application destination."));
            }
            json_patch::raw_at(&file.text, &["applications".into(), path.clone()])?;
            record.validate(|id| providers.contains_key(id))?;
        }
        Ok(Contents { raw, profiles: providers, applications })
    }

    pub(crate) fn catalogue(&self, view: &View) -> Catalogue {
        let profiles = self.contents.as_ref().map(|data| {
            data.profiles.iter().map(|(id, profile)| ProfileSummary {
                id: id.clone(),
                name: profile.name.clone(),
                auth: profile.auth,
                model: profile.model.clone(),
                models: profile.models.clone(),
                force_max_effort: profile.force_max_effort,
                recorded: data.applications.values().any(|record| record.references(id)),
                matching_files: view.settings()
                    .filter(|doc| matches!(doc.scope, Scope::User | Scope::Local))
                    .filter(|doc| profile.matches(doc))
                    .map(|doc| doc.id.clone()).collect(),
            }).collect()
        }).unwrap_or_default();
        Catalogue {
            path: self.path.to_string_lossy().into_owned(),
            issue: self.contents.as_ref().err().cloned(),
            writable: self.contents.is_ok() && disk::writable(&self.path),
            profiles,
            targets: self.contents.as_ref().map(|data| targets::summaries(data, view)).unwrap_or_default(),
        }
    }

    fn lock(&self) -> Result<std::fs::File> {
        self.contents.as_ref().map_err(Clone::clone)?;
        if !disk::writable(&self.path) {
            return Err(Error::new("blocked", "The provider file cannot be written."));
        }
        let parent = self.path.parent().ok_or_else(|| invalid("Missing provider directory."))?;
        disk::create_private_dir(parent)?;
        disk::lock_private(&parent.join("providers.lock"))
    }

    fn write(&self, data: &Contents, updated: &str) -> Result<()> {
        check_size(updated)?;
        disk::store_private(&self.path, data.raw.as_ref(), updated)
    }

    fn current(&self) -> Result<&Contents> {
        let data = self.contents.as_ref().map_err(Clone::clone)?;
        if let Some(parent) = self.path.parent() {
            disk::check_private(parent, true).map_err(|error| error.at(parent))?;
        }
        disk::check_private(&self.path, false).map_err(|error| {
            let reason = if error.code == "blocked" { ConflictReason::FileMetadata } else { ConflictReason::FileRead };
            Error::conflict_because(reason).at(&self.path)
        })?;
        disk::unchanged(&self.path, data.raw.as_ref())?;
        Ok(data)
    }

    pub(crate) fn change(&self, change: ProfileChange) -> Result<()> {
        let _lock = self.lock()?;
        let data = self.current()?;
        let base = data.text();
        let updated = match change {
            ProfileChange::Save { id, draft } => {
                let previous = id.as_ref().map(|id| get_profile(data, id)).transpose()?;
                let profile = profile_from_draft(draft, previous)?;
                let id = match id {
                    Some(id) => id,
                    None => {
                        if data.profiles.len() >= PROFILE_LIMIT {
                            return Err(invalid("Save at most 100 provider profiles."));
                        }
                        (1..=PROFILE_LIMIT).map(|n| n.to_string())
                            .find(|key| !data.profiles.contains_key(key))
                            .ok_or_else(|| invalid("No free provider profile ID."))?
                    }
                };
                profile_patch(base, &id, &profile, previous.is_some())?
            }
            ProfileChange::Delete { id } => {
                get_profile(data, &id)?;
                if data.applications.values().any(|record| record.references(&id)) {
                    return Err(Error::new("providerInUse", "Disconnect this profile from its settings files before deleting it."));
                }
                json_patch::patch(base, &["providers".into(), id], Edit::Remove)?
            }
        };
        self.write(data, &updated)
    }

    pub(crate) fn address(&self, input: AddressInput) -> Result<Address> {
        let profile = self.profile(input.id.as_deref())?;
        let base = resolved_base(input.base_url.as_deref(), profile)?;
        if profile.is_some_and(|profile| normalized_base(&base).contains(profile.credential.as_str())) {
            return Err(invalid("Keep the credential out of the base URL."));
        }
        Ok(Address {
            base_url: normalized_base(&base).to_owned(),
            endpoint: models_endpoint(&base)?.to_string(),
        })
    }

    fn profile(&self, id: Option<&str>) -> Result<Option<&Profile>> {
        let data = self.current()?;
        id.map(|id| get_profile(data, id)).transpose()
    }

    pub(crate) fn prepare_probe(&self, input: ProbeInput) -> Result<Probe> {
        let profile = self.profile(input.id.as_deref())?;
        let base = resolved_base(input.base_url.as_deref(), profile)?;
        let endpoint = models_endpoint(&base)?;
        if endpoint.as_str() != input.confirmed_endpoint {
            return Err(invalid("The request address changed. Review and confirm it again."));
        }
        let credential = match input.credential.filter(|value| !value.is_empty()) {
            Some(value) => value,
            None => saved_credential(profile, normalized_base(&base), input.auth)?.to_owned(),
        };
        validate_credential(&credential)?;
        if normalized_base(&base).contains(credential.as_str()) {
            return Err(invalid("Keep the credential out of the base URL."));
        }
        Ok(Probe { endpoint, auth: input.auth, credential })
    }

}

fn profile_patch(base: &str, id: &str, profile: &Profile, exists: bool) -> Result<String> {
    let mut path = vec!["providers".into(), id.into()];
    if !exists {
        let raw = serde_json::to_string(profile).map_err(|_| invalid("Cannot encode the provider profile."))?;
        return json_patch::patch(base, &path, Edit::Set(&raw));
    }
    // Replace only named profile fields. Preserve unknown members on retained
    // model rows, including numbers that do not fit a JavaScript integer.
    let previous = disk::parse(&json_patch::raw_at(base, &path)?)?;
    let mut rows = Vec::with_capacity(profile.models.len());
    for model in &profile.models {
        let mut row = previous.get("models").and_then(Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row.get("id").and_then(Value::as_str) == Some(model.id.as_str())))
            .and_then(Value::as_object).cloned().unwrap_or_default();
        for key in ["label", "behavesAs", "effortLevel", "autoCompactWindow", "maxInputTokens", "maxOutputTokens"] {
            row.shift_remove(key);
        }
        let fields = serde_json::to_value(model).map_err(|_| invalid("Cannot encode the model entry."))?;
        for (key, value) in fields.as_object().ok_or_else(|| invalid("Invalid model entry."))? {
            row.insert(key.clone(), value.clone());
        }
        rows.push(Value::Object(row));
    }
    let mut text = Cow::Borrowed(base);
    let fields = [
        ("name", json!(&profile.name)),
        ("baseUrl", json!(&profile.base_url)),
        ("auth", json!(profile.auth)),
        ("credential", json!(&profile.credential)),
        ("model", json!(&profile.model)),
        ("models", Value::Array(rows)),
        ("forceMaxEffort", json!(profile.force_max_effort)),
    ];
    for (field, value) in fields {
        path.push(field.into());
        text = Cow::Owned(json_patch::patch(&text, &path, Edit::Set(&value.to_string()))?);
        path.pop();
    }
    Ok(text.into_owned())
}

fn env<'a>(doc: &'a Document, key: &str) -> Option<&'a Value> {
    doc.object().ok().flatten()?.get("env")?.get(key)
}

impl Profile {
    fn matches(&self, doc: &Document) -> bool {
        let actual_model = || doc.object().ok().flatten()?.get("model")?.as_str();
        env(doc, BASE_URL).and_then(Value::as_str) == Some(self.base_url.as_str())
            && env(doc, self.auth.key()).and_then(Value::as_str) == Some(self.credential.as_str())
            && env(doc, self.auth.other()).is_none()
            && self.model.as_deref().is_none_or(|model| actual_model() == Some(model))
    }
}

fn profile_from_draft(draft: ProfileDraft, previous: Option<&Profile>) -> Result<Profile> {
    let base = resolved_base(draft.base_url.as_deref(), previous)?;
    let base_url = normalized_base(&base).to_owned();
    let credential = match draft.credential.filter(|value| !value.is_empty()) {
        Some(value) => value,
        None => saved_credential(previous, &base_url, draft.auth)?.to_owned(),
    };
    let mut profile = Profile {
        name: draft.name.trim().to_owned(),
        base_url,
        auth: draft.auth,
        credential,
        model: draft.model.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()),
        models: draft.models,
        force_max_effort: draft.force_max_effort,
    };
    profile.include_legacy_model();
    profile.validate()?;
    Ok(profile)
}

impl Profile {
    fn include_legacy_model(&mut self) {
        if self.models.is_empty() && let Some(id) = &self.model {
            self.models.push(ProfileModel {
                id: id.clone(), label: None, behaves_as: None, effort_level: None,
                auto_compact_window: None, max_input_tokens: None, max_output_tokens: None,
            });
        }
    }

    fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        validate_credential(&self.credential)?;
        let credential = self.credential.as_str();
        if self.base_url.contains(credential) || self.name.contains(credential) {
            return Err(invalid("Keep the credential in the credential field, not in the name or address."));
        }
        if self.models.len() > binding::MODEL_LIMIT {
            return Err(invalid("Save at most 100 models per profile."));
        }
        let mut ids = BTreeSet::new();
        let mut settings_keys = BTreeSet::new();
        for row in &self.models {
            if !valid_model_id(&row.id) || !ids.insert(row.id.as_str()) {
                return Err(invalid("Model IDs must be valid and unique within a profile."));
            }
            if let Some(label) = row.label.as_deref() {
                validate_name(label)?;
            }
            if row.behaves_as.as_deref().is_some_and(|id| canonical_key(id) != Some(id)) {
                return Err(invalid("Use a canonical Claude model ID for the capability mapping."));
            }
            if std::iter::once(row.id.as_str()).chain(row.label.as_deref()).chain(row.behaves_as.as_deref())
                .any(|value| value.contains(credential))
            {
                return Err(invalid("Keep the credential out of model IDs and labels."));
            }
            if row.effort_level.as_deref().is_some_and(|level| !schema::EFFORT.contains(&level))
                || row.auto_compact_window.as_ref().is_some_and(|value| !schema::valid_compact_window(value))
            {
                return Err(invalid("Invalid model effort or compaction threshold."));
            }
            if row.effort_level.is_some() || row.auto_compact_window.is_some() {
                let key = row.settings_key().ok_or_else(|| invalid("Set a canonical Claude model mapping to write effort or compaction for this model."))?;
                if !settings_keys.insert(key) {
                    return Err(invalid("Only one row can configure effort or compaction for each canonical model key."));
                }
            }
            if [row.max_input_tokens, row.max_output_tokens].into_iter().flatten().any(|n| !(1..=9_007_199_254_740_991).contains(&n)) {
                return Err(invalid("Token capacity notes must be positive safe integers."));
            }
        }
        if self.model.as_deref().is_some_and(|id| !ids.contains(id)) {
            return Err(invalid("Choose the default from the models in this profile."));
        }
        Ok(())
    }
}

impl ProfileModel {
    fn settings_key(&self) -> Option<&str> {
        self.behaves_as.as_deref().or_else(|| canonical_key(self.id.strip_suffix("[1m]").unwrap_or(&self.id)))
    }
}

fn canonical_key(id: &str) -> Option<&str> {
    // Only derive a key from an unambiguous canonical spelling, not a gateway
    // alias or dated snapshot. Claude Code decides if it recognizes the ID.
    let (family, version) = id.strip_prefix("claude-")?.split_once('-')?;
    if !matches!(family, "opus" | "sonnet" | "haiku" | "fable" | "mythos") {
        return None;
    }
    let short_number = |part: &str| !part.is_empty() && part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit());
    let mut parts = version.split('-');
    (parts.next().is_some_and(short_number) && parts.next().is_none_or(short_number) && parts.next().is_none()).then_some(id)
}

fn saved_credential<'a>(previous: Option<&'a Profile>, base: &str, auth: Auth) -> Result<&'a str> {
    previous.filter(|profile| profile.base_url == base && profile.auth == auth)
        .map(|profile| profile.credential.as_str())
        .ok_or_else(|| Error::new("providerCredential", "Enter a credential for this address and authentication method."))
}

fn get_profile<'a>(data: &'a Contents, id: &str) -> Result<&'a Profile> {
    data.profiles.get(id).ok_or_else(|| Error::conflict_because(ConflictReason::Profile))
}

fn valid_id(id: &str) -> bool {
    id.parse::<usize>().is_ok_and(|n| (1..=PROFILE_LIMIT).contains(&n) && n.to_string() == id)
}

fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(invalid("Enter a provider name of 1 to 100 characters without control characters."));
    }
    Ok(())
}

pub(crate) fn validate_credential(credential: &str) -> Result<()> {
    if credential.is_empty() || credential.len() > 8192 || !credential.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::new("providerCredential", "Enter a credential without spaces or control characters (at most 8192 bytes)."));
    }
    Ok(())
}

pub fn valid_model_id(model: &str) -> bool {
    !model.is_empty() && model.len() <= 256 && model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:/+@[]#~".contains(&b))
}

fn resolved_base(value: Option<&str>, previous: Option<&Profile>) -> Result<Url> {
    let value = value.or_else(|| previous.map(|profile| profile.base_url.as_str()))
        .ok_or_else(|| Error::new("providerAddress", "Enter the gateway base URL."))?;
    checked_base(value)
}

fn normalized_base(url: &Url) -> &str {
    url.as_str().trim_end_matches('/')
}

pub(crate) fn models_endpoint(base: &Url) -> Result<Url> {
    Url::parse(&format!("{}/v1/models?limit=1000", normalized_base(base)))
        .map_err(|_| Error::new("providerAddress", "Invalid model-list address."))
}

pub(crate) fn checked_base(value: &str) -> Result<Url> {
    let value = value.trim();
    let error = || Error::new("providerAddress", "Enter an HTTPS base URL without a query, fragment, or credentials. HTTP is allowed only for a loopback IP address.");
    let authority = value.split_once("://").map(|(_, rest)| rest.split('/').next().unwrap_or(""));
    if value.len() > 2048 || value.chars().any(|c| c.is_whitespace() || c.is_control())
        || value.contains('\\') || !authority.is_some_and(|part| !part.is_empty() && !part.contains('@')) {
        return Err(error());
    }
    let url = Url::parse(value).map_err(|_| error())?;
    let loopback = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    if !matches!(url.scheme(), "https" | "http") || (url.scheme() == "http" && !loopback)
        || url.host().is_none() || url.port() == Some(0) || url.query().is_some() || url.fragment().is_some()
        || !url.username().is_empty() || url.password().is_some() {
        return Err(error());
    }
    if url.path().trim_end_matches('/').ends_with("/v1") {
        return Err(Error::new("providerAddress", "Enter the gateway base URL before /v1."));
    }
    Ok(url)
}

fn check_size(text: &str) -> Result<()> {
    if text.len() > STORE_LIMIT {
        return Err(invalid("The provider file exceeds its size limit."));
    }
    Ok(())
}

fn invalid(message: &str) -> Error {
    Error::new("providerInvalid", message)
}
