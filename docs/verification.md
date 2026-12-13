# 桌面验收记录

以下结果来自 2026-12-12 包含服务商接管变更的工作树。在 Arch Linux 上通过 Xvfb、独立 D-Bus、AT-SPI 和 `xdotool` 操作 `target/debug/claude-ctl` 的真实窗口。`HOME`、`CLAUDE_CONFIG_DIR`、XDG 目录和两个示例项目均在临时目录内。截图和文件比较只使用合成数据，没有请求真实网关，也没有读取或修改当前用户的配置。

## 2026-12-13 原生模型与上下文变更

- `bun --cwd=/mnt/hdd/develop/github/claude-ctl/web run check`：通过，`tsc --noEmit` 没有报告错误。
- `cargo test --locked -p claude-ctl-core`：通过，3 项单元测试和 46 项原生文件测试，共 49 项；覆盖批量写入、Magpie 形状的通用／单模型压缩配置、未知偏好保留、原生网关模型发现准备、认证不返回前端、部分连接与组织策略拒绝、外部修改，以及独立的 max 推理覆盖。
- 未运行窗口、截图或真实网关探测。这些测试只在临时配置中检查读取和请求准备，不发送模型列表请求；下拉布局、键盘交互和运行中 Claude Code 采用设置的时机未验证。

## 运行结果

| 命令 | 结果 |
| --- | --- |
| `cargo test --locked -p claude-ctl-core` | 通过，38 项测试（3 个测试目标）。覆盖修改范围、未知字节、旧快照、无效 JSON、托管只读、信任、Git 子目录及 worktree、MCP 覆盖顺序和根目录排除、链接拒绝，以及服务商档案、接管、冲突原因和 `max` 覆盖。 |
| `cargo tauri build --debug --no-bundle` | 通过，TypeScript 检查及 Vite 构建后生成 `target/debug/claude-ctl`。Tauri 输出 `STATIC_VCRUNTIME is deprecated`，不影响本次 Linux 构建。 |
| `bash scripts/check-desktop.sh ./target/debug/claude-ctl` | 通过，创建新的临时配置，在 1440×900 窗口运行下列交互；脚本打印截图目录和结果。 |

若 `/etc/claude-code`、`/.mcp.json`、`/tmp/.mcp.json`、`/.git` 或 `/tmp/.git` 存在，脚本会在启动应用前退出，避免使用机器上的托管配置、祖先 MCP 文件或 Git 元数据。

桌面检查实际执行了：

1. 使用 `Ctrl+K` 搜索并进入 MCP；切换浅色和深色，分别截取总览和 MCP 列表。
2. 展开 MCP 条目，验证 URL 在显式显示前不可见。修改项目 `.mcp.json` 中的 URL，检查其它原生文件未变，且条目内未知字段的整数仍为 `9007199254740993`。
3. 新建 MCP 服务器时从本地切换到项目范围。确认框显示项目 `.mcp.json` 和 `mcpServers › fixture-added`；按 `Esc` 只取消确认、保留编辑框、不写入。随后确认只写项目共享条目，不修改用户和项目设置或 `.claude.json`。
4. 编辑项目本地 MCP 条目。确认框显示 `.claude.json` 和 `projects › 项目键 › mcpServers › search`；保存后只有该条目的参数改变，顶层用户 MCP 和状态文件的其它数据保持不变。
5. 查看设置的高级 JSON，验证敏感值默认遮蔽、显式显示后可读、切换范围后不继续显示；提示条出现时，其下方的「显示原始 JSON」仍可点击。搜索 `model` 并保存项目默认模型，逐字节比较文件，只有 `model` 值改变；用户设置未变，未创建本地设置。
6. 在保存确认框打开后从外部修改同一文件。确认保存时出现冲突提示，外部修改未被覆盖；重新加载后显示外部写入的新值。随后放入无效的本地 JSON，页面报告第 2 行及列位置，文件字节不变。
7. 打开权限和 Hooks 页，检查示例规则和事件可见、Hook 命令默认遮蔽。用原生文件夹选择器切换到第二个项目，比较五个已有文件的字节，全部不变，新项目目录中也未创建文件。
8. 在服务商页新建一个不含模型的档案，保存后点「启用」。用户设置中预置的 `env.ANTHROPIC_BASE_URL` 和 `env.ANTHROPIC_AUTH_TOKEN` 使默认操作被拒绝，确认框报告字段和文件，文件字节不变。点「覆盖并接管已有字段」后，预览列出将被替换的字段；再次确认后写入新地址和凭据，保留同文件的 `env.FIXTURE_TOKEN` 与 `model`，旧凭据不再存在。随后「断开」只移除本应用登记的地址和凭据，保留另外两个字段。整个过程没有聚焦模型 ID 输入框，也没有向网关发请求。

