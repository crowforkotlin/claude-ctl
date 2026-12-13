# claude-ctl

Claude Code 原生配置的桌面编辑器。使用 Tauri、React 和 TypeScript，直接读取并编辑 Claude Code 的原生配置文件，覆盖总览、服务商、设置、权限、Hooks 和 MCP。默认浅色青绿主题，支持深色和配色切换。不迁移、不接管现有配置，也不维护第二份配置；不提供聊天或推理请求；设置和服务商页只在主动打开模型下拉时请求网关模型列表，页面加载和切换项目不发请求。

![claude-ctl 总览（示例项目）](docs/screenshots/overview-light.png)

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
| 服务商 | 每个网关档案可保存多个模型和一个可选的默认模型。打开下拉获取模型，也可手填。在选定的用户或项目本地文件中启用、切换或断开；每次操作只需一次写入确认。 |
| 设置 | 可按名称、键名和说明搜索。「上下文与长对话」提供上下文预设、自定义 K 值和通用／已有模型的压缩阈值；其他已收录字段按行编辑。整个设置文件另有高级 JSON。 |
| 权限 | 按来源查看和编辑 `allow`、`ask`、`deny`，以及 `defaultMode`、`additionalDirectories`、工作目录外的读写限制。匹配顺序为 `deny` → `ask` → `allow`。共享项目授权需要工作区信任；父目录的信任不能替代它。 |
| Hooks | 按事件、matcher 和动作查看和编辑；内置动作 `command`、`http`、`prompt`、`agent`、`mcp_tool`。组 JSON 可补充选项；全局 Hook 开关及 HTTP 策略字段通过设置文件的高级 JSON 编辑。不会执行动作。 |
| MCP | 按文件作用域新增、内联编辑或删除单个条目。支持 `stdio`、`http`、`sse`、`ws`，兼容已有 `streamable-http` 配置；条目 JSON 可补充 `env`、`headers` 等。同名条目整体按本地 → 项目 → 用户取值，不拼接字段。项目批准是文件预览，不是连接状态。 |

设置表单和后端校验使用同一份 [字段定义](core/src/schema.rs)。设置页可搜索的 JSON 键：

- 模型：`model`、`effortLevel`、`env.CLAUDE_CODE_EFFORT_LEVEL`、`maxEffortLevel`、`modelSettings`、`fallbackModel`、`modelPicker`。较新模型的用户默认强度应保存在 `modelSettings` 的规范模型 ID 下。
- 显示与运行选项：`language`、`outputStyle`、`alwaysThinkingEnabled`、`showThinkingSummaries`、`fastMode`、`fastModePerSessionOptIn`、`promptCacheTtl`、`subagentPromptCacheTtl`、`spinnerTipsEnabled`、`spinnerVerbs`、`showTurnDuration`、`respectGitignore`、`autoUpdatesChannel`。
- Git 与计划：`attribution`（提交署名、PR 署名、云端会话链接）、`includeGitInstructions`、`plansDirectory`。
- 记忆、压缩与其它：`autoMemoryEnabled`、`autoCompactEnabled`、`idleCompaction`、`cleanupPeriodDays`、`desktopSessionCleanupPeriodDays`、`autoCompactWindow`、`statusLine`、`fileSuggestion`、`env`。

「Git 提交和 PR 署名」只控制 Claude Code 添加的文字与会话链接，不更改 Git 作者或提交签名。表单逐项修改；「未设置」会移除此文件中的对应项，不会覆盖其他文件。自定义文案默认隐藏，通过该设置的 JSON 编辑。已有的 `attribution: false` 也通过 JSON 修改，不会被单项操作隐式替换。

没有收录的键或 Hook 事件不会因为未收录而被删除。更复杂的键可通过高级 JSON 编辑，不等于应用能判定这些键在 CLI 中的效果。

## 默认模型与推理强度

