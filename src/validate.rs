use owo_colors::OwoColorize;
use std::collections::HashSet;

use crate::config::{
    rule_file_name, sanitize_name, ActivationMode, McpTransport, NormalizedConfig,
};

/// Longest skill description Zoo Code and Mistral Vibe accept; a longer one
/// makes them skip the skill (Codex 0.162.0 checks only the name length).
const MAX_DESCRIPTION_LEN: usize = 1024;

/// Skill names Claude Code skips (`claude-ai`, reserved in 2.1.282 only,
/// loads again since 2.1.283).
const CLAUDE_RESERVED_SKILL_NAMES: &[&str] = &["synced", "anthropic-skills"];

/// Skill names Claude Code reserves only on a Mac with computer use on:
/// "Changed `computer-use` to a reserved skill name on Macs with computer use
/// on: your own skill or command of that name stops loading" (CHANGELOG
/// 2.1.332).
const CLAUDE_MAC_RESERVED_SKILL_NAMES: &[&str] = &["computer-use"];

/// Skill names Claude Code's bundled skills take where `/ship` is available:
/// "Claude Code doesn't load yours" (https://code.claude.com/docs/en/skills).
const CLAUDE_SHIP_SKILL_NAMES: &[&str] = &["ship", "ship-local", "steward"];

/// The warning for a skill Claude Code will not load because of its name.
fn claude_reserved_skill_warning(name: &str) -> Option<String> {
    let sanitized = sanitize_name(name);
    if CLAUDE_RESERVED_SKILL_NAMES.contains(&sanitized.as_str()) {
        Some(format!(
            "Skill '{name}' uses a name Claude Code reserves; Claude Code skips it"
        ))
    } else if CLAUDE_MAC_RESERVED_SKILL_NAMES.contains(&sanitized.as_str()) {
        Some(format!(
            "Skill '{name}' uses a name Claude Code reserves on a Mac with computer use on; \
             Claude Code skips it there"
        ))
    } else if CLAUDE_SHIP_SKILL_NAMES.contains(&sanitized.as_str()) {
        Some(format!(
            "Skill '{name}' has the name of a skill bundled with Claude Code's /ship; where /ship \
             is available, Claude Code does not load yours as a command"
        ))
    } else {
        None
    }
}

/// Every rule, skill and agent name becomes a file or folder name: through
/// [`rule_file_name`] for rules, and [`sanitize_name`] (kebab-case ASCII, the
/// `name` field too) for skills and agents. A name that sanitizes to nothing
/// cannot be written, and two names that sanitize alike would overwrite each
/// other's file.
fn check_file_names<'a>(
    kind: &str,
    names: impl Iterator<Item = &'a String>,
    sanitize: fn(&str) -> String,
    errors: &mut Vec<String>,
) {
    let mut seen: std::collections::HashMap<String, &String> = Default::default();
    for name in names {
        if name.trim().is_empty() {
            continue;
        }
        let sanitized = sanitize(name);
        if sanitized.is_empty() {
            errors.push(format!(
                "{kind} name '{name}' has no ASCII letter or digit; tools need a kebab-case name"
            ));
        } else if let Some(other) = seen.insert(sanitized.clone(), name) {
            if other != name {
                errors.push(format!(
                    "{kind} names '{other}' and '{name}' both become '{sanitized}'"
                ));
            }
        }
    }
}

/// Header and environment-variable names that hold credentials.
const SECRET_NAME_PARTS: &[&str] = &[
    "key",
    "token",
    "secret",
    "password",
    "passwd",
    "auth",
    "credential",
];

