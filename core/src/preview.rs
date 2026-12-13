use crate::{
    Kind, Scope,
    paths::Roots,
    schema::{self, Merge},
    view::{Document, Loaded, View},
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;

const MASK: &str = "••••••";

fn token_like(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "api_key",
        "api-key",
        "apikey",
        "secret",
        "token",
        "password",
        "credential",
        "authorization",
        "bearer ",
        "sk-",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "eyj",
        "akia",
        "private key",
    ]
    .iter()
    .any(|hint| lower.contains(hint))
}

fn masked_tree(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(masked_tree).collect()),
        Value::Object(obj) => Value::Object(
            obj.iter()
                .map(|(k, v)| (k.clone(), masked_tree(v)))
                .collect(),
        ),
        Value::Null => Value::Null,
        _ => Value::String(MASK.into()),
    }
}

pub(crate) fn public_model_id(text: &str) -> bool {
    crate::providers::valid_model_id(text) && !token_like(text)
}

pub(crate) fn public_text(text: &str) -> bool {
    text.len() <= 120
        && !token_like(text)
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "_-. []()|*:/".contains(c))
}

// Expose only validated context controls and recognized effort overrides from
// env. Unknown values, credentials, and routing remain masked.
fn public_setting_env(key: &str, value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    match key {
        "CLAUDE_CODE_EFFORT_LEVEL" => schema::EFFORT_OVERRIDE.contains(&text),
        "CLAUDE_CODE_MAX_CONTEXT_TOKENS" => {
            !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
                && text.parse::<u64>().is_ok_and(|number| (1..=9_007_199_254_740_991).contains(&number))
        }
        "CLAUDE_CODE_AUTO_COMPACT_WINDOW" => {
            let (number, multiplier) = match text.as_bytes().last() {
                Some(b'k' | b'K') => (&text[..text.len() - 1], 1_000_u64),
                Some(b'm' | b'M') => (&text[..text.len() - 1], 1_000_000_u64),
                _ => (text, 1_u64),
            };
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
                && number.parse::<u64>().ok().and_then(|number| number.checked_mul(multiplier))
                    .is_some_and(|number| (100_000..=9_007_199_254_740_991).contains(&number))
        }
        "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE" => {
            !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
                && text.parse::<u64>().is_ok_and(|number| (1..=100).contains(&number))
        }
        "DISABLE_COMPACT" | "DISABLE_AUTO_COMPACT" | "CLAUDE_CODE_DISABLE_1M_CONTEXT"
        | "CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT" => matches!(text, "0" | "1"),
        _ => false,
    }
}

