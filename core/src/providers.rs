use crate::{
    Error, Kind, Result, Scope, disk,
    json_patch::{self, Edit},
    view::{Document, View},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use url::{Host, Url};

const STORE_LIMIT: usize = 1024 * 1024;
const PROFILE_LIMIT: usize = 100;
const EMPTY: &str = "{\n  \"version\": 1,\n  \"providers\": {}\n}\n";
const BASE_URL: &str = "ANTHROPIC_BASE_URL";
const AUTH_TOKEN: &str = "ANTHROPIC_AUTH_TOKEN";
const API_KEY: &str = "ANTHROPIC_API_KEY";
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
    pub model: Option<String>,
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
}

#[derive(Deserialize)]
struct ProviderFile {
    version: u32,
    providers: BTreeMap<String, Profile>,
}

struct Contents {
    raw: Option<disk::FileContents>,
    profiles: BTreeMap<String, Profile>,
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileSummary {
    id: String,
    name: String,
    auth: Auth,
    model: Option<String>,
    matching_files: Vec<String>,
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
            return Ok(Contents { raw, profiles: BTreeMap::new() });
        };
        disk::parse_object(&file.text)?;
        let parsed: ProviderFile = serde_json::from_str(&file.text)
            .map_err(|_| invalid("The provider file must contain a version and an object of profiles."))?;
        if parsed.version != 1 {
            return Err(invalid("Unsupported provider file version."));
        }
        if parsed.providers.len() > PROFILE_LIMIT {
            return Err(invalid("Too many provider profiles."));
        }
        json_patch::raw_at(&file.text, &["providers".into()])?;
        let mut profiles = parsed.providers;
        for (id, profile) in &mut profiles {
            if !valid_id(id) {
                return Err(invalid("Invalid provider profile ID."));
            }
            json_patch::raw_at(&file.text, &["providers".into(), id.clone()])?;
            profile.base_url = normalized_base(&checked_base(&profile.base_url)?).to_owned();
            profile.validate()?;
        }
        Ok(Contents { raw, profiles })
    }

    pub(crate) fn catalogue(&self, view: &View) -> Catalogue {
        let profiles = self.contents.as_ref().map(|data| {
            data.profiles.iter().map(|(id, profile)| ProfileSummary {
                id: id.clone(),
                name: profile.name.clone(),
                auth: profile.auth,
                model: profile.model.clone(),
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
        }
    }

    fn current(&self) -> Result<&Contents> {
        let data = self.contents.as_ref().map_err(Clone::clone)?;
        if let Some(parent) = self.path.parent() {
            disk::check_private(parent, true)?;
        }
        disk::check_private(&self.path, false)?;
        disk::unchanged(&self.path, data.raw.as_ref())?;
        Ok(data)
    }

    pub(crate) fn change(&self, change: ProfileChange) -> Result<()> {
        let data = self.current()?;
        if !disk::writable(&self.path) {
            return Err(Error::new("blocked", "The provider file cannot be written."));
        }
        let base = data.raw.as_ref().map_or(EMPTY, |file| file.text.as_str());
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
                json_patch::patch(base, &["providers".into(), id], Edit::Remove)?
            }
        };
        if updated.len() > STORE_LIMIT {
            return Err(invalid("The provider file exceeds its size limit."));
        }
        let parent = self.path.parent().ok_or_else(|| invalid("Missing provider directory."))?;
        disk::create_private_dir(parent)?;
        disk::store_private(&self.path, data.raw.as_ref(), &updated)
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

    pub(crate) fn apply(&self, view: &View, target: &Document, id: &str) -> Result<()> {
        if target.kind != Kind::Settings || !matches!(target.scope, Scope::User | Scope::Local) {
            return Err(Error::new("blocked", "Apply a provider to user or project-local settings only."));
        }
        target.object()?;
        if !target.writable() {
            return Err(Error::new("blocked", "This settings file cannot be written."));
        }
        let profile = get_profile(self.current()?, id)?;
        check_routing(view, target, profile)?;
        let mut edits = vec![
            env_edit(BASE_URL, Some(&profile.base_url)),
            env_edit(profile.auth.key(), Some(&profile.credential)),
        ];
        if env(target, profile.auth.other()).is_some() {
            edits.push(env_edit(profile.auth.other(), None));
        }
        if let Some(model) = &profile.model {
            edits.push((vec!["model".into()], Some(json!(model).to_string())));
        }
        target.save_provider(&edits)
    }
}

fn profile_patch(base: &str, id: &str, profile: &Profile, exists: bool) -> Result<String> {
    let mut path = vec!["providers".into(), id.into()];
    if !exists {
        let raw = serde_json::to_string(profile).map_err(|_| invalid("Cannot encode the provider profile."))?;
        return json_patch::patch(base, &path, Edit::Set(&raw));
    }
    // Update the profile's fields without reserializing unknown members.
    let mut text = Cow::Borrowed(base);
    let fields = [
        ("name", json!(&profile.name)),
        ("baseUrl", json!(&profile.base_url)),
        ("auth", json!(profile.auth)),
        ("credential", json!(&profile.credential)),
        ("model", json!(&profile.model)),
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

fn env_edit(key: &str, value: Option<&str>) -> (Vec<String>, Option<String>) {
    (vec!["env".into(), key.into()], value.map(|value| json!(value).to_string()))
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

fn check_routing(view: &View, target: &Document, profile: &Profile) -> Result<()> {
    // View::settings iterates from user through project and local to managed.
    // Other scopes can supply an additional credential or change its destination.
    let mut higher = false;
    for doc in view.settings() {
        let object = doc.object().map_err(|error| {
            Error::new(error.code, format!("{}: {}", doc.path.display(), error.message))
        })?;
        doc.assert_unchanged()?;
        let Some(object) = object else {
            higher |= doc.id == target.id;
            continue;
        };
        for key in ["apiKeyHelper", "customHeadersHelper"] {
            if supplied(object.get(key)) {
                return Err(routing(doc, key));
            }
        }
        if doc.scope == Scope::Managed {
            for key in ["forceLoginMethod", "forceLoginOrgUUID", "forceLoginGatewayUrl"] {
                if supplied(object.get(key)) {
                    return Err(routing(doc, key));
                }
            }
            if let Some(allowed) = object.get("allowedProviders") {
                if !allowed.as_array().is_some_and(|items| items.iter().any(|item| item.as_str() == Some("customEndpoint"))) {
                    return Err(routing(doc, "allowedProviders"));
                }
            }
        }
        if let Some(vars) = object.get("env") {
            let vars = vars.as_object().ok_or_else(|| routing(doc, "env"))?;
            for &key in ROUTE_ENV {
                let value = vars.get(key);
                let disabled = key.starts_with("CLAUDE_CODE_USE_")
                    && value.and_then(Value::as_str) == Some("0");
                if supplied(value) && !disabled {
                    return Err(routing(doc, key));
                }
            }
            if doc.id != target.id && supplied(vars.get(profile.auth.other())) {
                return Err(routing(doc, profile.auth.other()));
            }
            if higher {
                for (key, new) in [(BASE_URL, profile.base_url.as_str()), (profile.auth.key(), profile.credential.as_str())] {
                    if let Some(current) = vars.get(key) {
                        if current.as_str() != Some(new) {
                            return Err(routing(doc, key));
                        }
                    }
                }
            }
        }
        higher |= doc.id == target.id;
    }
    Ok(())
}

fn supplied(value: Option<&Value>) -> bool {
    value.is_some_and(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()))
}

fn routing(doc: &Document, key: &str) -> Error {
    Error::new("providerRouting", format!("Resolve {key} in {} before applying this provider.", doc.path.display()))
}

fn profile_from_draft(draft: ProfileDraft, previous: Option<&Profile>) -> Result<Profile> {
    let base = resolved_base(draft.base_url.as_deref(), previous)?;
    let base_url = normalized_base(&base).to_owned();
    let credential = match draft.credential.filter(|value| !value.is_empty()) {
        Some(value) => value,
        None => saved_credential(previous, &base_url, draft.auth)?.to_owned(),
    };
    let profile = Profile {
        name: draft.name.trim().to_owned(),
        base_url,
        auth: draft.auth,
        credential,
        model: draft.model.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()),
    };
    profile.validate()?;
    Ok(profile)
}

impl Profile {
    fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        validate_credential(&self.credential)?;
        validate_model(self.model.as_deref())?;
        let credential = self.credential.as_str();
        if self.base_url.contains(credential) || self.name.contains(credential)
            || self.model.as_deref().is_some_and(|value| value.contains(credential))
        {
            return Err(invalid("Keep the credential in the credential field, not in the name, address, or model ID."));
        }
        Ok(())
    }
}

fn saved_credential<'a>(previous: Option<&'a Profile>, base: &str, auth: Auth) -> Result<&'a str> {
    previous.filter(|profile| profile.base_url == base && profile.auth == auth)
        .map(|profile| profile.credential.as_str())
        .ok_or_else(|| Error::new("providerCredential", "Enter a credential for this address and authentication method."))
}

