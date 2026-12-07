//! Round-trip tests: write config → read back → compare.
//! Validates that adapters with read() support can faithfully
//! round-trip a NormalizedConfig through write → read.

use conforme::adapters::AiToolAdapter;
use conforme::config::{
    ActivationMode, McpTransport, NormalizedAgent, NormalizedConfig, NormalizedMcpServer,
    NormalizedRule, NormalizedSkill,
};
use std::fs;
use tempfile::TempDir;

/// A config exercising skills, an agent, and both MCP transports — used to
/// verify the read()/generate() round-trip for those features.
fn rich_config() -> NormalizedConfig {
    NormalizedConfig {
        instructions: "Be helpful.".to_string(),
        rules: vec![],
        skills: vec![NormalizedSkill {
            name: "deploy".to_string(),
            description: "Deploy the app".to_string(),
            content: "Run deploy.".to_string(),
            allowed_tools: vec![],
            ..Default::default()
        }],
        agents: vec![NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Review code".to_string(),
            content: "Look for bugs.".to_string(),
            model: Some("sonnet".to_string()),
            tools: vec!["Read".to_string(), "Grep".to_string()],
            ..Default::default()
        }],
        mcp_servers: vec![
            NormalizedMcpServer {
                name: "fs".to_string(),
                transport: McpTransport::Stdio {
                    command: "npx".to_string(),
                    args: vec!["-y".to_string(), "@mcp/fs".to_string()],
                },
                env: Default::default(),
            },
            NormalizedMcpServer {
                name: "api".to_string(),
                transport: McpTransport::Http {
                    url: "https://example.com/mcp".to_string(),
                    headers: Default::default(),
                },
                env: Default::default(),
            },
        ],
        plugins: Vec::new(),
        plugin_refs: Vec::new(),
        marketplaces: Vec::new(),
        hooks: Vec::new(),
    }
}

fn mcp_names(config: &NormalizedConfig) -> Vec<String> {
    let mut names: Vec<String> = config.mcp_servers.iter().map(|s| s.name.clone()).collect();
    names.sort();
    names
}

fn find_http_url(config: &NormalizedConfig, name: &str) -> Option<String> {
    config
        .mcp_servers
        .iter()
        .find(|s| s.name == name)
        .and_then(|s| match &s.transport {
            McpTransport::Http { url, .. } => Some(url.clone()),
            _ => None,
        })
}

fn roundtrip_config() -> NormalizedConfig {
    NormalizedConfig {
        instructions: "Be helpful and concise.".to_string(),
        rules: vec![
            NormalizedRule {
                name: "TypeScript".to_string(),
                content: "Use strict mode.".to_string(),
                activation: ActivationMode::Always,
            },
            NormalizedRule {
                name: "API Rules".to_string(),
                content: "Follow REST conventions.".to_string(),
                activation: ActivationMode::GlobMatch(vec!["src/api/**".to_string()]),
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

/// Codex's warnings, without the one about project trust: that one depends
/// on the user's `~/.codex/config.toml` (covered in tests/integration.rs with
/// an isolated `CODEX_HOME`).
fn codex_warnings(root: &std::path::Path, config: &NormalizedConfig) -> Vec<String> {
    conforme::adapters::codex::CodexAdapter
        .warnings(root, config)
        .into_iter()
        .filter(|warning| !warning.contains("only in a trusted project"))
        .collect()
}

fn setup_tool(dir: &TempDir, tool: &str) {
    match tool {
        "grok" => fs::create_dir_all(dir.path().join(".cursor")).unwrap(),
        "claude" => fs::create_dir_all(dir.path().join(".claude")).unwrap(),
        "devin" => fs::create_dir_all(dir.path().join(".devin")).unwrap(),
        "copilot" => {
            fs::create_dir_all(dir.path().join(".github")).unwrap();
            fs::write(
                dir.path().join(".github").join("copilot-instructions.md"),
                "",
            )
            .unwrap();
        }
        "kiro" => fs::create_dir_all(dir.path().join(".kiro")).unwrap(),
        "zoocode" => fs::create_dir_all(dir.path().join(".roo")).unwrap(),
        _ => {}
    }
}

#[test]
fn test_roundtrip_cursor() {
    let adapter = conforme::adapters::grok::GrokAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "grok");

    let config = roundtrip_config();
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.instructions, config.instructions);
    // Cursor writes always-rule as a separate .mdc file, so both rules come back
    assert_eq!(read_config.rules.len(), 2);
    // Verify the glob rule preserved its activation
    let glob_rule = read_config
        .rules
        .iter()
        .find(|r| matches!(&r.activation, ActivationMode::GlobMatch(_)))
        .unwrap();
    assert!(glob_rule.content.contains("Follow REST conventions."));
}

#[test]
fn test_roundtrip_claude() {
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "claude");

    let config = roundtrip_config();
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    // Claude inlines always-rules into CLAUDE.md
    assert!(read_config.instructions.contains("Be helpful and concise."));
    assert!(read_config.instructions.contains("Use strict mode."));
    // Glob rule goes to a separate file
    assert_eq!(read_config.rules.len(), 1);
    assert!(matches!(
        &read_config.rules[0].activation,
        ActivationMode::GlobMatch(g) if g.contains(&"src/api/**".to_string())
    ));
}

#[test]
fn test_roundtrip_devin() {
    let adapter = conforme::adapters::devin::DevinAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "devin");

    let config = roundtrip_config();
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.instructions, config.instructions);
    assert_eq!(read_config.rules.len(), 2);
}

#[test]
fn test_roundtrip_copilot() {
    let adapter = conforme::adapters::copilot::CopilotAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "copilot");

    let config = roundtrip_config();
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    // Copilot inlines always-rules into copilot-instructions.md
    assert!(read_config.instructions.contains("Be helpful and concise."));
    assert!(read_config.instructions.contains("Use strict mode."));
    // Glob rule goes to .github/instructions/
    assert_eq!(read_config.rules.len(), 1);
}

#[test]
fn test_roundtrip_kiro() {
    let adapter = conforme::adapters::kiro::KiroAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "kiro");

    let config = roundtrip_config();
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.instructions, config.instructions);
    assert_eq!(read_config.rules.len(), 2);
    // Verify glob rule preserved
    let glob_rule = read_config
        .rules
        .iter()
        .find(|r| matches!(&r.activation, ActivationMode::GlobMatch(_)))
        .unwrap();
    assert!(glob_rule.content.contains("Follow REST conventions."));
}

#[test]
fn test_roundtrip_zoocode() {
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "zoocode");

    let config = NormalizedConfig {
        instructions: "Be helpful.".to_string(),
        rules: vec![NormalizedRule {
            name: "Security".to_string(),
            content: "No eval.".to_string(),
            activation: ActivationMode::Always,
        }],
        ..Default::default()
    };
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.instructions, "Be helpful.");
    assert_eq!(read_config.rules.len(), 1);
    assert!(read_config.rules[0].content.contains("No eval."));
}

#[test]
fn test_roundtrip_claude_agent_color() {
    // Claude-specific color + permissionMode must survive write → read.
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "claude");

    let config = NormalizedConfig {
        agents: vec![NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Review code".to_string(),
            content: "Look for bugs.".to_string(),
            model: Some("opus".to_string()),
            tools: vec!["Read".to_string(), "Grep".to_string()],
            color: Some("cyan".to_string()),
            permission_mode: Some("plan".to_string()),
        }],
        ..Default::default()
    };
    adapter.write(dir.path(), &config).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.agents.len(), 1);
    let agent = &read_config.agents[0];
    assert_eq!(agent.color.as_deref(), Some("cyan"));
    assert_eq!(agent.permission_mode.as_deref(), Some("plan"));
    assert_eq!(agent.model.as_deref(), Some("opus"));
    assert_eq!(agent.tools, vec!["Read", "Grep"]);
}

#[test]
fn test_roundtrip_cursor_skills() {
    let adapter = conforme::adapters::grok::GrokAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "grok");

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.skills[0].description, "Deploy the app");
    // Cursor writes subagents (.md) and mcp.json too.
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
}

#[test]
fn test_roundtrip_copilot_skills_agents_mcp() {
    let adapter = conforme::adapters::copilot::CopilotAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "copilot");

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    // `sonnet` is a Claude Code alias, not a Copilot model: it is left out.
    assert_eq!(read_config.agents[0].model, None);
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_kiro_skills_agents_mcp() {
    let adapter = conforme::adapters::kiro::KiroAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "kiro");

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
}

#[test]
fn test_roundtrip_gemini_skills_agents_mcp() {
    let adapter = conforme::adapters::gemini::GeminiAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    // Gemini writes httpUrl (no type) — parser must still recover the HTTP URL.
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_zed_skills_mcp() {
    let adapter = conforme::adapters::zed::ZedAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    // Zed context_servers with a bare `url` (no type) must parse as HTTP.
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_devin_skills() {
    let adapter = conforme::adapters::devin::DevinAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "devin");

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    // Devin Local reads project MCP servers from `.devin/mcp_config.json`.
    assert!(dir.path().join(".devin/mcp_config.json").exists());
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_zoocode_skills_mcp() {
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "zoocode");

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_codex_skills() {
    let adapter = conforme::adapters::codex::CodexAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.skills[0].content, "Run deploy.");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_codex_config_merge_preserves_user_settings() {
    let adapter = conforme::adapters::codex::CodexAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".codex")).unwrap();
    fs::write(
        dir.path().join(".codex/config.toml"),
        // A disabled server of Codex's own is kept (the source decides which
        // enabled servers exist), its tuning keys with it.
        "# Keep this comment\nmodel = \"gpt-test\"\n\n[mcp_servers.local]\nurl = \"http://localhost:3000/mcp\"\nstartup_timeout_sec = 20\nenabled = false\n",
    )
    .unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();

    let content = fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(content.contains("# Keep this comment"));
    assert!(content.contains("model = \"gpt-test\""));
    assert!(content.contains("[mcp_servers.local]"));
    assert!(content.contains("startup_timeout_sec = 20"));
    assert!(content.contains("[mcp_servers.fs]"));
    assert!(content.contains("[mcp_servers.api]"));
}

