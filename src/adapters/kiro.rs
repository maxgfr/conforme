use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{rule_file_name, ActivationMode, NormalizedConfig, NormalizedRule};
use crate::frontmatter;

/// Kiro (AWS) adapter.
/// Rules in .kiro/steering/*.md with YAML frontmatter:
/// - inclusion: always | fileMatch | manual | auto
/// - fileMatchPattern: glob patterns (string or array)
/// - name: required for auto inclusion
/// - description: required for auto inclusion
///
/// Skills live in `.kiro/skills/<name>/SKILL.md`; Kiro CLI 3.7.1+ also loads
/// the workspace's `.agents/skills/`, where "a `.kiro/skills/` skill wins over
/// an `.agents/skills/` skill with the same name" (https://kiro.dev/docs/skills/).
pub struct KiroAdapter;

/// The skills in `.kiro/skills`; the shared `.agents/skills` root is read
/// only when there are none (as for Vibe and DeepSeek), so a Codex or Zed
/// copy there is not taken for the source's own.
fn own_skills(project_root: &Path) -> Result<Vec<crate::config::NormalizedSkill>> {
    crate::skills::read_skills_from_dir(&project_root.join(".kiro").join("skills"))
}

/// Whether a file below `.kiro/agents/` belongs to a skill folder: "Nested
/// directories are supported" (<https://kiro.dev/docs/custom-agents/>), but "A
/// Skill folder kept under an agents directory no longer loads as a custom
/// agent" (IDE 1.7.76).
fn is_in_skill_folder(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .take_while(|dir| !dir.ends_with(".kiro/agents"))
        .any(|dir| dir.join("SKILL.md").is_file())
}

impl AiToolAdapter for KiroAdapter {
    /// What its variable syntax cannot carry (see [`crate::mcp::env_ref_losses`]).
    fn tool_warnings(&self, _project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        crate::mcp::env_ref_losses(
            &config.mcp_servers,
            crate::mcp::EnvRefStyle::DollarNoDefault,
            false,
            "Kiro",
        )
        .into_iter()
        .chain(config.skills.iter().filter(|skill| skill.manual_invocation).map(|skill| {
            format!("Kiro documents no manual-only skill switch: {} may be invoked automatically", skill.name)
        }))
        .collect()
    }

    fn name(&self) -> &str {
        "Kiro"
    }

    fn id(&self) -> &str {
        "kiro"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join(".kiro").is_dir()
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: true,
            skills: true,
            agents: true,
            mcp: true,
        }
    }

    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        let shared = project_root.join(".agents").join("skills");
        if shared.is_dir() && own_skills(project_root).is_ok_and(|s| s.is_empty()) {
            vec![shared]
        } else {
            Vec::new()
        }
    }

    /// `.kiro/settings/mcp.json` is merged, not owned (see `generate`).
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".kiro/settings/mcp.json"))
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::files(project_root.join(".kiro").join("steering"), ".md"),
            ManagedDir::subdirs(project_root.join(".kiro").join("skills")),
            ManagedDir::files_except(
                project_root.join(".kiro").join("agents"),
                ".md",
                is_in_skill_folder,
            )
            .recursive(),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let mut instructions = String::new();
        let mut rules = Vec::new();

        let steering_dir = project_root.join(".kiro").join("steering");
        if steering_dir.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(&steering_dir)?
                .filter_map(|e| e.ok())
                .collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "md") {
                    let (fields, body) = frontmatter::read(&path)?;
                    let name = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();

                    let activation = parse_kiro_activation(&fields);

                    if crate::adapters::is_instructions_file(
                        &steering_dir,
                        &path,
                        &name,
                        &activation,
                    ) {
                        instructions = body.trim().to_string();
                    } else {
                        rules.push(NormalizedRule {
                            name,
                            content: body.trim().to_string(),
                            activation,
                        });
                    }
                }
            }
        }

        // Read skills, agents, and MCP so a Kiro project round-trips as a source.
        let mut skills = own_skills(project_root)?;
        if skills.is_empty() {
            skills =
                crate::skills::read_skills_from_dir(&project_root.join(".agents").join("skills"))?;
        }
        let mut agent_files =
            crate::skills::agent_files(&project_root.join(".kiro").join("agents"), true)?;
        agent_files.retain(|path| !is_in_skill_folder(path));
        let mut agents = crate::skills::read_agent_files(&agent_files)?;
        for agent in &mut agents {
            crate::skills::normalize_kiro_tools(&mut agent.tools);
        }
        let mut mcp_servers = Vec::new();
        let mcp_path = project_root.join(".kiro").join("settings").join("mcp.json");
        if mcp_path.exists() {
            let mcp_content = crate::config::read_text(&mcp_path)?;
            mcp_servers = crate::mcp::KIRO_SHAPE.read_file(&mcp_content)?;
        }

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
        let steering_dir = project_root.join(".kiro").join("steering");
        let mut files = Vec::new();

        if !config.instructions.is_empty() {
            let mut fields = BTreeMap::new();
            fields.insert(
                "inclusion".to_string(),
                serde_norway::Value::String("always".to_string()),
            );
            let content = frontmatter::serialize(&fields, &format!("{}\n", config.instructions))?;
            files.push((steering_dir.join("general.md"), content));
        }

        for rule in &config.rules {
            let filename = format!("{}.md", rule_file_name(&rule.name));
            let fields = build_kiro_fields(rule);
            let content = frontmatter::serialize(&fields, &format!("{}\n", rule.content))?;
            files.push((steering_dir.join(filename), content));
        }

        // Generate skills as .kiro/skills/<name>/SKILL.md
        files.extend(crate::skills::generate_skills(
            project_root,
            &config.skills,
            &crate::skills::KIRO_SKILLS,
        )?);

        // Generate agents as .kiro/agents/<name>.md
        if !config.agents.is_empty() {
            files.extend(crate::skills::generate_kiro_agents(
                project_root,
                &config.agents,
            )?);
        }

        // Merge MCP servers into .kiro/settings/mcp.json. Kiro keeps per-server
        // state there (`autoApprove`, `disabledTools`, `oauth`, …), which a
        // sync must not erase.
        files.extend(crate::json_settings::server_settings_file(
            &project_root.join(".kiro").join("settings").join("mcp.json"),
            "mcpServers",
            crate::mcp::KIRO_SHAPE.build(&config.mcp_servers),
            &crate::mcp::KIRO_SHAPE.owned_keys(),
            &[],
        )?);

        Ok(files)
    }
}

