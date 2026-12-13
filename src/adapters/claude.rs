use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{
    rule_file_name, ActivationMode, NormalizedAgent, NormalizedConfig, NormalizedRule,
    NormalizedSkill,
};
use crate::frontmatter;

use crate::skills::parse_frontmatter_tool_list as parse_tool_list;

pub struct ClaudeAdapter;

/// Whether a file is one Claude Code loads as a subagent: strict YAML
/// frontmatter ("YAML that doesn't parse: Claude Code reads no fields from
/// the file, skips it") with a non-empty `name` it accepts and a
/// `description` (a file without `name` is documentation kept beside the
/// agents, one without `description` is skipped).
fn is_claude_agent_file(path: &Path) -> bool {
    crate::config::read_text(path)
        .ok()
        .filter(|content| frontmatter::is_strict_yaml(content))
        .and_then(|content| frontmatter::parse(&content).ok())
        .is_some_and(|(fields, _)| {
            ["name", "description"].iter().all(|key| {
                fields
                    .get(*key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| !v.trim().is_empty())
            }) && fields
                .get("name")
                .and_then(|v| v.as_str())
                .is_some_and(|name| is_claude_agent_name(name.trim()))
        })
}

/// Whether Claude Code (2.1.299+) loads a skill folder or command file or
/// folder of this name. It refuses "a zero-width space or a control
/// character", "a private-use or unassigned character", "a character that
/// changes the direction of the text around it", "a blank other than one
/// plain space between words" and "`<` or `>`"
/// (https://code.claude.com/docs/en/skills). Unassigned code points are not
/// checked: telling them apart needs Unicode tables.
fn claude_loads_name(name: &str) -> bool {
    let refused = |c: char| {
        c.is_control()
            || matches!(c, '<' | '>')
            // zero-width and invisible format characters
            || matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}' | '\u{00AD}')
            // direction marks, embeddings, overrides and isolates
            || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
            // private use
            || matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFF}')
            || (c.is_whitespace() && c != ' ')
    };
    !name.chars().any(refused)
        && !name.starts_with(' ')
        && !name.ends_with(' ')
        && !name.contains("  ")
}

/// Claude Code skips a subagent whose `name` "starts with `-`, contains `:`,
/// or is longer than 256 characters".
fn is_claude_agent_name(name: &str) -> bool {
    !name.starts_with('-') && !name.contains(':') && name.chars().count() <= 256
}

/// Resolve the project instruction file.
///
/// Claude Code accepts a project `CLAUDE.md` at either `./CLAUDE.md` or
/// `./.claude/CLAUDE.md`. conforme uses the root file by default, but honours an
/// existing `.claude/CLAUDE.md` when no root file is present — otherwise reading
/// such a project as the sync source lost the instructions entirely, and writing
/// to it created a second instruction file that Claude Code would load on top of
/// the first.
/// The commands in `commands_dir` (`.claude/commands/`, or a plugin bundle's
/// `commands/`), read as skills, `**/*.md` in any depth. A nested command is
/// namespaced by its folders: `frontend/component.md` is
/// `/frontend:component`. A command named like one of `skills` is left out:
/// Claude Code runs the skill.
pub(crate) fn read_commands_in(
    commands_dir: &Path,
    skills: &[NormalizedSkill],
) -> Result<Vec<NormalizedSkill>> {
    let mut commands: Vec<NormalizedSkill> = Vec::new();
    let mut command_paths = crate::adapters::collect_rule_files(commands_dir, "md")?;
    command_paths.sort();
    for path in command_paths {
        let parts: Vec<String> = path
            .strip_prefix(commands_dir)
            .unwrap_or(&path)
            .with_extension("")
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        if !parts.iter().all(|part| claude_loads_name(part)) {
            continue;
        }
        let (fields, body) = frontmatter::read(&path)?;
        let name = parts.join(":");
        if skills.iter().chain(&commands).any(|s| s.name == name) {
            continue;
        }
        let description = fields
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let allowed_tools = parse_tool_list(fields.get("allowed-tools"));
        commands.push(NormalizedSkill {
            name,
            description,
            content: body.trim().to_string(),
            allowed_tools,
            manual_invocation: fields
                .get("disable-model-invocation")
                .and_then(crate::skills::yaml_flag)
                == Some(true),
            files: Default::default(),
        });
    }
    Ok(commands)
}