#[test]
fn test_roundtrip_deepseek_skills() {
    let adapter = conforme::adapters::deepseek::DeepSeekAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();

    // Skills land in the harness-native project root.
    let skill = dir.path().join(".dsh/skills/deploy/SKILL.md");
    assert!(skill.exists());

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.skills[0].description, "Deploy the app");
    // The harness has no project-scoped MCP file and no user-defined agents.
    assert!(read_config.mcp_servers.is_empty());
    assert!(read_config.agents.is_empty());
}

#[test]
fn test_roundtrip_opencode_skills_agents_mcp() {
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    let read_config = adapter.read(dir.path()).unwrap();

    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    // OpenCode stores `command` as a single [cmd, ...args] array with
    // `type: local`/`remote`, so it needs its own parser.
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
    let fs_server = read_config
        .mcp_servers
        .iter()
        .find(|s| s.name == "fs")
        .unwrap();
    match &fs_server.transport {
        McpTransport::Stdio { command, args } => {
            assert_eq!(command, "npx");
            assert_eq!(args, &["-y".to_string(), "@mcp/fs".to_string()]);
        }
        other => panic!("expected stdio transport, got {other:?}"),
    }
}

#[test]
fn test_roundtrip_antigravity_rules_skills_agents_mcp() {
    let adapter = conforme::adapters::antigravity::AntigravityAdapter;
    let dir = tempfile::tempdir().unwrap();
    adapter.write(dir.path(), &rich_config()).unwrap();
    assert!(dir.path().join(".agents/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".agents/agents/reviewer.md").exists());
    assert!(dir.path().join(".agents/mcp_config.json").exists());

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_kilo_skills_agents_mcp() {
    let adapter = conforme::adapters::kilo::KiloAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    assert!(dir.path().join(".kilo/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".kilo/agents/reviewer.md").exists());
    let settings = fs::read_to_string(dir.path().join(".kilo/kilo.jsonc")).unwrap();
    assert!(!settings.contains("{env:"), "{settings}");

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_kilo_reads_rules_legacy_locations_and_keeps_its_settings() {
    let adapter = conforme::adapters::kilo::KiloAdapter;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kilo/rules")).unwrap();
    fs::write(root.join(".kilo/rules/style.md"), "Use tabs.\n").unwrap();
    write_skill(&root.join(".kilocode/skills/legacy"), "legacy");
    fs::write(
        root.join("kilo.jsonc"),
        "{\n  // my model\n  \"model\": \"anthropic/claude-sonnet-4-5\",\n  \"mcp\": { \"mine\": { \"type\": \"remote\", \"url\": \"https://mine.example/mcp\" } }\n}\n",
    )
    .unwrap();

    let read = adapter.read(root).unwrap();
    assert_eq!(read.rules.len(), 1);
    assert_eq!(read.rules[0].name, "style");
    assert_eq!(read.rules[0].content, "Use tabs.");
    assert_eq!(read.skills[0].name, "legacy");
    assert_eq!(mcp_names(&read), vec!["mine"]);

    // The existing root kilo.jsonc is the file merged into, comments kept.
    adapter.write(root, &rich_config()).unwrap();
    assert!(!root.join(".kilo/kilo.jsonc").exists());
    let settings = fs::read_to_string(root.join("kilo.jsonc")).unwrap();
    assert!(settings.contains("// my model"), "{settings}");
    assert!(settings.contains("\"model\""), "{settings}");
    assert!(settings.contains("\"fs\""), "{settings}");
    assert!(adapter
        .source_files(root)
        .contains(&root.join(".kilo/rules")));
}

#[test]
fn test_opencode_reads_agents_md_else_claude_md() {
    // "In any directory without an `AGENTS.md`, OpenCode reads `CLAUDE.md`
    // instead" (https://opencode.ai/docs/instructions/, again since v2.3.1);
    // OpenCode 1's CONTEXT.md fallback is gone.
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".opencode")).unwrap();
    fs::write(dir.path().join("CONTEXT.md"), "Legacy context.\n").unwrap();
    assert_eq!(adapter.read(dir.path()).unwrap().instructions, "");
    assert!(adapter.source_files(dir.path()).is_empty());

    fs::write(dir.path().join("CLAUDE.md"), "Claude.\n").unwrap();
    assert_eq!(adapter.read(dir.path()).unwrap().instructions, "Claude.");
    assert_eq!(
        adapter.source_files(dir.path()),
        vec![dir.path().join("CLAUDE.md")]
    );

    fs::write(dir.path().join("AGENTS.md"), "Agents.\n").unwrap();
    assert_eq!(adapter.read(dir.path()).unwrap().instructions, "Agents.");
    assert_eq!(
        adapter.source_files(dir.path()),
        vec![dir.path().join("AGENTS.md")]
    );
}

#[test]
fn test_kilo_scout_agent_is_left_to_kilo() {
    // Kilo's experimental `scout` subagent is built in: a synced agent of
    // that name would clash with it.
    let adapter = conforme::adapters::kilo::KiloAdapter;
    let dir = TempDir::new().unwrap();
    let config = NormalizedConfig {
        agents: vec![conforme::config::NormalizedAgent {
            name: "scout".to_string(),
            description: "Mine".to_string(),
            content: "Scout.".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(adapter.generate(dir.path(), &config).unwrap().is_empty());
}

/// A variable reference a tool will not resolve is written as is: the
/// adapter must say so (`warnings`), never lose it silently.
#[test]
fn test_unresolved_variable_references_are_warned_about() {
    let server = |name: &str, transport: McpTransport, env: &[(&str, &str)]| NormalizedMcpServer {
        name: name.to_string(),
        transport,
        env: env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    let stdio = |command: &str, args: &[&str]| McpTransport::Stdio {
        command: command.to_string(),
        args: args.iter().map(|a| a.to_string()).collect(),
    };
    let http = |url: &str, headers: &[(&str, &str)]| McpTransport::Http {
        url: url.to_string(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    let config = |servers: Vec<NormalizedMcpServer>| NormalizedConfig {
        mcp_servers: servers,
        ..Default::default()
    };
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    // Codex forwards `NAME=${NAME}`, `Bearer ${VAR}` and an exact `${VAR}`
    // header by name (codex-rs/config/src/mcp_types.rs); nothing else.
    let forwarded = config(vec![
        server("fs", stdio("npx", &["fs"]), &[("TOKEN", "${TOKEN}")]),
        server(
            "api",
            http(
                "https://x.dev/mcp",
                &[("Authorization", "Bearer ${API}"), ("X-Key", "${KEY}")],
            ),
            &[],
        ),
    ]);
    assert!(codex_warnings(root, &forwarded).is_empty());
    for literal in [
        server("a", stdio("npx", &["--root", "${HOME}/src"]), &[]),
        server("b", stdio("npx", &[]), &[("TOKEN", "${OTHER}")]),
        server(
            "c",
            http("https://x.dev/mcp", &[("X-Key", "key=${KEY}")]),
            &[],
        ),
    ] {
        let name = literal.name.clone();
        assert_eq!(
            codex_warnings(root, &config(vec![literal])).len(),
            1,
            "{name}"
        );
    }

    // Zed expands no variable at all.
    let zed = conforme::adapters::zed::ZedAdapter;
    assert_eq!(zed.warnings(root, &forwarded).len(), 2);
    assert!(zed
        .warnings(root, &config(vec![server("p", stdio("npx", &["fs"]), &[])]))
        .is_empty());

    // Zoo Code resolves only `${env:VAR}` and `${workspaceFolder}`.
    let zoo = conforme::adapters::zoocode::ZooCodeAdapter;
    assert!(zoo.warnings(root, &forwarded).is_empty());
    assert!(zoo
        .warnings(
            root,
            &config(vec![server(
                "w",
                stdio("npx", &["${workspaceFolder}"]),
                &[]
            )])
        )
        .is_empty());
    assert_eq!(
        zoo.warnings(
            root,
            &config(vec![server("h", stdio("npx", &["${userHome}/x"]), &[])])
        )
        .len(),
        1
    );
}

/// Codex, Zed and Vibe write an SSE server as streamable HTTP and must say so;
/// Claude is not warned.
#[test]
fn test_sse_is_warned_about_where_it_cannot_be_written() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let config = NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "s".to_string(),
            transport: McpTransport::Sse {
                url: "https://x.dev/sse".to_string(),
                headers: Default::default(),
            },
            env: Default::default(),
        }],
        ..Default::default()
    };
    let warning = |tool: &str| {
        format!(
            "MCP server s: {tool} has no SSE transport, so it is written as streamable \
             HTTP and connects only if the server speaks that too"
        )
    };
    let zed = conforme::adapters::zed::ZedAdapter;
    let vibe = conforme::adapters::vibe::VibeAdapter;
    let claude = conforme::adapters::claude::ClaudeAdapter;
    assert_eq!(codex_warnings(root, &config), vec![warning("Codex")]);
    assert_eq!(zed.warnings(root, &config), vec![warning("Zed")]);
    assert_eq!(vibe.warnings(root, &config), vec![warning("Mistral Vibe")]);
    assert!(claude.warnings(root, &config).is_empty());
}

/// One SSE server written by every MCP-capable adapter and read back. Claude,
/// Cursor, Copilot, Zoo Code, Gemini and Devin keep the SSE transport. Kiro
/// writes no marker, so it reads back as HTTP: the loss is asserted, not hidden.
/// The other adapters write it as streamable HTTP.
#[test]
fn test_sse_survives_where_the_tool_can_hold_it() {
    const URL: &str = "https://x.dev/sse";
    let config = NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "s".to_string(),
            transport: McpTransport::Sse {
                url: URL.to_string(),
                headers: Default::default(),
            },
            env: Default::default(),
        }],
        ..Default::default()
    };
    for adapter in conforme::adapters::all_adapters() {
        if !adapter.capabilities().mcp {
            continue;
        }
        let dir = TempDir::new().unwrap();
        adapter.write(dir.path(), &config).unwrap();
        let read_config = adapter.read(dir.path()).unwrap();
        let server = read_config
            .mcp_servers
            .iter()
            .find(|s| s.name == "s")
            .unwrap_or_else(|| panic!("{}: server s was not read back", adapter.id()));
        match adapter.id() {
            "claude" | "grok" | "copilot" | "zoocode" | "gemini" | "devin" => {
                assert!(
                    matches!(&server.transport, McpTransport::Sse { url, .. } if url == URL),
                    "{}: expected SSE, got {:?}",
                    adapter.id(),
                    server.transport
                );
            }
            "kiro" | "opencode" | "kilo" | "codex" | "zed" | "vibe" | "antigravity" => {
                assert!(
                    matches!(&server.transport, McpTransport::Http { url, .. } if url == URL),
                    "{}: expected HTTP, got {:?}",
                    adapter.id(),
                    server.transport
                );
            }
            other => panic!("{other} has MCP but no expected SSE transport"),
        }
    }
}

#[test]
fn test_kilo_reads_the_opencode_files_kilo_loads() {
    // Kilo loads `kilo` then `opencode` config files at the root and in each
    // `.kilocode`/`.kilo` directory (config/config.ts `["kilo", "opencode"]`,
    // kilocode/config/config.ts `ALL_CONFIG_FILES`), later ones winning.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let server = |url: &str| {
        format!("{{\"mcp\":{{\"api\":{{\"type\":\"remote\",\"url\":\"{url}\"}},\"only-{}\":{{\"type\":\"remote\",\"url\":\"{url}\"}}}}}}", url.len())
    };
    fs::create_dir_all(root.join(".kilo")).unwrap();
    fs::write(
        root.join("opencode.json"),
        server("https://root.example/mcp"),
    )
    .unwrap();
    fs::write(
        root.join(".kilo/opencode.json"),
        server("https://kilo-dir.example/mcp"),
    )
    .unwrap();
    let config = conforme::adapters::kilo::KiloAdapter.read(root).unwrap();
    assert_eq!(
        find_http_url(&config, "api").as_deref(),
        Some("https://kilo-dir.example/mcp")
    );
    assert_eq!(config.mcp_servers.len(), 3, "{:?}", mcp_names(&config));
}

#[test]
fn test_hand_written_builtin_agent_overrides_are_never_swept() {
    // conforme never writes an agent named like OpenCode's or Kilo's built-in
    // ones, so such a file is the user's override and no orphan.
    let cases: [(Box<dyn conforme::adapters::AiToolAdapter>, &str); 2] = [
        (
            Box::new(conforme::adapters::opencode::OpenCodeAdapter),
            ".opencode/agents/build.md",
        ),
        (
            Box::new(conforme::adapters::kilo::KiloAdapter),
            ".kilo/agents/debug.md",
        ),
    ];
    for (adapter, file) in cases {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "---\ndescription: Mine\n---\nBuild.\n").unwrap();
        let config = NormalizedConfig {
            instructions: "Hi.".into(),
            ..Default::default()
        };
        let orphans = conforme::adapters::find_orphans(
            &adapter.managed_directories(dir.path()),
            &adapter.generate(dir.path(), &config).unwrap(),
        )
        .unwrap();
        assert!(orphans.is_empty(), "{}: {orphans:?}", adapter.id());
    }
}

#[test]
fn test_vibe_builtin_agent_names_are_left_to_vibe() {
    // Vibe lets a custom agent file replace a built-in one ("Custom agent '%s'
    // overrides builtin agent", agents/registry.py): a synced `ask` subagent
    // would remove the Ask mode, and `accept-edits`, the default start
    // agent, would make Vibe refuse to start. `main` is reserved: Vibe 3.0.3+
    // refuses `main.toml`. Vibe 3 has no built-in `plan`, so one is written.
    let adapter = conforme::adapters::vibe::VibeAdapter;
    let dir = TempDir::new().unwrap();
    let agent = |name: &str| conforme::config::NormalizedAgent {
        name: name.to_string(),
        description: "Mine".to_string(),
        content: "Do it.".to_string(),
        ..Default::default()
    };
    let config = NormalizedConfig {
        agents: [
            "ask",
            "main",
            "accept-edits",
            "smart-approve",
            "auto-approve",
            "explore",
            "default",
        ]
        .into_iter()
        .map(agent)
        .collect(),
        ..Default::default()
    };
    assert!(adapter.generate(dir.path(), &config).unwrap().is_empty());
    assert!(!adapter.warnings(dir.path(), &config).is_empty());
    let plan = NormalizedConfig {
        agents: vec![agent("plan")],
        ..Default::default()
    };
    let written = adapter.generate(dir.path(), &plan).unwrap();
    assert_eq!(written.len(), 1);
    assert!(written[0].0.ends_with(".vibe/agents/plan.toml"));

    // Vibe 3.2.1 removed the built-in Lean agent. A custom subagent with
    // that name must be generated and must round-trip.
    let lean = NormalizedConfig {
        agents: vec![agent("lean")],
        ..Default::default()
    };
    let written = adapter.generate(dir.path(), &lean).unwrap();
    assert_eq!(written.len(), 1);
    assert!(written[0].0.ends_with(".vibe/agents/lean.toml"));
    assert!(adapter.warnings(dir.path(), &lean).is_empty());
    adapter.write(dir.path(), &lean).unwrap();
    let read = adapter.read(dir.path()).unwrap();
    assert_eq!(read.agents.len(), 1);
    assert_eq!(read.agents[0].name, "lean");
    assert_eq!(read.agents[0].content, "Do it.");
    fs::remove_file(&written[0].0).unwrap();

    // A built-in override written by hand is not read as a portable agent.
    fs::create_dir_all(dir.path().join(".vibe/agents")).unwrap();
    fs::write(
        dir.path().join(".vibe/agents/ask.toml"),
        "agent_type = \"subagent\"\ndescription = \"Mine\"\ninstructions = \"Ask.\"\n",
    )
    .unwrap();
    assert!(adapter.read(dir.path()).unwrap().agents.is_empty());
    // Nor is it swept as an orphan: conforme never writes that file.
    let orphans = conforme::adapters::find_orphans(
        &adapter.managed_directories(dir.path()),
        &adapter.generate(dir.path(), &config).unwrap(),
    )
    .unwrap();
    assert!(orphans.is_empty(), "{orphans:?}");
}

#[test]
fn test_roundtrip_vibe_skills_agents_mcp() {
    let adapter = conforme::adapters::vibe::VibeAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    assert!(dir.path().join(".vibe/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".vibe/agents/reviewer.toml").exists());

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.skills.len(), 1);
    assert_eq!(read_config.skills[0].name, "deploy");
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    assert_eq!(mcp_names(&read_config), vec!["api", "fs"]);
    assert_eq!(
        find_http_url(&read_config, "api").as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn test_roundtrip_codex_agents() {
    let adapter = conforme::adapters::codex::CodexAdapter;
    let dir = TempDir::new().unwrap();

    adapter.write(dir.path(), &rich_config()).unwrap();
    assert!(dir.path().join(".codex/agents/reviewer.toml").exists());

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.agents.len(), 1);
    assert_eq!(read_config.agents[0].name, "reviewer");
    assert_eq!(read_config.agents[0].description, "Review code");
    assert_eq!(read_config.agents[0].content, "Look for bugs.");

    // A hand-written agent file with a key conforme does not write is the
    // user's own, never an orphan.
    fs::write(
        dir.path().join(".codex/agents/mine.toml"),
        "name = \"mine\"\ndescription = \"Mine\"\nmodel = \"gpt-5\"\ndeveloper_instructions = \"Build.\"\n",
    )
    .unwrap();
    let orphans = conforme::adapters::find_orphans(
        &adapter.managed_directories(dir.path()),
        &adapter.generate(dir.path(), &rich_config()).unwrap(),
    )
    .unwrap();
    assert!(orphans.is_empty(), "{orphans:?}");
}

// Test that sync → check is consistent (idempotency through the trait)
#[test]
fn test_write_then_generate_matches() {
    let adapter = conforme::adapters::grok::GrokAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "grok");

    let config = roundtrip_config();

    // First write
    let report = adapter.write(dir.path(), &config).unwrap();
    assert!(!report.files_written.is_empty());

    // Second write should report no changes
    let report2 = adapter.write(dir.path(), &config).unwrap();
    assert!(report2.files_written.is_empty());
    assert!(!report2.files_unchanged.is_empty());
}

// --- Source-side discovery: nested rule directories and .claude/CLAUDE.md ---
//
// Claude Code, Cursor and Zoo Code all scan their rules directory recursively.
// Reading only the top level silently dropped nested rules when one of those
// tools was used as the sync source.

#[test]
fn test_claude_reads_nested_rules() {
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules/frontend")).unwrap();
    fs::write(dir.path().join("CLAUDE.md"), "Root instructions.").unwrap();
    fs::write(
        dir.path().join(".claude/rules/testing.md"),
        "---\npaths:\n  - \"**/*.test.ts\"\n---\nUse vitest.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".claude/rules/frontend/react.md"),
        "---\npaths:\n  - \"src/**/*.tsx\"\n---\nPrefer function components.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(config.instructions, "Root instructions.");
    let names: Vec<&str> = config.rules.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"react"), "nested rule dropped: {:?}", names);
    assert!(names.contains(&"testing"), "top-level rule dropped");
    let react = config.rules.iter().find(|r| r.name == "react").unwrap();
    assert!(matches!(
        &react.activation,
        ActivationMode::GlobMatch(globs) if globs == &["src/**/*.tsx"]
    ));
}

#[test]
fn test_claude_reads_and_writes_dot_claude_claude_md() {
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude")).unwrap();
    // Claude Code accepts the project CLAUDE.md at ./.claude/CLAUDE.md too.
    fs::write(
        dir.path().join(".claude/CLAUDE.md"),
        "Instructions in .claude/CLAUDE.md.",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();
    assert_eq!(config.instructions, "Instructions in .claude/CLAUDE.md.");

    // Writing must target the same file, not create a competing root CLAUDE.md
    // that Claude Code would load on top of it.
    let files = adapter.generate(dir.path(), &config).unwrap();
    assert!(
        files
            .iter()
            .any(|(p, _)| p == &dir.path().join(".claude/CLAUDE.md")),
        "expected write to .claude/CLAUDE.md, got {:?}",
        files.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
    assert!(
        !files
            .iter()
            .any(|(p, _)| p == &dir.path().join("CLAUDE.md")),
        "must not create a second root CLAUDE.md"
    );
}

#[test]
fn test_claude_prefers_root_claude_md_when_both_exist() {
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude")).unwrap();
    fs::write(dir.path().join("CLAUDE.md"), "Root wins.").unwrap();
    fs::write(dir.path().join(".claude/CLAUDE.md"), "Nested.").unwrap();

    assert_eq!(adapter.read(dir.path()).unwrap().instructions, "Root wins.");
}

#[test]
fn test_cursor_reads_nested_rules() {
    let adapter = conforme::adapters::grok::GrokAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".cursor/rules/backend")).unwrap();
    fs::write(
        dir.path().join(".cursor/rules/backend/rpc.mdc"),
        "---\ndescription: RPC conventions\nalwaysApply: false\n---\nUse gRPC.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(config.rules.len(), 1, "nested .mdc rule dropped");
    assert_eq!(config.rules[0].name, "rpc");
    assert!(config.rules[0].content.contains("Use gRPC."));
}

#[test]
fn test_zoocode_reads_nested_rules() {
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".roo/rules/nested")).unwrap();
    fs::write(dir.path().join(".roo/rules/00-general.md"), "General.").unwrap();
    fs::write(dir.path().join(".roo/rules/nested/01-style.md"), "Style.").unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(config.instructions, "General.");
    assert_eq!(config.rules.len(), 1, "nested rule dropped");
    // The `NN-` ordering prefix is not part of the rule's name.
    assert_eq!(config.rules[0].name, "style");
}