fn setting_value(def: &schema::Definition, value: &Value) -> Value {
    if def.key == "env" {
        return value.as_object().map_or_else(|| masked_tree(value), |fields| {
            Value::Object(fields.iter().map(|(key, field)| {
                (key.clone(), if public_setting_env(key, field) { field.clone() } else { masked_tree(field) })
            }).collect())
        });
    }
    if def.key == "modelSettings" {
        return value.as_object().map_or_else(|| masked_tree(value), |models| {
            Value::Object(models.iter().map(|(model, settings)| {
                let shown = settings.as_object().map_or_else(|| masked_tree(settings), |fields| {
                    Value::Object(fields.iter().map(|(key, field)| {
                        (key.clone(), if key == "autoCompactWindow" && schema::valid_compact_window(field) {
                            field.clone()
                        } else {
                            masked_tree(field)
                        })
                    }).collect())
                });
                (model.clone(), shown)
            }).collect())
        });
    }
    if def.key == "hooks" {
        return value.as_object().map_or_else(|| masked_tree(value), |obj| {
            Value::Object(obj.iter().map(|(event, groups)| {
                let groups = groups.as_array().map_or_else(|| masked_tree(groups), |items| Value::Array(items.iter().map(|item| {
                    item.as_object().map_or_else(|| masked_tree(item), |group| {
                        Value::Object(group.iter().map(|(key, v)| {
                            let entry = match key.as_str() {
                                "matcher" if v.as_str().is_some_and(public_text) => v.clone(),
                                "hooks" => v.as_array().map_or_else(|| masked_tree(v), |actions| Value::Array(actions.iter().map(|action| {
                                    action.as_object().map_or_else(|| masked_tree(action), |obj| {
                                        Value::Object(obj.iter().map(|(k, v)| {
                                            (k.clone(), if k == "type" && v.as_str().is_some_and(|s| schema::HOOK_TYPES.contains(&s)) { v.clone() } else { masked_tree(v) })
                                        }).collect())
                                    })
                                }).collect())),
                                _ => masked_tree(v),
                            };
                            (key.clone(), entry)
                        }).collect())
                    })
                }).collect()));
                (event.clone(), groups)
            }).collect())
        });
    }
    match def.kind {
        schema::Kind::String | schema::Kind::Enum => {
            if value.as_str().is_some_and(public_text) {
                value.clone()
            } else {
                masked_tree(value)
            }
        }
        schema::Kind::Attribution if value.as_bool() == Some(false) => value.clone(),
        schema::Kind::Attribution => value.as_object().map_or_else(
            || masked_tree(value),
            |fields| {
                Value::Object(
                    fields
                        .iter()
                        .map(|(key, field)| {
                            let shown = match key.as_str() {
                                "commit" | "pr" if field.as_str() == Some("") => field.clone(),
                                "sessionUrl" if field.is_boolean() => field.clone(),
                                _ => masked_tree(field),
                            };
                            (key.clone(), shown)
                        })
                        .collect(),
                )
            },
        ),
        schema::Kind::Boolean if value.is_boolean() => value.clone(),
        schema::Kind::Integer if value.is_number() => value.clone(),
        schema::Kind::Strings
            if matches!(
                def.key,
                "fallbackModel" | "enabledMcpjsonServers" | "disabledMcpjsonServers"
            ) =>
        {
            value.as_array().map_or_else(
                || masked_tree(value),
                |values| {
                    Value::Array(
                        values
                            .iter()
                            .map(|v| {
                                if v.as_str().is_some_and(public_text) {
                                    v.clone()
                                } else {
                                    masked_tree(v)
                                }
                            })
                            .collect(),
                    )
                },
            )
        }
        schema::Kind::Rules => value.as_array().map_or_else(
            || masked_tree(value),
            |values| {
                Value::Array(
                    values
                        .iter()
                        .map(|v| {
                            v.as_str()
                                .map_or_else(|| masked_tree(v), |s| Value::String(rule_display(s)))
                        })
                        .collect(),
                )
            },
        ),
        _ => masked_tree(value),
    }
}

pub(crate) fn masked(kind: Kind, obj: &Map<String, Value>) -> Map<String, Value> {
    obj.iter()
        .map(|(k, v)| {
            let shown = if kind == Kind::Mcp {
                v.as_object().map_or_else(
                    || masked_tree(v),
                    |entry| {
                        Value::Object(
                            entry
                                .iter()
                                .map(|(k, v)| {
                                    let view =
                                        if k == "type" && v.as_str().is_some_and(valid_transport) {
                                            v.clone()
                                        } else {
                                            masked_tree(v)
                                        };
                                    (k.clone(), view)
                                })
                                .collect(),
                        )
                    },
                )
            } else if k == "permissions" {
                v.as_object().map_or_else(
                    || masked_tree(v),
                    |perms| {
                        Value::Object(
                            perms
                                .iter()
                                .map(|(name, value)| {
                                    let key = format!("permissions.{name}");
                                    let shown = schema::DEFINITIONS
                                        .iter()
                                        .find(|d| d.key == key)
                                        .map_or_else(
                                            || masked_tree(value),
                                            |d| setting_value(d, value),
                                        );
                                    (name.clone(), shown)
                                })
                                .collect(),
                        )
                    },
                )
            } else {
                schema::DEFINITIONS
                    .iter()
                    .find(|d| d.key == k)
                    .map_or_else(|| masked_tree(v), |d| setting_value(d, v))
            };
            (k.clone(), shown)
        })
        .collect()
}