/// MCP header, `env` and `args` values that look like a secret written in clear. The
/// MCP file of every target tool gets the value, and those files are usually
/// committed: a secret belongs in an environment variable (`${VAR}`), which
/// conforme rewrites to each tool's own syntax.
pub fn literal_secrets(config: &NormalizedConfig) -> Vec<String> {
    let mut found = Vec::new();
    for server in &config.mcp_servers {
        let headers = match &server.transport {
            McpTransport::Http { headers, .. } | McpTransport::Sse { headers, .. } => Some(headers),
            McpTransport::Stdio { .. } => None,
        };
        let entries = headers
            .into_iter()
            .flatten()
            .map(|(k, v)| ("header", k, v))
            .chain(server.env.iter().map(|(k, v)| ("env", k, v)));
        for (kind, name, value) in entries {
            let is_reference = value.contains("${") || value.contains("{env:");
            if is_secret_name(name) && !is_reference && !value.trim().is_empty() {
                found.push(format!(
                    "MCP server '{}': {kind} '{name}' holds a literal value; it is copied into every \
                     tool's (usually committed) config, reference an environment variable instead (${{VAR}})",
                    server.name
                ));
            }
        }
        if let McpTransport::Stdio { args, .. } = &server.transport {
            for (arg, _) in secret_args(args) {
                found.push(format!(
                    "MCP server '{}': argument {arg} holds a literal value; it is copied into every \
                     tool's (usually committed) config, reference an environment variable instead (${{VAR}})",
                    server.name
                ));
            }
        }
    }
    found
}

/// Endings of an option's name (`--api-key`, `GITHUB_TOKEN`) that hold a
/// credential. Endings, because `--max-tokens`, `--auth-type` or
/// `--token-file` do not. `tracked_secrets.py` (verify-providers) has the same.
const SECRET_OPTION_ENDS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "passphrase",
    "credential",
    "credentials",
    "authorization",
    "api-key",
    "apikey",
    "access-key",
    "accesskey",
    "auth-key",
    "authkey",
    "license-key",
    "private-key",
    "privatekey",
    "secret-key",
    "secretkey",
];

/// Openings of a switch (`--no-token`), whose next argument is not its value.
const SWITCH_STARTS: &[&str] = &[
    "no-", "with-", "use-", "require-", "allow-", "enable-", "disable-", "show-", "print-", "skip-",
];

/// Openings of the tokens that vendors issue, found with no option before them.
const TOKEN_STARTS: &[&str] = &[
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
    "hf_",
    "ntn_",
    "figd_",
    "npm_",
    "pypi-",
];