/// Zoo Code has no activation modes: a glob rule is written always-on with an
/// `Intended scope` comment. Reading it back must restore the scope and the
/// name (without the `NN-` prefix), so a second write is byte-identical
/// instead of growing `01-01-security.md`.
#[test]
fn test_roundtrip_zoocode_is_stable() {
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "zoocode");
    let config = NormalizedConfig {
        instructions: "Be helpful.".to_string(),
        rules: vec![
            NormalizedRule {
                name: "security".to_string(),
                content: "No eval.".to_string(),
                activation: ActivationMode::Always,
            },
            NormalizedRule {
                name: "ts".to_string(),
                content: "Use TS.".to_string(),
                activation: ActivationMode::GlobMatch(vec![
                    "src/**/*.{ts,tsx}".to_string(),
                    "lib/**".to_string(),
                ]),
            },
        ],
        ..Default::default()
    };
    let first = adapter.generate(dir.path(), &config).unwrap();
    adapter.write(dir.path(), &config).unwrap();

    let read_config = adapter.read(dir.path()).unwrap();
    assert_eq!(read_config.rules[0].name, "security");
    assert_eq!(read_config.rules[1].name, "ts");
    assert_eq!(read_config.rules[1].activation, config.rules[1].activation);
    assert_eq!(read_config.rules[1].content, "Use TS.");
    assert_eq!(adapter.generate(dir.path(), &read_config).unwrap(), first);
}

