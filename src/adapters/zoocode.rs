use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::adapters::{AiToolAdapter, ManagedDir};
use crate::config::{
    rule_file_name, ActivationMode, McpTransport, NormalizedConfig, NormalizedMcpServer,
    NormalizedRule,
};

/// The comment `generate` puts above a glob rule, since Zoo Code has no
/// activation modes.
const SCOPE_COMMENT: &str = "<!-- Intended scope: ";

/// `01-security` → `security`: the numeric prefix only orders the files.
/// Only the two- or three-digit prefixes conforme writes (`{:02}`) are
/// stripped: `2024-plan` is a name, not an order.
fn strip_order_prefix(stem: &str) -> &str {
    match stem.split_once('-') {
        Some((digits, rest))
            if (2..=3).contains(&digits.len())
                && digits.bytes().all(|b| b.is_ascii_digit())
                && !rest.is_empty() =>
        {
            rest
        }
        _ => stem,
    }
}

/// The comment `generate` puts above an agent-decision rule: when it applies.
const APPLY_WHEN_COMMENT: &str = "<!-- Apply when: ";

/// Read back the scope or apply-when comment `generate` writes above a glob or
/// agent-decision rule, so the rule keeps its activation when Zoo Code is the
/// source.
fn parse_scope_comment(content: &str) -> (ActivationMode, String) {
    let first_line = |prefix: &str| {
        let rest = content.strip_prefix(prefix)?;
        let (line, body) = rest.split_once('\n').unwrap_or((rest, ""));
        Some((line.trim_end().strip_suffix("-->")?.trim(), body.trim()))
    };
    if let Some((line, body)) = first_line(SCOPE_COMMENT) {
        let globs = crate::config::split_globs(line);
        if !globs.is_empty() {
            return (ActivationMode::GlobMatch(globs), body.to_string());
        }
    }
    if let Some((line, body)) = first_line(APPLY_WHEN_COMMENT).filter(|(l, _)| !l.is_empty()) {
        let description = line.to_string();
        return (
            ActivationMode::AgentDecision { description },
            body.to_string(),
        );
    }
    (ActivationMode::Always, content.to_string())
}

/// Whether Zoo Code refuses this server: it checks the URL of `.roo/mcp.json`
/// before expanding its references (`McpHub.ts`, `z.string().url()`), and one
/// invalid server makes it load none of the project's.
fn is_refused(server: &NormalizedMcpServer) -> bool {
    match &server.transport {
        McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => {
            crate::mcp::env_ref_in_url_origin(url, crate::mcp::EnvRefStyle::EnvColon)
        }
        McpTransport::Stdio { .. } => false,
    }
}

/// The `.roo/mcp.json` conforme writes, or `None` when there is nothing to
/// write. Existing entries keep the keys conforme does not own (`alwaysAllow`,
/// `disabledTools`, …), except `oauth` on a server that is no longer HTTP:
/// Zoo Code accepts it only on `streamable-http`.
fn mcp_file(
    project_root: &Path,
    servers: &[NormalizedMcpServer],
) -> Result<Option<(PathBuf, String)>> {
    let accepted: Vec<_> = servers.iter().filter(|s| !is_refused(s)).cloned().collect();
    let generated = crate::mcp::ZOOCODE_SHAPE.build(&accepted);
    let path = project_root.join(".roo").join("mcp.json");
    // With no server to write, the file is only touched to take out a refused
    // one already in it, which would keep Zoo Code from loading the others.
    if generated.is_empty() {
        let refused = servers.iter().filter(|s| is_refused(s));
        return without_servers(&path, refused.map(|s| s.name.as_str()));
    }
    let existing = crate::json_settings::load(&path)?;
    let mut merged = crate::json_settings::merge_server_entries(
        existing.as_ref().and_then(|file| file.get("mcpServers")),
        generated,
        &crate::mcp::ZOOCODE_SHAPE.owned_keys(),
    );
    for server in &accepted {
        if matches!(server.transport, McpTransport::Http { .. }) {
            continue;
        }
        if let Some(entry) = merged
            .get_mut(&server.name)
            .and_then(|entry| entry.as_object_mut())
        {
            entry.remove("oauth");
        }
    }
    let json = crate::json_settings::render(
        existing.as_ref(),
        &[("mcpServers", serde_json::Value::Object(merged))],
        &[],
    )?;
    Ok(Some((path, json)))
}

