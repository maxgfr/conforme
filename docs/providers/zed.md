# Zed AI

> High-performance editor with AI agent. Source: `--from zed`

**Last verified online:** 2026-12-29, against Zed 1.33.0 (https://zed.dev/releases/stable)

## Official docs

- Rules: https://zed.dev/docs/ai/instructions
- Skills: https://zed.dev/docs/ai/skills
- MCP (context servers): https://zed.dev/docs/ai/mcp
- MCP extensions: https://zed.dev/docs/extensions/mcp-extensions
- AI configuration: https://zed.dev/docs/ai/quick-start
- Agent panel: https://zed.dev/docs/ai/agent-panel
- Agent settings: https://zed.dev/docs/ai/agent-settings
- External agents: https://zed.dev/docs/ai/external-agents
- Tool permissions: https://zed.dev/docs/ai/tool-permissions
- All settings: https://zed.dev/docs/reference/all-settings
- Worktree trust (Restricted Mode skips project settings and MCP servers): https://zed.dev/docs/worktree-trust
- Agent profiles (`context_servers` per profile): https://zed.dev/docs/ai/agent-profiles

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Rules | `.rules` generated; first existing instruction file read (see fallback order) | Single plain markdown file (no frontmatter) |
| Skills | `.agents/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` (shared `.agents/skills/` location) |
| MCP | `.zed/settings.json` | JSON: `{ "context_servers": { "<name>": { "command", "args" } } }` |

## Activation modes

No activation modes. Single `.rules` file, all content always-on.

Fallback chain: `.rules` -> `.cursorrules` -> `.windsurfrules` -> `.clinerules` -> `.github/copilot-instructions.md` -> `AGENT.md` -> `AGENTS.md` -> `CLAUDE.md` -> `GEMINI.md`

## conforme adapter

- File: `src/adapters/zed.rs`
- ID: `zed`
- Capabilities: skills, MCP
- No activation modes, no agents
- All rules merged into single `.rules` file
- Detected by `.rules` or a `.zed/` directory; a generic fallback such as `AGENTS.md` alone does not detect Zed.
- With Zed as the source, reads the first existing instruction file in the fallback order above (Zed's own [instruction search order](https://zed.dev/docs/ai/instructions#project-instructions)). Only when `AGENTS.md` wins, its conforme sections are parsed; that first existing file is protected as a source file (never overwritten by another target, gitignored or deleted).
- Skills synced to the shared `.agents/skills/<name>/SKILL.md` location; `read()` reads them back
- A legacy `command: { path, args, env }` object is read like the flat form: Zed still loads it, since its settings store migrates project settings in memory (`parse_and_migrate_zed_settings`, https://github.com/zed-industries/zed/blob/main/crates/settings/src/settings_store.rs, `flatten_context_server_command`, https://github.com/zed-industries/zed/blob/main/crates/migrator/src/migrations/m_2025_06_27/settings.rs)
- Server keys conforme does not write (`timeout`, `remote`, `oauth`) are kept on merge

## Notes

- **MCP format is unique:**
  - Uses `"context_servers"` key (not `"mcpServers"`)
  - No `"type"` field
  - Flat shape: stdio uses `command`/`args`/`env`, remote uses `url`/`headers` (no `source` wrapper, no nested command object — that is an older, superseded Zed schema)
  - `.zed/settings.json` holds the user's entire Zed configuration, so conforme **merges** the `context_servers` key into any existing file rather than overwriting it, and `remove zed` / `migrate --source zed` leave the file in place
  - Zed settings are JSONC. The merge edits only `context_servers` in place, so comments and trailing commas elsewhere survive; per-server keys conforme never emits are kept, and a file conforme cannot parse is left untouched (sync fails). A hand-set `"enabled": false` is reset, so `check` never passes while Zed hides a synced server
  - Zed's remote variant has no `env`, so `env` is written on stdio servers only
  - A legacy SSE server has no SSE form in Zed: its remote transport is streamable only (Zed 1.23.2 `crates/context_server/src/transport/http.rs:105-110`), so it is written as `url` + `headers` (streamable HTTP) and `sync` and `migrate` warn about the server
  - `context_servers` is a documented project setting (`.zed/settings.json`), not only a user one
  - An extension context server configured only through `settings` (no `command`, no `url`) has no portable form: conforme skips it on read and keeps it untouched on write
  - Zed expands no variable references (none documented or found in its source): values are copied as they are, so a `${VAR}` from another tool stays literal; conforme writes it as is and `sync`/`migrate` warn about that server
- Project skills and project MCP servers only take effect in a trusted worktree (project MCP servers auto-start only when the project is trusted)
- Zed 1.31.0 (https://zed.dev/releases/stable/1.31.0) also loads remote-machine global `~/.agents/skills/` for SSH, WSL and dev container projects; conforme synchronizes project skill folders only.
- Zed has "Agent Profiles" but configured via settings, not project files
- The old `zed.dev/docs/ai/rules` page is gone (404): as of Zed v1.4.0 reusable rules were replaced by **Skills** and always-on rules by **Instructions**. `.rules` itself still works as a project instruction file — it is just documented on the Instructions page now
- Personal instructions live at `~/.config/zed/AGENTS.md` (macOS/Linux) or `%APPDATA%\Zed\AGENTS.md`; project instruction files override them
- Zed **skills** are a documented feature: `SKILL.md` folders under `<worktree>/.agents/skills/` (project) and `~/.agents/skills/` (global), only one level deep. conforme syncs skills to the shared project `.agents/skills/` path (the same location Codex uses) with `name` + `description` frontmatter; names are kebab-case ASCII of at most 64 characters, as Zed requires. Zed also honours `disable-model-invocation: true` (the skill is then only run by slash command or @-mention), which conforme writes for a manual skill, and expects descriptions of at most 1024 characters (https://zed.dev/docs/ai/skills); a longer one still loads, with a warning (`crates/agent_skills/agent_skills.rs`, `MAX_SKILL_DESCRIPTION_LEN`)
- Zed plans to deprecate MCP server extensions in favour of the official MCP registry; `context_servers` entries in settings are unaffected
- An empty config generates no `.rules` file at all (no blank file is dropped into the repository)
- A `SKILL.md` over 100 KB fails to load (`crates/agent_skills/agent_skills.rs`), which the skills page does not mention; a project skill named `create-skill` shadows Zed's built-in one ("`ProjectLocal` > `Global` > `BuiltIn`", same file)
- "**50KB catalog budget.** The total size of all skill names and descriptions is capped at 50KB. Skills that don't fit are dropped from the catalog with a warning in the UI" (https://zed.dev/docs/ai/skills, `MAX_SKILL_DESCRIPTIONS_SIZE: usize = 50 * 1024` in `crates/agent_skills/agent_skills.rs`, v1.30.2). conforme does not check that total
- The skills page says a name must "Not contain consecutive hyphens (`--`)", but `validate_name` (same file, v1.30.2) checks only length, a leading or trailing hyphen and the character set (docs versus source); conforme's `sanitize_name` collapses runs of hyphens anyway, so either reading is met
- New page https://zed.dev/docs/ai/agents compares the Zed Agent, external agents and terminal threads; it holds no config

## Live check

2026-12-29: Zed 1.33.0 not installed; source only: `crates/prompt_store/src/prompts.rs` (`RULES_FILE_NAMES`) is unchanged since 1.32.0 (https://github.com/zed-industries/zed/blob/v1.33.0/crates/prompt_store/src/prompts.rs).


2026-12-13: Zed 1.32.0 not installed; source only: `crates/prompt_store/src/prompts.rs` (`RULES_FILE_NAMES`) is byte-identical to 1.31.0 (https://github.com/zed-industries/zed/blob/v1.32.0/crates/prompt_store/src/prompts.rs).

2026-12-07: official documentation and v1.31.0 source checked, but no IDE runtime witness.
