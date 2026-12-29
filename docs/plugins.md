# Plugins

A plugin is a named, versioned package of rules, skills, subagents, MCP
servers (and, depending on the tool, commands and hooks) that a tool loads
together. conforme models one as `NormalizedPlugin` (`src/config.rs`), reads it
from AGENTS.md (`## Plugin:` sections, see the README) or from a tool's own
bundles, and writes it to every tool.

Last verified online: 2026-12-29 (Claude Code 2.1.358, Mistral Vibe 3.2.9,
Antigravity CLI 1.6.5, Codex 0.180.0 and GitHub Copilot CLI 1.0.129).

## Bundles: Claude Code, Mistral Vibe, Antigravity CLI

These three tools load a plugin bundle committed in the project. conforme
reads theirs and writes one per plugin in each (`plugins::PluginShape`,
`generate_plugins`, `read_plugins`):

| | Claude Code | Mistral Vibe | Antigravity CLI |
|---|---|---|---|
| Bundle folder | `.claude/skills/<plugin>/` | `.vibe/plugins/<plugin>/` | `.agents/plugins/<plugin>/` |
| Manifest | `.claude-plugin/plugin.json` (`author` an object) | `plugin.json`, Agent Plugins 1.0 `$schema`, no other top-level field | `plugin.json` with its own `$schema` (`.antigravity-plugin/` and `.gemini-plugin/` read too; a portable Agent Plugins `$schema` is read through `mcp.json` and the portable `hooks.json`) |
| Skills | `skills/<name>/SKILL.md`, and `commands/*.md` read as skills; the manifest's `skills` and `commands` read | `skills/<name>/SKILL.md` | `skills/<name>/SKILL.md`; the manifest's `skills` list read |
| Agents | `agents/<name>.md`; the manifest's `agents` read in their place | `ai.mistral.vibe/agents/<name>.toml` (`schema_version = 1`; the manifest gets the `ai.mistral.vibe` block; a description over 300 characters is cut, warned) | `agents/<name>.md`, and `agents/<name>/agent.md` read |
| Rules and instructions | none: they become the tool's own rules | none: they become the tool's own rules | `rules/<name>.md`, instructions in `rules/AGENTS.md` |
| MCP servers | `.mcp.json`, and the manifest's `mcpServers` read | `mcp.json` (`$schema`, `stdio` / `streamable-http`; SSE written as streamable HTTP, warned) | `mcp_config.json` |
| Off switch | manifest `defaultEnabled: false`; the project's `enabledPlugins["<plugin>@skills-dir"]` read over it | `disabled_plugins` in `.vibe/config.toml` (Vibe 3.1.2 and later; an older one loads it, warned); `enabled_plugins`, and `defaultEnabled: false` in the manifest's `ai.mistral.vibe` extension, read | manifest `disabled: true` |
| Sources | [loading](https://code.claude.com/docs/en/plugins/loading.md), [reference](https://code.claude.com/docs/en/plugins/manifest-reference) | [plugins](https://docs.mistral.ai/vibe/code/cli/plugins), [`_enablement.py`](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/plugins/_enablement.py) | [build plugins](https://antigravity.google/docs/build-plugins/), [schema](https://antigravity.google/schemas/v1/plugin.json) |

The bundle's other text files (scripts, a README) are carried as they are;
files that are not UTF-8 text are not.

### Hooks in bundles

A bundle's hooks (`NormalizedHook`: event and matcher in Claude Code's
vocabulary, `if`, command, timeout) are translated into each bundle format
(`src/hooks.rs`):