/// `path` without the entries of `names`, or `None` when it holds none of them.
fn without_servers<'a>(
    path: &Path,
    names: impl Iterator<Item = &'a str>,
) -> Result<Option<(PathBuf, String)>> {
    let mut names = names.peekable();
    if names.peek().is_none() {
        return Ok(None);
    }
    let existing = crate::json_settings::load(path)?;
    let Some(mut servers) = existing
        .as_ref()
        .and_then(|file| file.get("mcpServers"))
        .and_then(serde_json::Value::as_object)
        .cloned()
    else {
        return Ok(None);
    };
    let before = servers.len();
    for name in names {
        servers.remove(name);
    }
    if servers.len() == before {
        return Ok(None);
    }
    let json = crate::json_settings::render(
        existing.as_ref(),
        &[("mcpServers", serde_json::Value::Object(servers))],
        &[],
    )?;
    Ok(Some((path.to_path_buf(), json)))
}

/// Zoo Code (community fork of Roo Code) adapter.
/// Rules in .roo/rules/*.md — plain Markdown, NO YAML frontmatter.
/// Files loaded in alphabetical order. Mode-specific rules in .roo/rules-{mode}/.
pub struct ZooCodeAdapter;

impl AiToolAdapter for ZooCodeAdapter {
    fn name(&self) -> &str {
        "Zoo Code"
    }

    fn id(&self) -> &str {
        "zoocode"
    }

    // `.clinerules` is Cline's own file: Zoo Code reads it only as a legacy
    // fallback, so it does not mean Zoo Code is set up.
    fn detect(&self, project_root: &Path) -> bool {
        project_root.join(".roo").is_dir() || project_root.join(".roorules").exists()
    }

    fn capabilities(&self) -> crate::adapters::AdapterCapabilities {
        crate::adapters::AdapterCapabilities {
            activation_modes: false,
            skills: true,
            agents: false,
            mcp: true,
        }
    }

    /// Zoo Code writes its own per-server state (`alwaysAllow`,
    /// `disabledTools`) into `.roo/mcp.json`, so `remove`/`migrate` must
    /// never delete the file wholesale.
    fn is_shared_file(&self, path: &Path) -> bool {
        path.ends_with(Path::new(".roo/mcp.json"))
    }

    /// Zoo resolves only `${env:VAR}` and `${workspaceFolder}` in
    /// `.roo/mcp.json` (`McpHub.ts`, `injectVariables`); the other VS Code
    /// variables conforme passes through stay literal.
    fn tool_warnings(&self, _project_root: &Path, config: &NormalizedConfig) -> Vec<String> {
        const LITERAL: &[&str] = &[
            "${userHome}",
            "${workspaceFolderBasename}",
            "${pathSeparator}",
        ];
        config
            .mcp_servers
            .iter()
            .filter(|server| {
                crate::mcp::server_strings(server)
                    .iter()
                    .any(|(_, value)| LITERAL.iter().any(|var| value.contains(var)))
            })
            .map(|server| {
                format!(
                    "MCP server {}: Zoo Code resolves only ${{env:VAR}} and ${{workspaceFolder}}, \
                     so ${{userHome}}, ${{workspaceFolderBasename}} or ${{pathSeparator}} is sent \
                     as written; use an absolute path or an environment variable",
                    server.name
                )
            })
            .chain(crate::mcp::env_ref_losses(
                &config.mcp_servers,
                crate::mcp::EnvRefStyle::EnvColon,
                true,
                "Zoo Code",
            ))
            .chain(config.mcp_servers.iter().filter(|s| is_refused(s)).map(|server| {
                format!(
                    "MCP server {}: Zoo Code checks a URL before it resolves the variables in it, \
                     and one it refuses disables every server of .roo/mcp.json, so this server is \
                     not written there; keep variables out of the scheme, host and port",
                    server.name
                )
            }))
            .chain(config.skills.iter().filter(|skill| skill.manual_invocation).map(|skill| {
                format!("Zoo Code has no manual-only skill switch: {} may be invoked automatically", skill.name)
            }))
            .collect()
    }

    fn source_files(&self, project_root: &Path) -> Vec<PathBuf> {
        // `.roorules` is only read when `.roo/rules/` holds no rule.
        let rules_dir = project_root.join(".roo").join("rules");
        if crate::adapters::collect_rule_files(&rules_dir, "md").is_ok_and(|f| f.is_empty()) {
            crate::adapters::first_existing_file(project_root, &[".roorules"])
        } else {
            Vec::new()
        }
    }