/// Whether `value` is a token as vendors issue them ([`TOKEN_STARTS`]).
pub(crate) fn is_vendor_token(value: &str) -> bool {
    TOKEN_STARTS.iter().any(|start| value.starts_with(start))
        && value.len() >= 20
        && value.contains(|c: char| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Whether a header's or variable's name says it holds a credential.
pub(crate) fn is_secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_NAME_PARTS.iter().any(|part| lower.contains(part))
}

pub(crate) fn is_secret_option(name: &str) -> bool {
    let lower = name
        .trim_start_matches('-')
        .replace('_', "-")
        .to_ascii_lowercase();
    if SWITCH_STARTS.iter().any(|start| lower.starts_with(start)) {
        return false;
    }
    let variable = !name.chars().any(|c| c.is_ascii_lowercase() || c == '-');
    SECRET_OPTION_ENDS.iter().any(|end| lower.ends_with(end))
        || (variable && name.ends_with("_KEY") && !name.ends_with("PUBLIC_KEY"))
}

/// Whether the value of a secret option is the secret itself: not a reference,
/// a placeholder, a path or an address to read it from, nor a plain setting.
pub(crate) fn is_clear_secret(value: &str) -> bool {
    let value = value.trim().trim_matches(['"', '\'']);
    let value = ["Bearer ", "Basic ", "bearer ", "basic "]
        .iter()
        .find_map(|scheme| value.strip_prefix(scheme))
        .unwrap_or(value)
        .trim();
    let lower = value.to_ascii_lowercase();
    let reference = value.contains("${")
        || value.contains("{env:")
        || value.contains("{{")
        || value.contains("$(")
        || value.contains("://")
        || value.starts_with(['$', '%', '<', '[', '@', '-', '/', '~', '.']);
    let setting = value.chars().all(|c| c.is_ascii_digit() || c == '.')
        || matches!(
            lower.as_str(),
            "true" | "false" | "null" | "none" | "read" | "write" | "inherit" | "bearer" | "basic"
        );
    // `--token GITHUB_TOKEN` names the variable that holds it.
    let variable = value.contains('_')
        && value
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let placeholder = lower.chars().all(|c| matches!(c, 'x' | '*' | '…' | '-'))
        || [
            "your",
            "replace",
            "change",
            "insert",
            "example",
            "placeholder",
        ]
        .iter()
        .any(|word| lower.starts_with(word));
    let path = [
        ".json", ".pem", ".key", ".txt", ".env", ".yml", ".yaml", ".toml", ".crt", ".p12",
    ]
    .iter()
    .any(|end| lower.ends_with(end));
    !(value.is_empty() || reference || setting || variable || placeholder || path)
}

/// What holds a secret written in clear in a server's `args`, with the secret
/// (never to be printed): `--token abc`, `--api-key=abc`, `-e API_KEY=abc`,
/// `--header "Authorization: Bearer abc"`, `https://host/mcp?token=abc`, or a
/// token with no option at all.
pub(crate) fn secret_args(args: &[String]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut previous = "";
    for (at, arg) in args.iter().enumerate() {
        // The argument after `--token` is its value whatever it holds: a
        // base64 token ends with `=`, a password may contain one.
        if is_secret_option(previous) && is_clear_secret(arg) {
            found.push((format!("'{previous}'"), arg.clone()));
            previous = "";
            continue;
        }
        let (name, rest) = arg.split_once('=').unwrap_or(("", arg.as_str()));
        let named =
            !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || "/:?".contains(c));
        let option = if named { name } else { previous };
        let value = if named { rest } else { arg.as_str() };
        previous = if arg.starts_with('-') && !named {
            arg
        } else {
            ""
        };
        if is_secret_option(option) && is_clear_secret(value) {
            found.push((format!("'{option}'"), value.to_string()));
            continue;
        }
        let header = matches!(option, "--header" | "-H" | "--headers");
        if let Some((name, value)) = value.split_once(':') {
            if (header || value.starts_with(' '))
                && is_secret_option(name.trim())
                && is_clear_secret(value)
            {
                found.push((format!("'{}'", name.trim()), value.trim().to_string()));
                continue;
            }
        }
        if let Some(query) = value
            .contains("://")
            .then(|| value.split_once('?'))
            .flatten()
        {
            let pairs = query.1.split(['&', '#']).filter_map(|p| p.split_once('='));
            if let Some((name, secret)) = pairs
                .into_iter()
                .find(|(name, value)| is_secret_option(name) && is_clear_secret(value))
            {
                found.push((format!("'{name}' (in a URL)"), secret.to_string()));
                continue;
            }
        }
        if is_vendor_token(value) {
            found.push((format!("number {}", at + 1), value.to_string()));
        }
    }
    found
}

/// Names used twice inside one plugin: its bundle would hold two files at the
/// same path (`skills/lint/` twice), which no tool loads.
fn plugin_duplicates(config: &NormalizedConfig) -> Vec<String> {
    let mut errors = Vec::new();
    for plugin in &config.plugins {
        let mut check = |kind: &str, names: Vec<String>| {
            let mut seen = HashSet::new();
            for name in names {
                if !seen.insert(name.clone()) {
                    errors.push(format!(
                        "Plugin '{}' has two {kind}s named '{name}'",
                        plugin.name
                    ));
                }
            }
        };
        check(
            "rule",
            plugin
                .rules
                .iter()
                .map(|r| crate::config::rule_file_name(&r.name))
                .collect(),
        );
        check(
            "skill",
            plugin
                .skills
                .iter()
                .map(|s| crate::config::sanitize_name(&s.name))
                .collect(),
        );
        check(
            "agent",
            plugin
                .agents
                .iter()
                .map(|a| crate::config::sanitize_name(&a.name))
                .collect(),
        );
        check(
            "MCP server",
            plugin.mcp_servers.iter().map(|m| m.name.clone()).collect(),
        );
    }
    let mut ids = HashSet::new();
    for plugin in &config.plugin_refs {
        if !ids.insert(plugin.id()) {
            errors.push(format!("Plugin '{}' is enabled twice", plugin.id()));
        }
    }
    let mut markets = HashSet::new();
    for marketplace in &config.marketplaces {
        if !markets.insert(&marketplace.name) {
            errors.push(format!(
                "Marketplace '{}' is declared twice",
                marketplace.name
            ));
        }
    }
    errors
}