| | Claude Code | Mistral Vibe | Antigravity CLI | Codex |
|---|---|---|---|---|
| File | `hooks/hooks.json`, `{"hooks": {Event: [{matcher, hooks: [{type: "command", command, if, timeout}]}]}}`, and the manifest's `hooks` read ([components](https://code.claude.com/docs/en/plugins/components.md)) | `ai.mistral.vibe/hooks.toml`, `[[hooks]]` `name`, `type`, `match`, `command`, `timeout` (the manifest gets the `ai.mistral.vibe` block) | `hooks.json`, `{"conforme": {"PreToolUse": [{matcher, hooks: [...]}], "SessionStart": [{type, command, timeout}]}}` ([hooks](https://antigravity.google/docs/hooks/)) | `hooks/hooks.json`, Claude Code's shape, declared by the manifest's `"extensions": {"com.openai": {"hooks": "./hooks/hooks.json"}}` (Codex 0.175.0, [release](https://github.com/openai/codex/releases/tag/rust-v0.175.0)) |
| Events | all | `PreToolUse` → `pre_tool`, `PostToolUse` → `post_tool`, `UserPromptSubmit` → `pre_agent` and `Stop` → `post_agent` (both with `match = "main"`, since they run for subagents too), `SubagentStop` with one agent as its matcher → `post_agent` with that `match` ([hooks](https://docs.mistral.ai/vibe/code/cli/hooks)), `SessionStart` → `session_start`, `SessionEnd` → `session_end` (`HookType`, `vibe/core/hooks/models.py`, Vibe 3.2.0); a session hook with a matcher is left out (Vibe matches its own sources and reasons: `startup`, `resume`, `clear`, `fork`; `exit`, `clear`, `other`) | `PreToolUse`, `PostToolUse`, `SessionStart`, `Stop` | those of `HookEventsToml` (`CODEX_EVENTS`), as for project hooks |
| Matcher | as written | each tool name in Vibe's (`Bash` → `re:^(bash\|process_start)$`, background commands included, `Edit\|Write` → `re:^(edit\|write_file)$`) | each tool name in Antigravity's, as `agy plugin validate` names them (`Bash` → `run_command`, `Read` → `read_file`, …; the retired `view_file`, `write_to_file`, `replace_file_content` read back only; `Grep`, `Glob` and `LS` warned: only custom agents that list them have those tools) | as written, a comma-separated list as `a\|b` |
| Plugin root | `${CLAUDE_PLUGIN_ROOT}` | `${PLUGIN_ROOT}` (set for plugin hooks) | `${PLUGIN_ROOT}` (set in hook environments since 1.5.3) | `${PLUGIN_ROOT}` (Codex sets it, and `CLAUDE_PLUGIN_ROOT` "For OOTB compat", `codex-rs/hooks/src/engine/discovery.rs`) |
| Plugin root in MCP servers | `${CLAUDE_PLUGIN_ROOT}` | `${PLUGIN_ROOT}` in `args` and `env`, a command in the plugin root as `./<path>` (`_native.py`) | `${PLUGIN_ROOT}` in `args` and `env`, a command as `./<path>` (`agy plugin validate --strict` refuses `${CLAUDE_PLUGIN_ROOT}` and warns that `${PLUGIN_ROOT}` is not expanded in `command`) | `${PLUGIN_ROOT}` in `args` and `env`, a command as `./<path>` |

A hook on an event the format lacks, or whose matcher names a tool it has no
equivalent for (`TodoWrite`, an `mcp__…` pattern; `Grep`, `Glob` or `Task` in Vibe), is left out with a warning.
So is a hook with an `if` outside Claude Code, the only one to have that filter:
without it the hook would run on more than it was written for. A command that
has `args` in Claude Code is one quoted shell command elsewhere, and
`${CLAUDE_PROJECT_DIR}`, which the others do not set, is written
`$(git rev-parse --show-toplevel)`. A hook without a timeout keeps Claude Code's
default in Vibe (600 seconds, 30 for `UserPromptSubmit`), whose own is 60.
A hook script receives each tool's own JSON on stdin and blocks its own way
(Vibe: printing a `deny` decision, a non-zero exit being a warning unless
`strict`; Antigravity: printing a `decision`), so Vibe and Antigravity warn
that a translated guard must handle their payload. Matchers are read the way
Claude Code reads them: "`Edit|Write` and `Edit, Write` each match either
tool" (https://code.claude.com/docs/en/hooks). Antigravity runs a plugin's
hook in the plugin root and asks for "relative paths (such as `node
./scripts/policy.mjs`) rather than `${PLUGIN_ROOT}`"
(https://antigravity.google/docs/build-plugins/), so `${PLUGIN_ROOT}/` is
written `./` there and read back as `${PLUGIN_ROOT}/`. Codex loads a
plugin's hooks since 0.175.0 ("Agent Plugins can now declare hooks in
`plugin.json` using the existing hook approval flow"), only those a root
`plugin.json` declares in its own `com.openai` extension ("A root manifest
must opt in to hooks through its own OpenAI extension",
`codex-rs/plugin-materialization/src/agent_plugin_manifest.rs`, rust-v0.180.0); a
declared path, list of paths or inline object is read back, and a legacy
`.codex-plugin/plugin.json` bundle's `hooks/hooks.json` and `.mcp.json`. No tool without
bundles holds them: `sync` names the hooks they do not get. The translated hooks pass `agy plugin validate --strict` and load
in Vibe 3.1.2's resolver.

Each bundle conforme writes holds a `.conforme-plugin` marker, so it is kept in
step with the source and deleted once its plugin leaves it. A bundle folder
without the marker was written by hand: conforme never writes over it nor
deletes it, and warns that the plugin of that name is not written there. In
`.agents/plugins/` only bundle folders are conforme's: Codex's repository
marketplace (`marketplace.json`) beside them is left alone, and
`gitignore install` ignores `.agents/plugins/*/`, not the whole folder.

In Claude Code a skill and a plugin of the same name would share one folder:
the plugin is then not written there (warned). A folder holding both a root
`SKILL.md` and a manifest, which Claude Code loads as a skill and as a plugin,
is read as both, and the skill elsewhere carries none of the plugin's files.

`migrate` writes a plugin to an output that holds bundles (Vibe, Antigravity,
Codex) as a bundle, as `sync` does, and to any other output as plain items;
it never deletes a source bundle: its hooks, scripts and the items that need
its folder have nowhere else to go.

The generated bundles were checked with `claude plugin validate --strict`,
`agy plugin validate --strict` and Vibe 3.1.0's own plugin resolver.

## Codex: a repository marketplace

Codex loads no bundle folder by itself, but discovers a marketplace at the
repository root (`.agents/plugins/marketplace.json`, also
`.claude-plugin/marketplace.json` and `.cursor-plugin/marketplace.json`:
`MARKETPLACE_MANIFEST_RELATIVE_PATHS` in
[`codex-rs/core-plugins/src/marketplace.rs`](https://github.com/openai/codex/blob/main/codex-rs/core-plugins/src/marketplace.rs))
and installs the plugins of it that the trusted project's `.codex/config.toml`
enables ([plugins](https://developers.openai.com/plugins/build/plugins)). A
session looks it up from its working directory; `codex plugin list` passes no
project root, so it does not show it. conforme writes, per plugin:

- the bundle in `.codex/plugins/<plugin>/` (`plugins::CODEX_PLUGINS`): an Agent
  Plugins 1.0 `plugin.json`, `skills/` and an Agent Plugins `mcp.json` (`$schema`,
  `type` per server; Codex has no SSE, so an SSE server is streamable HTTP;
  `${PLUGIN_ROOT}` / `${PLUGIN_DATA}` in `args` and `env`, a command in the
  plugin root as `./<path>`: Codex expands only those placeholders and takes
  "a bare executable name or a contained `./` path" as a command,
  `codex-rs/codex-mcp/src/agent_plugin_config.rs`, main on 2026-12-02),
  and the plugin's hooks in `hooks/hooks.json`, declared by the manifest's
  `com.openai` extension (see Hooks in bundles above).
  Codex gives `.codex/plugins/` no other meaning (its cache is
  `$CODEX_HOME/plugins/cache/`). A Codex plugin holds no subagents nor rules,
  so Codex gets those as its own agents and through AGENTS.md;
- an entry in `.agents/plugins/marketplace.json`: `name`, `source`
  `{"source": "local", "path": "./.codex/plugins/<plugin>"}` (resolved from the
  repository root, `./` required), `policy` `AVAILABLE` / `ON_INSTALL` and a
  `category`, the entries sorted by name. The file is merged: the user's own
  entries, its `name` and `interface` are kept (a new file is named
  `conforme`), and an entry the user gave the plugin's name wins;
- `[plugins."<plugin>@<marketplace>"] enabled = true` (`false` for a disabled
  plugin) in `.codex/config.toml`, merged like its MCP servers. Codex reads it
  only in a trusted project, which `sync` warns about.

Only entries pointing at a bundle of `.codex/plugins/` that conforme wrote (or
that is gone) are conforme's, and only the tables of plugins it listed: when a
plugin leaves the source, its bundle, entry and table go, nothing else. A
source with no plugin leaves both files untouched. The output was checked with
Codex CLI 0.167.2: `codex plugin marketplace add <project>` lists the plugin
and `codex plugin add` installs it.

GitHub Copilot can also install plugins from a marketplace a repository
declares (`.github/copilot/settings.json` `extraKnownMarketplaces` +
`enabledPlugins`), but the fields of a `directory` marketplace source are not
documented ([config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)),
so conforme does not write one: Copilot gets a plugin's content as its own
skills, agents and MCP servers, which it loads today.

## Project hooks

The project's own hooks (not a bundle's) are synced only with `hooks = true` in
`.conformerc.toml`: a hook script receives each tool's own JSON on stdin and
blocks an action its own way, so a guard written for one tool may let an
action through in another. Without it, `sync` names the hooks it leaves
where they are. In AGENTS.md a hook is a section:

````markdown
## Hook: guard
<!-- event: PreToolUse -->
<!-- matcher: Bash -->
<!-- if: Bash(git push *) -->
<!-- timeout: 10 -->

```sh
./scripts/guard.sh
```
````

(`<!-- plugin: <name> -->` puts it in a plugin's bundle instead.) The event
and the matcher use Claude Code's names. `if` is optional and Claude Code's
alone: a hook that has one is left out of the other tools, with a warning.

| Tool | Where | Owned by conforme |
|---|---|---|
| Claude Code | `.claude/settings.json` `hooks` ([hooks](https://code.claude.com/docs/en/hooks)) | the `hooks` key, as the source has it; every other key stays |
| GitHub Copilot | `.github/copilot/settings.json` `hooks`, "keyed by event name. Uses the same schema as `.github/hooks/*.json` files" ([config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)): one flat entry per hook (`type`, `command`, `matcher`, `timeoutSec`) under the Claude Code event name, which selects Claude Code's tool names in matchers ([hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference)) | the `hooks` key; only `PreToolUse`, `PostToolUse`, `UserPromptSubmit`, `Stop`, `SessionStart`, `SessionEnd`, `SubagentStop`, `PreCompact` and `PermissionRequest`, the Claude Code names Copilot documents (`COPILOT_EVENTS`), since "any item-level validation error rejects the whole `hooks` field"; nothing is written there when Claude Code is the source, since Copilot CLI reads `.claude/settings.json` hooks itself. Copilot's cloud agent reads only `.github/hooks/*.json` |
| Codex | `.codex/hooks.json`, Claude Code's shape ([hooks](https://learn.chatgpt.com/docs/hooks)) | the `hooks` key; Codex runs a project hook once it is trusted and approved (`/hooks`); a hook on an event Codex lacks (`Notification`, `PostToolUseFailure`, `PermissionDenied`: `HookEventsToml` in `codex-rs/protocol/src/hooks.rs` ignores such a key silently) is left out with a warning |
| Antigravity CLI | `.agents/hooks.json` ([hooks](https://antigravity.google/docs/hooks/)) | the `conforme` group only, each command behind `cd .. && ` since Antigravity runs it in `.agents/`; `PreToolUse`, `PostToolUse`, `SessionStart`, `Stop`, tool names as `agy plugin validate` gives them |
| Mistral Vibe | `.vibe/hooks.toml` ([hooks](https://docs.mistral.ai/vibe/code/cli/hooks)) | the hooks named `conforme-…`; `pre_tool`, `post_tool`, `pre_agent`, `post_agent`, `session_start`, `session_end`, mapped as in bundles above (a session hook with a matcher left out with a warning: Vibe matches its own sources and reasons); tool names in Vibe's; checked with Vibe 3.1.2's `load_hooks_file` |
| Grok Build, Devin | not written | both load Claude Code's `.claude/settings.json` hooks themselves ([Grok Build](https://docs.grok.com/build/agents-window/reference/third-party-hooks), [Devin](https://docs.devin.ai/cli/extensibility/hooks/overview)) |
| every other tool | not written | `sync` names the hooks it does not get (Gemini CLI and Kiro have their own formats, not written yet; OpenCode and Kilo Code only run hooks from code plugins; Zed has only task hooks (`create_worktree` in `.zed/tasks.json`), no agent hooks; Zoo Code has none; DeepSeek Harness only opt-in experimental bridges that read a Claude Code or Codex hooks file you point them at) |

A hook on an event or a tool a format lacks is left out with a warning, and
Vibe and Antigravity warn about their payload. A source with no hook leaves
every hooks file untouched.

## Plugins enabled from a marketplace

A project can also enable a plugin it does not hold, from a marketplace
(`NormalizedPluginRef`, id `<plugin>@<marketplace>`), and declare that
marketplace (`NormalizedMarketplace`, its source in Claude Code's shape). In
AGENTS.md:

```markdown
## Plugin: formatter
<!-- marketplace: team -->

## Marketplace: team
<!-- github: acme/tools -->
<!-- ref: v2 -->
```

A marketplace is `github: owner/repo`, `git: <url>` or `directory: <path>`
(`ref` and `path` for a sub-folder of a repository), or `source:` the whole
source object in JSON. `<!-- disabled: true -->` lists the plugin switched off.

| Tool | Where | Notes |
|---|---|---|
| Claude Code | `.claude/settings.json` `enabledPlugins` + `extraKnownMarketplaces` ([settings](https://code.claude.com/docs/en/settings-reference.md), [marketplaces](https://code.claude.com/docs/en/plugins/marketplace-reference.md)) | the `<plugin>@skills-dir` switches of its bundles stay apart: they are bundles', not marketplace plugins |
| GitHub Copilot | `.github/copilot/settings.json`, same keys ("auto-installs and activates in the declaring repository", [config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)) | Copilot CLI also reads Claude Code's file; writing its own is harmless, the same plugin is enabled once |
| Codex | `[plugins."<plugin>@<marketplace>"] enabled` in `.codex/config.toml` | Codex clones no marketplace a project names (only OpenAI's own, `startup_sync.rs`; a configured Git marketplace lives in `$CODEX_HOME/marketplaces/<name>`, `installed_marketplaces.rs`): `sync` warns with the `codex plugin marketplace add` each user runs. The tables of its repository marketplace (conforme's bundles) are left to that |
| every other tool | none | `sync` names the plugins it does not enable there (Devin's `requiredPlugins` names plugin repositories, not a marketplace's plugins) |

The files are merged: every other key stays, a marketplace entry keeps its own
keys besides `source` (`autoUpdate`). The source decides the list: a plugin it
no longer enables is dropped from the targets. A source with no marketplace
plugin leaves the files untouched, and one with plugins but no marketplace
(Codex) leaves `extraKnownMarketplaces` alone.

## Tools without bundles

Every other tool gets a plugin's content as its own configuration
(`plugins::flatten`):

- the plugin's instructions become an always-on rule named after the plugin;
- its rules, skills, agents and MCP servers keep their names, or become
  `<plugin>-<name>` when the project (or an earlier plugin) already has an
  item of that name; when that is taken too, the item is left out;
- an item that uses the plugin's own folder (`${PLUGIN_ROOT}`,
  `${PLUGIN_DATA}`, `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`,
  `${CURSOR_PLUGIN_ROOT}`, `${COPILOT_PLUGIN_ROOT}`) only works inside a
  loaded bundle and is left out;
- a disabled plugin is left out whole, since a tool without bundles has no
  switch to keep it off;
- files of the bundle outside its components have no place outside it.

Each of these cases prints a warning. Two plugins of the same name are an
error, in `sync` and in `conforme add`. A hand-written AGENTS.md is compared
with the source once flattened, so one whose plugin holds a skill the tool
source lacks is refused rather than replaced.

## Example: this repository

conforme syncs its own configuration (`source = "claude"`), and holds one
plugin as a working example: [`conforme-dev`](../.claude/skills/conforme-dev/),
a Claude Code bundle with a `pre-push` skill, a `docs-sync-reviewer` subagent
and a README. One `conforme sync` writes it as:

| Tool | Files |
|---|---|
| Claude Code (source) | `.claude/skills/conforme-dev/` (`.claude-plugin/plugin.json`, `skills/pre-push/`, `agents/docs-sync-reviewer.md`) |
| Mistral Vibe | `.vibe/plugins/conforme-dev/` (`plugin.json`, `skills/pre-push/`, `ai.mistral.vibe/agents/docs-sync-reviewer.toml`, `README.md`) |
| Codex | `.codex/plugins/conforme-dev/` (`plugin.json`, `skills/pre-push/`, `README.md`), listed in `.agents/plugins/marketplace.json` and enabled by `[plugins."conforme-dev@conforme"]` in `.codex/config.toml`; its subagent is `.codex/agents/docs-sync-reviewer.toml` |
| Grok Build, Copilot, Gemini CLI, Kiro, OpenCode, Kilo Code | the skill in their skills folder, the subagent in their agents folder |
| Devin, Zoo Code, Zed, DeepSeek Harness | the skill in their skills folder (they have no subagents) |

CI's `conforme check` fails if any of these copies drifts from the bundle.
Checked when added: `claude plugin validate --strict` passes on the bundle,
Vibe 3.1.2's plugin resolver loads it with no issue, and Codex CLI 0.167.2
lists and installs `conforme-dev@conforme` from the repository marketplace.

## How each tool loads plugins

Two mechanisms exist in a repository: a **bundle** committed in a folder the
tool loads, and a **marketplace reference** (a setting that enables a plugin
installed from a marketplace).

| Tool | Bundle committed in the project | Marketplace reference committed in the project |
|---|---|---|
| Claude Code | `.claude/skills/<plugin>/.claude-plugin/plugin.json`, loaded as `<plugin>@skills-dir` after the trust check ([loading](https://code.claude.com/docs/en/plugins/loading.md)) | `.claude/settings.json` `enabledPlugins` + `extraKnownMarketplaces` ([settings](https://code.claude.com/docs/en/settings-reference.md), [marketplaces](https://code.claude.com/docs/en/plugins/marketplace-reference.md)) |
| Mistral Vibe | `.vibe/plugins/<plugin>/plugin.json` (Agent Plugins 1.0), trusted folders only ([plugins](https://docs.mistral.ai/vibe/code/cli/plugins)) | none; `enabled_plugins` / `disabled_plugins` in `.vibe/config.toml` switch plugins by name |
| Antigravity CLI | `.agents/plugins/<plugin>/plugin.json` or `.antigravity-plugin/plugin.json` ([build plugins](https://antigravity.google/docs/build-plugins/), [discovery](https://antigravity.google/docs/customization-discovery)) | none |
| Codex | a folder listed in `.agents/plugins/marketplace.json`, enabled by `[plugins."<plugin>@<marketplace>"]` in a trusted `.codex/config.toml` ([plugins](https://developers.openai.com/plugins/build/plugins)) | `[plugins."<name>@<marketplace>"]` + `[marketplaces.<name>]` |
| GitHub Copilot | a folder listed in a repository `marketplace.json` (root, `.plugin/`, `.github/plugin/` or `.claude-plugin/`) ([CLI plugins](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference)) | `.github/copilot/settings.json` `enabledPlugins` + `extraKnownMarketplaces`, also read from `.claude/settings.json` ([config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)) |
| Devin | none: plugins are installed per user ([plugins](https://docs.devin.ai/cli/extensibility/plugins/overview)) | `.devin/config.json` `requiredPlugins` / `optionalPlugins` / `forbiddenPlugins`, naming plugin repositories, not `name@marketplace` |
| Grok Build | none: local plugins live in `~/.cursor/plugins/local/` ([plugins](https://docs.grok.com/build/agents-window/plugins)) | undocumented: Cursor CLI 2026.11.11's own code reads a `.cursor/settings.json` `plugins` map (`"<name>"` or `"<marketplace>/<name>"` → `{enabled, gitUrl?, gitRef?, gitPath?}`) and the plugins Claude Code's `.claude/settings.json` enables, but no Grok Build page describes it, so conforme writes nothing there |
| Kiro | none: Powers live in `~/.kiro/powers/` ([configuration](https://kiro.dev/docs/configuration/)) | none |
| Gemini CLI | none: extensions live in `~/.gemini/extensions/` ([extensions](https://github.com/google-gemini/gemini-cli/blob/main/docs/extensions/reference.md)) | none: workspace enablement is stored in `~/.gemini` |
| OpenCode, Kilo Code | plugins are JavaScript/TypeScript modules ([OpenCode](https://opencode.ai/docs/plugins/), [Kilo](https://kilo.ai/docs/automate/extending/plugins)); conforme never reads nor writes them | the `plugins` / `plugin` array of their config, left untouched |
| Zed | extensions are WebAssembly, installed per user ([extensions](https://zed.dev/docs/extensions/developing-extensions)) | none |
| Zoo Code, DeepSeek Harness | no project plugin ([Zoo marketplace](https://docs.zoocode.dev/features/marketplace), [dsh plugin market](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/guide/plugin-market.md)) | none |

The open [Agent Plugins](https://agent-plugins.org) 1.0 format
([spec](https://github.com/agentplugins/agent-plugins-spec/blob/main/spec/1.0.0.md)),
loaded by Codex, Grok Build, Copilot, Kiro, Devin and Vibe, defines a root
`plugin.json` (`$schema` and `name` required), `skills/<name>/SKILL.md` and an
`mcp.json`; any other component lives in a vendor folder
(`com.github.copilot/`, `ai.mistral.vibe/`). 1.1 adds a portable `hooks.json`,
loaded by Antigravity CLI 1.6.1 and Copilot CLI 1.0.128; conforme reads it in
an Antigravity bundle and never writes it.
