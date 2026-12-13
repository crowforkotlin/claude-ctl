use crate::{
    Error, Kind, Result, Scope, json_patch, preview,
    providers::{self, Auth, Probe},
    view::{Document, View},
};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

const BASE: &str = "ANTHROPIC_BASE_URL";
const TOKEN: &str = "ANTHROPIC_AUTH_TOKEN";
const KEY: &str = "ANTHROPIC_API_KEY";
const LIMIT: usize = 1000;
const ALIASES: &[&str] = &["fable", "opus", "sonnet", "haiku", "opusplan"];
const OTHER_ROUTES: &[&str] = &[
    "ANTHROPIC_CUSTOM_HEADERS", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY", "CLAUDE_CODE_USE_ANTHROPIC_AWS",
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceModels {
    pub models: Vec<ModelChoice>,
    pub partial: bool,
    pub current_model: Option<String>,
    pub can_discover: bool,
    pub connection_source_id: Option<String>,
    pub issue: Option<Error>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

fn sources<'a>(view: &'a View, target: &Document) -> Result<Vec<&'a Document>> {
    if target.kind != Kind::Settings {
        return Err(Error::new("blocked", "Model choices are available only for settings files."));
    }
    let mut docs = Vec::new();
    for doc in view.settings() {
        docs.push(doc);
        if doc.id == target.id {
            return Ok(docs);
        }
    }
    Err(Error::new("blocked", "The selected settings source is unavailable."))
}

pub(crate) fn catalogue(view: &View, target: &Document, policy: Result<()>) -> Result<SourceModels> {
    target.assert_unchanged().map_err(|error| error.at(&target.path))?;
    let docs = sources(view, target)?;
    // Check credential echoes even when a lower source cannot currently be used
    // as a route. Never return routing or authentication values to the page.
    let credentials: Vec<&str> = view.settings().filter_map(|doc| doc.object().ok().flatten())
        .filter_map(|object| object.get("env").and_then(Value::as_object))
        .flat_map(|env| [TOKEN, KEY, "CLAUDE_CODE_OAUTH_TOKEN"].into_iter()
            .filter_map(|key| env.get(key).and_then(Value::as_str)))
        .filter(|credential| !credential.is_empty()).collect();
    let safe = |text: &str| !credentials.iter().any(|credential| text.contains(*credential));
    let current_model = target.object()?.and_then(|object| object.get("model"))
        .and_then(Value::as_str).filter(|id| preview::public_model_id(id) && safe(id)).map(str::to_owned);
    let mut models: Vec<ModelChoice> = Vec::new();
    let mut indices = BTreeMap::<String, usize>::new();
    let mut partial = false;
    let mut add = |id: &str, label: Option<&str>| {
        if !preview::public_model_id(id) || !safe(id) { return; }
        let label = label.filter(|label| preview::public_text(label) && safe(label)).map(str::to_owned);
        if let Some(&index) = indices.get(id) {
            if models[index].display_name.is_none() { models[index].display_name = label; }
        } else if models.len() < LIMIT {
            indices.insert(id.to_owned(), models.len());
            models.push(ModelChoice { id: id.to_owned(), display_name: label });
        } else {
            partial = true;
        }
    };
    if let Some(id) = &current_model { add(id, None); }
    // modelPicker is a whole-object lineup. Only user and managed files support
    // it; select the last accessible lineup up to the edited source.
    let mut picker = None;
    for doc in &docs {
        if matches!(doc.scope, Scope::User | Scope::Managed) && doc.assert_unchanged().is_ok()
            && let Some(value) = doc.object().ok().flatten().and_then(|object| object.get("modelPicker")) {
            picker = Some(value);
        }
    }
    if let Some(entries) = picker.and_then(|picker| picker.get("options")).and_then(Value::as_array) {
        for entry in entries {
            if let Some(id) = entry.get("model").and_then(Value::as_str) {
                add(id, entry.get("label").and_then(Value::as_str));
            }
        }
    }
    for alias in ALIASES { add(alias, None); }
    let connection = policy.and_then(|_| connection(view, target));
    let (can_discover, connection_source_id, issue) = match connection {
        Ok((_, id)) => (true, Some(id), None),
        Err(error) => (false, None, Some(error)),
    };
    Ok(SourceModels { models, partial, current_model, can_discover, connection_source_id, issue })
}

pub(crate) fn prepare(view: &View, target: &Document) -> Result<Probe> {
    connection(view, target).map(|(probe, _)| probe)
}