#[test]
fn test_claude_reads_both_agents_md_files_without_claude_md() {
    // Without CLAUDE.md, Claude Code loads `AGENTS.md` and `.claude/AGENTS.md`.
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "Root instructions.\n\n## Rule: TS\nUse TS.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/AGENTS.md"),
        "Claude instructions.\n\n## Rule: Docs\nWrite docs.\n",
    )
    .unwrap();

    let config = adapter.read(root).unwrap();

    assert!(config.instructions.contains("Root instructions."));
    assert!(config.instructions.contains("Claude instructions."));
    let names: Vec<&str> = config.rules.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["TS", "Docs"]);
}

#[test]
fn test_opencode_builtin_agent_names_are_neither_read_nor_written() {
    // `build` / `plan` are OpenCode's own primary agents: a markdown file of
    // that name overrides them, and writing one would demote them.
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".opencode/agents")).unwrap();
    fs::write(
        root.join(".opencode/agents/build.md"),
        "---\ndescription: Tuned build\n---\nBuild carefully.\n",
    )
    .unwrap();
    assert!(adapter.read(root).unwrap().agents.is_empty());

    let config = NormalizedConfig {
        agents: vec![NormalizedAgent {
            name: "plan".to_string(),
            description: "Plan".to_string(),
            content: "Plan.".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(adapter.generate(root, &config).unwrap().is_empty());
}

#[test]
fn test_opencode_reads_every_agent_location() {
    // OpenCode loads `.opencode/agents/`, the singular `.opencode/agent/` and
    // the `agents` key of opencode.json together; built-in overrides
    // (`build`, `plan`) are not agents, and OpenCode 1's `agent` key is not
    // read.
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".opencode/agents")).unwrap();
    fs::create_dir_all(root.join(".opencode/agent")).unwrap();
    fs::write(
        root.join(".opencode/agents/docs.md"),
        "---\ndescription: Docs\nmode: subagent\n---\nWrite docs.\n",
    )
    .unwrap();
    fs::write(
        root.join(".opencode/agent/legacy.md"),
        "---\ndescription: Legacy\nmode: subagent\n---\nOld.\n",
    )
    .unwrap();
    fs::write(
        root.join("opencode.json"),
        r#"{"agents": {
            "build": {"model": "anthropic/claude-sonnet-4-5"},
            "code-reviewer": {"description": "Review", "system": "Review."},
            "docs": {"description": "JSON docs", "system": "Ignored."}
        }, "agent": {
            "v1-only": {"description": "OpenCode 1", "prompt": "Not read."}
        }}"#,
    )
    .unwrap();

    let config = adapter.read(root).unwrap();
    let mut names: Vec<&str> = config.agents.iter().map(|a| a.name.as_str()).collect();
    names.sort();
    assert_eq!(names, vec!["code-reviewer", "docs", "legacy"]);
    let docs = config.agents.iter().find(|a| a.name == "docs").unwrap();
    assert_eq!(docs.description, "Docs");
}

#[test]
fn test_zoocode_reads_roorules_when_rules_dir_is_empty() {
    // Zoo Code falls back to `.roorules` when `.roo/rules/` is missing or empty.
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join(".roorules"), "Legacy rules.\n").unwrap();
    assert_eq!(
        adapter.read(dir.path()).unwrap().instructions,
        "Legacy rules."
    );

    fs::create_dir_all(dir.path().join(".roo/rules")).unwrap();
    fs::write(dir.path().join(".roo/rules/00-general.md"), "New.\n").unwrap();
    assert_eq!(adapter.read(dir.path()).unwrap().instructions, "New.");
}

#[test]
fn test_copilot_is_detected_from_its_agents_or_skills() {
    use conforme::adapters::AiToolAdapter;
    for dir_name in [".github/agents", ".github/skills"] {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(dir_name)).unwrap();
        assert!(
            conforme::adapters::copilot::CopilotAdapter.detect(dir.path()),
            "{dir_name}"
        );
    }
    // `.github/workflows/` alone is not Copilot.
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
    assert!(!conforme::adapters::copilot::CopilotAdapter.detect(dir.path()));
}

#[test]
fn test_zoocode_is_not_detected_from_clinerules() {
    // `.clinerules` is Cline's; Zoo Code only reads it as a legacy file.
    use conforme::adapters::AiToolAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".clinerules")).unwrap();
    assert!(!conforme::adapters::zoocode::ZooCodeAdapter.detect(dir.path()));
}

