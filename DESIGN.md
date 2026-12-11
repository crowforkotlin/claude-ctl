# claude-ctl

## Product

A local desktop editor for Claude Code configuration not covered by the TUI’s `/config`. No chat or inference requests. An explicit model-list request is available for provider profiles; the other pages stay offline.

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
- 2026-12-11 — Use the reference Providers list, inline editor and model-list dialog for multiple named profiles. Store profiles in `claude-ctl/providers.json` under the Claude configuration directory. Saving and removing a profile only touch that file; applying it writes one explicitly selected user or project-local Claude settings file. Model discovery is a separate, confirmed request that never changes either file.

## Open questions

- None for the current Providers scope. Add support for other provider formats only if requested separately.
