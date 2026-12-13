use crate::{Error, Result, Scope, disk};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    String,
    Boolean,
    Integer,
    Enum,
    Strings,
    Object,
    Attribution,
    Hooks,
    Rules,
}
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Merge {
    Replace,
    Append,
    MinEffort,
    PerModel,
    TrueWins,
    Hooks,
    Unknown,
}
#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Page {
    Settings,
    Permissions,
    Hooks,
    Mcp,
    Policy,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Definition {
    pub key: &'static str,
    label: &'static str,
    zh_label: &'static str,
    description: &'static str,
    zh_description: &'static str,
    pub kind: Kind,
    pub choices: &'static [&'static str],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<u64>,
    pub scopes: &'static [Scope],
    pub merge: Merge,
    pub page: Page,
}

const ALL: &[Scope] = &[Scope::User, Scope::Project, Scope::Local, Scope::Managed];
const USER_MANAGED: &[Scope] = &[Scope::User, Scope::Managed];
const MANAGED: &[Scope] = &[Scope::Managed];
pub(crate) const EFFORT: &[&str] = &["low", "medium", "high", "xhigh"];
pub(crate) const EFFORT_OVERRIDE: &[&str] = &["low", "medium", "high", "xhigh", "max", "auto", "unset"];
const CAPS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

macro_rules! def {
    ($key:literal, $label:literal, $zh:literal, $kind:ident, $choices:expr, $scopes:ident, $merge:ident, $page:ident, $en:literal, $cn:literal $(, $min:literal)?) => {
        Definition { key: $key, label: $label, zh_label: $zh, description: $en, zh_description: $cn,
            kind: Kind::$kind, choices: $choices, minimum: def!(@minimum $($min)?),
            scopes: $scopes, merge: Merge::$merge, page: Page::$page }
    };
    (@minimum) => { None };
    (@minimum $min:literal) => { Some($min) };
}