#[derive(Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Trust {
    Trusted,
    ParentRecorded,
    NotRecorded,
    Unknown,
}

pub(crate) fn trust(view: &View, roots: &Roots) -> Trust {
    let Some(key) = &view.project.state_key else {
        return Trust::Unknown;
    };
    if view.project.launch == roots.home {
        return Trust::Unknown;
    }
    let state = match &*view.state {
        Loaded::Present(_, state) => state,
        Loaded::Missing => return Trust::NotRecorded,
        Loaded::Failed(_) => return Trust::Unknown,
    };
    let Some(projects) = state.get("projects") else {
        return Trust::NotRecorded;
    };
    if !projects.is_object() {
        return Trust::Unknown;
    }
    match recorded_trust(projects, key) {
        Trust::NotRecorded if view.project.git_root.is_none() => {
            for parent in view
                .project
                .launch
                .ancestors()
                .skip(1)
                .filter(|p| *p != roots.home)
            {
                match parent
                    .to_str()
                    .map_or(Trust::Unknown, |key| recorded_trust(projects, key))
                {
                    Trust::Trusted => return Trust::ParentRecorded,
                    Trust::Unknown => return Trust::Unknown,
                    _ => (),
                }
            }
            Trust::NotRecorded
        }
        status => status,
    }
}