另用 CLI `2.1.345` 在断网、独立 `HOME` 和配置目录的 Git 示例中核对 MCP 路径：在子目录执行共享添加时写到子目录 `.mcp.json`，本地添加则使用主检出目录作为 `.claude.json` 的项目键。Linux CLI 的 `mcp get` 沿物理启动目录向上读取 `.mcp.json`，不在 Git 根目录或主目录停止，但不读取文件系统根目录的 `/.mcp.json`。同名时距离最近的文件为准；独立的 linked worktree 不会仅因关联到主检出目录而读取后者的共享 `.mcp.json`。没有启动示例服务器或运行模型会话。

## 1440×900 截图对照

| 页面 | 此应用截图 | `../omp-ctl/docs/screenshots/` 中的参照 |
| --- | --- | --- |
| 总览 · 浅色 | [Overview](screenshots/overview-light.png) | `overview-light.png` |
| 总览 · 深色 | [Overview](screenshots/overview-dark.png) | 未提供深色总览图 |
| MCP · 浅色 | [MCP Servers](screenshots/mcp-light.png) | `mcp-light.png` |
| MCP · 深色 | [MCP Servers](screenshots/mcp-dark.png) | `mcp-dark.png` |
| 服务商 · 默认拒绝 | [确认框](screenshots/provider-existing-light.png) | 参考项目无对应流程 |
| 服务商 · 覆盖后 | [已写入](screenshots/provider-applied-light.png) | 参考项目无对应流程 |

总览沿用侧栏、顶部工具栏、2×3 数值卡片和双列面板；MCP 标题、右上按钮和 44 px 列表行沿用参照位置。服务商确认框的默认拒绝截图包含具体字段、实际文件路径、接管按钮和未备份警告；覆盖后的截图显示「Written to file」及断开入口。以上截图为 1440×900 的最终状态，不表示过渡动画的逐帧效果。两应用历史截图右下角的背景采样一致：浅色 RGB `247, 250, 249`、深色 RGB `16, 23, 22`；这是同尺寸布局与控件对照，不是逐像素相等。

其它状态：[新建 MCP](screenshots/mcp-new-light.png)、[确认写入的文件](screenshots/mcp-confirm-light.png)、[外部改动冲突](screenshots/settings-conflict-light.png)。在这次历史验收时，`git -C ../omp-ctl status --porcelain=v1` 无输出；之后按反馈删除了参照应用总览中重复的路径描述。

## 未验证

没有请求真实网关。模型 ID 输入／建议下拉的聚焦即探测、键盘导航、请求丢弃，`max` 会话覆盖开关和各模型编辑器，都只在源代码和核心测试中覆盖，尚未在窗口中逐项操作。服务商桌面流程只覆盖不含模型、默认拒绝、显式接管、应用和断开；`providerRouting`、写入中断和记录漂移的弹窗未在窗口中复现。用户实际 `~/.claude/settings.json` 中的启用失败没有在真实文件上复现；上面验证的是相同形状的合成用户设置，未读取或修改当前用户的配置。

桌面脚本不逐一验证每项表单或 Hook 动作，也不验证运行中的权限判定、MCP 连接、启动参数或远程托管策略。未构建安装包或在 macOS、Windows 上运行。