/// The subagents in `agents_dir` (`.claude/agents/`, or a plugin bundle's
/// `agents/`), read recursively.
pub(crate) fn read_agents_in(agents_dir: &Path) -> Result<Vec<NormalizedAgent>> {
    let mut agents = Vec::new();
    for path in crate::adapters::collect_rule_files(agents_dir, "md")? {
        let content = crate::config::read_text(&path)?;
        // Claude Code skips an agent whose frontmatter is not YAML.
        if !frontmatter::is_strict_yaml(&content) {
            continue;
        }
        let (fields, body) = frontmatter::parse(&content)
            .with_context(|| format!("failed to parse the frontmatter of {}", path.display()))?;
        // Claude Code treats a file without `name` as documentation kept
        // beside the agents (a README), and skips one without `description`
        // or with a `name` it refuses; none is an agent to propagate.
        let field = |key: &str| {
            fields
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let (Some(name), Some(description)) = (field("name"), field("description")) else {
            continue;
        };
        if !is_claude_agent_name(&name) {
            continue;
        }
        let text = |key: &str| {
            fields
                .get(key)
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        };
        agents.push(NormalizedAgent {
            name,
            description,
            content: body.trim().to_string(),
            model: text("model"),
            tools: parse_tool_list(fields.get("tools")),
            color: text("color"),
            permission_mode: text("permissionMode"),
        });
    }
    Ok(agents)
}

/// The subagents of a Claude Code plugin bundle (`agents/`), which load
/// where a project's would be skipped: the name "comes from the frontmatter
/// `name` field, or from the file name when that field is missing", and an
/// agent whose "frontmatter doesn't parse" "still loads with every field
/// ignored. It's named after the file, and its description reads `Agent from
/// my-plugin plugin`"; `permissionMode` is ignored there
/// (https://code.claude.com/docs/en/plugins/components.md).
pub(crate) fn read_plugin_agents_in(
    agents_dir: &Path,
    plugin: &str,
) -> Result<Vec<NormalizedAgent>> {
    let mut agents = Vec::new();
    for path in crate::adapters::collect_rule_files(agents_dir, "md")? {
        let content = crate::config::read_text(&path)?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fallback = format!("Agent from {plugin} plugin");
        let parsed = frontmatter::is_strict_yaml(&content)
            .then(|| frontmatter::parse(&content).ok())
            .flatten();
        let Some((fields, body)) = parsed else {
            agents.push(NormalizedAgent {
                name: stem,
                description: fallback,
                content: body_after_frontmatter(&content).trim().to_string(),
                ..Default::default()
            });
            continue;
        };
        let text = |key: &str| {
            fields
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        agents.push(NormalizedAgent {
            name: text("name")
                .filter(|n| n.chars().count() <= 256 && is_claude_agent_name(n))
                .unwrap_or(stem),
            description: text("description").unwrap_or(fallback),
            content: body.trim().to_string(),
            model: text("model"),
            tools: parse_tool_list(fields.get("tools")),
            color: text("color"),
            permission_mode: None,
        });
    }
    Ok(agents)
}

/// The text after a `---` frontmatter block, or all of it when there is none.
fn body_after_frontmatter(content: &str) -> &str {
    let Some(rest) = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    else {
        return content;
    };
    match rest.find("\n---") {
        Some(end) => {
            let after = &rest[end + 4..];
            after.split_once('\n').map_or("", |(_, body)| body)
        }
        None => content,
    }
}

/// The project's `enabledPlugins` (`.claude/settings.json`): plugin id
/// (`<name>@<marketplace>`) to on or off. An unreadable file reads as none.
fn enabled_plugins(project_root: &Path) -> BTreeMap<String, bool> {
    let path = project_root.join(".claude").join("settings.json");
    crate::config::read_text(&path)
        .ok()
        .and_then(|text| crate::json_settings::parse_jsonc(&text).ok())
        .and_then(|settings| settings.get("enabledPlugins").cloned())
        .and_then(|map| map.as_object().cloned())
        .map(|map| {
            map.into_iter()
                .filter_map(|(id, on)| on.as_bool().map(|on| (id, on)))
                .collect()
        })
        .unwrap_or_default()
}

fn claude_md_path(project_root: &Path) -> PathBuf {
    let root = project_root.join("CLAUDE.md");
    if root.exists() {
        return root;
    }
    let nested = project_root.join(".claude").join("CLAUDE.md");
    if nested.exists() {
        return nested;
    }
    root
}

/// `AGENTS.md` files Claude Code loads when the project has no `CLAUDE.md`,
/// `.claude/CLAUDE.md` nor `CLAUDE.local.md`.
const AGENTS_MD_FALLBACKS: &[&str] = &["AGENTS.md", ".claude/AGENTS.md"];

/// Whether Claude Code reads `AGENTS.md` in this project: no `CLAUDE.md`
/// exists, and an `AGENTS.md` does. A personal `CLAUDE.local.md` also turns
/// Claude Code's fallback off, but conforme never reads that file: the shared
/// `AGENTS.md` stays the source rather than being regenerated over.
fn reads_agents_md_fallback(project_root: &Path) -> bool {
    let no_claude_md = ["CLAUDE.md", ".claude/CLAUDE.md"]
        .iter()
        .all(|name| !project_root.join(name).exists());
    no_claude_md
        && AGENTS_MD_FALLBACKS
            .iter()
            .any(|name| project_root.join(name).is_file())
}

/// Names of Claude Code's built-in MCP servers: "If your configuration defines
/// a server with a reserved name, Claude Code skips it at load time"
/// (https://code.claude.com/docs/en/mcp, which says "including": the list may
/// be longer).
const RESERVED_MCP_SERVER_NAMES: &[&str] = &[
    "workspace",
    "claude-in-chrome",
    "computer-use",
    "Claude Preview",
    "Claude Browser",
];

/// Variables Claude Code "reads ... as empty rather than expanding them" in a
/// remote server's `url` and `headers`, a `:-default` included
/// (https://code.claude.com/docs/en/mcp, which gives these as examples).
const EMPTIED_CREDENTIAL_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "AWS_BEARER_TOKEN_BEDROCK",
    "HTTPS_PROXY",
    "NPM_TOKEN",
];

impl AiToolAdapter for ClaudeAdapter {
    /// MCP servers Claude Code will not use as written.
    fn tool_warnings(&self, project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        let mut warnings =
            crate::plugins::bundle_warnings(project_root, config, &crate::plugins::CLAUDE_PLUGINS);
        // Claude Code 2.1.340 skips a skill or agent whose frontmatter is over
        // 64 KB (`skills::CLAUDE_FRONTMATTER_LIMIT`), its plugins' included.
        let mut oversized =
            crate::skills::claude_oversized_frontmatter(&config.skills, &config.agents, "");
        for plugin in &config.plugins {
            oversized.extend(crate::skills::claude_oversized_frontmatter(
                &plugin.skills,
                &plugin.agents,
                &format!("plugin {} ", plugin.name),
            ));
        }
        if !oversized.is_empty() {
            warnings.push(format!(
                "Claude Code does not load a skill or agent whose frontmatter is over 64 KB: {}",
                oversized.join(", ")
            ));
        }
        for server in &config.mcp_servers {
            if RESERVED_MCP_SERVER_NAMES.contains(&server.name.as_str()) {
                warnings.push(format!(
                    "MCP server {}: Claude Code reserves that name and skips the server; rename it \
                     in the source",
                    server.name
                ));
            }
            if matches!(server.transport, crate::config::McpTransport::Stdio { .. }) {
                continue;
            }
            let strings = crate::mcp::server_strings(server);
            for var in EMPTIED_CREDENTIAL_VARS {
                let (plain, with_default) = (format!("${{{var}}}"), format!("${{{var}:-"));
                if strings
                    .iter()
                    .any(|(_, s)| s.contains(&plain) || s.contains(&with_default))
                {
                    warnings.push(format!(
                        "MCP server {}: Claude Code reads ${{{var}}} as empty in a remote server's \
                         url and headers; copy it into a variable with a name of your own and \
                         reference that",
                        server.name
                    ));
                }
            }
        }
        warnings
    }

    fn name(&self) -> &str {
        "Claude Code"
    }

    fn id(&self) -> &str {
        "claude"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join("CLAUDE.md").exists() || project_root.join(".claude").is_dir()
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: true,
            skills: true,
            agents: true,
            mcp: true,
        }
    }

    /// `.mcp.json` is merged, not owned: it also holds per-server settings
    /// conforme never writes, and Copilot CLI reads it too.
    /// `.mcp.json` and `.claude/settings.json` (`enabledPlugins`,
    /// `extraKnownMarketplaces`) hold the user's own entries and settings.
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".mcp.json")) || path.ends_with(Path::new(".claude/settings.json"))
    }

    fn holds_hooks(&self) -> Result<(), &'static str> {
        Ok(())
    }

    fn holds_plugin_refs(&self) -> bool {
        true
    }

    fn reads_agents_md(&self, project_root: &Path) -> bool {
        reads_agents_md_fallback(project_root)
    }

    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        if reads_agents_md_fallback(project_root) {
            AGENTS_MD_FALLBACKS
                .iter()
                .map(|name| project_root.join(name))
                .filter(|path| path.is_file())
                .collect()
        } else {
            let claude_md = claude_md_path(project_root);
            if claude_md.is_file() {
                vec![claude_md]
            } else {
                Vec::new()
            }
        }
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::files(project_root.join(".claude").join("rules"), ".md").recursive(),
            ManagedDir::subdirs(project_root.join(".claude").join("skills")),
            // A `.md` without `name` and `description` there is not an agent
            // Claude Code loads (a README, a draft), so it is never one of
            // conforme's orphans.
            ManagedDir::files_except(project_root.join(".claude").join("agents"), ".md", |path| {
                !is_claude_agent_file(path)
            })
            .recursive(),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let claude_md = claude_md_path(project_root);
        let instructions = if claude_md.exists() {
            crate::config::read_text(&claude_md)?.trim().to_string()
        } else {
            String::new()
        };

        let mut rules = Vec::new();
        let rules_dir = project_root.join(".claude").join("rules");
        // `.claude/rules/` is discovered recursively by Claude Code.
        for path in crate::adapters::collect_rule_files(&rules_dir, "md")? {
            let content = crate::config::read_text(&path)?;
            let (fields, body) = frontmatter::parse(&content).with_context(|| {
                format!("failed to parse the frontmatter of {}", path.display())
            })?;
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            // `paths` is a YAML list or a comma-separated string; a rule
            // without it always loads, and so does one whose frontmatter is
            // not YAML (`paths: **/*.ts`): "If the YAML between the markers
            // doesn't parse, Claude Code ignores the frontmatter and loads
            // the rule as if it had no `paths`"
            // (https://code.claude.com/docs/en/memory).
            // Brace groups (`src/**/*.{ts,tsx}`, the form Claude Code
            // recommends) keep their inner commas.
            let strict = frontmatter::is_strict_yaml(&content);
            let globs = if strict {
                crate::config::yaml_globs(fields.get("paths"))
            } else {
                Vec::new()
            };
            let activation = if globs.is_empty() {
                ActivationMode::Always
            } else {
                ActivationMode::GlobMatch(globs)
            };

            rules.push(NormalizedRule {
                name,
                content: body.trim().to_string(),
                activation,
            });
        }

        // Read skills from .claude/skills/<name>/SKILL.md
        let mut skills = crate::skills::read_skills_from_dir_where(
            &project_root.join(".claude").join("skills"),
            claude_loads_name,
        )?;

        // Read commands from .claude/commands/**/*.md (mapped to skills for
        // cross-tool sync).
        let commands = read_commands_in(&project_root.join(".claude").join("commands"), &skills)?;
        skills.extend(commands);

        // Read agents from .claude/agents/**/*.md — Claude Code scans the
        // agents directory recursively, like the rules directory.
        let agents = read_agents_in(&project_root.join(".claude").join("agents"))?;

        // Read MCP servers from .mcp.json
        let mut mcp_servers = Vec::new();
        let mcp_path = project_root.join(".mcp.json");
        if mcp_path.exists() {
            let mcp_content = crate::config::read_text(&mcp_path)?;
            mcp_servers = crate::mcp::CLAUDE_SHAPE.read_file(&mcp_content)?;
        }

        // Plugin bundles in .claude/skills/<plugin>/ (`<plugin>@skills-dir`),
        // switched on or off by the project's `enabledPlugins`.
        let enabled_plugins = enabled_plugins(project_root);
        let plugins =
            crate::plugins::read_plugins(project_root, &crate::plugins::CLAUDE_PLUGINS, &|name| {
                enabled_plugins.get(&format!("{name}@skills-dir")).copied()
            })?;

        // Plugins enabled from a marketplace, and the marketplaces declared.
        let (plugin_refs, marketplaces) =
            crate::marketplaces::read_settings_file(&project_root.join(".claude/settings.json"));

        let config = NormalizedConfig {
            instructions,
            rules,
            skills,
            agents,
            mcp_servers,
            plugins,
            plugin_refs,
            marketplaces,
            hooks: crate::marketplaces::read_settings_hooks(
                &project_root.join(".claude").join("settings.json"),
                crate::hooks::read_claude,
            ),
        };
        if !reads_agents_md_fallback(project_root) {
            return Ok(config);
        }
        // Without CLAUDE.md, Claude Code loads AGENTS.md: its `## Rule:`
        // sections join `.claude/rules/`, whose files win on a name clash.
        let claude_rules = config.rules.clone();
        // Claude Code loads both files, the root one first.
        let files: Vec<PathBuf> = AGENTS_MD_FALLBACKS
            .iter()
            .map(|name| project_root.join(name))
            .collect();
        let mut config = crate::markdown::read_agents_md_files(&files, config)?;
        config
            .rules
            .retain(|r| !claude_rules.iter().any(|c| c.name == r.name));
        config.rules.extend(claude_rules);
        Ok(config)
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        let mut files = Vec::new();

        let claude_md = claude_md_path(project_root);
        let mut claude_content = config.instructions.clone();

        let mut rule_files: Vec<(&NormalizedRule, String)> = Vec::new();
        for rule in &config.rules {
            match &rule.activation {
                ActivationMode::Always => {
                    crate::adapters::push_inline_rule(&mut claude_content, rule);
                }
                _ => {
                    let filename = format!("{}.md", rule_file_name(&rule.name));
                    rule_files.push((rule, filename));
                }
            }
        }

        // No blank CLAUDE.md for a config with neither instructions nor
        // always-on rules; the other outputs below stand on their own.
        let claude_content = claude_content.trim();
        if !claude_content.is_empty() {
            files.push((claude_md, format!("{}\n", claude_content)));
        }

        if !rule_files.is_empty() {
            let rules_dir = project_root.join(".claude").join("rules");
            for (rule, filename) in rule_files {
                let mut fields = BTreeMap::new();
                if let ActivationMode::GlobMatch(globs) = &rule.activation {
                    let yaml_globs: Vec<serde_norway::Value> = globs
                        .iter()
                        .map(|g| serde_norway::Value::String(g.clone()))
                        .collect();
                    fields.insert(
                        "paths".to_string(),
                        serde_norway::Value::Sequence(yaml_globs),
                    );
                }

                let content = frontmatter::serialize(&fields, &format!("{}\n", rule.content))?;
                files.push((rules_dir.join(filename), content));
            }
        }

        // Generate skills as .claude/skills/<name>/SKILL.md
        files.extend(crate::skills::generate_skills(
            project_root,
            &config.skills,
            &crate::skills::CLAUDE_SKILLS,
        )?);

        // Generate subagents as .claude/agents/<name>.md
        files.extend(crate::skills::generate_claude_agents(
            project_root,
            &config.agents,
        )?);

        // Merge MCP servers into .mcp.json. Per-server keys conforme never
        // writes (`oauth`, `headersHelper`, `timeout`, …) survive a sync.
        files.extend(crate::json_settings::server_settings_file(
            &project_root.join(".mcp.json"),
            "mcpServers",
            crate::mcp::CLAUDE_SHAPE.build(&config.mcp_servers),
            &crate::mcp::CLAUDE_SHAPE.owned_keys(),
            &[],
        )?);

        // Plugin bundles as .claude/skills/<plugin>/.claude-plugin/plugin.json.
        files.extend(crate::plugins::generate_plugins(
            project_root,
            &config.plugins,
            &crate::plugins::CLAUDE_PLUGINS,
        )?);
        // Marketplace plugins, merged into .claude/settings.json.
        files.extend(crate::marketplaces::settings_file(
            &project_root.join(".claude").join("settings.json"),
            config,
            crate::marketplaces::claude_hooks,
        )?);

        Ok(files)
    }

    fn plugin_shape(&self) -> Option<&'static crate::plugins::PluginShape> {
        Some(&crate::plugins::CLAUDE_PLUGINS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        ActivationMode, McpTransport, NormalizedAgent, NormalizedConfig, NormalizedMcpServer,
        NormalizedRule, NormalizedSkill,
    };
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Claude Code 2.1.340 does not load "skills, commands, and agents from
    /// a project or plugin" whose frontmatter is over 64 KB
    /// (https://code.claude.com/docs/en/changelog): `warnings` names each,
    /// in the project and in a plugin bundle, and nothing at the limit.
    #[test]
    fn test_warns_about_frontmatter_over_64_kb() {
        let big = "x".repeat(70_000);
        let skill = |name: &str, description: &str| NormalizedSkill {
            name: name.to_string(),
            description: description.to_string(),
            content: "Body.".to_string(),
            ..Default::default()
        };
        let config = NormalizedConfig {
            skills: vec![skill("huge", &big), skill("small", "Small")],
            agents: vec![NormalizedAgent {
                name: "wordy".to_string(),
                description: big.clone(),
                content: "Review.".to_string(),
                ..Default::default()
            }],
            plugins: vec![crate::config::NormalizedPlugin {
                name: "kit".to_string(),
                skills: vec![skill("packed", &big)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let tmp = tempfile::tempdir().unwrap();
        let warnings = ClaudeAdapter.warnings(tmp.path(), &config);
        let expected = "Claude Code does not load a skill or agent whose frontmatter is over \
                        64 KB: skill huge (70024 bytes), agent wordy (70025 bytes), plugin kit \
                        skill packed (70026 bytes)";
        assert!(warnings.iter().any(|w| w == expected), "{warnings:?}");

        // `description: ` plus `name: s` and a line break: exactly 64 KiB.
        let fits = "y".repeat(crate::skills::CLAUDE_FRONTMATTER_LIMIT - 21);
        let config = NormalizedConfig {
            skills: vec![skill("s", &fits)],
            ..Default::default()
        };
        let warnings = ClaudeAdapter.warnings(tmp.path(), &config);
        assert!(
            warnings.iter().all(|w| !w.contains("64 KB")),
            "{warnings:?}"
        );
    }

    fn test_config() -> NormalizedConfig {
        NormalizedConfig {
            instructions: "Be helpful.".to_string(),
            rules: vec![
                NormalizedRule {
                    name: "TypeScript".to_string(),
                    content: "Use strict mode.".to_string(),
                    activation: ActivationMode::Always,
                },
                NormalizedRule {
                    name: "API Rules".to_string(),
                    content: "Follow REST.".to_string(),
                    activation: ActivationMode::GlobMatch(vec!["src/api/**".to_string()]),
                },
                NormalizedRule {
                    name: "Smart Rule".to_string(),
                    content: "Decide wisely.".to_string(),
                    activation: ActivationMode::AgentDecision {
                        description: "API context".to_string(),
                    },
                },
                NormalizedRule {
                    name: "Manual Rule".to_string(),
                    content: "Only when asked.".to_string(),
                    activation: ActivationMode::Manual,
                },
            ],
            skills: vec![],
            mcp_servers: vec![],
            agents: vec![],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        }
    }

    #[test]
    fn test_generate_instructions_only() {
        let adapter = ClaudeAdapter;
        let config = NormalizedConfig {
            instructions: "Be helpful.".to_string(),
            rules: vec![],
            skills: vec![],
            mcp_servers: vec![],
            agents: vec![],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        };
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        assert_eq!(files.len(), 1);
        assert!(files[0].0.ends_with("CLAUDE.md"));
        assert!(files[0].1.contains("Be helpful."));
    }

    #[test]
    fn test_generate_with_always_rules() {
        let adapter = ClaudeAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        // The CLAUDE.md file should contain the always rule inlined
        let claude_md = files
            .iter()
            .find(|(p, _)| p.ends_with("CLAUDE.md"))
            .unwrap();
        assert!(claude_md.1.contains("## TypeScript"));
        assert!(claude_md.1.contains("Use strict mode."));
    }

    #[test]
    fn test_generate_with_glob_rules() {
        let adapter = ClaudeAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        // Glob rules go to .claude/rules/<name>.md with paths: frontmatter
        let api_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("api-rules.md"))
            .unwrap();
        assert!(api_rule
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".claude/rules/api-rules.md"));
        assert!(api_rule.1.contains("paths:"));
        assert!(api_rule.1.contains("src/api/**"));
        assert!(api_rule.1.contains("Follow REST."));
    }

    #[test]
    fn test_generate_with_skills() {
        let adapter = ClaudeAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![],
            skills: vec![NormalizedSkill {
                name: "deploy".to_string(),
                description: "Deploy app".to_string(),
                content: "Run deploy.".to_string(),
                allowed_tools: vec!["Bash".to_string()],
                ..Default::default()
            }],
            mcp_servers: vec![],
            agents: vec![],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        };
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let skill_file = files.iter().find(|(p, _)| p.ends_with("SKILL.md")).unwrap();
        assert!(skill_file
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".claude/skills/deploy/SKILL.md"));
        assert!(skill_file.1.contains("name: deploy"));
        assert!(skill_file.1.contains("description: Deploy app"));
        assert!(skill_file.1.contains("allowed-tools: Bash"));
        assert!(skill_file.1.contains("Run deploy."));
    }

    #[test]
    fn test_generate_with_agents() {
        let adapter = ClaudeAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![],
            skills: vec![],
            mcp_servers: vec![],
            agents: vec![NormalizedAgent {
                name: "reviewer".to_string(),
                description: "Code review".to_string(),
                content: "Review code.".to_string(),
                model: Some("gpt-4o".to_string()),
                tools: vec!["codebase".to_string()],
                ..Default::default()
            }],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        };
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let agent_file = files
            .iter()
            .find(|(p, _)| {
                p.to_string_lossy()
                    .replace('\\', "/")
                    .contains(".claude/agents/")
            })
            .unwrap();
        assert!(agent_file.0.ends_with("reviewer.md"));
        assert!(agent_file.1.contains("description: Code review"));
        assert!(agent_file.1.contains("Review code."));
        // A Copilot tool name is translated (an unresolvable list makes Claude
        // Code refuse to launch the agent) and another vendor's model is left
        // out.
        assert!(agent_file.1.contains("tools: Grep\n"), "{}", agent_file.1);
        assert!(!agent_file.1.contains("model:"), "{}", agent_file.1);
    }

    #[test]
    fn test_agent_tools_from_other_hosts_are_translated() {
        let config = NormalizedConfig {
            agents: vec![NormalizedAgent {
                name: "reviewer".to_string(),
                description: "Review".to_string(),
                model: Some("opus".to_string()),
                tools: vec![
                    "read_file".to_string(),
                    "run_shell_command".to_string(),
                    "mcp_github_list_issues".to_string(),
                    "@slack".to_string(),
                    "Agent(worker)".to_string(),
                    "githubRepo".to_string(),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = ClaudeAdapter.generate(Path::new("/r"), &config).unwrap();
        assert!(
            files[0].1.contains(
                "tools: Read, Bash, mcp__github__list_issues, mcp__slack, Agent(worker)\n"
            ),
            "{}",
            files[0].1
        );
        assert!(files[0].1.contains("model: opus\n"));
    }

    #[test]
    fn test_read_skips_agent_docs_and_reads_nested_commands() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".claude/agents")).unwrap();
        std::fs::write(root.join(".claude/agents/README.md"), "# Our agents\n").unwrap();
        std::fs::write(
            root.join(".claude/agents/draft.md"),
            "---\nname: draft\n---\nNo description.\n",
        )
        .unwrap();
        std::fs::write(
            root.join(".claude/agents/reviewer.md"),
            "---\nname: reviewer\ndescription: Review\n---\nReview.\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join(".claude/commands/frontend")).unwrap();
        std::fs::write(
            root.join(".claude/commands/frontend/component.md"),
            "---\ndescription: Make a component\n---\nBuild it.\n",
        )
        .unwrap();

        let config = ClaudeAdapter.read(root).unwrap();
        let agents: Vec<_> = config.agents.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(agents, vec!["reviewer"]);
        assert_eq!(config.skills[0].name, "frontend:component");

        // Orphan cleanup keeps the README: it is not an agent.
        let generated = ClaudeAdapter
            .generate(root, &NormalizedConfig::default())
            .unwrap();
        let cleaned =
            crate::adapters::clean_orphans(&ClaudeAdapter.managed_directories(root), &generated)
                .unwrap();
        assert!(root.join(".claude/agents/README.md").exists());
        assert!(cleaned.contains(&root.join(".claude/agents/reviewer.md")));
    }

    #[test]
    fn test_read_skips_skills_and_commands_whose_name_claude_code_refuses() {
        // "A custom command or skill doesn't load when Claude Code refuses its
        // directory or file name" (https://code.claude.com/docs/en/skills).
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for dir in ["good", "zero\u{200b}width", "no\u{a0}break"] {
            let skill = root.join(".claude/skills").join(dir);
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(
                skill.join("SKILL.md"),
                "---\ndescription: A skill\n---\nDo it.\n",
            )
            .unwrap();
        }
        std::fs::create_dir_all(root.join(".claude/commands/team\u{202e}x")).unwrap();
        std::fs::write(
            root.join(".claude/commands/team\u{202e}x/run.md"),
            "---\ndescription: Run\n---\nRun it.\n",
        )
        .unwrap();
        std::fs::write(
            root.join(".claude/commands/lint.md"),
            "---\ndescription: Lint\n---\nLint it.\n",
        )
        .unwrap();

        let config = ClaudeAdapter.read(root).unwrap();
        let names: Vec<_> = config.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["good", "lint"]);
    }

    #[test]
    fn test_read_paths_string_keeps_brace_groups() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".claude/rules")).unwrap();
        std::fs::write(
            tmp.path().join(".claude/rules/ts.md"),
            "---\npaths: \"src/**/*.{ts,tsx}, lib/**\"\n---\nTS.\n",
        )
        .unwrap();
        let config = ClaudeAdapter.read(tmp.path()).unwrap();
        assert_eq!(
            config.rules[0].activation,
            ActivationMode::GlobMatch(vec!["src/**/*.{ts,tsx}".into(), "lib/**".into()])
        );
    }

    #[test]
    fn test_read_rule_whose_frontmatter_is_not_yaml_always_loads() {
        // `paths: **/*.ts` is not YAML (`*` starts an alias): Claude Code
        // ignores the block and loads the rule as if it had no `paths`.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".claude/rules")).unwrap();
        std::fs::write(
            tmp.path().join(".claude/rules/ts.md"),
            "---\npaths: **/*.ts\n---\nTS.\n",
        )
        .unwrap();
        let config = ClaudeAdapter.read(tmp.path()).unwrap();
        assert_eq!(config.rules[0].activation, ActivationMode::Always);
        assert_eq!(config.rules[0].content, "TS.");
    }

    #[test]
    fn test_generate_with_mcp() {
        let adapter = ClaudeAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![],
            skills: vec![],
            mcp_servers: vec![NormalizedMcpServer {
                name: "test-server".to_string(),
                transport: McpTransport::Stdio {
                    command: "npx".to_string(),
                    args: vec!["-y".to_string(), "@test/server".to_string()],
                },
                env: BTreeMap::new(),
            }],
            agents: vec![],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        };
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let mcp_file = files
            .iter()
            .find(|(p, _)| p.ends_with(".mcp.json"))
            .unwrap();
        assert!(mcp_file.1.contains("mcpServers"));
        assert!(mcp_file.1.contains("test-server"));
        assert!(mcp_file.1.contains("npx"));
        assert!(mcp_file.1.contains("@test/server"));
    }

    #[test]
    fn test_generate_empty_config() {
        let adapter = ClaudeAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![],
            skills: vec![],
            mcp_servers: vec![],
            agents: vec![],
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        };
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        // No blank CLAUDE.md is dropped into the project for an empty config.
        assert!(files.is_empty());
    }
}
