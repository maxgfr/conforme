# Gemini CLI

> Google's AI CLI tool. Source: `--from gemini`

**Last verified online:** 2026-12-29, against Gemini CLI v0.74.1 (https://github.com/google-gemini/gemini-cli/releases)

Since 2026-06-18 Gemini CLI serves Gemini Code Assist Standard or Enterprise licences "plus legacy paid API / Vertex keys" (https://github.com/google-gemini/gemini-cli/blob/main/README.md); Google AI Pro, Ultra and free users moved to **Antigravity CLI** (https://developers.googleblog.com/an-important-update-transitioning-gemini-cli-to-antigravity-cli). Antigravity reads the same `GEMINI.md` and `AGENTS.md`, but its project skills live in `.agents/skills/` and its MCP servers in `.agents/mcp_config.json` (remote key `serverUrl`, not `url`/`httpUrl`) (https://antigravity.google/docs/cli/gcli-migration). conforme has an Antigravity target, see [antigravity.md](antigravity.md): it writes `.agents/rules/`, `.agents/skills/`, `.agents/agents/` and `.agents/mcp_config.json`

## Official docs

- GEMINI.md: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/gemini-md.md
- Configuration: https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md
- Skills: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/skills.md
- Skills tutorial: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/tutorials/skills-getting-started.md
- Creating skills: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/creating-skills.md
- Trusted folders: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/trusted-folders.md
- Subagents: https://github.com/google-gemini/gemini-cli/blob/main/docs/core/subagents.md
- MCP: https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md
- MCP tutorial: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/tutorials/mcp-setup.md
- Custom commands: https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/custom-commands.md
- Skills repo: https://github.com/google-gemini/gemini-skills
- Repository: https://github.com/google-gemini/gemini-cli
- CLI reference (`gemini mcp list`, `gemini skills list`): https://geminicli.com/docs/cli/cli-reference/
- Commands (`/memory list`, `/agents list`, `/skills list`, `/mcp list`): https://geminicli.com/docs/reference/commands/
- Remote agents (`kind: remote`): https://geminicli.com/docs/core/remote-agents/
- Memory imports (`@file.md` in GEMINI.md): https://geminicli.com/docs/reference/memport/
- Settings schema (`context.fileName`, `mcpServers`): https://raw.githubusercontent.com/google-gemini/gemini-cli/main/schemas/settings.schema.json
- Transition to Antigravity CLI (2026-05-19): https://developers.googleblog.com/an-important-update-transitioning-gemini-cli-to-antigravity-cli
- Antigravity CLI migration (what moves where): https://antigravity.google/docs/cli/gcli-migration

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions | `GEMINI.md` (or the first `context.fileName` entry other than `AGENTS.md`) | Single markdown file (all rules merged) |
| Skills | `.gemini/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` ONLY |
| Agents | `.gemini/agents/<name>.md` | YAML frontmatter: `name`, `description`, `kind: local`, `tools`, `model` |
| MCP | `.gemini/settings.json` | JSON: `{ "mcpServers": { ... } }` (no `type` field, `httpUrl` for HTTP) |

## Activation modes

No activation modes. Single GEMINI.md file, all content always-on.

## conforme adapter

- File: `src/adapters/gemini.rs`
- ID: `gemini`
- Capabilities: skills, agents, MCP
- No activation modes
- All rules merged into a single context file: the first `context.fileName` entry other than `AGENTS.md` (`GEMINI.md` by default); none is written when `context.fileName` names only `AGENTS.md`
- Empty config -> no file generated (avoids empty GEMINI.md)
- `read()` round-trips instructions (the files `context.fileName` names, then `GEMINI.md`) plus skills (`.gemini/skills/`), agents (`.gemini/agents/`), and MCP (`.gemini/settings.json`)
- An editor variable (`${workspaceFolder}`) is not resolved in `.gemini/settings.json`: `sync` warns
- An existing `.gemini/settings.json` is edited in place: its key order, indentation and comments are kept
- `mcpServers` entries have no disable key (`MCPServerConfig`, `packages/core/src/config/config.ts:489-526` at v0.74.1); a server is turned off through `mcp.excluded` or `~/.gemini/mcp-server-enablement.json`, so a `disabled: true` in `.gemini/settings.json` is read like any other entry
- Docs versus source (v0.63.0): `docs/tools/mcp-server.md` says `url` means SSE and that only `env` expands, to an empty string when unset; `mcp-client.ts:2224-2258` treats a `url` without `type` as streamable HTTP, and `envVarResolver.ts` expands `$VAR`, `${VAR}` and `${VAR:-default}` across the whole settings file, leaving an unset variable as written

## Notes

- **Skills frontmatter: `name` and `description`** -- the only keys Gemini's loader reads. For a manual skill conforme also writes `disable-model-invocation` and `metadata` (shared with the other tools reading the same skill); Gemini ignores them, and has no manual-only mechanism: its loader reads only `name` and `description` ([`skillLoader.ts:44-51` at v0.74.1](https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/skills/skillLoader.ts#L44-L51)), so `gemini skills list` shows a manual skill as `[Enabled]` and sync warns for each manual skill that it may be invoked automatically
- **MCP format differs from standard:**
  - No `type` field (neither `stdio` nor `http`)
  - HTTP servers use `httpUrl` (not `url`)
  - Headers supported for HTTP
  - `.gemini/settings.json` is the general Gemini settings file (theme, `context.fileName`, …), so conforme **merges** the `mcpServers` key into any existing file rather than overwriting it, and `remove gemini` / `migrate --source gemini` leave the file in place
  - The merge is JSONC-aware (comments outside `mcpServers` survive; an unparsable file is left untouched and sync fails) and keeps Gemini-only per-server options conforme never emits (`trust`, `timeout`, `includeTools`, `excludeTools`, `cwd`, …). A `type` written by `gemini mcp add -t http` is dropped on a streamable HTTP server, since it would contradict the `httpUrl` conforme writes; an SSE server keeps the `type: "sse"` conforme writes
  - Settings strings expand `$VAR`, `${VAR}` and `${VAR:-default}`; conforme keeps `${VAR}` and reads a bare `$VAR` back as `${VAR}`
  - Since v0.70.0 the default also applies to a variable that is set but empty (#30250: "apply default in ${VAR:-default} when variable is set but empty"; `envVarResolver.ts`: "If the environment variable is not defined or is empty, and a default value is provided, the default value is used")
  - `httpUrl` is deprecated upstream in favour of `url` (+ `type`) but still accepted; a `url` without `type` is now streamable HTTP with an SSE fallback. conforme keeps writing `httpUrl` for remote servers (deliberate deviation): older Gemini versions read a bare `url` as SSE
  - A legacy SSE server is written as `url` + `type: "sse"` and read back as SSE (Gemini CLI v0.63.0 reads `type === 'sse'` on a `url` server, `packages/core/src/tools/mcp-client.ts:2239-2250`); `httpUrl` stays for streamable HTTP
  - The source is authoritative for *which* servers exist: a server present only in `.gemini/settings.json` (for example one added with `gemini mcp add -s project`) is replaced on sync. This is deliberate — the same rule as every other JSON MCP target
- In an untrusted folder Gemini CLI ignores the whole `.gemini/settings.json` (MCP servers and `context.fileName` included), project skills and project agents (`packages/cli/src/config/settings.ts`: `const safeWorkspace = isTrusted ? workspace : {}`; https://github.com/google-gemini/gemini-cli/blob/v0.63.0/docs/cli/trusted-folders.md)
- A project agent is registered only once the user acknowledges it, by a hash of its content (`packages/core/src/agents/registry.ts`, `agentLoader.ts`): every sync that changes an agent file makes Gemini ask again (not in Gemini's own docs)
- A skill needs a string `name` and a string `description` (an empty description loads; `packages/core/src/skills/skillLoader.ts:49,106` at v0.63.0); an agent needs a non-empty one and is rejected otherwise. conforme always writes one, falling back to the name. Skill discovery goes one directory deep (`SKILL.md` and `*/SKILL.md`)
- Agent frontmatter includes `kind: local`. `kind` is **optional** upstream and already defaults to `local` (the other accepted value is `remote`); conforme emits it explicitly so the transport is unambiguous on a round-trip. Only `name` and `description` are required
- The agent schema is strict and rejects the whole agent when `tools` holds an unknown name. conforme translates common tool names from other hosts (`Read` → `read_file`, `Grep` → `grep_search`, `Bash` → `run_shell_command`, `Edit` → `replace`, `WebFetch` → `web_fetch`, …), respells MCP tools (`mcp__github__list_issues` → `mcp_github_list_issues`, `mcp__github` / Kiro `@github` → `mcp_github_*`; Gemini rejects any name starting with `mcp__`), maps Kiro `@mcp` to `mcp_*` (every MCP tool), keeps Gemini built-ins (including the `tracker_*` tools), `*`, `mcp_*` and valid `mcp_<server>_<tool>` names, and drops anything else; a restricted list in which nothing translates becomes `read_file` rather than every tool
- Agent `model` is passed to Gemini's API unchanged unless it is an alias, so conforme writes only `inherit`, `auto`, `pro`, `flash`, `flash-lite`, `gemini-*` or `gemma-*`; another vendor's id is left out and the agent uses the parent model
- Agent files whose name starts with `_` are skipped by Gemini, and by conforme's `read()` too, so a draft is not propagated
- Remote (A2A) agents — `kind: remote`, an agent card (`agent_card_url` / `agent_card_json`) without `kind` (the remote schema defaults `kind` to `remote`, `agentLoader.ts`), or a file whose frontmatter is a YAML list of remote agents — are neither read nor cleaned as orphans, like `_` drafts
- An agent named after a built-in one is ignored: built-ins are registered first and "The later definition will be ignored" ([`registry.ts:351`](https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/agents/registry.ts#L351)). Of `codebase_investigator`, `cli_help`, `generalist` and `browser_agent`, only `generalist` is a name conforme can write: `sync` warns
- `mcp_<server>_*` cannot name a server with an underscore: the server's name ends at the first `_` ([`mcp-tool.ts:65`](https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/tools/mcp-tool.ts#L65); "Do not use underscores (`_`) in your MCP server names", `docs/tools/mcp-server.md`), and the agent would be rejected. conforme leaves such an entry (`mcp__my_server`) out and `sync` warns; a single tool (`mcp__my_server__list`) is written
- Agent names must match `^[a-z0-9-_]+$`; conforme's name sanitizer writes kebab-case ASCII (accents folded, other characters separate words)
- Agent frontmatter also supports `display_name`, `temperature`, `max_turns`, `timeout_mins`, and `mcp_servers`; `model` defaults to `inherit`. Files whose name starts with `_` are skipped
- Gemini also reads skills from `.agents/skills/`, an alias that takes precedence over `.gemini/skills/`. conforme does not read it when Gemini is the source (known gap: the directory is shared with Codex and Zed, and a skill kept only there is not synced). When Codex or Zed is synced too, each skill exists in both roots and Gemini CLI prints "Skill conflict detected: … is overriding the same skill" for every one of them at startup (seen with Gemini CLI 0.63.0); the `.agents/skills` copy wins and works, the warning is cosmetic (known gap, design pending)
- Hierarchical: `~/.gemini/GEMINI.md` -> project -> subdirs
- Supports `@file.md` imports in GEMINI.md
- `context.fileName` in `settings.json` accepts a name or a list (e.g. `["AGENTS.md", "GEMINI.md"]`) and **adds** to `GEMINI.md`, which is always loaded: `setGeminiMdFilename` keeps the current names (`for (const filename of current) next.add(filename)`, [`memoryTool.ts:39` at v0.74.1](https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/tools/memoryTool.ts#L39), since https://github.com/google-gemini/gemini-cli/pull/26950, "made context files append instead of replace"). The docs still say "To specify a different name" (`docs/cli/gemini-md.md`). Gemini CLI does **not** read `AGENTS.md` unless configured to. conforme's `read()` honours the project `context.fileName` and adds `GEMINI.md` (once, when one is a link to the other); as a target, `sync` warns about an existing `GEMINI.md` that `context.fileName` does not name. When it names `AGENTS.md`, that file is read with the AGENTS.md convention and, with Gemini as the source, is never regenerated nor gitignored (`reads_agents_md`). With Gemini as the source, the context files it reads (`source_files`) are never written by another target, deleted by `remove`/`migrate`, nor gitignored
- As a target conforme writes the instructions to the first `context.fileName` entry other than `AGENTS.md` (`GEMINI.md` by default), and writes none when it names only `AGENTS.md` (Gemini then gets the instructions from `AGENTS.md`, which is what `migrate --output gemini` writes). `gitignore install` ignores the context file conforme writes, not a fixed `GEMINI.md`
- The Google Cloud page (https://docs.cloud.google.com/gemini/docs/codeassist/gemini-cli) is back and opens with "Gemini CLI is not optimized for the latest Gemini models"; the `google-gemini/gemini-cli` repository docs remain the canonical reference
- Since v0.66.0 settings placeholders are resolved after `.env` files load ("You can reference variables from your shell environment as well as variables loaded from `.env` files", `docs/reference/configuration.md`, #29750), so a `${VAR}` in `.gemini/settings.json` can come from `.gemini/.env` or `.env`; since v0.74.1 a project `.env` no longer sets the proxy and TLS variables (`HTTPS_PROXY`, `NODE_EXTRA_CA_CERTS`, …; `WORKSPACE_EXCLUDED_RUNTIME_ENV_VARS`, `packages/cli/src/config/settings.ts`)
- Since v0.74.0 the default container sandbox image has no global `npm` or `npx`, so an `npx` MCP server does not start inside it (`docs/tools/mcp-server.md`)
- Re-checked 2026-11-09 with Gemini CLI 0.67.0 (`gemini mcp list`, `gemini skills list`, `GEMINI_CLI_HOME` trusting the fixture): both servers with their transport, every skill, and a witness agent with an unknown tool rejected
- Verified 2026-11-04 with Gemini CLI 0.66.0 (`gemini mcp list`, `gemini skills list`, trusted folder): both servers with their transport, every skill (the "Skill conflict detected" lines for the `.agents/skills` copies, as noted above), and a witness agent with an unknown tool rejected

## Live check

2026-12-29: Gemini CLI 0.74.1, still the latest stable (`npx`, temporary `GEMINI_CLI_HOME` trusting the fixture): `mcp list` showed both generated servers with their transport, `skills list` the three skills (the `.agents/skills/` copies winning), and a witness agent with an unknown tool was refused ("Invalid tool name").


2026-12-22: Gemini CLI 0.74.1 `mcp list` found the four generated servers with their transport and `skills list` both skills, the manual one `[Enabled]`; the witness agent with an unknown tool was reported as "Agent loading error". With `-p` against a loopback stub instead of the API, the request held `GEMINI.md` for every `context.fileName` tried (unset, `"AGENTS.md"`, `["CONTEXT.md"]`) beside the named file, and an acknowledged project agent `generalist` gave "Duplicate agent name 'generalist' detected. The later definition will be ignored".

2026-12-13: Gemini CLI 0.73.0 `mcp list` and `skills list` found the generated servers and skills; a witness agent with an unknown tool was reported as "Agent loading error"; the manual skill is shown `[Enabled]` (see the manual-skill warning).

2026-12-07: Gemini CLI 0.72.1 `skills list` and `mcp list` found the two generated skills and both transports. Identically named copies in `.agents/skills` shadowed `.gemini/skills`; dummy loopback/stdio endpoints were intentionally disconnected. An invalid agent tool name in a separate fixture produced an agent loading error, confirming that validation was exercised.
