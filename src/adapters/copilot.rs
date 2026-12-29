use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{
    join_flat_globs, rule_file_name, split_globs, ActivationMode, NormalizedConfig, NormalizedRule,
};
use crate::frontmatter;

pub struct CopilotAdapter;

/// The repository settings Copilot CLI reads (`enabledPlugins`,
/// `extraKnownMarketplaces`).
fn settings_path(project_root: &Path) -> std::path::PathBuf {
    project_root
        .join(".github")
        .join("copilot")
        .join("settings.json")
}

/// The skills of `.copilot/skills/` the CLI adds to those of `.github/skills/`
/// ("Load project skills from `.copilot/skills/` and MCP servers from
/// `.copilot/mcp-config.json` in trusted workspaces.", changelog 1.0.129).
/// `.github/skills/` wins on a shared name, and nested folders are searched
/// (checked live with 1.0.129). conforme only reads this directory.
fn copilot_dir_skills(
    project_root: &Path,
    own: &[crate::config::NormalizedSkill],
) -> Result<Vec<crate::config::NormalizedSkill>> {
    let mut skills = crate::skills::read_skills_recursive(
        &project_root.join(".copilot").join("skills"),
        crate::skills::UNBOUNDED_SKILL_DEPTH,
    )?;
    skills.retain(|skill| !own.iter().any(|s| s.name == skill.name));
    Ok(skills)
}

/// The CLI's lowest-priority project MCP file (changelog 1.0.129), only read.
fn copilot_dir_mcp(project_root: &Path) -> PathBuf {
    project_root.join(".copilot").join("mcp-config.json")
}

/// Copilot CLI's built-in agents ("Built-in agents",
/// https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference):
/// a custom agent of one of these names is not offered to the model, "since
/// delegating to that name always runs the built-in agent" (changelog 1.0.107).
const CLI_BUILTIN_AGENTS: &[&str] = &[
    "code-review",
    "explore",
    "general-purpose",
    "research",
    "rubber-duck",
    "security-review",
    "task",
];

impl AiToolAdapter for CopilotAdapter {
    /// What its variable syntax cannot carry (see [`crate::mcp::env_ref_losses`])
    /// and the agents Copilot CLI's built-in ones shadow.
    fn tool_warnings(&self, project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        let mut warnings = crate::mcp::env_ref_losses(
            &config.mcp_servers,
            crate::mcp::EnvRefStyle::EnvColon,
            true,
            "VS Code",
        );
        for agent in &config.agents {
            let name = crate::config::sanitize_name(&agent.name);
            if CLI_BUILTIN_AGENTS.contains(&name.as_str()) {
                warnings.push(format!(
                    "agent {name}: Copilot CLI always runs its built-in agent of that name; rename \
                     it in the source to delegate to it there"
                ));
            }
        }
        // Copilot CLI uses the native workspace file instead of
        // .github/mcp.json if it exists. Claude Code can sync it too, but
        // when Claude is not a target an existing root file may shadow our
        // output entirely.
        let root_mcp = project_root.join(".mcp.json");
        if !config.mcp_servers.is_empty()
            && root_mcp.is_file()
            && !crate::config::read_text(&root_mcp)
                .ok()
                .and_then(|content| crate::mcp::parse_mcp_json_or_bare(&content).ok())
                .is_some_and(|servers| {
                    servers.len() == config.mcp_servers.len()
                        && config.mcp_servers.iter().all(|s| servers.contains(s))
                })
        {
            warnings.push(
                "Copilot CLI reads the existing root .mcp.json instead of .github/mcp.json; \
                 keep .mcp.json in sync (e.g. also select Claude Code)"
                    .to_string(),
            );
        }
        warnings.extend(crate::hooks::copilot_json(&config.hooks, "project").1);
        warnings
    }

    fn name(&self) -> &str {
        "GitHub Copilot"
    }