pub(crate) static DEFINITIONS: &[Definition] = &[
    def!(
        "model",
        "Default model",
        "默认模型",
        String,
        &[],
        ALL,
        Replace,
        Settings,
        "Model alias or full ID for new sessions. Focus the editable picker to read configured entries and request the native gateway model list. No input or prompts are sent. Flags and environment may override this value.",
        "新会话使用的模型别名或完整 ID。主动聚焦下拉读取已有条目并请求原生网关的模型列表，不发送输入或提示词；启动参数和环境变量可能覆盖此值。"
    ),
    def!(
        "effortLevel",
        "Fallback effort",
        "默认推理强度",
        Enum,
        EFFORT,
        ALL,
        PerModel,
        Settings,
        "Fallback for models without a per-model value. For newer models, set the user preference under modelSettings.",
        "未设单模型强度时的通用值。较新的模型需在用户级 modelSettings 下配置。"
    ),
    def!(
        "env.CLAUDE_CODE_EFFORT_LEVEL",
        "Effort override",
        "推理强度覆盖",
        Enum,
        EFFORT_OVERRIDE,
        ALL,
        Replace,
        Settings,
        "Overrides saved model effort and the fallback, including max where supported. User scope may affect other projects; model and policy caps still apply. auto/unset uses the API default, not the saved preference. Remove this variable to restore saved preferences.",
        "覆盖单模型和默认推理强度，支持 max；用户范围可能影响其他项目，仍受模型和组织上限限制。auto/unset 使用 API 默认值，不使用已保存强度；移除此变量才恢复配置中的强度。"
    ),
    def!(
        "modelSettings",
        "Per-model settings",
        "单模型设置",
        Object,
        &[],
        ALL,
        PerModel,
        Settings,
        "Model-specific effort and compaction settings. Within one file, model effort overrides the fallback.",
        "按模型配置推理强度和压缩；同一文件中，单模型强度优先于通用值。"
    ),
    def!(
        "maxEffortLevel",
        "Maximum effort",
        "推理强度上限",
        Enum,
        CAPS,
        ALL,
        MinEffort,
        Settings,
        "The lowest cap across settings applies. Max leaves effort uncapped.",
        "采用各文件中最低的上限；max 表示不限制。"
    ),
    def!(
        "fallbackModel",
        "Fallback models",
        "回退模型",
        Strings,
        &[],
        ALL,
        Replace,
        Settings,
        "Ordered model aliases or IDs used for fallback. The highest file supplies the entire chain.",
        "按顺序填写回退模型别名或 ID；采用优先级最高文件的整条列表。"
    ),
    def!(
        "modelPicker",
        "Model picker entries",
        "模型选择器条目",
        Object,
        &[],
        USER_MANAGED,
        Replace,
        Settings,
        "Whole object with options (model, optional label, description, behavesAs) and optional replaceBuiltInOptions. User settings only outside policy.",
        "填写整个对象：options 条目含 model，可选 label、description、behavesAs；可选 replaceBuiltInOptions。非托管范围仅支持用户设置。"
    ),
    def!(
        "language",
        "Response language",
        "回复语言",
        String,
        &[],
        ALL,
        Replace,
        Settings,
        "Language Claude Code should use in responses.",
        "Claude Code 回复时使用的语言。"
    ),
    def!(
        "outputStyle",
        "Output style",
        "输出风格",
        String,
        &[],
        ALL,
        Replace,
        Settings,
        "Name of a built-in or custom output style.",
        "内置或自定义输出风格的名称。"
    ),
    def!(
        "alwaysThinkingEnabled",
        "Extended thinking",
        "扩展思考",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Toggles thinking where supported. Has no effect on always-thinking models.",
        "在支持关闭思考的模型上切换该选项；不影响始终思考的模型。"
    ),
    def!(
        "showThinkingSummaries",
        "Show thinking summaries",
        "显示思考摘要",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Changes visibility of thinking summaries, not reasoning or token spend.",
        "只改变思考摘要是否可见，不改变推理过程和用量。"
    ),
    def!(
        "fastMode",
        "Fast mode",
        "快速模式",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Use fast mode where supported. It may use a higher price tier.",
        "在支持的模型上使用快速模式，可能产生更高费用。"
    ),
    def!(
        "fastModePerSessionOptIn",
        "Require fast-mode opt-in",
        "每次会话手动启用快速模式",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Do not enable saved fast mode automatically at the start of a session.",
        "不在会话启动时自动启用已保存的快速模式。"
    ),
    def!(
        "promptCacheTtl",
        "Prompt cache lifetime",
        "提示缓存有效期",
        Enum,
        &["5m", "1h"],
        ALL,
        Replace,
        Settings,
        "Cache lifetime for the main conversation. One-hour writes cost more.",
        "主会话缓存的有效期；写入一小时缓存费用更高。"
    ),
    def!(
        "subagentPromptCacheTtl",
        "Subagent cache lifetime",
        "子代理缓存有效期",
        Enum,
        &["5m", "1h"],
        ALL,
        Replace,
        Settings,
        "Cache lifetime for subagents and other non-main requests.",
        "子代理和其他非主会话请求的缓存有效期。"
    ),
    def!(
        "spinnerTipsEnabled",
        "Spinner tips",
        "显示等待提示",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Show inline tips while Claude Code is working.",
        "Claude Code 工作时显示提示。"
    ),
    def!(
        "cleanupPeriodDays",
        "Session retention (days)",
        "会话保留天数",
        Integer,
        &[],
        ALL,
        Replace,
        Settings,
        "Days before old session files are eligible for cleanup; minimum 1.",
        "旧会话文件保留天数，最少 1 天。",
        1
    ),
    def!(
        "desktopSessionCleanupPeriodDays",
        "Desktop session retention",
        "桌面会话保留天数",
        Integer,
        &[],
        USER_MANAGED,
        Replace,
        Settings,
        "Minimum 0; 0 disables the age limit for Desktop and Cowork transcripts.",
        "最少 0 天；0 表示不限制 Desktop 或 Cowork 会话记录的保留时间。",
        0
    ),
    def!(
        "autoCompactWindow",
        "Automatic compaction window",
        "自动压缩窗口",
        Integer,
        &[],
        ALL,
        PerModel,
        Settings,
        "Token threshold of at least 100000. Model-specific values, flags, and environment may override it.",
        "以 token 为单位，至少 100000；单模型配置、启动参数和环境变量可能覆盖此值。",
        100_000
    ),
    def!(
        "statusLine",
        "Custom status line",
        "自定义状态行",
        Object,
        &[],
        ALL,
        Unknown,
        Settings,
        "Command object with type=command, command, and optional padding, refreshInterval, or hideVimModeIndicator. Hook policy can restrict this command.",
        "填写 type=command 与 command，可选 padding、refreshInterval、hideVimModeIndicator。Hook 策略可能限制此命令。"
    ),
    def!(
        "fileSuggestion",
        "Custom file suggestions",
        "自定义文件建议",
        Object,
        &[],
        ALL,
        Unknown,
        Settings,
        "Command object with type=command and command, used for @ path suggestions.",
        "填写 type=command 与 command，用于 @ 文件路径建议。"
    ),
    def!(
        "env",
        "Environment values",
        "环境变量",
        Object,
        &[],
        ALL,
        Unknown,
        Settings,
        "Map of variable names to strings. Project values may require trust; values are not expanded here.",
        "变量名到字符串的映射。项目值可能要求信任；此处不展开变量。"
    ),
    def!(
        "attribution",
        "Git commit and PR attribution",
        "Git 提交和 PR 署名",
        Attribution,
        &[],
        ALL,
        Unknown,
        Settings,
        "Control the Co-Authored-By trailer, PR attribution, and cloud or Remote Control session link. Setting commit or pr takes precedence over the deprecated includeCoAuthoredBy. Does not change the Git author or commit signing.",
        "控制 Claude Code 添加的提交署名（Co-Authored-By）、PR 署名及云端或 Remote Control 会话链接。设置 commit 或 pr 后不再使用旧版 includeCoAuthoredBy。不更改 Git 作者或提交签名。"
    ),
    def!(
        "includeGitInstructions",
        "Built-in Git instructions",
        "内置 Git 指令",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Include Claude Code’s built-in commit and PR instructions and, in local sessions, the initial Git status snapshot. On by default.",
        "默认开启，提供内置提交和 PR 指令；本地会话还会附上启动时的 Git 状态。"
    ),
    def!(
        "plansDirectory",
        "Plan files directory",
        "计划文件目录",
        String,
        &[],
        ALL,
        Replace,
        Settings,
        "Store plan files under this path relative to the project root, such as docs/plans. If unset or unusable, Claude Code uses its default plans directory.",
        "填写项目根目录下的相对路径，例如 docs/plans。未设置或路径不可用时，Claude Code 使用默认计划目录。"
    ),
    def!(
        "autoMemoryEnabled",
        "Automatic memory",
        "自动记忆",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Off stops Claude Code from reading or writing its auto-memory directory. On by default; launch options and the environment can override it.",
        "关闭后 Claude Code 不读取或写入自动记忆目录。默认开启，启动参数或环境变量可覆盖。"
    ),
    def!(
        "autoCompactEnabled",
        "Automatic compaction",
        "自动压缩上下文",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Compact near the configured window. Off also disables idle compaction, but does not disable manual compaction. On by default.",
        "接近配置的窗口时自动压缩会话。关闭后也不会空闲压缩，但仍可手动压缩。默认开启。"
    ),
    def!(
        "idleCompaction",
        "Idle compaction",
        "空闲时压缩会话",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Allow idle compaction for eligible long conversations using the one-hour prompt cache. On by default; requires automatic compaction.",
        "允许对使用一小时提示缓存且符合条件的长会话做空闲压缩。默认开启，需启用自动压缩。"
    ),
    def!(
        "respectGitignore",
        "Respect .gitignore in file picker",
        "文件选择器遵循 .gitignore",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Hide paths matched by .gitignore in the @ file picker. When unset in settings, Claude Code can fall back to its state file.",
        "在 @ 文件选择器中隐藏 .gitignore 匹配的路径。设置文件都未填写时，Claude Code 可使用状态文件里的值。"
    ),
    def!(
        "showTurnDuration",
        "Show turn duration",
        "显示单轮耗时",
        Boolean,
        &[],
        ALL,
        Replace,
        Settings,
        "Show the time spent after each response. When unset in settings, Claude Code can fall back to its older state-file value.",
        "每次回复后显示耗时。设置文件都未填写时，Claude Code 可使用旧状态文件里的值。"
    ),
    def!(
        "spinnerVerbs",
        "Waiting indicator verbs",
        "等待提示动词",
        Object,
        &[],
        ALL,
        Unknown,
        Settings,
        "Set mode to append or replace and verbs to an array of strings. An empty replacement keeps the built-in verbs.",
        "填写 mode（append 或 replace）和字符串数组 verbs。使用 replace 且数组为空时，保留内置动词。"
    ),
    def!(
        "autoUpdatesChannel",
        "Update channel",
        "更新渠道",
        Enum,
        &["latest", "stable"],
        ALL,
        Replace,
        Settings,
        "Choose latest (the default) or stable. Homebrew installations follow their cask instead.",
        "选择 latest（默认）或 stable。通过 Homebrew 安装的版本跟随所安装的 cask。"
    ),
    def!(
        "permissions.allow",
        "Allow rules",
        "允许规则",
        Rules,
        &[],
        ALL,
        Append,
        Permissions,
        "Allow rules are evaluated after deny and ask, and some need workspace trust.",
        "在拒绝和询问规则之后判定；部分允许规则需要工作区信任。"
    ),
    def!(
        "permissions.ask",
        "Ask rules",
        "询问规则",
        Rules,
        &[],
        ALL,
        Append,
        Permissions,
        "Require confirmation when the tool matches, unless already denied.",
        "匹配的工具调用要求确认；拒绝规则优先。"
    ),
    def!(
        "permissions.deny",
        "Deny rules",
        "拒绝规则",
        Rules,
        &[],
        ALL,
        Append,
        Permissions,
        "A matching deny from any loaded scope wins over allow and ask.",
        "任一已加载作用域的拒绝规则匹配时，优先于询问和允许。"
    ),
    def!(
        "permissions.defaultMode",
        "Default permission mode",
        "默认权限模式",
        Enum,
        &[
            "default",
            "manual",
            "acceptEdits",
            "plan",
            "auto",
            "dontAsk",
            "bypassPermissions"
        ],
        ALL,
        Replace,
        Permissions,
        "Project and local files cannot choose auto or bypassPermissions.",
        "项目共享或项目本地配置不能设置 auto 或 bypassPermissions。"
    ),
    def!(
        "permissions.additionalDirectories",
        "Additional working directories",
        "额外工作目录",
        Strings,
        &[],
        ALL,
        Append,
        Permissions,
        "Additional directories the session can access; project grants wait for trust.",
        "会话可访问的额外目录；项目授予的访问权限依赖工作区信任。"
    ),
    def!(
        "permissions.blockReadsOutsideWorkingDirectories",
        "Restrict external reads",
        "限制读取工作目录外文件",
        Boolean,
        &[],
        ALL,
        TrueWins,
        Permissions,
        "True in any settings file enables the restriction.",
        "任一设置文件中的 true 启用此限制。"
    ),
    def!(
        "permissions.blockWritesOutsideWorkingDirectories",
        "Restrict external writes",
        "限制写入工作目录外文件",
        Boolean,
        &[],
        ALL,
        TrueWins,
        Permissions,
        "True in any settings file enables the restriction.",
        "任一设置文件中的 true 启用此限制。"
    ),
    def!(
        "hooks",
        "Hooks",
        "Hooks",
        Hooks,
        &[],
        ALL,
        Hooks,
        Hooks,
        "Event → matcher group → actions. This editor never runs hooks.",
        "事件 → 匹配条件 → 动作。本编辑器不会执行 Hook。"
    ),
    def!(
        "disableAllHooks",
        "Disable all hooks",
        "禁用全部 Hooks",
        Boolean,
        &[],
        ALL,
        Replace,
        Hooks,
        "Disable hooks, custom status line and custom file-suggestion commands.",
        "禁用 Hooks、自定义状态行和自定义文件建议命令。"
    ),
    def!(
        "allowedHttpHookUrls",
        "Allowed HTTP hook URLs",
        "允许的 HTTP Hook URL",
        Strings,
        &[],
        ALL,
        Append,
        Hooks,
        "An optional allowlist; managed policy can restrict the list further.",
        "可选的允许列表；托管策略可以进一步限制。"
    ),
    def!(
        "httpHookAllowedEnvVars",
        "HTTP hook environment allowlist",
        "HTTP Hook 环境变量允许列表",
        Strings,
        &[],
        ALL,
        Append,
        Hooks,
        "Variables that may be referenced in HTTP hook headers.",
        "HTTP Hook 请求头可引用的变量。"
    ),
    def!(
        "enableAllProjectMcpServers",
        "Approve all project MCP servers",
        "批准全部项目 MCP 服务器",
        Boolean,
        &[],
        ALL,
        Unknown,
        Mcp,
        "Highest eligible file in a trusted workspace; any eligible true otherwise. A rejection still takes precedence.",
        "已信任时取适用文件的最高优先级值，否则任一适用文件的 true 即可。拒绝仍然优先。"
    ),
    def!(
        "enabledMcpjsonServers",
        "Approved project MCP server names",
        "已批准的项目 MCP 服务器名称",
        Strings,
        &[],
        ALL,
        Append,
        Mcp,
        "Allow named entries from .mcp.json.",
        "批准 .mcp.json 中的指定服务器。"
    ),
    def!(
        "disabledMcpjsonServers",
        "Rejected project MCP server names",
        "已拒绝的项目 MCP 服务器名称",
        Strings,
        &[],
        ALL,
        Append,
        Mcp,
        "Reject named project entries regardless of permission mode.",
        "拒绝指定项目服务器，不受权限模式影响。"
    ),
    def!(
        "allowManagedHooksOnly",
        "Only managed hooks",
        "仅允许托管 Hooks",
        Boolean,
        &[],
        MANAGED,
        Replace,
        Policy,
        "Only hooks defined by the managed source are loaded.",
        "只加载组织托管配置中的 Hooks。"
    ),
    def!(
        "allowManagedPermissionRulesOnly",
        "Only managed permission rules",
        "仅应用托管权限规则",
        Boolean,
        &[],
        MANAGED,
        Replace,
        Policy,
        "Ignore non-managed allow, ask and deny rules.",
        "忽略非托管的允许、询问和拒绝规则。"
    ),
    def!(
        "allowManagedMcpServersOnly",
        "Managed MCP allowlist lock",
        "锁定托管 MCP 允许列表",
        Boolean,
        &[],
        MANAGED,
        TrueWins,
        Policy,
        "Restrict the source of the MCP allowlist to organization policy.",
        "将 MCP 允许列表的数据来源限制为组织托管策略。"
    ),
];

