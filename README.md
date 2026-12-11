# claude-ctl

Claude Code 原生配置的桌面编辑器。使用 Tauri、React 和 TypeScript，界面沿用相邻 `omp-ctl` 的控制台布局；不迁移配置，也不需要运行参考项目。不提供聊天或推理请求；服务商页仅在确认后请求网关的模型列表。

## 启动

需要 Rust 与 Cargo（本次使用 Rust/Cargo 1.97 工具链）、Bun 和 Tauri CLI 2.x，以及 [Tauri 平台依赖](https://v2.tauri.app/start/prerequisites/)。Linux 桌面需要 GTK 3、WebKitGTK 4.1；本次在 Arch Linux 验证。若尚未安装 Tauri CLI，可用 `cargo install tauri-cli --version 2.11.4 --locked`。

在 `claude-ctl` 根目录构建包含前端资源的本地程序，不生成安装包：

```bash
(cd web && bun install --frozen-lockfile)
cargo tauri build --debug --no-bundle
./target/debug/claude-ctl
```

要以另一个启动目录打开应用，先进入那个目录，再用绝对路径运行上述二进制文件。也可在应用顶部选择项目。切换只重新读取目标配置，不写文件。开发模式：在本仓库根目录执行 `cargo tauri dev`，Vite 只监听本机回环地址。X11 如遇 WebKit 空白窗口，可在启动前设置 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。

## 支持范围

以 **Claude Code CLI 2.1.345** 为兼容基准，依据官方的[配置与优先级](https://code.claude.com/docs/en/settings)、[设置项参考](https://code.claude.com/docs/en/settings-reference)、[权限](https://code.claude.com/docs/en/permissions)、[Hooks](https://code.claude.com/docs/en/hooks)和 [MCP](https://code.claude.com/docs/en/mcp)文档。此应用不检测或启动当前机器上的 CLI；总览显示的是兼容基准，不是已安装版本。

| 页面 | 可以查看和修改的范围 |
| --- | --- |
| 总览 | 启动目录、Git 根目录、本地 MCP 项目键、文件路径和状态、已记录的工作区信任。 |
| 服务商 | 保存、编辑和删除多个 Anthropic Messages 兼容网关档案。可手填模型 ID，或确认请求并选择网关返回的 ID。单独确认后将已保存档案应用到用户级或项目本地设置。 |
| 设置 | 可按名称、键名和说明搜索。结构化表单覆盖模型、通用与单模型 `effortLevel`、`maxEffortLevel`、`fallbackModel`、`modelPicker`、语言、输出风格、思考、快速模式、提示缓存、等待提示、会话保留期、`autoCompactWindow`、`statusLine`、`fileSuggestion`、`env`。整个设置文件另有高级 JSON。 |
| 权限 | 按来源查看和编辑 `allow`、`ask`、`deny`，以及 `defaultMode`、`additionalDirectories`、工作目录外的读写限制。匹配顺序为 `deny` → `ask` → `allow`。共享项目授权需要工作区信任；父目录的信任不能替代它。 |
| Hooks | 按事件、matcher 和动作查看和编辑；内置动作 `command`、`http`、`prompt`、`agent`、`mcp_tool`。组 JSON 可补充选项；全局 Hook 开关及 HTTP 策略字段通过设置文件的高级 JSON 编辑。不会执行动作。 |
| MCP | 按文件作用域新增、内联编辑或删除单个条目。支持 `stdio`、`http`、`sse`、`ws`，兼容已有 `streamable-http` 配置；条目 JSON 可补充 `env`、`headers` 等。同名条目整体按本地 → 项目 → 用户取值，不拼接字段。项目批准是文件预览，不是连接状态。 |

设置表单和后端校验使用同一份 [字段定义](core/src/schema.rs)。设置页可搜索的 JSON 键：

- 模型：`model`、`effortLevel`、`maxEffortLevel`、`modelSettings`、`fallbackModel`、`modelPicker`。较新模型的用户默认强度应保存在 `modelSettings` 的规范模型 ID 下。
- 显示与运行选项：`language`、`outputStyle`、`alwaysThinkingEnabled`、`showThinkingSummaries`、`fastMode`、`fastModePerSessionOptIn`、`promptCacheTtl`、`subagentPromptCacheTtl`、`spinnerTipsEnabled`。
- 其它：`cleanupPeriodDays`、`desktopSessionCleanupPeriodDays`、`autoCompactWindow`、`statusLine`、`fileSuggestion`、`env`。

没有收录的键或 Hook 事件不会因为未收录而被删除。更复杂的键可通过高级 JSON 编辑，不等于应用能判定这些键在 CLI 中的效果。

## 文件和优先级

| 作用域 | 设置、权限和 Hooks | MCP |
| --- | --- | --- |
| 用户 | `~/.claude/settings.json` | `~/.claude.json` → `mcpServers` |
| 项目共享 | 启动目录的 `.claude/settings.json` | 启动目录的 `.mcp.json` → `mcpServers`；也读取祖先目录中的同名文件。跳过文件系统根目录，距离较近的来源优先。祖先来源只读，请切换到该目录后再编辑。 |
| 项目本地 | `.claude/settings.local.json`；通常是 Git 根目录，linked worktree 使用主检出目录 | `~/.claude.json` → `projects[项目键].mcpServers`。Git 仓库中使用主检出目录；非 Git 目录使用启动目录。 |
| 组织托管 | `managed-settings.json` 及 `managed-settings.d/*.json`，只读 | `managed-mcp.json` 和托管设置中的 `managedMcpServers`，只读。独占的 `managed-mcp.json` 会屏蔽普通文件中的 MCP 配置。 |

- 启动应用时可设置绝对路径 `CLAUDE_CONFIG_DIR`；此时用户设置为 `$CLAUDE_CONFIG_DIR/settings.json`，MCP 状态文件为 `$CLAUDE_CONFIG_DIR/.claude.json`。不从正在运行的 Claude Code 进程推断环境变量。
- Git 外、Windows、主检出目录是主目录或所有权检查不通过时，项目本地设置可能仍在启动目录。旧版留在启动目录的本地设置继续纳入预览但只读。路径或 Git 元数据不明确时，显示提示，不猜测本地 MCP 项目键。
- 托管目录：Linux `/etc/claude-code`、macOS `/Library/Application Support/ClaudeCode`、Windows `%ProgramFiles%\ClaudeCode`。设置文件按主文件、按文件名排序的非隐藏 JSON 逐个读取并显示来源。
- 常规标量的优先级：托管 → `--settings` → 项目本地 → 项目共享 → 用户。权限列表按来源合并，模型强度上限取较低值，部分设置只能列出来源而不能确定单一结果。
- 启动参数、运行环境、远程托管、系统 MDM 策略及实际连接状态均未知。MCP 祖先文件预览不模拟 CLI 进程的 `CLAUDE_CODE_AUTOMOUNT_ROOTS` 排除项。发现磁盘上的 MCP 允许／拒绝列表或插件限制时会提示，但不模拟其筛选。项目 MCP 批准只反映可读文件中适用的 `enabledMcpjsonServers`、`disabledMcpjsonServers`、`enableAllProjectMcpServers`；应用不写信任状态或自动批准服务器。

## 写入和隐私

- 每次保存或删除先列出实际文件、作用域和 JSON 位置，等待确认。保存重读目标并与载入内容比较；外部修改、重新加载或切换项目导致的旧编辑会被拒绝。已有无效 JSON 显示行列位置，不允许从应用覆盖。
- 常规编辑仅修改指定条目，保留其它字段和未知键。写入使用同目录临时文件和原子替换；检测的是最终比较之前发生的外部修改，不是与任意其他写入进程的原子比较交换。应用不接管链接或更改 Git 忽略规则。显式保存整个高级 JSON 是整份文件替换。
- 预览默认遮蔽环境变量值、命令、参数、URL、请求头及其他可能敏感的值。编辑时需显式显示原文。MCP 页面只开放单条服务器数据，不开放 `.claude.json` 全文、备份或导出。不读取 Claude Code 的登录凭据文件或会话历史，不把配置正文写入日志。Hook 和 MCP 编辑都只做静态检查。

## 服务商档案

- 档案与凭据默认保存在 `~/.claude/claude-ctl/providers.json`。设置 `CLAUDE_CONFIG_DIR` 时改用该目录下的 `claude-ctl/providers.json`。这是本应用的档案文件，Claude Code 不读取它。新增、编辑和删除档案不会改动 Claude Code 的设置；删除档案也不会撤销已应用的设置。
- 档案中的凭据为**明文**，界面不显示已保存的凭据。Unix 上新建的档案目录为 `0700`、档案文件为 `0600`；拒绝读取其他用户可访问或不归当前用户所有的档案。Windows 依赖所在目录的访问控制。不要把含凭据的目录放在仓库或共享位置。如果 `~/.claude` 或档案路径中的任一目录是符号链接，服务商页不会读取档案；可将 `CLAUDE_CONFIG_DIR` 指向不经链接的真实目录。
- 按网关要求选择 Bearer Token（`ANTHROPIC_AUTH_TOKEN`）或 API Key（`ANTHROPIC_API_KEY`）。更换网关地址或认证方式时重新输入凭据。仅在确认请求地址后发送一次 `GET /v1/models?limit=1000`，不跟随重定向，不使用代理，不执行凭据命令，不读取登录凭据或发送提示词。使用 HTTPS；只允许回环 IP 使用 HTTP。接口不可用时可手填模型 ID；探测不启用 Claude Code 自己的启动时探测，也不验证模型可用于会话。
- 「应用」需要先核对网关地址、选择目标作用域。确认框显示实际写入路径，确认后原子更新该文件的 `env.ANTHROPIC_BASE_URL`、所选的认证变量和可选的 `model`，移除**同一文件**的另一种认证变量，保持其余内容不变。只允许写用户级或项目本地文件，不写项目共享文件；Unix 上写入凭据的设置文件会设为 `0600`。有其他已读文件的路由或认证冲突时会拒绝，不修改其它文件。用户级设置可能影响其他项目；应用只检查当前项目可读的文件。其他项目、启动参数、进程环境变量和运行中的会话不在此预览内。

网关字段见官方[连接到 LLM 网关](https://code.claude.com/docs/en/llm-gateway-connect)和[网关模型列表格式](https://code.claude.com/docs/en/llm-gateway-protocol#model-discovery)。项目说明、`.claude/rules/`、Skills、Agents、自定义命令、Plugins、按键和备份暂未实现。

## 验证

```bash
cargo test --locked -p claude-ctl-core
cargo test --locked -p claude-ctl gateway::tests
bash scripts/check-desktop.sh
```

桌面脚本使用已构建的本地程序，需要 Linux、Xvfb、`xdotool`、D-Bus、AT-SPI、系统 Python 的 PyGObject 与 ImageMagick；不会读取现有用户配置。可把二进制的绝对路径作为参数。测试覆盖项和 1440×900 同尺寸截图见[桌面验收记录](docs/verification.md)。
