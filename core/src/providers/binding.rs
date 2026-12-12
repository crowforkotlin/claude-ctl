use super::{API_KEY, AUTH_TOKEN, BASE_URL, EFFORT_ENV, canonical_key, invalid, valid_id};
use crate::{Error, Result, json_patch, view::Document};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub(super) const LIMIT: usize = 128;
pub(super) const MODEL_LIMIT: usize = 100;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Binding {
    pub profile_id: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Field {
    pub path: Vec<String>,
    hash: [u8; 32],
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(super) enum Record {
    Active { binding: Binding },
    Pending {
        before: Option<Binding>,
        after: Option<Binding>,
        before_hash: Option<[u8; 32]>,
        after_hash: [u8; 32],
    },
}

impl Record {
    pub fn validate(&self, known_profile: impl Fn(&str) -> bool) -> Result<()> {
        let (first, second) = self.options();
        if first.is_none() && second.is_none() {
            return Err(invalid("Invalid provider application record."));
        }
        for binding in first.into_iter().chain(second) {
            let mut paths = BTreeSet::new();
            if !valid_id(&binding.profile_id)
                || !known_profile(&binding.profile_id)
                || binding.fields.len() > MODEL_LIMIT * 2 + 5
                || !binding.fields.iter().all(|field| {
                    owned_path(&field.path)
                        && (!env_path(&field.path, EFFORT_ENV) || field.hash == hash_bytes(b"\"max\""))
                        && paths.insert(field.path.as_slice())
                })
                || !binding.fields.iter().any(|f| env_path(&f.path, BASE_URL))
                || binding.fields.iter().filter(|f| {
                    env_path(&f.path, AUTH_TOKEN) || env_path(&f.path, API_KEY)
                }).count() != 1
            {
                return Err(invalid("Invalid provider application record."));
            }
        }
        Ok(())
    }

    fn options(&self) -> (Option<&Binding>, Option<&Binding>) {
        match self {
            Self::Active { binding } => (Some(binding), None),
            Self::Pending { before, after, .. } => (before.as_ref(), after.as_ref()),
        }
    }

    pub fn references(&self, id: &str) -> bool {
        let (first, second) = self.options();
        first.into_iter().chain(second).any(|binding| binding.profile_id == id)
    }

    pub fn current<'a>(&'a self, doc: &Document) -> Result<Option<&'a Binding>> {
        let object = doc.object()?;
        match self {
            Self::Active { binding } => {
                if let Some(text) = doc.provider_text()? {
                    let paths = binding.fields.iter().map(|field| field.path.as_slice()).collect::<Vec<_>>();
                    json_patch::assert_unique_object_paths(text, &paths).map_err(|_| drift())?;
                }
                if binding.matches(object) { Ok(Some(binding)) } else { Err(drift()) }
            }
            Self::Pending { before, after, before_hash, after_hash } => {
                // After a crash, use the exact before/after file, not merely a partial
                // match. Active records only compare the fields the app owns.
                let hash = doc.provider_text()?.map(|text| hash_bytes(text.as_bytes()));
                if hash == Some(*after_hash) && after.as_ref().is_none_or(|b| b.matches(object)) {
                    Ok(after.as_ref())
                } else if hash == *before_hash && before.as_ref().is_none_or(|b| b.matches(object)) {
                    Ok(before.as_ref())
                } else {
                    Err(drift())
                }
            }
        }
    }
}

impl Binding {
    fn matches(&self, object: Option<&Map<String, Value>>) -> bool {
        self.fields.iter().all(|field| field.matches(object))
            && [AUTH_TOKEN, API_KEY].into_iter().all(|key| {
                self.fields.iter().any(|field| env_path(&field.path, key))
                    || object.and_then(|obj| obj.get("env")).and_then(|env| env.get(key)).is_none()
            })
    }
}

impl Field {
    pub fn new(path: Vec<String>, value: &Value) -> Self {
        Self { path, hash: digest(value) }
    }

    fn matches(&self, object: Option<&Map<String, Value>>) -> bool {
        at(object, &self.path).is_some_and(|value| digest(value) == self.hash)
    }
}

pub(super) fn at<'a>(object: Option<&'a Map<String, Value>>, path: &[String]) -> Option<&'a Value> {
    let (head, tail) = path.split_first()?;
    let mut value = object?.get(head)?;
    for part in tail {
        value = value.get(part)?;
    }
    Some(value)
}

fn digest(value: &Value) -> [u8; 32] {
    hash_bytes(value.to_string().as_bytes())
}

pub(super) fn hash_bytes(input: &[u8]) -> [u8; 32] {
    // Hashes are private change markers, not encryption or copies of credentials.
    let bytes = Sha256::digest(input);
    let mut hash = [0; 32];
    hash.copy_from_slice(&bytes);
    hash
}

fn env_path(path: &[String], key: &str) -> bool {
    matches!(path, [parent, field] if parent == "env" && field == key)
}

fn owned_path(path: &[String]) -> bool {
    match path {
        [field] => matches!(field.as_str(), "model" | "modelPicker"),
        [parent, field] => parent == "env" && matches!(field.as_str(), BASE_URL | AUTH_TOKEN | API_KEY | EFFORT_ENV),
        [parent, id, field] => parent == "modelSettings" && canonical_key(id).is_some()
            && matches!(field.as_str(), "effortLevel" | "autoCompactWindow"),
        _ => false,
    }
}

pub(super) fn drift() -> Error {
    Error::new("providerDrift", "Recorded provider fields no longer match this file. Review the native settings; the app will not overwrite or remove them.")
}
