use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{
    join_flat_globs, rule_file_name, sanitize_name, ActivationMode, NormalizedConfig,
    NormalizedRule,
};
use crate::frontmatter;

pub struct GrokAdapter;

/// A terminal-native project subagent with one of these names would replace
/// a built-in role (https://docs.grok.com/build/features/subagents).
fn is_terminal_builtin(name: &str) -> bool {
    matches!(
        sanitize_name(name).as_str(),
        "general-purpose" | "explore" | "plan"
    )
}

/// A user's existing terminal built-in override is not ours to overwrite or
/// remove. Protect both the filename and an explicitly named role.
fn is_terminal_builtin_override(path: &Path) -> bool {
    path.file_stem()
        .is_some_and(|stem| is_terminal_builtin(&stem.to_string_lossy()))
        || frontmatter::read(path).ok().is_some_and(|(fields, _)| {
            fields
                .get("name")
                .and_then(|v| v.as_str())
                .is_some_and(is_terminal_builtin)
        })
}

impl AiToolAdapter for GrokAdapter {
    fn tool_warnings(&self, project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        let mut warnings = crate::mcp::env_ref_losses(
            &config.mcp_servers,
            crate::mcp::EnvRefStyle::EnvColon,
            true,
            "Grok Build",
        );
        for agent in &config.agents {
            let path = project_root
                .join(".grok/agents")
                .join(format!("{}.md", sanitize_name(&agent.name)));
            if is_terminal_builtin_override(&path) {
                warnings.push(format!(
                    "agent {} is not written to .grok/agents/: it would replace a Grok Build Terminal UI built-in agent or its existing override",
                    agent.name
                ));
            }
        }
        warnings
    }

    fn name(&self) -> &str {
        "Grok Build"
    }

    fn id(&self) -> &str {
        "grok"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join(".cursor").is_dir()
            || project_root.join(".cursorrules").exists()
            || project_root.join(".grok/agents").is_dir()
    }

