# Kilo Code

> Open-source coding agent, a fork of OpenCode: the `kilo` CLI and the VS Code extension built on it read the same project files. Source: `--from kilo`

**Last verified online:** 2026-12-29, against Kilo Code 7.11.3 (https://github.com/Kilo-Org/kilocode/releases)

## Official docs

- CLI: https://kilo.ai/docs/code-with-ai/platforms/cli
- AGENTS.md: https://kilo.ai/docs/customize/agents-md
- Custom rules: https://kilo.ai/docs/customize/custom-rules
- Custom instructions: https://kilo.ai/docs/customize/custom-instructions
- Skills: https://kilo.ai/docs/customize/skills
- Custom subagents: https://kilo.ai/docs/customize/custom-subagents
- Custom modes: https://kilo.ai/docs/customize/custom-modes
- MCP in the CLI: https://kilo.ai/docs/automate/mcp/using-in-cli
- MCP in the extension: https://kilo.ai/docs/automate/mcp/using-in-kilo-code
- Settings: https://kilo.ai/docs/getting-started/settings
- Repository: https://github.com/Kilo-Org/kilocode
- Kilo Desktop (1.0.2, 2026-12-11; "Kilo Desktop bundles the Kilo CLI and runs it as its agent server", so it reads the same project files): https://github.com/Kilo-Org/kilo-desktop
- CLI reference (`debug config`, `debug skill`, `config check`, `agent list`): https://kilo.ai/docs/code-with-ai/platforms/cli-reference
- CLI runtime (config merge order, `kilo`/`opencode` files, `.kilo` and `.kilocode`): https://kilo.ai/docs/contributing/architecture/cli-runtime
- Built-in agents (code, ask, plan, debug; orchestrator deprecated): https://kilo.ai/docs/code-with-ai/agents/using-agents
- Auto-approving actions (project `.kilo/kilo.jsonc`, MCP permission keys): https://kilo.ai/docs/getting-started/settings/auto-approving-actions
- Agent permissions (`permission` frontmatter): https://kilo.ai/docs/customize/agent-permissions

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions | `AGENTS.md` (native), else `CLAUDE.md`, else `CONTEXT.md` | Markdown |
| Rules | `.kilo/rules/*.md`, legacy `.kilocode/rules/*.md` | Plain Markdown, every file loaded |
| Skills | `.kilo/skills/<name>/SKILL.md` (also `.kilo/skill/`, `.kilocode/`, `.claude/skills/`, `.agents/skills/`) | YAML frontmatter: `name` (required), `description` |
| Agents | `.kilo/agents/<name>.md` (also `.kilo/agent/`, `.kilocode/`) and the `agent` key of the config | OpenCode format: `description`, `mode`, `model` (`provider/model`) |
| MCP | `mcp` key of `kilo.json(c)` then `opencode.json(c)` at the root, then in `.kilocode/` and `.kilo/` (`ALL_CONFIG_FILES`, `packages/opencode/src/kilocode/config/config.ts`); later files win | OpenCode 1 shape: `type: local/remote`, `command` array, `environment`, `url`, `headers` |

Kilo's docs name the project file `.kilo/kilo.jsonc` (auto-approving actions) or `.kilo/kilo.json` (CLI runtime); it reads both, and `.kilo/` wins over the root files. Its Orchestrator agent is deprecated but still built in. It no longer reads `.opencode/` directories.

## Activation modes

None: every rule file and the instruction file are always loaded.

## conforme adapter

- File: `src/adapters/kilo.rs`
- ID: `kilo`
- Capabilities: skills, agents, MCP
- Detected by `.kilo/`, `.kilocode/`, `kilo.json` or `kilo.jsonc`
- Reads `AGENTS.md` natively (else `CLAUDE.md`, else `CONTEXT.md`): with Kilo as the source that file is the source, never regenerated, and the rule directories it reads are its `source_files()` too
- Writes skills to `.kilo/skills/<name>/SKILL.md` (with bundled files and the `.conforme` marker) and subagents to `.kilo/agents/<name>.md` (`mode: subagent`, `model` only as `provider/model`)
- An agent named like a Kilo built-in (`code`, `build`, which Kilo maps to Code, `plan`, `ask`, `debug`, `orchestrator`, `general`, `explore`, `compaction`, `title`, `summary`, and `scout` behind Kilo's `experimentalScout` flag) is neither written nor read: `.kilo/agents/code.md` tunes Kilo's own Code agent and is the user's (kept by orphan cleanup)
- MCP is merged into the first existing file of `.kilo/kilo.jsonc`, `.kilo/kilo.json`, `.kilocode/kilo.jsonc`, `.kilocode/kilo.json`, `kilo.jsonc`, `kilo.json`, else a new `.kilo/kilo.jsonc`, through `json_settings` (JSONC comments and the user's settings kept). That is the pick of Kilo's own config update (`existsSync` on the first candidate, else `.kilo/kilo.jsonc`, `packages/opencode/src/kilocode/config/config.ts:76` at v7.8.27), not the file that wins: within a directory Kilo loads `kilo.jsonc`, `kilo.json`, `opencode.jsonc`, `opencode.json` in that order, later files overriding (`ALL_CONFIG_FILES`, `config.ts:41`), so a server of the same name in `.kilo/kilo.json` or `.kilo/opencode.json(c)` overrides what conforme wrote (known gap); `read()` merges the servers of every file Kilo loads, `opencode.json(c)` at the root and in `.kilo/`/`.kilocode/` included, later ones winning
- `read()` round-trips skills, agents (markdown and `agent` key), MCP, the instruction file and the rule files (as always-on rules named after the file). Agents and servers are merged in Kilo's order, field by field: the root files, `.kilocode/` and its agents, then `.kilo/` and its agents (`mergeProject` and `mergeAgentMarkdown`, `packages/opencode/src/kilocode/config/config.ts` at v7.11.3). As in Kilo, a server given another `type` keeps only its `enabled` and `timeout`, one given another `url` loses its `headers` and `oauth`, and `null` removes it

## Notes

- **No variable reference in a project config.** Kilo refuses a project config holding `{env:VAR}` (`kilo config check`: "environment references are not allowed in project config"), and drops a server with one in its headers. conforme therefore writes no reference: an `env` entry that only passes a variable through (`TOKEN=${TOKEN}`) is left out, since a local server inherits Kilo's environment, and any other `${VAR}` (a bearer header, for example) is written as is, which Kilo sends literally. `sync` and `migrate` warn for each such server. The refusal covers markdown too: an instruction file, a skill or an agent whose text holds `{env:NAME}` (not `${env:NAME}`, nor a line starting with `//`: `substitute`, `packages/opencode/src/config/variable.ts`) is not loaded at all, silently for the instruction file, and `{file:path}` is replaced by that file's text. `sync` and `migrate` warn about each. Kilo deep-merges the project config over the global one, so a server of the same name in `~/.config/kilo/kilo.jsonc` gets the project's literal header; declare it there under another name, where `{env:VAR}` is allowed
- **Root `opencode.json`.** Kilo also loads the root `opencode.json(c)`, so an OpenCode config there that holds `{env:VAR}` makes Kilo refuse the whole project config. conforme's OpenCode target always writes `.opencode/opencode.json(c)`, which Kilo never reads, and never touches the root file, so both tools work side by side; for a root `opencode.json` that holds references (hand-written, or left by a conforme version that wrote there), `sync` and `migrate` warn. Kilo 7.8.15 normalizes OpenCode 2's `mcp.servers` (`disabled`) and `agents` (`system`) in that file (`kilo debug config`); conforme's Kilo reader reads only the OpenCode 1 `mcp` and `agent` keys there (known gap)
- An agent whose merged entry says `disable: true` does not exist for Kilo (`if (value.disable) { delete agents[key]`, `packages/opencode/src/agent/agent.ts:333` at v7.11.3), be it set in a config file or in the agent's own frontmatter. With Kilo as the source conforme leaves it out and `migrate` keeps its file; as a target, `sync` warns when the config turns off an agent it writes
- Agent `variant`: Kilo takes all that follows the `/` of `model` as the model id, so a model variant (`provider/model#high` in OpenCode) is written in its own `variant` key and read back joined
- Kilo v2 is in preview (npm `kilo-v2`; `latest` is still 7.11.3): its draft page says it keeps loading the v1 keys, `.kilo/skills`, `.kilo/agents` and `.kilo/rules/*.md`, reads `mcp.servers` and `agents` too, and still refuses `{env:NAME}` in a project config (`packages/kilo-docs/pages/v2/config.md`, https://github.com/Kilo-Org/kilocode). It lists no `.kilocode/`. conforme targets v1
- Skill frontmatter has no manual-invocation key in Kilo; `disable-model-invocation` is written for the other readers and is harmless
- Kilo also discovers skills in `.claude/skills/` and `.agents/skills/`: when Claude Code or Codex is synced too, the same skill exists in several roots, and Kilo keeps one copy per name (`kilo debug skill` lists each once, checked with 7.8.8). Kilo ships a built-in `kilo-config` skill that a synced skill of that name would override
- The skills page says `.claude/skills/` is "loaded when Claude Code Compatibility is enabled" (https://kilo.ai/docs/customize/skills), while the source scans it unless `disableClaudeCodeSkills` is set (`packages/opencode/src/skill/index.ts`: `disableClaudeCodeSkills ? [AGENTS_EXTERNAL_DIR] : [CLAUDE_EXTERNAL_DIR, AGENTS_EXTERNAL_DIR]`) (docs versus source)
- Kilo loads the legacy `.kilocoderules`, `.kilocoderules-<mode>` and the mode rule directories `.kilo/rules-<mode>/` and `.kilocode/rules-<mode>/` (`packages/opencode/src/kilocode/rules-migrator.ts`); conforme reads none of them (known gap)
- A local MCP server accepts `env` as an alias of `environment`, and `cwd`: "Working directory for the MCP server process. Relative paths resolve from the workspace directory." (`packages/core/src/v1/config/mcp.ts`; honored since v7.8.40, #16475: "Honor the configured working directory of a local MCP server"). conforme writes `environment` and no `cwd`, and keeps a user's `cwd` on merge (it is not among the shape's owned keys)
- A legacy SSE server is written as `type: "remote"`: Kilo Code, like OpenCode 1, tries streamable HTTP and then SSE on a `remote` URL (opencode v1.18.35 `packages/opencode/src/mcp/index.ts:269-289`; OpenCode 2 speaks streamable HTTP only, see [opencode.md](opencode.md)), and the server reads back as streamable HTTP, since there is no SSE marker (documented, not modelled)
- Kilo also loads Claude-style `mcpServers` from project `.kilocode/mcp.json` then `.kilo/mcp.json` ("Check .kilo/mcp.json and .kilocode/mcp.json for project-level settings", `packages/opencode/src/kilocode/mcp-migrator.ts` at v7.8.18). conforme neither reads nor writes them, so with Kilo as the source a server kept only there is not synced (known gap)
- https://kilo.ai/docs/customize/agents-md names an `AGENT.md` fallback that Kilo's source does not read (its fallbacks are `CLAUDE.md` and `CONTEXT.md`, `session/instruction.ts`); conforme follows the source

## Live check

2026-12-29: Kilo 7.11.3: `config check` clean on the synced fixture and exit 1 on a `{env:API_TOKEN}` header witness; `debug config`, `debug skill` and `agent list` showed the servers, skills and subagents. Of three agents, one turned off in `kilo.json` and one in its own frontmatter, only the third was listed, and a server a later file sets to `enabled: false` resolved as disabled. Of two skills and two agents, those whose text held `{env:TOKEN}` were not listed and `config check` exited 1, while the skill holding `${env:TOKEN}` loaded and `variant: high` resolved.


2026-12-13: Kilo 7.8.40 `config check` exited 1 on a `{env:API_TOKEN}` header witness; `debug config`, `debug skill` and `agent list` were run on the synced fixture.

2026-12-07: Kilo Code 7.8.40 `config check` returned no warnings, `debug skill` listed the generated project skills and `agent list` found the fixture subagent.

Without a model call, in a project and with an isolated `HOME`/`XDG_*`:

```bash
kilo config check    # exit 1 and the file name when a project config is refused
kilo debug config    # resolved config: the `mcp` and `agent` entries
kilo debug skill     # every skill with its location
kilo agent list      # agents, `reviewer (subagent)` for a synced one
```

`kilo mcp list` connects to every server; avoid it in checks.

- Re-checked 2026-11-09 with Kilo 7.8.27 (`kilo config check`: no warning, `kilo debug skill`, `kilo agent list`): every skill and the synced subagent
- Verified 2026-11-04 with Kilo 7.8.18 (`kilo config check`, `kilo debug config`, `kilo debug skill`, `kilo agent list`): the merged `mcp`, every skill, the synced subagent, and a `{env:VAR}` witness in `.kilo/kilo.jsonc` refused ("variable references are not allowed in project MCP headers")

- Kilo 7.8.40 accepts the legacy `env` alias on a local server, but `environment` takes precedence when both are present (`packages/core/src/v1/config/mcp.ts`, https://github.com/Kilo-Org/kilocode/blob/v7.8.40/packages/core/src/v1/config/mcp.ts). conforme reads that precedence and removes obsolete aliases when merging.