fn recorded_trust(projects: &Value, key: &str) -> Trust {
    let Some(entry) = projects.get(key) else {
        return Trust::NotRecorded;
    };
    if !entry.is_object() {
        return Trust::Unknown;
    }
    match entry.get("hasTrustDialogAccepted") {
        Some(Value::Bool(true)) => Trust::Trusted,
        None | Some(Value::Bool(false)) => Trust::NotRecorded,
        _ => Trust::Unknown,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingPreview {
    key: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<Value>,
    origins: Vec<String>,
    uncertain: bool,
}

pub(crate) fn settings(view: &View, roots: &Roots, trust: Trust) -> Vec<SettingPreview> {
    let incomplete = view.incomplete_settings();
    schema::DEFINITIONS
        .iter()
        .filter(|d| {
            d.page == schema::Page::Settings
                || (d.page == schema::Page::Permissions && d.kind != schema::Kind::Rules)
        })
        .map(|def| {
            let mut uncertain = incomplete;
            let mut values = Vec::new();
            for doc in view.settings() {
                if let Some(value) = doc.file.value().and_then(|v| schema::at(v, def.key)) {
                    if !schema::valid(def, value, doc.scope) {
                        uncertain = true;
                        continue;
                    }
                    if def.key == "permissions.additionalDirectories" {
                        if trust == Trust::Unknown && !grant_applies(view, roots, doc, trust) {
                            uncertain = true;
                        }
                        if !grant_applies(view, roots, doc, trust) {
                            continue;
                        }
                    }
                    values.push((doc, value));
                }
            }
            let mut origins = Vec::new();
            let value = match def.merge {
                Merge::Replace => values.last().map(|(doc, v)| {
                    origins.push(doc.id.clone());
                    (*v).clone()
                }),
                Merge::MinEffort => {
                    let min = values.iter().map(|(_, v)| effort_rank(v)).min();
                    values
                        .into_iter()
                        .filter(|(_, v)| effort_rank(v) == min.unwrap_or(usize::MAX))
                        .fold(None, |_, (doc, v)| {
                            origins.push(doc.id.clone());
                            Some(v.clone())
                        })
                }
                Merge::TrueWins => {
                    let any_true = values
                        .iter()
                        .any(|(_, value)| value.as_bool() == Some(true));
                    origins.extend(
                        values
                            .iter()
                            .filter(|(_, value)| value.as_bool() == Some(any_true))
                            .map(|(doc, _)| doc.id.clone()),
                    );
                    (!values.is_empty()).then(|| Value::Bool(any_true))
                }
                Merge::Append => {
                    origins.extend(values.iter().map(|(doc, _)| doc.id.clone()));
                    // Show source files only for path lists. CLI resolves paths and removes duplicates.
                    None
                }
                Merge::PerModel | Merge::Unknown => {
                    origins.extend(values.iter().map(|(doc, _)| doc.id.clone()));
                    // Unknown merge rules or an unknown session model allow only source attribution.
                    None
                }
                _ => None,
            }
            .map(|v| setting_value(def, &v));
            SettingPreview {
                key: def.key,
                value,
                origins,
                uncertain,
            }
        })
        .collect()
}

fn effort_rank(v: &Value) -> usize {
    ["low", "medium", "high", "xhigh", "max"]
        .iter()
        .position(|s| v.as_str() == Some(*s))
        .unwrap_or(usize::MAX)
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum RuleStatus {
    Included,
    NeedsTrust,
    Unknown,
    ManagedOnly,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PermissionRow {
    source_id: String,
    decision: &'static str,
    index: usize,
    rule: String,
    status: RuleStatus,
}

pub(crate) fn permissions(view: &View, roots: &Roots, trust: Trust) -> Vec<PermissionRow> {
    let managed_only = managed_bool(view, "allowManagedPermissionRulesOnly");
    let incomplete = view.incomplete_settings();
    let mut rows = Vec::new();
    for decision in ["deny", "ask", "allow"] {
        for doc in view.settings().rev() {
            if let Some(items) = doc
                .file
                .value()
                .and_then(|v| v.get("permissions"))
                .and_then(|v| v.get(decision))
                .and_then(Value::as_array)
            {
                for (index, value) in items.iter().enumerate() {
                    let rule = value.as_str().unwrap_or_default();
                    let status = if !schema::permission_rule(rule) {
                        RuleStatus::Unknown
                    } else if managed_only && doc.scope != Scope::Managed {
                        RuleStatus::ManagedOnly
                    } else if incomplete {
                        RuleStatus::Unknown
                    } else if decision == "allow" && !grant_applies(view, roots, doc, trust) {
                        if trust == Trust::Unknown {
                            RuleStatus::Unknown
                        } else {
                            RuleStatus::NeedsTrust
                        }
                    } else {
                        RuleStatus::Included
                    };
                    rows.push(PermissionRow {
                        source_id: doc.id.clone(),
                        decision,
                        index,
                        rule: rule_display(rule),
                        status,
                    });
                }
            }
        }
    }
    rows
}

fn grant_applies(view: &View, roots: &Roots, doc: &Document, trust: Trust) -> bool {
    match doc.scope {
        Scope::User | Scope::Managed => true,
        Scope::Project => trust == Trust::Trusted,
        Scope::LegacyLocal => trust == Trust::Trusted || trust == Trust::ParentRecorded,
        Scope::Local => {
            trust == Trust::Trusted
                || trust == Trust::ParentRecorded
                || view.project.config_home(roots)
        }
    }
}

fn rule_display(rule: &str) -> String {
    if rule.is_empty() {
        return MASK.into();
    }
    if let Some((tool, _)) = rule.split_once('(') {
        if matches!(tool, "Read" | "Edit" | "Write" | "Glob" | "Grep") && public_text(rule) {
            return rule.to_owned();
        }
        if !tool.is_empty() && public_text(tool) {
            return format!("{tool}({MASK})");
        }
    } else if public_text(rule) {
        return rule.to_owned();
    }
    MASK.into()
}

fn managed_bool(view: &View, key: &str) -> bool {
    view.settings()
        .rev()
        .filter(|d| d.scope == Scope::Managed)
        .find_map(|d| d.file.value()?.get(key)?.as_bool())
        .unwrap_or(false)
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum McpStatus {
    Configured,
    NeedsApproval,
    Rejected,
    Approved,
    Unknown,
    Shadowed,
    ManagedOnly,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct McpRow {
    name: String,
    source_id: String,
    transport: String,
    summary: String,
    status: McpStatus,
    selected: bool,
}

pub(crate) fn mcp(view: &View, roots: &Roots, trust: Trust) -> Vec<McpRow> {
    let file = view.docs.iter().find(|d| d.id == "managed-mcp");
    let dedicated = file.is_some_and(|d| matches!(&*d.file, Loaded::Present(_, _)));
    let uncertain = view.incomplete_settings()
        || view
            .docs
            .iter()
            .filter(|d| d.kind == Kind::Mcp)
            .any(|d| d.object().is_err());
    let mut winners = HashMap::new();
    for doc in view
        .docs
        .iter()
        .filter(|d| d.kind == Kind::Mcp && (!dedicated || d.scope == Scope::Managed))
    {
        if let Ok(Some(entries)) = doc.object() {
            for name in entries.keys() {
                winners.insert(name, doc.id.as_str());
            }
        }
    }
    let mut rows = Vec::new();
    for doc in view.docs.iter().filter(|d| d.kind == Kind::Mcp) {
        if let Ok(Some(entries)) = doc.object() {
            for (name, value) in entries {
                let selected = winners.get(name) == Some(&doc.id.as_str());
                let valid = schema::mcp_name(name) && schema::validate_mcp(value).is_ok();
                let status = if dedicated && doc.scope != Scope::Managed {
                    McpStatus::ManagedOnly
                } else if !selected {
                    McpStatus::Shadowed
                } else if !valid {
                    McpStatus::Unknown
                } else if doc.scope == Scope::Project {
                    project_approval(view, roots, trust, name, uncertain)
                } else {
                    McpStatus::Configured
                };
                let transport = value
                    .get("type")
                    .map(|v| v.as_str().filter(|s| valid_transport(s)).unwrap_or("?"))
                    .unwrap_or(if value.get("command").is_some() {
                        "stdio"
                    } else {
                        "?"
                    });
                rows.push(McpRow {
                    name: name.clone(),
                    source_id: doc.id.clone(),
                    transport: transport.into(),
                    summary: mcp_summary(value, transport),
                    selected,
                    status,
                });
            }
        }
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name).then(b.selected.cmp(&a.selected)));
    rows
}

fn valid_transport(name: &str) -> bool {
    matches!(
        name,
        "stdio" | "http" | "sse" | "streamable-http" | "ws" | "sdk"
    )
}

fn mcp_summary(value: &Value, transport: &str) -> String {
    if transport == "stdio" {
        let name = value
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let label = if matches!(
            name,
            "npx"
                | "uvx"
                | "node"
                | "bun"
                | "deno"
                | "python"
                | "python3"
                | "docker"
                | "pnpm"
                | "npm"
                | "sh"
                | "bash"
        ) {
            name
        } else {
            MASK
        };
        let count = value
            .get("args")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        format!("{label}  ·  {count} args")
    } else if let Some(url) = value.get("url").and_then(Value::as_str) {
        let scheme = ["https://", "http://", "wss://", "ws://"]
            .into_iter()
            .find(|p| url.starts_with(p))
            .unwrap_or_default();
        format!("{scheme}{MASK}")
    } else {
        "—".into()
    }
}

fn named(value: Option<&Value>, name: &str) -> bool {
    value
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(name)))
}

fn project_approval(
    view: &View,
    roots: &Roots,
    trust: Trust,
    name: &str,
    uncertain: bool,
) -> McpStatus {
    let mut allow_all = None;
    let mut any_allow_all = false;
    let mut explicitly_approved = false;
    for doc in view.settings() {
        if let Some(value) = doc.file.value() {
            if named(value.get("disabledMcpjsonServers"), name) {
                return McpStatus::Rejected;
            }
            if grant_applies(view, roots, doc, trust) {
                if let Some(v) = value
                    .get("enableAllProjectMcpServers")
                    .and_then(Value::as_bool)
                {
                    allow_all = Some(v);
                    any_allow_all |= v;
                }
                explicitly_approved |= named(value.get("enabledMcpjsonServers"), name);
            }
        }
    }
    let approve_all = if trust == Trust::Trusted {
        allow_all == Some(true)
    } else {
        any_allow_all
    };
    if uncertain || trust == Trust::Unknown {
        McpStatus::Unknown
    } else if explicitly_approved || approve_all {
        McpStatus::Approved
    } else {
        McpStatus::NeedsApproval
    }
}
