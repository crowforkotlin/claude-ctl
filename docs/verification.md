# 桌面验收记录

以下结果和截图来自新增服务商页、调整列表间距之前的版本。在 Arch Linux 上通过 Xvfb、独立 D-Bus、AT-SPI 和 `xdotool` 操作 `target/debug/claude-ctl` 的真实窗口。`HOME`、`CLAUDE_CONFIG_DIR`、XDG 目录和两个示例项目均在临时目录内。截图和文件比较只使用合成数据。

## 运行结果

| 命令 | 结果 |
| --- | --- |
| `cargo test --locked -p claude-ctl-core` | 通过，16 项测试（3 项单元测试、13 项原生文件集成测试）。覆盖修改范围、未知字节、旧快照、无效 JSON、托管只读、信任、Git 子目录及 worktree、MCP 覆盖顺序和根目录排除、链接拒绝。 |
| `CARGO_BUILD_JOBS=2 cargo tauri build --debug --no-bundle` | 通过，TypeScript 检查及 Vite 构建后生成 `target/debug/claude-ctl`。Tauri 输出 `STATIC_VCRUNTIME is deprecated`，不影响本次 Linux 构建。 |
| `bash scripts/check-desktop.sh` | 通过，创建新的临时配置，在 1440×900 窗口运行下列交互；脚本打印截图目录和结果。 |

若 `/etc/claude-code`、`/.mcp.json`、`/tmp/.mcp.json`、`/.git` 或 `/tmp/.git` 存在，脚本会在启动应用前退出，避免使用机器上的托管配置、祖先 MCP 文件或 Git 元数据。

桌面检查实际执行了：

1. 使用 `Ctrl+K` 搜索并进入 MCP；切换浅色和深色，分别截取总览和 MCP 列表。
2. 展开 MCP 条目，验证 URL 在显式显示前不可见。修改项目 `.mcp.json` 中的 URL，检查其它原生文件未变，且条目内未知字段的整数仍为 `9007199254740993`。
3. 新建 MCP 服务器时从本地切换到项目范围。确认框显示项目 `.mcp.json` 和 `mcpServers › fixture-added`；按 `Esc` 只取消确认、保留编辑框、不写入。随后确认只写项目共享条目，不修改用户和项目设置或 `.claude.json`。
4. 编辑项目本地 MCP 条目。确认框显示 `.claude.json` 和 `projects › 项目键 › mcpServers › search`；保存后只有该条目的参数改变，顶层用户 MCP 和状态文件的其它数据保持不变。
5. 查看设置的高级 JSON，验证敏感值默认遮蔽、显式显示后可读、切换范围后不继续显示。搜索 `model` 并保存项目默认模型，逐字节比较文件，只有 `model` 值改变；用户设置未变，未创建本地设置。
6. 在保存确认框打开后从外部修改同一文件。确认保存时出现冲突提示，外部修改未被覆盖；重新加载后显示外部写入的新值。随后放入无效的本地 JSON，页面报告第 2 行及列位置，文件字节不变。
7. 打开权限和 Hooks 页，检查示例规则和事件可见、Hook 命令默认遮蔽。用原生文件夹选择器切换到第二个项目，比较五个已有文件的字节，全部不变，新项目目录中也未创建文件。

另用 CLI `2.1.345` 在断网、独立 `HOME` 和配置目录的 Git 示例中核对 MCP 路径：在子目录执行共享添加时写到子目录 `.mcp.json`，本地添加则使用主检出目录作为 `.claude.json` 的项目键。Linux CLI 的 `mcp get` 沿物理启动目录向上读取 `.mcp.json`，不在 Git 根目录或主目录停止，但不读取文件系统根目录的 `/.mcp.json`。同名时距离最近的文件为准；独立的 linked worktree 不会仅因关联到主检出目录而读取后者的共享 `.mcp.json`。没有启动示例服务器或运行模型会话。

## 1440×900 截图对照

| 页面 | 此应用截图 | `../omp-ctl/docs/screenshots/` 中的参照 |
| --- | --- | --- |
| 总览 · 浅色 | [Overview](screenshots/overview-light.png) | `overview-light.png` |
| 总览 · 深色 | [Overview](screenshots/overview-dark.png) | 未提供深色总览图 |
| MCP · 浅色 | [MCP Servers](screenshots/mcp-light.png) | `mcp-light.png` |
| MCP · 深色 | [MCP Servers](screenshots/mcp-dark.png) | `mcp-dark.png` |

逐张查看了截图。总览沿用侧栏、顶部工具栏、2×3 数值卡片和双列面板；新页面使用真实路径和来源，内容高度不同。MCP 标题、右上按钮和 44 px 列表行沿用参照位置；项目路径选择器、配置文件列表和作用域／批准徽标是新增的 Claude Code 内容，替代了参照中不适用的开关。其余未实现的页面没有保留占位入口。两应用截图右下角的背景采样一致：浅色 RGB `247, 250, 249`、深色 RGB `16, 23, 22`。这是同尺寸布局与控件对照，不是逐像素相等。

其它状态：[新建 MCP](screenshots/mcp-new-light.png)、[确认写入的文件](screenshots/mcp-confirm-light.png)、[外部改动冲突](screenshots/settings-conflict-light.png)。相邻参考项目没有改动，`git -C ../omp-ctl status --porcelain=v1` 无输出。

## 未验证

服务商页与列表间距改动尚未重新构建或在窗口中验证。已添加使用合成数据的档案写入、范围隔离、请求地址绑定和响应解析测试，本轮未执行。未向真实网关发出请求。

未构建安装包或在 macOS、Windows 上运行。桌面脚本不逐一验证每项表单或 Hook 动作，也不验证运行中的权限判定、MCP 连接、启动参数或远程托管策略。