    /// Grok Build loads Claude Code's hooks itself ("Include Third-Party Plugins, Skills,
    /// and Other Configs", on by default: https://docs.grok.com/build/agents-window/reference/third-party-hooks).
    fn holds_hooks(&self) -> Result<(), &'static str> {
        Err("it loads Claude Code's .claude/settings.json hooks itself; its own .cursor/hooks.json is not written")
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: true,
            skills: true,
            agents: true,
            mcp: true,
        }
    }

    /// `.cursor/mcp.json` is merged, not owned (see `generate`).
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".cursor/mcp.json"))
    }

    fn source_files(&self, project_root: &Path) -> Vec<std::path::PathBuf> {
        crate::adapters::first_existing_file(project_root, &[".cursorrules"])
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::files(project_root.join(".cursor").join("rules"), ".mdc").recursive(),
            ManagedDir::files(project_root.join(".cursor").join("agents"), ".md"),
            ManagedDir::files_except(
                project_root.join(".grok/agents"),
                ".md",
                is_terminal_builtin_override,
            ),
            ManagedDir::subdirs(project_root.join(".cursor").join("skills")).recursive(),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let mut instructions = String::new();
        let mut rules = Vec::new();

        let rules_dir = project_root.join(".cursor").join("rules");
        // Grok Build documents that `.cursor/rules/` may be organised in
        // subdirectories, so the scan has to recurse.
        for path in crate::adapters::collect_rule_files(&rules_dir, "mdc")? {
            let (fields, body) = frontmatter::read(&path)?;
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            let activation = parse_cursor_activation(&fields);

            if crate::adapters::is_instructions_file(&rules_dir, &path, &name, &activation) {
                instructions = body.trim().to_string();
            } else {
                rules.push(NormalizedRule {
                    name,
                    content: body.trim().to_string(),
                    activation,
                });
            }
        }

        // Grok Build still loads the legacy root `.cursorrules` as an
        // always-applied rule next to `.cursor/rules/`.
        let cursorrules = project_root.join(".cursorrules");
        if cursorrules.is_file() {
            let legacy = crate::config::read_text(&cursorrules)?.trim().to_string();
            if !legacy.is_empty() {
                instructions = if instructions.is_empty() {
                    legacy
                } else {
                    format!("{instructions}\n\n{legacy}")
                };
            }
        }

        // Both surfaces use Markdown subagents but discover different roots.
        // Read the Agents Window copy first; the terminal-native root adds
        // roles not already defined there.
        let mut agents = crate::skills::read_agents_from_dir(
            &project_root.join(".cursor").join("agents"),
            false,
        )?;
        let desktop_names: std::collections::BTreeSet<_> =
            agents.iter().map(|agent| agent.name.clone()).collect();
        agents.extend(
            crate::skills::read_agents_from_dir(&project_root.join(".grok/agents"), false)?
                .into_iter()
                .filter(|agent| !desktop_names.contains(&agent.name)),
        );

        // Read MCP servers from .cursor/mcp.json
        let mut mcp_servers = Vec::new();
        let mcp_path = project_root.join(".cursor").join("mcp.json");
        if mcp_path.exists() {
            let mcp_content = crate::config::read_text(&mcp_path)?;
            mcp_servers = crate::mcp::CURSOR_SHAPE.read_file(&mcp_content)?;
        }

        // Read skills from .cursor/skills/**/SKILL.md (Grok Build walks the
        // skills root recursively).
        let skills = crate::skills::read_skills_recursive(
            &project_root.join(".cursor").join("skills"),
            crate::skills::UNBOUNDED_SKILL_DEPTH,
        )?;

        Ok(NormalizedConfig {
            instructions,
            rules,
            skills,
            agents,
            mcp_servers,
            plugins: Vec::new(),
            plugin_refs: Vec::new(),
            marketplaces: Vec::new(),
            hooks: Vec::new(),
        })
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        let rules_dir = project_root.join(".cursor").join("rules");
        let mut files = Vec::new();

        if !config.instructions.is_empty() {
            let mut fields = BTreeMap::new();
            fields.insert("alwaysApply".to_string(), serde_norway::Value::Bool(true));
            let content = frontmatter::serialize(&fields, &format!("{}\n", config.instructions))?;
            files.push((rules_dir.join("general.mdc"), content));
        }

        for rule in &config.rules {
            let filename = format!("{}.mdc", rule_file_name(&rule.name));
            let fields = build_cursor_fields(rule);
            let content = frontmatter::serialize(&fields, &format!("{}\n", rule.content))?;
            files.push((rules_dir.join(filename), content));
        }

        // Generate skills as .cursor/skills/<name>/SKILL.md
        if !config.skills.is_empty() {
            files.extend(crate::skills::generate_skills(
                project_root,
                &config.skills,
                &crate::skills::CURSOR_SKILLS,
            )?);
        }

        // Unified Grok Build CLI 2.0.13 discovers terminal-native agents in
        // .grok/agents, not .cursor/agents (which the Agents Window loads).
        // The same minimal Markdown frontmatter is accepted in both roots.
        for (path, content) in crate::skills::generate_cursor_agents(project_root, &config.agents)?
        {
            if let Some(filename) = path.file_name() {
                let terminal_path = project_root.join(".grok/agents").join(filename);
                if !is_terminal_builtin_override(&terminal_path) {
                    files.push((terminal_path, content.clone()));
                }
            }
            files.push((path, content));
        }

        // Merge MCP servers into .cursor/mcp.json. Per-server keys conforme
        // never writes (`auth`, `envFile`, …) survive a sync.
        files.extend(crate::json_settings::server_settings_file(
            &project_root.join(".cursor").join("mcp.json"),
            "mcpServers",
            crate::mcp::CURSOR_SHAPE.build(&config.mcp_servers),
            &crate::mcp::CURSOR_SHAPE.owned_keys(),
            &[],
        )?);

        Ok(files)
    }
}

