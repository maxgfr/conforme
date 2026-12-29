use anyhow::{Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{ActivationMode, NormalizedConfig, NormalizedRule};

/// Kilo Code adapter (the Kilo CLI and the VS Code extension built on it).
///
/// Kilo is an OpenCode fork: it reads `AGENTS.md` (else `CLAUDE.md`, else
/// `CONTEXT.md`) plus the plain Markdown files of `.kilo/rules/`, skills from
/// `.kilo/skills/<name>/SKILL.md`, subagents from `.kilo/agents/<name>.md`,
/// and MCP servers from the `mcp` key of `kilo.jsonc`, in OpenCode's shape.
/// The legacy `.kilocode/` locations are still read.
pub struct KiloAdapter;

/// Kilo reads the first of these that exists.
const INSTRUCTION_FILES: &[&str] = &["AGENTS.md", "CLAUDE.md", "CONTEXT.md"];

/// The config files Kilo merges, lowest precedence first.
const CONFIG_FILES: &[&str] = &[
    "kilo.json",
    "kilo.jsonc",
    ".kilocode/kilo.json",
    ".kilocode/kilo.jsonc",
    ".kilo/kilo.json",
    ".kilo/kilo.jsonc",
];

/// Every project config file Kilo loads, lowest precedence first: `kilo`
/// then `opencode` at the root (config/config.ts), then each of
/// `ALL_CONFIG_FILES` in `.kilocode/` and `.kilo/`. conforme writes only the
/// `kilo` ones (`CONFIG_FILES`); the `opencode` ones are read too.
const LOADED_CONFIG_FILES: &[&str] = &[
    "kilo.json",
    "kilo.jsonc",
    "opencode.json",
    "opencode.jsonc",
    ".kilocode/kilo.jsonc",
    ".kilocode/kilo.json",
    ".kilocode/opencode.jsonc",
    ".kilocode/opencode.json",
    ".kilo/kilo.jsonc",
    ".kilo/kilo.json",
    ".kilo/opencode.jsonc",
    ".kilo/opencode.json",
];

/// The rule directories Kilo reads (top-level `*.md` files only).
const RULE_DIRS: &[&str] = &[".kilocode/rules", ".kilo/rules"];

/// The config file conforme merges into: the highest-precedence one that
/// exists, else `.kilo/kilo.jsonc`, where Kilo saves its own settings.
fn config_path(project_root: &Path) -> PathBuf {
    CONFIG_FILES
        .iter()
        .rev()
        .map(|name| project_root.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| project_root.join(".kilo").join("kilo.jsonc"))
}

fn rule_files(project_root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for dir in RULE_DIRS {
        let dir = project_root.join(dir);
        if !dir.is_dir() {
            continue;
        }
        let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
            .with_context(|| format!("failed to read {}", dir.display()))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "md"))
            .collect();
        found.sort();
        files.extend(found);
    }
    Ok(files)
}

/// Merge the `mcp` object of a later config file as Kilo does (`mergeProject`,
/// `packages/opencode/src/kilocode/config/config.ts`): by name and field by
/// field, except that a server of another type keeps only its switch and
/// timeout, and one sent to another URL loses its headers.
fn merge_servers(servers: &mut serde_json::Map<String, Value>, later: &Value) {
    for (name, entry) in later.as_object().into_iter().flatten() {
        let Some(base) = servers
            .get_mut(name)
            .filter(|b| b.is_object() && entry.is_object())
        else {
            // `null` removes the server.
            if entry.is_null() {
                servers.remove(name);
            } else {
                servers.insert(name.clone(), entry.clone());
            }
            continue;
        };
        let changes = |key: &str| entry.get(key).is_some_and(|v| base.get(key) != Some(v));
        let (retyped, moved) = (changes("type"), changes("url"));
        if let Some(fields) = base.as_object_mut() {
            if retyped {
                fields.retain(|key, _| key == "enabled" || key == "timeout");
            } else if moved {
                fields.remove("headers");
                fields.remove("oauth");
            }
        }
        crate::json_settings::merge_deep(base, entry);
    }
}

