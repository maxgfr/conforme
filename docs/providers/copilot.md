# GitHub Copilot

> GitHub's AI coding assistant. Source: `--from copilot`

**Last verified online:** 2026-12-13, against Copilot CLI 1.0.125 and VS Code 1.150.0 (https://github.com/github/copilot-cli/blob/main/changelog.md, https://code.visualstudio.com/updates)

## Official docs

- Custom instructions: https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/add-custom-instructions/add-repository-instructions
- Custom agents config: https://docs.github.com/en/copilot/reference/custom-agents-configuration
- CLI skills: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills
- Cloud agent skills: https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/customize-cloud-agent/add-skills
- MCP tutorial: https://docs.github.com/en/copilot/tutorials/enhance-agent-mode-with-mcp
- MCP config (VS Code): https://code.visualstudio.com/docs/agents/reference/mcp-configuration
- Custom instructions (VS Code): https://code.visualstudio.com/docs/agent-customization/custom-instructions
- Custom agents (VS Code): https://code.visualstudio.com/docs/agent-customization/custom-agents
- Agent skills (VS Code): https://code.visualstudio.com/docs/agent-customization/agent-skills
- Agent skills reference (VS Code): https://code.visualstudio.com/docs/agents/reference/agent-skills-reference
- Agent plugin authoring reference (VS Code): https://code.visualstudio.com/docs/agents/reference/agent-plugin-reference
- Legacy Local hooks reference (VS Code): https://code.visualstudio.com/docs/agents/reference/hooks-reference
- MCP servers (VS Code): https://code.visualstudio.com/docs/agent-customization/mcp-servers
- CLI custom instructions: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-custom-instructions
- MCP servers (Copilot CLI): https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers
- CLI changelog: https://github.com/github/copilot-cli/blob/main/changelog.md
- Hooks config: https://docs.github.com/en/copilot/reference/hooks-reference
- CLI hooks: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/use-hooks
- CLI overview: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/overview
- About Copilot: https://docs.github.com/en/copilot/get-started/about-github-copilot
- Custom instructions support (which surface reads which file): https://docs.github.com/en/copilot/reference/custom-instructions-support
- Customization cheat sheet (paths for instructions, agents, skills, MCP): https://docs.github.com/en/copilot/reference/customization-cheat-sheet
- Copilot CLI command reference (`instruction list`, `mcp list`, `skill list`): https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference
- Copilot CLI config directory (`~/.copilot`, precedence, `disabledSkills`): https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference
- Copilot CLI custom agents (paths, `dir--name` ids): https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/create-custom-agents-for-cli
- Configure Copilot CLI (trusted folders, `COPILOT_HOME`): https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/configure-copilot-cli
- VS Code AI settings (`chat.useAgentsMdFile`, `chat.useClaudeMdFile`, discovery): https://code.visualstudio.com/docs/agents/reference/ai-settings
- VS Code: migrate customizations (`.vscode/mcp.json` to `.mcp.json`): https://code.visualstudio.com/docs/agent-customization/migrate-customizations
- VS Code: custom agent file reference (keys per harness): https://code.visualstudio.com/docs/agents/reference/custom-agent-file-reference
- VS Code: custom instructions reference (files per harness): https://code.visualstudio.com/docs/agents/reference/custom-instructions-reference
- VS Code: agent harnesses (Copilot, the default, and Local): https://code.visualstudio.com/docs/agents/run/agent-harnesses
- VS Code trust and safety (MCP servers follow Workspace Trust): https://code.visualstudio.com/docs/agents/concepts/trust-and-safety
- VS Code troubleshooting (Chat Diagnostics lists loaded instruction files): https://code.visualstudio.com/docs/agents/agent-troubleshooting/troubleshooting

## Config files

| Feature | Path | Format |
|---------|------|--------|
| Instructions (global) | `.github/copilot-instructions.md` | Plain markdown (always applied) |
| Instructions (per-file) | `.github/instructions/**/<name>.instructions.md` | YAML frontmatter: `applyTo` (glob) |
| Skills | `.github/skills/<name>/SKILL.md` | YAML frontmatter: `name`, `description` (required), `license`, `allowed-tools` (written comma-separated: "string or string[] … Comma-separated list or YAML array of tools", https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference, read back space- or comma-separated or as a YAML list) |
| Prompts | `.github/prompts/<name>.prompt.md` | YAML frontmatter: `description`, `tools`, `agent` (VS Code prompt files — **not** skills) |
| Agents | `.github/agents/<name>.agent.md` | YAML frontmatter: `name`, `description`, `model`, `tools` |
| MCP (VS Code) | Workspace-root `.mcp.json` (native Copilot); `.vscode/mcp.json` (legacy editor-managed; written by conforme) | Native: `{ "mcpServers": { ... } }`; legacy JSONC: `{ "servers": { ... }, "inputs": [...] }` |
| MCP (Copilot CLI) | `.mcp.json`, otherwise `.github/mcp.json` | JSON: `{ "mcpServers": { ... } }` — the CLI has not read `.vscode/mcp.json` since 1.0.22 |

## Activation modes

| Mode | Implementation |
|------|---------------|
| Always | Content in `.github/copilot-instructions.md` (main file) |
| GlobMatch | `.github/instructions/<name>.instructions.md` with `applyTo: "**/*.ts"` |
| AgentDecision | Content in main file (VS Code alone loads a `description`-only file on demand) |
| Manual | Content in main file (VS Code alone lets a file with neither field be attached by hand) |

## conforme adapter

- File: `src/adapters/copilot.rs`
- ID: `copilot`
- Capabilities: activation_modes, skills, agents, MCP
- Always/AgentDecision/Manual rules -> inlined in `copilot-instructions.md`
- GlobMatch rules -> separate `.instructions.md` files
- Skills -> `.github/skills/<name>/SKILL.md`
- Agents -> `.github/agents/<name>.agent.md`; in `tools`, Gemini CLI and Kiro tool IDs become Claude Code's names (aliases Copilot takes, case-insensitively) and MCP tools `server/tool`, since "All unrecognized tool names are ignored" (https://docs.github.com/en/copilot/reference/custom-agents-configuration, 2026-12-22)
- Detection: `.github/copilot-instructions.md`, a `.github/instructions/`, `.github/agents/` or `.github/skills/` directory, or `.github/mcp.json` / `.vscode/mcp.json` (a root `.mcp.json` alone is ambiguous with Claude Code)
- `read()` round-trips instructions/rules plus skills (`.github/skills/*/SKILL.md`), subagents (`.github/agents/**/*.agent.md`), and MCP: workspace-root `.mcp.json` takes precedence over both `.github/mcp.json` and same-name legacy VS Code entries. Without the root file, read `.vscode/mcp.json`, then entries unique to `.github/mcp.json`. A native root file is a source file shared with Claude Code and is never overwritten by a target when Copilot is the source.
- `${VAR:-default}` loses its default in `${env:VAR}`: `sync` warns
- `.github/mcp.json` (Copilot CLI): `env` "Supports `$VAR`, `${VAR}`, and `${VAR:-default}` expansion" (Copilot CLI command reference, https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference); conforme writes it in the Claude Code shape, which keeps the default
- Both MCP files are merged, so per-server keys conforme does not own survive a sync (neither shape owns them, `ServerShape::owned_keys` in `src/mcp.rs`), among them Copilot CLI's `workspaceIndependent` (1.0.122: "Set `workspaceIndependent: true` in your MCP config to make tools from eligible local MCP servers available faster across workspaces.") and `oauthScopes` (1.0.124: "Set `oauthScopes` for remote MCP servers without specifying an `oauthClientId`.", https://github.com/github/copilot-cli/blob/main/changelog.md)
- VS Code has no per-server disable key: "Disabled state is not stored in `.mcp.json` or `mcp-config.json`" (https://code.visualstudio.com/docs/agent-customization/migrate-customizations)
- A custom agent named like one of Copilot CLI's built-in agents (`code-review`, `explore`, `general-purpose`, `research`, `rubber-duck`, `security-review`, `task`, https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference) is "no longer offered to the model as a second agent type, since delegating to that name always runs the built-in agent" (changelog 1.0.107). `sync` warns and still writes the file, which VS Code can use
- Re-checked 2026-11-09 with Copilot CLI 1.0.107 (`copilot mcp list`, `copilot skill list`, `copilot instruction list`, `COPILOT_HOME` trusting the fixture, Claude's `.mcp.json` removed): both servers of `.github/mcp.json`, the project skills, and the generated instructions
- Verified 2026-10-14 with Copilot CLI 1.0.97 (`copilot mcp list`, `copilot skill list`, `copilot instruction list` with a scratch `HOME` trusting the fixture, Claude's `.mcp.json` removed): both servers of `.github/mcp.json`, the three project skills, `.github/copilot-instructions.md` plus the generated `AGENTS.md` and `GEMINI.md`, and the glob rule as a working-directory instruction

## Notes

- Plugins (checked 2026-11-12): Copilot CLI installs a plugin a repository enables (`.github/copilot/settings.json` `enabledPlugins`, with its marketplace in `extraKnownMarketplaces`, sources `directory` / `git` / `github`), and reads both keys from `.claude/settings.json` too (https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference). The fields of a `directory` source are not documented there, so conforme writes no Copilot bundle nor marketplace: a plugin reaches Copilot as its own skills, agents and MCP servers (`plugins::flatten`)
- Marketplace plugins: conforme reads and merges `enabledPlugins` and `extraKnownMarketplaces` of `.github/copilot/settings.json`, in Claude Code's keys and shape, which the CLI also reads from `.claude/settings.json` ("the shared cross-tool subset of repository settings"). "A plugin enabled only through a repository's `enabledPlugins` is scoped to that repository: it auto-installs and activates in the declaring repository" (https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference). CLI 1.0.121 also supports installing plugins from HTTPS ZIP archives with optional SHA-256 verification (https://github.com/github/copilot-cli/releases/tag/v1.0.121); conforme does not install plugins.
- Project hooks (`hooks = true`): the `hooks` key of `.github/copilot/settings.json`, "keyed by event name. Uses the same schema as `.github/hooks/*.json` files" (https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference): one flat entry per hook, `{"type": "command", "command", "matcher", "timeoutSec"}`, never Claude Code's matcher groups, since there "any item-level validation error rejects the whole `hooks` field" (https://docs.github.com/en/copilot/reference/hooks-reference). The event keeps its Claude Code name, which selects "Claude matcher semantics" and Claude Code's tool names; `PreToolUse`, `PostToolUse`, `UserPromptSubmit`, `Stop` and `SessionStart` (the names `copilot help config` lists for Claude tool-name matching, still only these five in CLI 1.0.119) and `SessionEnd`, `SubagentStop`, `PreCompact` and `PermissionRequest`, whose PascalCase forms the hooks reference documents ("VS Code compatible format"; `PreCompact`'s matcher filters the trigger, "manual" or "auto"; "Hooks configured with the PascalCase event name `PermissionRequest` use the same Claude matcher semantics as `PreToolUse`", https://docs.github.com/en/copilot/reference/hooks-reference), are written; any other is left out with a warning, `PostToolUseFailure` included (the reference's matcher filtering table does not list it, so a Claude matcher there would be ignored) and `SubagentStart` (no PascalCase form documented). Read back: flat entries under either name (`preToolUse`, `agentStop`, …, `bash` or `command`, `timeoutSec` or `timeout`) and the matcher groups earlier conforme versions wrote. Nothing is written there when Claude Code is the source, since Copilot CLI reads `.claude/settings.json` hooks itself ("the shared cross-tool subset of repository settings (such as … `hooks`)"). Copilot's cloud agent "does not load `settings.json`": it runs only `.github/hooks/*.json`, which conforme does not write
- MCP for Copilot CLI: verified 2026-12-07 with 1.0.121 (`copilot mcp list` in an isolated trusted repository): where workspace-root `.mcp.json` and `.github/mcp.json` each held a unique server and a server of the same name, only the two servers from the root file were listed. Therefore conforme uses `.github/mcp.json` only in the absence of `.mcp.json`, not as a union (see https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers).
- Repository toggles: `.github/copilot/settings.json` also takes `disabledMcpServers` and `disabledSkills` ("Union—repository can add entries", cli-config-dir-reference); conforme neither reads nor writes them, so a server or skill switched off there stays off
- Copilot CLI also reads `.claude/commands/` and `.claude/CLAUDE.md` (`copilot help config`, 1.0.109): with Claude Code synced too, a command conforme writes as a Copilot skill can be listed twice
- MCP uses `"servers"` key (NOT `"mcpServers"`) -- unique among all tools
- MCP: `env` on stdio servers and `headers` on HTTP ones (VS Code's remote fields are `type`, `url`, `headers`, `oauth`), which is what conforme writes. Environment references are written `${env:VAR}` (VS Code's predefined-variable syntax) and read back as `${VAR}`; `${input:…}` references are kept as they are
- MCP: a legacy SSE server is written as `type: "sse"` with `url` and `headers` in both `.vscode/mcp.json` and `.github/mcp.json`, and read back as SSE (VS Code `"type": "sse"`, https://code.visualstudio.com/docs/agents/reference/mcp-configuration)
- Agent-decision and manual rules are inlined into `copilot-instructions.md` (deliberate): VS Code can load a `description`-only instructions file on demand, but GitHub.com and Copilot CLI only apply files with `applyTo`. On read, a hand-written file with a `description` and no `applyTo` becomes an agent-decision rule, and one with neither a manual rule
- `applyTo` is written comma-separated without spaces (the documented form), with brace groups expanded, and read back brace-aware
- Agent `model` is a string or an array ("An array specifies models in preference order, using the first available model"). VS Code's default Copilot harness takes "runtime model IDs, including exact provider-qualified IDs for BYOK models", the Local harness "qualified model display names" such as `<model name> (copilot)` (https://code.visualstudio.com/docs/agents/reference/custom-agent-file-reference); VS Code ignores an unknown value ("Unknown model '{0}' will be ignored", `promptValidator.ts`), so the subagent keeps the parent model. Copilot CLI documents a local BYOK ID in the `provider/model` form (https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/create-custom-agents-for-cli); whether another host's ID resolves in the destination remains unconfirmed. conforme leaves out another host's alias (`sonnet`, `opus`, `haiku`, `fable`, `pro`, `flash`, `flash-lite`), any `provider/model` id and `inherit`, and copies other values as they are
- VS Code 1.140 (2026-09-30) introduced the portable workspace `.mcp.json` (`mcpServers`), which the native Copilot harness reads directly. The editor can forward eligible definitions from legacy `.vscode/mcp.json`, but ones using `${input:...}` or `${command:...}` are ineligible; those values may be preserved literally by conforme, not translated into portable authentication. VS Code now recommends the native file for new setups (https://code.visualstudio.com/docs/agents/reference/mcp-configuration). conforme retains its existing output paths until the move can be coordinated with the Claude Code target, which writes `.mcp.json`. If a root file exists and differs from the source, `sync` warns that the CLI will read it instead of `.github/mcp.json`; include Claude Code among the targets to update the root file where it is not the source.
- `.vscode/mcp.json` also holds VS Code's `inputs` (prompted secrets referenced as `${input:…}`) and `sandbox` settings, and VS Code parses it as JSONC. conforme **merges** only the `servers` key: comments, `inputs`, `sandbox`, and per-server keys it never emits (`envFile`, …) survive, a file it cannot parse is left untouched (sync fails), and `remove copilot` / `migrate --source copilot` keep the file
- Copilot CLI reads MCP servers from `.mcp.json` or, if absent, `.github/mcp.json` (`mcpServers` key), never `.vscode/mcp.json` (checked live with `copilot mcp list`, Copilot CLI 1.0.94: with only `.vscode/mcp.json` it reports no server). conforme therefore also merges the servers into `.github/mcp.json` in the Claude Code shape (`type: stdio/http`, `${VAR}`). When a Copilot source with only `.github/mcp.json` is synced into Claude Code, the newly created root file becomes the CLI's active file on the next run; edit that root file rather than the now-shadowed `.github/mcp.json`. The legacy VS Code file still contributes servers whose names do not occur in the native root file.
- Copilot CLI also looks for `.mcp.json` between its working directory and the Git root, with nearby definitions winning (https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers). conforme inspects only the project root and does not flatten per-subdirectory MCP settings into root-wide definitions.
- Bare format: project files "can use either the `mcpServers` top-level object … or the bare top-level format where each key is an MCP server name" (same page). `read()` takes either format in both native MCP files. Once `mcpServers` is in the file, Copilot CLI reads only that: checked live with 1.0.97, a bare `playwright` entry left beside `mcpServers` is not listed by `copilot mcp list`. So `sync` moves the bare entries under `mcpServers` (keeping their own keys, such as `tools` or `deferTools`, and the file's comments) instead of adding `mcpServers` beside them; a bare server the source does not define is dropped, as one under `mcpServers` would be
- The Copilot cloud agent (and Copilot code review) reads no MCP file from the repository: its servers are entered as JSON in the repository settings on GitHub.com, with secrets named `COPILOT_MCP_*` (https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/configure-mcp-servers). conforme cannot write that configuration
- VS Code plans to remove its deprecated Local harness in February 2027. Its native workspace-root `.mcp.json` is read regardless of the experimental guided-setup flag `chat.mcp.workspaceRootConfig.enabled`; the flag affects the guided setup, not the runtime (https://code.visualstudio.com/docs/agents/reference/mcp-configuration). Existing editor-managed `.vscode/mcp.json` remains supported by forwarding eligible entries to the Copilot harness. Moving all of conforme’s output to the native root file is a known interoperability gap, since Claude Code also writes there.
- `.github/instructions/` may be organised in sub-directories; conforme reads nested `*.instructions.md` too (written back flat)
- Skills and agents are always written with a `description` (required upstream), falling back to the name
- Since CLI 1.0.89 (2026-09-28) Copilot CLI also reads `.claude/rules/`; since 1.0.86 agents accept `include-custom-instructions`, which conforme does not generate
- **Skills moved to `.github/skills/`**: GitHub documents Copilot skills as `SKILL.md` folders under `.github/skills/` (also `.claude/skills/` and `.agents/skills/`), for both Copilot CLI and the cloud agent. CLI search order is `.github/skills/`, `.agents/skills/`, then `.claude/skills/` (https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference); conforme reads only its native `.github/skills/` root (known gap when the source uses the shared locations). Prompt files are a distinct, user-authored VS Code feature, so conforme writes `.github/skills/` only and never reads, writes, or cleans `.github/prompts/`. Anything you keep there is left untouched by orphan cleanup
- Prompts have optional `agent` field (values: `ask`, `edit`, `agent`, `plan`, or custom agent name)
- Additional optional fields on instructions: `name`, `description`, `excludeAgent`
- Additional optional fields on agents: `target` (`vscode` / `github-copilot`, both when unset), `agents`, `argument-hint`, `handoffs`, `hooks`, `mcp-servers`, `metadata`, `user-invocable`, `disable-model-invocation`, `reasoning-effort` (VS Code 1.141 accepts it too, `promptFileAttributes.ts`) and the CLI's `model-policy`; conforme does not generate them
- VS Code 1.141 skills accept `name`, `description`, `argument-hint`, `user-invocable`, `disable-model-invocation`, `license`, `compatibility`, `metadata` and `context` (https://github.com/microsoft/vscode/blob/release/1.141/src/vs/workbench/contrib/chat/common/promptSyntax/languageProviders/promptFileAttributes.ts). `allowed-tools` is not among them: VS Code marks it with a Hint ("Attribute '{0}' is not supported by VS Code skills", `promptValidator.ts`) and ignores it, while Copilot CLI uses it, so conforme keeps writing it (deliberate). VS Code honours `disable-model-invocation`, so a manual skill conforme writes stays manual there
- Copilot also loads `.claude/agents/` (VS Code custom agents page, Copilot CLI 1.0.62): with the Claude Code target synced too, an agent can be listed twice
- `handoffs` is not supported on the Copilot cloud agent on GitHub.com (CLI only)
- Agent files are accepted as `<name>.agent.md` **or** plain `<name>.md`; the filename minus extension is what deduplicates an agent across config levels. conforme writes the `.agent.md` form, and an agent file without a `name` reads back as `<name>` (the whole `.agent.md` suffix is stripped). Hand-written plain `.md` agents in `.github/agents/` are never deleted by orphan cleanup
- Nested agents: "If the file is in a subdirectory of `agents`, the subdirectory name is included in the ID" (https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/create-custom-agents-for-cli, CLI 1.0.97 "Discover all custom agents even when repositories define more than 100 or nest agent files deeply"). `read()` takes agents in sub-directories too; Copilot names `security/auditor.agent.md` `security--auditor` (its example: `security--security-auditor`), conforme by its `name` or file (`auditor`), so a nested agent is renamed on a round trip (known gap, as in OpenCode). Orphan cleanup stays top-level, so nested files are never swept
- `infer` is a retired agent field, superseded by `disable-model-invocation`; conforme emits neither
- Agent prompt bodies are capped at 30,000 characters upstream
- Copilot CLI project hooks are synced when explicitly enabled; the cloud agent's separate `.github/hooks/*.json` files are not written by conforme
- Copilot also loads `AGENTS.md`, `CLAUDE.md` and `GEMINI.md` (cloud agent and CLI: https://docs.github.com/en/copilot/reference/custom-instructions-support) and `.claude/rules/` (CLI 1.0.89; seen with `copilot instruction list`, Copilot CLI 1.0.105). In VS Code, the default Copilot harness reads "`.github/copilot-instructions.md` or `AGENTS.md`" and "`.github/instructions/**/*.instructions.md` or nested `AGENTS.md` files"; `CLAUDE.md` and `.claude/rules` are read by the Local harness only (https://code.visualstudio.com/docs/agents/reference/custom-instructions-reference). In either case, in a project that keeps those files (or syncs Claude Code / Gemini CLI too) the instructions can reach the model more than once

## Live check

2026-12-13: Copilot CLI 1.0.125, root `.mcp.json` removed: `mcp list` showed `local-tool (local)` and `remote-api (http)` as workspace servers; `skill list` the four project skills; `instruction list` `.github/copilot-instructions.md`, `AGENTS.md`, `GEMINI.md`, `.github/instructions/typescript.instructions.md` and `.claude/rules/typescript.md`.

2026-12-07: Copilot CLI 1.0.121 `skill list`, `instruction list`, and `mcp list` accepted the synced scratch project. With `.mcp.json` and `.github/mcp.json` each holding a unique server, only the native root entries were listed; no model call.