    fn managed_directories(&self, project_root: &Path) -> Vec<ManagedDir> {
        vec![
            ManagedDir::files(project_root.join(".roo").join("rules"), ".md").recursive(),
            ManagedDir::subdirs(project_root.join(".roo").join("skills")),
        ]
    }

    fn read(&self, project_root: &Path) -> Result<NormalizedConfig> {
        let mut instructions = String::new();
        let mut rules = Vec::new();

        let rules_dir = project_root.join(".roo").join("rules");
        // Zoo Code reads `.roo/rules/` recursively, sorting by base name only.
        let rule_files = crate::adapters::collect_rule_files(&rules_dir, "md")?;
        for path in &rule_files {
            let content = crate::config::read_text(path)?;
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            // `NN-` only orders the files; it is not part of the rule's name.
            let name = strip_order_prefix(&stem).to_string();
            let (activation, body) = parse_scope_comment(content.trim());

            if crate::adapters::is_instructions_file(&rules_dir, path, &name, &activation) {
                instructions = body;
            } else {
                rules.push(NormalizedRule {
                    name,
                    content: body,
                    activation,
                });
            }
        }
        // Zoo Code falls back to `.roorules` when `.roo/rules/` is missing or
        // empty.
        let roorules = project_root.join(".roorules");
        if rule_files.is_empty() && roorules.is_file() {
            instructions = crate::config::read_text(&roorules)?.trim().to_string();
        }

        // Read skills and MCP back so a Zoo Code project round-trips as a source.
        let skills =
            crate::skills::read_skills_from_dir(&project_root.join(".roo").join("skills"))?;
        let mut mcp_servers = Vec::new();
        let mcp_path = project_root.join(".roo").join("mcp.json");
        if mcp_path.exists() {
            let mcp_content = crate::config::read_text(&mcp_path)?;
            mcp_servers = crate::mcp::ZOOCODE_SHAPE.read_file(&mcp_content)?;
            // A `url` without a `type` matches the SSE entry of Zoo's schema
            // first (`createServerTypeSchema`, `src/services/mcp/McpHub.ts`).
            let root = crate::json_settings::parse_jsonc(&mcp_content)?;
            for server in &mut mcp_servers {
                let entry = root.get("mcpServers").and_then(|s| s.get(&server.name));
                if let McpTransport::Http { url, headers } = &server.transport {
                    if entry.is_some_and(|entry| entry.get("type").is_none()) {
                        server.transport = McpTransport::Sse {
                            url: url.clone(),
                            headers: headers.clone(),
                        };
                    }
                }
            }
        }

        Ok(NormalizedConfig {
            instructions,
            rules,
            skills,
            mcp_servers,
            ..Default::default()
        })
    }

    fn generate_flat(
        &self,
        project_root: &Path,
        config: &NormalizedConfig,
    ) -> Result<Vec<(PathBuf, String)>> {
        let rules_dir = project_root.join(".roo").join("rules");
        let mut files = Vec::new();
        let mut idx = 0u32;

        // Zoo Code has no frontmatter — files are plain Markdown, loaded alphabetically.
        // Use numeric prefix for ordering: 00-general, 01-rule-name, etc., as
        // wide as the last index needs (`000-` from 100 files on), so file
        // names still sort in order.
        let count = config.rules.len() + usize::from(!config.instructions.is_empty());
        let width = count.saturating_sub(1).to_string().len().max(2);

        if !config.instructions.is_empty() {
            files.push((
                rules_dir.join(format!("{:0width$}-general.md", 0)),
                format!("{}\n", config.instructions),
            ));
            idx += 1;
        }

        for rule in &config.rules {
            let filename = format!("{:0width$}-{}.md", idx, rule_file_name(&rule.name));
            // Zoo Code doesn't support activation modes — all rules are always-on.
            // For glob/agent-decision rules, we include a comment noting the intended scope.
            let mut content = String::new();
            match &rule.activation {
                ActivationMode::GlobMatch(globs) => {
                    content.push_str(&format!("{SCOPE_COMMENT}{} -->\n\n", globs.join(", ")));
                }
                ActivationMode::AgentDecision { description } if !description.is_empty() => {
                    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
                    let description = description.replace("-->", "- ->");
                    content.push_str(&format!("{APPLY_WHEN_COMMENT}{description} -->\n\n"));
                }
                _ => {}
            }
            content.push_str(&rule.content);
            files.push((rules_dir.join(filename), format!("{}\n", content.trim())));
            idx += 1;
        }

        // Generate skills as .roo/skills/<name>/SKILL.md
        if !config.skills.is_empty() {
            files.extend(crate::skills::generate_skills(
                project_root,
                &config.skills,
                &crate::skills::ZOOCODE_SKILLS,
            )?);
        }

        // Merge MCP config into .roo/mcp.json. Zoo Code uses
        // `type: "streamable-http"` for HTTP servers (not bare "http").
        files.extend(mcp_file(project_root, &config.mcp_servers)?);

        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_adapter() -> ZooCodeAdapter {
        ZooCodeAdapter
    }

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
        assert!(ZooCodeAdapter
            .warnings(Path::new("/tmp/test"), &config)
            .iter()
            .any(|w| w.contains("manual-skill") && w.contains("automatically")));
    }