/// The first `{env:VAR}` or `{file:path}` of a project's markdown that Kilo
/// acts on: not `${env:VAR}`, nor on a line starting with `//` (`substitute`,
/// `packages/opencode/src/config/variable.ts`).
fn active_reference(text: &str) -> Option<&str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .find_map(|line| {
            line.match_indices('{').find_map(|(at, _)| {
                let token = &line[at..];
                let name = ["{env:", "{file:"]
                    .iter()
                    .find_map(|prefix| token.strip_prefix(prefix))?;
                let end = name.find('}').filter(|end| *end > 0)?;
                let length = token.len() - name.len() + end + 1;
                (!line[..at].ends_with('$')).then(|| &token[..length])
            })
        })
}

/// What Kilo does not load as written because its text holds a reference:
/// "environment references are not allowed in project config" drops the whole
/// file, silently for an instruction file (`session/instruction.ts` reads it
/// as empty).
fn reference_warnings(config: &NormalizedConfig) -> Vec<String> {
    let instructions = std::iter::once(&config.instructions)
        .chain(config.rules.iter().map(|rule| &rule.content))
        .map(|text| ("the instruction file (AGENTS.md)".to_string(), text));
    let skills = config
        .skills
        .iter()
        .map(|skill| (format!("skill {}", skill.name), &skill.content));
    let agents = config
        .agents
        .iter()
        .map(|agent| (format!("agent {}", agent.name), &agent.content));
    let mut warnings: Vec<String> = Vec::new();
    for (what, text) in instructions.chain(skills).chain(agents) {
        let Some(reference) = active_reference(text) else {
            continue;
        };
        let effect = if reference.starts_with("{env:") {
            format!("Kilo refuses it in a project and does not load {what} at all")
        } else {
            format!(
                "Kilo replaces it with that file's text, and does not load {what} at all when the \
                 file is outside the project"
            )
        };
        let warning =
            format!("{what} holds {reference}: {effect}; write ${reference} or reword it");
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
    warnings
}

/// An agent file Kilo loads as a built-in agent's override, not an agent.
fn is_builtin_agent_file(path: &Path) -> bool {
    path.file_stem()
        .is_some_and(|stem| crate::mcp::is_kilo_builtin_agent(&stem.to_string_lossy()))
}

impl AiToolAdapter for KiloAdapter {
    fn name(&self) -> &str {
        "Kilo Code"
    }

    fn id(&self) -> &str {
        "kilo"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join(".kilo").is_dir()
            || project_root.join(".kilocode").is_dir()
            || project_root.join("kilo.json").is_file()
            || project_root.join("kilo.jsonc").is_file()
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: false,
            skills: true,
            agents: true,
            mcp: true,
        }
    }

    fn reads_agents_md(&self, _project_root: &Path) -> bool {
        true
    }

    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        let mut files = crate::adapters::first_existing_file(project_root, INSTRUCTION_FILES);
        files.extend(
            RULE_DIRS
                .iter()
                .map(|dir| project_root.join(dir))
                .filter(|dir| dir.is_dir()),
        );
        files
    }

    /// `kilo.jsonc` holds the user's whole Kilo configuration; conforme only
    /// merges the `mcp` key into it.
    fn is_shared_file(&self, path: &Path) -> bool {
        path.file_name()
            .is_some_and(|name| name == "kilo.json" || name == "kilo.jsonc")
    }

    fn tool_warnings(&self, project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        let mut warnings = Vec::new();
        // Kilo also loads the root `opencode.json`, and refuses the whole
        // file when it holds the `{env:VAR}` references OpenCode resolves.
        for name in ["opencode.json", "opencode.jsonc"] {
            let path = project_root.join(name);
            if crate::config::read_text(&path).is_ok_and(|text| text.contains("{env:")) {
                warnings.push(format!(
                    "{name} holds {{env:VAR}} references, and Kilo refuses that file in a project; \
                     move OpenCode's settings to .opencode/opencode.json, which OpenCode reads and Kilo does not"
                ));
            }
        }
        warnings.extend(reference_warnings(config));
        let mut layers = crate::skills::AgentLayers::kilo();
        for name in LOADED_CONFIG_FILES {
            if let Ok(Some(root)) = crate::json_settings::load(&project_root.join(name)) {
                if let Some(agents) = root.get("agent") {
                    layers.add_entries(agents);
                }
            }
        }
        warnings.extend(crate::skills::turned_off_warnings(
            &layers,
            &config.agents,
            "Kilo's config (`disable`)",
        ));
        for server in &config.mcp_servers {
            let mut strings: Vec<&String> = match &server.transport {
                crate::config::McpTransport::Stdio { command, args } => {
                    std::iter::once(command).chain(args).collect()
                }
                crate::config::McpTransport::Http { url, headers }
                | crate::config::McpTransport::Sse { url, headers } => {
                    std::iter::once(url).chain(headers.values()).collect()
                }
            };
            strings.extend(
                server
                    .env
                    .iter()
                    .filter(|(key, value)| **value != format!("${{{key}}}"))
                    .map(|(_, value)| value),
            );
            if strings.iter().any(|s| s.contains("${")) {
                warnings.push(format!(
                    "MCP server {}: Kilo resolves no variable in a project config, so ${{VAR}} is \
                     sent as written; declare the server under another name in \
                     ~/.config/kilo/kilo.jsonc, where {{env:VAR}} works (the project entry \
                     overrides one of the same name)",
                    server.name
                ));
            }
        }
        warnings
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::subdirs(project_root.join(".kilo").join("skills")).recursive(),
            // `.kilo/agents/code.md` tunes Kilo's own Code agent: the user's.
            ManagedDir::files_except(
                project_root.join(".kilo").join("agents"),
                ".md",
                is_builtin_agent_file,
            )
            .recursive(),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let mut skills: Vec<crate::config::NormalizedSkill> = Vec::new();
        for base in [".kilo", ".kilocode"] {
            for dir in ["skills", "skill"] {
                for skill in crate::skills::read_skills_recursive(
                    &project_root.join(base).join(dir),
                    crate::skills::UNBOUNDED_SKILL_DEPTH,
                )? {
                    if !skills.iter().any(|s| s.name == skill.name) {
                        skills.push(skill);
                    }
                }
            }
        }

        // Later layers override earlier ones, field by field: the config
        // files, `.kilocode/` and its agent files, then `.kilo/` and its own.
        let mut layers = crate::skills::AgentLayers::kilo();
        let mut servers = serde_json::Map::new();
        for base in ["", ".kilocode", ".kilo"] {
            for name in LOADED_CONFIG_FILES
                .iter()
                .filter(|name| name.rsplit_once('/').map_or("", |(dir, _)| dir) == base)
            {
                let Some(root) = crate::json_settings::load(&project_root.join(name))? else {
                    continue;
                };
                if let Some(mcp) = root.get("mcp") {
                    merge_servers(&mut servers, mcp);
                }
                if let Some(agents) = root.get("agent") {
                    layers.add_entries(agents);
                }
            }
            if !base.is_empty() {
                for dir in ["agent", "agents"] {
                    layers.add_dir(&project_root.join(base).join(dir))?;
                }
            }
        }
        let agents = layers.finish(crate::mcp::is_kilo_builtin_agent);
        let mcp_servers = crate::mcp::KILO_SHAPE.read(&servers.into());

        let mut config = crate::markdown::read_native_agents_md(
            project_root,
            INSTRUCTION_FILES,
            NormalizedConfig {
                skills,
                agents,
                mcp_servers,
                ..Default::default()
            },
        )?;
        // Kilo loads every rule file in full, alongside the instructions.
        for path in rule_files(project_root)? {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let content = crate::config::read_text(&path)?;
            config.rules.retain(|r| r.name != name);
            config.rules.push(NormalizedRule {
                name,
                content: content.trim().to_string(),
                activation: ActivationMode::Always,
            });
        }
        Ok(config)
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        // Kilo reads AGENTS.md itself: no instruction file is written.
        let mut files = crate::skills::generate_skills(
            project_root,
            &config.skills,
            &crate::skills::KILO_SKILLS,
        )?;

        // An agent named like a built-in one (`code`, `ask`, …) would
        // override Kilo's own agent.
        let agents: Vec<_> = config
            .agents
            .iter()
            .filter(|a| !crate::mcp::is_kilo_builtin_agent(&a.name))
            .cloned()
            .collect();
        files.extend(crate::skills::generate_kilo_agents_md(
            project_root,
            &agents,
        )?);

        files.extend(crate::json_settings::server_settings_file(
            &config_path(project_root),
            "mcp",
            crate::mcp::KILO_SHAPE.build(&config.mcp_servers),
            &crate::mcp::KILO_SHAPE.owned_keys(),
            &[(
                "$schema",
                serde_json::Value::String("https://app.kilo.ai/config.json".to_string()),
            )],
        )?);
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{McpTransport, NormalizedAgent, NormalizedMcpServer};
    use std::collections::BTreeMap;

    #[test]
    fn test_generate_empty_config() {
        let files = KiloAdapter
            .generate(Path::new("/tmp/test"), &NormalizedConfig::default())
            .unwrap();
        assert!(files.is_empty());
    }

    fn read_project(files: &[(&str, &str)]) -> NormalizedConfig {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        KiloAdapter.read(dir.path()).unwrap()
    }

    /// Kilo merges its layers field by field, then drops an agent whose
    /// `disable` is true (`packages/opencode/src/agent/agent.ts`, v7.11.3).
    #[test]
    fn test_read_leaves_out_the_agents_kilo_turns_off() {
        let file = "---\ndescription: Review\n---\nReview.\n";
        let off = r#"{"agent":{"reviewer":{"disable":true}}}"#;
        let own = "---\ndescription: Review\ndisable: true\n---\nReview.\n";
        for files in [
            &[(".kilo/agents/reviewer.md", own)][..],
            &[("kilo.json", off), (".kilo/agents/reviewer.md", file)][..],
            // `.kilo/` is loaded after the whole of `.kilocode/`.
            &[
                (".kilocode/agents/reviewer.md", file),
                (".kilo/kilo.jsonc", off),
            ][..],
        ] {
            assert!(read_project(files).agents.is_empty(), "{files:?}");
        }
        let agents = read_project(&[
            (
                "kilo.json",
                r#"{"agent":{"reviewer":{"description":"R","prompt":"P","disable":true}}}"#,
            ),
            (
                ".kilo/kilo.jsonc",
                r#"{"agent":{"reviewer":{"disable":false}}}"#,
            ),
        ])
        .agents;
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].content, "P");
    }

    /// A later file changes fields of a server, its `enabled` switch included
    /// (`mergeProject`, `packages/opencode/src/kilocode/config/config.ts`).
    #[test]
    fn test_read_merges_mcp_servers_across_config_files() {
        let servers = read_project(&[
            (
                "kilo.json",
                r#"{"mcp":{
                    "off": {"type":"local","command":["a"]},
                    "on": {"type":"local","command":["b"],"enabled":false},
                    "moved": {"type":"remote","url":"https://a.example/mcp","headers":{"X":"1"}},
                    "retyped": {"type":"local","command":["c"],"environment":{"K":"v"}}
                }}"#,
            ),
            (
                ".kilo/kilo.jsonc",
                r#"{"mcp":{
                    "off": {"enabled":false},
                    "on": {"enabled":true},
                    "moved": {"url":"https://b.example/mcp"},
                    "retyped": {"type":"remote","url":"https://c.example/mcp"}
                }}"#,
            ),
        ])
        .mcp_servers;
        let find = |name: &str| servers.iter().find(|s| s.name == name);
        assert!(find("off").is_none());
        assert!(find("on").is_some());
        // Headers never follow a server to another URL.
        assert_eq!(
            find("moved").unwrap().transport,
            McpTransport::Http {
                url: "https://b.example/mcp".to_string(),
                headers: BTreeMap::new()
            }
        );
        let retyped = find("retyped").unwrap();
        assert!(matches!(retyped.transport, McpTransport::Http { .. }));
        assert!(retyped.env.is_empty());
    }

    #[test]
    fn test_mcp_has_no_env_references() {
        let tmp = tempfile::tempdir().unwrap();
        let config = NormalizedConfig {
            mcp_servers: vec![NormalizedMcpServer {
                name: "files".to_string(),
                transport: McpTransport::Stdio {
                    command: "npx".to_string(),
                    args: vec!["-y".to_string(), "server".to_string()],
                },
                env: BTreeMap::from([
                    ("TOKEN".to_string(), "${TOKEN}".to_string()),
                    ("MODE".to_string(), "ci".to_string()),
                ]),
            }],
            ..Default::default()
        };
        let files = KiloAdapter.generate(tmp.path(), &config).unwrap();
        let (path, json) = &files[0];
        assert_eq!(*path, tmp.path().join(".kilo").join("kilo.jsonc"));
        assert!(!json.contains("{env:"), "{json}");
        assert!(!json.contains("TOKEN"), "an inherited variable: {json}");
        assert!(json.contains("\"MODE\": \"ci\""), "{json}");
        assert!(json.contains("\"type\": \"local\""), "{json}");
    }

    #[test]
    fn test_builtin_agent_names_are_not_written() {
        let config = NormalizedConfig {
            agents: vec![
                NormalizedAgent {
                    name: "code".to_string(),
                    description: "Mine".to_string(),
                    content: "Code.".to_string(),
                    ..Default::default()
                },
                NormalizedAgent {
                    name: "reviewer".to_string(),
                    description: "Review".to_string(),
                    content: "Review.".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let files = KiloAdapter
            .generate(Path::new("/tmp/test"), &config)
            .unwrap();
        let paths: Vec<_> = files.iter().map(|(p, _)| p.clone()).collect();
        assert_eq!(
            paths,
            vec![PathBuf::from("/tmp/test/.kilo/agents/reviewer.md")]
        );
        assert!(files[0].1.contains("mode: subagent"));
    }

    #[test]
    fn test_references_kilo_refuses_are_reported() {
        for (text, found) in [
            ("Write `{env:TOKEN}` here.", Some("{env:TOKEN}")),
            ("a {file:./x.md} b", Some("{file:./x.md}")),
            ("Use ${env:TOKEN}.", None),
            ("  // {env:TOKEN}", None),
            ("{env:} and {other}", None),
        ] {
            assert_eq!(active_reference(text), found, "{text}");
        }
        let config = NormalizedConfig {
            instructions: "Set {env:TOKEN}.".to_string(),
            ..Default::default()
        };
        let warnings = KiloAdapter.warnings(Path::new("/tmp/test"), &config);
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("AGENTS.md") && w.contains("{env:TOKEN}")),
            "{warnings:?}"
        );
    }

    #[test]
    fn test_agent_layers_merge_field_by_field() {
        let agents = read_project(&[
            (
                "kilo.json",
                r#"{"agent":{"rev":{"description":"Old","model":"a/b","variant":"high","prompt":"Old."}}}"#,
            ),
            (
                ".kilo/agents/rev.md",
                "---\ndescription: New\n---\nNew.\n",
            ),
        ])
        .agents;
        assert_eq!(agents.len(), 1, "{agents:?}");
        assert_eq!(agents[0].description, "New");
        assert_eq!(agents[0].content, "New.");
        assert_eq!(agents[0].model.as_deref(), Some("a/b#high"));
    }
}