fn get_profile<'a>(data: &'a Contents, id: &str) -> Result<&'a Profile> {
    data.profiles.get(id).ok_or_else(|| Error::new("conflict", "The provider profile changed. Reload the list."))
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

fn validate_credential(credential: &str) -> Result<()> {
    if credential.is_empty() || credential.len() > 8192 || !credential.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::new("providerCredential", "Enter a credential without spaces or control characters (at most 8192 bytes)."));
    }
    Ok(())
}

pub fn valid_model_id(model: &str) -> bool {
    !model.is_empty() && model.len() <= 256 && model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:/+@[]#~".contains(&b))
}

fn validate_model(model: Option<&str>) -> Result<()> {
    if model.is_some_and(|id| !valid_model_id(id)) {
        return Err(invalid("Enter a model ID without spaces or leave it blank."));
    }
    Ok(())
}

fn resolved_base(value: Option<&str>, previous: Option<&Profile>) -> Result<Url> {
    let value = value.or_else(|| previous.map(|profile| profile.base_url.as_str()))
        .ok_or_else(|| Error::new("providerAddress", "Enter the gateway base URL."))?;
    checked_base(value)
}

fn normalized_base(url: &Url) -> &str {
    url.as_str().trim_end_matches('/')
}

fn models_endpoint(base: &Url) -> Result<Url> {
    Url::parse(&format!("{}/v1/models?limit=1000", normalized_base(base)))
        .map_err(|_| Error::new("providerAddress", "Invalid model-list address."))
}

fn checked_base(value: &str) -> Result<Url> {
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

fn invalid(message: &str) -> Error {
    Error::new("providerInvalid", message)
}
