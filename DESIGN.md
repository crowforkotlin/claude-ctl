# claude-ctl

## Product

A local desktop editor for Claude Code configuration not covered by the TUI’s `/config`. No chat or inference requests. Explicitly opening a model picker may request the gateway list in Settings or Providers; loading either page does not send a request.

## Audience and voice

People who already use Claude Code. Use native names, display the scope and concrete file path, and distinguish configured values from behavior that depends on a running session.

## Mood

Use the reference’s desktop console, without a separate visual direction.

## Brand

Design system source: `../omp-ctl/web/src/styles/app.css`, `../omp-ctl/web/scripts/gen-palettes.mjs`, `../omp-ctl/web/src/components/shell/`, and `../omp-ctl/web/src/components/ui/`. Default: light teal, ChillRoundM. Preserve dark mode and the palette selector.

## References

`../omp-ctl/docs/screenshots/{overview-light,mcp-light,mcp-dark}.png`: take the navigation, 2×3 overview cards, two-column panels, compact MCP rows, and floating dialog treatment. The first release excluded providers, model roles, profiles, YAML, and symlink takeover.

## Constraints

Project selection is read-only. Confirm edits against the exact destination path; file errors and stale snapshots stop writes. Connection, launch flags, and any unseen managed policy are unknown. Values which could contain secrets are hidden by default.

## Decisions log

- 2026-12-11 — Reuse the reference’s visual primitives and change only the domain content and actions; compare the apps at 1440×900.
- 2026-12-11 — Keep editing inline for MCP rows and use the reference dialog for new entries. Show scope and approval instead of a switch that would change unrelated CLI state.
- 2026-12-11 — Let the shared Hooks/MCP rows grow to fit the badge and subtitle, with the same vertical padding as permission rules and Overview file rows. Keep single-line quick links compact.
- 2026-12-11 — Use the reference Providers list and inline profile editor. Store profiles in `claude-ctl/providers.json` under the Claude configuration directory. Saving or removing an unreferenced profile changes only this file.
- 2026-12-12 — Show the copyable launch path once in Overview; name the matching field instead of repeating the same path. In Settings and Permissions, explain scope next to its file and use an expandable guide to explain all four scopes and precedence. Animate incoming Settings content and file status with the existing duration and easing; remove outgoing revealed JSON immediately and respect reduced motion.
- 2026-12-12 — Edit commit attribution, PR attribution and the session link separately. Keep custom text masked until JSON is revealed; do not replace `attribution: false` with a partial object from a field control. For new `plansDirectory` edits, require a path relative to the project root that does not escape it lexically; do not inspect or create the referenced directory. Existing values are not rewritten.

- 2026-12-12 — Use the reference’s editable model-ID combobox, portaled glass menu, loading state, filtering, checkmarks and keyboard selection. Intentional focus, click or typing may request the gateway list; opening a form or adding a model does not. Share results across model rows for the same connection, invalidate them on connection changes, and keep unlisted IDs editable. Give each draft row a stable client key so changing an ID preserves focus and the chosen default. Remember the target scope and confirm each native write once against its exact path and fields. User application adds `/model` options and per-model preferences; local application changes only the route and optional default model. Store capacity as notes, not CLI limits.
- 2026-12-12 — Record only the fields the provider operation owns. Switch or disconnect them only while they match. Do not adopt existing routing values implicitly or store copies of displaced credentials. Use a pending record to classify an interruption without replaying a write. See [provider states and recovery](docs/provider-flow.md).
- 2026-12-12 — Offer max as an explicit profile-level session override, not as a per-model saved effort. Only user-scope apply writes `env.CLAUDE_CODE_EFFORT_LEVEL = "max"`; warn about other projects, saved-effort precedence, model support and policy caps. Use the same ownership and disconnect rules; equal user-authored values remain unowned and differing values stop the write.
- 2026-12-12 — Preserve all pre-write comparisons. Return structured conflict reasons and implicated paths without configuration values. Put Reload inside the provider confirmation so it can discard the old confirmation and read a fresh view; never retry an obsolete native write automatically.
- 2026-12-12 — When the target file already has routing, model, picker, or model-setting fields the app does not own, block by default and report the exact field and file. A separate explicit confirmation may replace them and record ownership, including equal values being adopted; remove a conflicting credential for the other authentication method. Do not back up replaced values or restore them on disconnect, and say so before the write.
- 2026-12-12 — Keep snackbar bodies transparent to pointer input; only their close control is interactive. A visible toast must not block bottom-right actions such as revealing the raw settings JSON.
- 2026-12-13 — Add Context and long conversations to the existing Settings page, using its cards, fields, menus and scope selection. Match Magpie’s 128K, 200K, 256K, 400K, 512K and 1M presets; K means 1,000 tokens. The provider capacity fields remain notes and explain this beside each input.
- 2026-12-13 — Read Magpie-applied native context and per-model compaction values, not private Magpie profiles. An absent top-level threshold does not imply absent model thresholds. Show the fallback and existing model entries separately; editing one retains the others. Keep the selected model after field saves to the same physical file, but reset numeric drafts from each fresh snapshot. Do not reconstruct Magpie’s default/full catalog budgets or infer its internal mode from a missing key. Full-window editing requires a declared native context size and writes that numeric threshold, never a compaction-disable switch.
- 2026-12-13 — Expose only validated numeric context env fields and model compaction thresholds in the masked preview. Keep credentials, routing values and unrelated model preferences hidden. Preserve unrecognized model preferences when their fields are not changed.
- 2026-12-13 — Confirm a bounded, non-overlapping batch of native field edits once and write the file once after all validation. Removing a legacy environment compaction threshold must be listed with the selected threshold edit; independent percentage and disable settings stay unchanged. Keep external-edit comparisons and require Reload instead of replaying stale changes.
- 2026-12-13 — Reuse the existing editable model picker on Settings. Intentional focus reads configured entries and requests only a complete native gateway connection; credentials stay in Rust. Preserve entries after request failures, allow manual IDs, share a successful list within the snapshot, and discard results on source changes. Saving changes only model; no profile adoption or route rewrite.
- 2026-12-13 — Add an explicit effort override row in Settings with max. Write env.CLAUDE_CODE_EFFORT_LEVEL, not the fallback or saved per-model effort. Removing the override restores saved preferences; auto/unset uses the API default. Reuse the standard field confirmation and explain scope, precedence and model/policy limits beside the control.
