# Antigravity CLI

> Google's Antigravity command-line agent (`agy`). Source: `--from antigravity`

**Last verified online:** 2026-12-13, against Antigravity CLI 1.5.30 (https://github.com/google-antigravity/antigravity-cli/releases, local `agy` 1.5.30)

## Official docs

- Rules: https://antigravity.google/docs/rules
- Skills: https://antigravity.google/docs/skills
- Subagents: https://antigravity.google/docs/subagents
- MCP: https://antigravity.google/docs/mcp
- Gemini CLI migration (what moves where): https://antigravity.google/docs/cli/gcli-migration
- Where customizations are discovered (folder aliases, precedence): https://antigravity.google/docs/customization-discovery
- CLI reference (settings, `trustedWorkspaces`): https://antigravity.google/docs/cli/reference
- Hooks: https://antigravity.google/docs/hooks
- Build plugins: https://antigravity.google/docs/build-plugins
- Releases and changelog: https://github.com/google-antigravity/antigravity-cli/releases

The CLI is closed source, so these pages and the release changelog are the upstream references. Changelog entries are cited by version.

Since 1.5.23 the plugin validator also recognizes Agent Plugins 1.1.0, and 1.5.25 checks names of bundled MCP tools more strictly (https://github.com/google-antigravity/antigravity-cli/releases). conforme continues to emit the native Antigravity bundle format.

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions | `AGENTS.md`, else `GEMINI.md` | Markdown; "do not use frontmatter … (always_on)" (https://antigravity.google/docs/rules) |
| Rules | `.agents/rules/<name>.md` | Frontmatter `trigger` (`always_on`, `model_decision`, `glob` or `manual`), `description`, `globs` (comma-separated). "Antigravity scans only immediate .md children"; a file without frontmatter or with a wrong trigger is silently discarded; 24,000 bytes per file (https://antigravity.google/docs/rules) |
| Skills | `.agents/skills/<folder>/SKILL.md` | Frontmatter `name` (optional, defaults to the folder) and `description` (required); no manual-invocation flag. `.gemini/skills/` is not read (https://antigravity.google/docs/skills, https://antigravity.google/docs/cli/gcli-migration) |
| Subagents | `.agents/agents/<name>.md` (or `<name>/agent.md`) | Frontmatter `name` and `description` (both required), `tools` (default `[]`), `model` ("inherit, flash, or pro"), and Antigravity's own `mainAgent`, `subagent`, `commandExecutionPolicy`, `mcpServers`, `skills` / `plugins`, which conforme neither reads nor writes (a sync rewrites the file, keeping only `tools`). Built-in subagents: `research`, `browser`, `self`, `image-generator` (https://antigravity.google/docs/subagents, changelog 1.2.16) |
| MCP | `.agents/mcp_config.json` | One `mcpServers` object. Local: `command`, `args`, `env`, `cwd`. Remote: `serverUrl` ("Endpoint URL of a remote MCP server that uses the Streamable HTTP transport. You can also use `url`.") and `headers`, no `type`; "The legacy HTTP+SSE transport and the `httpUrl` and `sseUrl` fields aren't supported". Antigravity's own per-server keys: `authProviderType`, `oauth`, `disabled`, `enabledTools`, `disabledTools`, `timeoutSeconds`, and `tools`, "Per-tool settings keyed by tool name" (`eager`, a boolean that "registers the tool upfront instead of lazily"; `background`, `"off"` or `"always"`), which conforme does not own and so keeps. JSONC accepted (changelog 1.1.24). `${VAR}` expansion undocumented (https://antigravity.google/docs/mcp) |

Detection signals (changelog 1.1.16): `.agents/mcp_config.json`, `.agents/rules/`, `.agents/agents/`, `.antigravityignore`.

## Activation modes

| Mode | Frontmatter on the rule file |
|------|------------------------------|
| Always | `trigger: always_on` |
| Glob | `trigger: glob` + `globs:` (comma-separated) |
| Agent Decision | `trigger: model_decision` + `description:` |
| Manual | `trigger: manual` |

## conforme adapter

- File: `src/adapters/antigravity.rs`
- ID: `antigravity`, name `Antigravity CLI`
- Capabilities: activation modes, skills, subagents, MCP
- Detected by `.agents/mcp_config.json`, a `.agents/rules/` or `.agents/agents/` directory, or `.antigravityignore`. `.agents/skills/` alone does not detect it, because Codex and Zed write that folder too.
- Instructions: read from `AGENTS.md`, else `GEMINI.md`. As a target, the instructions reach Antigravity through the generated root `AGENTS.md`; this target writes no instruction file. With Antigravity as the source, that file stays the source's own: no target writes it, and `sync` does not regenerate it.
- Rules: one file per rule in `.agents/rules/`. `read()` reads only the top-level `.md` files and skips any file without a `trigger`.
- Skills: written to the shared `.agents/skills/` and read back from it. A manual skill is written with a warning, since Antigravity has no manual-only skill.
- Subagents: `.agents/agents/<name>.md` with `name`, `description` and `model`; `model` is kept only as `inherit`, `flash` or `pro`. No `tools` field is written. A built-in name is never written, and a user file with one of those names is neither read nor cleaned.
- MCP: merged under `mcpServers` through `json_settings`, so comments and keys conforme does not own survive, and an unparsable file is refused rather than overwritten. Local servers keep `env`; remote servers get `serverUrl` and `headers`, with no `env` and no `type`. HTTP and SSE share that key, so an SSE server is written the same way and reads back as streamable HTTP.
- Warnings: a manual skill, a built-in subagent name, any `${` in a server ("Antigravity documents no ${VAR} expansion"; the value may be sent as written; changelog 1.4.0 concerns plugin MCP servers only: their headers now get the value "like the server's command, arguments, and environment already did"), and an SSE server, which connects only if it also speaks streamable HTTP at that URL.
- The web page and the MCP reference built into `agy` now agree (they disagreed up to 1.3.5): `serverUrl` or `url`, streamable HTTP only, "The legacy HTTP+SSE transport and the `httpUrl` and `sseUrl` fields aren't supported", workspace file `<workspace>/.agents/mcp_config.json` (https://antigravity.google/docs/mcp). conforme keeps writing `serverUrl`. The Gemini CLI migration page still calls `url` a legacy key (https://antigravity.google/docs/cli/gcli-migration)
- Rules, skills and Markdown agents whose unquoted `description:` holds a colon load since 1.3.6 ("Fixed skills, rules, workflows, and Markdown agents failing to load with `mapping values are not allowed in this context` when an unquoted `description:` contains a colon", changelog 1.3.6): conforme reads such a rule and manages it like any other; a frontmatter broken any other way still makes Antigravity discard the file, and conforme leaves it alone
- Migrating to Antigravity writes `AGENTS.md`, since that is where its instructions live.
- Limitation with Antigravity as the source: the rules in `.agents/rules/` do not reach the tools that read only `AGENTS.md` (Codex, OpenCode, Kilo, Vibe, DeepSeek), because `AGENTS.md` is the source's own file and `sync` never rewrites it. `sync` and `check` name each such tool and the rules it misses; add those rules to `AGENTS.md` as `## Rule:` sections to share them.
- Migrating from Antigravity to one of those tools adds the `.agents/rules/` rules to `AGENTS.md` as `## Rule:` sections before removing the rule files, so none is lost.
- `type` is owned by conforme in `.agents/mcp_config.json` entries, so a stale hand-written `type` never contradicts a transport change; the `${VAR}` warning ignores `env` on a remote server, which is not written
- Rules: "an unrecognized trigger value (such as camelCase alwaysOn or modelDecision), Antigravity silently discards the rule", and `glob:` is "also accepted" for `globs:` (https://antigravity.google/docs/rules). conforme reads only rules with `always_on`, `glob`, `model_decision` or `manual` and frontmatter Antigravity parses (strict YAML, or an unquoted `description:` holding a colon, since 1.3.6), reads `glob:` as `globs:`, and never treats the other files as orphans
- MCP `disabled` (boolean): "Temporarily disable a server without removing its configuration" (https://antigravity.google/docs/mcp). A disabled server is not read, a synced one is enabled again, and a disabled server of Antigravity's own is kept
- `agy mcp list` (1.3.2, again 1.3.5 on 2026-10-14) lists only the user configuration (`~/.gemini/config/mcp_config.json`, seen with `agy mcp add` under a scratch `HOME`), so the project `.agents/mcp_config.json` could not be confirmed with the CLI

## Unconfirmed points

- **`${VAR}` in `.agents/mcp_config.json`.** The docs do not document expansion. conforme writes `${VAR}` as written and warns. The live check below could not prove expansion, so the warning stays.
- **A subagent without `tools`.** The page gives a default of `[]` and does not say what an empty list allows, so the warning's "it can use every tool" is unconfirmed. It also warns that "an unmapped or misspelled tool name in the `tools` list may cause the subagent process to hang", which is why conforme copies no tool name from another host (https://antigravity.google/docs/subagents).
- **Order of `AGENTS.md` and `GEMINI.md`.** The pages say "`<dir>/AGENTS.md` or `<dir>/GEMINI.md`" and "GEMINI.md and AGENTS.md files", with no order (https://antigravity.google/docs/rules, https://antigravity.google/docs/cli/gcli-migration); conforme reads `AGENTS.md` first.
- **Trust.** Not confirmed whether Antigravity loads a project's `.agents/` rules, skills, subagents and MCP servers only in a trusted folder, as Gemini CLI and Mistral Vibe do. The live check below did not settle it.

## Live check

2026-12-13: Antigravity CLI 1.5.30 `agy plugin validate --strict` passed on a generated bundle holding the `.conforme-plugin` marker and `.conforme` skill markers (no dot-path warning); a witness agent without `description` was flagged.

2026-12-07: Antigravity CLI 1.5.25 `plugin validate --strict` accepted a generated scratch bundle holding one skill, one agent, hooks and an MCP server. `agy agents` and `agy mcp list` remain insufficient proof for project configuration; no model call.

Run 2026-10-09 with `agy --version` → `1.3.2`, in a temporary project synced from a Claude source (a skill, a subagent, a stdio server with `TOKEN=${TOKEN}`, a remote server with `Authorization: Bearer ${TOKEN}`) by `conforme sync` with `only = ["antigravity"]`. `agy` was already logged in on this machine and none of these commands needed it; nothing was logged in or out. The commands ran with a temporary `HOME` as well as the real one: `agy` honours `HOME` (it creates its `~/.gemini/` state under it), and both gave the same output.

| Command | Result |
|---|---|
| `agy agents` | exit 0, empty list. The generated `.agents/agents/reviewer.md` is not listed. |
| `agy mcp list` | exit 0, `No MCP servers configured.` The generated `.agents/mcp_config.json` (`local`, `remote`) is not listed. |
| skills | `agy` has no command that lists skills; not observable without a model prompt, which needs a login and a model call. |

Reading: `agy mcp list` and `agy agents` show nothing from the project's `.agents/`, so either they only list user-level (`~/.gemini/`) configuration or the project is not trusted. The CLI documents no flag to tell which. This is **not proven** either way, and neither is `${TOKEN}` expansion: the only way to see it is to run a prompt that starts the server, which this check does not do. The `${VAR}` warning in `src/adapters/antigravity.rs` is kept.

## Notes

- Antigravity always loads a root `AGENTS.md` (and `GEMINI.md`) whole, without activation modes, next to `.agents/rules/`, so in a project that keeps an `AGENTS.md` with rule sections its rules reach Antigravity twice and glob/manual rules are always on there. This is the same trade-off as Kiro, Grok Build, Devin and Zoo Code: the generated `AGENTS.md` keeps its sections for the tools that read only `AGENTS.md` (Codex, OpenCode, …), and when `AGENTS.md` is the source's own file (`migrate --source codex --output antigravity`) it is left as it is.
- Antigravity also reads `AGENTS.md` or `GEMINI.md` under `.agents/` (https://antigravity.google/docs/rules); conforme reads only the root files.
- Folder aliases: "Antigravity also recognizes folders named `.agent/`, `_agents/`, and `_agent/`", and a repository's `.gemini/config.json` `personal_customization_dir` points at a per-person folder whose `.agents/` wins: "Customizations in that folder take priority over the project's own `.agents/` folder" (https://antigravity.google/docs/customization-discovery). The rules page also keeps a "legacy path at `.agent/rules/`" and the skills page "backward compatibility for `.agent/skills`" (https://antigravity.google/docs/rules, https://antigravity.google/docs/skills); conforme reads and writes only `.agents/`, and never a personal folder (deliberate: it never writes the legacy folders, and a project still on them is migrated by renaming the folder)
- `.agents/skills/` is shared with Codex and Zed. `remove` and `migrate` never delete a file another kept tool generates there.
- Not handled: workflows, hooks, `.agents/*.json` manifests (`.agents/plugins.json` included), nested rule folders listed in `.agents/rules.json`, and the `<name>/agent.md` subagent layout on write.

## Plugins

Verified 2026-12-02 against Antigravity CLI 1.5.22 (changelog and local `agy plugin validate --strict`). A plugin hook runs with "its working directory (`cwd`) set to `<plugin-root>`" and "should use relative paths (such as `node ./scripts/policy.mjs`) rather than `${PLUGIN_ROOT}`" (https://antigravity.google/docs/build-plugins/); since 1.5.6 `agy plugin validate` warns on `${PLUGIN_ROOT}` in a hook command and fails with `--strict`, so conforme writes `${PLUGIN_ROOT}/` as `./` there and reads `./` back as `${PLUGIN_ROOT}/`. A plugin MCP server's `${VAR}` expands only when declared in its `variables` ("interpolated as `${ACME_API_TOKEN}`", build-plugins); conforme declares none, and `sync` warns about each such server (`agy` 1.5.3: "`${API_TOKEN}` isn't declared in \"variables\", so it's passed as is").

- Bundles load from `.agents/plugins/<plugin>/` ("Manifests add to the standard folders; they don't replace them", https://antigravity.google/docs/customization-discovery); conforme reads and writes them (`plugins::ANTIGRAVITY_PLUGINS`, a `ManagedKind::Bundles` directory).
- Manifest: on read `.antigravity-plugin/plugin.json`, which "takes precedence over root `plugin.json`" (build-plugins), then `.gemini-plugin/plugin.json`, then `plugin.json` (the first found wins); conforme writes `plugin.json` with `$schema` `https://antigravity.google/schemas/v1/plugin.json`, `name` (`^[a-zA-Z0-9_-]+$`), `description`, `version`, `author` (a string), `homepage`, `repository`, `license`, `keywords`, and `disabled: true` for a plugin switched off ("A user's own enable/disable choice takes precedence", https://antigravity.google/schemas/v1/plugin.json).
- Components (https://antigravity.google/docs/build-plugins/): `skills/<name>/SKILL.md`, `agents/<name>.md`, `rules/<name>.md` with the `trigger` frontmatter of `.agents/rules/`, `rules/AGENTS.md` (the plugin's always-on instructions, no frontmatter; the page says "`rules/AGENTS.md` (or `rules/GEMINI.md`)", so a bundle with only `rules/GEMINI.md` is read from that file, while conforme writes `rules/AGENTS.md`), and `mcp_config.json` (`mcpServers`, the shape of `.agents/mcp_config.json`). Other text files are carried as they are. A bundle's `hooks.json` (named groups; `PreToolUse` / `PostToolUse` with a matcher and nested handlers, `SessionStart` / `Stop` flat) is read and written as the plugin's hooks, under a `conforme` group, matchers in Antigravity's tool names as `agy plugin validate` gives them (`Bash` → `run_command`; 1.5.22 `--strict` still says "Grep is Claude Code's name for a tool, so it never matches; match \"grep_search\" instead"); other events are left out (warned). Read, Write, Edit and MultiEdit are written only as the current `read_file`, `write_file` and `edit_file`, since matchers "do not rewrite retired legacy names (`view_file`, `write_to_file`, `replace_file_content`)" (https://antigravity.google/docs/hooks/); those retired names, and `multi_replace_file_content`, which earlier conforme versions wrote beside the current ones, are still read back as Claude Code's.
- A bundle's MCP servers name the plugin's folder as Antigravity expands it: "`${PLUGIN_ROOT}` ... Expanded in `args`, `cwd`, and custom `env` values in MCP server definitions" (https://antigravity.google/docs/build-plugins/), so `${CLAUDE_PLUGIN_ROOT}` / `${CLAUDE_PLUGIN_DATA}` are written `${PLUGIN_ROOT}` / `${PLUGIN_DATA}`, and a `command` in the plugin root `./<path>` (read back as `${PLUGIN_ROOT}/<path>`). Checked 2026-12-02 with `agy plugin validate --strict` 1.5.22: it fails on `${CLAUDE_PLUGIN_ROOT}/scripts/server.js` in `args` and warns "${PLUGIN_ROOT} and ${PLUGIN_DATA} aren't expanded in \"command\", only in \"args\", \"env\" and \"cwd\""; the written bundle passes. Which folder a relative `command` runs from is not documented for MCP servers (hooks run in the plugin root)
- `.agents/plugins/` is also where Codex keeps its repository marketplace (`marketplace.json`): only bundle folders there are conforme's, and `gitignore install` ignores `.agents/plugins/*/`.
- Project hooks (`hooks = true`): conforme writes the `conforme` group of `.agents/hooks.json` (https://antigravity.google/docs/hooks/), the user's other groups untouched; `PreToolUse`, `PostToolUse`, `SessionStart` and `Stop`, matchers in Antigravity's tool names; a hook must return an explicit deny decision to enforce a gate, which `sync` warns about. Since 1.5.25, project and user pre-tool hooks no longer block on execution failure; do not rely on a failing command as a policy gate (https://github.com/google-antigravity/antigravity-cli/releases/tag/1.5.25). 1.5.30 fixed `PreToolUse` hooks "that exit `0` with JSON omitting `decision` … denying the tool call instead of defaulting to `"allow"` with normal permission checks" (https://github.com/google-antigravity/antigravity-cli/releases/tag/1.5.30): a guard must still print an explicit deny to block
- The Gemini CLI target is unchanged; see [gemini.md](gemini.md).