/// Claude Code accepts `paths` as a comma-separated string, scans
/// `.claude/agents/` recursively, and reads `yes`/`on`/`1` as booleans.
#[test]
fn test_claude_skill_wins_over_a_command_of_the_same_name() {
    // Claude Code accepts both and runs the skill; reading both made sync
    // abort with "Duplicate skill name".
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/skills/deploy")).unwrap();
    fs::create_dir_all(root.join(".claude/commands")).unwrap();
    fs::write(
        root.join(".claude/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Skill\n---\nSkill body.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/commands/deploy.md"),
        "---\ndescription: Command\n---\nCommand body.\n",
    )
    .unwrap();

    let config = adapter.read(root).unwrap();

    assert_eq!(config.skills.len(), 1);
    assert_eq!(config.skills[0].description, "Skill");
}

#[test]
fn test_claude_reads_documented_frontmatter_variants() {
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::write(
        dir.path().join(".claude/rules/web.md"),
        "---\npaths: \"src/**/*.ts, src/**/*.tsx\"\n---\nUse strict mode.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".claude/agents/review")).unwrap();
    fs::write(
        dir.path().join(".claude/agents/review/security.md"),
        "---\nname: security\ndescription: Security review\n---\nCheck auth.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".claude/commands")).unwrap();
    fs::write(
        dir.path().join(".claude/commands/release.md"),
        "---\ndescription: Cut a release\ndisable-model-invocation: yes\n---\nRelease.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(
        config.rules[0].activation,
        ActivationMode::GlobMatch(vec!["src/**/*.ts".into(), "src/**/*.tsx".into()])
    );
    assert_eq!(config.agents.len(), 1, "nested agent dropped");
    assert_eq!(config.agents[0].name, "security");
    assert!(config.skills[0].manual_invocation, "`yes` not read as true");
}

/// Copilot discovers `*.instructions.md` in sub-directories, and an agent
/// file without a `name` is named after the file without `.agent.md`.
#[test]
fn test_copilot_reads_nested_instructions_and_agent_names() {
    let adapter = conforme::adapters::copilot::CopilotAdapter;
    let dir = TempDir::new().unwrap();
    setup_tool(&dir, "copilot");
    fs::create_dir_all(dir.path().join(".github/instructions/frontend")).unwrap();
    fs::write(
        dir.path()
            .join(".github/instructions/frontend/react.instructions.md"),
        "---\napplyTo: \"**/*.tsx\"\n---\nUse hooks.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".github/agents")).unwrap();
    fs::write(
        dir.path().join(".github/agents/planner.agent.md"),
        "---\ndescription: Plan work\n---\nPlan.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(config.rules.len(), 1, "nested instructions dropped");
    assert_eq!(config.rules[0].name, "react");
    assert_eq!(config.agents[0].name, "planner");
}

/// OpenCode scans `.opencode/agents/` recursively.
#[test]
fn test_opencode_reads_nested_agents() {
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".opencode/agents/review")).unwrap();
    fs::write(
        dir.path().join(".opencode/agents/review/security.md"),
        "---\ndescription: Security review\nmode: subagent\n---\nCheck auth.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    assert_eq!(config.agents.len(), 1, "nested agent dropped");
    assert_eq!(config.agents[0].name, "security");
}

/// The DeepSeek Harness accepts flat `.dsh/skills/<name>.md` skills next to
/// `<name>/SKILL.md` bundles; a bundle wins over a flat file of the same name.
#[test]
fn test_deepseek_reads_flat_skills() {
    let adapter = conforme::adapters::deepseek::DeepSeekAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".dsh/skills/deploy")).unwrap();
    fs::write(
        dir.path().join(".dsh/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy (bundle)\n---\nDeploy.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".dsh/skills/deploy.md"),
        "---\nname: deploy\ndescription: Deploy (flat)\n---\nOld.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".dsh/skills/release.md"),
        "---\nname: release\ndescription: Cut a release\n---\nRelease.\n",
    )
    .unwrap();

    let config = adapter.read(dir.path()).unwrap();

    let names: Vec<_> = config.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["deploy", "release"]);
    assert_eq!(config.skills[0].description, "Deploy (bundle)");
}

/// dsh ignores a flat file without both `name` and `description`, or with a
/// name that is not kebab-case: a README there is not a skill.
#[test]
fn test_deepseek_ignores_flat_files_that_are_not_skills() {
    let adapter = conforme::adapters::deepseek::DeepSeekAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".dsh/skills")).unwrap();
    fs::write(dir.path().join(".dsh/skills/README.md"), "# Our skills\n").unwrap();
    fs::write(
        dir.path().join(".dsh/skills/notes.md"),
        "---\nname: notes\n---\nNo description.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".dsh/skills/bad.md"),
        "---\nname: Bad Name\ndescription: d\n---\nBad.\n",
    )
    .unwrap();

    assert!(adapter.read(dir.path()).unwrap().skills.is_empty());
}

#[test]
fn manual_skill_invocation_survives_every_skill_adapter() {
    for adapter in conforme::adapters::all_adapters() {
        if !adapter.capabilities().skills {
            continue;
        }
        let dir = TempDir::new().unwrap();
        let config = NormalizedConfig {
            skills: vec![NormalizedSkill {
                name: "manual-review".into(),
                description: "Review on explicit request".into(),
                content: "Review the selected change.".into(),
                manual_invocation: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        adapter.write(dir.path(), &config).unwrap();
        let read = adapter.read(dir.path()).unwrap();
        assert_eq!(read.skills.len(), 1, "{}", adapter.id());
        assert!(read.skills[0].manual_invocation, "{}", adapter.id());
        let files = adapter.generate(dir.path(), &config).unwrap();
        // The Codex policy sidecar is only written where Codex reads skills.
        let policy = files
            .iter()
            .find(|(p, _)| p.ends_with("agents/openai.yaml"));
        let in_codex_root = files
            .iter()
            .any(|(p, _)| p.starts_with(dir.path().join(".agents/skills")));
        assert_eq!(policy.is_some(), in_codex_root, "{}", adapter.id());
        if let Some(policy) = policy {
            let value: serde_norway::Value = serde_norway::from_str(&policy.1).unwrap();
            assert_eq!(
                value["policy"]["allow_implicit_invocation"].as_bool(),
                Some(false)
            );
        }
        // Synchronizing twice must not re-enable the skill or change the bundle.
        assert!(
            adapter
                .write(dir.path(), &read)
                .unwrap()
                .files_written
                .is_empty(),
            "{}",
            adapter.id()
        );
    }
}

#[test]
fn manual_skill_markdown_roundtrip() {
    let input = "## Skill: review\n<!-- description: Review a change -->\n<!-- invocation: manual -->\n\nReview.\n";
    let config = conforme::markdown::parse_agents_md(input).unwrap();
    assert!(config.skills[0].manual_invocation);
    let text = conforme::markdown::export_as_agents_md(&config);
    assert!(conforme::markdown::parse_agents_md(&text).unwrap().skills[0].manual_invocation);
}

#[test]
fn codex_policy_import_and_explicit_reenable_preserve_other_fields() {
    let dir = TempDir::new().unwrap();
    let skill_dir = dir.path().join(".agents/skills/review");
    fs::create_dir_all(skill_dir.join("agents")).unwrap();
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\nname: review\ndescription: Review\n---\nReview.\n",
    )
    .unwrap();
    let policy = skill_dir.join("agents/openai.yaml");
    fs::write(
        &policy,
        "interface:\n  display_name: Review\npolicy:\n  allow_implicit_invocation: false\n",
    )
    .unwrap();
    let adapter = conforme::adapters::codex::CodexAdapter;
    let mut config = adapter.read(dir.path()).unwrap();
    assert!(config.skills[0].manual_invocation);
    config.skills[0].manual_invocation = false;
    adapter.write(dir.path(), &config).unwrap();
    let value: serde_norway::Value =
        serde_norway::from_str(&fs::read_to_string(policy).unwrap()).unwrap();
    assert_eq!(
        value["policy"]["allow_implicit_invocation"].as_bool(),
        Some(true)
    );
    assert_eq!(value["interface"]["display_name"].as_str(), Some("Review"));
    assert!(!adapter.read(dir.path()).unwrap().skills[0].manual_invocation);
}

/// Codex and Mistral Vibe (skills/manager.py `_openai_allows_implicit_invocation`)
/// both honour an `agents/openai.yaml` beside `SKILL.md`: an existing one must
/// follow the source, or a stale `false` keeps the skill manual there.
#[test]
fn existing_policy_sidecar_follows_the_source_in_every_skills_root() {
    for adapter in conforme::adapters::all_adapters() {
        if !adapter.capabilities().skills {
            continue;
        }
        let dir = TempDir::new().unwrap();
        let config = NormalizedConfig {
            skills: vec![NormalizedSkill {
                name: "review".into(),
                description: "Review a change".into(),
                content: "Review.".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = adapter.generate(dir.path(), &config).unwrap();
        let skill_md = files
            .iter()
            .map(|(p, _)| p)
            .find(|p| p.ends_with("review/SKILL.md"))
            .unwrap_or_else(|| panic!("{}: no SKILL.md", adapter.id()));
        let policy = skill_md.parent().unwrap().join("agents/openai.yaml");
        fs::create_dir_all(policy.parent().unwrap()).unwrap();
        fs::write(&policy, "policy:\n  allow_implicit_invocation: false\n").unwrap();

        adapter.write(dir.path(), &config).unwrap();

        let value: serde_norway::Value =
            serde_norway::from_str(&fs::read_to_string(&policy).unwrap()).unwrap();
        assert_eq!(
            value["policy"]["allow_implicit_invocation"].as_bool(),
            Some(true),
            "{}",
            adapter.id()
        );
    }
}

/// No adapter may drop an empty or whitespace-only file into a project: an
/// empty config yields no files at all, and a full config yields no blank file.
#[test]
fn test_no_adapter_writes_blank_files() {
    for adapter in conforme::adapters::all_adapters() {
        let dir = TempDir::new().unwrap();

        let files = adapter
            .generate(dir.path(), &NormalizedConfig::default())
            .unwrap();
        let paths: Vec<_> = files.iter().map(|(p, _)| p.display().to_string()).collect();
        assert!(
            files.is_empty(),
            "{} generated files for an empty config: {paths:?}",
            adapter.id()
        );

        let files = adapter.generate(dir.path(), &rich_config()).unwrap();
        for (path, content) in &files {
            assert!(
                !content.trim().is_empty(),
                "{} wrote a blank file at {}",
                adapter.id(),
                path.display()
            );
        }
    }
}

// ===== Layouts the tools read that conforme does not write =====

fn write_skill(dir: &std::path::Path, name: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {name} skill\n---\nDo it.\n"),
    )
    .unwrap();
}

#[test]
fn test_nested_skills_are_read_where_the_tool_searches_recursively() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_skill(&root.join(".agents/skills/team/release"), "release");
    write_skill(&root.join(".cursor/skills/group/lint"), "lint");
    write_skill(&root.join(".opencode/skills/a/b/fmt"), "fmt");
    write_skill(&root.join(".opencode/skill/legacy"), "legacy");

    let names = |config: NormalizedConfig| -> Vec<String> {
        config.skills.into_iter().map(|s| s.name).collect()
    };
    assert_eq!(
        names(conforme::adapters::codex::CodexAdapter.read(root).unwrap()),
        ["release"]
    );
    assert_eq!(
        names(conforme::adapters::grok::GrokAdapter.read(root).unwrap()),
        ["lint"]
    );
    assert_eq!(
        names(
            conforme::adapters::opencode::OpenCodeAdapter
                .read(root)
                .unwrap()
        ),
        ["fmt", "legacy"]
    );
}

#[test]
fn test_codex_source_is_the_shared_agents_md_not_the_personal_override() {
    // `AGENTS.override.md` is a local override: it must not become the
    // config of every other tool.
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("AGENTS.md"), "Shared.\n").unwrap();
    fs::write(dir.path().join("AGENTS.override.md"), "Local override.\n").unwrap();
    let config = conforme::adapters::codex::CodexAdapter
        .read(dir.path())
        .unwrap();
    assert_eq!(config.instructions, "Shared.");
}

#[test]
fn test_native_agents_md_source_keeps_its_sections_and_is_never_rewritten() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    let agents_md = "# Team\nShared.\n\n## Rule: TS\n<!-- activation: glob **/*.ts -->\nUse TS.\n\n## Agent: reviewer\n<!-- description: Review -->\nReview.\n\n## MCP: fs\n<!-- command: npx -->\n";
    fs::write(root.join("AGENTS.md"), agents_md).unwrap();

    let config = conforme::adapters::codex::CodexAdapter.read(root).unwrap();
    assert_eq!(config.instructions, "# Team\nShared.");
    assert_eq!(config.rules.len(), 1);
    assert_eq!(config.agents[0].name, "reviewer");
    assert_eq!(mcp_names(&config), vec!["fs"]);

    assert_cmd::Command::cargo_bin("conforme")
        .unwrap()
        .args(["-C", root.to_str().unwrap(), "sync", "--from", "codex"])
        .assert()
        .success();
    // AGENTS.md is Codex's own config: sync leaves it exactly as written.
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        agents_md
    );
    assert!(root.join(".cursor/agents/reviewer.md").exists());
}

