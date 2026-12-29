# conforme

Sync your AI coding config from any tool to 13 others, or switch a project from one tool to another. Write once, apply everywhere.

See what it writes for each tool: [conforme.maxgfr.fr](https://conforme.maxgfr.fr/).

AGENTS.md is governed by the [Agentic AI Foundation](https://www.linuxfoundation.org/press/linux-foundation-announces-the-formation-of-the-agentic-ai-foundation) (Linux Foundation) with 146+ member organizations including Anthropic, OpenAI, Google, AWS, and Microsoft.

## Install

```bash
# Homebrew (macOS & Linux)
brew install maxgfr/tap/conforme

# From source
cargo install --path .

# Pre-built binaries (GitHub Releases)
# Available for: macOS (ARM64, x64), Linux (ARM64, x64), Windows (ARM64, x64)
# Download from https://github.com/maxgfr/conforme/releases
```

## How it works

1. **Write your config** in your preferred tool (Claude Code, Grok Build, Devin, etc.) or directly in `AGENTS.md`
2. **Run `conforme sync`** — it reads from your chosen source and propagates to all detected tools (filtered by `only` / `exclude`). `check`, `diff` and `status` use the same set of tools, so an excluded tool is never reported out of sync, and they compare the generated `AGENTS.md` too; `check` also validates the config, names what it compared, and fails when the source reads back empty (nothing was checked). When the source has no instructions left, the instruction file a tool still loads (`CLAUDE.md`, `GEMINI.md`, `.rules`, `.github/copilot-instructions.md`) is reported as out of sync; `sync` names it but never deletes it, since nothing says whether you wrote it
3. **Only changed files are updated** — content is compared using SHA-256 hashes, so unchanged files are never touched
4. **Orphan files are cleaned** — when you rename or remove a rule, the old generated files are automatically deleted. Only files of the kind conforme writes are touched: files a tool accepts but conforme never generates (Kiro `.json` agents, flat DeepSeek skills, hand-written `.md` Copilot agents) are left alone. A source that reads back empty (no instructions, rules, skills, agents or MCP servers) warns "nothing to sync" and writes and cleans nothing. A skill removed from the source is deleted from every tool's copy (conforme marks the copies it generates with a `.conforme` file; an unmarked skill folder is the user's and stays), and `check` reports what `sync` would remove (as does an agent removed from the source in `opencode.json`). `migrate` validates the source and refuses an empty one, removes the source tool's files under the same rule, and never a file or directory the output or another detected tool still uses (`.agents/skills/` shared by Codex and Zed included), a skill folder holding a file conforme cannot carry (not text), two skill folders of the same name (only one is read), nor skills or agents the output cannot hold; it then lists what the next `sync` would remove (an agent kept for Zed, which has none, is an orphan once Zed is the source: exclude the old tool to keep it). Migrating to a tool that keeps its instructions in `AGENTS.md` (Codex, OpenCode, DeepSeek, Mistral Vibe, Kilo Code, Antigravity CLI, or Gemini CLI loading only `AGENTS.md`) writes `AGENTS.md`, and an existing `AGENTS.md` that differs and that the source does not read is refused before anything changes
5. **Shared settings are merged, never replaced** — settings and MCP files that also hold your own configuration (`.mcp.json`, `.cursor/mcp.json`, `.kiro/settings/mcp.json`, `.devin/mcp_config.json`, `opencode.json`, `.zed/settings.json`, `.gemini/settings.json`, `.vscode/mcp.json`, `.github/mcp.json`, `.roo/mcp.json`, `kilo.jsonc`, `.codex/config.toml`, `.vibe/config.toml`, `.agents/mcp_config.json`) only have conforme's key updated. JSONC comments and trailing commas are kept, per-server options a tool added (Kiro `autoApprove`, Zoo Code approvals, Gemini `trust`, …) survive, a file conforme cannot parse is never overwritten, and `remove`/`migrate` never delete one
6. **Each tool gets values it accepts** — agent tool names are translated into each tool's vocabulary (Claude Code, Gemini CLI and Kiro reject or ignore names they do not know), a model id another tool cannot use is left out, skill and agent names are written as kebab-case ASCII (rules, which only become files, keep other letters), and environment-variable references in MCP configs are rewritten to each tool's syntax (`${VAR}`, `${env:VAR}`, `{env:VAR}`)
7. **The source's own files stay the source's** — what the source reads outside its own directories (an `AGENTS.md` or `CLAUDE.md` it reads natively or as a fallback, Gemini CLI's context files, Devin's `global_rules.md` and `.windsurfrules`, Zoo Code's `.roorules`, DeepSeek's `.agents/skills` fallback) is never written by another tool's target, deleted by `remove` or `migrate`, nor ignored by `gitignore install`, which also skips tools left out by `only` / `exclude`

You can set your source tool once in `.conformerc.toml` or pass it on the command line with `--from`. If no source is specified, conforme defaults to `AGENTS.md`.

## Supported tools (14)

### Tools with per-rule config files

| Tool | Config format | Frontmatter | AGENTS.md |
|------|--------------|-------------|-----------|
| Claude Code | `CLAUDE.md` + `.claude/rules/**/*.md` | `paths` (glob list or comma-separated string) | Native (`AGENTS.md` and `.claude/AGENTS.md`) when no `CLAUDE.md` exists |
| Grok Build (formerly Cursor) | `.cursor/rules/*.mdc` | `alwaysApply`, `globs`, `description` | Native |
| Devin Desktop (formerly Windsurf) | `.devin/rules/*.md` (legacy `.windsurf/rules/*.md` is read too) | `trigger`, `description`, `globs` | Native |
| GitHub Copilot | `.github/copilot-instructions.md` + `.github/instructions/**/*.instructions.md` | `applyTo`, `excludeAgent` | Native |
| Kiro (AWS) | `.kiro/steering/*.md` | `inclusion`, `fileMatchPattern`, `name`, `description` | Native |
| Zoo Code (Roo Code fork) | `.roo/rules/*.md` | None (plain Markdown) | Native |
| Antigravity CLI | `.agents/rules/*.md` | `trigger`, `description`, `globs` | Native (`AGENTS.md`, else `GEMINI.md`) |

### Tools that read AGENTS.md natively (single-file sync)

| Tool | Primary file | Notes |
|------|-------------|-------|
| OpenAI Codex CLI | `AGENTS.md` | Also supports `AGENTS.override.md` (personal; not used as a conforme source) |
| OpenCode | `AGENTS.md` | OpenCode 2 reads `AGENTS.md`, else `CLAUDE.md` (no `CONTEXT.md` fallback) |
| Gemini CLI | `GEMINI.md` | Reads AGENTS.md when `context.fileName` in `.gemini/settings.json` names it; `GEMINI.md` is loaded in every case; conforme writes the first other `context.fileName` entry (none when it names only `AGENTS.md`) |
| Zed AI | `.rules` (generated; detects `.zed/` too) | First match wins: `.rules` → `.cursorrules` → `.windsurfrules` → `.clinerules` → `.github/copilot-instructions.md` → `AGENT.md` → `AGENTS.md` → `CLAUDE.md` → `GEMINI.md` |
| DeepSeek Harness (`dsh`) | `AGENTS.md` | Also loads `CLAUDE.md` when present; skills in `.dsh/skills/` |
| Mistral Vibe | `AGENTS.md` | Project files load only in a trusted folder (`~/.vibe/trusted_folders.toml`) |
| Kilo Code | `AGENTS.md` | Falls back to `CLAUDE.md`, then `CONTEXT.md`; also loads `.kilo/rules/*.md` (and the legacy `.kilocode/`) |

## Quick start

```bash
conforme init                        # Initialize and sync
conforme sync                        # Sync source to all tools
conforme sync --from claude          # Use Claude Code as source
conforme sync --dry-run              # Preview changes with diffs
conforme diff                        # Show what would change
conforme check                       # CI check (exit 1 if out of sync)
conforme status                      # Show tools and sync state
conforme add rule "Name" --activation "glob **/*.ts"
conforme add plugin review-kit       # Group entries in a plugin...
conforme add skill lint --plugin review-kit  # ...and add to it
conforme watch                       # Auto-sync on file changes
conforme remove grok,devin           # Remove generated files
conforme migrate --source gemini --output opencode  # Migrate between tools
conforme hook install                # Git pre-commit hook
conforme gitignore install           # Ignore generated outputs (merged settings stay tracked)
conforme help-ai                     # Show tool format details
```

## Switch from one tool to another

```bash
conforme migrate --source grok --output claude
```

`migrate` reads the project in the source tool's format, writes it in the output tool's, then removes the source tool's files. What the output can hold comes across: instructions and rules (with their glob scope where the output has activation modes), skills with every bundled file, manual invocation, agents, and MCP servers with their environment-variable references respelled for the output. What it cannot hold stays where it is (a tool without agents leaves the source's agents in place, as they are), and nothing the output or another detected tool still reads is deleted.

