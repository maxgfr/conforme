# Grok Build (formerly Cursor)

> AI code editor with .mdc rule files. Source: `--from grok`

> **Renamed:** Cursor became Grok Build on 2026-11-30 ("under one name: Grok Build"; "The core app experience is unchanged"; "Command-line and API automations that call `agent` will keep working as written": https://forum.cursor.com/t/cursor-is-now-grok-build/179623). Its desktop app (the Agents Window) still reads `.cursor/rules/*.mdc` ("Project rules live in `.cursor/rules` as `.mdc` files"), `.cursor/mcp.json` and `.cursor/agents/`, and its docs moved from `cursor.com/docs` to `docs.grok.com/build/agents-window`. conforme 6.0.0 renamed its tool id `cursor` to `grok` (`cursor` is now refused with a message naming `grok`), and keeps writing `.cursor/`, which the Agents Window and unified CLI read. The unified CLI also gets its own `.grok/agents/` copies.

**Last verified online:** 2026-12-29, against Grok Build Desktop 3.36, unified CLI 2.0.31 and legacy Cursor CLI 2026.12.23 (https://grok.com/product/build/changelog, https://x.ai/cli/unified/latest, https://cursor.com/install)

## Official docs

- Rules: https://docs.grok.com/build/agents-window/rules
- Skills: https://docs.grok.com/build/agents-window/skills
- Subagents: https://docs.grok.com/build/agents-window/subagents
- MCP: https://docs.grok.com/build/agents-window/mcp
- Changelog (Cursor, before the rename): https://cursor.com/changelog
- Changelog (v2.4 - skills/subagents): https://cursor.com/changelog/2-4
- Blog (agent best practices): https://cursor.com/blog/agent-best-practices
- Forum (still under the Cursor name): https://forum.cursor.com
- Rules help (`.cursorrules` legacy, `CLAUDE.md` always applied, rules identified by path): https://docs.grok.com/build/agents-window/help/customization/rules
- Grok Build Terminal UI (legacy native formats, compatibility notes predate the unified CLI): project rules https://docs.grok.com/build/features/project-rules, MCP https://docs.grok.com/build/features/mcp-servers, skills and plugins https://docs.grok.com/build/features/skills-plugins-marketplaces, subagents https://docs.grok.com/build/features/subagents, hooks https://docs.grok.com/build/features/hooks
- Unified CLI: https://docs.grok.com/build/whats-new, reference (including `grok inspect`): https://docs.grok.com/build/cli/reference, releases https://grok.com/product/build/changelog, latest stable https://x.ai/cli/unified/latest
- Security and workspace trust: https://docs.grok.com/build/agents-window/agent/security
- Legacy Cursor CLI release notes: https://cursor.com/docs/release-notes now redirects to https://grok.com/product/build/changelog, which no longer carries them; archived copies: https://web.archive.org/web/20261007020951/https://cursor.com/docs/release-notes (`user-invocable: false` in v2026.07.06), https://web.archive.org/web/20261107051253/https://cursor.com/docs/release-notes ("Skill and subagent scans no longer descend into hidden dot-directories", v2026.08.11; `/skills` limits, v2026.10.08)
- Settings reference (`[compat.cursor]` / `[compat.claude]` keys `skills`, `rules`, `agents`, `mcps`, `hooks`, default `true`): https://docs.grok.com/build/settings/reference
- Documentation index: https://docs.grok.com/llms.txt
- Customizing Grok Build (index of rules, skills, subagents, hooks, plugins): https://docs.grok.com/build/agents-window/customize-cursor
- Plugins: https://docs.grok.com/build/agents-window/plugins
- Plugins reference: https://docs.grok.com/build/agents-window/reference/plugins
- Plugins help: https://docs.grok.com/build/agents-window/help/customization/plugins
- Hooks: https://docs.grok.com/build/agents-window/hooks

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Rules | `.cursor/rules/*.mdc` | YAML frontmatter: `alwaysApply`, `globs`, `description` |
| Skills | `.cursor/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` |
| Agents | `.cursor/agents/<name>.md` (Agents Window) and `.grok/agents/<name>.md` (Terminal UI, except its built-ins) | YAML frontmatter: `name`, `description`, `model` (`tools` not recognized by Agents Window; tool access inherited) |
| MCP | `.cursor/mcp.json` (merged) | JSON: `{ "mcpServers": { "<name>": { "type": "stdio", "command", "args" } } }`; remote: `url` + `headers`, no `type` (a legacy SSE server has `type: "sse"`) |

## Activation modes

| Mode | Frontmatter |
|------|------------|
| Always | `alwaysApply: true` |
| GlobMatch | `globs: "**/*.ts, **/*.tsx"` + `alwaysApply: false` |
| AgentDecision | `description: "..."` + `alwaysApply: false` |
| Manual | `alwaysApply: false` (no globs, no description) |

## conforme adapter

- File: `src/adapters/grok.rs`
- ID: `grok` (`cursor` until conforme 6.0.0)
- Detection: `.cursor/`, root `.cursorrules` or `.grok/agents/`
- Capabilities: activation_modes, skills, agents, MCP
- General instructions -> `general.mdc` with `alwaysApply: true`
- File extension is `.mdc` (not `.md`)
- `read()` round-trips rules, skills (`.cursor/skills/`), subagents (`.cursor/agents/` plus unique names from `.grok/agents/`, desktop copy winning on a name clash), and MCP (`.cursor/mcp.json`)
- Unified Terminal UI gets the same custom agent Markdown in `.grok/agents/`: it does not discover project `.cursor/agents/` in the live 2.0.13 check, but accepts the same `name`, `description` and body under its native directory. The terminal has built-ins named `general-purpose`, `explore` and `plan` (https://docs.grok.com/build/features/subagents); conforme warns and skips writing these names in `.grok/agents/`. Existing terminal files named after those built-ins (including an explicit frontmatter `name`) are neither overwritten nor considered orphans. The Agents Window copy is still generated.
- A rule's frontmatter that is not strict YAML (Grok Build's own `globs: **/*.ts`, `description: Use when: …`) is read entry by entry
- Only the top-level `general.mdc` holds the instructions; a `general.mdc` in a sub-directory is an ordinary rule
- `${VAR:-default}` loses its default in `${env:VAR}`: `sync` warns
- `globs`: conforme writes one comma-and-space string, quoted by the YAML writer, as Grok Build's own exporter does (`globs: ${ho(e.globs.join(", "))}`); Grok Build's frontmatter parser strips surrounding quotes, accepts a `- item` list, and splits on commas outside braces, trimming each part (Cursor CLI 2026.10.01 `index.js`). A July 2025 forum report that `**/*.cpp, **/*.h` matches nothing (https://forum.cursor.com/t/cursor-rules-globs-inconsistencies/116958, Cursor 1.2.4) is not reproduced by the current parser (unconfirmed in the IDE)
- `.cursor/mcp.json` has no per-server disable key: the toggle is stored in a separate `mcp-disabled.json`. https://docs.grok.com/build/agents-window/mcp now only says "Use the toggle"; the file name comes from the CLI bundle (`src/mcp/project-paths.ts` in `dist-package/index.js`, CLI 2026.10.22: `join(t,"mcp-disabled.json")`)
- The Grok Build CLI also loads `CLAUDE.md`, `CLAUDE.local.md` and `AGENTS.md` as rules (`isRuleMarkdownFile`); conforme's Claude Code adapter ignores `CLAUDE.local.md` on purpose

## Notes

- Project hooks: not written. Grok Build loads Claude Code's hooks itself ("Include Third-Party Plugins, Skills, and Other Configs", on by default: https://docs.grok.com/build/agents-window/reference/third-party-hooks); `sync` says so when the source has hooks (`hooks = true`)
- `.mdc` is Grok Build's custom markdown format used for **rules only** (same as `.md` with YAML frontmatter). A plain `.md` file in `.cursor/rules/` is ignored by Grok Build
- `.cursor/rules/` may be organised in subdirectories; conforme reads nested `.mdc` rules too (written back flat, one file per rule name)
- Subagents use plain `.md` (not `.mdc`) — per Grok Build's v2.4 docs
- Grok Build subagents recognize only `name`, `description`, `model`, `readonly`, `is_background`. No `tools` field — tool access is inherited from the parent agent. The CLI bundle (2026.10.14) does split a `tools` key it finds, and reads frontmatter line by line without unquoting values; whether either reaches the agent is unconfirmed, so conforme keeps to the documented keys
- CLI v2026.10.08: "`/skills` flags skills that break the Agent Skills limits" (a name over 64 characters or not lowercase-hyphen, a `name` that differs from the folder, a description over 1,024 characters, a body over about 5,000 tokens); such a skill still loads (https://web.archive.org/web/20261107051253/https://cursor.com/docs/release-notes, the update section of https://docs.grok.com/build/overview now only says `grok update`). conforme writes the folder name as `name` and caps names at 64 characters
- Subagent names use lowercase letters and hyphens; conforme sanitizes the `name` it writes (`Code Reviewer` → `code-reviewer`)
- A glob rule is written with `globs` and a `description`; a rule with non-empty `globs` is file-scoped whatever its description, and conforme reads it that way
- `globs` is one comma-separated string ("Separate multiple patterns with commas"), so brace groups are expanded on write (`src/*.{ts,tsx}` → `src/*.ts, src/*.tsx`) and kept whole on read. On read a YAML list is accepted too; an empty `globs` scopes nothing, so the rule falls through to its `description` (agent-decision) or to manual
- The Terminal UI "also reads the `.mdc` rules on this page, except those in subfolders" (https://docs.grok.com/build/agents-window/rules); conforme writes every rule at the top level of `.cursor/rules/`
- An agent-decision rule always carries a `description` (the rule name when the source has none): without one Grok Build would treat it as manual
- `model` value is `inherit` or a Grok Build model ID, optionally with `[key=value]` parameters (`fast` is no longer a model value). conforme leaves out another host's alias (`sonnet`, `opus`, `haiku`, `fable`, `pro`, `flash`, `flash-lite`) and any `provider/model` id, and copies other values as they are. Grok Build documents a fallback to "a compatible model" when a model is blocked or unavailable, but not what happens with an id it does not know (unverified)
- Skills use the standard SKILL.md format; `name` and `description` are required, and `paths`, `disable-model-invocation`, `icon`, `color` and `metadata` are optional (https://docs.grok.com/build/agents-window/skills). conforme emits `name` + `description`, and for a manual skill `disable-model-invocation: true`. It does not write `paths` (skill scoping) nor `user-invocable` (CLI v2026.07.06: "Set `user-invocable: false` in a skill's `SKILL.md` frontmatter to hide it from `/` autocomplete", https://web.archive.org/web/20261007020951/https://cursor.com/docs/release-notes)
- Grok Build discovers skills from `.cursor/skills/` and `.agents/skills/` and, for compatibility, `.claude/skills/` and `.codex/skills/`; subagents from `.cursor/agents/`, `.claude/agents/` ("Claude compatibility") and `.grok/agents/` ("Same as `.cursor/agents/` (Grok compatibility)") (the `.grok/` folders only with a third-party import setting on). conforme writes the Grok Build-native `.cursor/` locations, so a skill synced to several of those directories (Claude Code, Codex) may be loaded twice by Grok Build
- With Grok Build as the source conforme reads only `.cursor/skills/`, and `gitignore install` with `source = "grok"` ignores the `.agents/skills/` Codex output although Grok Build loads it (known gaps, design pending)
- A root `.cursorrules` makes conforme detect Grok Build and, with Grok Build as the source, is read into the instructions after `general.mdc`: Grok Build calls it "legacy and will be deprecated" (https://docs.grok.com/build/agents-window/help/customization/rules) but still loads it as an always-applied rule (Cursor CLI 2026.10.01, `loadCursorRulesRule` in its shipped `index.js`: `frontmatter:{alwaysApply:!0}`). It is a `source_files()` entry, so no target writes it and `remove`/`migrate` never delete it
- Grok Build also applies a root `CLAUDE.md` to every conversation, "regardless of any `alwaysApply`": with the Claude Code target synced too, the instructions reach Grok Build twice (in `CLAUDE.md` and in `general.mdc`). Grok Build identifies rules by their full path, so same-named rules in different folders all apply; conforme writes them back flat, one file per name
- Grok Build walks the skills root recursively; conforme reads nested skill folders too (written back flat)
- Grok Build reads `AGENTS.md` natively at the root and in subdirectories, combined with the parent ones; it is loaded alongside rules, not as a fallback
- MCP uses the standard `mcpServers` JSON format. Local servers use `type: "stdio"` + `command`/`args`; per Grok Build's MCP docs, remote servers need only `url` (+ optional `headers`/`auth`) and omit `type`, which is what conforme writes. `env` is written on stdio servers only
- A legacy SSE server is written as `type: "sse"` with `url` and `headers`, and read back as SSE: the Grok Build CLI parser accepts "sse", while the IDE ignores `type` (Grok Build forum, reply from Grok Build staff)
- `.cursor/mcp.json` is merged, not owned: per-server keys conforme never writes (`auth`, `envFile`) survive, and `remove`/`migrate` keep the file
- Grok Build's interpolation is `${env:NAME}` (plus `${workspaceFolder}`, `${userHome}`, …). conforme writes `${env:VAR}` for a normalized `${VAR}` (a `:-default` is dropped) and reads `${env:VAR}` back as `${VAR}`; Grok Build's predefined variables are left as they are. Desktop 3.34 (Dec 10, 2026): "Project MCP servers that use workspace variables such as `${workspaceFolder}` start in the project's folder" (https://grok.com/product/build/changelog)
- Cursor CLI 2026.10.22 also loads `.grok/skills` (bundle `computeAgentsDirs`), which no doc mentions, and loads agents from `.cursor/agents`, `.claude/agents` and `.grok/agents`, the three directories https://docs.grok.com/build/agents-window/subagents lists. conforme writes `.cursor/agents/`, which both load
- Legacy Grok Build TUI 1.x reads plain `*.md` rules in `.grok/rules/` rather than `.mdc` (https://docs.grok.com/build/features/project-rules, now titled "AGENTS.md", modified 2026-12-08); this limitation no longer holds for the unified 2.x CLI. The same old Terminal UI docs list native `.grok/skills/`, `.grok/config.toml` MCP tables plus lower-priority `.cursor/mcp.json` and `.mcp.json` (https://docs.grok.com/build/features/mcp-servers, https://docs.grok.com/build/features/skills-plugins-marketplaces). Apart from the native agents directory, conforme neither reads nor writes those `.grok/` paths.
- Live check with a freshly downloaded, checksum-verified Grok Build 2.0.13 binary on 2026-12-07 (stable feed https://x.ai/cli/unified/latest, newer than release notes 2.0.9): `grok --trust inspect --json` in an isolated trusted fixture showed the generated `.cursor/rules/general.mdc` and glob rule, both skills and both HTTP/stdio MCP servers, each with Cursor compatibility enabled. `grok mcp list --json` reported the two servers and converted `${env:VAR}` references to `${VAR}`. Rule activation and actual environment expansion were not exercised by these listing commands. No custom agent was discovered from `.cursor/agents/`, even though Cursor agent compatibility was reported enabled; the same Markdown in `.grok/agents/` and `.claude/agents/` loaded, with the terminal-native copy winning on a name clash. This is why conforme writes the extra `.grok/agents/` copy. No model or authenticated session required.
- Project rules: the page now agrees with the binary: "Grok also loads `.mdc` rules sitting directly in `.cursor/rules/`: one with `alwaysApply: true` in full, and one with `globs` or a `description` as a pointer to the file"; nested directories are not searched, and `.claude/rules/*.md` load in every session, their frontmatter stripped (https://docs.grok.com/build/features/project-rules). The skills page still lists only `./.grok/skills/`, `~/.grok/skills/`, plugin `skills/` and `[skills] paths` (https://docs.grok.com/build/features/skills-plugins-marketplaces), while the binary also loads the skills conforme writes: the binary is what conforme follows. Live check 2026-12-29 with unified CLI 2.0.31 (checksum-verified binary, isolated home): `grok --trust inspect --json` listed `general.mdc` and `typescript.mdc`, the skills (from `.agents/skills/`), the agents from `.grok/agents/` and both servers of `.cursor/mcp.json`, and `grok mcp list --json` kept `${env:TOKEN}`. The desktop Agents Window was not run. Live check 2026-12-13 with unified CLI 2.0.21 (checksum-verified binary from https://x.ai/cli/unified/latest, isolated home): `grok --trust inspect --json` listed `.cursor/rules/general.mdc` and `typescript.mdc`, the skills (from `.agents/skills/` when present), both MCP servers from `.cursor/mcp.json` (`grok mcp list --json`: `${env:TOKEN}` kept), and the agents from `.grok/agents/` only
- Release notes v2026.11.19: rules with a YAML comment in their front matter "now apply as written instead of reading the comment as part of the value" (unconfirmed since the legacy release notes were removed, 2026-12: the last archived copy, https://web.archive.org/web/20261107051253/https://cursor.com/docs/release-notes, predates v2026.11.19, and https://grok.com/product/build/changelog does not carry it)
- The legacy Grok Build CLI pages (`/docs/cli/using`, `/docs/cli/reference/parameters`) no longer exist: their URLs redirect to unrelated Grok Build pages, so the CLI facts above come from its shipped bundle
- Help pages: https://docs.grok.com/build/agents-window/help/customization/skills, https://docs.grok.com/build/agents-window/help/customization/mcp, release notes: https://grok.com/product/build/changelog (legacy Cursor notes archived at https://web.archive.org/web/20261107051253/https://cursor.com/docs/release-notes)
