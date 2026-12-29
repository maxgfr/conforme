# Kiro (AWS)

> AWS's AI IDE, successor to Amazon Q CLI. Source: `--from kiro`

**Last verified online:** 2026-12-29, against Kiro CLI 3.14.0 and IDE 1.7.76 (https://prod.download.cli.kiro.dev/stable/latest/manifest.json, https://kiro.dev/changelog/cli/, https://kiro.dev/changelog/ide/)

## Official docs

- Steering: https://kiro.dev/docs/steering/
- Skills: https://kiro.dev/docs/skills/
- Powers (bundles): https://kiro.dev/docs/powers/
- Creating powers: https://kiro.dev/docs/powers/create/
- MCP (IDE and CLI): https://kiro.dev/docs/mcp/configuration/
- Agent configuration reference: https://kiro.dev/docs/custom-agents/configuration-reference/
- Changelog: https://kiro.dev/changelog/
- Getting started: https://kiro.dev/docs/getting-started/first-project/
- Powers marketplace: https://kiro.dev/powers/
- Custom agents: https://kiro.dev/docs/custom-agents/ and https://kiro.dev/docs/custom-agents/creating/
- Built-in agents: https://kiro.dev/docs/custom-agents/built-in
- Upgrade from CLI 2.x (formerly "What's new in CLI 3.0"): https://kiro.dev/docs/cli/v3/
- Hooks: https://kiro.dev/docs/hooks/
- Hook types: https://kiro.dev/docs/hooks/types/
- CLI V3 hooks migration: https://kiro.dev/docs/cli/v3/hooks-migration/
- Agent configuration reference (IDE 1.0 and CLI V3; the former https://kiro.dev/docs/cli/v3/agent-config/ "has moved" here): https://kiro.dev/docs/custom-agents/configuration-reference/
- CLI 3.0 release (V3 by default): https://kiro.dev/changelog/cli/3-0/
- Kiro Crew (reads the same `.kiro/steering/`, no new project path): https://kiro.dev/docs/crew/capabilities/steering
- Tools (CLI V3 catalog and tags): https://kiro.dev/docs/tools/
- Built-in tools (CLI 2.x only: "This page documents the CLI 2.x tool identifiers"): https://kiro.dev/docs/reference/built-in-tools/
- Workflows: https://kiro.dev/docs/workflows/
- Configuration scopes (every `.kiro/` path): https://kiro.dev/docs/configuration/
- CLI commands (`agent list|validate`, `mcp list workspace`, `KIRO_HOME`): https://kiro.dev/docs/reference/cli-commands/
- Workspace trust: https://kiro.dev/docs/permissions/#workspace-trust
- CLI V3 migration (JSON to Markdown agents, `includeMcpJson`): https://kiro.dev/docs/cli/v3/migration-guide/
- IDE agent config (Markdown agent format): https://kiro.dev/docs/ide/whats-new-v1/agent-config/
- MCP security (`${VAR}` expansion, approved env vars): https://kiro.dev/docs/mcp/security/
- Chat context (`/context show` lists loaded steering): https://kiro.dev/docs/cli/chat/context/
- Subagents: https://kiro.dev/docs/custom-agents/subagents/

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Rules (steering) | `.kiro/steering/*.md` | YAML frontmatter: `inclusion`, `fileMatchPattern`, `name`, `description` |
| Skills | `.kiro/skills/<name>/SKILL.md` | YAML frontmatter: `name` ("Lowercase letters, numbers, and hyphens only (max 64 chars)"), `description` ("max 1024 chars") (required, https://kiro.dev/docs/skills/); `license`, `compatibility`, `metadata` (optional) |
| Agents | `.kiro/agents/<name>.md` | YAML frontmatter: `description`, `model`, `tools`; conforme writes no `name`, which is "optional, derived from filename if not specified" (https://kiro.dev/docs/custom-agents/configuration-reference/) |
| MCP | `.kiro/settings/mcp.json` (merged) | JSON: `{ "mcpServers": { ... } }`; per-server `disabled`, `autoApprove`, `disabledTools`, `oauth` are Kiro's and survive a sync |

## Activation modes

| Mode | Frontmatter |
|------|------------|
| Always | `inclusion: always` |
| GlobMatch | `inclusion: fileMatch` + `fileMatchPattern: ["**/*.ts"]` (YAML array) |
| AgentDecision | `inclusion: auto` + `name` + `description` |
| Manual | `inclusion: manual` + `name` |

## conforme adapter

- File: `src/adapters/kiro.rs`
- ID: `kiro`
- Capabilities: activation_modes, skills, agents, MCP
- General instructions -> `general.md` with `inclusion: always`
- `fileMatchPattern` accepts both string and YAML array
- `read()` round-trips steering plus skills (`.kiro/skills/`, else the shared `.agents/skills/`), agents (`.kiro/agents/`), and MCP (`.kiro/settings/mcp.json`)
- `${VAR:-default}` loses its default and an editor variable (`${workspaceFolder}`) is not resolved in `.kiro/settings/mcp.json`: `sync` warns
- A server with `disabled: true` is not read when Kiro is the source, and is kept when Kiro is a target
- CLI 2.30.0 (2026-10-12) offers at startup to "Switch to V3 and upgrade my configs", which turns on automatic agent upgrading (https://kiro.dev/changelog/cli/2-30/); "Original files are backed up to `<filename>.json.bak`" (https://kiro.dev/docs/cli/custom-agents/configuration-reference/), and CLI 3.0.0 (2026-11-03) "makes V3 the default agent harness for interactive Kiro CLI sessions"; "To keep the V2 agent, run `kiro-cli --v2`", headless scripts without `--trust-all-tools` stay on V2, and "Kiro upgrades custom agents still in the V2 format unless you turn that off" (https://kiro.dev/changelog/cli/3-0/). conforme sweeps only `.md` files in `.kiro/agents/`, so those backups survive. CLI 2.31.0 (2026-10-13) adds a command sandbox (`/sandbox`, not synced) and "loads MCP tools on demand" (https://kiro.dev/changelog/cli/2-31/)
- CLI 2.29.0: "Custom agents now start only `mcp.json` servers allowed by their tool settings" (https://kiro.dev/changelog/cli/2-29/): a generated agent whose `tools` names no `@mcp` / `@<server>` entry gets none of `.kiro/settings/mcp.json`'s servers
- The tool catalog is https://kiro.dev/docs/tools/: V3 tool IDs differ from CLI 2.x ones (`file_search` was `glob`, `grep_search` was `grep`, `read_file` was `fs_read`, `remote_web_search` is "displayed as `web_search`"), the category tags are `read`, `write`, `shell`, `web` and `subagent`, and "CLI V3 has no task-list tool". Since V2 and V3 both run (`--v2`), conforme writes the tags both accept for search tools: `Glob`/`Grep` → `read`, `WebSearch` → `web` (`web_fetch` keeps its ID, the same in both). Whether V3 accepts the 2.x names as written is unconfirmed

## Notes

- Shared skills: "In Kiro CLI 3.7.1 or later, Kiro also loads skills from `.agents/skills/` in the workspace", and "Within one scope, a `.kiro/skills/` skill wins over an `.agents/skills/` skill with the same name" (https://kiro.dev/docs/skills/). conforme reads `.agents/skills/` only when `.kiro/skills/` holds no skill (as for Mistral Vibe and DeepSeek), so a Codex or Zed copy there is not taken for Kiro's own; it is then Kiro's `source_files()` (never written by another target, deleted by `remove`/`migrate` nor gitignored) and is watched. conforme keeps writing Kiro's skills to `.kiro/skills/`
- Kiro has a rich hook system. As of Kiro CLI 3.0 hooks are standalone `.kiro/hooks/*.json` files rather than blocks embedded in an agent config, and the triggers are PascalCase (`agentSpawn` became `SessionStart`, see https://kiro.dev/docs/cli/v3/); hooks are not synced
- "Powers" now follow the Agent Plugins spec: a `plugin.json` plus `skills/` and `mcp.json` (steering under `dev.kiro/`)
- `.kiro/agents/` is read with its sub-directories: "Nested directories are supported. The agent name is the path relative to the agents directory without the extension" (https://kiro.dev/docs/custom-agents/). conforme names a nested agent by its file (`team/planner.md` is `planner`, a known gap shared with OpenCode), `migrate` moves it, and a file inside a skill folder there is not an agent (https://kiro.dev/changelog/ide/1-7-76/)
- Allowed subagents: "To limit which agents an agent can spawn in CLI V3, list `subagent/<name>` entries in its `tools` instead of `subagent`" (https://kiro.dev/docs/custom-agents/subagents/). They are read as, and written from, Claude Code's `Agent(<name>, …)`; the plain `subagent` tag allows them all
- `.kiro/agents/` accepts a Markdown **or** a JSON file, and the filename becomes the agent name. conforme writes Markdown. `name` is a recognized frontmatter key, but since the filename already supplies it conforme omits it to avoid two competing sources of truth
- JSON agents (`.kiro/agents/<name>.json`) are neither read nor written by conforme, and orphan cleanup and `migrate --source kiro` only remove `.md` files there, so they are never deleted
- Agent `tools` accepts Kiro tags (`read`, `write`, `shell`, `web`, `subagent`, `todo_list` — only on engines that provide it, `@builtin`, `@mcp`, `@server[/tool]`, `*`), individual built-in tools (`knowledge` — "Some built-ins have no category tag, including `knowledge` and `invoke_sub_agent`. Select them by tool ID", https://kiro.dev/docs/tools/ — `web_fetch`, `aws`, `code`, `delegate`, `thinking`, `todo`, …) and their legacy aliases (`fs_read`, `fs_write`, `execute_bash`, `use_aws`, …). conforme keeps all of those, translates common names from other hosts (`Read` → `read`, `Grep`/`Glob` and Kiro's `grep`/`glob`/`grep_search`/`file_search` → `read`, `WebSearch`/`web_search` → `web`, `Edit`/`Write` → `write`, `Bash` → `shell`, `WebFetch` → `web_fetch`, `TodoWrite`/`write_todos` → `todo`, `mcp__github__list_issues` → `@github/list_issues`, Gemini `mcp_*` → `@mcp`, …), and drops anything else; a restricted list in which nothing translates becomes `read` rather than every tool. The task-list tool is `task`, with the aliases `todo` and `todo_list` ("`task` (aliases `todo`, `todo_list`) | — | 2.x | … | CLI 2.x only", https://kiro.dev/docs/tools/); conforme writes `todo` and reads all three as the task list, so a Kiro `task` never becomes another host's subagent tool (OpenCode's `task`, Claude's `Agent`)
- Agent `model`: both the V3 agent-config page and the configuration reference now say an unknown model fails ("If the specified model is unavailable, the first prompt can fail instead of falling back automatically", https://kiro.dev/docs/custom-agents/configuration-reference/); conforme leaves out another host's alias (`sonnet`, `opus`, `haiku`, `fable`, `pro`, `flash`, `flash-lite`), any `provider/model` id and `inherit`, and the agent uses Kiro's default model; other values are copied as they are
- Agents and skills are always written with a `description`, falling back to the name
- Kiro CLI 3.0 also allows MCP servers inline inside an agent config, and adds `oauth` and `disabledTools` per server; conforme keeps to the shared `.kiro/settings/mcp.json`
- Steering `name` is the "Identifier for the steering file. Used for display and matching" (example `name: api-design`), defined for `auto` inclusion only; conforme writes the file stem (`api-design`), not the rule's display title, and also writes it on manual rules
- A manual rule is pulled into chat with `#steering-file-name`, which names the file, not `name`
- `auto` (agent-decision) rules must include both `name` and `description`; conforme falls back to the rule name when the source has no description
- `.kiro/settings/mcp.json` is merged, not owned: Kiro's own per-server state survives, `disabled` is reset so a synced server runs, a file conforme cannot parse is left untouched, and `remove kiro` / `migrate --source kiro` keep the file. Environment references are `${VAR}` (only variables approved in Kiro's settings expand); a `:-default` is dropped
- Kiro documents no manual-only skill switch: the `disable-model-invocation` and `metadata` keys conforme writes for a manual skill are ignored, and Kiro may still load it on its own (`sync` and `migrate` warn)
- Kiro always includes a root `AGENTS.md` (and discovers more in subdirectories), without inclusion modes, so in a project that keeps `AGENTS.md` its rules reach Kiro twice and glob/manual rules are always on there. Kiro CLI V3 supports all four steering inclusion modes; CLI V1/V2 load only `always` steering
- When Kiro is a target, orphan cleanup removes every top-level `.md` in `.kiro/steering/` that the source did not generate, including the `product.md`/`tech.md`/`structure.md` Kiro's "Generate Steering Docs" creates; keep those in the source or set `clean = false`
- Kiro reads AGENTS.md natively
- Built-in agents: Default, Spec, Quick Spec, Bug Fix, Plan, and the CLI-only Guide and Help (https://kiro.dev/docs/custom-agents/built-in). Whether a project agent with one of those names shadows or overrides it is undocumented (unconfirmed; the built-in, creating, configuration-reference, subagents and CLI V3 pages say nothing about it); conforme writes such an agent as it is
- Steering size: "Kiro IDE and Kiro for VS Code warn you when one always-included file you wrote is over 40,000 characters, or when your always-included files together are over 100,000 characters" (https://kiro.dev/docs/steering/). The generated always-on steering file (`general.md`, the instructions) counts toward both; conforme does not check it
- CLI agent JSON format differs from IDE markdown format
- The CLI and the IDE share the same MCP paths and schema (`.kiro/settings/mcp.json` workspace, `~/.kiro/settings/mcp.json` global); precedence is agent config > workspace > global
- Remote MCP servers additionally accept `headers`, `oauth` and `oauthScopes`; conforme emits only `url` + `headers`
- A legacy SSE server is written as a bare `url` with `headers` and no `type`: Kiro supports SSE with no documented key (https://kiro.dev/blog/introducing-remote-mcp/), so it reads back as streamable HTTP and the SSE marker is lost (documented, not modelled)
- conforme writes `type: stdio` / `type: http` in `.kiro/settings/mcp.json`. The mcp.json docs do not list `type`, but Kiro accepts it: it appears in Kiro's agent-config MCP examples, and Kiro's own `kirodotdev/powers` repository uses `"type": "http"` / `"stdio"` in its `mcp.json` files
- Kiro's docs disagree on what a custom agent loads by default. The steering page says "When using custom agents, steering files are not automatically included" (https://kiro.dev/docs/steering), while the configuration reference says custom agents inherit "default resources (steering files, skills, and `AGENTS.md`)" unless `chat.disableInheritingDefaultResources` is `true` (default `false`, https://kiro.dev/docs/custom-agents/configuration-reference). Skills disagree the same way: custom agents "don't load skills by default - you need to explicitly add them to the agent's `resources` field" (https://kiro.dev/docs/skills/). Kiro is closed source; conforme writes no `resources` (unconfirmed which page is current)
- Workspace trust: an untrusted workspace "Does not load the workspace's custom agents, Steering files, MCP server configuration, or Skills", in interactive V3 sessions of CLI 2.33 or later; "Non-interactive runs (`--no-interactive`, `--output-format stream-json`, or piped input) and V1 and V2 sessions are not gated" (https://kiro.dev/docs/permissions/#workspace-trust). Trust the folder once before checking what conforme wrote
- `includeMcpJson` has no documented default (the configuration reference only says it controls "whether to include MCP servers defined in the MCP configuration files"); conforme does not write it, so whether a generated agent sees `.kiro/settings/mcp.json` is unconfirmed
- Every Kiro docs page has a Markdown twin at the same path with a `.md` suffix (https://kiro.dev/llms.txt)
- A Kiro V3 agent's tool IDs reach other hosts: `file_search` → `Glob`, `grep_search` → `Grep`, `remote_web_search` → `WebSearch`, `invoke_sub_agent` → `Agent`, `str_replace` → `Edit`, `fs_append` → `Write`, `execute_pwsh` → `PowerShell` (Claude Code names; Gemini's equivalents likewise)

- Kiro IDE 1.6.32 (2026-12-02) and 1.6.42 (2026-12-04) strengthen workspace trust and reject invalid or oversized MCP installation links; no change to the generated local MCP JSON schema (https://kiro.dev/changelog/ide/). CLI 3.8.1 (2026-12-01) fixes MCP startup in headless runs (https://kiro.dev/changelog/cli/); the stable installer manifest now lists 3.8.2, not yet described in the changelog. Kiro CLI was not installed for this audit.
- Kiro CLI 3.14.0 (2026-12-22) and IDE 1.7.76 (2026-12-22) change no file conforme writes. CLI 3.12 adds `requestTimeout` to an MCP server and 3.13 `oauth.resource`, Kiro's own keys, which a sync keeps; since 3.13 "An agent `tools` entry that matches tools on two MCP servers no longer offers either tool" (https://kiro.dev/changelog/cli/, https://kiro.dev/changelog/ide/1-7-76). Documentation only: the CLI needs a login, so it was not run.