pub(crate) const HOOK_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "Setup",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "PreCompact",
    "PostCompact",
    "TeammateIdle",
    "TaskCreated",
    "TaskCompleted",
    "InstructionsLoaded",
    "ConfigChange",
    "WorktreeCreate",
    "WorktreeRemove",
    "Elicitation",
    "ElicitationResult",
    "CwdChanged",
    "FileChanged",
    "DirectoryAdded",
    "PreSkillShellCommand",
    "MessageDisplay",
    "Interrupt",
    "PreModelSwitch",
    "PostModelSwitch",
];
pub(crate) const HOOK_TYPES: &[&str] = &["command", "http", "prompt", "agent", "mcp_tool"];

fn in_scope(def: &Definition, scope: Scope) -> bool {
    def.scopes.contains(&if scope == Scope::LegacyLocal {
        Scope::Local
    } else {
        scope
    })
}

pub(crate) fn at<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match key.split_once('.') {
        Some((parent, child)) => value.get(parent)?.get(child),
        None => value.get(key),
    }
}

pub(crate) fn validate_update(old: &Value, new: &Value, scope: Scope) -> Result<()> {
    if new.get("permissions") != old.get("permissions")
        && new.get("permissions").is_some_and(|v| !v.is_object())
    {
        return Err(invalid("permissions", "expected an object"));
    }
    for def in DEFINITIONS {
        let before = at(old, def.key);
        let after = at(new, def.key);
        if before == after {
            continue;
        }
        if let Some(value) = after {
            if !in_scope(def, scope) {
                return Err(invalid(def.key, "not supported in this scope"));
            }
            if matches!(def.kind, Kind::Hooks) {
                validate_hooks(before, value)?;
            } else if def.key == "modelSettings" {
                validate_models(before, value)?;
            } else if !valid(def, value, scope) {
                return Err(invalid(def.key, "invalid type or value for this scope"));
            }
        }
    }
    Ok(())
}