Switch with `migrate`, not by editing `source`: the `AGENTS.md` that `sync` generates names its source on its first line, and `sync`, `check` and `diff` refuse a source changed by hand since then (the new source would rewrite every tool, the old one included, and delete what it does not hold). `migrate` moves that line to its output and, when `.conformerc.toml` names the migrated tool as `source`, points it at the output (its comments kept). It also removes the directories it leaves empty, and says when the old tool is still detected (a settings file of its own stays, for example) and how to exclude it.

Every pair of tools is tested both ways (`tests/migrate_matrix.rs`), including a round trip through all 14 tools and back. Each output is also checked with the tool's own CLI where one exists (Claude Code, Codex, OpenCode, Gemini CLI, Copilot CLI, Grok Build, Mistral Vibe, Kilo Code): the CLI lists the migrated MCP servers, skills and agents.

## `.conformerc.toml` configuration

Create a `.conformerc.toml` at your project root to customize conforme's behavior:

```toml
# Source tool — conforme reads config from here
source = "claude"

# Only sync to these tools (default: all detected)
only = ["grok", "copilot", "devin"]

# Exclude these tools
exclude = ["zed", "kilo"]

# Auto-generate AGENTS.md from source (default: true; never applies when the
# source reads AGENTS.md itself: codex, opencode, deepseek, vibe, kilo, antigravity; claude when the
# project has no CLAUDE.md; gemini when context.fileName names AGENTS.md)
generate_agents_md = true

# Clean orphan files on sync (default: true)
clean = true

# Sync the project's own hooks into each tool's hooks file (default: false: a hook
# script receives each tool's own payload, so check yours handle it first)
hooks = true
```

Every command reads this file strictly: an unknown key (a misspelt `exlude`), a file that does not parse, or a tool id conforme does not know (or a renamed one, such as `windsurf` or `cursor`) is an error, never a silent fallback to syncing every tool.

When `source` is set, conforme reads your rules, skills, agents, and MCP servers from that tool's config files instead of `AGENTS.md`. This means you can author your config in whichever tool you prefer and have it propagated everywhere else.

The `AGENTS.md` generated from a tool source holds only the instructions and `## Rule:` sections. Codex, OpenCode, Kilo, Vibe, DeepSeek and most other tools load that file whole as instructions, so a skill, agent or MCP section there would sit in every conversation, a manual skill included; each tool gets those in its own files instead. `migrate` also writes the skills, agents or MCP servers the output cannot hold (agents for Codex, agents and MCP for DeepSeek) there, so a later switch still has them. Codex reads only the first 32 KiB of `AGENTS.md` (`project_doc_max_bytes`): `sync` and `migrate` warn when it is larger. A `## Skill:` / `## Agent:` / `## MCP:` section of the existing `AGENTS.md` that the source cannot hold at all (an agent with Zed, Devin or Zoo Code as the source) is kept in the generated one, so it is never lost. An existing `AGENTS.md` that conforme did not generate (no marker on its first line) is never replaced when the source lacks its text or a section it could hold, nor when it cannot be read (not UTF-8): `sync` stops and names the ways out (`migrate`, deleting the file, or `generate_agents_md = false`). An `AGENTS.md` that is a symbolic link to a file the source reads (`AGENTS.md -> CLAUDE.md`) is that source and is left alone, like any tool file or directory linked to the source (`CLAUDE.md -> AGENTS.md`, `.cursor/skills -> ../.claude/skills`): conforme never writes, cleans or deletes the source through a link, never deletes anything a link leads to outside the project, and `gitignore install` keeps such links tracked.