- **默认模型**：输入框支持下拉选择，也可手填。主动聚焦后读取当前文件的模型、适用的 `modelPicker.options` 和内置别名，再从可确定的原生网关请求 `GET /v1/models?limit=1000`。包括 Magpie 已应用的原生地址和认证，不需要复制模型 ID、显示凭据或保存服务商档案。输入只在本机筛选，方向键、Enter 和 Esc 沿用服务商模型输入框。
- **模型探测范围**：选定文件没有路由字段时，可使用较低优先级文件中的完整连接；不会把一个文件的地址和另一个文件的凭据拼起来。两个认证变量并存、部分连接、冲突路由、命令式认证或组织策略不明确时不发请求，仍可选择已有条目或手填。只允许 HTTPS 或回环 IP 的 HTTP；不执行认证命令，不读取登录凭据，不跟随重定向、不使用代理或自动翻页。凭据留在后端，返回值不包含地址或认证值。
- **失败和刷新**：探测失败保留已有条目，重新打开可重试；同一快照的成功列表可复用。关闭下拉后不启动尚未发出的请求，切换范围或重载后丢弃旧结果。外部修改需刷新后再编辑。选择并保存仅修改当前文件的 `model`，确认框仍列出实际路径，不修改网关或模型列表。
- **默认推理强度**：`effortLevel` 和单模型 `effortLevel` 仍只保存 `low`、`medium`、`high`、`xhigh`，不把 `max` 写入不支持它的字段。
- **推理强度覆盖**：独立下拉编辑 `env.CLAUDE_CODE_EFFORT_LEVEL`，支持 `max`。它优先于已保存的单模型和默认强度，但仍受模型支持和组织上限限制；用户范围可能影响其他项目。「不覆盖」只移除此变量；`auto`／`unset` 则表示使用 API 默认值，不等于恢复已保存的强度。

## 上下文与长对话

设置页读取所选作用域的原生文件，包括 Magpie 已应用的配置；不读取 Magpie 私有档案或重新计算它的模型预算。

