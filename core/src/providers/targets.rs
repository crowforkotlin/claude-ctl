use super::{
    API_KEY, AUTH_TOKEN, BASE_URL, Contents, EFFORT_ENV, Library, PlannedField, Profile, ROUTE_ENV,
    TargetAction, TargetPreview, check_size, get_profile, invalid,
    binding::{self, Binding, Field, Record, at, hash_bytes},
};
use crate::{
    ConflictReason, Error, Kind, Result, Scope, disk,
    json_patch::{self, Edit},
    view::{Document, View},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Edits = Vec<(Vec<String>, Option<String>)>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TargetSummary {
    source_id: String,
    profile_id: Option<String>,
    status: TargetStatus,
    pending: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum TargetStatus {
    Idle,
    Applied,
    ProfileChanged,
    Drift,
}

pub(super) fn summaries(data: &Contents, view: &View) -> Vec<TargetSummary> {
    view.settings().filter(|doc| matches!(doc.scope, Scope::User | Scope::Local))
        .map(|doc| {
            let record = doc.path.to_str().and_then(|key| data.applications.get(key));
            let (profile_id, status) = match record.map(|record| record.current(doc)).transpose() {
                Ok(Some(Some(binding))) => {
                    let selected = &data.profiles[&binding.profile_id];
                    let desired = selected.settings(doc.scope);
                    let object = doc.object().ok().flatten();
                    let matches = desired.iter().all(|(path, value)| at(object, path) == Some(value))
                        && binding.fields.iter().all(|field| desired.contains_key(&field.path));
                    (Some(binding.profile_id.clone()), if matches { TargetStatus::Applied } else { TargetStatus::ProfileChanged })
                }
                Ok(_) => (None, TargetStatus::Idle),
                Err(_) => (None, TargetStatus::Drift),
            };
            TargetSummary {
                source_id: doc.id.clone(), profile_id, status,
                pending: matches!(record, Some(Record::Pending { .. })),
            }
        }).collect()
}

struct Plan {
    before: Option<Binding>,
    after: Option<Binding>,
    edits: Edits,
    /// Paths that already had an unowned value and are being explicitly replaced
    /// or removed, including equal values being adopted.
    taken: BTreeSet<Vec<String>>,
}

impl Library {
    pub(crate) fn target_preview(&self, view: &View, doc: &Document, action: &TargetAction) -> Result<TargetPreview> {
        let plan = plan(self.current()?, view, doc, action)?;
        // Check the full patch now, including duplicate keys, writable status and validation.
        if !plan.edits.is_empty() {
            doc.prepare_provider(&plan.edits)?;
        }
        let mut fields: Vec<PlannedField> = plan.edits.iter()
            .map(|(path, value)| PlannedField {
                path: path.clone(), remove: value.is_none(), replace: plan.taken.contains(path),
            }).collect();
        // Equal existing values are adopted without editing the file, but the
        // user still needs to see that they become app-owned.
        for path in &plan.taken {
            if !plan.edits.iter().any(|(edited, _)| edited == path) {
                fields.push(PlannedField { path: path.clone(), remove: false, replace: true });
            }
        }
        Ok(TargetPreview {
            settings_path: (!plan.edits.is_empty()).then(|| doc.path.to_string_lossy().into_owned()),
            record_path: self.path.to_string_lossy().into_owned(),
            fields,
        })
    }

    pub(crate) fn update_target(&self, view: &View, doc: &Document, action: &TargetAction) -> Result<()> {
        let _lock = self.lock()?;
        let data = self.current()?;
        let Plan { before, after, edits, .. } = plan(data, view, doc, action)?;
        let key = target_key(doc)?;
        let active = after.as_ref().map(|binding| Record::Active { binding: binding.clone() });
        if edits.is_empty() {
            let updated = replace_record(data.text(), key, active.as_ref())?;
            return self.write(data, &updated);
        }

        let settings = doc.prepare_provider(&edits)?;
        let pending = Record::Pending {
            before, after,
            before_hash: doc.provider_text()?.map(|text| hash_bytes(text.as_bytes())),
            after_hash: hash_bytes(settings.as_bytes()),
        };
        let intent = replace_record(data.text(), key, Some(&pending))?;
        let finished = replace_record(&intent, key, active.as_ref())?;
        check_size(&finished)?;
        // These are separate atomic writes. On interruption, the record matches the
        // exact before/after file or is marked as drift; never replay a settings write.
        self.write(data, &intent)?;
        if let Err(error) = doc.save_provider(&settings) {
            // The native file was not replaced. Restore the prior record only if
            // the provider file still matches our intent.
            if self.finish_target(&intent, data.text()).is_err() {
                return Err(Error::new("providerInterrupted", format!(
                    "Settings were not written, and the provider record could not be finalized. Reload and review both files. {}", error.message
                )));
            }
            return Err(error);
        }
        // Settings already changed. If this fails, report the observed disk state
        // on reload rather than telling the user that no settings were saved.
        let _ = self.finish_target(&intent, &finished);
        Ok(())
    }

    fn finish_target(&self, intent: &str, finished: &str) -> Result<()> {
        disk::check_private(&self.path, false)?;
        let raw = disk::read(&self.path, super::STORE_LIMIT)?
            .filter(|raw| raw.text == intent)
            .ok_or_else(|| Error::conflict_because(ConflictReason::FileContents).at(&self.path))?;
        disk::store_private(&self.path, Some(&raw), finished)
    }
}

fn plan(data: &Contents, view: &View, doc: &Document, action: &TargetAction) -> Result<Plan> {
    let key = target_key(doc)?;
    doc.assert_unchanged().map_err(|error| error.at(&doc.path))?;
    let record = data.applications.get(key);
    match action {
        TargetAction::Finalize => {
            let record = record.filter(|record| matches!(record, Record::Pending { .. })).ok_or_else(binding::drift)?;
            return Ok(Plan { before: None, after: record.current(doc)?.cloned(), edits: vec![], taken: BTreeSet::new() });
        }
        TargetAction::Forget => {
            let record = record.ok_or_else(binding::drift)?;
            if record.current(doc).is_ok() {
                return Err(Error::new("providerInUse", "Disconnect a matching provider or finalize its record instead of forgetting it."));
            }
            return Ok(Plan { before: None, after: None, edits: vec![], taken: BTreeSet::new() });
        }
        TargetAction::Apply { .. } | TargetAction::Disconnect => (),
    }
    if !doc.writable()
        || view.settings().any(|other| other.path == doc.path && other.scope == Scope::Managed)
    {
        return Err(Error::new("blocked", "The settings file is not writable."));
    }
    let owned = record.map(|record| record.current(doc)).transpose()?.flatten();
    let object = doc.object()?;
    let TargetAction::Apply { id, replace_existing } = action else {
        let previous = owned.ok_or_else(binding::drift)?;
        return Ok(Plan {
            edits: previous.fields.iter().map(|field| (field.path.clone(), None)).collect(),
            before: Some(previous.clone()), after: None, taken: BTreeSet::new(),
        });
    };
    let profile = get_profile(data, id)?;
    let desired = profile.settings(doc.scope);
    check_routing(view, doc, profile)?;
    if let Some(text) = doc.provider_text()? {
        let paths = desired.keys().map(Vec::as_slice).collect::<Vec<_>>();
        json_patch::assert_unique_object_paths(text, &paths)?;
    }
    if record.is_none() && data.applications.len() >= binding::LIMIT {
        return Err(invalid("Disconnect a provider before adding another application record."));
    }
    let is_owned = |path: &[String]| owned.is_some_and(|b| b.fields.iter().any(|field| field.path.as_slice() == path));
    let mut edits = Vec::new();
    let mut taken = BTreeSet::new();
    // Existing routing fields are never adopted implicitly, even at the same
    // value. With explicit confirmation, replace them and record ownership;
    // an existing credential for the other authentication method is removed so
    // the file has exactly one route.
    for name in [BASE_URL, AUTH_TOKEN, API_KEY] {
        let path = env_path(name);
        if at(object, &path).is_some() && !is_owned(&path) {
            if !*replace_existing {
                return Err(existing(doc, &path));
            }
            if !desired.contains_key(&path) {
                taken.insert(path.clone());
                edits.push((path, None));
            }
        }
    }
    if let Some(binding) = owned {
        for field in &binding.fields {
            if !desired.contains_key(&field.path) {
                edits.push((field.path.clone(), None));
            }
        }
    }
    let mut fields = Vec::new();
    for (path, value) in desired {
        let old = at(object, &path);
        let ours = is_owned(&path);
        if !ours && old.is_some() {
            if !*replace_existing {
                if old != Some(&value) {
                    return Err(existing(doc, &path));
                }
                // An identical pre-existing preference (e.g. model) is not ours to undo.
                continue;
            }
            taken.insert(path.clone());
        }
        if old != Some(&value) {
            edits.push((path.clone(), Some(value.to_string())));
        }
        fields.push(Field::new(path, &value));
    }
    Ok(Plan {
        before: owned.cloned(), after: Some(Binding { profile_id: id.clone(), fields }), edits, taken,
    })
}

fn target_key(doc: &Document) -> Result<&str> {
    if doc.kind != Kind::Settings || !matches!(doc.scope, Scope::User | Scope::Local) {
        return Err(Error::new("blocked", "Use user or project-local settings only."));
    }
    doc.path.to_str().filter(|path| path.len() <= 16_384 && doc.path.is_absolute())
        .ok_or_else(|| Error::new("blocked", "Cannot record this settings path."))
}

fn replace_record(text: &str, key: &str, record: Option<&Record>) -> Result<String> {
    let path = ["applications".into(), key.into()];
    if let Some(record) = record {
        let raw = serde_json::to_string(record).map_err(|_| invalid("Cannot encode the provider record."))?;
        json_patch::patch(text, &path, Edit::Set(&raw))
    } else {
        json_patch::patch(text, &path, Edit::Remove)
    }
}

impl Profile {
    fn settings(&self, scope: Scope) -> BTreeMap<Vec<String>, Value> {
        let mut values = BTreeMap::from([
            (env_path(BASE_URL), json!(&self.base_url)),
            (env_path(self.auth.key()), json!(&self.credential)),
        ]);
        if let Some(default) = &self.model {
            values.insert(vec!["model".into()], json!(default));
        }
        if scope == Scope::User && self.force_max_effort {
            // `max` is a session-wide override, not a saved per-model default.
            values.insert(env_path(EFFORT_ENV), json!("max"));
        }
        if scope == Scope::User && !self.models.is_empty() {
            let mut options = Vec::new();
            for row in &self.models {
                let mut option = serde_json::Map::new();
                option.insert("model".into(), json!(&row.id));
                if let Some(label) = &row.label {
                    option.insert("label".into(), json!(label));
                }
                if let Some(model) = &row.behaves_as {
                    option.insert("behavesAs".into(), json!(model));
                }
                options.push(Value::Object(option));
                if let Some(key) = row.settings_key() {
                    for (field, value) in [
                        ("effortLevel", row.effort_level.as_ref().map(|value| json!(value))),
                        ("autoCompactWindow", row.auto_compact_window.clone()),
                    ] {
                        if let Some(value) = value {
                            values.insert(vec!["modelSettings".into(), key.into(), field.into()], value);
                        }
                    }
                }
            }
            values.insert(vec!["modelPicker".into()], json!({"options": options}));
        }
        values
    }
}

fn env_path(key: &str) -> Vec<String> {
    vec!["env".into(), key.into()]
}

fn check_routing(view: &View, target: &Document, profile: &Profile) -> Result<()> {
    // Settings iterate from user through project and local to managed. Higher
    // routes can replace the destination or credential; other scopes can add a
    // second credential. Neither is safe to leave unresolved.
    let check_effort = profile.force_max_effort && target.scope == Scope::User;
    let mut paths: Vec<Vec<String>> = ROUTE_ENV.iter().copied()
        .chain([BASE_URL, AUTH_TOKEN, API_KEY, "ANTHROPIC_MODEL"])
        .chain(check_effort.then_some(EFFORT_ENV))
        .map(env_path).collect();
    paths.extend(["apiKeyHelper", "customHeadersHelper", "forceLoginMethod", "forceLoginOrgUUID", "forceLoginGatewayUrl", "allowedProviders", "availableModels", "modelPicker", "model"]
        .into_iter().map(|key| vec![key.to_owned()]));
    let paths = paths.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut higher = false;
    for doc in view.settings() {
        let context = |error: Error| error.at(&doc.path);
        doc.assert_unchanged().map_err(&context)?;
        let object = doc.object().map_err(&context)?;
        if let Some(text) = doc.provider_text()? {
            json_patch::assert_unique_object_paths(text, &paths).map_err(&context)?;
        }
        if let Some(object) = object {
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
                if (profile.model.is_some() || (target.scope == Scope::User && !profile.models.is_empty()))
                    && object.contains_key("availableModels")
                {
                    return Err(routing(doc, "availableModels"));
                }
                if target.scope == Scope::User && !profile.models.is_empty() && object.contains_key("modelPicker") {
                    return Err(routing(doc, "modelPicker"));
                }
            }
            if higher && let Some(model) = profile.model.as_deref() && object.get("model").is_some_and(|v| v.as_str() != Some(model)) {
                return Err(routing(doc, "model"));
            }
            if let Some(vars) = object.get("env") {
                let vars = vars.as_object().ok_or_else(|| routing(doc, "env"))?;
                for &key in ROUTE_ENV {
                    let value = vars.get(key);
                    let disabled = key.starts_with("CLAUDE_CODE_USE_") && value.and_then(Value::as_str) == Some("0");
                    if supplied(value) && !disabled {
                        return Err(routing(doc, key));
                    }
                }
                if doc.id != target.id && supplied(vars.get(profile.auth.other())) {
                    return Err(routing(doc, profile.auth.other()));
                }
                if let Some(model) = profile.model.as_deref()
                    && supplied(vars.get("ANTHROPIC_MODEL"))
                    && vars.get("ANTHROPIC_MODEL").and_then(Value::as_str) != Some(model)
                {
                    return Err(routing(doc, "ANTHROPIC_MODEL"));
                }
                if higher {
                    if check_effort && vars.get(EFFORT_ENV).is_some_and(|value| value.as_str() != Some("max")) {
                        return Err(routing(doc, EFFORT_ENV));
                    }
                    for (key, new) in [(BASE_URL, profile.base_url.as_str()), (profile.auth.key(), profile.credential.as_str())] {
                        if vars.get(key).is_some_and(|current| current.as_str() != Some(new)) {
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
    Error::new("providerRouting", format!("Review {key} in {} before applying this provider.", doc.path.display())).at(&doc.path)
}

fn existing(doc: &Document, path: &[String]) -> Error {
    Error::new("providerExisting", format!("{} in {} already exists and is not controlled by this app. Nothing was overwritten.", path.join(" › "), doc.path.display()))
}