pub(crate) fn valid(def: &Definition, value: &Value, scope: Scope) -> bool {
    if !in_scope(def, scope) {
        return false;
    }
    match def.kind {
        Kind::String if def.key == "plansDirectory" => {
            value.as_str().is_some_and(project_relative_path)
        }
        Kind::String => value.as_str().is_some_and(|s| !s.trim().is_empty()),
        Kind::Boolean => value.is_boolean(),
        Kind::Integer => safe_integer(value, def.minimum.unwrap_or(1)),
        Kind::Enum => value.as_str().is_some_and(|s| {
            def.choices.contains(&s)
                && !(def.key == "permissions.defaultMode"
                    && matches!(scope, Scope::Project | Scope::Local | Scope::LegacyLocal)
                    && matches!(s, "auto" | "bypassPermissions"))
        }),
        Kind::Strings => string_list(value),
        Kind::Attribution => {
            value.as_bool() == Some(false)
                || (value.is_object()
                    && ["commit", "pr"].iter().all(|key| optional(value, key, Value::is_string).is_ok())
                    && optional(value, "sessionUrl", Value::is_boolean).is_ok())
        }
        Kind::Object if def.key == "spinnerVerbs" => {
            matches!(value.get("mode").and_then(Value::as_str), Some("append" | "replace"))
                && value.get("verbs").is_some_and(string_list)
        }
        Kind::Object if def.key == "env" => string_map(value),
        Kind::Object if def.key == "statusLine" || def.key == "fileSuggestion" => {
            value.get("type").and_then(Value::as_str) == Some("command")
                && need_text(value, "command").is_ok()
                && (def.key != "statusLine"
                    || (optional(value, "padding", |v| safe_integer(v, 0)).is_ok()
                        && optional(value, "refreshInterval", |v| {
                            v.as_f64().is_some_and(|n| n.is_finite() && n >= 1.0)
                        })
                        .is_ok()
                        && optional(value, "hideVimModeIndicator", Value::is_boolean).is_ok()))
        }
        Kind::Object if def.key == "modelPicker" => {
            optional(value, "replaceBuiltInOptions", Value::is_boolean).is_ok()
                && value
                    .get("options")
                    .and_then(Value::as_array)
                    .is_some_and(|items| {
                        items.iter().all(|item| {
                            need_text(item, "model").is_ok()
                                && ["label", "description", "behavesAs"]
                                    .iter()
                                    .all(|key| optional(item, key, Value::is_string).is_ok())
                        })
                    })
        }
        Kind::Object | Kind::Hooks => value.is_object(),
        Kind::Rules => value.as_array().is_some_and(|items| {
            items
                .iter()
                .all(|v| v.as_str().is_some_and(permission_rule))
        }),
    }
}