#[test]
fn test_gemini_skips_underscore_agent_drafts() {
    let dir = TempDir::new().unwrap();
    let agents = dir.path().join(".gemini/agents");
    fs::create_dir_all(&agents).unwrap();
    for name in ["reviewer", "_draft"] {
        fs::write(
            agents.join(format!("{name}.md")),
            format!("---\nname: {name}\ndescription: d\n---\nBody.\n"),
        )
        .unwrap();
    }
    let config = conforme::adapters::gemini::GeminiAdapter
        .read(dir.path())
        .unwrap();
    let names: Vec<_> = config.agents.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["reviewer"]);
}

#[test]
fn test_copilot_instructions_without_apply_to() {
    let dir = TempDir::new().unwrap();
    let instructions = dir.path().join(".github/instructions");
    fs::create_dir_all(&instructions).unwrap();
    fs::write(
        instructions.join("docs.instructions.md"),
        "---\ndescription: Writing docs\n---\nDocs.\n",
    )
    .unwrap();
    fs::write(instructions.join("manual.instructions.md"), "Manual.\n").unwrap();
    fs::write(
        instructions.join("ts.instructions.md"),
        "---\napplyTo: \"src/*.{ts,tsx},lib/**\"\n---\nTS.\n",
    )
    .unwrap();

    let config = conforme::adapters::copilot::CopilotAdapter
        .read(dir.path())
        .unwrap();
    let activation = |name: &str| {
        config
            .rules
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .activation
            .clone()
    };
    assert_eq!(
        activation("docs"),
        ActivationMode::AgentDecision {
            description: "Writing docs".to_string()
        }
    );
    assert_eq!(activation("manual"), ActivationMode::Manual);
    assert_eq!(
        activation("ts"),
        ActivationMode::GlobMatch(vec!["src/*.{ts,tsx}".into(), "lib/**".into()])
    );
}

#[test]
fn test_comma_joined_globs_expand_brace_groups() {
    let config = NormalizedConfig {
        rules: vec![NormalizedRule {
            name: "ts".to_string(),
            content: "TS.".to_string(),
            activation: ActivationMode::GlobMatch(vec!["src/*.{ts,tsx}".to_string()]),
        }],
        ..Default::default()
    };
    let root = std::path::Path::new("/r");
    let copilot = conforme::adapters::copilot::CopilotAdapter
        .generate(root, &config)
        .unwrap();
    assert!(
        copilot[0].1.contains("applyTo: src/*.ts,src/*.tsx\n"),
        "{}",
        copilot[0].1
    );
    let cursor = conforme::adapters::grok::GrokAdapter
        .generate(root, &config)
        .unwrap();
    assert!(
        cursor[0].1.contains("globs: src/*.ts, src/*.tsx\n"),
        "{}",
        cursor[0].1
    );
    // Claude Code keeps the brace form it recommends.
    let claude = conforme::adapters::claude::ClaudeAdapter
        .generate(root, &config)
        .unwrap();
    assert!(claude[0].1.contains("src/*.{ts,tsx}"), "{}", claude[0].1);
}

#[test]
fn test_agent_decision_rules_always_carry_a_description() {
    let config = NormalizedConfig {
        rules: vec![NormalizedRule {
            name: "smart".to_string(),
            content: "Decide.".to_string(),
            activation: ActivationMode::AgentDecision {
                description: String::new(),
            },
        }],
        ..Default::default()
    };
    let root = std::path::Path::new("/r");
    // Kiro requires a description on `auto` steering; without one Cursor and
    // Devin would treat the rule as manual.
    for files in [
        conforme::adapters::kiro::KiroAdapter
            .generate(root, &config)
            .unwrap(),
        conforme::adapters::grok::GrokAdapter
            .generate(root, &config)
            .unwrap(),
        conforme::adapters::devin::DevinAdapter
            .generate(root, &config)
            .unwrap(),
    ] {
        assert!(
            files[0].1.contains("description: smart\n"),
            "{}",
            files[0].1
        );
    }
}

#[test]
fn test_roundtrip_zoocode_agent_decision_rule() {
    let adapter = conforme::adapters::zoocode::ZooCodeAdapter;
    let dir = TempDir::new().unwrap();
    let config = NormalizedConfig {
        instructions: "Be helpful.".into(),
        rules: vec![NormalizedRule {
            name: "docs".into(),
            content: "Write short docs.".into(),
            activation: ActivationMode::AgentDecision {
                description: "When editing docs".into(),
            },
        }],
        ..Default::default()
    };
    adapter.write(dir.path(), &config).unwrap();
    let read = adapter.read(dir.path()).unwrap();
    assert_eq!(read.rules.len(), 1);
    assert_eq!(read.rules[0].content, "Write short docs.");
    assert_eq!(
        read.rules[0].activation,
        ActivationMode::AgentDecision {
            description: "When editing docs".into()
        }
    );
}

#[test]
fn test_roundtrip_nested_general_file_is_a_rule() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules/team")).unwrap();
    fs::write(
        root.join(".cursor/rules/general.mdc"),
        "---\nalwaysApply: true\n---\n\nTop.\n",
    )
    .unwrap();
    fs::write(
        root.join(".cursor/rules/team/general.mdc"),
        "---\nalwaysApply: true\n---\n\nTeam.\n",
    )
    .unwrap();
    let read = conforme::adapters::grok::GrokAdapter.read(root).unwrap();
    assert_eq!(read.instructions, "Top.");
    assert_eq!(read.rules.len(), 1);
    assert_eq!(read.rules[0].content, "Team.");

    fs::create_dir_all(root.join(".roo/rules/team")).unwrap();
    fs::write(root.join(".roo/rules/00-general.md"), "Top.\n").unwrap();
    fs::write(root.join(".roo/rules/team/general.md"), "Team.\n").unwrap();
    let read = conforme::adapters::zoocode::ZooCodeAdapter
        .read(root)
        .unwrap();
    assert_eq!(read.instructions, "Top.");
    assert_eq!(read.rules.len(), 1);
    assert_eq!(read.rules[0].content, "Team.");
}

