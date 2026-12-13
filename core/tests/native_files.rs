use claude_ctl_core::{
    Change, Store,
    providers::{AddressInput, Auth, ProbeInput, ProfileChange, ProfileDraft, ProfileModel, TargetAction},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    home: PathBuf,
    config: PathBuf,
    state: PathBuf,
    policy: PathBuf,
    project: PathBuf,
    app: Store,
}
impl Fixture {
    fn new(alternate: bool) -> Self {
        let _dir = tempfile::tempdir().unwrap();
        let root = _dir.path();
        let home = root.join("home");
        let config = if alternate {
            root.join("isolated Claude")
        } else {
            home.join(".claude")
        };
        let state = if alternate {
            config.join(".claude.json")
        } else {
            home.join(".claude.json")
        };
        let policy = root.join("policy");
        let project = root.join("project");
        for dir in [&home, &config, &policy, &project] {
            fs::create_dir_all(dir).unwrap();
        }
        let app = Store::isolated(
            home.clone(),
            alternate.then(|| config.clone()),
            policy.clone(),
            project.clone(),
        )
        .unwrap();
        Self {
            _dir,
            home,
            config,
            state,
            policy,
            project,
            app,
        }
    }
    fn read(&mut self) -> (u64, Value) {
        let snapshot = self.app.inspect().unwrap();
        (snapshot.generation, serde_json::to_value(snapshot).unwrap())
    }
}