/// Validate a NormalizedConfig and print warnings. Returns true if valid (no errors).
/// Plugins are checked as their bundles hold them, then flattened, the way a
/// tool without bundles gets them, for every other check.
pub fn validate(config: &NormalizedConfig, verbose: bool) -> bool {
    let mut errors = plugin_duplicates(config);
    let flat;
    let config = if config.plugins.is_empty() {
        config
    } else {
        match crate::plugins::flatten(config) {
            Ok((flattened, _)) => {
                flat = flattened;
                &flat
            }
            Err(e) => {
                errors.push(e.to_string());
                config
            }
        }
    };
    let mut warnings = Vec::new();

    // Check for duplicate rule names
    let mut seen_rules = HashSet::new();
    for rule in &config.rules {
        if !seen_rules.insert(&rule.name) {
            errors.push(format!("Duplicate rule name: '{}'", rule.name));
        }
        if rule.content.trim().is_empty() {
            warnings.push(format!("Rule '{}' has empty content", rule.name));
        }
        if rule.name.trim().is_empty() {
            errors.push("Rule with empty name found".to_string());
        }
        // Validate glob patterns
        if let ActivationMode::GlobMatch(globs) = &rule.activation {
            for glob in globs {
                if let Err(e) = globset::Glob::new(glob) {
                    errors.push(format!(
                        "Invalid glob pattern '{}' in rule '{}': {}",
                        glob, rule.name, e
                    ));
                }
            }
        }
    }

    check_file_names(
        "Rule",
        config.rules.iter().map(|r| &r.name),
        rule_file_name,
        &mut errors,
    );
    // Grok Build, Devin and Kiro write the instructions as a `general` rule file:
    // a rule of that name would overwrite them on every sync.
    if !config.instructions.trim().is_empty() {
        for rule in config
            .rules
            .iter()
            .filter(|r| rule_file_name(&r.name) == "general")
        {
            errors.push(format!(
                "Rule '{}' becomes 'general', the file the instructions are written to; rename it",
                rule.name
            ));
        }
    }

    // Check for duplicate skill names
    let mut seen_skills = HashSet::new();
    for skill in &config.skills {
        if !seen_skills.insert(&skill.name) {
            errors.push(format!("Duplicate skill name: '{}'", skill.name));
        }
        if skill.content.trim().is_empty() {
            warnings.push(format!("Skill '{}' has empty content", skill.name));
        }
        if skill.name.trim().is_empty() {
            errors.push("Skill with empty name found".to_string());
        }
        warnings.extend(claude_reserved_skill_warning(&skill.name));
        if skill.description.chars().count() > MAX_DESCRIPTION_LEN {
            warnings.push(format!(
                "Skill '{}' has a description over {MAX_DESCRIPTION_LEN} characters; Zoo Code and Mistral Vibe skip it",
                skill.name
            ));
        }
    }
    check_file_names(
        "Skill",
        config.skills.iter().map(|s| &s.name),
        sanitize_name,
        &mut errors,
    );

    // Check for duplicate agent names
    let mut seen_agents = HashSet::new();
    for agent in &config.agents {
        if !seen_agents.insert(&agent.name) {
            errors.push(format!("Duplicate agent name: '{}'", agent.name));
        }
        if agent.content.trim().is_empty() {
            warnings.push(format!("Agent '{}' has empty content", agent.name));
        }
        if agent.name.trim().is_empty() {
            errors.push("Agent with empty name found".to_string());
        }
    }
    check_file_names(
        "Agent",
        config.agents.iter().map(|a| &a.name),
        sanitize_name,
        &mut errors,
    );

    // Check for duplicate MCP server names
    let mut seen_mcp = HashSet::new();
    for mcp in &config.mcp_servers {
        if !seen_mcp.insert(&mcp.name) {
            errors.push(format!("Duplicate MCP server name: '{}'", mcp.name));
        }
        if mcp.name.trim().is_empty() {
            errors.push("MCP server with empty name found".to_string());
        }
        match &mcp.transport {
            McpTransport::Stdio { command, .. } if command.trim().is_empty() => {
                errors.push(format!("MCP server '{}' has an empty command", mcp.name));
            }
            McpTransport::Http { url, .. } | McpTransport::Sse { url, .. }
                if url.trim().is_empty() =>
            {
                errors.push(format!("MCP server '{}' has an empty URL", mcp.name));
            }
            _ => {}
        }
    }

    warnings.extend(literal_secrets(config));

    // Print warnings
    if verbose || !warnings.is_empty() {
        for w in &warnings {
            eprintln!("  {} {}", "warning:".yellow(), w);
        }
    }

    // Print errors
    for e in &errors {
        eprintln!("  {} {}", "error:".red(), e);
    }

    errors.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::*;

    #[test]
    fn test_valid_config() {
        let config = NormalizedConfig {
            instructions: "Hello".to_string(),
            rules: vec![NormalizedRule {
                name: "TypeScript".to_string(),
                content: "Use strict.".to_string(),
                activation: ActivationMode::Always,
            }],
            ..Default::default()
        };
        assert!(validate(&config, false));
    }

    #[test]
    fn test_skill_and_agent_without_a_name_are_errors() {
        let skill = NormalizedConfig {
            skills: vec![NormalizedSkill {
                name: " ".to_string(),
                description: "Deploy".to_string(),
                content: "Run deploy.".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(!validate(&skill, false));
        let agent = NormalizedConfig {
            agents: vec![NormalizedAgent {
                name: String::new(),
                description: "Review".to_string(),
                content: "Review code.".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(!validate(&agent, false));
    }

    #[test]
    fn test_duplicate_rule_names() {
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![
                NormalizedRule {
                    name: "TypeScript".to_string(),
                    content: "A".to_string(),
                    activation: ActivationMode::Always,
                },
                NormalizedRule {
                    name: "TypeScript".to_string(),
                    content: "B".to_string(),
                    activation: ActivationMode::Always,
                },
            ],
            ..Default::default()
        };
        assert!(!validate(&config, false));
    }

    #[test]
    fn test_invalid_glob() {
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![NormalizedRule {
                name: "Bad".to_string(),
                content: "Content".to_string(),
                activation: ActivationMode::GlobMatch(vec!["[invalid".to_string()]),
            }],
            ..Default::default()
        };
        assert!(!validate(&config, false));
    }

    #[test]
    fn test_empty_content_is_warning_not_error() {
        let config = NormalizedConfig {
            instructions: String::new(),
            rules: vec![NormalizedRule {
                name: "Empty".to_string(),
                content: "  ".to_string(),
                activation: ActivationMode::Always,
            }],
            ..Default::default()
        };
        // Empty content is a warning, not an error
        assert!(validate(&config, false));
    }

    #[test]
    fn test_blank_mcp_identity_and_transport_are_invalid() {
        let config = NormalizedConfig {
            mcp_servers: vec![
                NormalizedMcpServer {
                    name: " ".to_string(),
                    transport: McpTransport::Stdio {
                        command: "".to_string(),
                        args: Vec::new(),
                    },
                    env: Default::default(),
                },
                NormalizedMcpServer {
                    name: "api".to_string(),
                    transport: McpTransport::Http {
                        url: "  ".to_string(),
                        headers: Default::default(),
                    },
                    env: Default::default(),
                },
            ],
            ..Default::default()
        };

        assert!(!validate(&config, false));
    }

    #[test]
    fn test_blank_sse_url_is_invalid() {
        let sse = |url: &str| NormalizedConfig {
            mcp_servers: vec![NormalizedMcpServer {
                name: "events".to_string(),
                transport: McpTransport::Sse {
                    url: url.to_string(),
                    headers: Default::default(),
                },
                env: Default::default(),
            }],
            ..Default::default()
        };
        assert!(!validate(&sse(""), false));
        assert!(!validate(&sse("  "), false));
        assert!(validate(&sse("https://example.com/sse"), false));
    }

    #[test]
    fn test_names_must_sanitize_to_distinct_ascii() {
        let skill = |name: &str| NormalizedSkill {
            name: name.to_string(),
            content: "x".to_string(),
            ..Default::default()
        };
        let config = |skills| NormalizedConfig {
            skills,
            ..Default::default()
        };
        assert!(!validate(&config(vec![skill("部署")]), false));
        assert!(!validate(
            &config(vec![skill("Deploy App"), skill("deploy-app")]),
            false
        ));
        assert!(validate(&config(vec![skill("Déployer")]), false));

        // Rules only become files, which may keep non-ASCII letters.
        let rule = NormalizedConfig {
            rules: vec![NormalizedRule {
                name: "部署".to_string(),
                content: "x".to_string(),
                activation: ActivationMode::Always,
            }],
            ..Default::default()
        };
        assert!(validate(&rule, false));
        assert_eq!(rule_file_name("部署 Rule"), "部署-rule");
        assert_eq!(rule_file_name("Déployer"), "deployer");
    }

    #[test]
    fn test_rule_named_general_collides_with_instructions() {
        let rule = |instructions: &str| NormalizedConfig {
            instructions: instructions.to_string(),
            rules: vec![NormalizedRule {
                name: "General".to_string(),
                content: "Body.".to_string(),
                activation: ActivationMode::Always,
            }],
            ..Default::default()
        };
        assert!(!validate(&rule("Top instructions."), false));
        // Without instructions the `general` file is free.
        assert!(validate(&rule(""), false));
    }

    #[test]
    fn test_claude_reserved_skill_names_are_warned() {
        assert!(claude_reserved_skill_warning("synced")
            .unwrap()
            .ends_with("Claude Code skips it"));
        assert!(claude_reserved_skill_warning("anthropic-skills").is_some());
        // Reserved on Macs with computer use on since Claude Code 2.1.332.
        assert!(claude_reserved_skill_warning("Computer Use")
            .unwrap()
            .contains("on a Mac with computer use on"));
        assert!(claude_reserved_skill_warning("ship-local")
            .unwrap()
            .contains("/ship"));
        assert!(claude_reserved_skill_warning("claude-ai").is_none());
        assert!(claude_reserved_skill_warning("deploy").is_none());
    }

    #[test]
    fn test_literal_secrets_in_mcp_are_flagged() {
        let server = |headers: &[(&str, &str)], env: &[(&str, &str)]| NormalizedMcpServer {
            name: "api".to_string(),
            transport: McpTransport::Http {
                url: "https://example.com/mcp".to_string(),
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            },
            env: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let config = |s: NormalizedMcpServer| NormalizedConfig {
            mcp_servers: vec![s],
            ..Default::default()
        };

        // A key written in clear is copied into every tool's committed file.
        assert_eq!(
            literal_secrets(&config(server(&[("x-api-key", "ctx7sk-abc123")], &[]))).len(),
            1
        );
        assert_eq!(
            literal_secrets(&config(server(&[("Authorization", "Bearer abc123")], &[]))).len(),
            1
        );
        assert_eq!(
            literal_secrets(&config(server(&[], &[("GITHUB_TOKEN", "ghp_abc")]))).len(),
            1
        );
        // References and non-secret values are fine.
        assert!(literal_secrets(&config(server(
            &[
                ("Authorization", "Bearer ${GITHUB_TOKEN}"),
                ("X-Region", "eu")
            ],
            &[("API_KEY", "${API_KEY}"), ("TOKEN", "${input:token}")]
        )))
        .is_empty());
    }

    #[test]
    fn test_literal_secrets_in_mcp_args_are_flagged() {
        let flagged = |args: &[&str]| {
            let config = NormalizedConfig {
                mcp_servers: vec![NormalizedMcpServer {
                    name: "api".to_string(),
                    transport: McpTransport::Stdio {
                        command: "npx".to_string(),
                        args: args.iter().map(|a| a.to_string()).collect(),
                    },
                    env: Default::default(),
                }],
                ..Default::default()
            };
            literal_secrets(&config)
        };
        for (args, name) in [
            (&["-y", "pkg", "--token", "abc123"][..], "'--token'"),
            (&["--api-key=abc123"], "'--api-key'"),
            (&["--apiKey", "abc123"], "'--apiKey'"),
            (&["run", "-e", "OPENAI_KEY=abc123", "img"], "'OPENAI_KEY'"),
            (
                &["--header", "Authorization: Bearer abc123"],
                "'Authorization'",
            ),
            (&["--header=X-Api-Key:abc123"], "'X-Api-Key'"),
            (&["https://h.dev/mcp?a=1&token=abc123"], "'token'"),
            (&["pkg", "ghp_abcdefghij0123456789"], "number 2"),
            // A base64 token ends with `=`, and a password may hold one.
            (&["--token", "abc123ZGVtbzEyMzQ="], "'--token'"),
            (&["--token", "abc123ZGVtbzEyMw=="], "'--token'"),
            (&["--password", "abc123=word"], "'--password'"),
            (&["--api-key=abc123ZGVtbw=="], "'--api-key'"),
            (&["-e", "API_KEY=abc123ZGVtbw=="], "'API_KEY'"),
            (
                &["--header", "Authorization: Basic abc123ZGVtbw=="],
                "'Authorization'",
            ),
        ] {
            let found = flagged(args);
            assert_eq!(found.len(), 1, "{args:?}: {found:?}");
            assert!(found[0].contains(name), "{found:?}");
            assert!(!found[0].contains("abc123"), "{found:?}");
            assert!(!found[0].contains("ghp_"), "{found:?}");
        }
        // References, placeholders, file names and options that only look alike.
        for args in [
            &["--token", "${TOKEN}", "--api-key=${env:KEY}"][..],
            &["--header", "Authorization: Bearer ${TOKEN}"],
            &["--header", "Authorization:${AUTH}"],
            &["--token", "$TOKEN", "--token", "GITHUB_TOKEN"],
            &["--api-key", "<your-key>", "--api-key=YOUR_API_KEY"],
            &["--api-key", "your-api-key-here", "--secret", "xxxx"],
            &["--token-file", "/run/token", "--private-key", "id.pem"],
            &["--credentials", "./creds.json", "--password", "@pass"],
            &["--max-tokens", "4096", "--auth-type", "oauth"],
            &["--no-token", "serve", "--author", "me", "--sort-key", "id"],
            &["-e", "GITHUB_TOKEN", "ghcr.io/github/github-mcp-server"],
            &["run", "auth:login", "--token"],
            &["https://h.dev/mcp?token=${TOKEN}&max_tokens=5"],
            &["sk-learn-server", "@scope/token-server@1.2.3"],
            &["-e", "API_KEY=", "-e", "GITHUB_TOKEN="],
            &["--token", "--api-key=${KEY}", "--token", "${A}=="],
        ] {
            assert!(flagged(args).is_empty(), "{args:?}: {:?}", flagged(args));
        }
    }
}