    fn id(&self) -> &str {
        "copilot"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root
            .join(".github")
            .join("copilot-instructions.md")
            .exists()
            || ["instructions", "agents", "skills"]
                .iter()
                .any(|dir| project_root.join(".github").join(dir).is_dir())
            || [".github/mcp.json", ".vscode/mcp.json"]
                .iter()
                .any(|file| project_root.join(file).is_file())
        // A root .mcp.json by itself is ambiguous with Claude Code.
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: true,
            skills: true,
            agents: true,
            mcp: true,
        }
    }

    /// `.vscode/mcp.json` also holds VS Code's `inputs` and `sandbox`
    /// settings, and `.github/mcp.json` the CLI's own per-server keys
    /// (`tools`); .mcp.json is shared with Claude Code. None is owned,
    /// so `remove`/`migrate` must never delete it wholesale.
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".mcp.json"))
            || path.ends_with(Path::new(".vscode/mcp.json"))
            || path.ends_with(Path::new(".github/mcp.json"))
            || path.ends_with(Path::new(".github/copilot/settings.json"))
    }

    /// Copilot CLI and the native VS Code Copilot harness both read the
    /// workspace-root .mcp.json. Leave that file to Copilot when it is the
    /// source (a Claude Code target must not overwrite it). The CLI's
    /// `.copilot/` skills and MCP file are read too, and never written.
    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = [
            project_root.join(".mcp.json"),
            copilot_dir_mcp(project_root),
        ]
        .into_iter()
        .filter(|path| path.is_file())
        .collect();
        let skills = project_root.join(".copilot").join("skills");
        if skills.is_dir() {
            files.push(skills);
        }
        files
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::files(
                project_root.join(".github").join("instructions"),
                ".instructions.md",
            )
            .recursive(),
            ManagedDir::subdirs(project_root.join(".github").join("skills")),
            // `.github/prompts/` is deliberately NOT managed: VS Code prompt
            // files are a user-authored feature, and orphan cleanup deletes
            // everything in a managed directory that conforme did not generate.
            ManagedDir::files(project_root.join(".github").join("agents"), ".agent.md").recursive(),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let instructions_file = project_root.join(".github").join("copilot-instructions.md");
        let instructions = if instructions_file.exists() {
            crate::config::read_text(&instructions_file)?
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let mut rules = Vec::new();
        let instr_dir = project_root.join(".github").join("instructions");
        // Copilot also discovers `*.instructions.md` in sub-directories.
        for path in crate::adapters::collect_rule_files(&instr_dir, "md")? {
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".instructions.md"))
                .map(|n| n.to_string())
            else {
                continue;
            };
            let (fields, body) = frontmatter::read(&path)?;

            // VS Code loads a file without `applyTo` on demand when its
            // `description` matches the task, and only when attached by hand
            // when it has neither.
            let description = fields
                .get("description")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|d| !d.is_empty());
            // Copilot CLI's "applyTo field accepts both string and array
            // values" (changelog, 1.0.6); VS Code only a string.
            let apply_to = match fields.get("applyTo") {
                Some(serde_norway::Value::String(globs)) => Some(split_globs(globs)),
                Some(serde_norway::Value::Sequence(globs)) => Some(
                    globs
                        .iter()
                        .filter_map(|glob| glob.as_str())
                        .flat_map(split_globs)
                        .collect(),
                ),
                _ => None,
            };
            let activation = match apply_to {
                Some(patterns) => {
                    if patterns.is_empty() {
                        ActivationMode::Always
                    } else {
                        ActivationMode::GlobMatch(patterns)
                    }
                }
                None => match description {
                    Some(description) => ActivationMode::AgentDecision {
                        description: description.to_string(),
                    },
                    None => ActivationMode::Manual,
                },
            };

            rules.push(NormalizedRule {
                name,
                content: body.trim().to_string(),
                activation,
            });
        }

        // Read skills from .github/skills/<name>/SKILL.md. `.github/prompts/`
        // holds VS Code prompt files, a separate feature, and is never read.
        let mut skills =
            crate::skills::read_skills_from_dir(&project_root.join(".github").join("skills"))?;
        skills.extend(copilot_dir_skills(project_root, &skills)?);

        // Read subagents (.github/agents/<name>.agent.md); Copilot CLI also
        // discovers them in sub-directories.
        let agent_files =
            crate::skills::agent_files(&project_root.join(".github").join("agents"), true)?;
        let mut agents = Vec::new();
        for path in agent_files {
            // "An empty tools list (`tools: []`) disables all tools"
            // (https://docs.github.com/en/copilot/reference/custom-agents-configuration),
            // while no list means every tool to conforme and the other hosts,
            // which have no agent without any: it keeps the read-only one.
            let no_tools = frontmatter::read(&path)?
                .0
                .get("tools")
                .and_then(|tools| tools.as_sequence())
                .is_some_and(|tools| tools.is_empty());
            for mut agent in crate::skills::read_agent_files(&[path])? {
                if no_tools {
                    agent.tools = vec!["Read".to_string()];
                }
                agents.push(agent);
            }
        }

        // The workspace-root .mcp.json wins over .github/mcp.json for
        // Copilot CLI (verified with 1.0.121: even unique entries of the
        // latter are ignored) and is the native format of the VS Code
        // Copilot harness. Keep any legacy VS Code-only entries too.
        let root_mcp = project_root.join(".mcp.json");
        let has_root_mcp = root_mcp.is_file();
        let mut mcp_servers = if has_root_mcp {
            let content = crate::config::read_text(&root_mcp)?;
            crate::mcp::parse_mcp_json_or_bare(&content)?
        } else {
            Vec::new()
        };
        let mcp_path = project_root.join(".vscode").join("mcp.json");
        if mcp_path.exists() {
            let content = crate::config::read_text(&mcp_path)?;
            for server in crate::mcp::COPILOT_SHAPE.read_file(&content)? {
                if !mcp_servers.iter().any(|s| s.name == server.name) {
                    mcp_servers.push(server);
                }
            }
        }
        // Without the root file, preserve the previous union and
        // precedence of .vscode/mcp.json and .github/mcp.json.
        let cli_path = project_root.join(".github").join("mcp.json");
        if !has_root_mcp && cli_path.exists() {
            let content = crate::config::read_text(&cli_path)?;
            for server in crate::mcp::parse_mcp_json_or_bare(&content)? {
                if !mcp_servers.iter().any(|s| s.name == server.name) {
                    mcp_servers.push(server);
                }
            }
        }

        // Merged below whichever of the two files above the CLI uses
        // (checked live with 1.0.129).
        let copilot_path = copilot_dir_mcp(project_root);
        if copilot_path.is_file() {
            let content = crate::config::read_text(&copilot_path)?;
            for server in crate::mcp::parse_mcp_json_or_bare(&content)? {
                if !mcp_servers.iter().any(|s| s.name == server.name) {
                    mcp_servers.push(server);
                }
            }
        }

        // Marketplace plugins the repository enables for Copilot CLI.
        let (plugin_refs, marketplaces) =
            crate::marketplaces::read_settings_file(&settings_path(project_root));
        Ok(NormalizedConfig {
            instructions,
            rules,
            skills,
            agents,
            mcp_servers,
            plugins: Vec::new(),
            plugin_refs,
            marketplaces,
            hooks: crate::marketplaces::read_settings_hooks(
                &settings_path(project_root),
                crate::hooks::read_copilot,
            ),
        })
    }

    fn holds_hooks(&self) -> Result<(), &'static str> {
        Ok(())
    }

    fn holds_plugin_refs(&self) -> bool {
        true
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        let github_dir = project_root.join(".github");
        let mut files = Vec::new();

        let mut main_content = config.instructions.clone();
        let mut instruction_rules: Vec<&NormalizedRule> = Vec::new();

        for rule in &config.rules {
            match &rule.activation {
                ActivationMode::Always
                | ActivationMode::AgentDecision { .. }
                | ActivationMode::Manual => {
                    crate::adapters::push_inline_rule(&mut main_content, rule);
                }
                ActivationMode::GlobMatch(_) => {
                    instruction_rules.push(rule);
                }
            }
        }

        if !main_content.is_empty() {
            files.push((
                github_dir.join("copilot-instructions.md"),
                format!("{}\n", main_content.trim()),
            ));
        }

        if !instruction_rules.is_empty() {
            let instr_dir = github_dir.join("instructions");
            for rule in instruction_rules {
                if let ActivationMode::GlobMatch(globs) = &rule.activation {
                    let filename = format!("{}.instructions.md", rule_file_name(&rule.name));
                    let mut fields = BTreeMap::new();
                    fields.insert(
                        "applyTo".to_string(),
                        // Copilot splits `applyTo` on every comma, so brace
                        // groups are expanded first.
                        serde_norway::Value::String(join_flat_globs(globs, ",")),
                    );
                    let content = frontmatter::serialize(&fields, &format!("{}\n", rule.content))?;
                    files.push((instr_dir.join(filename), content));
                }
            }
        }

        // Generate skills as .github/skills/<name>/SKILL.md
        files.extend(crate::skills::generate_skills(
            project_root,
            &config.skills,
            &crate::skills::COPILOT_SKILLS,
        )?);

        // Generate agents as .github/agents/<name>.agent.md
        files.extend(crate::skills::generate_copilot_agents(
            project_root,
            &config.agents,
        )?);

        // Merge MCP config into .vscode/mcp.json (Copilot uses `servers` key).
        // The file also holds VS Code's `inputs` (prompted secrets referenced
        // as `${input:…}`) and `sandbox` settings, and VS Code parses it as
        // JSONC, so only `servers` is replaced.
        files.extend(crate::json_settings::server_settings_file(
            &project_root.join(".vscode").join("mcp.json"),
            "servers",
            crate::mcp::COPILOT_SHAPE.build(&config.mcp_servers),
            &crate::mcp::COPILOT_SHAPE.owned_keys(),
            &[],
        )?);
        // Copilot CLI never reads .vscode/mcp.json: it loads .github/mcp.json
        // with `mcpServers`, the Claude Code shape, unless a workspace-root
        // .mcp.json shadows it. The Claude target handles that root file.
        // A hand-written file in the bare format moves under `mcpServers`,
        // which is all Copilot CLI reads once it is there.
        files.extend(crate::json_settings::server_settings_file_or_bare(
            &github_dir.join("mcp.json"),
            "mcpServers",
            crate::mcp::CLAUDE_SHAPE.build(&config.mcp_servers),
            &crate::mcp::CLAUDE_SHAPE.owned_keys(),
        )?);

        // Marketplace plugins, merged into .github/copilot/settings.json: "A
        // plugin enabled only through a repository's `enabledPlugins` ...
        // auto-installs and activates in the declaring repository".
        // The project's hooks go there too, in Copilot's own flat shape.
        files.extend(crate::marketplaces::settings_file(
            &settings_path(project_root),
            config,
            crate::marketplaces::copilot_hooks,
        )?);

        Ok(files)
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
        let adapter = CopilotAdapter;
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
        assert!(files[0].0.ends_with("copilot-instructions.md"));
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".github/copilot-instructions.md"));
        assert!(files[0].1.contains("Be helpful."));
    }

    #[test]
    fn test_generate_with_glob_rules() {
        let adapter = CopilotAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        // Glob rules go to .github/instructions/<name>.instructions.md with applyTo:
        let api_rule = files
            .iter()
            .find(|(p, _)| p.ends_with("api-rules.instructions.md"))
            .unwrap();
        assert!(api_rule
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".github/instructions/"));
        assert!(api_rule.1.contains("applyTo:"));
        assert!(api_rule.1.contains("src/api/**"));
        assert!(api_rule.1.contains("Follow REST."));
    }

    #[test]
    fn test_generate_always_rules_inlined() {
        let adapter = CopilotAdapter;
        let config = test_config();
        let root = Path::new("/tmp/test");
        let files = adapter.generate(root, &config).unwrap();

        // Always, AgentDecision, and Manual rules get inlined into copilot-instructions.md
        let main_file = files
            .iter()
            .find(|(p, _)| p.ends_with("copilot-instructions.md"))
            .unwrap();
        assert!(main_file.1.contains("## TypeScript"));
        assert!(main_file.1.contains("Use strict mode."));
        assert!(main_file.1.contains("## Smart Rule"));
        assert!(main_file.1.contains("Decide wisely."));
        assert!(main_file.1.contains("## Manual Rule"));
        assert!(main_file.1.contains("Only when asked."));
    }

    #[test]
    fn test_generate_with_skills() {
        let adapter = CopilotAdapter;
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

        // Copilot documents skills at `.github/skills/<name>/SKILL.md`;
        // `.github/prompts/*.prompt.md` is a separate VS Code prompt-file feature.
        let skill_file = files.iter().find(|(p, _)| p.ends_with("SKILL.md")).unwrap();
        assert!(skill_file
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".github/skills/deploy/SKILL.md"));
        assert!(skill_file.1.contains("name: deploy"));
        assert!(skill_file.1.contains("description: Deploy app"));
        assert!(skill_file.1.contains("allowed-tools: Bash"));
        assert!(skill_file.1.contains("Run deploy."));
        assert!(!files.iter().any(|(p, _)| p
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".github/prompts/")));
    }

    #[test]
    fn test_generate_with_agents() {
        let adapter = CopilotAdapter;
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
            .find(|(p, _)| p.ends_with("reviewer.agent.md"))
            .unwrap();
        assert!(agent_file
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".github/agents/"));
        assert!(agent_file.1.contains("name: reviewer"));
        assert!(agent_file.1.contains("description: Code review"));
        assert!(agent_file.1.contains("model: gpt-4o"));
        assert!(agent_file.1.contains("Review code."));
    }

    #[test]
    fn test_generate_with_mcp() {
        let adapter = CopilotAdapter;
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
            .find(|(p, _)| p.ends_with(".vscode/mcp.json"))
            .unwrap();
        // VS Code reads .vscode/mcp.json with the "servers" key (NOT mcpServers)
        assert!(mcp_file.1.contains("\"servers\""));
        assert!(!mcp_file.1.contains("mcpServers"));
        assert!(mcp_file.1.contains("test-server"));
        assert!(mcp_file.1.contains("npx"));
        // Copilot CLI ignores it: it reads .github/mcp.json (or .mcp.json)
        // with "mcpServers".
        let cli_file = files
            .iter()
            .find(|(p, _)| p.ends_with(".github/mcp.json"))
            .unwrap();
        assert!(cli_file.1.contains("\"mcpServers\""));
        assert!(cli_file.1.contains("test-server"));
        assert!(cli_file.1.contains("\"type\": \"stdio\""));
    }

    #[test]
    fn test_detect_mcp_config_but_not_ambiguous_root_file() {
        let adapter = CopilotAdapter;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        std::fs::write(root.join(".mcp.json"), "{}").unwrap();
        assert!(!adapter.detect(root));
        for relative in [".github/mcp.json", ".vscode/mcp.json"] {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "{}").unwrap();
            assert!(adapter.detect(root), "{relative}");
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn test_native_root_mcp_shadows_cli_file_and_wins_legacy_conflicts() {
        let adapter = CopilotAdapter;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".github")).unwrap();
        std::fs::create_dir_all(root.join(".vscode")).unwrap();

        // The native file also accepts the CLI's bare format.
        let root_file = root.join(".mcp.json");
        std::fs::write(
            &root_file,
            r#"{
                "native": {"command": "native-command"},
                "shared": {"command": "native-winner"}
            }"#,
        )
        .unwrap();
        std::fs::write(
            root.join(".github/mcp.json"),
            r#"{"mcpServers": {
                "github": {"command": "github-command"},
                "shared": {"command": "github-winner"}
            }}"#,
        )
        .unwrap();
        std::fs::write(
            root.join(".vscode/mcp.json"),
            r#"{"servers": {
                "legacy": {"type": "stdio", "command": "legacy-command"},
                "shared": {"type": "stdio", "command": "legacy-winner"}
            }}"#,
        )
        .unwrap();

        let read = adapter.read(root).unwrap();
        assert_eq!(read.mcp_servers.len(), 3);
        assert!(read.mcp_servers.iter().any(|s| s.name == "native"));
        assert!(read.mcp_servers.iter().any(|s| s.name == "legacy"));
        assert!(!read.mcp_servers.iter().any(|s| s.name == "github"));
        assert_eq!(
            read.mcp_servers
                .iter()
                .find(|s| s.name == "shared")
                .unwrap()
                .transport,
            McpTransport::Stdio {
                command: "native-winner".to_string(),
                args: vec![],
            }
        );
        assert_eq!(adapter.source_files(root), vec![root_file.clone()]);
        assert!(adapter.is_shared_file(&root_file));

        // Without the root file the former VS Code + GitHub combination
        // still works, including stable precedence between them.
        std::fs::remove_file(&root_file).unwrap();
        let read = adapter.read(root).unwrap();
        assert_eq!(read.mcp_servers.len(), 3);
        assert!(!read.mcp_servers.iter().any(|s| s.name == "native"));
        assert!(read.mcp_servers.iter().any(|s| s.name == "github"));
        assert!(read.mcp_servers.iter().any(|s| s.name == "legacy"));
        assert_eq!(
            read.mcp_servers
                .iter()
                .find(|s| s.name == "shared")
                .unwrap()
                .transport,
            McpTransport::Stdio {
                command: "legacy-winner".to_string(),
                args: vec![],
            }
        );
        assert!(adapter.source_files(root).is_empty());
    }

    /// Copilot CLI 1.0.129: "Load project skills from `.copilot/skills/` and
    /// MCP servers from `.copilot/mcp-config.json` in trusted workspaces."
    #[test]
    fn test_copilot_dir_skills_and_mcp_are_read_last_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, content: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        };
        let skill = |name: &str, body: &str| {
            format!("---\nname: {name}\ndescription: {name}\n---\n\n{body}\n")
        };
        write(".github/skills/shared/SKILL.md", &skill("shared", "github"));
        write(
            ".copilot/skills/shared/SKILL.md",
            &skill("shared", "copilot"),
        );
        write(
            ".copilot/skills/team/deploy/SKILL.md",
            &skill("deploy", "Deploy."),
        );
        write(
            ".github/mcp.json",
            r#"{"mcpServers": {"both": {"command": "github"}}}"#,
        );
        let copilot_mcp =
            r#"{"mcpServers": {"both": {"command": "copilot"}, "extra": {"command": "extra"}}}"#;
        write(".copilot/mcp-config.json", copilot_mcp);

        let read = CopilotAdapter.read(root).unwrap();
        let skills: Vec<(&str, &str)> = read
            .skills
            .iter()
            .map(|s| (s.name.as_str(), s.content.trim()))
            .collect();
        assert_eq!(skills, [("shared", "github"), ("deploy", "Deploy.")]);
        let servers: Vec<(&str, &McpTransport)> = read
            .mcp_servers
            .iter()
            .map(|s| (s.name.as_str(), &s.transport))
            .collect();
        let stdio = |command: &str| McpTransport::Stdio {
            command: command.to_string(),
            args: vec![],
        };
        assert_eq!(
            servers,
            [("both", &stdio("github")), ("extra", &stdio("extra"))]
        );
        assert_eq!(
            CopilotAdapter.source_files(root),
            vec![
                root.join(".copilot/mcp-config.json"),
                root.join(".copilot/skills")
            ]
        );

        // Synced twice to another tool: the user's `.copilot/` files are left
        // as they are.
        write(".conformerc.toml", "source = \"copilot\"\n");
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        let only = vec!["claude".to_string()];
        crate::sync::run_sync(root, false, Some(&only), None, false, false).unwrap();
        assert!(root.join(".claude/skills/deploy/SKILL.md").is_file());
        crate::sync::run_sync(root, false, Some(&only), None, false, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join(".copilot/mcp-config.json")).unwrap(),
            copilot_mcp
        );
        assert!(root.join(".copilot/skills/team/deploy/SKILL.md").is_file());
        assert!(root.join(".copilot/skills/shared/SKILL.md").is_file());
        let managed = CopilotAdapter.managed_directories(root);
        assert!(managed
            .iter()
            .all(|d| !d.path.starts_with(root.join(".copilot"))));
    }

    #[test]
    fn test_copilot_source_protects_native_mcp_when_syncing_claude() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".github")).unwrap();
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        std::fs::create_dir_all(root.join(".cursor")).unwrap();
        std::fs::create_dir_all(root.join(".vscode")).unwrap();
        std::fs::write(
            root.join(".vscode/mcp.json"),
            r#"{"servers":{"legacy":{"type":"stdio","command":"legacy-command"}}}"#,
        )
        .unwrap();
        std::fs::write(
            root.join(".github/copilot-instructions.md"),
            "Be helpful.\n",
        )
        .unwrap();
        std::fs::write(root.join(".conformerc.toml"), "source = \"copilot\"\n").unwrap();
        let source = r#"{
            // Keep this Copilot-native configuration, including tool options.
            "mcpServers": {
                "native": {"type": "stdio", "command": "native-command", "tools": ["*"]}
            }
        }"#;
        let root_file = root.join(".mcp.json");
        std::fs::write(&root_file, source).unwrap();
        let only = vec!["claude".to_string(), "grok".to_string()];
        crate::sync::run_sync(root, false, Some(&only), None, false, false).unwrap();

        assert_eq!(std::fs::read_to_string(&root_file).unwrap(), source);
        assert!(root.join("CLAUDE.md").is_file());
        let grok_mcp = std::fs::read_to_string(root.join(".cursor/mcp.json")).unwrap();
        assert!(grok_mcp.contains("native-command"));
        assert!(grok_mcp.contains("native"));
        assert!(grok_mcp.contains("legacy-command"));
        assert!(!std::fs::read_to_string(&root_file)
            .unwrap()
            .contains("legacy-command"));
    }

    #[test]
    fn test_generate_empty_config() {
        let adapter = CopilotAdapter;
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
    fn test_read_list_forms_of_copilot_frontmatter() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            ".github/instructions/ts.instructions.md",
            "---\napplyTo:\n  - \"**/*.ts\"\n  - \"**/*.tsx\"\n---\nTS.\n",
        );
        write(
            ".github/agents/quiet.agent.md",
            "---\ndescription: Q\nmodel: [gpt-x, gpt-y]\ntools: []\n---\nTalk.\n",
        );
        write(
            ".github/agents/open.agent.md",
            "---\ndescription: O\n---\nWork.\n",
        );
        let config = CopilotAdapter.read(dir.path()).unwrap();
        assert_eq!(
            config.rules[0].activation,
            ActivationMode::GlobMatch(vec!["**/*.ts".to_string(), "**/*.tsx".to_string()])
        );
        let agent = |name: &str| config.agents.iter().find(|a| a.name == name).unwrap();
        // `tools: []` disables every tool: never "all of them" elsewhere.
        assert_eq!(agent("quiet").tools, ["Read"]);
        assert_eq!(agent("quiet").model.as_deref(), Some("gpt-x"));
        assert!(agent("open").tools.is_empty());
    }
}