`conforme init` imports the first tool it finds into `AGENTS.md` (again with `--force`, which replaces an existing `AGENTS.md`, unless the tool's own file only imports it with `@AGENTS.md`) and syncs, or syncs from the `source` already set in `.conformerc.toml` when it has instructions or rules of its own (its `AGENTS.md`, or the file it reads without one, is then kept, `--force` or not), but never cleans on that first sync: the files the new source lacks are listed, for you to add to the source or to exclude their tool before the next `sync` removes them. A tool whose config cannot be read (a broken `.mcp.json`) stops `init` before it writes anything.

**In a project whose tools already have their own files, start with `conforme init`, not `conforme sync`.** Even the first `sync` deletes the rules and agents the source lacks, written by hand or not (`clean = false` keeps them). Both commands replace the instruction files conforme generates (`GEMINI.md`, `.rules`, `.github/copilot-instructions.md`, …): commit them first, and read `conforme sync --dry-run`.

`conforme remove <tools>` deletes the files conforme generated for those tools (merged settings files stay) and the directories it leaves empty. A file that is not what conforme generates from the source (written or edited by hand) is kept and named, unless it sits in a skill or plugin folder conforme marked as its copy. A tool still detected afterwards (its `mcp.json` stays, for example) gets its files back on the next sync: add it to `exclude` to stop syncing it, as `remove` says.

## AGENTS.md format

conforme uses `## Rule:` headings with HTML comments to define rules and their activation:

```markdown
# Project Instructions

General instructions that apply everywhere.

## Rule: TypeScript Conventions
<!-- activation: glob **/*.ts,**/*.tsx -->

- Use strict TypeScript
- Prefer interfaces over type aliases

## Rule: Security Review
<!-- activation: agent-decision -->
<!-- description: Apply when reviewing security-sensitive code -->

- Check for XSS vulnerabilities
- Validate all user inputs

## Rule: Always Apply
<!-- activation: always -->

- Keep functions under 50 lines
```

### Activation modes

conforme normalizes 4 activation modes across all tools that support them:

| Mode | AGENTS.md | Claude | Grok Build | Devin | Antigravity | Copilot | Kiro |
|------|-----------|--------|--------|----------|-------------|---------|------|
| Always | `<!-- activation: always -->` | no frontmatter (in CLAUDE.md) | `alwaysApply: true` | `trigger: always_on` | `trigger: always_on` | in main file | `inclusion: always` |
| Glob | `<!-- activation: glob **/*.ts -->` | `paths: [**/*.ts]` | `globs: "**/*.ts"` | `trigger: glob` + `globs:` | `trigger: glob` + `globs:` | `applyTo: "**/*.ts"` | `inclusion: fileMatch` + `fileMatchPattern:` |
| Agent Decision | `<!-- activation: agent-decision -->` | no frontmatter (.claude/rules/) | `description: "..."` | `trigger: model_decision` | `trigger: model_decision` + `description:` | in main file | `inclusion: auto` |
| Manual | `<!-- activation: manual -->` | no frontmatter (.claude/rules/) | `alwaysApply: false` | `trigger: manual` | `trigger: manual` | in main file | `inclusion: manual` |

Tools without activation modes (all rules always-on): Zoo Code, Gemini CLI, OpenCode, Codex CLI, Zed AI, DeepSeek Harness, Mistral Vibe, Kilo Code.

## Skills, Agents, and MCP sync

Beyond rules, conforme syncs **skills** (reusable prompts), **custom agents**, and **MCP server configs**:

```markdown
## Skill: deploy
<!-- description: Deploy the application to production -->
<!-- tools: Bash -->

Run `npm run build && npm run deploy`.

## Agent: reviewer
<!-- description: Code review agent -->
<!-- model: gpt-4o -->
<!-- tools: codebase, terminal -->

Review all changes for correctness and security.

## MCP: filesystem
<!-- command: npx -->
<!-- args: -y, @modelcontextprotocol/server-filesystem, /workspace -->

## MCP: github
<!-- url: https://api.githubcopilot.com/mcp/ -->
<!-- headers: Authorization=Bearer ${GITHUB_TOKEN} -->
```

Metadata comments are read only in the comment lines right after a section's heading (`<!--activation:manual-->` and any case of the mode are accepted), so an example comment further down, in a code block for instance, stays text. `args` and `tools` take comma-separated values and `env` and `headers` comma-separated `Name=Value` pairs; a value that holds a comma, a line break or `-->`, or that starts or ends with a space, is written in JSON form instead (`<!-- args: ["--tables=users,orders"] -->`, `<!-- env: {"LIST":"a,b"} -->`, `<!-- description: "line 1\nline 2" -->`), and both forms are read. `conforme add` checks that the entry leaves a valid config (no duplicate or colliding name, a pattern after `glob`, no `## Skill:` or other section heading inside the content) before writing it.

### Plugins

A plugin groups rules, skills, agents and MCP servers under one name, with the metadata of a plugin manifest. Declare it with a `## Plugin:` section (its body is instructions the plugin always adds) and place any `## Rule:`, `## Skill:`, `## Agent:` or `## MCP:` section in it with a `<!-- plugin: <name> -->` comment, before or after the plugin's own section:

```markdown
## Plugin: review-kit
<!-- description: Code review tools -->
<!-- version: 1.2.0 -->
<!-- author: Jane Doe -->
<!-- keywords: review, lint -->

Review every change before merging.

## Skill: lint
<!-- plugin: review-kit -->
<!-- description: Run the linter -->
Run `npm run lint`.
```

Other keys: `homepage`, `repository`, `license`, and `disabled: true` for a plugin that is installed but switched off. `conforme add plugin <name>` adds the section, and `--plugin <name>` on `add rule|skill|agent|mcp` places an entry in it.

Claude Code (`.claude/skills/<plugin>/.claude-plugin/plugin.json`), Mistral Vibe (`.vibe/plugins/<plugin>/`) and Antigravity CLI (`.agents/plugins/<plugin>/`) get each plugin as a bundle in their own format, and are read back from theirs; Codex gets it in `.codex/plugins/<plugin>/`, listed in the repository marketplace `.agents/plugins/marketplace.json` and enabled by `[plugins."<plugin>@<marketplace>"]` in `.codex/config.toml` (both merged); a disabled plugin stays off there (Claude Code `defaultEnabled`, Vibe `disabled_plugins`, Antigravity `disabled`). A bundle's hooks are translated between the three and Codex (events and tool names each format has; Vibe and Antigravity warn that a script gets their own payload; Codex's bundle declares its `hooks/hooks.json` in the manifest's `com.openai` extension), and its MCP servers name the plugin's folder the way each tool expands it (`${CLAUDE_PLUGIN_ROOT}` for Claude Code, `${PLUGIN_ROOT}` and a `./<path>` command for Vibe, Antigravity and Codex). `migrate` writes a plugin as a bundle into an output that holds bundles. A bundle conforme writes holds a `.conforme-plugin` marker and is deleted once its plugin leaves the source; one written by hand is never touched. Every other tool receives the plugin's content as its own (the instructions as an always-on rule named after the plugin, the rest under their own names), and so do Claude Code and Vibe for a plugin's rules, which their bundles cannot hold. An item whose name the project already uses is written as `<plugin>-<name>`, and left out when that is taken too; an item that uses the plugin's own folder (`${PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_ROOT}`, …) only works inside a bundle and is left out; a disabled plugin is left out whole. Each case is warned about. Two plugins of the same name are an error. See [docs/plugins.md](docs/plugins.md).

A plugin the project enables from a marketplace, rather than holds, is a `## Plugin:` section with `<!-- marketplace: <name> -->` (and `<!-- disabled: true -->` to list it switched off); `## Marketplace: <name>` declares where it comes from (`<!-- github: owner/repo -->`, `<!-- git: <url> -->` or `<!-- directory: <path> -->`, with `ref` and `path`, or `<!-- source: {json} -->`). They are synced between Claude Code (`.claude/settings.json` `enabledPlugins` + `extraKnownMarketplaces`), GitHub Copilot (`.github/copilot/settings.json`, same keys) and Codex (`[plugins."<plugin>@<marketplace>"]` in `.codex/config.toml`; each user still adds the marketplace with `codex plugin marketplace add`, which `sync` prints). Every other tool has no such setting, and `sync` says so.

### Feature matrix

| Adapter | Rules | Skills | Agents | MCP |
|---------|-------|--------|--------|-----|
| Claude Code | `.claude/rules/*.md` | `.claude/skills/` + `.claude/commands/` | `.claude/agents/*.md` | `.mcp.json` (merged) |
| GitHub Copilot | `.github/instructions/*.instructions.md` | `.github/skills/` | `.github/agents/*.agent.md` | `.vscode/mcp.json` + `.github/mcp.json` (merged); native root `.mcp.json` read first, `.copilot/skills/` and `.copilot/mcp-config.json` last |
| Grok Build | `.cursor/rules/*.mdc` | `.cursor/skills/` | `.cursor/agents/*.md` + `.grok/agents/*.md` | `.cursor/mcp.json` (merged) |
| Kiro (AWS) | `.kiro/steering/*.md` | `.kiro/skills/` | `.kiro/agents/*.md` | `.kiro/settings/mcp.json` (merged) |
| Devin Desktop | `.devin/rules/*.md` | `.devin/skills/` | - | `.devin/mcp_config.json` (merged) |
| Zoo Code | `.roo/rules/*.md` | `.roo/skills/` | - | `.roo/mcp.json` (merged) |
| Gemini CLI | `GEMINI.md` | `.gemini/skills/` | `.gemini/agents/*.md` | `.gemini/settings.json` (merged) |
| OpenCode | native (AGENTS.md) | `.opencode/skills/` | `.opencode/agents/*.md` | `.opencode/opencode.json(c)#mcp.servers` (merged) |
| Zed AI | `.rules` | `.agents/skills/` | - | `.zed/settings.json` (merged) |
| Codex CLI | native (AGENTS.md) | `.agents/skills/` | `.codex/agents/*.toml` | `.codex/config.toml` (merged) |
| DeepSeek Harness | native (AGENTS.md) | `.dsh/skills/` | - | - (user-level `cordis.patch.yml`) |
| Mistral Vibe | native (AGENTS.md) | `.vibe/skills/` | `.vibe/agents/*.toml` | `.vibe/config.toml` (merged) |
| Kilo Code | native (AGENTS.md) | `.kilo/skills/` | `.kilo/agents/*.md` | `.kilo/kilo.jsonc` (merged) |
| Antigravity CLI | `.agents/rules/*.md` | `.agents/skills/` | `.agents/agents/*.md` | `.agents/mcp_config.json` (merged) |

### Skills format equivalence

Skills are reusable prompts with a description and optional tools. conforme uses the [Agent Skills](https://github.com/anthropics/skills) standard (YAML frontmatter + markdown body).

When using Claude Code as source (`source = "claude"`), conforme also reads **custom commands** from `.claude/commands/**/*.md` (a nested `frontend/component.md` becomes `frontend:component`) and syncs them as skills to all other tools:

| Tool | Path | Frontmatter |
|------|------|-------------|
| Claude Code | `.claude/skills/<name>/SKILL.md` | `name`, `description`, `allowed-tools` |
| Grok Build | `.cursor/skills/<name>/SKILL.md` | `name`, `description` |
| Copilot | `.github/skills/<name>/SKILL.md` | `name`, `description`, `allowed-tools` |
| Kiro | `.kiro/skills/<name>/SKILL.md` | `name`, `description` |
| Devin Desktop | `.devin/skills/<name>/SKILL.md` | `name`, `description`, `triggers: [user]` for manual skills |
| Zoo Code | `.roo/skills/<name>/SKILL.md` | `name`, `description` |
| Gemini CLI | `.gemini/skills/<name>/SKILL.md` | `name`, `description` (the only fields Gemini reads; a manual-only skill is warned about) |
| OpenCode | `.opencode/skills/<name>/SKILL.md` | `name`, `description` (no `allowed-tools`) |
| Codex CLI | `.agents/skills/<name>/SKILL.md` | `name`, `description` |
| DeepSeek Harness | `.dsh/skills/<name>/SKILL.md` | `name`, `description` (kebab-case name) |
| Mistral Vibe | `.vibe/skills/<name>/SKILL.md` | `name`, `description`, `disable-model-invocation` (a project skill named `vibe` or `skill-creator` replaces the built-in one) |
| Kilo Code | `.kilo/skills/<name>/SKILL.md` | `name`, `description` |
| Antigravity CLI | `.agents/skills/<name>/SKILL.md` | `name`, `description` (shared with Codex and Zed) |

Every supported tool syncs skills, with the files bundled beside `SKILL.md` (scripts, references, templates): each tool's copy is the whole skill folder, so a skill that runs `scripts/check.py` works everywhere. Each copy carries a small `.conforme` marker: a bundled file removed from the source is removed from every copy, a skill removed from the source is deleted from every tool, and `check` reports a copy that is behind. A skill folder without the marker (one written by hand in a tool) is never touched, nor is a directory the source reads its own skills from. Files that are not text (images, binaries) are not copied.

### Agents format equivalence

Agents (sub-agents) are custom AI assistants with a model, tools, and system prompt:

| Tool | Path | Format |
|------|------|--------|
| Claude Code | `.claude/agents/<name>.md` | YAML frontmatter: `name`, `description`, `model` (Claude ids only), `tools` (Claude tool names) |
| Copilot | `.github/agents/<name>.agent.md` | YAML frontmatter: `name`, `description`, `model` (no other host's alias), `tools` |
| Grok Build | `.cursor/agents/<name>.md` and `.grok/agents/<name>.md` (terminal; built-ins left alone) | YAML frontmatter: `name`, `description`, `model` (no other host's alias; no `tools` — inherited) |
| Kiro | `.kiro/agents/<name>.md` | YAML frontmatter: `description`, `model` (no other host's alias, no `inherit`), `tools` (Kiro tools and tags: `read`, `write`, `shell`, `web`, `@server/tool`, …; name from the file) |
| Gemini CLI | `.gemini/agents/<name>.md` | YAML frontmatter: `name`, `description`, `kind: local`, `model` (Gemini ids only), `tools` (Gemini tool names) |
| OpenCode | `.opencode/agents/<name>.md` | Markdown only (OpenCode 2's preferred location); `model` only when written as `provider/model`; the `agent.<name>` keys earlier versions wrote into `opencode.json` are taken out, the user's own keys kept |
| Codex CLI | `.codex/agents/<name>.toml` | TOML: `name`, `description`, `developer_instructions` (no `model` or tools; loaded only in a trusted project; the built-in `default`, `worker` and `explorer` are skipped) |
| Mistral Vibe | `.vibe/agents/<name>.toml` | TOML: `agent_type = "subagent"`, `description`, `instructions`, `enabled_tools` (Vibe tool names) |
| Kilo Code | `.kilo/agents/<name>.md` | OpenCode format (`description`, `mode: subagent`, `provider/model`); Kilo's built-in names (`code`, `ask`, `debug`, `orchestrator`, …) are skipped |
| Antigravity CLI | `.agents/agents/<name>.md` | YAML frontmatter: `name`, `description`, `model` (`inherit`, `flash`, `pro` or `flash_lite` only); no `tools`; the built-in `research`, `browser`, `self` and `image-generator` are never written |

Tools without agents support: Devin Desktop, Zoo Code, Zed AI, DeepSeek Harness.

Claude Code, Gemini CLI, Kiro and Mistral Vibe only accept their own tool names, so common names are translated (`Read` / `read_file` / `read`, `Bash` / `run_shell_command` / `shell`, `WebFetch` / `web_fetch`, …), MCP tools are respelled (`mcp__github__list_issues` / `mcp_github_list_issues` / `@github/list_issues`, and every MCP tool as Gemini `mcp_*` / Kiro `@mcp`), and names with no equivalent are dropped; a restricted list in which nothing translates becomes read-only access (`Read` / `read_file` / `read`) rather than every tool. Copilot ignores names it does not know, so Gemini CLI and Kiro tool IDs are translated for it and MCP tools become `github/list_issues`; its other names are kept. A skill or agent without a description gets its name as description, since several tools skip one that has none.

Grok Build 2.x discovers native terminal subagents in `.grok/agents/`, so conforme writes both layouts, leaving the terminal built-in names alone. Zed sources use the first existing instruction file in the fallback chain above. OpenCode detects both root JSON and JSONC; a disabled higher-precedence server overrides the active one below it.

### MCP format equivalence

MCP ([Model Context Protocol](https://modelcontextprotocol.io/)) servers are synced to each tool's native format:

| Tool | Path | Key / table | Format notes |
|------|------|----------|-------------|
| Claude Code | `.mcp.json` (merged) | `mcpServers` | `type: stdio/http`; `env` on stdio, `headers` on HTTP; `${VAR}` references |
| Grok Build | `.cursor/mcp.json` (merged) | `mcpServers` | `type: stdio` locally, remote is just `url` + `headers`; `${env:VAR}` references |
| Devin Desktop | `.devin/mcp_config.json` (merged) | `mcpServers` | No `type`; remote is `url` + `transport: http` + `headers`; `${env:VAR}` references |
| Copilot | `.vscode/mcp.json` + `.github/mcp.json` (both merged) | `servers` / `mcpServers` | VS Code forwards eligible definitions from `.vscode/mcp.json` (`servers` key, `env` on stdio, `headers` on HTTP, `inputs`/`sandbox` preserved, `${env:VAR}`); Copilot CLI ignores it and reads root `.mcp.json` when present, else `.github/mcp.json` (`mcpServers`, Claude Code shape, `${VAR}`; a hand-written bare-format file is read, and its servers move under `mcpServers`, which is all the CLI reads once it is there) after the Claude Code `.mcp.json`, which wins on a name clash; the cloud agent reads neither, its servers are set in the repository settings on GitHub.com |
| Kiro | `.kiro/settings/mcp.json` (merged) | `mcpServers` | Standard format; `autoApprove`/`disabledTools`/`oauth` preserved |
| Zoo Code | `.roo/mcp.json` (merged) | `mcpServers` | HTTP uses `type: streamable-http` (not `http`), no `env` on remote servers; a server with a variable in its URL's host is left out (warned); Zoo's `alwaysAllow`/`disabledTools` preserved |
| Gemini CLI | `.gemini/settings.json` (merged) | `mcpServers` | No `type` field, uses `httpUrl` (not `url`) for HTTP |
| OpenCode | `.opencode/opencode.jsonc` if it exists, else `.opencode/opencode.json` (merged) | `mcp.servers` | OpenCode 2's native shape: `type: local/remote`; `command` as single array; env key is `environment` (local only); `{env:VAR}` references; `disabled` toggle. Never the root `opencode.json`, which Kilo Code also loads and refuses when it holds `{env:VAR}`; OpenCode 1 entries (`mcp.<name>`, `agent`) are neither read nor touched |
| Kilo Code | `.kilo/kilo.jsonc`, or the existing `kilo.json(c)` (merged) | `mcp` | OpenCode 1 shape with no variable reference: Kilo refuses `{env:VAR}` in a project config, so `NAME=${NAME}` is left out (a local server inherits the environment) and any other `${VAR}` is written as is, with a warning |
| Zed AI | `.zed/settings.json` (merged) | `context_servers` | No `type` field; remote uses `url` + `headers`; no variable expansion |
| Codex CLI | `.codex/config.toml` (merged) | `[mcp_servers.<name>]` | TOML, loaded only in a trusted project (`sync` warns when `~/.codex/config.toml` does not trust it); no `${VAR}` expansion: `NAME=${NAME}` → `env_vars`, `Authorization: Bearer ${VAR}` → `bearer_token_env_var`, a `${VAR}` header → `env_http_headers`; atomic merge preserves unrelated settings, comments and Codex-specific options |
| DeepSeek Harness | _(not project-scoped)_ | — | MCP servers are `@deepseek-ai/dsh-mcp-client` plugin entries in the user-level `cordis.patch.yml` under `$DSH_HOME`, so conforme generates nothing |
| Mistral Vibe | `.vibe/config.toml` (merged) | `[[mcp_servers]]` | TOML array; `transport = "stdio"` / `"streamable-http"`; `Authorization: Bearer ${VAR}` (else a header holding one `${VAR}`) → static `auth` with `api_key_env` and `api_key_format`; any other `${VAR}` is written as is, with a warning; OAuth `auth` and other settings preserved; an inline `mcp_servers = []` is accepted |
| Antigravity CLI | `.agents/mcp_config.json` (merged) | `mcpServers` | No `type` field; local `command`, `args`, `env`; remote `serverUrl` + `headers` (SSE uses the same key, so it reads back as HTTP); `${VAR}` written as is, with a warning (Antigravity documents no expansion); JSONC accepted |

The source decides which servers exist, in every tool: a server only the target lists is dropped, and a synced server is re-enabled (`disabled` / `enabled: false` are reset) so `check` never passes while a tool hides it. In a tool with its own off switch (`disabled: true` for Kiro, Zoo Code, Devin, Antigravity CLI and OpenCode's `mcp.servers`, `enabled: false` for Zed and Kilo Code, `enabled = false` for Codex, `disabled = true` for Mistral Vibe), a disabled server is not read from the source, and the tool's own disabled server is kept. Claude Code, Grok Build, Copilot and Gemini CLI keep that switch outside the file, so such a key there means nothing. Claude Code skips an entry with a `url` but no `type`, and so does conforme when reading it. Entries conforme cannot express (a Zed extension server configured only through `settings`, a Claude Code `type: "sdk"` server, a Kilo Code `{ "enabled": false }` toggle) are skipped on read and kept as they are on write; Zed's legacy `command: { path, args, env }` is read like the flat form, as Zed itself still loads it. Codex refuses a server name outside `^[a-zA-Z0-9_:@/.-]+$`, and `sync` warns about one. A source with no MCP server at all leaves every MCP file untouched, so servers kept by hand in a tool survive when conforme only syncs rules. conforme writes environment-variable references in each tool's syntax (Codex, which expands none, through its `env_vars` / `bearer_token_env_var` / `env_http_headers` keys) and reads them back to `${VAR}`. A reference a tool cannot express (a Codex `NAME=${OTHER}`, a `${VAR}` mixed into other text there, any reference for Zed, which expands none) is written literally; for Kilo Code, Mistral Vibe and Antigravity CLI, `sync` and `migrate` print a warning naming the server. They also warn when a target's syntax has no default value (`${VAR:-default}` loses its default in Grok Build, Copilot, Devin, Zoo Code, Kiro and OpenCode) and when an editor variable (`${workspaceFolder}`) reaches a tool without them (Kiro, OpenCode, Gemini CLI, Devin); OpenCode gets `${workspaceFolder}` verbatim. An existing JSON settings file is edited in place: its key order, indentation and comments are kept. A legacy SSE server (`type: "sse"`, or `<!-- transport: sse -->` in AGENTS.md) stays SSE in Claude Code, Grok Build, Copilot, Zoo Code, Gemini CLI and Devin, is written as a bare `url` for Kiro (which reads it back as streamable HTTP), as `type: "remote"` for Kilo Code (which tries SSE itself) and OpenCode (with a warning: OpenCode 2 speaks streamable HTTP only), and as streamable HTTP with a warning for Codex, Zed AI and Mistral Vibe. Antigravity CLI takes one `serverUrl` key for both transports, so an SSE server is written like an HTTP one and read back as streamable HTTP.

## Examples

All examples use **Claude Code as source** — write your config once in `.claude/`, and conforme syncs to all other tools.

<details>
<summary><strong>Node.js / TypeScript</strong> — Full setup with rules, skills, agents, MCP</summary>

**1. Configure Claude Code as source:**

```toml
# .conformerc.toml
source = "claude"
```

**2. Write your rules in `.claude/rules/`:**

`.claude/rules/typescript.md`:
```markdown
---
paths:
  - "**/*.ts"
  - "**/*.tsx"
---
- Use strict TypeScript (`"strict": true` in tsconfig)
- Prefer `interface` over `type` for object shapes
- Use explicit return types on exported functions
```

`.claude/rules/testing.md`:
```markdown
---
paths:
  - "**/*.test.ts"
  - "**/*.spec.ts"
---
- Use Vitest for unit tests
- Mock external APIs, never call them in tests
- Aim for >80% coverage on business logic
```

**3. Add your main instructions in `CLAUDE.md`:**

```markdown
Use TypeScript with strict mode. Follow ESLint rules.
Run `npm test` before suggesting changes are complete.
```

**4. Add a skill in `.claude/skills/deploy/SKILL.md`:**

```markdown
---
name: deploy
description: Deploy to production
allowed-tools: Bash
---
Run `npm run build && npm run deploy`.
```

**5. Add an agent in `.claude/agents/reviewer.md`:**

```markdown
---
name: reviewer
description: Code review agent
model: sonnet
tools: Read, Bash
---
Review all TypeScript changes for correctness, type safety, and test coverage.
```

**6. Add MCP servers in `.mcp.json`:**

```json
{
  "mcpServers": {
    "filesystem": {
      "type": "stdio",
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]
    }
  }
}
```

**7. Sync and install hook:**

```bash
brew install maxgfr/tap/conforme
conforme sync          # Syncs to Grok Build, Copilot, Devin, Kiro, etc.
conforme hook install  # Pre-commit hook runs `conforme check`
```

This generates:
- `.cursor/rules/typescript.mdc` with `globs: "**/*.ts, **/*.tsx"`
- `.cursor/skills/deploy/SKILL.md`
- `.cursor/agents/reviewer.md` and `.grok/agents/reviewer.md` (desktop and terminal)
- `.cursor/mcp.json`
- `.devin/rules/typescript.md` with `trigger: glob`
- `.github/copilot-instructions.md` + `.github/instructions/typescript.instructions.md`
- `.github/skills/deploy/SKILL.md`
- `.github/agents/reviewer.agent.md`
- `.kiro/steering/typescript.md` with `inclusion: fileMatch`
- `GEMINI.md`, `.rules`, `.roo/rules/`, etc.
- `AGENTS.md` (auto-generated from source)

**CI (GitHub Actions):**

```yaml
- name: Check AI configs in sync
  run: conforme check
```

</details>

<details>
<summary><strong>Python</strong> — FastAPI project with agent-decision rules</summary>

**`.conformerc.toml`:**

```toml
source = "claude"
only = ["grok", "copilot", "devin", "kiro", "gemini"]
```

**`CLAUDE.md`:**

```markdown
Use Python 3.12+. Follow PEP 8 and type all functions.
Run `pytest` and `ruff check .` before suggesting changes.
```

**`.claude/rules/type-hints.md`:**

```markdown
---
paths:
  - "**/*.py"
---
- Add type annotations to all function signatures
- Prefer `list[str]` over `List[str]` (3.12+ native generics)
- Use `TypedDict` for complex dict structures
```

**`.claude/rules/testing.md`:**

```markdown
---
paths:
  - "**/test_*"
  - "**/*_test.py"
---
- Use pytest with fixtures
- Use `pytest.raises` for expected exceptions
- Mock external services with `unittest.mock`
```

**`.claude/rules/fastapi.md`:**

```markdown
---
paths:
  - "**/api/**"
  - "**/routes/**"
---
- Use Pydantic models for request/response validation
- Return proper HTTP status codes
- Add OpenAPI descriptions to endpoints
```

**`.claude/skills/venv/SKILL.md`:**

```markdown
---
name: venv
description: Set up virtual environment
allowed-tools: Bash
---
Run `python -m venv .venv && source .venv/bin/activate && pip install -e ".[dev]"`.
```

**`.claude/agents/security-reviewer.md`:**

```markdown
---
name: security-reviewer
description: Review for security vulnerabilities in Python code
model: sonnet
tools: Read, Bash
---
Check for SQL injection, SSRF, path traversal, and insecure deserialization.
Run `bandit -r src/` and review the results.
```

**Sync:**

```bash
conforme sync          # Syncs to 5 selected tools
conforme status        # Show sync state
```

</details>

<details>
<summary><strong>Rust</strong> — Multiple activation modes + pre-commit hook</summary>

**`.conformerc.toml`:**

```toml
source = "claude"
clean = true
```

**`CLAUDE.md`:**

```markdown
Use idiomatic Rust. Run `cargo clippy --all-targets -- -D warnings` and `cargo test`
before suggesting changes are complete.
```

**`.claude/rules/error-handling.md`:**

```markdown
---
paths:
  - "**/*.rs"
---
- Use `anyhow::Result` for application code, `thiserror` for libraries
- Never use `.unwrap()` in production code — use `?` or `.expect("reason")`
- Return `Result` from all public functions that can fail
```

**`.claude/rules/testing.md`:**

```markdown
---
paths:
  - "**/tests/**"
  - "**/*_test.rs"
---
- Use `#[test]` for unit tests, `tests/` directory for integration
- Use `assert_eq!` with descriptive messages
- Test error cases, not just happy paths
```

**`.claude/rules/unsafe-code.md`** (no paths = always loaded):

```markdown
- Every `unsafe` block must have a `// SAFETY:` comment
- Prefer safe abstractions — only use unsafe when necessary
- Audit all `unsafe` usage before merge
```

**`.claude/skills/release/SKILL.md`:**

```markdown
---
name: release
description: Create a new release
allowed-tools: Bash
---
Run `cargo test && cargo clippy --all-targets -- -D warnings`, bump version in Cargo.toml, create git tag, push.
```

**`.mcp.json`:**

```json
{
  "mcpServers": {
    "github": {
      "type": "http",
      "url": "https://api.githubcopilot.com/mcp/",
      "headers": { "Authorization": "Bearer ${GITHUB_TOKEN}" }
    }
  }
}
```

Every target tool gets this server in its own file, and those files are usually committed: keep secrets in environment variables (`${GITHUB_TOKEN}`), which conforme rewrites to each tool's syntax, never as literal values (`sync` and `check` warn about one, in `args` too). `diff` and `sync --dry-run` print `<redacted>` in its place.

**Setup with pre-commit hook:**

```bash
conforme sync && conforme hook install
# Now every commit runs `conforme check` automatically
```

</details>

<details>
<summary><strong>Go</strong> — Team workflow with CI</summary>

**`.conformerc.toml`:**

```toml
source = "claude"
exclude = ["zed", "kilo"]
generate_agents_md = true
```

**`CLAUDE.md`:**

```markdown
Use idiomatic Go. Run `go test ./...` and `golangci-lint run`
before suggesting changes are complete.
```

**`.claude/rules/error-handling.md`:**

```markdown
---
paths:
  - "**/*.go"
---
- Always check returned errors — never use `_`
- Wrap errors with `fmt.Errorf("context: %w", err)`
- Use sentinel errors for expected cases
```

**`.claude/rules/testing.md`:**

```markdown
---
paths:
  - "**/*_test.go"
---
- Use table-driven tests
- Use `testify/assert` for assertions
- Test both success and error paths
```

**`.claude/rules/api-design.md`:**

```markdown
---
paths:
  - "**/handler/**"
  - "**/api/**"
---
- Use `net/http` or chi router
- Return structured JSON errors
- Log with `slog` (structured logging)
```

**`.claude/skills/build/SKILL.md`:**

```markdown
---
name: build
description: Build and test the project
allowed-tools: Bash
---
Run `go build ./... && go test ./... && golangci-lint run`.
```

**`.claude/agents/db-reviewer.md`:**

```markdown
---
name: db-reviewer
description: Review database migrations and queries
model: sonnet
tools: Read, Bash
---
Review SQL migrations for correctness. Check for missing indexes, N+1 queries, and unsafe migrations.
Run `go test ./internal/db/...` after any migration change.
```

**Setup:**

```bash
conforme sync && conforme hook install
```

**CI (GitHub Actions):**

```yaml
- name: Check AI configs in sync
  run: conforme check
```

</details>

---

## Pre-commit hook

conforme can act as a pre-commit hook (like [Husky](https://github.com/typicode/husky)) to ensure configs stay in sync:

```bash
# Install the git hook
conforme hook install

# Remove it
conforme hook uninstall
```

The hook runs `conforme check` before each commit and blocks the commit if configs are out of sync. It goes where git runs hooks (`git rev-parse --git-path hooks`: a worktree's main repository, `core.hooksPath` such as `.husky`), as a block between `# >>> conforme >>>` and `# <<< conforme <<<` right after the shebang, so an `exit` further down cannot skip it. Installed from a sub-directory of the repository, it checks that directory (`conforme check -C <dir>`). A hook written for another interpreter (node, python) is refused rather than edited, and so is a `core.hooksPath` outside the repository (a global hooks directory): its hook runs in every repository, where `conforme check` would fail commits that have no conforme config. `uninstall` removes the block, and blocks earlier versions appended, and deletes the file only when nothing but a shebang is left.

## CI/CD integration

Add to your CI pipeline:

```yaml
# GitHub Actions
- name: Check AI configs in sync
  run: conforme check
```

Or use the pre-commit hook for local enforcement.

## Manual skill invocation

Manual skills preserve `disable-model-invocation: true` and Codex `agents/openai.yaml` with `policy.allow_implicit_invocation: false` through synchronization. In AGENTS.md, use `<!-- invocation: manual -->` in the skill section. OpenCode 2 reads `disable-model-invocation: true` like its own `metadata.opencode/autoinvoke: false` (https://opencode.ai/docs/skills/): the skill is left out of the model's list and still loads when asked for by name. conforme reads `metadata.opencode/autoinvoke: false` as manual too, but writes only `disable-model-invocation`.

These skills run when explicitly invoked: `verify-providers`. Use `$name` in Codex, `/name` in Claude Code or `@name` in OpenCode.

The skill bundle disables implicit selection in Codex, Claude Code and OpenCode 2. To also keep OpenCode from loading it at all, merge a deny rule into `permissions` in `~/.config/opencode/opencode.json` or the project configuration; retain unrelated permissions:

```json
{
  "permissions": [
    { "action": "skill", "resource": "verify-providers", "effect": "deny" }
  ]
}
```

## License

MIT