#[test]
fn test_roundtrip_devin_duplicate_stems_are_kept_for_validation() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    for sub in ["a", "b"] {
        fs::create_dir_all(root.join(format!(".devin/rules/{sub}"))).unwrap();
        fs::write(
            root.join(format!(".devin/rules/{sub}/x.md")),
            format!("---\ntrigger: always_on\n---\n\nRule {sub}.\n"),
        )
        .unwrap();
    }
    let read = conforme::adapters::devin::DevinAdapter.read(root).unwrap();
    assert_eq!(read.rules.len(), 2);
    assert!(!conforme::validate::validate(&read, false));
}

#[cfg(target_os = "linux")]
#[test]
fn test_roundtrip_non_utf8_names_do_not_panic() {
    use std::os::unix::ffi::OsStrExt;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let name = std::ffi::OsStr::from_bytes(b"bad\xffname");
    let skill = root.join(".claude/skills").join(name);
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "---\ndescription: d\n---\nBody.\n").unwrap();
    let agents = root.join(".cursor/agents");
    fs::create_dir_all(&agents).unwrap();
    fs::write(
        agents.join(std::ffi::OsStr::from_bytes(b"bad\xff.md")),
        "---\ndescription: d\n---\nBody.\n",
    )
    .unwrap();
    conforme::adapters::claude::ClaudeAdapter
        .read(root)
        .unwrap();
    conforme::adapters::grok::GrokAdapter.read(root).unwrap();
}

#[test]
fn test_env_ref_losses_are_warned_about() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let config = |value: &str| NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "s".into(),
            transport: McpTransport::Stdio {
                command: "npx".into(),
                args: vec![value.to_string()],
            },
            env: Default::default(),
        }],
        ..Default::default()
    };
    let with_default = config("${K:-def}");
    let editor = config("${workspaceFolder}/x");
    let cursor = conforme::adapters::grok::GrokAdapter;
    let opencode = conforme::adapters::opencode::OpenCodeAdapter;
    let kiro = conforme::adapters::kiro::KiroAdapter;
    let gemini = conforme::adapters::gemini::GeminiAdapter;
    assert_eq!(cursor.warnings(root, &with_default).len(), 1);
    assert_eq!(opencode.warnings(root, &with_default).len(), 1);
    assert_eq!(kiro.warnings(root, &with_default).len(), 1);
    assert!(gemini.warnings(root, &with_default).is_empty());
    assert!(cursor.warnings(root, &editor).is_empty());
    assert_eq!(opencode.warnings(root, &editor).len(), 1);
    assert_eq!(kiro.warnings(root, &editor).len(), 1);
    assert_eq!(gemini.warnings(root, &editor).len(), 1);
    // OpenCode keeps an editor variable verbatim.
    let files = opencode.generate(root, &editor).unwrap();
    let json = &files
        .iter()
        .find(|(p, _)| p.ends_with("opencode.json"))
        .unwrap()
        .1;
    assert!(json.contains("${workspaceFolder}/x"), "{json}");
}

#[test]
fn test_server_shape_owns_type_for_devin_and_antigravity() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".devin")).unwrap();
    fs::write(
        root.join(".devin/mcp_config.json"),
        r#"{"mcpServers":{"api":{"type":"stdio","command":"old"}}}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join(".agents")).unwrap();
    fs::write(
        root.join(".agents/mcp_config.json"),
        r#"{"mcpServers":{"api":{"type":"stdio","command":"old"}}}"#,
    )
    .unwrap();
    let config = NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "api".into(),
            transport: McpTransport::Http {
                url: "https://example.com/mcp".into(),
                headers: Default::default(),
            },
            env: Default::default(),
        }],
        ..Default::default()
    };
    for adapter in [
        Box::new(conforme::adapters::devin::DevinAdapter) as Box<dyn AiToolAdapter>,
        Box::new(conforme::adapters::antigravity::AntigravityAdapter),
    ] {
        adapter.write(root, &config).unwrap();
        let read = adapter.read(root).unwrap();
        assert!(
            matches!(read.mcp_servers[0].transport, McpTransport::Http { .. }),
            "{}: {:?}",
            adapter.id(),
            read.mcp_servers
        );
    }
}

#[test]
fn test_antigravity_does_not_warn_about_env_it_drops() {
    let config = NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "api".into(),
            transport: McpTransport::Http {
                url: "https://example.com/mcp".into(),
                headers: Default::default(),
            },
            env: [("TOKEN".to_string(), "${TOKEN}".to_string())].into(),
        }],
        ..Default::default()
    };
    let dir = TempDir::new().unwrap();
    let warnings =
        conforme::adapters::antigravity::AntigravityAdapter.warnings(dir.path(), &config);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// Claude Code has no per-entry disable key (the `/mcp` toggle is recorded in
/// `~/.claude.json`), and it skips a `url` with no `type`
/// (https://code.claude.com/docs/en/mcp).
#[test]
fn test_claude_mcp_reads_as_claude_code_loads() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join(".mcp.json"),
        r#"{"mcpServers":{"on":{"command":"x","disabled":true},"typeless":{"url":"https://e.com/mcp"}}}"#,
    )
    .unwrap();
    fs::write(root.join("CLAUDE.md"), "Hi.\n").unwrap();
    let read = conforme::adapters::claude::ClaudeAdapter
        .read(root)
        .unwrap();
    assert_eq!(mcp_names(&read), vec!["on".to_string()]);
}

/// Codex refuses a server whose name is outside `^[a-zA-Z0-9_:@/.-]+$`
/// (codex-rs/codex-mcp/src/rmcp_client.rs, `validate_mcp_server_name`).
#[test]
fn test_codex_warns_about_server_names_it_refuses() {
    let server = |name: &str| NormalizedMcpServer {
        name: name.into(),
        transport: McpTransport::Stdio {
            command: "npx".into(),
            args: vec![],
        },
        env: Default::default(),
    };
    let config = NormalizedConfig {
        mcp_servers: vec![server("my server"), server("ok_name:v1@scope/x.y-z")],
        ..Default::default()
    };
    let dir = TempDir::new().unwrap();
    let warnings = codex_warnings(dir.path(), &config);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("my server"), "{warnings:?}");
}

/// Antigravity loads only `trigger` values it knows, accepts a singular
/// `glob:`, and has a `disabled` MCP key
/// (https://antigravity.google/docs/rules, https://antigravity.google/docs/mcp).
#[test]
fn test_antigravity_reads_what_antigravity_loads() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".agents/rules")).unwrap();
    fs::write(
        root.join(".agents/rules/camel.md"),
        "---\ntrigger: alwaysOn\n---\n\nDiscarded by Antigravity.\n",
    )
    .unwrap();
    fs::write(
        root.join(".agents/rules/broken.md"),
        "---\ntrigger: always_on\n[[[ not yaml\n---\n\nBroken.\n",
    )
    .unwrap();
    fs::write(
        root.join(".agents/rules/ts.md"),
        "---\ntrigger: glob\nglob: \"**/*.ts\"\n---\n\nStrict TS.\n",
    )
    .unwrap();
    fs::write(
        root.join(".agents/mcp_config.json"),
        r#"{"mcpServers":{"off":{"command":"x","disabled":true},"on":{"command":"y"}}}"#,
    )
    .unwrap();
    let adapter = conforme::adapters::antigravity::AntigravityAdapter;
    let read = adapter.read(root).unwrap();
    assert_eq!(read.rules.len(), 1, "{:?}", read.rules);
    assert_eq!(
        read.rules[0].activation,
        ActivationMode::GlobMatch(vec!["**/*.ts".into()])
    );
    assert_eq!(mcp_names(&read), vec!["on".to_string()]);

    // A synced server is enabled again.
    fs::write(
        root.join(".agents/mcp_config.json"),
        r#"{"mcpServers":{"on":{"command":"y","disabled":true}}}"#,
    )
    .unwrap();
    let config = NormalizedConfig {
        mcp_servers: vec![NormalizedMcpServer {
            name: "on".into(),
            transport: McpTransport::Stdio {
                command: "y".into(),
                args: vec![],
            },
            env: Default::default(),
        }],
        ..Default::default()
    };
    let files = adapter.generate(root, &config).unwrap();
    let mcp = &files
        .iter()
        .find(|(p, _)| p.ends_with("mcp_config.json"))
        .unwrap()
        .1;
    assert!(!mcp.contains("disabled"), "{mcp}");
}

/// Gemini CLI has no per-server disable key in `mcpServers` (it uses
/// `mcp.excluded`): a `disabled: true` there does not stop the server.
#[test]
fn test_gemini_has_no_per_server_disable_key() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        r#"{"mcpServers":{"on":{"command":"x","disabled":true}}}"#,
    )
    .unwrap();
    fs::write(root.join("GEMINI.md"), "Hi.\n").unwrap();
    let read = conforme::adapters::gemini::GeminiAdapter
        .read(root)
        .unwrap();
    assert_eq!(mcp_names(&read), vec!["on".to_string()]);
}

