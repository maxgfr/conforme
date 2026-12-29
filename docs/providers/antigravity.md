# Antigravity CLI

> Google's Antigravity command-line agent (`agy`). Source: `--from antigravity`

**Last verified online:** 2026-12-29, against Antigravity CLI 1.6.5 (https://github.com/google-antigravity/antigravity-cli/releases)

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
- Plugins (install, manage): https://antigravity.google/docs/plugins
- Workspace trust (Antigravity App): https://antigravity.google/docs/workspace-trust
- Docs index: https://antigravity.google/docs/llms.txt
- Releases and changelog: https://github.com/google-antigravity/antigravity-cli/releases

The CLI is closed source, so these pages and the release changelog are the upstream references. Changelog entries are cited by version.

Since 1.5.23 the plugin validator also recognizes Agent Plugins 1.1.0, 1.5.25 checks names of bundled MCP tools more strictly, and 1.6.1 loads those plugins ("Added support for loading Agent Plugins 1.1.0 plugins and their portable `hooks.json` files (previously rejected as an unsupported version)", https://github.com/google-antigravity/antigravity-cli/releases). conforme reads such a bundle (see Plugins) and continues to emit the native Antigravity bundle format.

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions | `AGENTS.md`, else `GEMINI.md` | Markdown, always on; "`AGENTS.md` and `GEMINI.md` don't require frontmatter", a leading block with a `description` is optional (https://antigravity.google/docs/rules) |
| Rules | `.agents/rules/<name>.md` | Frontmatter `trigger` (`always_on`, `model_decision`, `glob` or `manual`), `description`, `globs` (comma-separated). "Antigravity scans only immediate .md children"; a file without frontmatter or with a wrong trigger is silently discarded; 24,000 bytes per file (https://antigravity.google/docs/rules) |
| Skills | `.agents/skills/<folder>/SKILL.md` | Frontmatter `name` (optional, defaults to the folder) and `description` (required), `disable-slash-command` (https://antigravity.google/docs/skills) and `disable-model-invocation`: "prevents automatic model invocation so the skill runs only when invoked explicitly via `/<name>`" (https://antigravity.google/docs/build-plugins, on plugin skills; seen on project skills too, see Live check). `.gemini/skills/` is not read (https://antigravity.google/docs/skills, https://antigravity.google/docs/cli/gcli-migration) |
| Subagents | `.agents/agents/<name>.md` (or `<name>/agent.md`) | Frontmatter `name` and `description` (both required), `tools` (default "All tools", https://antigravity.google/docs/build-plugins), `model` (`"inherit"`, `"flash_lite"`, `"flash"`, or `"pro"`, same page; the subagents page leaves out `flash_lite`), and Antigravity's own `mainAgent`, `subagent`, `commandExecutionPolicy`, `mcpServers`, `excludeDefaultComponents`, `skills` / `plugins` / `rules` / `agents` / `hooks`, which conforme neither reads nor writes (a sync rewrites the file, keeping only `tools`). Built-in subagents: `research`, `browser`, `self`, `image-generator` (https://antigravity.google/docs/subagents, changelog 1.2.16) |
| MCP | `.agents/mcp_config.json` | One `mcpServers` object. Local: `command`, `args`, `env`, `cwd`. Remote: `serverUrl` ("Endpoint URL of a remote Streamable HTTP MCP server (`url` also works)") and `headers`, no `type`; "The legacy HTTP+SSE transport and the `httpUrl` and `sseUrl` fields aren't supported". Antigravity's own per-server keys: `authProviderType`, `oauth`, `disabled`, `enabledTools`, `disabledTools`, `timeoutSeconds`, and `tools`, "Per-tool settings keyed by tool name" (`eager`, a boolean that "registers the tool upfront instead of lazily"; `background`, `"off"` or `"always"`), which conforme does not own and so keeps. JSONC accepted (changelog 1.1.24). `${VAR}` is not expanded (undocumented, https://antigravity.google/docs/mcp; seen live, see Live check) |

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
- Skills: written to the shared `.agents/skills/` and read back from it. A manual skill is written with `disable-model-invocation: true`, which keeps it out of the model's skill list.
- Subagents: `.agents/agents/<name>.md` with `name`, `description` and `model`; `model` is kept only as `inherit`, `flash`, `pro` or `flash_lite`, which is Gemini CLI's `flash-lite`: it is written `flash_lite` here (`agy plugin validate` 1.5.22 on `flash-lite`: "Invalid model tier … The loader skips this agent") and read back as `flash-lite`. A model id is left out: 1.6.2 "Added support for subagents to run on any Gemini model enabled in your model picker", but no page gives the frontmatter value and 1.5.22 refuses `gemini-3.6-flash`. No `tools` field is written. A built-in name is never written, and a user file with one of those names is neither read nor cleaned.
- MCP: merged under `mcpServers` through `json_settings`, so comments and keys conforme does not own survive, and an unparsable file is refused rather than overwritten. Local servers keep `env`; remote servers get `serverUrl` and `headers`, with no `env` and no `type`. HTTP and SSE share that key, so an SSE server is written the same way and reads back as streamable HTTP.
- Warnings: a built-in subagent name, a subagent whose `tools` are not written, any `${` in a server ("Antigravity documents no ${VAR} expansion"; the value may be sent as written; changelog 1.4.0 concerns plugin MCP servers only: their headers now get the value "like the server's command, arguments, and environment already did"), and an SSE server, which connects only if it also speaks streamable HTTP at that URL.
- The web page and the MCP reference built into `agy` now agree (they disagreed up to 1.3.5): `serverUrl` or `url`, streamable HTTP only, "The legacy HTTP+SSE transport and the `httpUrl` and `sseUrl` fields aren't supported", workspace file `<workspace>/.agents/mcp_config.json` (https://antigravity.google/docs/mcp). conforme keeps writing `serverUrl`. The Gemini CLI migration page now agrees: "`serverUrl` (or `url`) pointing to a Streamable HTTP endpoint" (https://antigravity.google/docs/cli/gcli-migration)
- Rules, skills and Markdown agents whose unquoted `description:` holds a colon load since 1.3.6 ("Fixed skills, rules, workflows, and Markdown agents failing to load with `mapping values are not allowed in this context` when an unquoted `description:` contains a colon", changelog 1.3.6): conforme reads such a rule and manages it like any other; a frontmatter broken any other way still makes Antigravity discard the file, and conforme leaves it alone
- Migrating to Antigravity writes `AGENTS.md`, since that is where its instructions live.
- Limitation with Antigravity as the source: the rules in `.agents/rules/` do not reach the tools that read only `AGENTS.md` (Codex, OpenCode, Kilo, Vibe, DeepSeek), because `AGENTS.md` is the source's own file and `sync` never rewrites it. `sync` and `check` name each such tool and the rules it misses; add those rules to `AGENTS.md` as `## Rule:` sections to share them.
- Migrating from Antigravity to one of those tools adds the `.agents/rules/` rules to `AGENTS.md` as `## Rule:` sections before removing the rule files, so none is lost.
- `type` is owned by conforme in `.agents/mcp_config.json` entries, so a stale hand-written `type` never contradicts a transport change; the `${VAR}` warning ignores `env` on a remote server, which is not written
- Rules: "an unrecognized trigger value (such as camelCase alwaysOn or modelDecision), Antigravity silently discards the rule", and `glob:` is "also accepted" for `globs:` (https://antigravity.google/docs/rules). conforme reads only rules with `always_on`, `glob`, `model_decision` or `manual` and frontmatter Antigravity parses (strict YAML, or an unquoted `description:` holding a colon, since 1.3.6), reads `glob:` as `globs:`, and never treats the other files as orphans
- MCP `disabled` (boolean): "When `true`, suspends the server connection without removing its configuration from `mcp_config.json`" (https://antigravity.google/docs/mcp). A disabled server is not read, a synced one is enabled again, and a disabled server of Antigravity's own is kept
- `agy mcp list` (1.3.2, again 1.3.5 on 2026-10-14) lists only the user configuration (`~/.gemini/config/mcp_config.json`, seen with `agy mcp add` under a scratch `HOME`), so the project `.agents/mcp_config.json` could not be confirmed with the CLI

## Unconfirmed points

- **Trust in the CLI.** The trust page covers the App and only says "the Antigravity CLI uses its own separate startup trust prompt" (https://antigravity.google/docs/workspace-trust); what the CLI holds back before it is answered is not documented. Print mode (`agy -p`, 1.5.22) loaded everything without a prompt.
- **Plugin `name` pattern.** The page now asks for `^[a-z0-9]+(-[a-z0-9]+)*$` (https://antigravity.google/docs/build-plugins), the hosted schema still allows `^[a-zA-Z0-9_-]+$` (https://antigravity.google/schemas/v1/plugin.json). The names conforme writes (`sanitize_name`) satisfy both.
- **A subagent model id** in frontmatter (1.6.2, see above).

## Live check

2026-12-29: `agy` 1.6.5 (binary of the GitHub release, digest checked, temporary `HOME`): `plugin validate --strict --json` on the synced bundle counted its skill, agent, hooks and MCP server with no error and no warning, only a note about the missing logo. Witness agents without `description`, with `model: flash-lite` or with `model: gemini-4-flash` were errors. A bundle with two skills, an agent, a hook and a server passed too. The project's own `.agents/` files were not run through `agy -p` this time.


2026-12-22, `agy` 1.5.22 (the installed version; 1.6.2 itself was not run), temporary `HOME`, `agy -p` against a local stand-in for the Gemini API, so no login and no real model: the project's `.agents/` rules, skills, subagents and MCP server all reached the request or started, and so did both `AGENTS.md` and `GEMINI.md`. A skill with `disable-model-invocation: true` was absent from the skill list, in `.agents/skills/` and in a plugin; the subagent with `model: flash_lite` was offered and the one with `flash-lite` skipped; the MCP server received `${MYVAR}` unexpanded in `args` and `env`. This settles what the 2026-10-09 run below could not.

2026-12-13: Antigravity CLI 1.5.30 `agy plugin validate --strict` passed on a generated bundle holding the `.conforme-plugin` marker and `.conforme` skill markers (no dot-path warning); a witness agent without `description` was flagged.

2026-12-07: Antigravity CLI 1.5.25 `plugin validate --strict` accepted a generated scratch bundle holding one skill, one agent, hooks and an MCP server. `agy agents` and `agy mcp list` remain insufficient proof for project configuration; no model call.

Run 2026-10-09 with `agy --version` → `1.3.2`, in a temporary project synced from a Claude source (a skill, a subagent, a stdio server with `TOKEN=${TOKEN}`, a remote server with `Authorization: Bearer ${TOKEN}`) by `conforme sync` with `only = ["antigravity"]`. `agy` was already logged in on this machine and none of these commands needed it; nothing was logged in or out. The commands ran with a temporary `HOME` as well as the real one: `agy` honours `HOME` (it creates its `~/.gemini/` state under it), and both gave the same output.

| Command | Result |
|---|---|
| `agy agents` | exit 0, empty list. The generated `.agents/agents/reviewer.md` is not listed. |
| `agy mcp list` | exit 0, `No MCP servers configured.` The generated `.agents/mcp_config.json` (`local`, `remote`) is not listed. |
| skills | `agy` has no command that lists skills; not observable without a model prompt, which needs a login and a model call. |

Reading: `agy mcp list` and `agy agents` show nothing from the project's `.agents/`, so either they only list user-level (`~/.gemini/`) configuration or the project is not trusted. The CLI documents no flag to tell which. This run proved nothing either way; the 2026-12-22 one above does.

## Notes

- Antigravity always loads a root `AGENTS.md` (and `GEMINI.md`) whole, without activation modes, next to `.agents/rules/`, so in a project that keeps an `AGENTS.md` with rule sections its rules reach Antigravity twice and glob/manual rules are always on there. This is the same trade-off as Kiro, Grok Build, Devin and Zoo Code: the generated `AGENTS.md` keeps its sections for the tools that read only `AGENTS.md` (Codex, OpenCode, …), and when `AGENTS.md` is the source's own file (`migrate --source codex --output antigravity`) it is left as it is.
- `AGENTS.md` and `GEMINI.md` both load: "At each level, it reads `AGENTS.md`, `GEMINI.md`, and the `.agents/` folder" (https://antigravity.google/docs/customization-discovery), and rules are "**cumulative**, not replacement-based" (https://antigravity.google/docs/rules). With Antigravity as the source conforme reads `GEMINI.md` only when there is no `AGENTS.md` (known gap, deliberate: beside an `AGENTS.md`, `GEMINI.md` is usually the Gemini CLI target's own output, which would then be read twice and no longer be written)
- Antigravity also reads `AGENTS.md` or `GEMINI.md` under `.agents/` (https://antigravity.google/docs/rules); conforme reads only the root files.
- Folder aliases: "Antigravity also recognizes folders named `.agent/`, `_agents/`, and `_agent/`", and a repository's `.gemini/config.json` `personal_customization_dir` points at a per-person folder whose `.agents/` wins: "Customizations in that folder take priority over the project's own `.agents/` folder" (https://antigravity.google/docs/customization-discovery). The rules page also keeps a "legacy `<dir>/.agent/rules/*.md`" and the skills page "backward compatibility for `.agent/skills`" (https://antigravity.google/docs/rules, https://antigravity.google/docs/skills); conforme reads and writes only `.agents/`, and never a personal folder (deliberate: it never writes the legacy folders, and a project still on them is migrated by renaming the folder)
- A `manual` rule works in the IDE only: "Antigravity CLI doesn't support `@`-mentioning `manual` rules" (https://antigravity.google/docs/rules). conforme writes it all the same; in the CLI its text is reached through a generated `AGENTS.md`
- 1.6.4 rejects malformed MCP URLs and lowers the default subagent nesting from 10 to 5 (https://github.com/google-antigravity/antigravity-cli/releases); neither changes a file conforme writes
- `.agents/skills/` is shared with Codex and Zed. `remove` and `migrate` never delete a file another kept tool generates there.
- Not handled: workflows, `.agents/*.json` manifests (`.agents/plugins.json` included), nested rule folders listed in `.agents/rules.json`, versioned skill folders (`<package>/<version>/SKILL.md`, which "resolve the `stable` channel when defined or the highest SemVer version otherwise", https://antigravity.google/docs/skills), and the `<name>/agent.md` subagent layout on write (it is read, one folder deep, the folder name standing in for a missing `name`). `inheritMcp` and `inheritCustomizations` (both default `true`, https://antigravity.google/docs/build-plugins) are not written, so a synced subagent inherits the workspace's MCP servers, skills, rules and hooks.

## Plugins

Verified 2026-12-02 against Antigravity CLI 1.5.22 (changelog and local `agy plugin validate --strict`). Plugin hooks "run with their working directory (`cwd`) set to `<plugin-root>`" and "should use relative paths (such as `node ./scripts/policy.mjs`) rather than `${PLUGIN_ROOT}`" (https://antigravity.google/docs/build-plugins/); since 1.5.6 `agy plugin validate` warns on `${PLUGIN_ROOT}` in a hook command and fails with `--strict`, so conforme writes `${PLUGIN_ROOT}/` as `./` there and reads `./` back as `${PLUGIN_ROOT}/`. A plugin MCP server's `${VAR}` expands only when declared in its `variables` ("interpolated as `${ACME_API_TOKEN}`", build-plugins); conforme declares none, and `sync` warns about each such server (`agy` 1.5.3: "`${API_TOKEN}` isn't declared in \"variables\", so it's passed as is").

- Bundles load from `.agents/plugins/<plugin>/` ("Manifests add to the standard folders; they don't replace them", https://antigravity.google/docs/customization-discovery); conforme reads and writes them (`plugins::ANTIGRAVITY_PLUGINS`, a `ManagedKind::Bundles` directory).
- Manifest: on read `.antigravity-plugin/plugin.json`, which "takes precedence over root `plugin.json`" (build-plugins), then `.gemini-plugin/plugin.json`, then `plugin.json` (the first found wins); conforme writes `plugin.json` with `$schema` `https://antigravity.google/schemas/v1/plugin.json`, `name`, `description`, `version`, `author` (a string), `homepage`, `repository`, `license`, `keywords`, and `disabled: true` for a plugin switched off ("User enable or disable choices take precedence", https://antigravity.google/docs/build-plugins).
- Components (https://antigravity.google/docs/build-plugins/): `skills/<name>/SKILL.md`, `agents/<name>.md`, `rules/<name>.md` with the `trigger` frontmatter of `.agents/rules/`, `rules/AGENTS.md` (the plugin's always-on instructions, no frontmatter; the page says "`rules/AGENTS.md` (or `rules/GEMINI.md`)", so a bundle with only `rules/GEMINI.md` is read from that file, while conforme writes `rules/AGENTS.md`), and `mcp_config.json` (`mcpServers`, the shape of `.agents/mcp_config.json`). Other text files are carried as they are. A bundle's `hooks.json` (named groups; `PreToolUse` / `PostToolUse` with a matcher and nested handlers, `SessionStart` / `Stop` flat) is read and written as the plugin's hooks, under a `conforme` group, matchers in Antigravity's tool names as `agy plugin validate` gives them (`Bash` → `run_command`; 1.5.22 `--strict` still says "Grep is Claude Code's name for a tool, so it never matches; match \"grep_search\" instead"); other events are left out (warned). Read, Write, Edit and MultiEdit are written only as the current `read_file`, `write_file` and `edit_file`, since matchers "don't rewrite retired legacy names (`view_file`, `write_to_file`, `replace_file_content`)" (https://antigravity.google/docs/hooks/); those retired names, and `multi_replace_file_content`, which earlier conforme versions wrote beside the current ones, are still read back as Claude Code's.
- A bundle's MCP servers name the plugin's folder as Antigravity expands it: "`${PLUGIN_ROOT}` ... Expanded in `args`, `cwd`, and custom `env` values in MCP server definitions" (https://antigravity.google/docs/build-plugins/), so `${CLAUDE_PLUGIN_ROOT}` / `${CLAUDE_PLUGIN_DATA}` are written `${PLUGIN_ROOT}` / `${PLUGIN_DATA}`, and a `command` in the plugin root `./<path>` (read back as `${PLUGIN_ROOT}/<path>`). Checked 2026-12-02 with `agy plugin validate --strict` 1.5.22: it fails on `${CLAUDE_PLUGIN_ROOT}/scripts/server.js` in `args` and warns "${PLUGIN_ROOT} and ${PLUGIN_DATA} aren't expanded in \"command\", only in \"args\", \"env\" and \"cwd\""; the written bundle passes. Which folder a relative `command` runs from is not documented for MCP servers (hooks run in the plugin root)
- Portable bundles: "Antigravity detects an Agent Plugins package from the `$schema` URL in `plugin.json`" (`https://agent-plugins.org/schemas/1.0.0/plugin.schema.json` or `1.1.0`, https://antigravity.google/docs/build-plugins). conforme then reads `mcp.json` instead of `mcp_config.json` (minus the servers `com.google.antigravity/mcp_config.json` marks `disabled`) and, from 1.1.0, the portable `hooks.json`: `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop`, no matcher, `command` and `args` joined into one quoted shell command since upstream runs them "directly rather than as a shell command string". Their stdin and stdout JSON is the specification's `snake_case` one, which conforme does not translate. The overlay's other fields are not carried
- A hook handler's `type` is optional ("Defaults to `"command"`", https://antigravity.google/docs/hooks), so a handler without it is read
- `.agents/plugins/` is also where Codex keeps its repository marketplace (`marketplace.json`): only bundle folders there are conforme's, and `gitignore install` ignores `.agents/plugins/*/`.
- Project hooks (`hooks = true`): conforme writes the `conforme` group of `.agents/hooks.json` (https://antigravity.google/docs/hooks/), the user's other groups untouched; `PreToolUse`, `PostToolUse`, `SessionStart` and `Stop`, matchers in Antigravity's tool names; a hook must return an explicit deny decision to enforce a gate, which `sync` warns about. Since 1.5.25, project and user pre-tool hooks no longer block on execution failure; do not rely on a failing command as a policy gate (https://github.com/google-antigravity/antigravity-cli/releases/tag/1.5.25). 1.5.30 fixed `PreToolUse` hooks "that exit `0` with JSON omitting `decision` … denying the tool call instead of defaulting to `"allow"` with normal permission checks" (https://github.com/google-antigravity/antigravity-cli/releases/tag/1.5.30): a guard must still print an explicit deny to block
- Working directory of a project hook: "relative `command` paths resolve relative to the directory containing `hooks.json`, which is `.agents/` here" (https://antigravity.google/docs/hooks/), while every other tool starts a hook in the project. conforme therefore writes `cd .. && <command>` and takes it off on read; a hook of the user's own is read as `cd "${CLAUDE_PROJECT_DIR}/.agents" && <command>`
- Search tools: 1.2.7 retired `grep_search`, `find_by_name` and `list_dir` from the default agent, "while keeping them available to custom agents that explicitly list them in `tools`" (https://github.com/google-antigravity/antigravity-cli/releases). A hook on `Grep`, `Glob` or `LS` is still written with those names, and `sync` warns that it does not run for the default agent
- A bundle's `plugin.json` may hold comments and trailing commas (1.6.3), and its `skills` lists folders read in addition to `skills/` (https://antigravity.google/docs/build-plugins/): conforme reads both
- The Gemini CLI target is unchanged; see [gemini.md](gemini.md).