fn parse_kiro_activation(fields: &BTreeMap<String, serde_norway::Value>) -> ActivationMode {
    let inclusion = fields
        .get("inclusion")
        .and_then(|v| v.as_str())
        .unwrap_or("always");

    match inclusion {
        "always" => ActivationMode::Always,
        "fileMatch" => {
            let patterns = fields.get("fileMatchPattern").and_then(|v| match v {
                serde_norway::Value::String(s) => Some(vec![s.clone()]),
                serde_norway::Value::Sequence(arr) => {
                    let p: Vec<String> = arr
                        .iter()
                        .filter_map(|item| item.as_str().map(|s| s.to_string()))
                        .filter(|s| !s.is_empty())
                        .collect();
                    if p.is_empty() {
                        None
                    } else {
                        Some(p)
                    }
                }
                _ => None,
            });
            match patterns {
                Some(p) => ActivationMode::GlobMatch(p),
                None => ActivationMode::Always,
            }
        }
        "auto" => {
            let desc = fields
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            ActivationMode::AgentDecision { description: desc }
        }
        "manual" => ActivationMode::Manual,
        _ => ActivationMode::Always,
    }
}

fn build_kiro_fields(rule: &NormalizedRule) -> BTreeMap<String, serde_norway::Value> {
    let mut fields = BTreeMap::new();

    match &rule.activation {
        ActivationMode::Always => {
            fields.insert(
                "inclusion".to_string(),
                serde_norway::Value::String("always".to_string()),
            );
        }
        ActivationMode::GlobMatch(globs) => {
            fields.insert(
                "inclusion".to_string(),
                serde_norway::Value::String("fileMatch".to_string()),
            );
            let yaml_globs: Vec<serde_norway::Value> = globs
                .iter()
                .map(|g| serde_norway::Value::String(g.clone()))
                .collect();
            fields.insert(
                "fileMatchPattern".to_string(),
                serde_norway::Value::Sequence(yaml_globs),
            );
        }
        ActivationMode::AgentDecision { description } => {
            fields.insert(
                "inclusion".to_string(),
                serde_norway::Value::String("auto".to_string()),
            );
            fields.insert(
                "name".to_string(),
                serde_norway::Value::String(rule_file_name(&rule.name)),
            );
            // `auto` rules require a description: Kiro decides from it.
            fields.insert(
                "description".to_string(),
                serde_norway::Value::String(crate::skills::description_or_name(
                    description,
                    &rule.name,
                )),
            );
        }
        ActivationMode::Manual => {
            fields.insert(
                "inclusion".to_string(),
                serde_norway::Value::String("manual".to_string()),
            );
            fields.insert(
                "name".to_string(),
                serde_norway::Value::String(rule_file_name(&rule.name)),
            );
        }
    }

    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kiro CLI 3.7.1+ loads `.agents/skills/`, a `.kiro/skills/` skill
    /// winning: the shared root is read only when `.kiro/skills` has none.
    #[test]
    fn test_manual_skill_warning() {
        let config = NormalizedConfig {
            skills: vec![crate::config::NormalizedSkill {
                name: "manual-skill".into(),
                manual_invocation: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(KiroAdapter
            .warnings(Path::new("/tmp/test"), &config)
            .iter()
            .any(|w| w.contains("manual-skill") && w.contains("automatically")));
    }

    #[test]
    fn test_read_falls_back_to_shared_skills_root() {
        let tmp = tempfile::tempdir().unwrap();
        let skill = |dir: &str, name: &str| {
            let dir = tmp.path().join(dir).join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: D\n---\n\nBody.\n"),
            )
            .unwrap();
        };
        skill(".agents/skills", "other");
        let config = KiroAdapter.read(tmp.path()).unwrap();
        assert_eq!(config.skills.len(), 1);
        assert_eq!(config.skills[0].name, "other");
        assert_eq!(
            KiroAdapter.source_files(tmp.path()),
            vec![tmp.path().join(".agents").join("skills")]
        );

        skill(".kiro/skills", "deploy");
        let config = KiroAdapter.read(tmp.path()).unwrap();
        assert_eq!(config.skills.len(), 1);
        assert_eq!(config.skills[0].name, "deploy");
        assert!(KiroAdapter.source_files(tmp.path()).is_empty());
    }
    use crate::config::{
        ActivationMode, McpTransport, NormalizedAgent, NormalizedConfig, NormalizedMcpServer,
        NormalizedRule, NormalizedSkill,
    };
    use std::collections::BTreeMap;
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
        let adapter = KiroAdapter;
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
        assert!(files[0].0.ends_with("general.md"));
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".kiro/steering/general.md"));
        assert!(files[0].1.contains("inclusion: always"));
        assert!(files[0].1.contains("Be helpful."));
    }

    #[test]
    fn test_generate_glob_rule() {
        let adapter = KiroAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let api_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("api-rules.md"))
            .unwrap();
        assert!(api_rule.1.contains("inclusion: fileMatch"));
        assert!(api_rule.1.contains("fileMatchPattern:"));
        assert!(api_rule.1.contains("src/api/**"));
        assert!(api_rule.1.contains("Follow REST."));
    }

    #[test]
    fn test_generate_agent_decision_rule() {
        let adapter = KiroAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let smart_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("smart-rule.md"))
            .unwrap();
        assert!(smart_rule.1.contains("inclusion: auto"));
        // `name` is an identifier ("Used for display and matching"), the
        // file's own stem, not the display title.
        assert!(
            smart_rule.1.contains("name: smart-rule"),
            "{}",
            smart_rule.1
        );
        assert!(smart_rule.1.contains("description: API context"));
        assert!(smart_rule.1.contains("Decide wisely."));
    }

    #[test]
    fn test_generate_manual_rule() {
        let adapter = KiroAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        let manual_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("manual-rule.md"))
            .unwrap();
        assert!(manual_rule.1.contains("inclusion: manual"));
        assert!(
            manual_rule.1.contains("name: manual-rule"),
            "{}",
            manual_rule.1
        );
        assert!(manual_rule.1.contains("Only when asked."));
    }

    #[test]
    fn test_generate_with_skills() {
        let adapter = KiroAdapter;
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
            .contains(".kiro/skills/deploy/SKILL.md"));
        assert!(skill_file.1.contains("name: deploy"));
        assert!(skill_file.1.contains("description: Deploy app"));
        assert!(skill_file.1.contains("Run deploy."));
    }

    #[test]
    fn test_generate_with_agents() {
        let adapter = KiroAdapter;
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
                    .contains(".kiro/agents/")
            })
            .unwrap();
        assert!(agent_file.0.ends_with("reviewer.md"));
        assert!(agent_file.1.contains("description: Code review"));
        assert!(agent_file.1.contains("model: gpt-4o"));
        assert!(agent_file.1.contains("Review code."));
    }

    #[test]
    fn test_generate_with_mcp() {
        let adapter = KiroAdapter;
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
            .contains(".kiro/settings/mcp.json"));
        assert!(mcp_file.1.contains("mcpServers"));
        assert!(mcp_file.1.contains("test-server"));
        assert!(mcp_file.1.contains("npx"));
    }

    #[test]
    fn test_generate_empty_config() {
        let adapter = KiroAdapter;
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

    #[test]
    fn test_nested_agents_are_read_but_not_a_skill_folders_files() {
        let tmp = tempfile::tempdir().unwrap();
        let agents = tmp.path().join(".kiro/agents");
        std::fs::create_dir_all(agents.join("team")).unwrap();
        std::fs::create_dir_all(agents.join("kit/docs")).unwrap();
        std::fs::write(
            agents.join("team/planner.md"),
            "---\ndescription: Plan\ntools: [read, task]\n---\nPlan.\n",
        )
        .unwrap();
        std::fs::write(agents.join("kit/SKILL.md"), "---\nname: kit\n---\nK.\n").unwrap();
        std::fs::write(agents.join("kit/docs/notes.md"), "Notes.\n").unwrap();
        let config = KiroAdapter.read(tmp.path()).unwrap();
        assert_eq!(config.agents.len(), 1, "{:?}", config.agents);
        assert_eq!(config.agents[0].name, "planner");
        assert_eq!(config.agents[0].tools, ["read", "todo"]);
    }
}