fn put(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
fn get(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}
fn read_json(path: &Path) -> Value {
    serde_json::from_str(&get(path)).unwrap()
}
fn source<'a>(snapshot: &'a Value, id: &str) -> &'a Value {
    snapshot["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap()
}
fn setting<'a>(snapshot: &'a Value, key: &str) -> &'a Value {
    snapshot["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .unwrap()
}
fn set(parts: &[&str], json: &str) -> Change {
    Change::Set {
        path: parts.iter().map(|s| s.to_string()).collect(),
        json: json.into(),
    }
}
fn append(parts: &[&str], json: &str) -> Change {
    Change::Append {
        path: parts.iter().map(|s| s.to_string()).collect(),
        json: json.into(),
    }
}
fn remove(parts: &[&str]) -> Change {
    Change::Remove {
        path: parts.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn settings_patch_only_changes_the_selected_scope_and_preserves_unknown_bytes() {
    let mut f = Fixture::new(true);
    let user = f.config.join("settings.json");
    let shared = f.project.join(".claude/settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let original = r#"{ "env" : { "MY_API_KEY" : "should-not-be-on-ipc" }, "model":"sonnet", "future": { "wide": 9007199254740993, "sig":1.00e-2 } }"#;
    put(&user, "{\"model\":\"haiku\"}");
    put(&shared, "{\"future\":true}");
    put(&local, original);
    put(&f.home.join(".claude/settings.json"), "{}");
    let (revision, snapshot) = f.read();
    assert_eq!(
        source(&snapshot, "user-settings")["path"],
        user.to_str().unwrap()
    );
    assert_eq!(
        setting(&snapshot, "model")["origins"],
        json!(["local-settings"])
    );
    assert!(!snapshot.to_string().contains("should-not-be-on-ipc"));
    let after = f
        .app
        .save(revision, "local-settings", &set(&["model"], "\"opus\""))
        .unwrap();
    assert_eq!(get(&local), original.replace("\"sonnet\"", "\"opus\""));
    assert_eq!(get(&user), "{\"model\":\"haiku\"}");
    assert_eq!(get(&shared), "{\"future\":true}");
    assert_eq!(get(&f.home.join(".claude/settings.json")), "{}");
    assert_eq!(
        f.app
            .reveal(after.generation, "local-settings", &[])
            .unwrap(),
        Some(get(&local))
    );
}

#[test]
fn settings_batches_validate_every_edit_before_one_write() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{ "autoCompactWindow":272000, "env" : { "ANTHROPIC_BASE_URL":"http://127.0.0.1:8080", "ANTHROPIC_AUTH_TOKEN":"fixture-magpie-secret", "CLAUDE_CODE_MAX_CONTEXT_TOKENS":"1000000" }, "future": { "wide":9007199254740993, "sig":1.00e-2 } }"#;
    put(&path, original);
    let (generation, _) = f.read();
    let change = Change::Batch { changes: vec![
        set(&["autoCompactWindow"], "400000"),
        set(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"], r#""512000""#),
    ] };
    let saved = f.app.save(generation, "user-settings", &change).unwrap();
    assert_eq!(get(&path), original.replace("272000", "400000").replace(r#""1000000""#, r#""512000""#));
    let before = get(&path);
    let invalid = Change::Batch { changes: vec![
        set(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"], r#""200000""#),
        set(&["autoCompactWindow"], "99999"),
    ] };
    assert_eq!(f.app.save(saved.generation, "user-settings", &invalid).err().unwrap().code, "invalidValue");
    assert_eq!(get(&path), before);
    let removed = Change::Batch { changes: vec![
        remove(&["autoCompactWindow"]),
        remove(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"]),
    ] };
    f.app.save(saved.generation, "user-settings", &removed).unwrap();
    let data = read_json(&path);
    assert!(data.get("autoCompactWindow").is_none());
    assert!(data["env"].get("CLAUDE_CODE_MAX_CONTEXT_TOKENS").is_none());
    assert_eq!(data["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-magpie-secret");
    assert!(get(&path).contains(r#""sig":1.00e-2"#));
}

#[test]
fn settings_batches_reject_ambiguous_paths_and_unsupported_shapes() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let (generation, _) = f.read();
    let invalid = [
        Change::Batch { changes: vec![] },
        Change::Batch { changes: (0..33).map(|index| set(&[&format!("field{index}")], "true")).collect() },
        Change::Batch { changes: vec![set(&["env"], "{}"), set(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"], r#""200000""#)] },
        Change::Batch { changes: vec![set(&["model"], r#""sonnet""#), set(&["model"], r#""opus""#)] },
        Change::Batch { changes: vec![set(&[], "{}"), set(&["model"], r#""opus""#)] },
        Change::Batch { changes: vec![Change::Batch { changes: vec![set(&["model"], r#""opus""#)] }] },
    ];
    for change in invalid {
        assert_eq!(f.app.save(generation, "user-settings", &change).err().unwrap().code, "invalidValue");
        assert!(!path.exists());
    }
    let change = Change::Batch { changes: vec![
        set(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"], r#""1000000""#),
        set(&["autoCompactWindow"], "272000"),
    ] };
    let saved = f.app.save(generation, "user-settings", &change).unwrap();
    assert_eq!(read_json(&path)["env"]["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "1000000");
    assert_eq!(read_json(&path)["autoCompactWindow"], 272000);
    let mcp = Change::Batch { changes: vec![set(&["server"], r#"{"command":"npx"}"#)] };
    assert_eq!(f.app.save(saved.generation, "user-mcp", &mcp).err().unwrap().code, "blocked");
}

#[test]
fn context_preview_reads_magpie_applied_values_without_revealing_credentials() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{"autoCompactWindow":272000,"env":{"CLAUDE_CODE_MAX_CONTEXT_TOKENS":"1000000","CLAUDE_CODE_AUTO_COMPACT_WINDOW":"400k","CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":"100","CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT":"1","DISABLE_AUTO_COMPACT":"0","ANTHROPIC_AUTH_TOKEN":"fixture-auth-secret","OTHER_CONTEXT":"fixture-private-value"}}"#;
    put(&path, original);
    let (generation, snapshot) = f.read();
    let data = &source(&snapshot, "user-settings")["data"];
    assert_eq!(data["autoCompactWindow"], 272000);
    assert_eq!(data["env"]["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "1000000");
    assert_eq!(data["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "400k");
    assert_eq!(data["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"], "100");
    assert_eq!(data["env"]["CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT"], "1");
    assert_eq!(data["env"]["DISABLE_AUTO_COMPACT"], "0");
    assert!(!snapshot.to_string().contains("fixture-auth-secret"));
    assert!(!snapshot.to_string().contains("fixture-private-value"));

    // Magpie or another editor can change the native file while the page is open.
    let external = original.replace(r#""1000000""#, r#""512000""#);
    put(&path, &external);
    let change = Change::Batch { changes: vec![
        set(&["autoCompactWindow"], "400000"),
        set(&["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"], r#""400000""#),
    ] };
    assert_eq!(f.app.save(generation, "user-settings", &change).err().unwrap().code, "conflict");
    assert_eq!(get(&path), external);
    let (_, reloaded) = f.read();
    assert_eq!(source(&reloaded, "user-settings")["data"]["env"]["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "512000");

    put(&path, r#"{"env":{"CLAUDE_CODE_MAX_CONTEXT_TOKENS":"fixture-hidden-context-secret","CLAUDE_CODE_AUTO_COMPACT_WINDOW":"fixture-hidden-window-secret","DISABLE_COMPACT":"fixture-hidden-flag-secret"}}"#);
    let (_, masked) = f.read();
    assert!(!masked.to_string().contains("fixture-hidden-context-secret"));
    assert!(!masked.to_string().contains("fixture-hidden-window-secret"));
    assert!(!masked.to_string().contains("fixture-hidden-flag-secret"));
}

#[test]
fn magpie_model_thresholds_are_visible_and_edited_without_replacing_model_settings() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{ "modelSettings": { "claude-opus-5-5": { "autoCompactWindow":922000, "effortLevel":"xhigh", "future":1.00e-2, "private":"fixture-model-secret" }, "claude-sonnet-5-5": { "autoCompactWindow":400000 }, "claude-haiku-5-5": { "autoCompactWindow":"auto" } }, "env": { "CLAUDE_CODE_MAX_CONTEXT_TOKENS":"1000000", "ANTHROPIC_AUTH_TOKEN":"fixture-route-secret", "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":"80" } }"#;
    put(&path, original);
    let (generation, snapshot) = f.read();
    let models = &source(&snapshot, "user-settings")["data"]["modelSettings"];
    assert_eq!(models["claude-opus-5-5"]["autoCompactWindow"], 922000);
    assert_eq!(models["claude-sonnet-5-5"]["autoCompactWindow"], 400000);
    assert_eq!(models["claude-haiku-5-5"]["autoCompactWindow"], "auto");
    assert!(source(&snapshot, "user-settings")["data"].get("autoCompactWindow").is_none());
    assert!(!snapshot.to_string().contains("fixture-model-secret"));
    assert!(!snapshot.to_string().contains("fixture-route-secret"));

    let saved = f.app.save(generation, "user-settings", &Change::Batch { changes: vec![
        set(&["modelSettings", "claude-opus-5-5", "autoCompactWindow"], r#""auto""#),
    ] }).unwrap();
    assert_eq!(get(&path), original.replace("922000", r#""auto""#));
    let saved = f.app.save(saved.generation, "user-settings", &Change::Batch { changes: vec![
        set(&["autoCompactWindow"], "272000"),
    ] }).unwrap();
    let actual = read_json(&path);
    assert_eq!(actual["modelSettings"]["claude-opus-5-5"]["autoCompactWindow"], "auto");
    assert_eq!(actual["modelSettings"]["claude-sonnet-5-5"]["autoCompactWindow"], 400000);
    assert_eq!(actual["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"], "80");
    assert!(get(&path).contains(r#""future":1.00e-2"#));

    // Numeric full-window declarations use native thresholds, not disable flags.
    f.app.save(saved.generation, "user-settings", &Change::Batch { changes: vec![
        set(&["modelSettings", "claude-opus-5-5", "autoCompactWindow"], "1000000"),
    ] }).unwrap();
    let actual = read_json(&path);
    assert_eq!(actual["modelSettings"]["claude-opus-5-5"]["autoCompactWindow"], 1000000);
    assert!(actual["env"].get("DISABLE_AUTO_COMPACT").is_none());
    assert!(actual.get("autoCompactEnabled").is_none());
    assert_eq!(actual["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-route-secret");
}

#[test]
fn legacy_compaction_override_is_removed_in_the_same_batch_as_the_selected_threshold() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"272k","CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":"80","ANTHROPIC_AUTH_TOKEN":"fixture-route"},"modelSettings":{"claude-opus-5-5":{"autoCompactWindow":400000,"effortLevel":"xhigh"},"claude-sonnet-5-5":{"autoCompactWindow":200000}}}"#;
    put(&path, original);
    let (generation, _) = f.read();
    f.app.save(generation, "user-settings", &Change::Batch { changes: vec![
        set(&["modelSettings", "claude-opus-5-5", "autoCompactWindow"], "512000"),
        remove(&["env", "CLAUDE_CODE_AUTO_COMPACT_WINDOW"]),
    ] }).unwrap();
    let actual = read_json(&path);
    assert!(actual["env"].get("CLAUDE_CODE_AUTO_COMPACT_WINDOW").is_none());
    assert_eq!(actual["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"], "80");
    assert_eq!(actual["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-route");
    assert_eq!(actual["modelSettings"]["claude-opus-5-5"]["autoCompactWindow"], 512000);
    assert_eq!(actual["modelSettings"]["claude-opus-5-5"]["effortLevel"], "xhigh");
    assert_eq!(actual["modelSettings"]["claude-sonnet-5-5"]["autoCompactWindow"], 200000);
}

#[test]
fn compaction_edit_preserves_unrecognized_unchanged_model_preferences() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{"modelSettings":{"claude-opus-5-5":{"effortLevel":"future-effort","maxEffortLevel":"future-cap","autoCompactWindow":400000,"future":9007199254740993}}}"#;
    put(&path, original);
    let (generation, _) = f.read();
    let saved = f.app.save(generation, "user-settings", &Change::Batch { changes: vec![
        set(&["modelSettings", "claude-opus-5-5", "autoCompactWindow"], "512000"),
    ] }).unwrap();
    assert_eq!(get(&path), original.replace("400000", "512000"));
    let before = get(&path);
    for change in [
        set(&["modelSettings", "claude-opus-5-5", "effortLevel"], r#""max""#),
        set(&["modelSettings", "claude-opus-5-5", "maxEffortLevel"], r#""invalid-cap""#),
        set(&["modelSettings", "claude-opus-5-5", "autoCompactWindow"], "99999"),
    ] {
        assert_eq!(f.app.save(saved.generation, "user-settings", &change).err().unwrap().code, "invalidValue");
        assert_eq!(get(&path), before);
    }
}

#[test]
fn native_model_choices_keep_credentials_and_addresses_out_of_the_response() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let credential = ["fixture", "native", "718"].join("-");
    let original = json!({
        "model": "any/current-v2",
        "modelPicker": {"options": [
            {"model": "any/fast#v2", "label": "快速模型"},
            {"model": "any/current-v2", "label": "Current"},
            {"model": format!("any/{credential}")},
            {"model": "any/other", "label": format!("prefix {credential} suffix")}
        ]},
        "env": {"ANTHROPIC_BASE_URL": "http://127.0.0.1:3210", "ANTHROPIC_AUTH_TOKEN": credential.clone()},
        "future": 0.01
    }).to_string();
    put(&path, &original);
    let (generation, _) = f.read();
    let native = serde_json::to_value(f.app.source_models(generation, "user-settings").unwrap()).unwrap();
    assert_eq!(native["currentModel"], "any/current-v2");
    assert_eq!(native["canDiscover"], true);
    assert_eq!(native["connectionSourceId"], "user-settings");
    assert_eq!(native["models"][0], json!({"id":"any/current-v2","displayName":"Current"}));
    assert!(native["models"].as_array().unwrap().iter().any(|model| model["id"] == "any/fast#v2" && model["displayName"] == "快速模型"));
    assert!(!native.to_string().contains(&credential));
    assert!(!native.to_string().contains("127.0.0.1"));
    let probe = f.app.prepare_source_model_probe(generation, "user-settings").unwrap();
    assert_eq!(probe.endpoint.as_str(), "http://127.0.0.1:3210/v1/models?limit=1000");
    assert!(matches!(probe.auth, Auth::Bearer));
    assert_eq!(probe.credential, credential);
    assert_eq!(get(&path), original);
    assert!(!f.config.join("claude-ctl").exists());
}

#[test]
fn native_model_discovery_inherits_only_complete_connections() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let original = r#"{"env":{"ANTHROPIC_BASE_URL":"https://gateway.example.invalid","ANTHROPIC_API_KEY":"fixture-user-key"},"modelPicker":{"options":[{"model":"route/known"}]}}"#;
    put(&user, original);
    put(&local, "{}");
    let (generation, _) = f.read();
    let native = serde_json::to_value(f.app.source_models(generation, "local-settings").unwrap()).unwrap();
    assert_eq!(native["connectionSourceId"], "user-settings");
    assert!(native["models"].as_array().unwrap().iter().any(|model| model["id"] == "route/known"));
    let probe = f.app.prepare_source_model_probe(generation, "local-settings").unwrap();
    assert!(matches!(probe.auth, Auth::ApiKey));
    assert_eq!(probe.credential, "fixture-user-key");

    for partial in [
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://other.example.invalid"}}"#,
        r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"fixture-other-token"}}"#,
        r#"{"apiKeyHelper":"do-not-run-this-command"}"#,
    ] {
        put(&local, partial);
        let (generation, _) = f.read();
        let native = serde_json::to_value(f.app.source_models(generation, "local-settings").unwrap()).unwrap();
        assert_eq!(native["canDiscover"], false);
        assert_eq!(native["issue"]["code"], "modelDiscovery");
        assert!(!native.to_string().contains("fixture-user-key"));
        assert_eq!(f.app.prepare_source_model_probe(generation, "local-settings").err().unwrap().code, "modelDiscovery");
        assert_eq!(get(&local), partial);
        assert_eq!(get(&user), original);
    }
}

#[test]
fn native_model_probe_rejects_ambiguous_credentials_unsafe_urls_and_stale_files() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let cases = [
        (r#"{"env":{"ANTHROPIC_BASE_URL":"https://gateway.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-token","ANTHROPIC_API_KEY":"fixture-key"}}"#, "modelDiscovery"),
        (r#"{"env":{"ANTHROPIC_BASE_URL":"http://remote.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-token"}}"#, "providerAddress"),
        (r#"{"env":{"ANTHROPIC_BASE_URL":"https://gateway.example.invalid","ANTHROPIC_BASE_URL":"https://duplicate.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-token"}}"#, "blocked"),
        (r#"{"env":{"ANTHROPIC_BASE_URL":"https://gateway.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-token","CLAUDE_CODE_USE_BEDROCK":"1"}}"#, "modelDiscovery"),
    ];
    for (text, code) in cases {
        put(&path, text);
        let (generation, _) = f.read();
        let native = serde_json::to_value(f.app.source_models(generation, "user-settings").unwrap()).unwrap();
        assert_eq!(native["canDiscover"], false);
        assert_eq!(native["issue"]["code"], code);
        assert_eq!(f.app.prepare_source_model_probe(generation, "user-settings").err().unwrap().code, code);
        assert_eq!(get(&path), text);
    }
    put(&path, r#"{"env":{"ANTHROPIC_BASE_URL":"https://gateway.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-token"}}"#);
    let (generation, _) = f.read();
    put(&path, "{}");
    assert_eq!(f.app.source_models(generation, "user-settings").err().unwrap().code, "conflict");
    assert_eq!(f.app.prepare_source_model_probe(generation, "user-settings").err().unwrap().code, "conflict");
    let (generation, _) = f.read();
    put(&f.policy.join("managed-settings.json"), r#"{"allowedProviders":["firstParty"]}"#);
    let native = serde_json::to_value(f.app.source_models(generation, "user-settings").unwrap()).unwrap();
    assert_eq!(native["canDiscover"], false);
    assert_eq!(native["issue"]["code"], "conflict");
    let (generation, _) = f.read();
    assert_eq!(f.app.prepare_source_model_probe(generation, "user-settings").err().unwrap().code, "modelDiscovery");
}

#[test]
fn native_model_choices_are_bounded_and_do_not_read_login_state_as_gateway_credentials() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let options: Vec<_> = (0..1002).map(|index| json!({"model":format!("model-{index}")})).collect();
    put(&path, &json!({"modelPicker":{"options":options}}).to_string());
    put(&f.config.join(".credentials.json"), r#"{"accessToken":"fixture-login-secret"}"#);
    let (generation, _) = f.read();
    let native = serde_json::to_value(f.app.source_models(generation, "user-settings").unwrap()).unwrap();
    assert_eq!(native["models"].as_array().unwrap().len(), 1000);
    assert_eq!(native["partial"], true);
    assert_eq!(native["canDiscover"], false);
    assert!(!native.to_string().contains("fixture-login-secret"));
    assert_eq!(f.app.source_models(generation, "user-mcp").err().unwrap().code, "blocked");
}

#[test]
fn effort_override_supports_max_without_changing_saved_defaults_or_other_environment() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{"effortLevel":"high","modelSettings":{"claude-opus-5-5":{"effortLevel":"xhigh"}},"env":{"ANTHROPIC_AUTH_TOKEN":"fixture-route","CLAUDE_CODE_MAX_CONTEXT_TOKENS":"1000000"}}"#;
    put(&path, original);
    let (generation, _) = f.read();
    let saved = f.app.save(generation, "user-settings", &set(&["env", "CLAUDE_CODE_EFFORT_LEVEL"], r#""max""#)).unwrap();
    let snapshot = serde_json::to_value(&saved).unwrap();
    assert_eq!(source(&snapshot, "user-settings")["data"]["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "max");
    assert!(!snapshot.to_string().contains("fixture-route"));
    assert_eq!(read_json(&path)["effortLevel"], "high");
    assert_eq!(read_json(&path)["modelSettings"]["claude-opus-5-5"]["effortLevel"], "xhigh");
    for invalid in [
        set(&["effortLevel"], r#""max""#),
        set(&["modelSettings", "claude-opus-5-5", "effortLevel"], r#""max""#),
        set(&["env", "CLAUDE_CODE_EFFORT_LEVEL"], r#""unknown""#),
    ] {
        assert_eq!(f.app.save(saved.generation, "user-settings", &invalid).err().unwrap().code, "invalidValue");
    }
    f.app.save(saved.generation, "user-settings", &remove(&["env", "CLAUDE_CODE_EFFORT_LEVEL"])).unwrap();
    assert_eq!(read_json(&path), serde_json::from_str::<Value>(original).unwrap());
}

#[test]
fn attribution_changes_one_field_without_revealing_or_replacing_custom_text() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let original = r#"{ "attribution": { "commit": "fixture-private-attribution", "pr": "fixture-old-pr", "sessionUrl": true, "future": { "wide": 9007199254740993 } }, "includeCoAuthoredBy": false }"#;
    put(&path, original);
    let (generation, snapshot) = f.read();
    assert!(!snapshot.to_string().contains("fixture-private-attribution"));
    assert!(!snapshot.to_string().contains("fixture-old-pr"));
    assert_eq!(
        source(&snapshot, "user-settings")["data"]["attribution"]["sessionUrl"],
        true
    );

    let saved = f
        .app
        .save(generation, "user-settings", &set(&["attribution", "pr"], "\"\""))
        .unwrap();
    assert_eq!(get(&path), original.replace("\"fixture-old-pr\"", "\"\""));
    let saved_json = serde_json::to_value(&saved).unwrap();
    assert_eq!(source(&saved_json, "user-settings")["data"]["attribution"]["pr"], "");

    f.app
        .save(saved.generation, "user-settings", &remove(&["attribution", "pr"]))
        .unwrap();
    let data = read_json(&path);
    assert!(data["attribution"].get("pr").is_none());
    assert_eq!(data["attribution"]["commit"], "fixture-private-attribution");
    assert_eq!(data["attribution"]["future"]["wide"], 9007199254740993_u64);
    assert_eq!(data["includeCoAuthoredBy"], false);
}

#[test]
fn attribution_accepts_native_false_but_rejects_invalid_types() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let (generation, _) = f.read();
    let saved = f.app.save(generation, "user-settings", &set(&["attribution"], "false")).unwrap();
    let saved_json = serde_json::to_value(&saved).unwrap();
    assert_eq!(source(&saved_json, "user-settings")["data"]["attribution"], false);
    let before = get(&path);

    let invalid = [
        set(&["attribution"], "true"),
        set(&["attribution"], r#"{"commit":false}"#),
        set(&["attribution"], r#"{"pr":null}"#),
        set(&["attribution"], r#"{"sessionUrl":"false"}"#),
        set(&["attribution", "commit"], "\"\""),
    ];
    for edit in invalid {
        let error = f.app.save(saved.generation, "user-settings", &edit).err().unwrap();
        assert_eq!(error.code, "invalidValue");
        assert_eq!(get(&path), before);
    }
    let raw = r#"{"commit":"","pr":"","sessionUrl":false}"#;
    f.app.save(saved.generation, "user-settings", &set(&["attribution"], raw)).unwrap();
    assert_eq!(read_json(&path)["attribution"], serde_json::from_str::<Value>(raw).unwrap());
}

#[test]
fn plans_path_and_spinner_verbs_validate_only_when_edited() {
    let mut f = Fixture::new(false);
    let path = f.project.join(".claude/settings.json");
    let original = r#"{"plansDirectory":"../old-plans","spinnerVerbs":{"mode":"append","verbs":["One"],"future":1.00e-2},"future":42}"#;
    put(&path, original);
    let (generation, _) = f.read();
    let saved = f.app
        .save(generation, "project-settings", &set(&["spinnerVerbs", "verbs"], "[]"))
        .unwrap();
    let before = original.replace(r#"["One"]"#, "[]");
    assert_eq!(get(&path), before);
    let invalid = [
        set(&["spinnerVerbs"], r#"{"verbs":[]}"#),
        set(&["spinnerVerbs", "mode"], r#""prepend""#),
        set(&["spinnerVerbs", "verbs"], "[2]"),
        set(&["plansDirectory"], r#""plans/../../outside""#),
        set(&["plansDirectory"], r#""/absolute/plans""#),
        set(&["plansDirectory"], "null"),
    ];
    for edit in invalid {
        let error = f.app.save(saved.generation, "project-settings", &edit).err().unwrap();
        assert_eq!(error.code, "invalidValue");
        assert_eq!(get(&path), before);
    }
    f.app.save(saved.generation, "project-settings", &set(&["plansDirectory"], r#""./docs/plans""#)).unwrap();
    assert_eq!(get(&path), before.replace("../old-plans", "./docs/plans"));
}

#[test]
fn invalid_json_is_reported_by_position_and_never_replaced() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let invalid = "{\n  \"model\":,\n  \"auth\":\"test-secret-to-keep-out-of-errors\"\n}";
    put(&path, invalid);
    let (revision, preview) = f.read();
    assert_eq!(source(&preview, "user-settings")["status"], "invalid");
    let err = f
        .app
        .save(revision, "user-settings", &set(&[], "{}"))
        .err()
        .unwrap();
    assert_eq!(err.code, "invalidJson");
    assert!(err.message.contains("line 2, column"));
    assert!(!err.message.contains("test-secret-to-keep-out-of-errors"));
    assert_eq!(get(&path), invalid);
}

#[test]
fn a_stale_snapshot_cannot_overwrite_external_edits_or_new_files() {
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    put(&path, "{\"model\":\"haiku\"}");
    let (revision, _) = f.read();
    put(&path, "{\"model\":\"external\"}");
    assert_eq!(
        f.app
            .save(revision, "user-settings", &set(&["model"], "\"opus\""))
            .err()
            .unwrap()
            .code,
        "conflict"
    );
    assert_eq!(get(&path), "{\"model\":\"external\"}");
    fs::remove_file(&path).unwrap();
    let (revision, _) = f.read();
    put(&path, "{\"addedElsewhere\":42}");
    assert_eq!(
        f.app
            .save(revision, "user-settings", &set(&["model"], "\"opus\""))
            .err()
            .unwrap()
            .code,
        "conflict"
    );
    assert_eq!(get(&path), "{\"addedElsewhere\":42}");
}

#[test]
fn choosing_another_project_does_not_write_and_invalidates_pending_edits() {
    let mut f = Fixture::new(false);
    let original = f.project.join(".claude/settings.json");
    put(&original, "{\"model\":\"haiku\"}");
    let (revision, _) = f.read();
    let another = f._dir.path().join("another");
    fs::create_dir(&another).unwrap();
    let changed = f.app.select(another.clone()).unwrap();
    assert!(!another.join(".claude").exists());
    assert!(!another.join(".mcp.json").exists());
    assert!(!f.state.exists());
    assert_eq!(
        f.app
            .save(revision, "project-settings", &set(&["model"], "\"opus\""))
            .err()
            .unwrap()
            .code,
        "conflict"
    );
    assert!(changed.generation > revision);
    assert_eq!(get(&original), "{\"model\":\"haiku\"}");
}

#[test]
fn mcp_changes_one_entry_and_cannot_reveal_state_or_modify_trust() {
    let mut f = Fixture::new(true);
    let key = f
        .project
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let unrelated = r#""account":{"literal":"never-serialize-onto-ipc","wide":9007199254740993}"#;
    let text = format!(
        r#"{{{unrelated}, "mcpServers":{{"alpha":{{"command":"npx","args":["secret-argument"]}}}}, "projects":{{{}:{{"hasTrustDialogAccepted":true,"other":true}}}}}}"#,
        json!(key)
    );
    put(&f.state, &text);
    put(&f.home.join(".claude.json"), "{}");
    put(
        &f.project.join(".mcp.json"),
        r#"{"mcpServers":{"alpha":{"type":"http","url":"https://private.example.invalid/mcp?q=secret-data"}},"future":42}"#,
    );
    let (revision, data) = f.read();
    assert!(!data.to_string().contains("never-serialize-onto-ipc"));
    assert!(!data.to_string().contains("secret-argument"));
    assert!(!data.to_string().contains("private.example.invalid"));
    assert_eq!(data["trust"], "trusted");
    assert_eq!(
        source(&data, "local-mcp")["path"],
        f.state.to_str().unwrap()
    );
    assert!(f.app.reveal(revision, "user-mcp", &[]).is_err());
    assert!(
        f.app
            .reveal(revision, "user-mcp", &["alpha".into(), "args".into()])
            .is_err()
    );
    let next = f
        .app
        .save(
            revision,
            "local-mcp",
            &set(&["alpha"], r#"{"command":"uvx","future":true}"#),
        )
        .unwrap();
    assert!(get(&f.state).contains(unrelated));
    assert_eq!(get(&f.home.join(".claude.json")), "{}");
    assert_eq!(
        read_json(&f.state)["projects"][&key]["hasTrustDialogAccepted"],
        true
    );
    assert_eq!(read_json(&f.state)["projects"][&key]["other"], true);
    assert_eq!(read_json(&f.state)["mcpServers"]["alpha"]["command"], "npx");
    let next = serde_json::to_value(next).unwrap();
    let rows = next["mcp"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows.iter().find(|s| s["selected"] == true).unwrap()["sourceId"],
        "local-mcp"
    );
    assert!(
        rows.iter()
            .filter(|s| s["selected"] != true)
            .all(|s| s["status"] == "shadowed")
    );
    assert_eq!(
        f.app
            .reveal(
                next["generation"].as_u64().unwrap(),
                "local-mcp",
                &["alpha".into()]
            )
            .unwrap()
            .unwrap(),
        r#"{"command":"uvx","future":true}"#
    );
}

#[test]
fn managed_layer_is_read_only_and_composes_policy_files_in_order() {
    let mut f = Fixture::new(false);
    put(
        &f.config.join("settings.json"),
        r#"{"model":"haiku","maxEffortLevel":"medium","permissions":{"allow":["Read"]}}"#,
    );
    let managed = f.policy.join("managed-settings.json");
    put(
        &managed,
        r#"{"model":"opus","maxEffortLevel":"high","permissions":{"ask":["Read"]}}"#,
    );
    put(
        &f.policy.join("managed-settings.d/10-project.json"),
        r#"{"model":"sonnet","allowManagedPermissionRulesOnly":true,"permissions":{"deny":["Read"]}}"#,
    );
    put(
        &f.policy.join("managed-settings.d/.ignore.json"),
        r#"{"model":"no"}"#,
    );
    let (revision, data) = f.read();
    assert_eq!(setting(&data, "model")["value"], "sonnet");
    assert_eq!(setting(&data, "maxEffortLevel")["value"], "medium");
    let rules = data["permissions"].as_array().unwrap();
    assert_eq!(rules[0]["decision"], "deny");
    assert_eq!(rules[1]["decision"], "ask");
    assert_eq!(rules[2]["status"], "managedOnly");
    assert_eq!(source(&data, "managed-settings-0")["writable"], false);
    assert_eq!(
        f.app
            .save(
                revision,
                "managed-settings-0",
                &set(&["model"], "\"haiku\"")
            )
            .err()
            .unwrap()
            .code,
        "blocked"
    );
    assert_eq!(read_json(&managed)["model"], "opus");
}

#[test]
fn trusted_project_and_mcp_rejection_are_not_connection_status() {
    let mut f = Fixture::new(false);
    let key = f
        .project
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    put(
        &f.project.join(".mcp.json"),
        r#"{"mcpServers":{"approved":{"command":"npx"},"pending":{"command":"npx"},"blocked":{"command":"npx"}}}"#,
    );
    put(
        &f.project.join(".claude/settings.json"),
        r#"{"enabledMcpjsonServers":["approved","blocked"],"disabledMcpjsonServers":["blocked"],"permissions":{"allow":["Read"],"ask":["Edit"]}}"#,
    );
    let (_, data) = f.read();
    assert_eq!(data["trust"], "notRecorded");
    let status = |d: &Value, name: &str| {
        d["mcp"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()["status"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(status(&data, "approved"), "needsApproval");
    assert_eq!(status(&data, "blocked"), "rejected");
    assert_eq!(data["permissions"][1]["status"], "needsTrust");
    put(
        &f.state,
        &json!({"projects":{key:{"hasTrustDialogAccepted":true}}}).to_string(),
    );
    let (_, data) = f.read();
    assert_eq!(status(&data, "approved"), "approved");
    assert_eq!(status(&data, "pending"), "needsApproval");
    assert_eq!(data["permissions"][1]["status"], "included");
}

#[test]
fn mcp_approve_all_uses_any_eligible_true_until_trust_is_accepted() {
    let mut f = Fixture::new(false);
    let key = f
        .project
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    put(
        &f.project.join(".mcp.json"),
        r#"{"mcpServers":{"one":{"command":"fixture-only"}}}"#,
    );
    put(
        &f.config.join("settings.json"),
        r#"{"enableAllProjectMcpServers":true}"#,
    );
    put(
        &f.policy.join("managed-settings.json"),
        r#"{"enableAllProjectMcpServers":false}"#,
    );
    let (_, data) = f.read();
    assert_eq!(data["mcp"][0]["status"], "approved");
    put(
        &f.state,
        &json!({"projects":{key:{"hasTrustDialogAccepted":true}}}).to_string(),
    );
    let (_, data) = f.read();
    assert_eq!(data["mcp"][0]["status"], "needsApproval");
}

#[test]
fn validates_known_fields_without_removing_unknown_keys_and_hooks() {
    let mut f = Fixture::new(false);
    let path = f.project.join(".claude/settings.json");
    put(&path, r#"{"hooks":{"FutureEvent":[{}]},"future":42}"#);
    let (revision, _) = f.read();
    assert_eq!(
        f.app
            .save(revision, "project-settings", &set(&["modelPicker"], "{}"))
            .err()
            .unwrap()
            .code,
        "invalidValue"
    );
    assert_eq!(
        f.app
            .save(
                revision,
                "project-settings",
                &set(&["effortLevel"], "\"max\"")
            )
            .err()
            .unwrap()
            .code,
        "invalidValue"
    );
    assert_eq!(
        f.app
            .save(
                revision,
                "project-settings",
                &append(
                    &["hooks", "PreToolUse"],
                    r#"{"hooks":[{"type":"command"}]}"#
                )
            )
            .err()
            .unwrap()
            .code,
        "invalidValue"
    );
    let next = f.app.save(revision, "project-settings", &append(&["hooks", "PreToolUse"], r#"{"matcher":"Bash","hooks":[{"type":"command","command":"never-run-me","future":true}]}"#)).unwrap();
    assert!(
        !serde_json::to_string(&next)
            .unwrap()
            .contains("never-run-me")
    );
    let next = f
        .app
        .save(
            next.generation,
            "project-settings",
            &append(&["permissions", "deny"], "\"Read(./.env)\""),
        )
        .unwrap();
    f.app
        .save(
            next.generation,
            "project-settings",
            &remove(&["hooks", "PreToolUse", "0"]),
        )
        .unwrap();
    assert_eq!(read_json(&path)["hooks"]["FutureEvent"], json!([{}]));
    assert_eq!(read_json(&path)["hooks"]["PreToolUse"], json!([]));
    assert_eq!(read_json(&path)["future"], 42);
}

#[cfg(unix)]
#[test]
fn git_subdirectory_and_worktree_resolve_shared_and_local_independently() {
    let mut f = Fixture::new(false);
    let git = |cwd: &Path, args: &[&str]| {
        let output = Command::new("git")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&f.project, &["init", "-q", "--template="]);
    git(
        &f.project,
        &[
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "user.name=Fixture",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "Fixture",
        ],
    );
    let worktree = f._dir.path().join("worktree");
    git(
        &f.project,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            worktree.to_str().unwrap(),
        ],
    );
    let root_file = f.project.join(".claude/settings.local.json");
    let key = f
        .project
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    put(&root_file, r#"{"model":"sonnet"}"#);
    put(
        &f.state,
        &json!({"projects":{key:{"mcpServers":{"shared-key":{"command":"fixture-only"}}}}})
            .to_string(),
    );
    for base in [&f.project, &worktree] {
        let launch = base.join("sub");
        put(
            &launch.join(".claude/settings.json"),
            r#"{"model":"haiku"}"#,
        );
        put(
            &launch.join(".claude/settings.local.json"),
            r#"{"model":"old"}"#,
        );
        let data = serde_json::to_value(f.app.select(launch.clone()).unwrap()).unwrap();
        assert_eq!(
            source(&data, "project-settings")["path"],
            launch.join(".claude/settings.json").to_str().unwrap()
        );
        assert_eq!(
            source(&data, "legacy-local-settings")["path"],
            launch.join(".claude/settings.local.json").to_str().unwrap()
        );
        assert_eq!(
            source(&data, "local-settings")["path"],
            root_file.to_str().unwrap()
        );
        assert_eq!(setting(&data, "model")["value"], "sonnet");
        assert_eq!(
            data["stateKey"],
            f.project.canonicalize().unwrap().to_str().unwrap()
        );
        assert_eq!(
            source(&data, "project-mcp")["path"],
            launch.join(".mcp.json").to_str().unwrap()
        );
        assert_eq!(data["mcp"][0]["name"], "shared-key");
        assert_eq!(data["mcp"][0]["sourceId"], "local-mcp");
        assert_eq!(
            source(&data, "local-mcp")["prefix"],
            json!(["projects", data["stateKey"], "mcpServers"])
        );
        assert_eq!(source(&data, "user-mcp")["prefix"], json!(["mcpServers"]));
    }
}

#[test]
fn mcp_ancestors_are_read_only_and_the_nearest_whole_entry_wins() {
    let mut f = Fixture::new(false);
    let parent = f.project.join(".mcp.json");
    let ancestor = r#"{"mcpServers":{"fixture":{"command":"outer","args":["fixture-arg"]}}}"#;
    let launch = f.project.join("nested");
    put(&parent, ancestor);
    put(
        &launch.join(".mcp.json"),
        r#"{"mcpServers":{"fixture":{"type":"http","url":"https://fixture.example.invalid/mcp"}}}"#,
    );
    let snapshot = f.app.select(launch.clone()).unwrap();
    let revision = snapshot.generation;
    let data = serde_json::to_value(snapshot).unwrap();
    let rows = data["mcp"].as_array().unwrap();
    assert_eq!(rows[0]["sourceId"], "project-mcp");
    assert_eq!(rows[0]["transport"], "http");
    assert_eq!(rows[1]["status"], "shadowed");
    let parent_id = rows[1]["sourceId"].as_str().unwrap();
    assert_eq!(source(&data, parent_id)["path"], parent.to_str().unwrap());
    assert_eq!(source(&data, parent_id)["writable"], false);
    assert_eq!(
        f.app
            .save(revision, parent_id, &remove(&["fixture"]))
            .err()
            .unwrap()
            .code,
        "blocked"
    );
    let updated = f
        .app
        .save(revision, "project-mcp", &remove(&["fixture"]))
        .unwrap();
    let data = serde_json::to_value(updated).unwrap();
    assert_eq!(data["mcp"][0]["sourceId"], parent_id);
    assert_eq!(data["mcp"][0]["transport"], "stdio");
    assert_eq!(get(&parent), ancestor);
}

#[test]
fn parent_workspace_trust_does_not_grant_shared_permissions() {
    let mut f = Fixture::new(false);
    let child = f.project.join("child");
    put(
        &child.join(".claude/settings.json"),
        r#"{"permissions":{"allow":["Read"]}}"#,
    );
    put(
        &child.join(".claude/settings.local.json"),
        r#"{"permissions":{"allow":["Edit"]}}"#,
    );
    let parent = f
        .project
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    put(
        &f.state,
        &json!({"projects":{parent:{"hasTrustDialogAccepted":true}}}).to_string(),
    );
    let data = serde_json::to_value(f.app.select(child).unwrap()).unwrap();
    assert_eq!(data["trust"], "parentRecorded");
    assert_eq!(data["permissions"][0]["status"], "included");
    assert_eq!(data["permissions"][1]["status"], "needsTrust");
}

#[cfg(unix)]
#[test]
fn refuses_linked_config_and_keeps_file_mode_on_atomic_replacement() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let mut f = Fixture::new(false);
    let path = f.config.join("settings.json");
    let protected = f._dir.path().join("protected.json");
    put(&protected, r#"{"secret":"should-not-read"}"#);
    symlink(&protected, &path).unwrap();
    let (revision, data) = f.read();
    assert_eq!(source(&data, "user-settings")["status"], "blocked");
    assert!(!data.to_string().contains("should-not-read"));
    assert!(
        f.app
            .save(revision, "user-settings", &set(&["model"], "\"opus\""))
            .is_err()
    );
    fs::remove_file(&path).unwrap();
    put(&path, "{}");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let (revision, _) = f.read();
    f.app
        .save(revision, "user-settings", &set(&["model"], "\"opus\""))
        .unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(get(&protected), r#"{"secret":"should-not-read"}"#);
}

fn provider(name: &str, url: &str, auth: Auth, credential: &str, model: Option<&str>) -> ProfileChange {
    ProfileChange::Save {
        id: None,
        draft: ProfileDraft {
            name: name.into(),
            base_url: Some(url.into()),
            auth,
            credential: Some(credential.into()),
            model: model.map(str::to_owned),
            models: vec![],
            force_max_effort: false,
        },
    }
}

fn apply(id: &str) -> TargetAction {
    TargetAction::Apply { id: id.into(), replace_existing: false }
}

fn apply_replace(id: &str) -> TargetAction {
    TargetAction::Apply { id: id.into(), replace_existing: true }
}

fn provider_target<'a>(snapshot: &'a Value, source: &str) -> &'a Value {
    snapshot["providers"]["targets"].as_array().unwrap().iter()
        .find(|target| target["sourceId"] == source).unwrap()
}

fn provider_conflict(error: claude_ctl_core::Error, reason: &str, path: &Path) {
    let error = serde_json::to_value(error).unwrap();
    assert_eq!(error["code"], "conflict");
    assert_eq!(error["conflictReason"], reason);
    assert_eq!(error["path"], path.to_str().unwrap());
    assert!(!error.to_string().contains("fixture-first-token"));
    assert!(!error.to_string().contains("first.example.invalid"));
}

#[test]
fn provider_profiles_do_not_change_native_settings_until_applied() {
    let mut f = Fixture::new(true);
    let library = f.config.join("claude-ctl/providers.json");
    let user = f.config.join("settings.json");
    let shared = f.project.join(".claude/settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let user_original = r#"{"model":"haiku"}"#;
    let shared_original = r#"{"env":{"FIXTURE_FLAG":"preserve"}}"#;
    let local_original = "{\"unknown\": 9007199254740993, \"env\": {\"OTHER\": \"keep\"}}\n";
    put(&user, user_original);
    put(&shared, shared_original);
    put(&local, local_original);
    let (generation, initial) = f.read();
    assert_eq!(initial["providers"]["path"], library.to_str().unwrap());
    assert!(!library.exists());
    let snapshot = f.app.change_provider(generation, provider(
        "Fixture One", "https://first.example.invalid/team/", Auth::Bearer, "fixture-first-token", Some("example/claude-model"),
    )).unwrap();
    let snapshot = f.app.change_provider(snapshot.generation, provider(
        "Fixture Two", "https://second.example.invalid", Auth::ApiKey, "fixture-second-key", None,
    )).unwrap();
    assert_eq!(get(&user), user_original);
    assert_eq!(get(&shared), shared_original);
    assert_eq!(get(&local), local_original);
    let stored = get(&library);
    assert!(stored.contains("fixture-first-token"));
    let generation = snapshot.generation;
    let listed = serde_json::to_value(snapshot).unwrap();
    assert_eq!(listed["providers"]["profiles"].as_array().unwrap().len(), 2);
    assert!(!listed.to_string().contains("fixture-first-token"));
    assert!(!listed.to_string().contains("first.example.invalid"));
    assert_eq!(f.app.update_provider_target(generation, "project-settings", &apply("1")).err().unwrap().code, "blocked");
    let plan = f.app.preview_provider_target(generation, "local-settings", &apply("1")).unwrap();
    let plan = serde_json::to_value(plan).unwrap();
    assert_eq!(plan["settingsPath"], source(&listed, "local-settings")["path"]);
    assert_eq!(plan["recordPath"], library.to_str().unwrap());
    assert_eq!(plan["fields"], json!([
        {"path": ["env", "ANTHROPIC_AUTH_TOKEN"], "remove": false, "replace": false},
        {"path": ["env", "ANTHROPIC_BASE_URL"], "remove": false, "replace": false},
        {"path": ["model"], "remove": false, "replace": false},
    ]));
    assert!(!plan.to_string().contains("fixture-first-token"));
    assert!(!plan.to_string().contains("first.example.invalid"));
    assert_eq!(get(&local), local_original);
    assert_eq!(get(&library), stored);

    let first = f.app.update_provider_target(generation, "local-settings", &apply("1")).unwrap();
    let generation = first.generation;
    let preview = serde_json::to_value(first).unwrap();
    assert_eq!(preview["providers"]["profiles"][0]["matchingFiles"], json!(["local-settings"]));
    assert_eq!(provider_target(&preview, "local-settings")["status"], "applied");
    assert_eq!(read_json(&local)["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-first-token");
    assert_eq!(read_json(&local)["model"], "example/claude-model");
    assert!(!preview.to_string().contains("fixture-first-token"));
    assert!(!preview.to_string().contains("first.example.invalid"));
    assert!(!preview.to_string().contains("applications"));
    assert!(!preview.to_string().contains("hash"));
    let second = f.app.update_provider_target(generation, "local-settings", &apply("2")).unwrap();
    let actual = read_json(&local);
    assert_eq!(actual["env"], json!({
        "OTHER": "keep",
        "ANTHROPIC_BASE_URL": "https://second.example.invalid",
        "ANTHROPIC_API_KEY": "fixture-second-key"
    }));
    assert!(actual.get("model").is_none());
    assert!(get(&local).contains("\"unknown\": 9007199254740993"));
    let profile_store: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(read_json(&library)["providers"], profile_store["providers"]);
    let written = get(&local);
    let generation = second.generation;
    assert_eq!(f.app.change_provider(generation, ProfileChange::Delete { id: "2".into() }).err().unwrap().code, "providerInUse");
    assert_eq!(get(&local), written);
    let disconnected = f.app.update_provider_target(generation, "local-settings", &TargetAction::Disconnect).unwrap();
    let actual = read_json(&local);
    assert_eq!(actual["env"], json!({"OTHER": "keep"}));
    assert!(!get(&local).contains("fixture-second-key"));
    assert_eq!(get(&user), user_original);
    assert_eq!(get(&shared), shared_original);
    assert!(!f.state.exists());

    let written = get(&local);
    f.app.change_provider(disconnected.generation, ProfileChange::Delete { id: "2".into() }).unwrap();
    assert_eq!(get(&local), written);
    assert!(read_json(&library)["providers"].get("2").is_none());
}

#[test]
fn provider_edit_keeps_unknown_members_and_does_not_reuse_a_credential_at_a_new_address() {
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let library = f.config.join("claude-ctl/providers.json");
    let with_extension = get(&library).replace("\"model\":null", "\"model\":null,\"future\": 9007199254740993");
    fs::write(&library, &with_extension).unwrap();
    let (generation, _) = f.read();
    let edit = |base_url: Option<&str>| ProfileChange::Save {
        id: Some("1".into()),
        draft: ProfileDraft {
            name: "Renamed Fixture".into(),
            base_url: base_url.map(str::to_owned),
            auth: Auth::Bearer,
            credential: None,
            model: Some("fixture-alias".into()),
            models: vec![],
            force_max_effort: false,
        },
    };
    assert_eq!(f.app.change_provider(generation, edit(Some("https://other.example.invalid"))).err().unwrap().code, "providerCredential");
    assert_eq!(get(&library), with_extension);
    f.app.change_provider(generation, edit(None)).unwrap();
    let data = read_json(&library);
    assert_eq!(data["providers"]["1"]["name"], "Renamed Fixture");
    assert_eq!(data["providers"]["1"]["credential"], "fixture-first-token");
    assert!(get(&library).contains("\"future\": 9007199254740993"));
}

#[test]
fn provider_probe_preparation_binds_the_address_and_credential() {
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    let snapshot = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid/team/", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let generation = snapshot.generation;
    let exact = "https://first.example.invalid/team/v1/models?limit=1000";
    let address = f.app.provider_address(generation, AddressInput { id: Some("1".into()), base_url: None }).unwrap();
    assert_eq!(serde_json::to_value(address).unwrap()["endpoint"], exact);
    let prepare = |base: Option<&str>, auth: Auth, confirmed: &str, credential: Option<&str>| {
        f.app.prepare_provider_probe(generation, ProbeInput {
            id: Some("1".into()),
            base_url: base.map(str::to_owned),
            auth,
            credential: credential.map(str::to_owned),
            confirmed_endpoint: confirmed.into(),
        })
    };
    assert_eq!(prepare(None, Auth::Bearer, exact, None).unwrap().endpoint.as_str(), exact);
    assert!(prepare(None, Auth::Bearer, "https://wrong.example.invalid/v1/models?limit=1000", None).is_err());
    assert_eq!(prepare(None, Auth::ApiKey, exact, None).err().unwrap().code, "providerCredential");
    let changed = "https://first.example.invalid/another";
    let confirmed = "https://first.example.invalid/another/v1/models?limit=1000";
    assert_eq!(prepare(Some(changed), Auth::Bearer, confirmed, None).err().unwrap().code, "providerCredential");
    assert!(prepare(Some(changed), Auth::Bearer, confirmed, Some("fixture-another-key")).is_ok());
    for invalid in [
        "https://u:p@first.example.invalid", "https://first.example.invalid?key=x",
        "https://first.example.invalid/#x", "https://first.example.invalid/v1/",
        "http://first.example.invalid", "file:///tmp/fixture",
    ] {
        assert_eq!(prepare(Some(invalid), Auth::Bearer, exact, None).err().unwrap().code, "providerAddress");
    }
    let loopback = "http://127.0.0.1:9411/mock";
    assert!(prepare(Some(loopback), Auth::ApiKey, "http://127.0.0.1:9411/mock/v1/models?limit=1000", Some("fixture-loopback-key")).is_ok());
    assert!(!f.config.join("settings.json").exists());
}

#[test]
fn provider_apply_rejects_changed_inputs_and_known_routing_conflicts() {
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    let library = f.config.join("claude-ctl/providers.json");
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let snapshot = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let stored = get(&library);
    fs::write(&library, format!("{stored}\n")).unwrap();
    provider_conflict(f.app.update_provider_target(snapshot.generation, "user-settings", &apply("1")).err().unwrap(), "fileContents", &library);
    assert!(!user.exists());
    let (generation, _) = f.read();
    let drop_in = f.policy.join("managed-settings.d/10-fixture.json");
    put(&drop_in, r#"{"env":{"ANTHROPIC_BASE_URL":"https://managed.example.invalid"}}"#);
    provider_conflict(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap(), "managedInventory", &f.policy);
    let (generation, _) = f.read();
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerRouting");
    put(&drop_in, "{}");
    let (generation, _) = f.read();
    put(&local, r#"{"env":{"ANTHROPIC_API_KEY":"fixture-other-key"}}"#);
    provider_conflict(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap(), "fileContents", &local);
    let (generation, _) = f.read();
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerRouting");
    assert!(!user.exists());

    fs::write(&library, "{\n invalid").unwrap();
    let (generation, preview) = f.read();
    assert_eq!(preview["providers"]["issue"]["code"], "invalidJson");
    assert!(f.app.change_provider(generation, ProfileChange::Delete { id: "1".into() }).is_err());
    assert_eq!(get(&library), "{\n invalid");
}

fn model_entry(id: &str) -> ProfileModel {
    ProfileModel {
        id: id.into(),
        label: None,
        behaves_as: None,
        effort_level: None,
        auto_compact_window: None,
        max_input_tokens: None,
        max_output_tokens: None,
    }
}

#[test]
fn provider_preview_requires_fresh_confirmation_after_a_target_edit() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let library = f.config.join("claude-ctl/providers.json");
    let original = r#"{"future": 9007199254740993,"env":{"KEEP":"original"}}"#;
    put(&user, original);
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let stored = get(&library);
    let plan = f.app.preview_provider_target(saved.generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(plan.settings_path.as_deref(), user.to_str());
    assert_eq!(get(&user), original);
    assert_eq!(get(&library), stored);

    let external = original.replace("original", "external");
    put(&user, &external);
    provider_conflict(f.app.update_provider_target(saved.generation, "user-settings", &apply("1")).err().unwrap(), "fileContents", &user);
    assert_eq!(get(&user), external);
    assert_eq!(get(&library), stored);
    let (generation, _) = f.read();
    f.app.preview_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(get(&user), external);
    assert_eq!(get(&library), stored);
    let applied = f.app.update_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(read_json(&user)["env"]["KEEP"], "external");
    assert_eq!(read_json(&user)["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-first-token");
    assert!(get(&user).contains("9007199254740993"));
    let stale = f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap();
    assert_eq!(serde_json::to_value(stale).unwrap()["conflictReason"], "snapshot");
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    assert_eq!(read_json(&user)["env"], json!({"KEEP":"external"}));
}

#[cfg(unix)]
#[test]
fn provider_preview_names_metadata_and_reread_conflicts() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let original = r#"{"future":true}"#;
    put(&user, original);
    fs::set_permissions(&user, fs::Permissions::from_mode(0o640)).unwrap();
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    fs::set_permissions(&user, fs::Permissions::from_mode(0o600)).unwrap();
    provider_conflict(f.app.preview_provider_target(saved.generation, "user-settings", &apply("1")).err().unwrap(), "fileMetadata", &user);
    assert_eq!(get(&user), original);

    // Load the regular file before replacing it. A fresh load of a symlink
    // is blocked; only a change after loading is a fileRead conflict.
    let (generation, _) = f.read();
    let moved = f.config.join("moved-fixture.json");
    fs::rename(&user, &moved).unwrap();
    symlink(&moved, &user).unwrap();
    provider_conflict(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap(), "fileRead", &user);
    assert_eq!(get(&moved), original);
    assert!(fs::symlink_metadata(&user).unwrap().file_type().is_symlink());
}

#[test]
fn provider_max_override_is_user_only_and_changes_only_on_apply() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let original = r#"{"future": 9007199254740993,"env":{"KEEP":"value"}}"#;
    put(&user, original);
    let change = |id: Option<&str>, force_max_effort| ProfileChange::Save {
        id: id.map(str::to_owned),
        draft: ProfileDraft {
            name: "Fixture Max".into(), base_url: Some("https://first.example.invalid".into()),
            auth: Auth::Bearer, credential: Some("fixture-first-token".into()),
            model: None, models: vec![], force_max_effort,
        },
    };
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, change(None, true)).unwrap();
    let generation = saved.generation;
    assert_eq!(serde_json::to_value(saved).unwrap()["providers"]["profiles"][0]["forceMaxEffort"], true);
    assert_eq!(get(&user), original);
    assert!(!local.exists());
    let plan = f.app.preview_provider_target(generation, "local-settings", &apply("1")).unwrap();
    assert!(!plan.fields.iter().any(|field| field.path == ["env", "CLAUDE_CODE_EFFORT_LEVEL"]));
    let applied = f.app.update_provider_target(generation, "local-settings", &apply("1")).unwrap();
    assert!(read_json(&local)["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
    assert_eq!(get(&user), original);
    let detached = f.app.update_provider_target(applied.generation, "local-settings", &TargetAction::Disconnect).unwrap();
    let local_before = get(&local);
    let plan = f.app.preview_provider_target(detached.generation, "user-settings", &apply("1")).unwrap();
    assert!(plan.fields.iter().any(|field| field.path == ["env", "CLAUDE_CODE_EFFORT_LEVEL"] && !field.remove));
    let applied = f.app.update_provider_target(detached.generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(read_json(&user)["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "max");
    let native = get(&user);
    let edited = f.app.change_provider(applied.generation, change(Some("1"), false)).unwrap();
    let generation = edited.generation;
    assert_eq!(provider_target(&serde_json::to_value(edited).unwrap(), "user-settings")["status"], "profileChanged");
    assert_eq!(get(&user), native);
    let plan = f.app.preview_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert!(plan.fields.iter().any(|field| field.path == ["env", "CLAUDE_CODE_EFFORT_LEVEL"] && field.remove));
    let applied = f.app.update_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert!(read_json(&user)["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
    let edited = f.app.change_provider(applied.generation, change(Some("1"), true)).unwrap();
    let applied = f.app.update_provider_target(edited.generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(read_json(&user)["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "max");
    let saved = f.app.change_provider(applied.generation, provider(
        "Fixture Without Max", "https://second.example.invalid", Auth::ApiKey, "fixture-second-key", None,
    )).unwrap();
    let switched = f.app.update_provider_target(saved.generation, "user-settings", &apply("2")).unwrap();
    assert!(read_json(&user)["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
    f.app.update_provider_target(switched.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    assert_eq!(read_json(&user)["env"], json!({"KEEP":"value"}));
    assert!(get(&user).contains("9007199254740993"));
    assert_eq!(get(&local), local_before);
    assert!(!f.state.exists());
}

#[test]
fn provider_max_override_preserves_unowned_values_and_rejects_conflicts() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let library = f.config.join("claude-ctl/providers.json");
    let (generation, _) = f.read();
    let mut change = provider("Fixture Max", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None);
    if let ProfileChange::Save { draft, .. } = &mut change { draft.force_max_effort = true; }
    f.app.change_provider(generation, change).unwrap();
    let original = r#"{"future": 9007199254740993,"env":{"CLAUDE_CODE_EFFORT_LEVEL":"max"}}"#;
    put(&user, original);
    let (generation, _) = f.read();
    let plan = f.app.preview_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert!(!plan.fields.iter().any(|field| field.path == ["env", "CLAUDE_CODE_EFFORT_LEVEL"]));
    assert_eq!(get(&user), original);
    let applied = f.app.update_provider_target(generation, "user-settings", &apply("1")).unwrap();
    let plan = f.app.preview_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    assert!(!plan.fields.iter().any(|field| field.path == ["env", "CLAUDE_CODE_EFFORT_LEVEL"]));
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    assert_eq!(read_json(&user)["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "max");
    assert!(get(&user).contains("9007199254740993"));

    let original = r#"{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"}}"#;
    put(&user, original);
    let (generation, _) = f.read();
    let stored = get(&library);
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
    assert_eq!(get(&user), original);
    assert_eq!(get(&library), stored);

    put(&user, "{}");
    put(&local, original);
    let (generation, _) = f.read();
    let error = f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap();
    assert_eq!(error.code, "providerRouting");
    assert!(error.message.contains("CLAUDE_CODE_EFFORT_LEVEL"));
    assert!(error.message.contains(local.to_str().unwrap()));
    assert!(!error.message.contains("fixture-first-token"));
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerRouting");
    assert_eq!(get(&user), "{}");
    assert_eq!(get(&local), original);
    assert_eq!(get(&library), stored);
}

#[test]
fn provider_models_use_native_user_settings_and_keep_capacity_as_notes() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let library = f.config.join("claude-ctl/providers.json");
    let user_original = r#"{"model":"fixture/fast","modelSettings":{"claude-sonnet-5-5":{"effortLevel":"high","future": 9007199254740993}}}"#;
    put(&user, user_original);
    let (generation, _) = f.read();
    let make_draft = || ProfileDraft {
        name: "Fixture Models".into(),
        base_url: Some("https://models.example.invalid".into()),
        auth: Auth::Bearer,
        credential: Some("fixture-model-key".into()),
        model: Some("fixture/fast".into()),
        models: vec![ProfileModel {
            label: Some("Fixture Fast".into()),
            behaves_as: Some("claude-sonnet-5-5".into()),
            effort_level: Some("high".into()),
            auto_compact_window: Some(json!(200000)),
            max_input_tokens: Some(500000),
            max_output_tokens: Some(16384),
            ..model_entry("fixture/fast")
        }, model_entry("claude-haiku-5-5")],
        force_max_effort: true,
    };
    let mut invalid = make_draft();
    invalid.models[0].behaves_as = None;
    assert_eq!(f.app.change_provider(generation, ProfileChange::Save { id: None, draft: invalid }).err().unwrap().code, "providerInvalid");
    let mut invalid = make_draft();
    invalid.models[1].behaves_as = Some("claude-sonnet-5-5".into());
    invalid.models[1].effort_level = Some("low".into());
    assert_eq!(f.app.change_provider(generation, ProfileChange::Save { id: None, draft: invalid }).err().unwrap().code, "providerInvalid");
    let mut invalid = make_draft();
    invalid.models[0].effort_level = Some("max".into());
    assert_eq!(f.app.change_provider(generation, ProfileChange::Save { id: None, draft: invalid }).err().unwrap().code, "providerInvalid");
    assert!(!library.exists());
    let saved = f.app.change_provider(generation, ProfileChange::Save { id: None, draft: make_draft() }).unwrap();
    let generation = saved.generation;
    let catalog = serde_json::to_value(saved).unwrap();
    assert_eq!(catalog["providers"]["profiles"][0]["models"][0]["maxInputTokens"], 500000);
    let original_profile_store = get(&library);
    let with_extension = original_profile_store.replace("\"maxInputTokens\":500000", "\"maxInputTokens\":500000,\"future\": 9007199254740993");
    assert_ne!(with_extension, original_profile_store);
    fs::write(&library, &with_extension).unwrap();
    assert_eq!(f.app.preview_provider_target(generation, "local-settings", &apply("1")).err().unwrap().code, "conflict");
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, ProfileChange::Save { id: Some("1".into()), draft: make_draft() }).unwrap();
    assert_eq!(read_json(&library)["providers"]["1"]["models"][0]["future"].to_string(), "9007199254740993");

    let applied = f.app.update_provider_target(saved.generation, "local-settings", &apply("1")).unwrap();
    assert_eq!(read_json(&local)["model"], "fixture/fast");
    assert!(read_json(&local)["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
    assert!(read_json(&local).get("modelPicker").is_none());
    assert!(read_json(&local).get("modelSettings").is_none());
    assert_eq!(get(&user), user_original);
    let detached = f.app.update_provider_target(applied.generation, "local-settings", &TargetAction::Disconnect).unwrap();
    let before_local = get(&local);
    let applied = f.app.update_provider_target(detached.generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(get(&local), before_local);
    let actual = read_json(&user);
    assert_eq!(actual["model"], "fixture/fast");
    assert_eq!(actual["modelPicker"], json!({"options":[
        {"model":"fixture/fast","label":"Fixture Fast","behavesAs":"claude-sonnet-5-5"},
        {"model":"claude-haiku-5-5"},
    ]}));
    assert_eq!(actual["modelSettings"]["claude-sonnet-5-5"]["effortLevel"], "high");
    assert_eq!(actual["modelSettings"]["claude-sonnet-5-5"]["autoCompactWindow"], 200000);
    assert_eq!(actual["env"]["CLAUDE_CODE_EFFORT_LEVEL"], "max");
    assert!(!get(&user).contains("500000"));
    assert!(!get(&user).contains("16384"));
    let removal = f.app.preview_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    assert_eq!(removal.fields.iter().filter(|field| field.remove).count(), 5);
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["model"], "fixture/fast");
    assert!(actual.get("modelPicker").is_none());
    assert_eq!(actual["modelSettings"]["claude-sonnet-5-5"]["effortLevel"], "high");
    assert!(actual["modelSettings"]["claude-sonnet-5-5"].get("autoCompactWindow").is_none());
    assert!(actual["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
    assert!(get(&user).contains("\"future\": 9007199254740993"));
}

#[test]
fn provider_does_not_adopt_existing_routes_or_overwrite_settings() {
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", Some("fixture-alias"),
    )).unwrap();
    let user = f.config.join("settings.json");
    let library = f.config.join("claude-ctl/providers.json");
    let profiles = get(&library);
    for original in [
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://first.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-first-token"},"model":"fixture-alias"}"#,
        r#"{"model":"opus"}"#,
        r#"{"modelPicker":{"options":[],"future":true}}"#,
    ] {
        put(&user, original);
        let (generation, data) = f.read();
        let target = provider_target(&data, "user-settings");
        assert_eq!(target["status"], "idle");
        assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
        assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
        assert_eq!(get(&user), original);
        assert_eq!(get(&library), profiles);
    }
    let shared = f.project.join(".claude/settings.json");
    put(&user, r#"{"model":"fixture-alias","model":"fixture-alias"}"#);
    let (generation, _) = f.read();
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "blocked");
    put(&user, "{}");
    put(&shared, r#"{"env":{"ANTHROPIC_API_KEY":"","ANTHROPIC_API_KEY":""}}"#);
    let (generation, _) = f.read();
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "blocked");
    assert_eq!(get(&user), "{}");
    assert_eq!(get(&library), profiles);
}

#[test]
fn provider_explicit_takeover_replaces_existing_fields_without_backup() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let original = r#"{"future": 9007199254740993,"model":"old-alias","env":{"ANTHROPIC_BASE_URL":"https://old.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-old-token","KEEP":"value"}}"#;
    put(&user, original);
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, provider(
        "Fixture Takeover", "https://new.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let generation = saved.generation;
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
    assert_eq!(get(&user), original);
    let plan = serde_json::to_value(f.app.preview_provider_target(generation, "user-settings", &apply_replace("1")).unwrap()).unwrap();
    let fields = plan["fields"].as_array().unwrap();
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_BASE_URL"])
        && field["replace"] == true && field["remove"] == false));
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_AUTH_TOKEN"])
        && field["replace"] == true && field["remove"] == false));
    assert_eq!(get(&user), original);
    let applied = f.app.update_provider_target(generation, "user-settings", &apply_replace("1")).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["env"]["ANTHROPIC_BASE_URL"], "https://new.example.invalid");
    assert_eq!(actual["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-first-token");
    assert_eq!(actual["env"]["KEEP"], "value");
    assert_eq!(actual["model"], "old-alias");
    assert!(get(&user).contains("9007199254740993"));
    assert_eq!(serde_json::to_value(&applied).unwrap()["providers"]["profiles"][0]["matchingFiles"], json!(["user-settings"]));
    // The replaced values are not restored; only fields adopted by this record are removed.
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["env"], json!({"KEEP": "value"}));
    assert_eq!(actual["model"], "old-alias");
    assert!(get(&user).contains("9007199254740993"));
}

#[test]
fn provider_takeover_adopts_equal_routes_and_removes_the_other_credential() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Bearer", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let equal = r#"{"future": true,"env":{"ANTHROPIC_BASE_URL":"https://first.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-first-token","ANTHROPIC_API_KEY":"fixture-other-key","KEEP":"value"}}"#;
    put(&user, equal);
    let (generation, _) = f.read();
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply("1")).err().unwrap().code, "providerExisting");
    assert_eq!(get(&user), equal);
    let plan = serde_json::to_value(f.app.preview_provider_target(generation, "user-settings", &apply_replace("1")).unwrap()).unwrap();
    let fields = plan["fields"].as_array().unwrap();
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_BASE_URL"])
        && field["replace"] == true && field["remove"] == false));
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_AUTH_TOKEN"])
        && field["replace"] == true && field["remove"] == false));
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_API_KEY"])
        && field["replace"] == true && field["remove"] == true));
    let applied = f.app.update_provider_target(generation, "user-settings", &apply_replace("1")).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["env"], json!({
        "ANTHROPIC_BASE_URL": "https://first.example.invalid",
        "ANTHROPIC_AUTH_TOKEN": "fixture-first-token",
        "KEEP": "value"
    }));
    assert!(!get(&user).contains("fixture-other-key"));
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["env"], json!({"KEEP": "value"}));
    assert!(!get(&user).contains("fixture-other-key"));
    assert!(get(&user).contains("\"future\": true"));
}

#[test]
fn provider_takeover_requires_resolving_higher_scope_routes() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let local = f.project.join(".claude/settings.local.json");
    let original = r#"{"env":{"ANTHROPIC_BASE_URL":"https://old.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-old-token"}}"#;
    put(&user, original);
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Takeover", "https://new.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let library = f.config.join("claude-ctl/providers.json");
    let stored = get(&library);
    let local_original = r#"{"env":{"ANTHROPIC_API_KEY":"fixture-other-key"}}"#;
    put(&local, local_original);
    let (generation, _) = f.read();
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply_replace("1")).err().unwrap().code, "providerRouting");
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply_replace("1")).err().unwrap().code, "providerRouting");
    assert_eq!(get(&user), original);
    assert_eq!(get(&local), local_original);
    assert_eq!(get(&library), stored);
}

#[test]
fn provider_takeover_never_overwrites_invalid_json() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let invalid = "{\n \"env\": ";
    put(&user, invalid);
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Takeover", "https://new.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let library = f.config.join("claude-ctl/providers.json");
    let stored = get(&library);
    let (generation, _) = f.read();
    assert_eq!(f.app.preview_provider_target(generation, "user-settings", &apply_replace("1")).err().unwrap().code, "invalidJson");
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &apply_replace("1")).err().unwrap().code, "invalidJson");
    assert_eq!(get(&user), invalid);
    assert_eq!(get(&library), stored);
}

#[test]
fn provider_takeover_with_an_existing_record_edits_only_owned_and_taken_fields() {
    let mut f = Fixture::new(false);
    let user = f.config.join("settings.json");
    let (generation, _) = f.read();
    let first = f.app.change_provider(generation, provider(
        "Fixture First", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    f.app.update_provider_target(first.generation, "user-settings", &apply("1")).unwrap();
    // An unowned model is allowed alongside the record. Adding the other
    // credential would make the record drift by design, so takeover cannot
    // start from that state.
    put(&user, r#"{"env":{"ANTHROPIC_BASE_URL":"https://first.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-first-token","KEEP":"value"},"model":"old-alias"}"#);
    let (generation, _) = f.read();
    let second = f.app.change_provider(generation, provider(
        "Fixture Second", "https://second.example.invalid", Auth::Bearer, "fixture-second-token", Some("new-alias"),
    )).unwrap();
    let plan = serde_json::to_value(f.app.preview_provider_target(second.generation, "user-settings", &apply_replace("2")).unwrap()).unwrap();
    let fields = plan["fields"].as_array().unwrap();
    assert!(fields.iter().any(|field| field["path"] == json!(["model"])
        && field["replace"] == true && field["remove"] == false));
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_BASE_URL"])
        && field["replace"] == false && field["remove"] == false));
    assert!(fields.iter().any(|field| field["path"] == json!(["env", "ANTHROPIC_AUTH_TOKEN"])
        && field["replace"] == false && field["remove"] == false));
    let applied = f.app.update_provider_target(second.generation, "user-settings", &apply_replace("2")).unwrap();
    assert_eq!(read_json(&user)["env"], json!({
        "ANTHROPIC_BASE_URL": "https://second.example.invalid",
        "ANTHROPIC_AUTH_TOKEN": "fixture-second-token",
        "KEEP": "value"
    }));
    assert_eq!(read_json(&user)["model"], "new-alias");
    f.app.update_provider_target(applied.generation, "user-settings", &TargetAction::Disconnect).unwrap();
    let actual = read_json(&user);
    assert_eq!(actual["env"], json!({"KEEP": "value"}));
    assert!(actual.get("model").is_none());
}

#[test]
fn user_destination_cannot_also_be_the_current_project_shared_file() {
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let snapshot = f.app.select(f.home.clone()).unwrap();
    let error = f.app.update_provider_target(snapshot.generation, "user-settings", &apply("1")).err().unwrap();
    assert_eq!(error.code, "blocked");
    assert!(!f.config.join("settings.json").exists());
}

#[test]
fn provider_records_follow_the_path_across_projects_and_restart() {
    let mut f = Fixture::new(false);
    let other = f._dir.path().join("second-project");
    fs::create_dir(&other).unwrap();
    let local = f.project.join(".claude/settings.local.json");
    let other_local = other.join(".claude/settings.local.json");
    let library = f.config.join("claude-ctl/providers.json");
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", Some("fixture-alias"),
    )).unwrap();
    let applied = f.app.update_provider_target(saved.generation, "local-settings", &apply("1")).unwrap();
    let first = get(&local);
    let app_store = get(&library);
    let selected = f.app.select(other.clone()).unwrap();
    assert_eq!(get(&local), first);
    assert_eq!(get(&library), app_store);
    assert!(!other_local.exists());
    let generation = selected.generation;
    assert_eq!(provider_target(&serde_json::to_value(selected).unwrap(), "local-settings")["status"], "idle");
    assert_eq!(f.app.update_provider_target(applied.generation, "local-settings", &TargetAction::Disconnect).err().unwrap().code, "conflict");
    f.app.update_provider_target(generation, "local-settings", &apply("1")).unwrap();
    let other_written = get(&other_local);
    assert_eq!(read_json(&other_local)["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-first-token");
    let mut reopened = Store::isolated(f.home.clone(), None, f.policy.clone(), f.project.clone()).unwrap();
    let loaded = reopened.inspect().unwrap();
    let edit = ProfileChange::Save { id: Some("1".into()), draft: ProfileDraft {
        name: "Edited Gateway".into(), base_url: None, auth: Auth::Bearer, credential: Some("fixture-replacement".into()),
        model: None, models: vec![], force_max_effort: false,
    }};
    let edited = reopened.change_provider(loaded.generation, edit).unwrap();
    let generation = edited.generation;
    assert_eq!(provider_target(&serde_json::to_value(edited).unwrap(), "local-settings")["status"], "profileChanged");
    assert_eq!(get(&local), first);
    // Unrelated external edits require a reload, not adoption of the changed file.
    put(&local, &first.replace("\"model\":", "\"future\": 9007199254740993, \"model\":"));
    assert_eq!(reopened.update_provider_target(generation, "local-settings", &TargetAction::Disconnect).err().unwrap().code, "conflict");
    let reloaded = reopened.inspect().unwrap();
    reopened.update_provider_target(reloaded.generation, "local-settings", &TargetAction::Disconnect).unwrap();
    assert_eq!(read_json(&local)["env"], json!({}));
    assert!(get(&local).contains("\"future\": 9007199254740993"));
    assert_eq!(get(&other_local), other_written);
    let other_snapshot = reopened.select(other).unwrap();
    let generation = other_snapshot.generation;
    let drifted = other_written.replace("fixture-first-token", "external-token");
    put(&other_local, &drifted);
    assert_eq!(reopened.preview_provider_target(generation, "local-settings", &TargetAction::Disconnect).err().unwrap().code, "conflict");
    let current = reopened.inspect().unwrap();
    let generation = current.generation;
    assert_eq!(provider_target(&serde_json::to_value(current).unwrap(), "local-settings")["status"], "drift");
    assert_eq!(reopened.update_provider_target(generation, "local-settings", &TargetAction::Disconnect).err().unwrap().code, "providerDrift");
    assert_eq!(reopened.update_provider_target(generation, "local-settings", &apply("1")).err().unwrap().code, "providerDrift");
    assert_eq!(reopened.change_provider(generation, ProfileChange::Delete { id: "1".into() }).err().unwrap().code, "providerInUse");
    let plan = reopened.preview_provider_target(generation, "local-settings", &TargetAction::Forget).unwrap();
    assert!(plan.settings_path.is_none());
    assert!(plan.fields.is_empty());
    let cleared = reopened.update_provider_target(generation, "local-settings", &TargetAction::Forget).unwrap();
    assert_eq!(get(&other_local), drifted);
    assert_eq!(reopened.update_provider_target(cleared.generation, "local-settings", &apply("1")).err().unwrap().code, "providerExisting");
}

#[test]
fn interrupted_provider_records_reconcile_without_replaying_settings() {
    use sha2::{Digest, Sha256};
    let mut f = Fixture::new(false);
    let library = f.config.join("claude-ctl/providers.json");
    let user = f.config.join("settings.json");
    let (generation, _) = f.read();
    let saved = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    f.app.update_provider_target(saved.generation, "user-settings", &apply("1")).unwrap();
    let native = get(&user);
    let active = read_json(&library);
    let key = user.to_str().unwrap();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(native.as_bytes()));
    let mut intent = active.clone();
    intent["applications"][key] = json!({
        "state":"pending", "before": null, "after": active["applications"][key]["binding"],
        "before_hash": null, "after_hash": hash,
    });
    let pending = intent.to_string();
    // First simulate interruption after native replacement but before finalizing.
    fs::write(&library, &pending).unwrap();
    let (generation, snapshot) = f.read();
    let target = provider_target(&snapshot, "user-settings");
    assert_eq!(target["pending"], true);
    assert_eq!(target["status"], "applied");
    assert_eq!(get(&library), pending);
    let plan = f.app.preview_provider_target(generation, "user-settings", &TargetAction::Finalize).unwrap();
    assert!(plan.settings_path.is_none());
    f.app.update_provider_target(generation, "user-settings", &TargetAction::Finalize).unwrap();
    assert_eq!(get(&user), native);
    assert_eq!(read_json(&library), active);

    // A different file matches neither side. Clearing the record cannot touch it.
    fs::write(&library, &pending).unwrap();
    let external = format!("{native}\n");
    put(&user, &external);
    let (generation, snapshot) = f.read();
    assert_eq!(provider_target(&snapshot, "user-settings")["status"], "drift");
    assert_eq!(f.app.update_provider_target(generation, "user-settings", &TargetAction::Finalize).err().unwrap().code, "providerDrift");
    f.app.update_provider_target(generation, "user-settings", &TargetAction::Forget).unwrap();
    assert_eq!(get(&user), external);

    // Finally simulate interruption before creating the target. It stays missing.
    fs::write(&library, &pending).unwrap();
    fs::remove_file(&user).unwrap();
    let (generation, snapshot) = f.read();
    assert_eq!(provider_target(&snapshot, "user-settings")["status"], "idle");
    assert_eq!(provider_target(&snapshot, "user-settings")["pending"], true);
    assert_eq!(get(&library), pending);
    let resolved = f.app.update_provider_target(generation, "user-settings", &TargetAction::Finalize).unwrap();
    assert!(!user.exists());
    assert_eq!(provider_target(&serde_json::to_value(resolved).unwrap(), "user-settings")["pending"], false);
    assert!(read_json(&library)["applications"].get(key).is_none());
}

#[cfg(unix)]
#[test]
fn provider_files_with_credentials_are_private_by_default() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = Fixture::new(false);
    let (generation, _) = f.read();
    let snapshot = f.app.change_provider(generation, provider(
        "Fixture Gateway", "https://first.example.invalid", Auth::Bearer, "fixture-first-token", None,
    )).unwrap();
    let dir = f.config.join("claude-ctl");
    let path = dir.join("providers.json");
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir) & 0o077, 0);
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&dir.join("providers.lock")), 0o600);
    let user = f.config.join("settings.json");
    put(&user, "{}");
    fs::set_permissions(&user, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(f.app.update_provider_target(snapshot.generation, "user-settings", &apply("1")).is_err());
    let (generation, _) = f.read();
    f.app.update_provider_target(generation, "user-settings", &apply("1")).unwrap();
    assert_eq!(mode(&user), 0o600);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let (_, data) = f.read();
    assert_eq!(data["providers"]["issue"]["code"], "blocked");
    assert!(data["providers"]["profiles"].as_array().unwrap().is_empty());
}