fn parse_cursor_activation(fields: &BTreeMap<String, serde_norway::Value>) -> ActivationMode {
    let always_apply = fields
        .get("alwaysApply")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    // A string or a list; an empty `globs:` scopes nothing, so the rule falls
    // through to its description (agent-decision) or to manual.
    let globs = crate::config::yaml_globs(fields.get("globs"));
    let description = fields.get("description").and_then(|v| v.as_str());

    if always_apply {
        ActivationMode::Always
    } else if !globs.is_empty() {
        ActivationMode::GlobMatch(globs)
    } else if let Some(desc) = description {
        ActivationMode::AgentDecision {
            description: desc.to_string(),
        }
    } else {
        ActivationMode::Manual
    }
}

fn build_cursor_fields(rule: &NormalizedRule) -> BTreeMap<String, serde_norway::Value> {
    let mut fields = BTreeMap::new();

    match &rule.activation {
        ActivationMode::Always => {
            fields.insert("alwaysApply".to_string(), serde_norway::Value::Bool(true));
        }
        ActivationMode::GlobMatch(globs) => {
            fields.insert(
                "description".to_string(),
                serde_norway::Value::String(rule.name.clone()),
            );
            fields.insert(
                "globs".to_string(),
                // "Separate multiple patterns with commas": brace groups are
                // expanded so that split keeps them whole.
                serde_norway::Value::String(join_flat_globs(globs, ", ")),
            );
            fields.insert("alwaysApply".to_string(), serde_norway::Value::Bool(false));
        }
        ActivationMode::AgentDecision { description } => {
            // Without a description Grok Build would read the rule as Manual.
            fields.insert(
                "description".to_string(),
                serde_norway::Value::String(crate::skills::description_or_name(
                    description,
                    &rule.name,
                )),
            );
            fields.insert("alwaysApply".to_string(), serde_norway::Value::Bool(false));
        }
        ActivationMode::Manual => {
            fields.insert("alwaysApply".to_string(), serde_norway::Value::Bool(false));
        }
    }

    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        ActivationMode, McpTransport, NormalizedAgent, NormalizedConfig, NormalizedMcpServer,
        NormalizedRule,
    };
    use std::collections::BTreeMap;

    #[test]
    fn test_read_cursorrules_adds_to_the_instructions() {
        // Cursor CLI 2026.10.01 still loads the root `.cursorrules` as an
        // always-applied rule next to `.cursor/rules` (`loadCursorRulesRule`:
        // `frontmatter:{alwaysApply:!0}` in its shipped index.js).
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".cursor/rules")).unwrap();
        std::fs::write(
            tmp.path().join(".cursor/rules/general.mdc"),
            "---\nalwaysApply: true\n---\nGeneral.\n",
        )
        .unwrap();
        std::fs::write(tmp.path().join(".cursorrules"), "Legacy.\n").unwrap();
        assert_eq!(
            GrokAdapter.read(tmp.path()).unwrap().instructions,
            "General.\n\nLegacy."
        );
        assert_eq!(
            GrokAdapter.source_files(tmp.path()),
            vec![tmp.path().join(".cursorrules")]
        );
    }
    use std::path::Path;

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
        let adapter = GrokAdapter;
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
        assert!(files[0].0.ends_with("general.mdc"));
        assert!(files[0].1.contains("alwaysApply: true"));
        assert!(files[0].1.contains("Be helpful."));
    }

    #[test]
    fn test_generate_always_rule() {
        let adapter = GrokAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![NormalizedRule {
                name: "TypeScript".to_string(),
                content: "Use strict mode.".to_string(),
                activation: ActivationMode::Always,
            }],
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

        let ts_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("typescript.mdc"))
            .unwrap();
        assert!(ts_rule.1.contains("alwaysApply: true"));
        assert!(ts_rule.1.contains("Use strict mode."));
    }

    #[test]
    fn test_generate_glob_rule() {
        let adapter = GrokAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let api_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("api-rules.mdc"))
            .unwrap();
        assert!(api_rule.1.contains("globs: "));
        assert!(api_rule.1.contains("src/api/**"));
        assert!(api_rule.1.contains("alwaysApply: false"));
        assert!(api_rule.1.contains("Follow REST."));
    }

    #[test]
    fn test_generate_agent_decision_rule() {
        let adapter = GrokAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let smart_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("smart-rule.mdc"))
            .unwrap();
        assert!(smart_rule.1.contains("description: API context"));
        assert!(smart_rule.1.contains("alwaysApply: false"));
        assert!(smart_rule.1.contains("Decide wisely."));
    }

    #[test]
    fn test_generate_manual_rule() {
        let adapter = GrokAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let manual_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("manual-rule.mdc"))
            .unwrap();
        assert!(manual_rule.1.contains("alwaysApply: false"));
        // Manual rules should not have description or globs
        assert!(!manual_rule.1.contains("description:"));
        assert!(!manual_rule.1.contains("globs:"));
        assert!(manual_rule.1.contains("Only when asked."));
    }

    #[test]
    fn test_generate_with_skills() {
        use crate::config::NormalizedSkill;
        let adapter = GrokAdapter;
        let config = NormalizedConfig {
            instructions: "".to_string(),
            rules: vec![],
            skills: vec![NormalizedSkill {
                name: "deploy".to_string(),
                description: "Deploy the app".to_string(),
                content: "Run deploy.".to_string(),
                allowed_tools: vec![],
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

        let skill_file = files
            .iter()
            .find(|(p, _)| {
                p.to_string_lossy()
                    .replace('\\', "/")
                    .contains(".cursor/skills/")
            })
            .unwrap();
        assert!(skill_file.0.ends_with("SKILL.md"));
        assert!(skill_file.1.contains("name: deploy"));
        assert!(skill_file.1.contains("description: Deploy the app"));
    }

    #[test]
    fn test_generate_with_agents() {
        let adapter = GrokAdapter;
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
                    .contains(".cursor/agents/")
            })
            .unwrap();
        assert!(agent_file.0.ends_with("reviewer.md"));
        assert!(agent_file.1.contains("name: reviewer"));
        assert!(agent_file.1.contains("description: Code review"));
        assert!(agent_file.1.contains("model: gpt-4o"));
        // Grok Build subagents do not use a `tools` frontmatter field
        assert!(!agent_file.1.contains("tools:"));
        assert!(agent_file.1.contains("Review code."));
    }

    #[test]
    fn test_agent_dual_surface_roundtrip() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let config = NormalizedConfig {
            agents: vec![NormalizedAgent {
                name: "reviewer".into(),
                description: "Review changes".into(),
                content: "Review without modifying files.".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = GrokAdapter.generate(path, &config).unwrap();
        assert_eq!(files.len(), 2);
        let desktop = path.join(".cursor/agents/reviewer.md");
        let terminal = path.join(".grok/agents/reviewer.md");
        let contents = |file: &Path| &files.iter().find(|(p, _)| p == file).unwrap().1;
        assert_eq!(contents(&desktop), contents(&terminal));
        assert!(contents(&terminal).contains("name: reviewer"));
        assert!(contents(&terminal).contains("Review without modifying files."));
        for (file, content) in &files {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }
        let agents = GrokAdapter.read(path).unwrap().agents;
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].name, config.agents[0].name);
        assert_eq!(agents[0].description, config.agents[0].description);
        assert_eq!(agents[0].content, config.agents[0].content);
    }

    #[test]
    fn test_read_native_terminal_agents_and_desktop_precedence() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let terminal = path.join(".grok/agents");
        std::fs::create_dir_all(&terminal).unwrap();
        std::fs::write(
            terminal.join("native.md"),
            "---\nname: native\ndescription: Native role\n---\nNative instructions.\n",
        )
        .unwrap();
        assert!(GrokAdapter.detect(path));
        assert_eq!(GrokAdapter.read(path).unwrap().agents[0].name, "native");

        let desktop = path.join(".cursor/agents");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::write(
            terminal.join("shared.md"),
            "---\nname: shared\ndescription: Terminal role\n---\nTerminal instructions.\n",
        )
        .unwrap();
        std::fs::write(
            desktop.join("shared.md"),
            "---\nname: shared\ndescription: Desktop role\n---\nDesktop instructions.\n",
        )
        .unwrap();
        let agents = GrokAdapter.read(path).unwrap().agents;
        assert_eq!(agents.len(), 2);
        assert_eq!(
            agents
                .iter()
                .find(|agent| agent.name == "shared")
                .unwrap()
                .content,
            "Desktop instructions."
        );
        assert_eq!(
            agents
                .iter()
                .find(|agent| agent.name == "native")
                .unwrap()
                .content,
            "Native instructions."
        );
    }

    #[test]
    fn test_terminal_builtins_are_not_overridden_or_cleaned() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let terminal = path.join(".grok/agents");
        std::fs::create_dir_all(&terminal).unwrap();
        let builtin_overrides = [
            (terminal.join("explore.md"), "Existing explore override.\n"),
            (
                terminal.join("custom.md"),
                "---\nname: plan\n---\nExisting plan override.\n",
            ),
        ];
        for (file, content) in &builtin_overrides {
            std::fs::write(file, content).unwrap();
        }
        let stale = terminal.join("stale.md");
        std::fs::write(&stale, "Stale instructions.").unwrap();

        let config = NormalizedConfig {
            agents: ["General Purpose", "Explore", "Plan", "custom", "ordinary"]
                .into_iter()
                .map(|name| NormalizedAgent {
                    name: name.into(),
                    description: "Role".into(),
                    content: "Instructions.".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let files = GrokAdapter.generate(path, &config).unwrap();
        let warnings = GrokAdapter.warnings(path, &config);
        for name in ["General Purpose", "Explore", "Plan", "custom"] {
            let filename = format!("{}.md", sanitize_name(name));
            assert!(files
                .iter()
                .any(|(p, _)| p == &path.join(".cursor/agents").join(&filename)));
            assert!(!files.iter().any(|(p, _)| p == &terminal.join(&filename)));
            assert!(warnings
                .iter()
                .any(|w| w.contains(name) && w.contains(".grok/agents/")));
        }
        assert!(files
            .iter()
            .any(|(p, _)| p == &terminal.join("ordinary.md")));
        let dirs = GrokAdapter.managed_directories(path);
        assert_eq!(
            crate::adapters::clean_orphans(&dirs, &files).unwrap(),
            vec![stale]
        );
        for (file, content) in builtin_overrides {
            assert_eq!(std::fs::read_to_string(file).unwrap(), content);
        }
    }

    #[test]
    fn test_generate_with_mcp() {
        let adapter = GrokAdapter;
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

        let mcp_file = files.iter().find(|(p, _)| p.ends_with("mcp.json")).unwrap();
        assert!(mcp_file
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".cursor/mcp.json"));
        assert!(mcp_file.1.contains("mcpServers"));
        assert!(mcp_file.1.contains("test-server"));
        assert!(mcp_file.1.contains("npx"));
    }

    #[test]
    fn test_generate_empty_config() {
        let adapter = GrokAdapter;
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

        assert!(files.is_empty());
    }

    fn fields(yaml: &str) -> BTreeMap<String, serde_norway::Value> {
        serde_norway::from_str(yaml).unwrap()
    }

    #[test]
    fn test_empty_globs_fall_through_to_description() {
        let f = fields("description: API stuff\nglobs: \"\"\nalwaysApply: false\n");
        assert_eq!(
            parse_cursor_activation(&f),
            ActivationMode::AgentDecision {
                description: "API stuff".to_string()
            }
        );
    }

    #[test]
    fn test_empty_globs_without_description_is_manual() {
        let f = fields("globs:\nalwaysApply: false\n");
        assert_eq!(parse_cursor_activation(&f), ActivationMode::Manual);
    }

    #[test]
    fn test_globs_as_yaml_list() {
        let f = fields("globs: [\"**/*.ts\", \"**/*.tsx\"]\nalwaysApply: false\n");
        assert_eq!(
            parse_cursor_activation(&f),
            ActivationMode::GlobMatch(vec!["**/*.ts".to_string(), "**/*.tsx".to_string()])
        );
    }
}