pub(crate) fn permission_rule(raw: &str) -> bool {
    let raw = raw.trim();
    let name = raw.split_once('(').map_or(raw, |(name, _)| name);
    !name.is_empty()
        && !raw.contains(['\0', '\n', '\r'])
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'*'))
        && (!raw.contains('(') || raw.ends_with(')'))
}

pub(crate) fn validate_mcp(value: &Value) -> Result<()> {
    if !value.is_object() {
        return Err(invalid("MCP entry", "expected an object"));
    }
    let transport = value
        .get("type")
        .map(|v| v.as_str().unwrap_or("?"))
        .unwrap_or("stdio");
    match transport {
        "stdio" => {
            need_text(value, "command")?;
            optional(value, "args", string_list)?;
            optional(value, "env", string_map)?;
            if value.get("type").is_none() && value.get("url").is_some() {
                return Err(invalid(
                    "type",
                    "a remote entry must select http, sse, or ws",
                ));
            }
        }
        "http" | "streamable-http" | "sse" | "ws" => {
            need_url(
                value,
                if transport == "ws" {
                    &["wss://", "ws://"]
                } else {
                    &["https://", "http://"]
                },
            )?;
            optional(value, "headers", string_map)?;
            optional(value, "headersHelper", Value::is_string)?;
        }
        _ => {
            return Err(invalid(
                "type",
                "use stdio, http, streamable-http, sse, or ws",
            ));
        }
    }
    optional(value, "alwaysLoad", Value::is_boolean)?;
    optional(value, "timeout", positive_number)?;
    Ok(())
}