- **Claude 上下文窗口**：提供 `128K`、`200K`、`256K`、`400K`、`512K`、`1M` 和自定义 K 值，写入字符串 `env.CLAUDE_CODE_MAX_CONTEXT_TOKENS`。「模型默认」仅移除此字段。`K = 1000 tokens`，自定义最多三位小数，不做浮点取整。这是 Claude Code 的容量声明，不扩大服务端窗口，也不是每个模型的容量设置；该变量对已识别 Claude 模型的适用条件见官方[上下文窗口与自动压缩](https://code.claude.com/docs/en/model-config#context-window-and-auto-compaction)。本应用不会为了让它生效而关闭压缩。
- **阈值写入位置**：可选通用 `autoCompactWindow` 或已有模型的 `modelSettings.<模型>.autoCompactWindow`。下拉显示每个模型当前的数值、`auto` 或未设置；只修改所选阈值，保留推理强度、其他模型和未知字段。当前 Schema 不认识但未改变的模型偏好也保留，仅校验被修改的字段。

| 长对话选项 | 通用设置 | 已有模型 |
| --- | --- | --- |
| 指定 K 时压缩 | 写入数值 `autoCompactWindow` | 写入该模型的数值 `autoCompactWindow` |
| 默认窗口 | 移除通用阈值，保留单模型阈值 | 将已设置或继承通用值的模型阈值改为 `"auto"`，避免继续使用通用数值 |
| 完整窗口 | 按此文件已声明的上下文容量写入数值阈值 | 按同一声明写入所选模型的数值阈值 |

自定义阈值至少 `100K`。「完整窗口」要求先在此文件声明不少于 `100K` 的容量；应用不会猜测模型的真实窗口或写入未定义的 `full` 标记。CLI 仍会限制到模型窗口并为输出预留空间；空闲压缩、百分比设置、启动参数和其他文件也可能影响压缩时机。读取时，等于当前声明的数值可显示为「完整窗口」，这不是对 Magpie 内部模式的判断。

Magpie 的「默认窗口」和「完整窗口」都可能移除它拥有的最外层 `autoCompactWindow`，同时保留或生成多个 `modelSettings` 数值；仅看最外层会漏掉这些阈值。原生文件没有可直接读取的 Magpie 模式标记，claude-ctl 显示实际数值，不声称重现其模型目录的动态默认／完整预算。

保存长对话模式时，若此文件还有优先级更高的 `env.CLAUDE_CODE_AUTO_COMPACT_WINDOW`，会先提示，并在同一次确认、同一次写入中移除此覆盖；这可能影响使用该文件的其他模型。独立的 `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`、压缩开关、1M 限制、网关、凭据及其余设置保留。已有单模型阈值、其他文件中的窗口配置和压缩开关会显示提示，不将磁盘值当作运行中的会话状态。

在 Magpie 应用配置后，点击「刷新」读取新值。若 Magpie 在 claude-ctl 加载之后改了文件，旧编辑会停止写入；重新加载后需重新选择并确认，不自动重放旧操作。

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
- 常规编辑仅修改指定条目，保留其它字段和未知键。同一设置文件的多字段修改在全部校验后一次写入，确认框列出每个字段的写入或移除动作；不允许嵌套批次、重复路径或整份 JSON 与子字段混改。写入使用同目录临时文件和原子替换；检测的是最终比较之前发生的外部修改，不是与任意其他写入进程的原子比较交换。应用不接管链接或更改 Git 忽略规则。显式保存整个高级 JSON 是整份文件替换。
- 预览默认遮蔽环境变量值、命令、参数、URL、请求头及其他可能敏感的值。上下文相关的固定变量名仅在值符合数值或 `0`／`1` 格式时显示，推理覆盖仅显示已知枚举值，未知值仍遮蔽；模型下拉仅返回经过筛选的 ID 和显示名。网关、凭据和其他环境变量不会因此显示。编辑敏感值时需显式显示原文。MCP 页面只开放单条服务器数据，不开放 `.claude.json` 全文、备份或导出。不读取 Claude Code 的登录凭据文件或会话历史，不把配置正文写入日志。Hook 和 MCP 编辑都只做静态检查。

## 服务商档案

- 档案、凭据和应用记录默认放在 `~/.claude/claude-ctl/providers.json`；设置 `CLAUDE_CONFIG_DIR` 时使用该目录下的 `claude-ctl/providers.json`。Claude Code 不读取此文件。保存档案不改原生设置；档案修改若影响已写入的字段，则显示「待应用」。仍有写入记录的档案不能删除。
- 凭据为**明文**，界面不显示已保存凭据。Unix 上新建档案目录为 `0700`，档案和 `providers.lock` 文件为 `0600`；拒绝读取其他用户可访问或不归当前用户所有的档案。Windows 依赖所在目录的访问控制。不要把含凭据的目录放在仓库或共享位置。路径含符号链接时不能读取，可将 `CLAUDE_CONFIG_DIR` 指向不经链接的真实目录。
- 「模型 ID」是可编辑的建议输入框，带浮层下拉。主动聚焦、点击或输入时加载列表，输入只在本机筛选，也可保留列表外的 ID；打开页面、展开档案、添加模型和切换项目不会发请求。同次编辑、连接信息不变时复用结果。请求限于单次 `GET /v1/models?limit=1000`，使用该地址和认证方式对应的 Bearer Token 或 API Key；不会重定向、使用代理、自动翻页或发送提示词。改地址或改认证后须重新输入凭据。仅允许 HTTPS 或回环 IP 的 HTTP。失败可继续输入，重新打开可重试；列表不是 CLI 可用性检查。
- 页面记住用户或项目本地这一作用域选择。启用、切换和断开时，确认框列出路径和字段。两种作用域可写 `env.ANTHROPIC_BASE_URL`、一个认证变量及可选的 `model`。用户级还可写 `modelPicker.options` 和 `modelSettings` 中的推理强度与自动压缩阈值。单模型保存强度最高为 `xhigh`；另有可选的会话 `max` 覆盖，用户级应用才写 `env.CLAUDE_CODE_EFFORT_LEVEL = "max"`，优先于保存的强度但仍受模型和组织上限限制。项目本地不改这些用户级设置，也不会为它切到用户级。上下文容量和最大输出字段旁明确说明：它们仅作档案备注，不配置模型窗口，不改变上游上下文或输出上限；Claude 上下文声明在设置页单独修改。网关别名可映射到 CLI 认识的规范模型 ID。
- 默认不接管或覆盖已有的网关地址、凭据、`model`、`modelPicker` 和 `modelSettings`，即使值相同。确认框报告这些字段时，可以显式选择「覆盖并接管」：重新预览后会列出将被替换或移除的字段，另一种认证变量会被移除；旧值不备份，断开时也不会恢复。覆盖只针对选定的目标文件；位于其他作用域或更高优先级的冲突路由、认证或模型设置不会被这个按钮绕过，需按提示手动处理。未选择时不会写入。断开仅移除本应用记录且值仍匹配的字段，保留文件与其余设置，不退出登录。旧版写入、外部改动或已清除记录的字段无法自动撤销。Unix 上写入过凭据的设置文件使用 `0600`，断开不会恢复原文件权限。
- 设置文件和应用记录分别原子写入。如果写入之间中断，重新加载只认出中断前或中断后的文件，不重放写入；可显式完成匹配记录，或清除不匹配记录。这两种记录操作都不改设置。冲突确认框显示具体原因和可确定的文件路径，并提供「重新加载」；重载只读取配置，之后需要重新启用并确认。应用只检查当前项目的磁盘配置，不能确认其他项目、启动参数、进程环境和运行中的会话。

网关字段见官方[连接到 LLM 网关](https://code.claude.com/docs/en/llm-gateway-connect)和[网关模型列表格式](https://code.claude.com/docs/en/llm-gateway-protocol#model-discovery)。具体状态见[服务商页操作](docs/provider-flow.md)。项目说明、`.claude/rules/`、Skills、Agents、自定义命令、Plugins、按键和备份暂未实现。

## 发布

版本号由 `core/Cargo.toml`、`src-tauri/Cargo.toml` 和 `src-tauri/tauri.conf.json` 共同声明，发布标签使用对应的 `v<版本>`。`main` 的 CI 通过后推送标签，`.github/workflows/release.yml` 构建 Linux、Windows 和 macOS 安装包并创建 GitHub Release。

两个 AUR 包由同一工作流发布：`claude-ctl` 从标签源码构建，`claude-ctl-bin` 使用 Release 中的 `.deb`。仓库 Actions Secret `AUR_SSH_KEY` 必须保存已在 AUR 账户登记公钥所对应的无口令私钥；缺少或无效时，AUR 发布会停止，不代表 GitHub 安装包发布失败。不要提交私钥。

发布脚本按标签更新版本和 SHA-256，并生成 `.SRCINFO` 后推送 AUR。需要单独重发 AUR 时，可手动运行 Release 工作流并填写已有标签；这不会重新构建安装包。也可在本机使用 `packaging/aur/publish.sh <标签> 1 claude-ctl claude-ctl-bin`，默认读取 `~/.ssh/aur` 或显式的 `AUR_KEY_FILE`。

## 验证

```bash
(cd web && bun run check)
cargo test --locked -p claude-ctl-core
cargo test --locked -p claude-ctl gateway::tests
bash scripts/check-desktop.sh
```

桌面脚本使用已构建的本地程序，需要 Linux、Xvfb、`xdotool`、D-Bus、AT-SPI、系统 Python 的 PyGObject 与 ImageMagick；不会读取现有用户配置。可把二进制的绝对路径作为参数。测试覆盖项和 1440×900 同尺寸截图见[桌面验收记录](docs/verification.md)。
