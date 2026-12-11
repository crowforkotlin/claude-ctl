use claude_ctl_core::{
    Change, Store,
    providers::{AddressInput, Auth, ProbeInput, ProfileChange, ProfileDraft},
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
        },
    }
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
    let local_original = "{\"unknown\": 9007199254740993, \"env\": {\"OTHER\": \"keep\"}, \"model\":\"sonnet\"}\n";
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
    assert_eq!(f.app.apply_provider(generation, "project-settings", "1").err().unwrap().code, "blocked");

    let first = f.app.apply_provider(generation, "local-settings", "1").unwrap();
    let generation = first.generation;
    let preview = serde_json::to_value(first).unwrap();
    assert_eq!(preview["providers"]["profiles"][0]["matchingFiles"], json!(["local-settings"]));
    assert_eq!(read_json(&local)["env"]["ANTHROPIC_AUTH_TOKEN"], "fixture-first-token");
    assert!(!preview.to_string().contains("fixture-first-token"));
    let second = f.app.apply_provider(generation, "local-settings", "2").unwrap();
    let actual = read_json(&local);
    assert_eq!(actual["env"], json!({
        "OTHER": "keep",
        "ANTHROPIC_BASE_URL": "https://second.example.invalid",
        "ANTHROPIC_API_KEY": "fixture-second-key"
    }));
    assert_eq!(actual["model"], "example/claude-model");
    assert!(get(&local).contains("\"unknown\": 9007199254740993"));
    assert_eq!(get(&user), user_original);
    assert_eq!(get(&shared), shared_original);
    assert_eq!(get(&library), stored);
    assert!(!f.state.exists());

    let written = get(&local);
    f.app.change_provider(second.generation, ProfileChange::Delete { id: "2".into() }).unwrap();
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
    assert_eq!(f.app.apply_provider(snapshot.generation, "user-settings", "1").err().unwrap().code, "conflict");
    assert!(!user.exists());
    let (generation, _) = f.read();
    let drop_in = f.policy.join("managed-settings.d/10-fixture.json");
    put(&drop_in, r#"{"env":{"ANTHROPIC_BASE_URL":"https://managed.example.invalid"}}"#);
    assert_eq!(f.app.apply_provider(generation, "user-settings", "1").err().unwrap().code, "conflict");
    let (generation, _) = f.read();
    assert_eq!(f.app.apply_provider(generation, "user-settings", "1").err().unwrap().code, "providerRouting");
    put(&drop_in, "{}");
    let (generation, _) = f.read();
    put(&local, r#"{"env":{"ANTHROPIC_API_KEY":"fixture-other-key"}}"#);
    assert_eq!(f.app.apply_provider(generation, "user-settings", "1").err().unwrap().code, "conflict");
    let (generation, _) = f.read();
    assert_eq!(f.app.apply_provider(generation, "user-settings", "1").err().unwrap().code, "providerRouting");
    assert!(!user.exists());

    fs::write(&library, "{\n invalid").unwrap();
    let (generation, preview) = f.read();
    assert_eq!(preview["providers"]["issue"]["code"], "invalidJson");
    assert!(f.app.change_provider(generation, ProfileChange::Delete { id: "1".into() }).is_err());
    assert_eq!(get(&library), "{\n invalid");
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
    let user = f.config.join("settings.json");
    put(&user, "{}");
    fs::set_permissions(&user, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(f.app.apply_provider(snapshot.generation, "user-settings", "1").is_err());
    let (generation, _) = f.read();
    f.app.apply_provider(generation, "user-settings", "1").unwrap();
    assert_eq!(mode(&user), 0o600);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let (_, data) = f.read();
    assert_eq!(data["providers"]["issue"]["code"], "blocked");
    assert!(data["providers"]["profiles"].as_array().unwrap().is_empty());
}