pub(crate) fn mcp_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        && !matches!(name, "workspace" | "claude-in-chrome" | "computer-use")
}

fn validate_models(old: Option<&Value>, value: &Value) -> Result<()> {
    let models = value
        .as_object()
        .ok_or_else(|| invalid("modelSettings", "expected an object"))?;
    for (model, item) in models {
        if old.and_then(|m| m.get(model)) == Some(item) {
            continue;
        }
        if model.trim().is_empty() || !item.is_object() {
            return Err(invalid("modelSettings", "model names must map to objects"));
        }
        let previous = old.and_then(|models| models.get(model));
        // Native settings from another tool may contain preferences this schema
        // does not recognize. Validate only changed fields on a retained model.
        if previous.and_then(|entry| entry.get("effortLevel")) != item.get("effortLevel") {
            optional(item, "effortLevel", |v| {
                v.as_str().is_some_and(|s| EFFORT.contains(&s))
            })?;
        }
        if previous.and_then(|entry| entry.get("maxEffortLevel")) != item.get("maxEffortLevel") {
            optional(item, "maxEffortLevel", |v| {
                v.as_str().is_some_and(|s| CAPS.contains(&s))
            })?;
        }
        if previous.and_then(|entry| entry.get("autoCompactWindow")) != item.get("autoCompactWindow") {
            optional(item, "autoCompactWindow", valid_compact_window)?;
        }
    }
    Ok(())
}

