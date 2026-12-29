# Zoo Code

> VS Code AI extension, the community fork of Roo Code. Source: `--from zoocode`

**Last verified online:** 2026-12-29, against Zoo Code 3.104.1 (https://github.com/Zoo-Code-Org/Zoo-Code/releases)

Roo Code was shut down on 2026-05-15 (its repository, `RooCodeInc/Roo-Code`, is
archived; the docs homepage points users to Zoo Code). Zoo Code continues the
same extension and reads exactly the same `.roo/` files, so conforme targets it
under the `zoocode` id. The former `roocode` id no longer exists.

## Official docs

- Custom instructions (rules): https://docs.zoocode.dev/features/custom-instructions
- Skills: https://docs.zoocode.dev/features/skills
- MCP overview: https://docs.zoocode.dev/features/mcp/overview
- Using MCP: https://docs.zoocode.dev/features/mcp/using-mcp-in-roo
- MCP transports: https://docs.zoocode.dev/features/mcp/server-transports
- Custom modes: https://docs.zoocode.dev/features/custom-modes
- FAQ: https://docs.zoocode.dev/faq
- Release notes (Roo-era, stops at 3.50.0): https://docs.zoocode.dev/update-notes
- Releases: https://github.com/Zoo-Code-Org/Zoo-Code/releases
- Roo to Zoo migration (settings export/import only; project `.roo/` files are read as they are): https://docs.zoocode.dev/roo-to-zoo-migration
- Source: https://github.com/Zoo-Code-Org/Zoo-Code
- Roo Code shutdown notice: https://roocodeinc.github.io/Roo-Code/
- Settings management (`roo-cline.useAgentRules`): https://docs.zoocode.dev/features/settings-management
- Skill tool (lookup order: `.roo/skills-{mode}`, `.roo/skills`, `.agents/skills-{mode}`, `.agents/skills`): https://docs.zoocode.dev/advanced-usage/available-tools/skill

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Rules | `.roo/rules/*.md` | Plain markdown (NO frontmatter) |
| Skills | `.roo/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` (both required) |
| MCP | `.roo/mcp.json` | JSON: `{ "mcpServers": { ... } }`; HTTP servers use `type: "streamable-http"` (a bare `"http"` is not accepted; `"sse"` is the separate, older SSE transport) |

## Activation modes

No activation modes. All rules are always-on, loaded alphabetically.

Mode-specific rules go in `.roo/rules-{modeSlug}/` directories (e.g., `.roo/rules-code/`, `.roo/rules-architect/`).

## conforme adapter

- File: `src/adapters/zoocode.rs`
- ID: `zoocode`
- Capabilities: skills, MCP
- No activation modes, no agents
- Uses numeric prefixes for ordering: `00-general.md`, `01-rule-name.md` (three digits, `000-general.md`, from 100 files on, so names keep sorting in order); the 2–3 digit order prefix is stripped on read (`01-security.md` is the rule `security`; `2024-plan.md` stays `2024-plan`). Past 999 rules the prefix would need four digits, which are not stripped on read (known limit)
- Glob/agent-decision info stored as HTML comments: `<!-- Intended scope: ... -->` is read back as the rule's globs and `<!-- Apply when: ... -->` as an agent-decision rule's description
- `.roorules` is read as the instructions when `.roo/rules/` is missing or empty; with Zoo as the source it is a `source_files()` entry, so no target writes it and `remove`/`migrate` never delete it. Zoo itself reads `.roorules` (and `.clinerules`) only when no `.roo/rules` directory — the global `~/.roo/rules` included — has files; conforme checks only the project's
- `read()` round-trips rules plus skills (`.roo/skills/`) and MCP (`.roo/mcp.json`)
- Only the top-level `00-general.md` holds the instructions; a `general.md` in a sub-directory is an ordinary rule
- A `${VAR:-default}` reference loses its default in `.roo/mcp.json` (`${env:VAR}` has none): `sync` warns
- HTML comments in a rule file reach the model: Zoo only trims the content and wraps it as `# Rules from <path>:` (`src/core/prompts/sections/custom-instructions.ts:41,239` at v3.104.1), so the `Intended scope` and `Apply when` comments tell the model when a rule applies

## Notes

- Plain markdown only -- no YAML frontmatter in rules
- `.roo/rules/` is read **recursively** and files are sorted by base name only (case-insensitive), which is what makes the `00-`/`01-` prefixes meaningful; conforme reads nested rules the same way. Zoo reads every file there except cache and temporary ones (`.bak`, `.log`, `.lock`, `.swp`, `.tmp`, `.DS_Store`, …), so `.txt` and other extensions are rules too; conforme reads back only `.md` (known gap); orphan cleanup and `migrate --source zoocode` leave `.txt` rules in place
- Mode-specific *rules* are controlled via directory placement (`.roo/rules-{modeSlug}/`), not a frontmatter field; mode-specific skills live in `.roo/skills-{modeSlug}/` and also in "Project .agents mode-specific (e.g., `.agents/skills-code/`)" (https://docs.zoocode.dev/advanced-usage/available-tools/skill); conforme writes no mode-specific skills
- Skills are discovered from project `.roo/skills/` and `.agents/skills/`, plus the global `~/.roo/skills/` and `~/.agents/skills/`
- Custom "modes" are distinct from agents/subagents, but they ARE file-based: a project-level `.roomodes` (YAML or JSON) file at the workspace root (plus a global `custom_modes.yaml`)
- MCP: conforme emits `type: "streamable-http"` for HTTP servers (via `build_zoocode_servers_object`); stdio servers use `command`/`args`/`env`
- Remote (`sse`/`streamable-http`) entries carry no `env`: Zoo's schema requires it to be absent there and rejects the server otherwise
- Zoo writes its own per-server state (`alwaysAllow`, `disabledTools`) into `.roo/mcp.json`, so conforme **merges** the `mcpServers` key: those keys (and any other key conforme does not emit, such as `timeout`, `cwd`, `watchPaths`) survive a sync, `disabled` is reset so a synced server is re-enabled, a file conforme cannot parse (JSONC is accepted) is left untouched, and `remove zoocode` / `migrate --source zoocode` keep the file
- Skills require `name` (equal to the folder name, `^[a-z0-9]+(?:-[a-z0-9]+)*$`, at most 64 characters) and `description` (1–1024 characters); conforme always writes a description, falling back to the name, sanitizes names to that form, and `validate` warns about a longer description
- Zoo's skill loader also reads `mode` / `modeSlugs` (restrict a skill to some modes); conforme does not carry them, so a Zoo skill synced back is available in every mode (known gap)
- Zoo loads a root `AGENTS.md` next to `.roo/rules/` unless `useAgentRules` is off, so in a project that keeps an `AGENTS.md` the instructions reach the model twice
- A legacy SSE server is written as `type: "sse"` with `url` and `headers` (no `env`) in `.roo/mcp.json` and read back as SSE: Zoo's schema has `type: z.enum(["sse"])` as a transport of its own, apart from `streamable-http` (Zoo-Code v3.104.1 `src/services/mcp/McpHub.ts:124-133`)
- An entry with a `url` and no `type` matches the SSE schema first (`createServerTypeSchema`, `src/services/mcp/McpHub.ts`), so Zoo connects to it over SSE; conforme reads it as SSE too
- Environment references are written `${env:VAR}` (Zoo's syntax) and read back as `${VAR}`. Zoo resolves only `${env:VAR}` and `${workspaceFolder}` in `.roo/mcp.json` (`src/services/mcp/McpHub.ts`, `injectVariables`; in values only since 3.104.0, "Object keys are left unchanged", `src/utils/config.ts`); another VS Code variable conforme passes through (`${userHome}`, `${pathSeparator}`) stays literal there, and `sync`/`migrate` warn about that server
- Skill manual-invocation keys conforme writes (`disable-model-invocation`, `metadata`, `agents/openai.yaml`) are ignored by Zoo, which has no manual-only mechanism (`sync` and `migrate` warn)
- Reads AGENTS.md natively, else `AGENT.md`, plus a personal `AGENTS.local.md` (`src/core/prompts/sections/custom-instructions.ts`); `enableSubfolderRules` (off by default) also loads `.roo/rules` and `AGENTS.md` from subfolders
- Detection: `.roo/` or a root `.roorules`. `.clinerules` is Cline's file, which Zoo reads only as a legacy fallback, so it does not make conforme detect Zoo Code (the legacy `.roorules-{modeSlug}` mode-specific files are not read either)
- One invalid server disables the whole project file: `.roo/mcp.json` is checked with a single schema and, unlike the global settings, is not loaded at all when it fails ([`McpHub.ts:630-650` at v3.104.1](https://github.com/Zoo-Code-Org/Zoo-Code/blob/v3.104.1/src/services/mcp/McpHub.ts#L630-L650))
- The URL is checked (`z.string().url()`, [`McpHub.ts:142`](https://github.com/Zoo-Code-Org/Zoo-Code/blob/v3.104.1/src/services/mcp/McpHub.ts#L142)) before `${env:VAR}` is resolved (`expandServerConfig`, at connection), so a variable in its scheme, host or port (`https://${env:HOST}/mcp`) is refused; one in the path, query or credentials is accepted. conforme leaves such a server out of `.roo/mcp.json`, and takes out one already there, so that the others load, and `sync` warns
- Zoo Code 3.94.0 adds a static `oauth` object to MCP servers, allowed only on `streamable-http` (`oauth: z.undefined()` on stdio and SSE, [`McpHub.ts:116-128`](https://github.com/Zoo-Code-Org/Zoo-Code/blob/v3.104.1/src/services/mcp/McpHub.ts#L116-L128)). conforme keeps it on an HTTP server and removes it when the source changes the transport to stdio or SSE
- 3.90.0: a `.roo/skills/<dir>` that is a symlink to a folder of several skills is discovered (#1842); conforme never follows a linked directory (`is_real_dir`)

- 3.104.0 removes the Zoo Code command-line interface and the `.roo/tools` custom tools experiment (release notes); conforme used neither

## Live check

2026-12-29: v3.104.1, still the latest; the cited source strings were read again at the tag, no IDE runtime witness.


2026-12-22: v3.104.1 source checked, no IDE runtime witness. The MCP schema of `McpHub.ts`, run with its zod 4.6.7 on a synced `.roo/mcp.json`, refused the whole file for `https://${env:API_HOST}/mcp` and for `oauth` on a stdio server.

2026-12-07: upstream documentation and v3.100.0 source checked, but no IDE runtime witness.
