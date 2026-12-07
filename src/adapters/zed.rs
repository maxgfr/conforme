use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::NormalizedConfig;

/// Zed AI adapter.
/// Uses a single instruction file, no per-rule frontmatter. Generates
/// `.rules`, and reads the first matching project instruction file.
pub struct ZedAdapter;

/// Zed Agent's project instruction search order (the first match wins):
/// https://zed.dev/docs/ai/instructions#project-instructions
const INSTRUCTION_FILES: &[&str] = &[
    ".rules",
    ".cursorrules",
    ".windsurfrules",
    ".clinerules",
    ".github/copilot-instructions.md",
    "AGENT.md",
    "AGENTS.md",
    "CLAUDE.md",
    "GEMINI.md",
];

impl AiToolAdapter for ZedAdapter {
    fn name(&self) -> &str {
        "Zed AI"
    }

    fn id(&self) -> &str {
        "zed"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join(".rules").is_file() || project_root.join(".zed").is_dir()
    }

    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        crate::adapters::first_existing_file(project_root, INSTRUCTION_FILES)
    }

    fn reads_agents_md(&self, project_root: &Path) -> bool {
        self.source_files(project_root)
            .first()
            .is_some_and(|path| path == &project_root.join("AGENTS.md"))
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: false,
            skills: true,
            agents: false,
            mcp: true,
        }
    }

    /// `.zed/settings.json` is the user's whole Zed configuration; conforme
    /// only merges `context_servers` into it, so `remove`/`migrate` must
    /// never delete the file wholesale.
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".zed/settings.json"))
    }

    /// Zed expands no variable in `context_servers` (none documented, none in
    /// `crates/project/src/context_server_store.rs`).
    fn tool_warnings(&self, _project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        config
            .mcp_servers
            .iter()
            .filter(|server| {
                crate::mcp::server_strings(server)
                    .iter()
                    .any(|(_, value)| value.contains("${"))
            })
            .map(|server| {
                format!(
                    "MCP server {}: Zed expands no ${{VAR}}, so it is sent as written; put the \
                     real value in your user settings (~/.config/zed/settings.json) under \
                     another server name",
                    server.name
                )
            })
            .chain(
                config
                    .mcp_servers
                    .iter()
                    .filter(|server| {
                        matches!(server.transport, crate::config::McpTransport::Sse { .. })
                    })
                    .map(|server| {
                        format!(
                            "MCP server {}: Zed has no SSE transport, so it is written as \
                             streamable HTTP and connects only if the server speaks that too",
                            server.name
                        )
                    }),
            )
            .collect()
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        // Zed reads skills from the shared `.agents/skills/` location (same as
        // Codex), so track it for orphan cleanup.
        vec![ManagedDir::subdirs(
            project_root.join(".agents").join("skills"),
        )]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let instruction_files = self.source_files(project_root);

        // Read skills (.agents/skills/) and MCP servers (.zed/settings.json) back.
        let skills =
            crate::skills::read_skills_from_dir(&project_root.join(".agents").join("skills"))?;
        let mut mcp_servers = Vec::new();
        let settings_path = project_root.join(".zed").join("settings.json");
        if settings_path.exists() {
            let settings = crate::config::read_text(&settings_path)?;
            mcp_servers = crate::mcp::ZED_SHAPE.read_file(&settings)?;
        }

        let mut config = NormalizedConfig {
            skills,
            mcp_servers,
            ..Default::default()
        };
        if let Some(path) = instruction_files.first() {
            if path == &project_root.join("AGENTS.md") {
                // AGENTS.md follows conforme's normalized section convention.
                return crate::markdown::read_agents_md_files(&instruction_files, config);
            }
            config.instructions = crate::config::read_text(path)?.trim().to_string();
        }
        Ok(config)
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        // Zed uses a single .rules file — no frontmatter, no activation modes.
        let mut content = config.instructions.clone();

        for rule in &config.rules {
            crate::adapters::push_inline_rule(&mut content, rule);
        }

        // An empty config yields no `.rules` at all rather than a blank file
        // dropped into the user's repository.
        let mut files = Vec::new();
        let content = content.trim();
        if !content.is_empty() {
            files.push((project_root.join(".rules"), format!("{}\n", content)));
        }

        // Generate skills as .agents/skills/<name>/SKILL.md (shared SKILL.md format).
        if !config.skills.is_empty() {
            files.extend(crate::skills::generate_skills(
                project_root,
                &config.skills,
                &crate::skills::CODEX_SKILLS,
            )?);
        }

        // Merge MCP config into .zed/settings.json (context_servers format).
        // `.zed/settings.json` is the user's entire Zed configuration (theme,
        // keybindings, editor settings, …), so we read any existing file and
        // replace only the managed `context_servers` key rather than clobbering it.
        // Zed settings are JSONC, so comments outside that key are kept too.
        files.extend(crate::json_settings::server_settings_file(
            &project_root.join(".zed").join("settings.json"),
            "context_servers",
            crate::mcp::ZED_SHAPE.build(&config.mcp_servers),
            &crate::mcp::ZED_SHAPE.owned_keys(),
            &[],
        )?);

        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ActivationMode, NormalizedConfig, NormalizedRule};
    use std::path::Path;

    fn make_adapter() -> ZedAdapter {
        ZedAdapter
    }

    #[test]
    fn test_detect_rules_or_zed_directory() {
        let adapter = make_adapter();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // A generic instruction file is not evidence that a project uses Zed.
        std::fs::write(root.join("AGENTS.md"), "Instructions").unwrap();
        assert!(!adapter.detect(root));
        std::fs::create_dir(root.join(".zed")).unwrap();
        assert!(adapter.detect(root));
        std::fs::remove_dir(root.join(".zed")).unwrap();
        std::fs::write(root.join(".rules"), "Zed instructions").unwrap();
        assert!(adapter.detect(root));
    }

    #[test]
    fn test_read_agents_md_fallback() {
        let adapter = make_adapter();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(
            root.join("AGENTS.md"),
            "General instructions.\n\n## Rule: TypeScript\n<!-- activation: glob **/*.ts -->\nUse strict mode.\n",
        )
        .unwrap();
        assert!(adapter.reads_agents_md(root));
        assert_eq!(adapter.source_files(root), vec![root.join("AGENTS.md")]);
        let config = adapter.read(root).unwrap();
        assert_eq!(config.instructions.trim(), "General instructions.");
        assert_eq!(config.rules.len(), 1);
        assert_eq!(config.rules[0].name, "TypeScript");
        assert_eq!(config.rules[0].content.trim(), "Use strict mode.");
        assert!(matches!(
            config.rules[0].activation,
            ActivationMode::GlobMatch(_)
        ));
    }

    #[test]
    fn test_instruction_precedence() {
        let adapter = make_adapter();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // Each first existing file wins, including the legacy fallbacks.
        std::fs::create_dir(root.join(".github")).unwrap();
        for name in INSTRUCTION_FILES.iter().rev() {
            std::fs::write(root.join(name), format!("Instructions from {name}")).unwrap();
            assert_eq!(adapter.source_files(root), vec![root.join(name)]);
            assert_eq!(adapter.reads_agents_md(root), *name == "AGENTS.md");
            let config = adapter.read(root).unwrap();
            assert_eq!(
                config.instructions.trim(),
                format!("Instructions from {name}")
            );
        }
    }

    #[test]
    fn test_generate_instructions_only() {
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: "General instructions.".to_string(),
            rules: vec![],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, Path::new("/tmp/test/.rules"));
        assert_eq!(files[0].1, "General instructions.\n");
    }

    #[test]
    fn test_generate_with_rules() {
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: "Top-level.".to_string(),
            rules: vec![
                NormalizedRule {
                    name: "TypeScript".to_string(),
                    content: "Use strict mode.".to_string(),
                    activation: ActivationMode::Always,
                },
                NormalizedRule {
                    name: "Security".to_string(),
                    content: "No eval.".to_string(),
                    activation: ActivationMode::Always,
                },
            ],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, Path::new("/tmp/test/.rules"));
        let content = &files[0].1;
        assert!(content.contains("Top-level."));
        assert!(content.contains("## TypeScript"));
        assert!(content.contains("Use strict mode."));
        assert!(content.contains("## Security"));
        assert!(content.contains("No eval."));
    }

    #[test]
    fn test_generate_with_mcp() {
        use crate::config::{McpTransport, NormalizedMcpServer};
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: "Hello.".to_string(),
            rules: vec![],
            mcp_servers: vec![NormalizedMcpServer {
                name: "fs".to_string(),
                transport: McpTransport::Stdio {
                    command: "npx".to_string(),
                    args: vec!["-y".to_string(), "@mcp/fs".to_string()],
                },
                env: std::collections::BTreeMap::new(),
            }],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, Path::new("/tmp/test/.rules"));
        assert_eq!(files[1].0, Path::new("/tmp/test/.zed/settings.json"));
        assert!(files[1].1.contains("context_servers"));
        assert!(files[1].1.contains("\"fs\""));
        assert!(!files[1].1.contains("mcpServers"));
    }

    #[test]
    fn test_generate_empty_config() {
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        // No blank `.rules` file for an empty config.
        assert!(files.is_empty());
    }

    #[test]
    fn test_generate_preserves_existing_zed_settings() {
        use crate::config::{McpTransport, NormalizedMcpServer};
        let adapter = make_adapter();
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".zed")).unwrap();
        std::fs::write(
            tmp.path().join(".zed").join("settings.json"),
            r#"{"theme":"One Dark","vim_mode":true}"#,
        )
        .unwrap();

        let config = NormalizedConfig {
            mcp_servers: vec![NormalizedMcpServer {
                name: "fs".to_string(),
                transport: McpTransport::Stdio {
                    command: "npx".to_string(),
                    args: vec![],
                },
                env: std::collections::BTreeMap::new(),
            }],
            ..Default::default()
        };
        let files = adapter.generate(tmp.path(), &config).unwrap();
        let settings = files
            .iter()
            .find(|(p, _)| p.ends_with("settings.json"))
            .unwrap();
        // User-authored Zed settings must be preserved
        assert!(settings.1.contains("\"theme\""));
        assert!(settings.1.contains("One Dark"));
        assert!(settings.1.contains("\"vim_mode\""));
        // And the managed context_servers key is written
        assert!(settings.1.contains("\"context_servers\""));
        assert!(settings.1.contains("\"fs\""));
        assert!(!settings.1.contains("mcpServers"));
    }
}
