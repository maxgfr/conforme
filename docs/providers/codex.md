# OpenAI Codex CLI

> OpenAI's AI CLI agent. Source: `--from codex`

**Last verified online:** 2026-12-07, against Codex CLI 0.174.0 (https://github.com/openai/codex/releases)

## Official docs

- AGENTS.md guide: https://learn.chatgpt.com/docs/agent-configuration/agents-md
- Skills: https://learn.chatgpt.com/docs/build-skills
- MCP configuration: https://learn.chatgpt.com/docs/extend/mcp
- CLI reference: https://learn.chatgpt.com/docs/developer-commands
- CLI features: https://learn.chatgpt.com/docs/codex/cli
- Config basics: https://learn.chatgpt.com/docs/config-file/config-basic
- Advanced config: https://learn.chatgpt.com/docs/config-file/config-advanced
- Config reference: https://learn.chatgpt.com/docs/config-file/config-reference
- Subagents: https://learn.chatgpt.com/docs/agent-configuration/subagents
- Changelog: https://learn.chatgpt.com/docs/changelog
- GitHub: https://github.com/openai/codex
- Annotated `config.toml` (`[mcp_servers.*]`, `project_doc_fallback_filenames`, `trust_level`): https://learn.chatgpt.com/docs/config-file/config-sample
- Approvals and security (`trust_level = "untrusted"` disables project config): https://learn.chatgpt.com/docs/agent-approvals-security
- Environment variables (`CODEX_HOME`): https://learn.chatgpt.com/docs/config-file/environment-variables
- Custom prompts (deprecated for skills, user-level only): https://learn.chatgpt.com/docs/custom-prompts
- Command rules (Starlark `.codex/rules/*.rules`, not instruction rules): https://learn.chatgpt.com/docs/agent-configuration/rules
- Hooks: https://learn.chatgpt.com/docs/hooks
- Plugin package and marketplaces: https://developers.openai.com/plugins/build/plugins

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions | `AGENTS.md` (native) | Markdown |
| Skills | `.agents/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` |
| MCP | `~/.codex/config.toml` (global) or `.codex/config.toml` (project; loaded only in a trusted project) | TOML: `[mcp_servers.<name>]` (NOT JSON) |
| Agents | `.codex/agents/<name>.toml` (project; loaded only in a trusted project) | TOML: `name`, `description`, `developer_instructions` (all required) |

## Activation modes

No activation modes. Reads AGENTS.md natively (all content always-on).

## conforme adapter

- File: `src/adapters/codex.rs`
- ID: `codex`
- Capabilities: skills, agents, MCP
- No activation modes; agents are written to and read from `.codex/agents/*.toml` (see Notes)
- Generates and reads project-scoped MCP config in `.codex/config.toml`
- Atomically merges MCP tables without replacing unrelated Codex settings, comments, or Codex-specific server options; a server that left the source is dropped, one with `enabled = false` is kept
- Preserves the shared `.codex/config.toml` during `remove codex` and `migrate --source codex` instead of deleting unrelated settings
- Watches the `.codex/` directory when Codex is configured as the source, including atomic saves and late creation of `config.toml`
- Reads AGENTS.md natively
- Skills in `.agents/skills/` (shared format, also read by Zed, Gemini CLI, OpenCode, Kilo Code and Mistral Vibe)
- `read()` round-trips AGENTS.md, skills (`.agents/skills/`), agents (`.codex/agents/*.toml`), and MCP servers (`.codex/config.toml`); the file is parsed with conforme's AGENTS.md convention (instructions plus `## Rule:` sections), and its `## Skill:`/`## Agent:`/`## MCP:` sections are added to what this tool's own files hold (which win on a name clash). With this tool as the source, AGENTS.md *is* the source: sync never regenerates it (`generate_agents_md` does not apply), `gitignore install` keeps it tracked, and `remove`/`migrate` never delete it (`source_files()`)
- A server whose table says `enabled = false` is not read when Codex is the source, and is kept when Codex is a target; any other server the source no longer defines is dropped
- Codex refuses a server whose name does not match `^[a-zA-Z0-9_:@/.-]+$` ("Invalid MCP server name '{server_name}': must match pattern {pattern}", `validate_mcp_server_name` in https://github.com/openai/codex/blob/main/codex-rs/codex-mcp/src/rmcp_client.rs, checked per server at startup): `sync` warns about such a name. Verified 2026-10-14 with `codex mcp get --json` (0.162.1): `env_vars`, `bearer_token_env_var`; `codex debug prompt-input` lists the automatic skills and not the manual one, whose body is not in the loaded `AGENTS.md`

## Notes

- Plugins (verified 2026-11-12 against Codex CLI 0.167.2 and `openai/codex` main): conforme writes each plugin's bundle in `.codex/plugins/<plugin>/` (`plugins::CODEX_PLUGINS`: Agent Plugins `plugin.json`, `skills/`, `mcp.json`; `.codex-plugin/plugin.json` read too, "a compatibility fallback"), lists it in the repository marketplace `.agents/plugins/marketplace.json` (`{"source": "local", "path": "./.codex/plugins/<plugin>"}`, `policy` `AVAILABLE` / `ON_INSTALL`, `category`) and enables it with `[plugins."<plugin>@<marketplace>"] enabled = true` (`false` when disabled) in `.codex/config.toml` (https://developers.openai.com/plugins/build/plugins). Codex finds that marketplace from a session's working directory (`discover_marketplace_paths_from_roots`, https://github.com/openai/codex/blob/main/codex-rs/core-plugins/src/marketplace.rs), resolves the path from the repository root, and installs the enabled plugin during its marketplace refresh; `codex plugin list` passes no project root and does not show it. Both files are merged and shared: the user's entries, tables and the marketplace's own `name` are kept, and only what points at a bundle conforme wrote is pruned. A Codex plugin holds no subagents nor rules: they reach Codex as its own `.codex/agents/` and through AGENTS.md. `plugins._default.enabled` sets "the default activation state for installed plugins" (https://learn.chatgpt.com/docs/config-file/config-reference); conforme always writes an explicit `enabled` for each plugin and ignores `_default` on read (not a `<plugin>@<marketplace>` id). Checked: `codex plugin marketplace add <project>` then `codex plugin add <plugin>@<marketplace>` installs the generated bundle.
- Codex 0.174.0 still skips hooks from a portable Agent Plugins manifest: the [stable loader](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/core-plugins/src/loader.rs#L942-L952) returns an empty hook list for `PluginManifestFormat::AgentPlugin`. The current plugin package docs already describe discovering hooks from the root `plugin.json` and GitHub main implements it; do not enable that output until a stable release contains the loader change. conforme continues to warn when translating a plugin whose hooks the stable Codex format cannot hold.
- Marketplace plugins: the project's `[plugins."<plugin>@<marketplace>"] enabled` tables (other than its repository marketplace's) are read as the plugins it enables from a marketplace, and merged when Codex is a target. Codex clones no marketplace a project names: it syncs only OpenAI's own at start (`codex-rs/core-plugins/src/startup_sync.rs`), and a configured Git marketplace resolves to `$CODEX_HOME/.tmp/marketplaces/<name>` (`installed_marketplaces.rs:12`), so `sync` prints the `codex plugin marketplace add <repo>` each user runs once.
- Project hooks (`hooks = true`): `.codex/hooks.json`, `{"hooks": {Event: [{matcher, hooks: [{type: "command", command, timeout}]}]}}`, Claude Code's shape (https://learn.chatgpt.com/docs/hooks); Codex runs one only in a trusted project, once approved with `/hooks`, and names some tools its own way (`apply_patch` for edits), so a matcher is written as the source has it. Codex's events are those of `HookEventsToml` (`codex-rs/protocol/src/hooks.rs`), which ignores any other key without a word: a hook on `Notification`, `PostToolUseFailure` or `PermissionDenied` is left out with a warning
- Codex hook docs (https://learn.chatgpt.com/docs/hooks) also describe the `Edit` and `Write` aliases for the `apply_patch` matcher. `SessionEnd` and `Interrupt` default to one second and allow at most three seconds; conforme carries a source timeout without normalizing tool-specific limits.
- Hooks can also be declared inline: "In each directory, you can also declare hooks inline under `[hooks]` in `config.toml`" (https://learn.chatgpt.com/docs/hooks). conforme reads and writes only `.codex/hooks.json`, so with Codex as the source inline `[hooks]` in `.codex/config.toml` are not read (known gap)
- Codex 0.173.0: "Supported synchronous command and MCP tool hooks can set `onFailure` to `block`" (#62831; `on_failure`, `rename = "onFailure"`, "Defaults to continue" in `codex-rs/protocol/src/hooks.rs`). conforme does not write `onFailure`, so a synced hook keeps the default (continue)
- Repository marketplace lookup: Codex takes the first marketplace manifest it finds in a root, `.agents/plugins/marketplace.json` before `.agents/plugins/api_marketplace.json`, `.claude-plugin/marketplace.json` and `.cursor-plugin/marketplace.json` (`MARKETPLACE_MANIFEST_RELATIVE_PATHS` in `codex-rs/core-plugins/src/marketplace.rs`), so the one conforme writes for its bundles hides a `.claude-plugin/marketplace.json` or `.cursor-plugin/marketplace.json` from Codex in that project
- **MCP supports both global and project-level** -- configured via TOML in `~/.codex/config.toml` (global) or `.codex/config.toml` (project, requires trust approval)
- MCP TOML format: `[mcp_servers.name]`; stdio uses `command`, `args`, `env` and `env_vars`, while HTTP uses `url`, `http_headers`, `env_http_headers` and `bearer_token_env_var`
- Codex has no `${VAR}` interpolation: it forwards variables by name. conforme writes a stdio `NAME=${NAME}` as `env_vars = ["NAME"]` (other `env` values are literal), `Authorization: Bearer ${VAR}` as `bearer_token_env_var = "VAR"`, a header that is exactly `${VAR}` as `env_http_headers.<Header> = "VAR"`, and other headers as `http_headers`; all of them read back to `${VAR}`. `env_vars` object entries with `source = "remote"` are Codex-only and kept by the merge; a local one (`{ name = "NAME" }`, `source = "local"`) is replaced by the plain name, or dropped when the variable left the source. On read, a name set in both `env` and `env_vars` keeps its literal `env` value, as in Codex, which applies `env` over the variables it forwards (`create_env_for_mcp_server`, https://github.com/openai/codex/blob/main/codex-rs/rmcp-client/src/utils.rs). A reference Codex cannot express (`NAME=${OTHER}`, a `${VAR}` mixed into other text) is written literally, and `sync`/`migrate` warn about that server
- `env` on an HTTP server is dropped, as in every JSON shape without `env` on remote servers
- A legacy SSE server (`type: "sse"` in another tool's file, or `<!-- transport: sse -->` in AGENTS.md) is written as streamable HTTP with a warning: Codex has only stdio and streamable HTTP servers (`codex-rs/config/src/mcp_types.rs:614-645`), so it connects only if the server also speaks streamable HTTP
- Disabled servers (`enabled = false`) are omitted when migrating from Codex
- Codex tuning keys are accepted on read and ignored (the merge keeps them): `enabled`, `required`, `startup_timeout_sec`, `startup_timeout_ms`, `tool_timeout_sec`, `enabled_tools`, `disabled_tools`, `default_tools_approval_mode`, `tools`, `scopes`, the `[oauth]` client table (`client_id`, `client_secret`, `callback_port`, …), `oauth_resource`, `startup_readiness`, `supports_parallel_tool_calls`, `tool_input_schema_max_bytes`, `omit_tools_from`, the legacy `name`, and `environment_id = "local"` (a server bound to another environment is a remote executor no other tool has, so `--from codex` still fails on it; the config reference and the source both call it `environment_id`, "Defaults to `local`", https://learn.chatgpt.com/docs/config-file/config-reference)
- Fields outside conforme's normalized transport model (for example `auth`, `cwd`, `http_headers_helper`, the new HTTP-only `http_headers_helper_env_vars` in Codex 0.174.0 ([source](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/config/src/mcp_types.rs#L417-L425)), or `env_vars` entries with `source = "remote"`) fail migration explicitly rather than silently losing behavior
- When a server switches from HTTP to stdio, the merge drops every key Codex rejects on a stdio server ("X is not supported for stdio"): `url`, `http_headers`, `env_http_headers`, `http_headers_helper` and `http_headers_helper_env_vars`, `bearer_token_env_var`, `bearer_token`, `auth`, `oauth`, `oauth_resource`. Switching to HTTP drops `command`, `args`, `env`, `cwd`, `env_vars`, and the legacy `bearer_token` Codex rejects on HTTP too (`throw_if_set("streamable_http", "bearer_token", ..)`, `codex-rs/config/src/mcp_types.rs`)
- Skills are always written with a `description`; the Codex skill parser rejects a skill without one, so an empty description falls back to the name. It caps only the name (64 characters), not the description (`codex-rs/skills/src/parser.rs`)
- Codex reads at most `project_doc_max_bytes` (32 KiB by default) of instruction files and truncates the rest ("project doc exceeds remaining budget; truncating", `codex-rs/core/src/agents_md.rs`; the default is `DEFAULT_PROJECT_DOC_MAX_BYTES: usize = 32 * 1024`, `codex-rs/config/src/config_toml.rs:75`); `sync` and `migrate` warn when `AGENTS.md` is larger
- Codex reads at most one file per directory: `AGENTS.override.md` when it exists, otherwise `AGENTS.md`. The override is a personal, local file, so conforme's `read()` deliberately uses the shared `AGENTS.md` as the source and never propagates the override; conforme writes neither file
- Skills are searched recursively, up to 6 levels below `.agents/skills/`; conforme reads nested skill folders too (written back flat). Skill names longer than 64 characters are rejected upstream; `sanitize_name` caps them
- The Codex source also scans `<project>/.codex/skills`, which its docs do not mention; conforme does not use it
- Project-level config at `.codex/config.toml`
- Custom agents are TOML files in project `.codex/agents/*.toml` (scanned recursively) and in `~/.codex/agents/`, which conforme never reads. Codex requires a non-empty `name` and the keys `description` and `developer_instructions` (`codex-rs/agent-roles/src/agent_role_config.rs:80-84`, `:125-128`, `:148-151`); it skips a file without them with a warning (`codex-rs/agent-roles/src/loader.rs:119-123`), and scans `.codex/agents/` for `.toml` files recursively (`codex-rs/agent-roles/src/discovery.rs:23-38`). The minimal file is `name = "reviewer"`, `description = "Review role"`, `developer_instructions = "Review carefully"` (`codex-rs/core/src/config/config_tests.rs:9006-9010`)
- Trust: "For security, Codex loads project `.codex/` layers only when you trust the project" (https://learn.chatgpt.com/docs/config-file/config-basic). An untrusted project's `.codex/config.toml` is "loaded but disabled" (`codex-rs/config/src/loader/mod.rs:132-134`), and agent roles come only from enabled layers (`codex-rs/agent-roles/src/loader.rs:75-78` over `layers_low_to_high()`, "enabled config layers", `codex-rs/config/src/state.rs:603-605`), so neither the synced MCP servers nor the synced agents load until the project is trusted. Skills are not gated: `.agents/skills` is found by walking up from the working directory with no trust check (`codex-rs/ext/skills/src/host_roots.rs:137-148`). Trust is `[projects."<dir>"] trust_level = "trusted"` in `~/.codex/config.toml` (`$CODEX_HOME`), looked up for the directory, the project root and the root of the main git repository, a worktree resolving to its main checkout (`decision_for_dir` in `loader/mod.rs`, `codex-rs/git-utils/src/trust.rs`). When the source has MCP servers or agents and none of those directories is trusted there, `sync` and `migrate` warn and name the table to add. Verified 2026-10-14 with 0.162.1: with an empty `CODEX_HOME`, `codex mcp list` in the fixture prints "No MCP servers configured yet", and with the trust passed inline it lists both servers. Codex has no tools allowlist (`codex-rs/core/src/agent/role.rs:36-48`), so conforme writes no `model`, `tools` or `nickname_candidates`
- Built-in names: `default`, `worker` and `explorer` are Codex's built-in agents (`codex-rs/core/src/agent/role.rs:348-385`). conforme never writes nor reads an agent with one of those names, and `sync` warns about it: a custom file of that name would override the built-in (`codex-rs/core/src/agent/role.rs:168-171`)
- Ownership: `sync` writes each agent as `.codex/agents/<name>.toml` with only `name`, `description` and `developer_instructions`. Orphan cleanup removes a top-level `.toml` only when all its keys are among those three and its name is not a built-in one (`is_conforme_codex_agent_file` and `is_codex_builtin_agent` in `src/skills.rs`); a hand-written file with another key, such as `model`, is never swept
- `developers.openai.com/codex/*` now 308-redirects to `learn.chatgpt.com/docs/*`

## Manual skill invocation

Manual skills preserve `disable-model-invocation: true` and Codex `agents/openai.yaml` with `policy.allow_implicit_invocation: false` through synchronization. In AGENTS.md, use `<!-- invocation: manual -->` in the skill section. OpenCode 2 reads `disable-model-invocation: true` like its own `metadata.opencode/autoinvoke: false` (https://opencode.ai/docs/skills/); conforme reads both and writes only `disable-model-invocation`.

- Source line numbers cited above are from earlier releases and shift between versions (`config_toml.rs:75` is `:77` at 0.166.0); search the file for the quoted text
- Re-checked 2026-11-09 with Codex CLI 0.167.0 (`codex mcp get --json`, `codex debug prompt-input`, project trusted inline, scratch `CODEX_HOME`): `env_vars = ["TOKEN"]`, `bearer_token_env_var = "API_TOKEN"`, the instructions and the automatic skill in the prompt, the manual skill absent from it
- Verified 2026-11-04 with Codex CLI 0.166.0 (`codex mcp get --json`, `codex debug prompt-input`, project trusted inline): `env_vars = ["TOKEN"]`, `bearer_token_env_var = "API_TOKEN"`, the synced skills listed and the manual one absent with its body, the synced agent role listed

## Live check

2026-12-07: Codex CLI 0.174.0 `mcp get --json` resolved the generated `env_vars` and `bearer_token_env_var`; `debug prompt-input` listed the automatic skill but not the manual skill or its body. `plugin marketplace add` and `plugin add` accepted a scratch repository bundle. No model calls.