fn connection(view: &View, target: &Document) -> Result<(Probe, String)> {
    let docs = sources(view, target)?;
    // An administrator's route or login requirements can supersede this file.
    // Do not probe an ignored user route or synthesize custom authentication.
    for doc in view.settings().filter(|doc| doc.scope == Scope::Managed) {
        doc.assert_unchanged().map_err(|error| error.at(&doc.path))?;
        if let Some(object) = doc.object()? {
            assert_paths(doc)?;
            for key in ["forceLoginMethod", "forceLoginOrgUUID", "forceLoginGatewayUrl", "apiKeyHelper", "customHeadersHelper"] {
                if supplied(object.get(key)) { return Err(unavailable(doc, key)); }
            }
            if let Some(allowed) = object.get("allowedProviders")
                && !allowed.as_array().is_some_and(|items| items.iter().any(|value| value.as_str() == Some("customEndpoint"))) {
                return Err(unavailable(doc, "allowedProviders"));
            }
            if doc.id != target.id && let Some(env) = object.get("env") {
                if !env.is_object() { return Err(unavailable(doc, "env")); }
                for key in [BASE, TOKEN, KEY].into_iter().chain(OTHER_ROUTES.iter().copied()) {
                    let disabled = key.starts_with("CLAUDE_CODE_USE_") && env.get(key).and_then(Value::as_str) == Some("0");
                    if (matches!(key, BASE | TOKEN | KEY) && env.get(key).is_some()) || (supplied(env.get(key)) && !disabled) {
                        return Err(unavailable(doc, key));
                    }
                }
            }
        }
    }
    let mut route = None;
    for doc in docs {
        doc.assert_unchanged().map_err(|error| error.at(&doc.path))?;
        let Some(object) = doc.object()? else { continue; };
        assert_paths(doc)?;
        for key in ["apiKeyHelper", "customHeadersHelper"] {
            if supplied(object.get(key)) { return Err(unavailable(doc, key)); }
        }
        let Some(value) = object.get("env") else { continue; };
        let env = value.as_object().ok_or_else(|| unavailable(doc, "env"))?;
        for &key in OTHER_ROUTES {
            let disabled = key.starts_with("CLAUDE_CODE_USE_") && env.get(key).and_then(Value::as_str) == Some("0");
            if supplied(env.get(key)) && !disabled { return Err(unavailable(doc, key)); }
        }
        if [BASE, TOKEN, KEY].iter().all(|key| !env.contains_key(*key)) { continue; }
        // Inherit a complete connection, never a credential from one file and
        // a URL from another. A partial override must be resolved explicitly.
        let base = env.get(BASE).and_then(Value::as_str).filter(|text| !text.trim().is_empty())
            .ok_or_else(|| unavailable(doc, BASE))?;
        let (auth, credential) = match (env.get(TOKEN), env.get(KEY)) {
            (Some(value), None) => (Auth::Bearer, value.as_str()),
            (None, Some(value)) => (Auth::ApiKey, value.as_str()),
            _ => return Err(unavailable(doc, "env.ANTHROPIC_AUTH_TOKEN / env.ANTHROPIC_API_KEY")),
        };
        let credential = credential.ok_or_else(|| unavailable(doc, "env.ANTHROPIC_AUTH_TOKEN / env.ANTHROPIC_API_KEY"))?;
        providers::validate_credential(credential).map_err(|error| error.at(&doc.path))?;
        let base = providers::checked_base(base).map_err(|error| error.at(&doc.path))?;
        if base.as_str().contains(credential) {
            return Err(unavailable(doc, BASE));
        }
        let endpoint = providers::models_endpoint(&base).map_err(|error| error.at(&doc.path))?;
        route = Some((Probe { endpoint, auth, credential: credential.to_owned() }, doc.id.clone()));
    }
    route.ok_or_else(|| Error::new("modelDiscovery", "No complete native gateway URL and credential were found. Use configured entries or enter a model ID.").at(&target.path))
}

fn assert_paths(doc: &Document) -> Result<()> {
    let mut paths: Vec<Vec<String>> = [BASE, TOKEN, KEY].into_iter().chain(OTHER_ROUTES.iter().copied())
        .map(|key| vec!["env".into(), key.into()]).collect();
    paths.extend(["apiKeyHelper", "customHeadersHelper", "forceLoginMethod", "forceLoginOrgUUID", "forceLoginGatewayUrl", "allowedProviders"]
        .into_iter().map(|key| vec![key.into()]));
    if let Some(text) = doc.provider_text()? {
        json_patch::assert_unique_object_paths(text, &paths.iter().map(Vec::as_slice).collect::<Vec<_>>())
            .map_err(|error| error.at(&doc.path))?;
    }
    Ok(())
}

fn supplied(value: Option<&Value>) -> bool {
    value.is_some_and(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()))
}

fn unavailable(doc: &Document, field: &str) -> Error {
    Error::new("modelDiscovery", format!("Cannot safely determine the native model gateway. Review {field} in this file; no request was sent.")).at(&doc.path)
}