pub(crate) fn valid_compact_window(value: &Value) -> bool {
    value.as_str() == Some("auto") || safe_integer(value, 100_000)
}

fn validate_hooks(old: Option<&Value>, value: &Value) -> Result<()> {
    let events = value
        .as_object()
        .ok_or_else(|| invalid("hooks", "expected an event object"))?;
    for (event, groups) in events {
        // Unknown events are left to the CLI, including events the current schema does not list yet.
        let previous = old.and_then(|o| o.get(event));
        if !HOOK_EVENTS.contains(&event.as_str()) || previous == Some(groups) {
            continue;
        }
        for group in groups
            .as_array()
            .ok_or_else(|| invalid("hooks", "expected an array of matcher groups"))?
        {
            if previous
                .and_then(Value::as_array)
                .is_some_and(|items| items.contains(group))
            {
                continue;
            }
            if !group.is_object() {
                return Err(invalid("hooks", "expected a matcher-group object"));
            }
            optional(group, "matcher", Value::is_string)?;
            let handlers = group
                .get("hooks")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("hooks", "expected an array of actions"))?;
            for handler in handlers {
                let kind = handler
                    .get("type")
                    .and_then(Value::as_str)
                    .ok_or_else(|| invalid("type", "a hook action needs a type"))?;
                match kind {
                    "command" => {
                        need_text(handler, "command")?;
                        optional(handler, "args", string_list)?;
                    }
                    "http" => {
                        need_url(handler, &["https://", "http://"])?;
                        optional(handler, "headers", string_map)?;
                        optional(handler, "allowedEnvVars", string_list)?;
                    }
                    "prompt" | "agent" => {
                        need_text(handler, "prompt")?;
                        optional(handler, "model", Value::is_string)?;
                    }
                    "mcp_tool" => {
                        need_text(handler, "server")?;
                        need_text(handler, "tool")?;
                        optional(handler, "input", Value::is_object)?;
                    }
                    _ => continue,
                }
                optional(handler, "timeout", positive_number)?;
                optional(handler, "statusMessage", Value::is_string)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn parse_entry(raw: &str) -> Result<Value> {
    if raw.len() > disk::MAX_BYTES {
        return Err(invalid("JSON", "the edit exceeds the file size limit"));
    }
    disk::parse(raw)
}

fn invalid(key: &str, rule: &str) -> Error {
    Error::new("invalidValue", format!("{key}: {rule}."))
}
fn project_relative_path(path: &str) -> bool {
    use std::path::{Component, Path};

    if path.trim().is_empty()
        || path.chars().any(char::is_control)
        || (!cfg!(windows) && path.contains('\\'))
    {
        return false;
    }
    let mut depth = 0;
    for part in Path::new(path).components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => (),
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    true
}

fn safe_integer(v: &Value, minimum: u64) -> bool {
    v.as_u64()
        .is_some_and(|n| n >= minimum && n <= 9_007_199_254_740_991)
}
fn string_list(v: &Value) -> bool {
    v.as_array().is_some_and(|v| v.iter().all(Value::is_string))
}
fn string_map(v: &Value) -> bool {
    v.as_object()
        .is_some_and(|v| v.values().all(Value::is_string))
}
fn positive_number(v: &Value) -> bool {
    v.as_f64().is_some_and(|n| n.is_finite() && n > 0.0)
}
fn optional(value: &Value, key: &str, test: fn(&Value) -> bool) -> Result<()> {
    if value.get(key).is_none_or(test) {
        Ok(())
    } else {
        Err(invalid(key, "invalid value"))
    }
}
fn need_text(value: &Value, key: &str) -> Result<()> {
    if value
        .get(key)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        Ok(())
    } else {
        Err(invalid(key, "expected a nonempty string"))
    }
}
fn need_url(value: &Value, schemes: &[&str]) -> Result<()> {
    let url = value.get("url").and_then(Value::as_str).unwrap_or_default();
    if url.starts_with("${")
        || schemes.iter().any(|prefix| {
            url.strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        })
    {
        Ok(())
    } else {
        Err(invalid(
            "url",
            "expected an absolute URL or an environment placeholder",
        ))
    }
}