/// OpenCode 2 keeps servers under `mcp.servers` with `disabled`, and agents
/// under `agents` with `system` (https://opencode.ai/docs/migrate-v1/);
/// conforme reads and writes that native shape only.
#[test]
fn test_opencode_v2_native_config_is_read() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".opencode")).unwrap();
    fs::write(
        root.join(".opencode/opencode.json"),
        r#"{
  "mcp": {
    "servers": {
      "native": {"type": "local", "command": ["npx", "native"]},
      "both": {"type": "local", "command": ["v2"]},
      "off": {"type": "local", "command": ["x"], "disabled": true}
    },
    "both": {"type": "local", "command": ["v1"]}
  },
  "agents": {
    "reviewer": {"description": "Reviews", "mode": "subagent", "system": "Review it."},
    "gone": {"description": "Off", "system": "x", "disabled": true}
  }
}"#,
    )
    .unwrap();
    let adapter = conforme::adapters::opencode::OpenCodeAdapter;
    let read = adapter.read(root).unwrap();
    assert_eq!(
        mcp_names(&read),
        vec!["both".to_string(), "native".to_string()]
    );
    let both = read.mcp_servers.iter().find(|s| s.name == "both").unwrap();
    assert_eq!(
        both.transport,
        McpTransport::Stdio {
            command: "v2".into(),
            args: vec![]
        }
    );
    assert_eq!(read.agents.len(), 1);
    assert_eq!(read.agents[0].content, "Review it.");

    // Written back, `mcp.servers` is merged and nothing else changes: the
    // OpenCode 1 `both` entry, the disabled server and the user's `agents`
    // are left alone.
    let files = adapter.generate(root, &read).unwrap();
    let (_, text) = files
        .iter()
        .find(|(p, _)| *p == root.join(".opencode/opencode.json"))
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(json["mcp"]["both"]["command"], serde_json::json!(["v1"]));
    assert_eq!(
        json["mcp"]["servers"]["both"]["command"],
        serde_json::json!(["v2"])
    );
    assert_eq!(json["mcp"]["servers"]["off"]["disabled"], true);
    assert_eq!(json["agents"]["gone"]["disabled"], true);
    assert!(json.get("agent").is_none());
}

#[test]
fn test_roundtrip_claude_rule_body_starting_with_a_dash_line() {
    // A rule written without frontmatter whose text opens with `---` must not
    // have its first lines read back as a frontmatter block.
    let adapter = conforme::adapters::claude::ClaudeAdapter;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude")).unwrap();
    let content = "---\nAuthor: Jane\n---\nUse tabs.";
    let config = NormalizedConfig {
        instructions: "Be helpful.".to_string(),
        rules: vec![NormalizedRule {
            name: "notes".to_string(),
            content: content.to_string(),
            activation: ActivationMode::Manual,
        }],
        ..Default::default()
    };
    for (path, text) in adapter.generate(dir.path(), &config).unwrap() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    let read = adapter.read(dir.path()).unwrap();
    let notes = read.rules.iter().find(|r| r.name == "notes").unwrap();
    assert_eq!(notes.content, content);
}

/// A config holding two plugins: one with every component and a loose file,
/// one disabled.
fn plugin_config() -> NormalizedConfig {
    use conforme::config::NormalizedPlugin;
    let kit = NormalizedPlugin {
        name: "review-kit".to_string(),
        description: "Code review tools".to_string(),
        version: Some("1.2.0".to_string()),
        author: Some("Jane Doe".to_string()),
        license: Some("MIT".to_string()),
        keywords: vec!["review".to_string(), "lint".to_string()],
        instructions: "Review every change.".to_string(),
        rules: vec![NormalizedRule {
            name: "style".to_string(),
            content: "Prefer const.".to_string(),
            activation: ActivationMode::GlobMatch(vec!["**/*.ts".to_string()]),
        }],
        skills: vec![NormalizedSkill {
            name: "lint".to_string(),
            description: "Run the linter".to_string(),
            content: "Run `npm run lint`.".to_string(),
            files: [("scripts/lint.sh".to_string(), "npm run lint\n".to_string())].into(),
            ..Default::default()
        }],
        agents: vec![NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Reviews diffs".to_string(),
            content: "Review the diff.".to_string(),
            ..Default::default()
        }],
        mcp_servers: rich_config().mcp_servers,
        hooks: vec![conforme::config::NormalizedHook {
            name: "pre-tool-use-1".to_string(),
            event: "PreToolUse".to_string(),
            matcher: Some("Bash".to_string()),
            command: "${PLUGIN_ROOT}/guard.sh".to_string(),
            timeout: Some(10),
        }],
        files: [("README.md".to_string(), "# Review kit\n".to_string())].into(),
        ..Default::default()
    };
    let off = NormalizedPlugin {
        name: "off-kit".to_string(),
        description: "Switched off".to_string(),
        disabled: true,
        skills: vec![NormalizedSkill {
            name: "noop".to_string(),
            description: "Does nothing".to_string(),
            content: "Nothing.".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    NormalizedConfig {
        instructions: "Be helpful.".to_string(),
        plugins: vec![kit, off],
        ..Default::default()
    }
}

/// Claude Code, Mistral Vibe and Antigravity CLI write each plugin as a
/// bundle and read it back whole, and what they read generates the same
/// files again.
#[test]
fn test_roundtrip_plugin_bundles() {
    let adapters: Vec<(Box<dyn AiToolAdapter>, &str, bool)> = vec![
        (
            Box::new(conforme::adapters::claude::ClaudeAdapter),
            ".claude",
            false,
        ),
        (
            Box::new(conforme::adapters::vibe::VibeAdapter),
            ".vibe",
            false,
        ),
        (
            Box::new(conforme::adapters::antigravity::AntigravityAdapter),
            ".agents/rules",
            true,
        ),
        (
            Box::new(conforme::adapters::codex::CodexAdapter),
            ".codex",
            false,
        ),
    ];
    for (adapter, marker_dir, holds_rules) in adapters {
        // A Codex plugin holds no subagents: Codex gets them as its own.
        let holds_agents = adapter.id() != "codex";
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(marker_dir)).unwrap();
        let config = plugin_config();
        let files = adapter.generate(dir.path(), &config).unwrap();
        for (path, text) in &files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        let read = adapter.read(dir.path()).unwrap();
        let name = adapter.name();
        assert_eq!(read.plugins.len(), 2, "{name}: {:?}", read.plugins);
        let kit = read
            .plugins
            .iter()
            .find(|p| p.name == "review-kit")
            .unwrap();
        assert_eq!(kit.description, "Code review tools", "{name}");
        assert_eq!(kit.version.as_deref(), Some("1.2.0"), "{name}");
        assert_eq!(kit.author.as_deref(), Some("Jane Doe"), "{name}");
        assert_eq!(kit.license.as_deref(), Some("MIT"), "{name}");
        assert_eq!(kit.keywords, ["review", "lint"], "{name}");
        assert!(!kit.disabled, "{name}");
        assert_eq!(kit.skills.len(), 1, "{name}");
        assert_eq!(kit.skills[0].content, "Run `npm run lint`.", "{name}");
        assert_eq!(
            kit.skills[0]
                .files
                .get("scripts/lint.sh")
                .map(String::as_str),
            Some("npm run lint\n"),
            "{name}"
        );
        let agents = if holds_agents {
            &kit.agents
        } else {
            assert!(kit.agents.is_empty(), "{name}");
            &read.agents
        };
        assert_eq!(agents.len(), 1, "{name}");
        assert_eq!(agents[0].content, "Review the diff.", "{name}");
        assert_eq!(
            mcp_names(&NormalizedConfig {
                mcp_servers: kit.mcp_servers.clone(),
                ..Default::default()
            }),
            ["api", "fs"],
            "{name}"
        );
        assert_eq!(
            kit.files.get("README.md").map(String::as_str),
            Some("# Review kit\n"),
            "{name}"
        );
        // Codex bundles hold no hooks; the others read the hook back whole.
        if adapter.id() == "codex" {
            assert!(kit.hooks.is_empty(), "{name}");
        } else {
            assert_eq!(kit.hooks.len(), 1, "{name}: {:?}", kit.hooks);
            assert_eq!(kit.hooks[0].event, "PreToolUse", "{name}");
            assert_eq!(kit.hooks[0].matcher.as_deref(), Some("Bash"), "{name}");
            assert_eq!(kit.hooks[0].command, "${PLUGIN_ROOT}/guard.sh", "{name}");
            assert_eq!(kit.hooks[0].timeout, Some(10), "{name}");
        }
        if holds_rules {
            assert_eq!(kit.instructions, "Review every change.", "{name}");
            assert_eq!(kit.rules[0].name, "style", "{name}");
        } else {
            // The bundle has no rules: they are the tool's own.
            assert!(
                kit.rules.is_empty() && kit.instructions.is_empty(),
                "{name}"
            );
        }
        let off = read.plugins.iter().find(|p| p.name == "off-kit").unwrap();
        assert!(off.disabled, "{name}: the disabled state reads back");

        let again = adapter.generate(dir.path(), &read).unwrap();
        let mut expected = files.clone();
        let mut regenerated = again.clone();
        expected.sort();
        regenerated.sort();
        assert_eq!(regenerated, expected, "{name}: read → generate differs");
    }
}

/// A bundle folder written by hand (no conforme marker) is never written
/// over, and the tool warns about the plugin it cannot write.
#[test]
fn test_hand_written_bundle_is_left_alone() {
    let adapter = conforme::adapters::vibe::VibeAdapter;
    let dir = TempDir::new().unwrap();
    let bundle = dir.path().join(".vibe/plugins/review-kit");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(bundle.join("plugin.json"), "{\"name\": \"mine\"}\n").unwrap();

    let config = plugin_config();
    let files = adapter.generate(dir.path(), &config).unwrap();
    assert!(
        !files.iter().any(|(path, _)| path.starts_with(&bundle)),
        "{files:?}"
    );
    let warnings = adapter.warnings(dir.path(), &config);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("plugin review-kit is not written")),
        "{warnings:?}"
    );
}