    #[test]
    fn test_rule_order_survives_a_hundred_rules() {
        // Zoo Code loads rules by file name: `100-x.md` must not sort
        // between `10-…` and `11-…`.
        let dir = tempfile::TempDir::new().unwrap();
        let config = NormalizedConfig {
            instructions: "Be helpful.".to_string(),
            rules: (0..101)
                .map(|i| crate::config::NormalizedRule {
                    name: format!("rule {i}"),
                    content: format!("Rule {i}."),
                    activation: crate::config::ActivationMode::Always,
                })
                .collect(),
            ..Default::default()
        };
        for (path, text) in make_adapter().generate(dir.path(), &config).unwrap() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        let read = make_adapter().read(dir.path()).unwrap();
        assert_eq!(read.instructions, "Be helpful.");
        let names: Vec<_> = read.rules.iter().map(|r| r.name.clone()).collect();
        let expected: Vec<_> = (0..101).map(|i| format!("rule-{i}")).collect();
        assert_eq!(names, expected);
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
        assert_eq!(files[0].0, Path::new("/tmp/test/.roo/rules/00-general.md"));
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
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].0, Path::new("/tmp/test/.roo/rules/00-general.md"));
        assert_eq!(
            files[1].0,
            Path::new("/tmp/test/.roo/rules/01-typescript.md")
        );
        assert_eq!(files[2].0, Path::new("/tmp/test/.roo/rules/02-security.md"));
        assert!(files[1].1.contains("Use strict mode."));
        assert!(files[2].1.contains("No eval."));
    }

    #[test]
    fn test_generate_glob_rule_has_comment() {
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![NormalizedRule {
                name: "TypeScript".to_string(),
                content: "Use strict mode.".to_string(),
                activation: ActivationMode::GlobMatch(vec![
                    "**/*.ts".to_string(),
                    "**/*.tsx".to_string(),
                ]),
            }],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0]
            .1
            .contains("<!-- Intended scope: **/*.ts, **/*.tsx -->"));
        assert!(files[0].1.contains("Use strict mode."));
    }

    #[test]
    fn test_generate_with_skills() {
        use crate::config::NormalizedSkill;
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![],
            skills: vec![NormalizedSkill {
                name: "deploy".to_string(),
                description: "Deploy the app".to_string(),
                content: "Run deploy.".to_string(),
                allowed_tools: vec![],
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = adapter.generate(Path::new("/tmp/test"), &config).unwrap();
        assert_eq!(files.len(), 2); // SKILL.md + conforme marker
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .contains(".roo/skills/deploy/SKILL.md"));
        assert!(files[0].1.contains("name: deploy"));
        assert!(files[0].1.contains("description: Deploy the app"));
    }

    #[test]
    fn test_generate_with_mcp() {
        let adapter = make_adapter();
        let config = NormalizedConfig {
            instructions: String::new(),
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
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, Path::new("/tmp/test/.roo/mcp.json"));
        assert!(files[0].1.contains("mcpServers"));
        assert!(files[0].1.contains("\"fs\""));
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
        assert!(files.is_empty());
    }

    #[test]
    fn test_only_order_prefixes_are_stripped() {
        assert_eq!(strip_order_prefix("01-security"), "security");
        assert_eq!(strip_order_prefix("100-late"), "late");
        assert_eq!(strip_order_prefix("2024-plan"), "2024-plan");
        assert_eq!(strip_order_prefix("1-intro"), "1-intro");
        assert_eq!(strip_order_prefix("general"), "general");
    }

    #[test]
    fn test_a_url_zoo_refuses_is_left_out_with_a_warning() {
        // Zoo Code v3.104.1 McpHub.ts: `url: z.string().url()` runs before
        // `injectVariables`, and a project file that fails loads no server.
        let http = |name: &str, url: &str| NormalizedMcpServer {
            name: name.to_string(),
            transport: McpTransport::Http {
                url: url.to_string(),
                headers: Default::default(),
            },
            env: Default::default(),
        };
        let config = NormalizedConfig {
            mcp_servers: vec![
                http("hosted", "https://${API_HOST}/mcp"),
                http("tenant", "https://x.dev/${TENANT}/mcp"),
            ],
            ..Default::default()
        };
        let root = Path::new("/tmp/test");

        let files = make_adapter().generate(root, &config).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, Path::new("/tmp/test/.roo/mcp.json"));
        assert!(files[0].1.contains("https://x.dev/${env:TENANT}/mcp"));
        assert!(!files[0].1.contains("hosted"), "{}", files[0].1);

        let warnings = make_adapter().warnings(root, &config);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("MCP server hosted"), "{warnings:?}");
    }

    #[test]
    fn test_oauth_is_kept_on_http_servers_only() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join(".roo")).unwrap();
        std::fs::write(
            dir.path().join(".roo/mcp.json"),
            r#"{"mcpServers": {
              "http": {"type": "streamable-http", "url": "https://x.dev/mcp",
                       "oauth": {"clientId": "a"}, "alwaysAllow": ["t"]},
              "moved": {"type": "streamable-http", "url": "https://y.dev/mcp",
                        "oauth": {"clientId": "b"}, "alwaysAllow": ["t"]}
            }}"#,
        )
        .unwrap();
        let server = |name: &str, transport| NormalizedMcpServer {
            name: name.to_string(),
            transport,
            env: Default::default(),
        };
        let config = NormalizedConfig {
            mcp_servers: vec![
                server(
                    "http",
                    McpTransport::Http {
                        url: "https://x.dev/mcp".to_string(),
                        headers: Default::default(),
                    },
                ),
                server(
                    "moved",
                    McpTransport::Stdio {
                        command: "y-server".to_string(),
                        args: vec![],
                    },
                ),
            ],
            ..Default::default()
        };

        let files = make_adapter().generate(dir.path(), &config).unwrap();
        let json: serde_json::Value = serde_json::from_str(&files[0].1).unwrap();
        assert_eq!(json["mcpServers"]["http"]["oauth"]["clientId"], "a");
        assert_eq!(json["mcpServers"]["moved"]["command"], "y-server");
        assert!(json["mcpServers"]["moved"].get("oauth").is_none());
        // Zoo's own state survives on both.
        assert_eq!(json["mcpServers"]["moved"]["alwaysAllow"][0], "t");
    }

    #[test]
    fn test_a_refused_server_leaves_the_file_when_no_other_is_left() {
        // An older sync wrote the server: left there, it makes Zoo Code
        // refuse the whole file, the user's own servers included.
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join(".roo/mcp.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let config = NormalizedConfig {
            mcp_servers: vec![NormalizedMcpServer {
                name: "api".into(),
                transport: McpTransport::Http {
                    url: "https://${API_HOST}/mcp".to_string(),
                    headers: Default::default(),
                },
                env: Default::default(),
            }],
            ..Default::default()
        };
        std::fs::write(
            &path,
            r#"{"mcpServers":{"api":{"type":"streamable-http","url":"https://${env:API_HOST}/mcp"},"off":{"command":"x","disabled":true}}}"#,
        )
        .unwrap();
        let files = make_adapter().generate(dir.path(), &config).unwrap();
        let (_, json) = files.iter().find(|(file, _)| *file == path).unwrap();
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        assert!(json["mcpServers"].get("api").is_none());
        assert_eq!(json["mcpServers"]["off"]["command"], "x");

        // Without it, there is still nothing to write.
        std::fs::write(&path, r#"{"mcpServers":{"mine":{"command":"x"}}}"#).unwrap();
        let files = make_adapter().generate(dir.path(), &config).unwrap();
        assert!(files.iter().all(|(file, _)| *file != path));
    }

    #[test]
    fn test_url_without_type_is_sse() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".roo")).unwrap();
        std::fs::write(
            dir.path().join(".roo/mcp.json"),
            r#"{"mcpServers":{"bare":{"url":"https://a.example/mcp"},"http":{"type":"streamable-http","url":"https://b.example/mcp"}}}"#,
        )
        .unwrap();
        for server in ZooCodeAdapter.read(dir.path()).unwrap().mcp_servers {
            let is_sse = matches!(server.transport, McpTransport::Sse { .. });
            assert_eq!(is_sse, server.name == "bare", "{server:?}");
        }
    }
}
