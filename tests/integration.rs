use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn conforme() -> Command {
    Command::cargo_bin("conforme").unwrap()
}

fn create_project(agents_md: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("AGENTS.md"), agents_md).unwrap();
    dir
}

fn create_project_with_tools(agents_md: &str, tools: &[&str]) -> TempDir {
    let dir = create_project(agents_md);
    for tool in tools {
        match *tool {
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
            "codex" => fs::create_dir_all(dir.path().join(".codex")).unwrap(),
            "opencode" => fs::create_dir_all(dir.path().join(".opencode")).unwrap(),
            "zoocode" => fs::create_dir_all(dir.path().join(".roo")).unwrap(),
            "gemini" => fs::create_dir_all(dir.path().join(".gemini")).unwrap(),
            "zed" => fs::write(dir.path().join(".rules"), "").unwrap(),
            "kiro" => fs::create_dir_all(dir.path().join(".kiro")).unwrap(),
            "vibe" => fs::create_dir_all(dir.path().join(".vibe")).unwrap(),
            "kilo" => fs::create_dir_all(dir.path().join(".kilo")).unwrap(),
            "deepseek" => fs::create_dir_all(dir.path().join(".dsh")).unwrap(),
            "antigravity" => fs::create_dir_all(dir.path().join(".agents/rules")).unwrap(),
            _ => {}
        }
    }
    dir
}

// ===== Version / Help =====

#[test]
fn test_version_flag() {
    conforme()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("conforme"));
}

#[test]
fn test_help_flag() {
    conforme()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Conforme synchronizes configuration",
        ));
}

// ===== Init =====

#[test]
fn test_init_creates_agents_md() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "init"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Created AGENTS.md template"));

    assert!(dir.path().join("AGENTS.md").exists());
}

#[test]
fn test_init_does_not_overwrite_without_force() {
    let dir = create_project("# Existing content\n");

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "init"])
        .assert()
        .success()
        .stdout(predicate::str::contains("already exists"));

    let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(content.contains("Existing content"));
}

#[test]
fn test_init_overwrites_with_force() {
    let dir = create_project("# Old content\n");

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "init", "--force"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Created AGENTS.md template"));
}

// ===== Sync =====

#[test]
fn test_sync_requires_source() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("No source configured"));
}

#[test]
fn test_sync_creates_cursor_rules() {
    let agents_md = r#"# Instructions
Use TypeScript.

## Rule: TypeScript
<!-- activation: glob **/*.ts -->

Use strict mode.
"#;
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let general = dir.path().join(".cursor/rules/general.mdc");
    assert!(general.exists());
    let content = fs::read_to_string(&general).unwrap();
    assert!(content.contains("alwaysApply: true"));
    assert!(content.contains("Use TypeScript."));

    let ts_rule = dir.path().join(".cursor/rules/typescript.mdc");
    assert!(ts_rule.exists());
    let content = fs::read_to_string(&ts_rule).unwrap();
    assert!(content.contains("globs:"));
    assert!(content.contains("Use strict mode."));
}

#[test]
fn test_sync_creates_claude_config() {
    let agents_md = r#"# Instructions
General rules.

## Rule: Always On
<!-- activation: always -->

Keep it simple.

## Rule: API Rules
<!-- activation: glob src/api/** -->

Follow REST conventions.
"#;
    let dir = create_project_with_tools(agents_md, &["claude"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let claude_md = dir.path().join("CLAUDE.md");
    assert!(claude_md.exists());
    let content = fs::read_to_string(&claude_md).unwrap();
    assert!(content.contains("General rules."));
    assert!(content.contains("Keep it simple."));

    let api_rule = dir.path().join(".claude/rules/api-rules.md");
    assert!(api_rule.exists());
    let content = fs::read_to_string(&api_rule).unwrap();
    assert!(content.contains("paths:"));
    assert!(content.contains("src/api/**"));
}

#[test]
fn test_sync_creates_devin_config() {
    let agents_md = r#"# Instructions
Be helpful.

## Rule: Testing
<!-- activation: glob **/*.test.ts -->

Write thorough tests.
"#;
    let dir = create_project_with_tools(agents_md, &["devin"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let general = dir.path().join(".devin/rules/general.md");
    assert!(general.exists());
    let content = fs::read_to_string(&general).unwrap();
    assert!(content.contains("trigger: always_on"));

    let testing = dir.path().join(".devin/rules/testing.md");
    assert!(testing.exists());
    let content = fs::read_to_string(&testing).unwrap();
    assert!(content.contains("trigger: glob"));
    assert!(content.contains("**/*.test.ts"));
}

#[test]
fn test_sync_creates_copilot_config() {
    let agents_md = r#"# Instructions
Project guidelines.

## Rule: Python Rules
<!-- activation: glob **/*.py -->

Use type hints.
"#;
    let dir = create_project_with_tools(agents_md, &["copilot"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let instructions = dir.path().join(".github/copilot-instructions.md");
    assert!(instructions.exists());
    let content = fs::read_to_string(&instructions).unwrap();
    assert!(content.contains("Project guidelines."));

    let python_rule = dir
        .path()
        .join(".github/instructions/python-rules.instructions.md");
    assert!(python_rule.exists());
    let content = fs::read_to_string(&python_rule).unwrap();
    assert!(content.contains("applyTo:"));
    assert!(content.contains("Use type hints."));
}

#[test]
fn test_sync_dry_run_no_changes() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("dry-run"));

    // Should NOT have created files
    assert!(!dir.path().join(".cursor/rules/general.mdc").exists());
}

#[test]
fn test_sync_only_flag() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok", "devin"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync", "--only", "grok"])
        .assert()
        .success();

    // Cursor should have files
    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    // Devin should NOT
    assert!(!dir.path().join(".devin/rules/general.md").exists());
}

#[test]
fn test_sync_idempotent() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    // First sync
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wrote"));

    // Second sync — should be unchanged
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("already in sync"));
}

// ===== Check =====

#[test]
fn test_check_requires_source() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("No source configured"));
}

#[test]
fn test_check_in_sync_exits_0() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    // Sync first
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Check should pass
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success()
        .stdout(predicate::str::contains("All configs in sync"));
}

#[test]
fn test_check_out_of_sync_exits_1() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    // Sync first
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Modify a synced file
    fs::write(
        dir.path().join(".cursor/rules/general.mdc"),
        "modified content",
    )
    .unwrap();

    // Check should fail
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("out of sync"));
}

// ===== Status =====

#[test]
fn test_status_shows_tools() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "status"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("AGENTS.md")
                .and(predicate::str::contains("Grok Build"))
                .and(predicate::str::contains("Claude Code")),
        );
}

#[test]
fn test_status_no_agents_md() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "status"])
        .assert()
        .success()
        .stdout(predicate::str::contains("conforme init"));
}

// ===== Multi-tool sync =====

#[test]
fn test_sync_all_tools() {
    let agents_md = r#"# Instructions
Global rules.

## Rule: Frontend
<!-- activation: glob src/components/**/*.tsx -->

Use React best practices.
"#;
    let dir = create_project_with_tools(agents_md, &["grok", "claude", "devin", "copilot"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Verify all tools got files
    assert!(dir.path().join("CLAUDE.md").exists());
    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    assert!(dir.path().join(".devin/rules/general.md").exists());
    assert!(dir.path().join(".github/copilot-instructions.md").exists());
}

// ===== New adapters =====

#[test]
fn test_sync_creates_gemini_config() {
    let agents_md = "# Instructions\nBe helpful.\n";
    let dir = create_project_with_tools(agents_md, &["gemini"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let gemini = dir.path().join("GEMINI.md");
    assert!(gemini.exists());
    let content = fs::read_to_string(&gemini).unwrap();
    assert!(content.contains("Be helpful."));
}

#[test]
fn test_sync_creates_zoocode_config() {
    let agents_md = r#"# Instructions
General rules.

## Rule: Testing
<!-- activation: always -->

Write tests.
"#;
    let dir = create_project_with_tools(agents_md, &["zoocode"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(dir.path().join(".roo/rules/00-general.md").exists());
    assert!(dir.path().join(".roo/rules/01-testing.md").exists());
}

#[test]
fn test_sync_creates_zed_config() {
    let agents_md = "# Instructions\nUse Rust.\n";
    let dir = create_project_with_tools(agents_md, &["zed"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let rules = dir.path().join(".rules");
    assert!(rules.exists());
    let content = fs::read_to_string(&rules).unwrap();
    assert!(content.contains("Use Rust."));
}

#[test]
fn test_sync_deepseek_skills() {
    let agents_md = "# Instructions\nGlobal.\n\n## Skill: Deploy App\n<!-- description: Deploy it -->\nRun deploy.\n";
    let dir = create_project_with_tools(agents_md, &["deepseek"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let skill = dir.path().join(".dsh/skills/deploy-app/SKILL.md");
    assert!(skill.exists());
    let content = fs::read_to_string(&skill).unwrap();
    assert!(content.contains("name: deploy-app"));
    assert!(content.contains("description: Deploy it"));

    // AGENTS.md is read natively — the harness needs no generated copy of it.
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_sync_every_tool() {
    let agents_md = "# Instructions\nGlobal.\n";
    let dir = create_project_with_tools(
        agents_md,
        &[
            "grok", "claude", "devin", "copilot", "codex", "opencode", "zoocode", "gemini", "zed",
            "kiro", "deepseek", "vibe", "kilo",
        ],
    );

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(dir.path().join("CLAUDE.md").exists());
    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    assert!(dir.path().join(".devin/rules/general.md").exists());
    assert!(dir.path().join("GEMINI.md").exists());
    assert!(dir.path().join(".roo/rules/00-general.md").exists());
    assert!(dir.path().join(".rules").exists());
    assert!(dir.path().join(".kiro/steering/general.md").exists());
}

// ===== Hook =====

#[test]
fn test_hook_install_requires_git() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("AGENTS.md"), "# test").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "hook", "install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("No .git directory"));
}

#[test]
fn test_hook_install_and_uninstall() {
    let dir = TempDir::new().unwrap();
    // Create a fake git repo
    fs::create_dir_all(dir.path().join(".git/hooks")).unwrap();
    fs::write(dir.path().join("AGENTS.md"), "# test").unwrap();

    // Install
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "hook", "install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Pre-commit hook installed"));

    let hook = dir.path().join(".git/hooks/pre-commit");
    assert!(hook.exists());
    let content = fs::read_to_string(&hook).unwrap();
    assert!(content.contains("conforme check"));

    // Install again — should say already installed
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "hook", "install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("already installed"));

    // Uninstall
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "hook", "uninstall"])
        .assert()
        .success()
        .stdout(predicate::str::contains("uninstalled"));

    assert!(!hook.exists());
}

#[test]
fn test_sync_creates_kiro_config() {
    let agents_md = r#"# Instructions
Follow AWS patterns.

## Rule: Lambda
<!-- activation: glob **/*.lambda.ts -->

Use handler pattern.
"#;
    let dir = create_project_with_tools(agents_md, &["kiro"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let general = dir.path().join(".kiro/steering/general.md");
    assert!(general.exists());
    let content = fs::read_to_string(&general).unwrap();
    assert!(content.contains("inclusion: always"));

    let lambda = dir.path().join(".kiro/steering/lambda.md");
    assert!(lambda.exists());
    let content = fs::read_to_string(&lambda).unwrap();
    assert!(content.contains("inclusion: fileMatch"));
    assert!(content.contains("fileMatchPattern"));
}

#[test]
fn test_sync_skills_and_mcp() {
    let agents_md = r#"# Instructions
Use TypeScript.

## Skill: deploy
<!-- description: Deploy the application -->
<!-- tools: Bash -->

Run `npm run deploy`.

## MCP: filesystem
<!-- command: npx -->
<!-- args: -y, @modelcontextprotocol/server-filesystem -->

## Agent: reviewer
<!-- description: Code review agent -->
<!-- model: gpt-4o -->
<!-- tools: codebase, terminal -->

Review all changes for bugs.
"#;
    let dir = create_project_with_tools(agents_md, &["claude", "copilot", "codex"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Claude: skills + MCP
    assert!(dir.path().join(".claude/skills/deploy/SKILL.md").exists());
    let skill = fs::read_to_string(dir.path().join(".claude/skills/deploy/SKILL.md")).unwrap();
    assert!(skill.contains("name: deploy"));
    assert!(skill.contains("allowed-tools: Bash"));

    assert!(dir.path().join(".mcp.json").exists());
    let mcp = fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    assert!(mcp.contains("filesystem"));
    assert!(mcp.contains("npx"));

    // Copilot: skills + agents + MCP
    let copilot_skill = dir.path().join(".github/skills/deploy/SKILL.md");
    assert!(copilot_skill.exists());
    let copilot_skill_content = fs::read_to_string(&copilot_skill).unwrap();
    assert!(copilot_skill_content.contains("name: deploy"));
    assert!(copilot_skill_content.contains("allowed-tools: Bash"));
    assert!(dir.path().join(".github/agents/reviewer.agent.md").exists());
    let agent = fs::read_to_string(dir.path().join(".github/agents/reviewer.agent.md")).unwrap();
    assert!(agent.contains("name: reviewer"));
    assert!(agent.contains("model: gpt-4o"));

    assert!(dir.path().join(".vscode/mcp.json").exists());
    let mcp = fs::read_to_string(dir.path().join(".vscode/mcp.json")).unwrap();
    assert!(mcp.contains("\"servers\""));

    // Codex: skills + project-scoped MCP TOML
    assert!(dir.path().join(".agents/skills/deploy/SKILL.md").exists());
    let codex_mcp = fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(codex_mcp.contains("[mcp_servers.filesystem]"));
    assert!(codex_mcp.contains("command = \"npx\""));
}

// ===== Remove =====

#[test]
fn test_remove_deletes_tool_files() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok", "devin"]);

    // Sync first
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    assert!(dir.path().join(".devin/rules/general.md").exists());

    // Remove cursor only
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "remove", "grok"])
        .assert()
        .success()
        .stdout(predicate::str::contains("removed"));

    // Cursor files should be gone
    assert!(!dir.path().join(".cursor/rules/general.mdc").exists());
    // Devin files should still exist
    assert!(dir.path().join(".devin/rules/general.md").exists());
}

#[test]
fn test_remove_leaves_no_empty_tool_directory_behind() {
    // An emptied `.cursor/` kept Cursor detected, so the next sync (or the
    // pre-commit `check`) wrote back or demanded what `remove` deleted.
    let agents_md =
        "# Instructions\nHello.\n\n## Skill: deploy\n<!-- description: Deploy -->\nRun deploy.\n";
    let dir = create_project_with_tools(agents_md, &["grok", "devin"]);
    let root = dir.path().to_str().unwrap();

    conforme().args(["-C", root, "sync"]).assert().success();
    assert!(dir.path().join(".cursor/skills/deploy/SKILL.md").exists());

    conforme()
        .args(["-C", root, "remove", "grok"])
        .assert()
        .success();

    assert!(!dir.path().join(".cursor").exists());
    assert!(dir.path().join(".devin/rules/general.md").exists());
    conforme().args(["-C", root, "check"]).assert().success();
}

#[test]
fn test_remove_says_how_to_stop_a_tool_still_detected() {
    // `.cursor/mcp.json` is merged, never deleted: Cursor stays detected and
    // the next sync writes its files back unless it is excluded.
    let agents_md =
        "# Instructions\nHello.\n\n## MCP: fs\n<!-- command: npx -->\n<!-- args: -y, fs -->\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);
    let root = dir.path().to_str().unwrap();

    conforme().args(["-C", root, "sync"]).assert().success();
    conforme()
        .args(["-C", root, "remove", "grok"])
        .assert()
        .success()
        .stdout(predicate::str::contains("exclude"));

    assert!(dir.path().join(".cursor/mcp.json").exists());
    assert!(!dir.path().join(".cursor/rules").exists());
}

#[test]
fn test_remove_no_files() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    // Remove without syncing first — no files to remove
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "remove", "grok"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No files to remove"));
}

// ===== Help AI =====

#[test]
fn test_help_ai() {
    conforme().arg("help-ai").assert().success().stdout(
        predicate::str::contains("Claude Code")
            .and(predicate::str::contains("Grok Build"))
            .and(predicate::str::contains("Devin Desktop"))
            .and(predicate::str::contains("Kiro"))
            .and(predicate::str::contains("Mistral Vibe"))
            .and(predicate::str::contains("Kilo Code"))
            .and(predicate::str::contains("AGENTS.md")),
    );
}

// ===== Source-based flow =====

#[test]
fn test_sync_from_claude_source() {
    // Create a project with Claude as source and Cursor as target
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();

    // Write Claude config (source)
    fs::write(
        dir.path().join("CLAUDE.md"),
        "# Instructions\nUse TypeScript.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".claude/rules/api.md"),
        "---\npaths:\n  - src/api/**\n---\n\nFollow REST conventions.\n",
    )
    .unwrap();

    // Configure source
    fs::write(dir.path().join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Cursor should have the rules
    let general = dir.path().join(".cursor/rules/general.mdc");
    assert!(general.exists());
    let content = fs::read_to_string(&general).unwrap();
    assert!(content.contains("Use TypeScript."));
}

#[test]
fn test_sync_from_claude_mcp_to_codex() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude")).unwrap();
    fs::create_dir_all(dir.path().join(".codex")).unwrap();
    fs::write(
        dir.path().join("CLAUDE.md"),
        "# Instructions\nBe concise.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".mcp.json"),
        r#"{
  "mcpServers": {
    "dsfr": { "type": "stdio", "command": "npx", "args": ["dsfr-mcp"] },
    "docs": { "type": "http", "url": "https://example.com/mcp" }
  }
}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join(".codex/config.toml"),
        // The source decides which servers exist; a disabled one of Codex's own stays.
        "# Preserve me\nmodel = \"gpt-test\"\n\n[mcp_servers.local]\nurl = \"http://localhost:3000/mcp\"\nenabled = false\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "sync",
            "--from",
            "claude",
            "--only",
            "codex",
        ])
        .assert()
        .success();

    let content = fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(content.contains("# Preserve me"));
    assert!(content.contains("model = \"gpt-test\""));
    assert!(content.contains("[mcp_servers.local]"));
    assert!(content.contains("[mcp_servers.dsfr]"));
    assert!(content.contains("[mcp_servers.docs]"));
    assert!(content.contains("command = \"npx\""));
    assert!(content.contains("url = \"https://example.com/mcp\""));
}

#[test]
fn test_remove_codex_preserves_shared_config() {
    let agents_md = r#"# Instructions

## MCP: filesystem
<!-- command: npx -->
"#;
    let dir = create_project_with_tools(agents_md, &["codex"]);
    fs::write(
        dir.path().join(".codex/config.toml"),
        "model = \"gpt-test\"\n\n[mcp_servers.filesystem]\ncommand = \"npx\"\n",
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "remove", "codex"])
        .assert()
        .success();

    let content = fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(content.contains("model = \"gpt-test\""));
    assert!(content.contains("[mcp_servers.filesystem]"));
}

/// Zed, Gemini, Kilo and OpenCode merge MCP servers into a settings file that
/// also holds the user's own configuration. `remove <tool>` must leave that
/// file in place rather than deleting the user's settings along with it.
#[test]
fn test_remove_preserves_merged_settings_files() {
    let agents_md = r#"# Instructions
Be helpful.

## MCP: filesystem
<!-- command: npx -->
"#;
    let cases = [
        (
            "zed",
            ".zed/settings.json",
            r#"{"theme":"One Dark"}"#,
            "One Dark",
        ),
        (
            "gemini",
            ".gemini/settings.json",
            r#"{"theme":"GitHub"}"#,
            "GitHub",
        ),
        (
            "kilo",
            ".kilo/kilo.jsonc",
            r#"{"model":"anthropic/claude-sonnet-4-5"}"#,
            "claude-sonnet",
        ),
        (
            "opencode",
            ".opencode/opencode.json",
            r#"{"theme":"opencode"}"#,
            "theme",
        ),
    ];

    for (tool, settings, user_content, user_marker) in cases {
        let dir = create_project_with_tools(agents_md, &[tool]);
        let settings_path = dir.path().join(settings);
        fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
        fs::write(&settings_path, user_content).unwrap();

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "sync"])
            .assert()
            .success();
        let merged = fs::read_to_string(&settings_path).unwrap();
        assert!(
            merged.contains(user_marker),
            "{tool}: user key lost on sync"
        );
        assert!(
            merged.contains("filesystem"),
            "{tool}: MCP server not merged"
        );

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "remove", tool])
            .assert()
            .success();
        assert!(
            settings_path.exists(),
            "{tool}: `remove` deleted the user's {settings}"
        );
        let after = fs::read_to_string(&settings_path).unwrap();
        assert!(
            after.contains(user_marker),
            "{tool}: user key lost on remove"
        );
    }
}

/// The top-level `.opencode/` directory holds user-owned files next to the
/// generated agents (`package.json` for plugins, commands, tools). Orphan
/// cleanup must not sweep them.
#[test]
fn test_sync_opencode_preserves_user_files_in_dot_opencode() {
    let agents_md = r#"# Instructions
Be helpful.

## Agent: reviewer
<!-- description: Code review -->

Review for bugs.
"#;
    let dir = create_project_with_tools(agents_md, &["opencode"]);
    let package_json = dir.path().join(".opencode/package.json");
    fs::write(&package_json, r#"{"dependencies":{"some-plugin":"1.0.0"}}"#).unwrap();
    let command = dir.path().join(".opencode/commands/release.md");
    fs::create_dir_all(command.parent().unwrap()).unwrap();
    fs::write(&command, "Cut a release.\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(dir.path().join(".opencode/agents/reviewer.md").exists());
    assert!(package_json.exists(), "sync deleted .opencode/package.json");
    assert!(command.exists(), "sync deleted a user command");
}

/// Zed, OpenCode, VS Code (Copilot), Gemini, Kilo and Zoo Code settings may be
/// JSONC. A comment or trailing comma used to make conforme fall back to an
/// empty object and rewrite the file with its own keys only, wiping every
/// user setting. The merge must keep user keys and comments, and a second
/// run must see the file as in sync.
#[test]
fn test_sync_preserves_jsonc_settings_files() {
    let agents_md = r#"# Instructions
Be helpful.

## MCP: filesystem
<!-- command: npx -->
"#;
    let cases = [
        ("zed", ".zed/settings.json"),
        ("gemini", ".gemini/settings.json"),
        ("kilo", ".kilo/kilo.jsonc"),
        ("opencode", ".opencode/opencode.jsonc"),
        ("copilot", ".vscode/mcp.json"),
        ("zoocode", ".roo/mcp.json"),
    ];
    let user_content = "// project settings\n{\n  // keep me\n  \"user_setting\": \"kept\",\n}\n";

    for (tool, settings) in cases {
        let dir = create_project_with_tools(agents_md, &[tool]);
        let settings_path = dir.path().join(settings);
        fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
        fs::write(&settings_path, user_content).unwrap();

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "sync"])
            .assert()
            .success();
        let merged = fs::read_to_string(&settings_path).unwrap();
        assert!(
            merged.contains("\"kept\""),
            "{tool}: user key lost\n{merged}"
        );
        assert!(
            merged.contains("// keep me"),
            "{tool}: comment lost\n{merged}"
        );
        assert!(
            merged.contains("filesystem"),
            "{tool}: MCP not merged\n{merged}"
        );

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "check"])
            .assert()
            .success();
    }
}

/// A settings file conforme cannot parse must be left untouched: the sync
/// fails loudly instead of replacing it with conforme's keys alone.
#[test]
fn test_sync_refuses_to_overwrite_unparsable_settings() {
    let agents_md = r#"# Instructions
Be helpful.

## MCP: filesystem
<!-- command: npx -->
"#;
    let dir = create_project_with_tools(agents_md, &["zed"]);
    let settings_path = dir.path().join(".zed/settings.json");
    fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    let broken = "{ \"theme\": \"One Dark\", \"vim_mode\": ";
    fs::write(&settings_path, broken).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("will not overwrite"));
    assert_eq!(fs::read_to_string(&settings_path).unwrap(), broken);
}

/// `.vscode/mcp.json` and `.roo/mcp.json` also hold state conforme does not
/// generate: VS Code `inputs` (prompted secrets), and Zoo Code's per-server
/// `alwaysAllow`/`disabledTools`. Sync must keep it, and `remove` must not
/// delete the file wholesale.
#[test]
fn test_sync_and_remove_preserve_tool_state_in_mcp_files() {
    let agents_md = r#"# Instructions
Be helpful.

## MCP: filesystem
<!-- command: npx -->
"#;
    let cases = [
        (
            "copilot",
            ".vscode/mcp.json",
            r#"{"inputs":[{"id":"token","type":"promptString"}],"servers":{"filesystem":{"command":"old","envFile":".env"}}}"#,
            ["\"promptString\"", "\"envFile\""],
        ),
        (
            "zoocode",
            ".roo/mcp.json",
            r#"{"mcpServers":{"filesystem":{"command":"old","alwaysAllow":["read_file"],"disabledTools":["write_file"]}}}"#,
            ["\"read_file\"", "\"write_file\""],
        ),
    ];

    for (tool, mcp_file, user_content, markers) in cases {
        let dir = create_project_with_tools(agents_md, &[tool]);
        let mcp_path = dir.path().join(mcp_file);
        fs::create_dir_all(mcp_path.parent().unwrap()).unwrap();
        fs::write(&mcp_path, user_content).unwrap();

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "sync"])
            .assert()
            .success();
        let merged = fs::read_to_string(&mcp_path).unwrap();
        assert!(
            merged.contains("\"npx\""),
            "{tool}: server not updated\n{merged}"
        );
        assert!(
            !merged.contains("\"old\""),
            "{tool}: stale command kept\n{merged}"
        );
        for marker in markers {
            assert!(merged.contains(marker), "{tool}: lost {marker}\n{merged}");
        }

        conforme()
            .args(["-C", dir.path().to_str().unwrap(), "remove", tool])
            .assert()
            .success();
        assert!(mcp_path.exists(), "{tool}: `remove` deleted {mcp_file}");
    }
}

/// Orphan cleanup only deletes the kind of file conforme writes into a
/// directory. Kiro also accepts `.kiro/agents/<name>.json`, the DeepSeek
/// Harness accepts flat `.dsh/skills/<name>.md` skills, and a Copilot agent
/// may be a plain `.github/agents/<name>.md`; conforme generates none of
/// them, so a sync must never delete them.
#[test]
fn test_orphan_cleanup_spares_files_conforme_never_writes() {
    let agents_md = r#"# Instructions
Be helpful.

## Skill: deploy
<!-- description: Deploy the app -->
Run deploy.

## Agent: reviewer
<!-- description: Code review -->
Review for bugs.
"#;
    let dir = create_project_with_tools(agents_md, &["kiro", "deepseek", "copilot"]);
    let user_files = [
        (".kiro/agents/planner.json", r#"{"name":"planner"}"#),
        (
            ".dsh/skills/release.md",
            "---\nname: release\ndescription: Cut a release\n---\nRelease.\n",
        ),
        (
            ".github/agents/triage.md",
            "---\ndescription: Triage\n---\nTriage issues.\n",
        ),
    ];
    for (path, content) in user_files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
    }
    // A stale file of the generated kind is still an orphan.
    fs::create_dir_all(dir.path().join(".kiro/agents")).unwrap();
    fs::write(dir.path().join(".kiro/agents/old.md"), "Old.\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    for (path, _) in user_files {
        assert!(dir.path().join(path).exists(), "sync deleted {path}");
    }
    assert!(dir.path().join(".kiro/agents/reviewer.md").exists());
    assert!(!dir.path().join(".kiro/agents/old.md").exists());
}

#[test]
fn test_migrate_from_codex_preserves_shared_config() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".codex")).unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();
    fs::write(
        dir.path().join(".codex/config.toml"),
        "model = \"gpt-test\"\n\n[mcp_servers.filesystem]\ncommand = \"npx\"\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "codex",
            "--output",
            "grok",
        ])
        .assert()
        .success();

    assert!(dir.path().join(".codex/config.toml").exists());
    let codex = fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(codex.contains("model = \"gpt-test\""));
    let cursor = fs::read_to_string(dir.path().join(".cursor/mcp.json")).unwrap();
    assert!(cursor.contains("filesystem"));
}

#[test]
fn test_sync_from_flag_override() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".cursor/rules")).unwrap();
    fs::create_dir_all(dir.path().join(".windsurf")).unwrap();

    // Write Cursor rules (will be used as source via --from)
    fs::write(
        dir.path().join(".cursor/rules/general.mdc"),
        "---\nalwaysApply: true\n---\n\nCursor instructions.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync", "--from", "grok"])
        .assert()
        .success();

    // Devin should have been synced
    let devin_general = dir.path().join(".devin/rules/general.md");
    assert!(devin_general.exists());
    let content = fs::read_to_string(&devin_general).unwrap();
    assert!(content.contains("Cursor instructions."));
}

// ===== Orphan cleanup =====

#[test]
fn test_orphan_cleanup_on_rule_rename() {
    let agents_v1 =
        "# Instructions\nHello.\n\n## Rule: OldRule\n<!-- activation: always -->\n\nOld content.\n";
    let dir = create_project_with_tools(agents_v1, &["grok"]);

    // First sync creates oldrule.mdc
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(dir.path().join(".cursor/rules/oldrule.mdc").exists());

    // Rename the rule in AGENTS.md
    let agents_v2 =
        "# Instructions\nHello.\n\n## Rule: NewRule\n<!-- activation: always -->\n\nNew content.\n";
    fs::write(dir.path().join("AGENTS.md"), agents_v2).unwrap();

    // Second sync should create newrule.mdc and remove oldrule.mdc
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(dir.path().join(".cursor/rules/newrule.mdc").exists());
    assert!(!dir.path().join(".cursor/rules/oldrule.mdc").exists());
}

#[test]
fn test_no_clean_flag_keeps_orphans() {
    let agents_v1 =
        "# Instructions\nHello.\n\n## Rule: OldRule\n<!-- activation: always -->\n\nOld.\n";
    let dir = create_project_with_tools(agents_v1, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(dir.path().join(".cursor/rules/oldrule.mdc").exists());

    let agents_v2 =
        "# Instructions\nHello.\n\n## Rule: NewRule\n<!-- activation: always -->\n\nNew.\n";
    fs::write(dir.path().join("AGENTS.md"), agents_v2).unwrap();

    // With --no-clean, old file should remain
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync", "--no-clean"])
        .assert()
        .success();
    assert!(dir.path().join(".cursor/rules/newrule.mdc").exists());
    assert!(dir.path().join(".cursor/rules/oldrule.mdc").exists()); // still there!
}

// ===== Diff command =====

#[test]
fn test_diff_no_changes() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "diff"])
        .assert()
        .success()
        .stdout(predicate::str::contains("All configs in sync"));
}

#[test]
fn test_diff_shows_changes() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Modify AGENTS.md
    fs::write(dir.path().join("AGENTS.md"), "# Instructions\nUpdated.\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "diff"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Grok Build"));
}

// ===== Add command =====

#[test]
fn test_add_rule() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "rule",
            "TypeScript",
            "--activation",
            "glob **/*.ts",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added rule"));

    let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(content.contains("## Rule: TypeScript"));
    assert!(content.contains("activation: glob **/*.ts"));
}

#[test]
fn test_add_refuses_when_agents_md_is_regenerated_from_a_tool() {
    // With a Cursor source, AGENTS.md is an output: the next sync would drop
    // the added rule.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();
    fs::write(root.join("AGENTS.md"), "Generated.\n").unwrap();

    run(
        root,
        &["add", "rule", "TypeScript", "--activation", "always"],
    )
    .failure()
    .stderr(predicate::str::contains("grok"));
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "Generated.\n"
    );

    // A source reading AGENTS.md itself (Codex) keeps the addition.
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();
    run(
        root,
        &["add", "rule", "TypeScript", "--activation", "always"],
    )
    .success();
}

#[test]
fn test_add_mcp() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "mcp",
            "filesystem",
            "--command",
            "npx",
            "--args=-y,@mcp/server-fs",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added MCP server"));

    let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(content.contains("## MCP: filesystem"));
    assert!(content.contains("command: npx"));
}

#[test]
fn test_add_skill() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "skill",
            "deploy",
            "--description",
            "Deploy app",
            "--tools",
            "Bash",
        ])
        .assert()
        .success();

    let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(content.contains("## Skill: deploy"));
    assert!(content.contains("description: Deploy app"));
    assert!(content.contains("tools: Bash"));
}

// ===== Validation =====

#[test]
fn test_sync_fails_on_duplicate_rule_names() {
    let agents_md = "# Test\n\n## Rule: Same\n<!-- activation: always -->\nA.\n\n## Rule: Same\n<!-- activation: always -->\nB.\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Duplicate rule name"));
}

// ===== .conformerc.toml =====

#[test]
fn test_conformerc_exclude() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok", "devin"]);

    // Exclude devin
    fs::write(
        dir.path().join(".conformerc.toml"),
        "exclude = [\"devin\"]\n",
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Cursor should have files
    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    // Devin should NOT (excluded)
    assert!(!dir.path().join(".devin/rules/general.md").exists());
}

#[test]
fn test_conformerc_only() {
    let agents_md = "# Instructions\nHello.\n";
    let dir = create_project_with_tools(agents_md, &["grok", "devin", "claude"]);

    // Only sync to cursor
    fs::write(dir.path().join(".conformerc.toml"), "only = [\"grok\"]\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    assert!(!dir.path().join(".devin/rules/general.md").exists());
    // Claude would be skipped because only=cursor
}

// ===== Full real-world scenario =====

#[test]
fn test_full_config_all_tools() {
    let agents_md = r#"# Full Project Config

Use TypeScript with strict mode.

## Rule: TypeScript
<!-- activation: glob **/*.ts,**/*.tsx -->

Use strict TypeScript.

## Rule: Testing
<!-- activation: agent-decision -->
<!-- description: Apply for test files -->

Write thorough tests.

## Skill: deploy
<!-- description: Deploy to production -->
<!-- tools: Bash -->

Run `npm run deploy`.

## Agent: reviewer
<!-- description: Code review agent -->
<!-- model: gpt-4o -->
<!-- tools: Read, Grep -->

Review all changes for bugs.

## MCP: filesystem
<!-- command: npx -->
<!-- args: -y, @modelcontextprotocol/server-filesystem, /tmp -->
"#;
    let dir = create_project_with_tools(
        agents_md,
        &[
            "grok", "claude", "devin", "copilot", "kiro", "zoocode", "gemini", "zed",
        ],
    );

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Claude: CLAUDE.md + .claude/rules/ + skills + agents + .mcp.json
    assert!(dir.path().join("CLAUDE.md").exists());
    assert!(dir.path().join(".claude/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".claude/agents/reviewer.md").exists());
    assert!(dir.path().join(".mcp.json").exists());

    // Cursor: rules + agents + mcp
    assert!(dir.path().join(".cursor/rules/general.mdc").exists());
    assert!(dir.path().join(".cursor/rules/typescript.mdc").exists());
    assert!(dir.path().join(".cursor/agents/reviewer.md").exists());
    assert!(dir.path().join(".cursor/mcp.json").exists());

    // Copilot: instructions + skills + agents + mcp
    assert!(dir.path().join(".github/copilot-instructions.md").exists());
    assert!(dir.path().join(".github/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".github/agents/reviewer.agent.md").exists());
    assert!(dir.path().join(".vscode/mcp.json").exists());

    // Kiro: steering + skills + agents + mcp
    assert!(dir.path().join(".kiro/steering/general.md").exists());
    assert!(dir.path().join(".kiro/steering/typescript.md").exists());
    assert!(dir.path().join(".kiro/skills/deploy/SKILL.md").exists());
    assert!(dir.path().join(".kiro/agents/reviewer.md").exists());
    assert!(dir.path().join(".kiro/settings/mcp.json").exists());

    // Gemini: GEMINI.md + agents + mcp
    assert!(dir.path().join("GEMINI.md").exists());
    assert!(dir.path().join(".gemini/agents/reviewer.md").exists());
    assert!(dir.path().join(".gemini/settings.json").exists());

    // Zoo Code: rules + mcp
    assert!(dir.path().join(".roo/rules/00-general.md").exists());
    assert!(dir.path().join(".roo/mcp.json").exists());

    // Devin: rules + project MCP file
    assert!(dir.path().join(".devin/rules/general.md").exists());
    assert!(dir.path().join(".devin/mcp_config.json").exists());

    // Zed: .rules + settings
    assert!(dir.path().join(".rules").exists());
    assert!(dir.path().join(".zed/settings.json").exists());

    // Check should pass after sync
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

// ===== Init creates config =====

#[test]
fn test_init_creates_conformerc() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "init"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Created .conformerc.toml"));

    assert!(dir.path().join(".conformerc.toml").exists());
    assert!(dir.path().join("AGENTS.md").exists());

    let config = fs::read_to_string(dir.path().join(".conformerc.toml")).unwrap();
    assert!(config.contains("source"));
    assert!(config.contains("clean = true"));
}

// ===== End-to-end source flow =====

#[test]
fn test_end_to_end_claude_source_flow() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();
    fs::create_dir_all(dir.path().join(".windsurf")).unwrap();

    fs::write(dir.path().join("CLAUDE.md"), "Use TypeScript.\n").unwrap();
    fs::write(
        dir.path().join(".claude/rules/api.md"),
        "---\npaths:\n  - src/api/**\n---\n\nFollow REST.\n",
    )
    .unwrap();
    fs::write(dir.path().join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    // Sync from Claude source
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Cursor should have general + api rules
    let cursor_general = fs::read_to_string(dir.path().join(".cursor/rules/general.mdc")).unwrap();
    assert!(cursor_general.contains("Use TypeScript"));

    let cursor_api = fs::read_to_string(dir.path().join(".cursor/rules/api.mdc")).unwrap();
    assert!(cursor_api.contains("Follow REST"));
    assert!(cursor_api.contains("globs"));

    // Devin should have rules too
    let ws_general = fs::read_to_string(dir.path().join(".devin/rules/general.md")).unwrap();
    assert!(ws_general.contains("Use TypeScript"));

    // AGENTS.md should be generated
    assert!(dir.path().join("AGENTS.md").exists());
    let agents = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents.contains("Use TypeScript"));

    // Check should pass
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();

    // Diff should show in sync
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "diff"])
        .assert()
        .success()
        .stdout(predicate::str::contains("in sync"));
}

// ===== Add then sync round-trip =====

#[test]
fn test_add_then_sync_round_trip() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();

    // Init
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "init"])
        .assert()
        .success();

    // Add a rule via CLI
    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "rule",
            "Security",
            "--activation",
            "agent-decision",
            "--content",
            "Check for XSS.",
        ])
        .assert()
        .success();

    // Sync
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // Verify the rule made it to Cursor with correct frontmatter
    let security = fs::read_to_string(dir.path().join(".cursor/rules/security.mdc")).unwrap();
    assert!(security.contains("Check for XSS"));
}

// ===== Status shows source =====

#[test]
fn test_status_shows_configured_source() {
    let agents_md = "# Test\n";
    let dir = create_project_with_tools(agents_md, &["grok"]);
    fs::write(dir.path().join(".conformerc.toml"), "source = \"grok\"\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "status"])
        .assert()
        .success()
        .stdout(predicate::str::contains("grok"));
}

// ===== Migrate =====

#[test]
fn test_migrate_gemini_to_opencode() {
    let dir = TempDir::new().unwrap();
    // Set up gemini source
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(
        dir.path().join("GEMINI.md"),
        "# Instructions\n\nUse TypeScript.\n",
    )
    .unwrap();
    // Set up opencode target directory
    fs::create_dir_all(dir.path().join(".opencode")).unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "opencode",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Migrated"));

    // Source file should be deleted
    assert!(!dir.path().join("GEMINI.md").exists());
}

#[test]
fn test_migrate_gemini_to_cursor() {
    let dir = TempDir::new().unwrap();
    // Set up gemini source with content
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(
        dir.path().join("GEMINI.md"),
        "# Instructions\n\nUse TypeScript strict mode.\n",
    )
    .unwrap();
    // Set up cursor target
    fs::create_dir_all(dir.path().join(".cursor")).unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "grok",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Migrated"));

    // Source should be deleted
    assert!(!dir.path().join("GEMINI.md").exists());
    // Cursor rules should exist
    assert!(dir.path().join(".cursor/rules").is_dir());
}

#[test]
fn test_migrate_claude_to_antigravity_keeps_rules_out_of_agents_md() {
    // Antigravity loads AGENTS.md whole as always-on and writes each rule as
    // .agents/rules/<name>.md with its trigger: a rule left in AGENTS.md too
    // would apply everywhere and load twice.
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("CLAUDE.md"), "Be nice.\n").unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::write(
        dir.path().join(".claude/rules/ts.md"),
        "---\npaths: \"**/*.ts\"\n---\n\nUse strict mode.\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "antigravity",
        ])
        .assert()
        .success();

    let rule = fs::read_to_string(dir.path().join(".agents/rules/ts.md")).unwrap();
    assert!(rule.contains("trigger: glob"), "rule file: {rule}");
    assert!(rule.contains("Use strict mode."), "rule file: {rule}");
    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Be nice."), "AGENTS.md: {agents_md}");
    assert!(
        !agents_md.contains("## Rule:") && !agents_md.contains("Use strict mode."),
        "AGENTS.md must not repeat the rule Antigravity holds in its own file: {agents_md}"
    );
}

#[test]
fn test_migrate_claude_to_antigravity_keeps_rules_in_agents_md_for_codex() {
    // Codex stays in the project and reads only AGENTS.md: the rule
    // Antigravity writes in .agents/rules/ must stay in AGENTS.md too, or
    // Codex loses it.
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("CLAUDE.md"), "# Proj\nBe nice.\n").unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::write(
        dir.path().join(".claude/rules/ts.md"),
        "---\npaths: \"**/*.ts\"\n---\n\nUse strict mode.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".codex")).unwrap();
    fs::write(dir.path().join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();
    let before = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(before.contains("## Rule: ts"), "AGENTS.md: {before}");

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "antigravity",
        ])
        .assert()
        .success();

    let rule = fs::read_to_string(dir.path().join(".agents/rules/ts.md")).unwrap();
    assert!(rule.contains("Use strict mode."), "rule file: {rule}");
    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Be nice."), "AGENTS.md: {agents_md}");
    assert!(
        agents_md.contains("## Rule: ts") && agents_md.contains("Use strict mode."),
        "Codex reads only AGENTS.md and must keep the rule: {agents_md}"
    );
}

#[test]
fn test_migrate_antigravity_to_codex_moves_rule_files_into_agents_md() {
    // Antigravity keeps its instructions in AGENTS.md and its rules in
    // .agents/rules/; Codex has no rule file, so the rules go to AGENTS.md
    // rather than being deleted into nothing.
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("AGENTS.md"), "Be nice.\n").unwrap();
    fs::create_dir_all(dir.path().join(".agents/rules")).unwrap();
    fs::write(
        dir.path().join(".agents/rules/db.md"),
        "---\ntrigger: glob\nglobs: \"**/*.sql\"\n---\n\nDB rule.\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "antigravity",
            "--output",
            "codex",
        ])
        .assert()
        .success();

    assert!(!dir.path().join(".agents/rules/db.md").exists());
    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Be nice."), "AGENTS.md: {agents_md}");
    assert!(
        agents_md.contains("## Rule: db") && agents_md.contains("DB rule."),
        "the rule must survive in AGENTS.md: {agents_md}"
    );
}

#[test]
fn test_migrate_antigravity_to_codex_keeps_agents_md_rule_named_like_a_rule_file() {
    // Antigravity loads both the AGENTS.md section and the rule file of the
    // same name: migrating must keep the hand-written section untouched and
    // add the file rule under a name that does not collide, with a warning.
    let dir = TempDir::new().unwrap();
    let original = "Be nice.\n\n## Rule: style\n\nUse tabs.\n";
    fs::write(dir.path().join("AGENTS.md"), original).unwrap();
    fs::create_dir_all(dir.path().join(".agents/rules")).unwrap();
    fs::write(
        dir.path().join(".agents/rules/style.md"),
        "---\ntrigger: glob\nglobs: \"**/*.rs\"\n---\n\nUse spaces.\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "antigravity",
            "--output",
            "codex",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("style (rules file)"));

    assert!(!dir.path().join(".agents/rules/style.md").exists());
    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(
        agents_md.starts_with(original),
        "the hand-written AGENTS.md must be kept as is: {agents_md}"
    );
    assert!(
        agents_md.contains("## Rule: style (rules file)") && agents_md.contains("Use spaces."),
        "the rule file must survive under a non-colliding name: {agents_md}"
    );
}

#[test]
fn test_sync_from_antigravity_warns_rules_do_not_reach_agents_md_readers() {
    // AGENTS.md is Antigravity's own file, so sync never rewrites it: a rule
    // in .agents/rules/ cannot reach Codex, and sync says so.
    let dir = create_project_with_tools("Be nice.\n", &["antigravity", "codex", "claude"]);
    fs::write(
        dir.path().join(".conformerc.toml"),
        "source = \"antigravity\"\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".agents/rules/db.md"),
        "---\ntrigger: model_decision\ndescription: Database work\n---\n\nDB rule.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(
            predicate::str::contains("Codex CLI reads only AGENTS.md")
                .and(predicate::str::contains("(db)")),
        );
    assert_eq!(
        fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
        "Be nice.\n"
    );

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .stderr(predicate::str::contains("Codex CLI reads only AGENTS.md"));
}

#[test]
fn test_migrate_claude_to_codex_keeps_rules_in_agents_md() {
    // Codex writes no rule file: AGENTS.md is where the rule goes.
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("CLAUDE.md"), "Be nice.\n").unwrap();
    fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
    fs::write(
        dir.path().join(".claude/rules/ts.md"),
        "---\npaths: \"**/*.ts\"\n---\n\nUse strict mode.\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "codex",
        ])
        .assert()
        .success();

    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("## Rule: ts"), "AGENTS.md: {agents_md}");
    assert!(
        agents_md.contains("Use strict mode."),
        "AGENTS.md: {agents_md}"
    );
}

#[test]
fn test_migrate_dry_run_does_not_modify() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Hello world.\n").unwrap();
    fs::create_dir_all(dir.path().join(".opencode")).unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "opencode",
            "--dry-run",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("dry-run"));

    // Source file must still exist
    assert!(dir.path().join("GEMINI.md").exists());
}

#[test]
fn test_migrate_same_source_and_output_fails() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Hello.\n").unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "gemini",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be the same"));
}

#[test]
fn test_migrate_unknown_source_fails() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "nonexistent",
            "--output",
            "grok",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Unknown source tool"));
}

#[test]
fn test_migrate_unknown_output_fails() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Hello.\n").unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "nonexistent",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Unknown output tool"));
}

#[test]
fn test_migrate_source_not_detected_fails() {
    let dir = TempDir::new().unwrap();
    // No gemini files at all

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "grok",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not detected"));
}

#[test]
fn test_migrate_deletes_managed_directories_content() {
    let dir = TempDir::new().unwrap();
    // Set up gemini source with skills
    fs::create_dir_all(dir.path().join(".gemini/skills/deploy")).unwrap();
    fs::write(
        dir.path().join(".gemini/skills/deploy/SKILL.md"),
        "---\nname: deploy\n---\nDeploy.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".gemini/agents")).unwrap();
    fs::write(
        dir.path().join(".gemini/agents/reviewer.md"),
        "---\nkind: local\n---\nReview.\n",
    )
    .unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Instructions.\n").unwrap();
    // Set up opencode target
    fs::create_dir_all(dir.path().join(".opencode")).unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "gemini",
            "--output",
            "opencode",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Migrated"));

    // Source files should be deleted
    assert!(!dir.path().join("GEMINI.md").exists());
    assert!(!dir.path().join(".gemini/skills/deploy/SKILL.md").exists());
    assert!(!dir.path().join(".gemini/agents/reviewer.md").exists());
}

// ===== Watch requires source =====

#[test]
fn test_watch_requires_source() {
    let dir = TempDir::new().unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "watch"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("No source"));
}

// ===== Settings conforme merges into, never owns =====

const MCP_AGENTS_MD: &str = r#"# Instructions
Be helpful.

## MCP: fs
<!-- command: npx -->
<!-- args: -y, @mcp/fs -->
"#;

#[test]
fn test_sync_keeps_kiro_per_server_state_and_remove_keeps_the_file() {
    let dir = create_project_with_tools(MCP_AGENTS_MD, &["kiro"]);
    let mcp = dir.path().join(".kiro/settings/mcp.json");
    fs::create_dir_all(mcp.parent().unwrap()).unwrap();
    fs::write(
        &mcp,
        r#"{"mcpServers": {"fs": {"command": "old", "autoApprove": ["read"], "disabledTools": ["delete"], "disabled": true}}}"#,
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&mcp).unwrap()).unwrap();
    let fs_server = &value["mcpServers"]["fs"];
    assert_eq!(fs_server["command"], "npx");
    assert_eq!(fs_server["autoApprove"], serde_json::json!(["read"]));
    assert_eq!(fs_server["disabledTools"], serde_json::json!(["delete"]));
    // A synced server is re-enabled, so `check` never passes while it is hidden.
    assert!(fs_server.get("disabled").is_none());

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "remove", "kiro"])
        .assert()
        .success();
    assert!(mcp.exists(), "remove deleted the shared Kiro MCP file");
}

#[test]
fn test_sync_keeps_claude_and_cursor_per_server_settings() {
    let dir = create_project_with_tools(MCP_AGENTS_MD, &["claude", "grok"]);
    fs::write(
        dir.path().join(".mcp.json"),
        r#"{"mcpServers": {"fs": {"command": "old", "timeout": 30000}}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join(".cursor/mcp.json"),
        r#"{"mcpServers": {"fs": {"command": "old", "envFile": ".env"}}}"#,
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let read = |p: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.path().join(p)).unwrap()).unwrap()
    };
    let claude = read(".mcp.json");
    assert_eq!(claude["mcpServers"]["fs"]["command"], "npx");
    assert_eq!(claude["mcpServers"]["fs"]["timeout"], 30000);
    let cursor = read(".cursor/mcp.json");
    assert_eq!(cursor["mcpServers"]["fs"]["command"], "npx");
    assert_eq!(cursor["mcpServers"]["fs"]["envFile"], ".env");
}

#[test]
fn test_sync_keeps_user_opencode_agents() {
    let agents_md = r#"# Instructions
Be helpful.

## Agent: reviewer
<!-- description: Review -->
Review.
"#;
    let dir = create_project_with_tools(agents_md, &["opencode"]);
    let config = dir.path().join("opencode.json");
    let original = r#"{"agent": {"build": {"permission": {"bash": "ask"}}, "reviewer": {"description": "old", "mode": "subagent", "temperature": 0.2}}}"#;
    fs::write(&config, original).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    // The agent is written as `.opencode/agents/reviewer.md`; OpenCode 1's
    // `agent` entries are the user's and the file is left as it is.
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    assert!(dir.path().join(".opencode/agents/reviewer.md").is_file());

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_sync_without_source_servers_keeps_hand_written_mcp() {
    // A project that syncs only rules with conforme keeps its MCP servers in
    // each tool by hand: with no server in the source, they must survive.
    let dir = create_project_with_tools("# Instructions\nBe helpful.\n", &["zed", "grok"]);
    let settings = dir.path().join(".zed/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let zed = r#"{"theme": "One Dark", "context_servers": {"fs": {"command": "npx"}}}"#;
    fs::write(&settings, zed).unwrap();
    let cursor = dir.path().join(".cursor/mcp.json");
    let cursor_mcp = r#"{"mcpServers": {"mine": {"command": "node"}}}"#;
    fs::write(&cursor, cursor_mcp).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert_eq!(fs::read_to_string(&settings).unwrap(), zed);
    assert_eq!(fs::read_to_string(&cursor).unwrap(), cursor_mcp);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_migrate_between_tools_sharing_agents_skills_keeps_the_output() {
    let dir = TempDir::new().unwrap();
    let skill = dir.path().join(".agents/skills/deploy/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(dir.path().join(".rules"), "").unwrap();
    fs::write(
        &skill,
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "zed",
            "--output",
            "codex",
        ])
        .assert()
        .success();

    // Codex reads the same `.agents/skills/` Zed did: migrating must not
    // delete what it has just written there.
    let content = fs::read_to_string(&skill).unwrap();
    assert!(content.contains("name: deploy"), "{content}");
}

/// Every tool can be the source, and a second sync from it changes nothing.
/// Tools that read AGENTS.md natively (Codex, OpenCode, DeepSeek, Vibe, Kilo) used to
/// read back the AGENTS.md the previous sync generated as one block, so their
/// instructions grew on every sync and `check` never passed.
#[test]
fn test_sync_from_every_tool_is_idempotent() {
    let agents_md = r#"# Instructions
Be helpful.

## Rule: TS
<!-- activation: glob src/**/*.{ts,tsx} -->
Use TS.

## Rule: Docs
<!-- activation: agent-decision -->
<!-- description: Writing docs -->
Docs.

## Skill: Déployer App
<!-- description: Deploy -->
<!-- invocation: manual -->
Run deploy.

## Agent: reviewer
<!-- description: Review -->
<!-- model: sonnet -->
<!-- tools: Read, Grep, Bash, mcp__github__list_issues -->
Review.

## MCP: fs
<!-- command: npx -->
<!-- args: -y, @mcp/fs -->
<!-- env: TOKEN=${GH_TOKEN} -->

## MCP: api
<!-- url: https://example.com/mcp -->
<!-- headers: Authorization=Bearer ${API_KEY} -->
"#;
    let tools = [
        "claude", "grok", "devin", "copilot", "codex", "opencode", "zoocode", "gemini", "zed",
        "kiro", "deepseek", "vibe", "kilo",
    ];
    for source in conforme::adapters::all_adapters() {
        let dir = create_project_with_tools(agents_md, &tools);
        let root = dir.path().to_str().unwrap();
        conforme().args(["-C", root, "sync"]).assert().success();

        for _ in 0..2 {
            conforme()
                .args(["-C", root, "sync", "--from", source.id()])
                .assert()
                .success();
        }
        conforme()
            .args(["-C", root, "sync", "--from", source.id()])
            .assert()
            .success()
            .stdout(predicate::str::contains("All configs already in sync."));
        conforme()
            .args(["-C", root, "check", "--from", source.id()])
            .assert()
            .success();
    }
}

// ===== Regressions found by the 2026-10-01 review =====

#[test]
fn test_old_windsurf_id_is_an_error_not_silently_ignored() {
    let dir = create_project_with_tools("# Instructions\nBe helpful.\n", &["devin"]);
    let root = dir.path().to_str().unwrap();
    fs::create_dir_all(dir.path().join(".windsurf/rules")).unwrap();
    fs::write(dir.path().join(".windsurf/rules/team.md"), "Mine.\n").unwrap();

    // An ignored `exclude` would sync (and clean) the tool the user excluded.
    fs::write(
        dir.path().join(".conformerc.toml"),
        "exclude = [\"windsurf\"]\n",
    )
    .unwrap();
    conforme()
        .args(["-C", root, "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("renamed `devin`"));
    assert!(!dir.path().join(".devin/rules/general.md").exists());
    assert!(dir.path().join(".windsurf/rules/team.md").exists());

    fs::remove_file(dir.path().join(".conformerc.toml")).unwrap();
    for args in [
        vec!["sync", "--from", "windsurf"],
        vec!["sync", "--only", "windsurf"],
        vec!["remove", "windsurf"],
        vec!["migrate", "--source", "windsurf", "--output", "grok"],
    ] {
        conforme()
            .arg("-C")
            .arg(root)
            .args(&args)
            .assert()
            .failure()
            .stderr(predicate::str::contains("renamed `devin`"));
    }
}

#[test]
fn test_targets_leave_the_source_skills_root_alone() {
    // Codex is the source and reads a nested skill from `.agents/skills/`;
    // Zed writes skills to the same root and must not add a flat copy
    // there (Codex would load the skill twice).
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();
    fs::write(root.join(".rules"), "").unwrap();
    let nested = root.join(".agents/skills/team/deploy");
    fs::create_dir_all(nested.join("scripts")).unwrap();
    fs::write(
        nested.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();
    fs::write(nested.join("scripts/run.sh"), "echo").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(!root.join(".agents/skills/deploy").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    // Removing Zed does not delete what Codex, the source, reads.
    conforme()
        .args(["-C", root.to_str().unwrap(), "remove", "zed"])
        .assert()
        .success();
    assert!(nested.join("SKILL.md").exists());
    assert!(nested.join("scripts/run.sh").exists());
}

#[test]
fn test_migrate_between_tools_sharing_agents_skills_keeps_bundled_files() {
    let dir = TempDir::new().unwrap();
    let skill = dir.path().join(".agents/skills/deploy");
    fs::create_dir_all(skill.join("scripts")).unwrap();
    fs::write(dir.path().join(".rules"), "").unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();
    fs::write(skill.join("scripts/run.sh"), "echo").unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "zed",
            "--output",
            "codex",
        ])
        .assert()
        .success();
    assert!(skill.join("SKILL.md").exists());
    assert!(skill.join("scripts/run.sh").exists());
}

const NATIVE_AGENTS_MD: &str =
    "# Project\nAlways run make test.\n\n## Rule: TS\n<!-- activation: glob src/**/*.ts -->\nUse TS.\n";

#[test]
fn test_claude_source_reading_agents_md_keeps_it() {
    // Without CLAUDE.md, Claude Code loads AGENTS.md: it is the source's own
    // instruction file, never regenerated from the rest of the config.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), NATIVE_AGENTS_MD).unwrap();
    let skill = root.join(".claude/skills/deploy/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(
        &skill,
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        NATIVE_AGENTS_MD
    );
    let gemini = fs::read_to_string(root.join("GEMINI.md")).unwrap();
    assert!(gemini.contains("Always run make test."), "{gemini}");
    assert!(gemini.contains("Use TS."), "{gemini}");
    assert!(root.join(".gemini/skills/deploy/SKILL.md").exists());

    conforme()
        .args(["-C", root.to_str().unwrap(), "gitignore", "install"])
        .assert()
        .success();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(
        !gitignore.lines().any(|l| l.trim() == "/AGENTS.md"),
        "{gitignore}"
    );
}

#[test]
fn test_gemini_source_with_agents_md_context_file_keeps_it() {
    // `context.fileName` makes Gemini CLI load AGENTS.md instead of GEMINI.md.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), NATIVE_AGENTS_MD).unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        "{\n  // where Gemini reads its instructions\n  \"context\": {\"fileName\": [\"AGENTS.md\"]}\n}\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync", "--from", "gemini"])
        .assert()
        .success();

    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        NATIVE_AGENTS_MD
    );
    let claude = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(claude.contains("Always run make test."), "{claude}");
    assert!(root.join(".claude/rules/ts.md").exists());
}

fn run(root: &std::path::Path, args: &[&str]) -> assert_cmd::assert::Assert {
    let mut full = vec!["-C", root.to_str().unwrap()];
    full.extend_from_slice(args);
    conforme().args(full).assert()
}

const CLAUDE_MD_SOURCE: &str =
    "Top.\n\n## Rule: ts\n<!-- activation: glob **/*.ts -->\nStrict TS.\n";

#[test]
fn test_source_reading_claude_md_keeps_it_through_sync_remove_and_gitignore() {
    // Kilo Code reads CLAUDE.md when there is no AGENTS.md: that file is the
    // source. The Claude Code target must not rewrite it (which moved the rule
    // out, and the next sync then cleaned it everywhere), `remove claude`
    // must not delete it and `gitignore install` must not ignore it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kilo")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), CLAUDE_MD_SOURCE).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"kilo\"\n").unwrap();

    run(root, &["sync"]).success();
    run(root, &["sync"]).success();
    run(root, &["check"]).success();

    assert_eq!(
        fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
        CLAUDE_MD_SOURCE
    );
    let cursor = fs::read_to_string(root.join(".cursor/rules/ts.mdc")).unwrap();
    assert!(cursor.contains("Strict TS."), "{cursor}");

    run(root, &["gitignore", "install"]).success();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(!gitignore.lines().any(|l| l == "/CLAUDE.md"), "{gitignore}");

    run(root, &["remove", "claude"]).success();
    assert_eq!(
        fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
        CLAUDE_MD_SOURCE
    );
}

#[test]
fn test_deepseek_shared_skills_fallback_is_the_sources() {
    // dsh reads `.agents/skills` when `.dsh/skills` has none: Codex must not
    // rewrite those skills, `remove codex` must not delete them, and they
    // stay tracked.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".dsh")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    let skill = root.join(".agents/skills/lint/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    let text =
        "---\nname: lint\ndescription: Lint\nlicense: MIT\nallowed-tools: Bash\n---\nLint.\n";
    fs::write(&skill, text).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"deepseek\"\n").unwrap();

    run(root, &["sync"]).success();
    assert_eq!(fs::read_to_string(&skill).unwrap(), text);

    run(root, &["gitignore", "install"]).success();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(!gitignore.contains(".agents/skills/"), "{gitignore}");

    run(root, &["remove", "codex"]).success();
    assert_eq!(fs::read_to_string(&skill).unwrap(), text);
}

#[test]
fn test_check_status_diff_and_gitignore_respect_exclude() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "Instr.\n").unwrap();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    fs::write(
        root.join(".conformerc.toml"),
        "exclude = [\"kiro\", \"grok\"]\n",
    )
    .unwrap();
    fs::write(root.join(".cursor/rules/mine.mdc"), "Hand-written.\n").unwrap();

    run(root, &["sync"]).success();
    // Excluded tools are not "out of sync": the pre-commit hook passes.
    run(root, &["check"]).success();
    run(root, &["diff"])
        .success()
        .stdout(predicate::str::contains("No other tool to compare"));
    run(root, &["status"])
        .success()
        .stdout(predicate::str::contains("Excluded"));

    run(root, &["gitignore", "install"]).success();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(!gitignore.contains(".cursor/"), "{gitignore}");
    assert!(!gitignore.contains(".kiro/"), "{gitignore}");
}

#[test]
fn test_check_reports_a_stale_generated_agents_md() {
    // With a Claude Code source, AGENTS.md is generated for Codex, OpenCode,
    // DeepSeek, Vibe and Kilo: `check` must notice when it is stale.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("CLAUDE.md"), "First.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    run(root, &["sync"]).success();
    run(root, &["check"]).success();
    fs::write(root.join("CLAUDE.md"), "Second.\n").unwrap();
    run(root, &["check"])
        .failure()
        .stdout(predicate::str::contains("AGENTS.md"));
}

#[test]
fn test_gemini_target_writes_the_context_file_it_loads() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "Instr.\n").unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        r#"{"context": {"fileName": "CONTEXT.md"}}"#,
    )
    .unwrap();

    run(root, &["sync"]).success();
    assert_eq!(
        fs::read_to_string(root.join("CONTEXT.md")).unwrap(),
        "Instr.\n"
    );
    assert!(!root.join("GEMINI.md").exists());

    // Gemini loading AGENTS.md alone already gets everything from it.
    fs::remove_file(root.join("CONTEXT.md")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        r#"{"context": {"fileName": ["AGENTS.md"]}}"#,
    )
    .unwrap();
    run(root, &["sync"]).success();
    assert!(!root.join("GEMINI.md").exists());
    assert!(!root.join("CONTEXT.md").exists());
}

#[test]
fn test_gemini_source_reads_gemini_md_beside_the_configured_context_file() {
    // `context.fileName` adds names to GEMINI.md, it does not replace it
    // (Gemini CLI `setGeminiMdFilename`): with Gemini as the source, a
    // GEMINI.md it does not name was dropped from every other tool.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        r#"{"context": {"fileName": ["AGENTS.md"]}}"#,
    )
    .unwrap();
    fs::write(root.join("AGENTS.md"), "Agents text.\n").unwrap();
    fs::write(root.join("GEMINI.md"), "Gemini text.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"gemini\"\n").unwrap();

    run(root, &["sync"]).success();
    run(root, &["check"]).success();
    let claude = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(claude.contains("Agents text."), "{claude}");
    assert!(claude.contains("Gemini text."), "{claude}");
    assert_eq!(
        fs::read_to_string(root.join("GEMINI.md")).unwrap(),
        "Gemini text.\n"
    );

    // It is a source file now: never ignored.
    run(root, &["gitignore", "install"]).success();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(!gitignore.lines().any(|l| l == "/GEMINI.md"), "{gitignore}");
}

#[cfg(unix)]
#[test]
fn test_gemini_source_reads_a_linked_gemini_md_once() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(
        root.join(".gemini/settings.json"),
        r#"{"context": {"fileName": ["AGENTS.md"]}}"#,
    )
    .unwrap();
    fs::write(root.join("AGENTS.md"), "Shared text.\n").unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("GEMINI.md")).unwrap();

    run(root, &["sync", "--from", "gemini"]).success();
    let claude = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert_eq!(claude.matches("Shared text.").count(), 1, "{claude}");
}

#[test]
fn test_claude_local_md_does_not_turn_agents_md_into_an_output() {
    // A personal CLAUDE.local.md must not make conforme regenerate the shared
    // AGENTS.md of a Claude Code source on one machine and not on another.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join(".claude/rules/style.md"), "Use tabs.\n").unwrap();
    fs::write(root.join("AGENTS.md"), NATIVE_AGENTS_MD).unwrap();
    fs::write(root.join("CLAUDE.local.md"), "My notes.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    run(root, &["sync"]).success();
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        NATIVE_AGENTS_MD
    );
}

#[test]
fn test_sync_from_an_empty_source_writes_and_cleans_nothing() {
    // A source tool that reads back as empty (a bare `.roo/`) must neither
    // write a blank AGENTS.md nor clean every rule of the other tools.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".roo")).unwrap();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    let old = "---\nalwaysApply: true\n---\nOld.\n";
    fs::write(root.join(".cursor/rules/old.mdc"), old).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync", "--from", "zoocode"])
        .assert()
        .success()
        .stderr(predicate::str::contains("nothing to sync"));

    assert!(!root.join("AGENTS.md").exists());
    assert_eq!(
        fs::read_to_string(root.join(".cursor/rules/old.mdc")).unwrap(),
        old
    );
}

fn migrate(root: &std::path::Path, source: &str, output: &str) {
    conforme()
        .args([
            "-C",
            root.to_str().unwrap(),
            "migrate",
            "--source",
            source,
            "--output",
            output,
        ])
        .assert()
        .success();
}

#[test]
fn test_migrate_codex_to_zed_leaves_shared_skills_byte_identical() {
    // Codex and Zed read the same `.agents/skills/`: migrating between them
    // must not rewrite the user's skills (dropping `license`, `metadata` or
    // keys another tool reads, such as `mcpServers`) nor add flat copies of
    // nested ones.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    let linear = root.join(".agents/skills/linear/SKILL.md");
    let nested = root.join(".agents/skills/nested/deep/SKILL.md");
    fs::create_dir_all(linear.parent().unwrap()).unwrap();
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    let linear_text = "---\nname: linear\ndescription: Linear issues\nlicense: MIT\nmetadata:\n  short-description: Issues\nmcpServers:\n  linear:\n    url: https://mcp.linear.app/mcp\n---\nUse Linear.\n";
    let nested_text = "---\nname: deep\ndescription: Deep\n---\nDeep.\n";
    fs::write(&linear, linear_text).unwrap();
    fs::write(&nested, nested_text).unwrap();

    migrate(root, "codex", "zed");

    assert_eq!(fs::read_to_string(&linear).unwrap(), linear_text);
    assert_eq!(fs::read_to_string(&nested).unwrap(), nested_text);
    assert!(!root.join(".agents/skills/deep").exists());
}

#[test]
fn test_migrate_keeps_skills_another_detected_tool_reads() {
    // Zed → Claude while Codex is still set up: `.agents/skills/` is Codex's
    // too, so the migration must leave it in place.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join(".rules"), "Be helpful.\n").unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    let skill = root.join(".agents/skills/deploy/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(
        &skill,
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();

    migrate(root, "zed", "claude");

    assert!(!root.join(".rules").exists());
    assert!(root.join(".claude/skills/deploy/SKILL.md").exists());
    assert_eq!(
        fs::read_to_string(&skill).unwrap(),
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n"
    );
}

#[test]
fn test_migrate_is_not_blocked_by_another_tools_unreadable_settings() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join(".rules"), "Be helpful.\n").unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(root.join(".gemini/settings.json"), "{ not json").unwrap();
    fs::create_dir_all(root.join(".zed")).unwrap();
    fs::write(
        root.join(".zed/settings.json"),
        r#"{"context_servers": {"fs": {"command": "npx"}}}"#,
    )
    .unwrap();

    migrate(root, "zed", "claude");

    assert!(root.join("CLAUDE.md").exists());
    assert_eq!(
        fs::read_to_string(root.join(".gemini/settings.json")).unwrap(),
        "{ not json"
    );
}

#[test]
fn test_migrate_to_a_tool_reading_agents_md_writes_it() {
    // Codex keeps its instructions in AGENTS.md: migrating there must write
    // it, not delete CLAUDE.md and the rules into nothing.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Precious.\n").unwrap();
    fs::write(root.join(".claude/rules/style.md"), "Tabs.\n").unwrap();

    migrate(root, "claude", "codex");

    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("Precious."), "{agents}");
    assert!(agents.contains("## Rule: style"), "{agents}");
    assert!(agents.contains("Tabs."), "{agents}");
    assert!(!root.join("CLAUDE.md").exists());
}

#[test]
fn test_migrate_refuses_to_overwrite_a_different_agents_md() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Precious.\n").unwrap();
    fs::write(root.join("AGENTS.md"), "Something else.\n").unwrap();

    run(
        root,
        &["migrate", "--source", "claude", "--output", "codex"],
    )
    .failure()
    .stderr(predicate::str::contains("AGENTS.md"));

    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "Something else.\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
        "Precious.\n"
    );
}

#[test]
fn test_migrate_replaces_the_agents_md_sync_generated_from_the_source() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".opencode")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Use tabs.\n").unwrap();
    fs::write(
        root.join(".claude/rules/typescript.md"),
        "---\npaths: \"**/*.ts\"\n---\n\nNo any.\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    run(root, &["sync"]).success();
    assert!(root.join("AGENTS.md").exists());

    run(
        root,
        &["migrate", "--source", "claude", "--output", "opencode"],
    )
    .success();

    let agents_md = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Use tabs."), "{agents_md}");
    assert!(agents_md.contains("## Rule: typescript"), "{agents_md}");
    assert!(agents_md.contains("No any."), "{agents_md}");
    assert!(!root.join("CLAUDE.md").exists());
}

#[test]
fn test_migrate_keeps_what_the_output_cannot_hold() {
    // A skill's text files travel with it; a file conforme cannot carry (not
    // text) keeps its folder in place; Zed has no agents, so they stay.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("GEMINI.md"), "Instr.\n").unwrap();
    let skill = root.join(".gemini/skills/deploy");
    fs::create_dir_all(skill.join("scripts")).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\nRun scripts/run.sh.\n",
    )
    .unwrap();
    fs::write(skill.join("scripts/run.sh"), "echo deploy\n").unwrap();
    let logo = root.join(".gemini/skills/brand");
    fs::create_dir_all(&logo).unwrap();
    fs::write(
        logo.join("SKILL.md"),
        "---\nname: brand\ndescription: Brand\n---\nUse logo.png.\n",
    )
    .unwrap();
    fs::write(
        logo.join("logo.png"),
        [0x89u8, 0x50, 0x4e, 0x47, 0xff, 0xfe],
    )
    .unwrap();
    fs::create_dir_all(root.join(".gemini/agents")).unwrap();
    let agent = "---\nname: rev\ndescription: Review\nkind: local\n---\nReview.\n";
    fs::write(root.join(".gemini/agents/rev.md"), agent).unwrap();

    migrate(root, "gemini", "zed");

    assert_eq!(
        fs::read_to_string(root.join(".agents/skills/deploy/scripts/run.sh")).unwrap(),
        "echo deploy\n"
    );
    assert!(!skill.join("SKILL.md").exists());
    assert!(!skill.join("scripts/run.sh").exists());
    assert!(logo.join("logo.png").exists());
    assert!(logo.join("SKILL.md").exists());
    assert_eq!(
        fs::read_to_string(root.join(".gemini/agents/rev.md")).unwrap(),
        agent
    );
    assert!(!root.join("GEMINI.md").exists());
}

#[test]
fn test_migrate_names_the_kept_agent_the_next_sync_would_remove() {
    // Zed has no agents, so migrate keeps Claude's; the next sync reads Zed
    // and would delete it as an orphan. migrate names it, and excluding
    // Claude Code, as advised, keeps it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/agents")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Instr.\n").unwrap();
    let agent = "---\nname: rev\ndescription: Review\n---\nReview.\n";
    fs::write(root.join(".claude/agents/rev.md"), agent).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    let output = run(root, &["migrate", "--source", "claude", "--output", "zed"]).success();
    // Paths print with the platform's separator.
    let stdout = String::from_utf8_lossy(&output.get_output().stdout).replace('\\', "/");
    assert!(
        stdout.contains("the next `conforme sync` would remove them:\n    .claude/agents/rev.md\n"),
        "{stdout}"
    );
    assert_eq!(
        fs::read_to_string(root.join(".claude/agents/rev.md")).unwrap(),
        agent
    );

    fs::write(
        root.join(".conformerc.toml"),
        "source = \"zed\"\nexclude = [\"claude\"]\n",
    )
    .unwrap();
    run(root, &["sync"]).success();
    assert_eq!(
        fs::read_to_string(root.join(".claude/agents/rev.md")).unwrap(),
        agent
    );
}

/// Every skills directory each tool reads, relative to the project root.
const SKILL_ROOTS: &[&str] = &[
    ".cursor/skills",
    ".devin/skills",
    ".github/skills",
    ".agents/skills",
    ".opencode/skills",
    ".roo/skills",
    ".gemini/skills",
    ".kiro/skills",
    ".dsh/skills",
];

#[test]
fn test_bundled_skill_files_reach_every_tool_and_stay_in_step() {
    // A skill's scripts and references are part of it: every tool's copy gets
    // them, and a file removed from the source leaves every copy.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let skill = root.join(".claude/skills/deploy");
    fs::create_dir_all(skill.join("scripts")).unwrap();
    fs::create_dir_all(skill.join("references")).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\nRun scripts/run.sh, see references/env.md.\n",
    )
    .unwrap();
    fs::write(skill.join("scripts/run.sh"), "echo deploy\n").unwrap();
    fs::write(skill.join("references/env.md"), "# Env\n").unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    for tool_dir in [
        ".cursor",
        ".devin",
        ".codex",
        ".opencode",
        ".roo",
        ".gemini",
        ".kiro",
        ".dsh",
    ] {
        fs::create_dir_all(root.join(tool_dir)).unwrap();
    }
    fs::create_dir_all(root.join(".github/skills")).unwrap();

    run(root, &["sync"]).success();
    for skills_root in SKILL_ROOTS {
        let copy = root.join(skills_root).join("deploy");
        assert_eq!(
            fs::read_to_string(copy.join("scripts/run.sh")).unwrap(),
            "echo deploy\n",
            "{skills_root}"
        );
        assert_eq!(
            fs::read_to_string(copy.join("references/env.md")).unwrap(),
            "# Env\n",
            "{skills_root}"
        );
    }
    run(root, &["check"]).success();

    fs::remove_file(skill.join("references/env.md")).unwrap();
    run(root, &["check"]).failure();
    run(root, &["sync"]).success();
    for skills_root in SKILL_ROOTS {
        let copy = root.join(skills_root).join("deploy");
        assert!(!copy.join("references/env.md").exists(), "{skills_root}");
        assert!(copy.join("scripts/run.sh").exists(), "{skills_root}");
    }
    run(root, &["check"]).success();
}

#[test]
fn test_a_skill_removed_from_the_source_leaves_every_copy() {
    // conforme marks the copies it generates; a marked copy whose skill left
    // the source is deleted, a skill written by hand in a tool is kept.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    for name in ["deploy", "review"] {
        let skill = root.join(".claude/skills").join(name);
        fs::create_dir_all(skill.join("scripts")).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {name}\n---\nDo {name}.\n"),
        )
        .unwrap();
        fs::write(skill.join("scripts/run.sh"), "echo\n").unwrap();
    }
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    for tool_dir in [
        ".cursor",
        ".devin",
        ".codex",
        ".opencode",
        ".roo",
        ".gemini",
        ".kiro",
        ".dsh",
    ] {
        fs::create_dir_all(root.join(tool_dir)).unwrap();
    }
    fs::create_dir_all(root.join(".github/skills")).unwrap();
    let own = root.join(".cursor/skills/my-own");
    fs::create_dir_all(&own).unwrap();
    fs::write(
        own.join("SKILL.md"),
        "---\nname: my-own\ndescription: Mine\n---\nMine.\n",
    )
    .unwrap();

    run(root, &["sync"]).success();
    for skills_root in SKILL_ROOTS {
        assert!(
            root.join(skills_root).join("review/.conforme").is_file(),
            "{skills_root}"
        );
    }

    fs::remove_dir_all(root.join(".claude/skills/review")).unwrap();
    run(root, &["check"])
        .failure()
        .stdout(predicate::str::contains("review"));
    run(root, &["sync"]).success();
    run(root, &["check"]).success();

    for skills_root in SKILL_ROOTS {
        assert!(
            !root.join(skills_root).join("review").exists(),
            "{skills_root}"
        );
        assert!(
            root.join(skills_root).join("deploy/SKILL.md").exists(),
            "{skills_root}"
        );
    }
    assert_eq!(
        fs::read_to_string(own.join("SKILL.md")).unwrap(),
        "---\nname: my-own\ndescription: Mine\n---\nMine.\n"
    );
}

#[test]
fn test_marked_skills_in_the_sources_own_directory_are_kept() {
    // With Codex as the source, `.agents/skills` is its config: Zed shares
    // the directory, and the copies an earlier sync marked there are now
    // the source's skills, never orphans.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join(".rules"), "").unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    let skill = root.join(".agents/skills/deploy");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\nRun.\n",
    )
    .unwrap();
    fs::write(skill.join(".conforme"), "generated earlier\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();

    run(root, &["sync"]).success();
    run(root, &["check"]).success();

    assert!(skill.join("SKILL.md").exists());
}

#[test]
fn test_migrate_refuses_an_empty_source() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".roo")).unwrap();

    run(
        root,
        &["migrate", "--source", "zoocode", "--output", "claude"],
    )
    .failure()
    .stderr(predicate::str::contains("nothing to migrate"));
}

#[test]
fn test_migrate_keeps_files_conforme_never_reads() {
    // Kiro `.json` agents and Zoo Code `.txt` rules are not read by conforme:
    // migrating away must not delete them along with the generated files.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kiro/agents")).unwrap();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::write(root.join(".kiro/steering/style.md"), "Use tabs.\n").unwrap();
    fs::write(
        root.join(".kiro/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Review\n---\nReview.\n",
    )
    .unwrap();
    fs::write(
        root.join(".kiro/agents/json-agent.json"),
        "{\"name\": \"j\"}",
    )
    .unwrap();

    migrate(root, "kiro", "claude");

    assert!(!root.join(".kiro/agents/reviewer.md").exists());
    assert_eq!(
        fs::read_to_string(root.join(".kiro/agents/json-agent.json")).unwrap(),
        "{\"name\": \"j\"}"
    );

    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".roo/rules")).unwrap();
    fs::write(root.join(".roo/rules/01-style.md"), "Use tabs.\n").unwrap();
    fs::write(root.join(".roo/rules/notes.txt"), "Plain notes.\n").unwrap();

    migrate(root, "zoocode", "claude");

    assert!(!root.join(".roo/rules/01-style.md").exists());
    assert_eq!(
        fs::read_to_string(root.join(".roo/rules/notes.txt")).unwrap(),
        "Plain notes.\n"
    );
}

#[test]
fn test_opencode_env_references_reach_other_tools_in_their_syntax() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(
        root.join("opencode.json"),
        r#"{"mcp": {"servers": {"api": {"type": "remote", "url": "https://e.x/mcp", "headers": {"Authorization": "Bearer {env:GH_TOKEN}"}}}}}"#,
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync", "--from", "opencode"])
        .assert()
        .success();
    let cursor: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".cursor/mcp.json")).unwrap()).unwrap();
    assert_eq!(
        cursor["mcpServers"]["api"]["headers"]["Authorization"],
        "Bearer ${env:GH_TOKEN}"
    );
}

#[test]
fn test_orphan_cleanup_keeps_agent_drafts_and_docs() {
    let agents_md = "# Instructions\nBe helpful.\n\n## Agent: reviewer\n<!-- description: Review -->\nReview.\n";
    let dir = create_project_with_tools(agents_md, &["claude", "gemini"]);
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/agents")).unwrap();
    fs::create_dir_all(root.join(".gemini/agents")).unwrap();
    fs::write(root.join(".claude/agents/README.md"), "# Our agents\n").unwrap();
    fs::write(
        root.join(".claude/agents/draft.md"),
        "---\nname: draft\n---\nNot ready.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/agents/old.md"),
        "---\nname: old\ndescription: Old\n---\nOld.\n",
    )
    .unwrap();
    fs::write(
        root.join(".gemini/agents/_draft.md"),
        "---\nname: draft\ndescription: d\n---\nNot ready.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(root.join(".claude/agents/README.md").exists());
    assert!(root.join(".claude/agents/draft.md").exists());
    assert!(root.join(".gemini/agents/_draft.md").exists());
    // A real agent the source no longer has is still cleaned.
    assert!(!root.join(".claude/agents/old.md").exists());
    assert!(root.join(".claude/agents/reviewer.md").exists());
}

const GEMINI_REMOTE_AGENT: &str =
    "---\nkind: remote\nname: remote-helper\nagent_card_url: https://agents.example.com/card.json\n---\n";
const GEMINI_REMOTE_AGENTS_LIST: &str =
    "---\n- kind: remote\n  name: a\n  agent_card_url: https://a.example.com/card.json\n- kind: remote\n  name: b\n  agent_card_url: https://b.example.com/card.json\n---\n";

#[test]
fn test_gemini_remote_agents_survive_a_sync() {
    // Remote (A2A) agents have no portable form: conforme must not sweep them
    // as orphans when Gemini is a target.
    let agents_md = "# Instructions\nBe helpful.\n\n## Agent: reviewer\n<!-- description: Review -->\nReview.\n";
    let dir = create_project_with_tools(agents_md, &["gemini"]);
    let root = dir.path();
    fs::create_dir_all(root.join(".gemini/agents")).unwrap();
    fs::write(
        root.join(".gemini/agents/remote-helper.md"),
        GEMINI_REMOTE_AGENT,
    )
    .unwrap();
    fs::write(
        root.join(".gemini/agents/fleet.md"),
        GEMINI_REMOTE_AGENTS_LIST,
    )
    .unwrap();
    // `kind` defaults to `remote` on a remote agent: one carrying only an
    // agent card is remote too.
    let implicit = "---\nname: card-only\nagent_card_url: https://c.example.com/card.json\n---\n";
    fs::write(root.join(".gemini/agents/card-only.md"), implicit).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert_eq!(
        fs::read_to_string(root.join(".gemini/agents/card-only.md")).unwrap(),
        implicit
    );
    assert_eq!(
        fs::read_to_string(root.join(".gemini/agents/remote-helper.md")).unwrap(),
        GEMINI_REMOTE_AGENT
    );
    assert_eq!(
        fs::read_to_string(root.join(".gemini/agents/fleet.md")).unwrap(),
        GEMINI_REMOTE_AGENTS_LIST
    );
    assert!(root.join(".gemini/agents/reviewer.md").exists());
}

#[test]
fn test_gemini_remote_agents_are_not_read_as_local_agents() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("GEMINI.md"), "Be helpful.\n").unwrap();
    fs::create_dir_all(root.join(".gemini/agents")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(
        root.join(".gemini/agents/remote-helper.md"),
        GEMINI_REMOTE_AGENT,
    )
    .unwrap();
    fs::write(
        root.join(".gemini/agents/fleet.md"),
        GEMINI_REMOTE_AGENTS_LIST,
    )
    .unwrap();
    fs::write(
        root.join(".gemini/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Review\n---\nReview.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync", "--from", "gemini"])
        .assert()
        .success();

    assert!(root.join(".claude/agents/reviewer.md").exists());
    assert!(!root.join(".claude/agents/remote-helper.md").exists());
    assert!(!root.join(".claude/agents/fleet.md").exists());
}

const CLAUDE_SOURCE_WITH_EVERYTHING: &[(&str, &str)] = &[
    ("CLAUDE.md", "# Project\n\nUse pnpm.\n"),
    (
        ".claude/rules/ts.md",
        "---\npaths:\n  - \"**/*.ts\"\n---\nUse strict TypeScript.\n",
    ),
    (
        ".claude/skills/notes/SKILL.md",
        "---\nname: notes\ndescription: Draft release notes\ndisable-model-invocation: true\n---\nList merged PRs.\n",
    ),
    (
        ".claude/agents/reviewer.md",
        "---\nname: reviewer\ndescription: Reviews code\n---\nReview the diff.\n",
    ),
    (
        ".mcp.json",
        "{\"mcpServers\":{\"fs\":{\"type\":\"stdio\",\"command\":\"npx\",\"args\":[\"fs\"]}}}",
    ),
    (".conformerc.toml", "source = \"claude\"\n"),
];

fn claude_source_with_everything(tools: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, content) in CLAUDE_SOURCE_WITH_EVERYTHING {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    for tool in tools {
        fs::create_dir_all(dir.path().join(tool)).unwrap();
    }
    dir
}

#[test]
fn test_generated_agents_md_holds_only_instructions_and_rules() {
    // Codex, OpenCode, Kilo, Vibe, DeepSeek (and Cursor, Copilot, Zoo Code,
    // Kiro, Devin) load AGENTS.md as instructions: a skill body there is
    // always in the model's context, a manual one included, and Codex reads
    // only 32 KiB of it. Each tool gets skills, agents and MCP servers in
    // its own files.
    let dir = claude_source_with_everything(&[".codex", ".opencode"]);
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Use pnpm."), "{agents_md}");
    assert!(agents_md.contains("## Rule: ts"), "{agents_md}");
    for section in ["## Skill:", "## Agent:", "## MCP:", "List merged PRs"] {
        assert!(!agents_md.contains(section), "{section} in {agents_md}");
    }
    assert!(dir.path().join(".agents/skills/notes/SKILL.md").exists());
    assert!(dir.path().join(".opencode/agents/reviewer.md").exists());
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_migrated_agents_md_keeps_only_what_the_output_cannot_hold() {
    // DeepSeek holds skills (`.dsh/skills`) but neither agents nor project
    // MCP servers: those sections stay in AGENTS.md so a later switch still
    // has them.
    let dir = claude_source_with_everything(&[]);
    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "deepseek",
        ])
        .assert()
        .success();

    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Use pnpm."), "{agents_md}");
    assert!(agents_md.contains("## Agent: reviewer"), "{agents_md}");
    assert!(agents_md.contains("## MCP: fs"), "{agents_md}");
    assert!(!agents_md.contains("## Skill:"), "{agents_md}");
    assert!(dir.path().join(".dsh/skills/notes/SKILL.md").exists());
}

#[test]
fn test_migrate_to_codex_writes_codex_agents() {
    let dir = claude_source_with_everything(&[]);
    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "codex",
        ])
        .assert()
        .success();

    let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Use pnpm."), "{agents_md}");
    assert!(!agents_md.contains("## Agent:"), "{agents_md}");
    assert!(dir.path().join(".codex/agents/reviewer.toml").exists());
    assert!(dir.path().join(".agents/skills/notes/SKILL.md").exists());
    assert!(fs::read_to_string(dir.path().join(".codex/config.toml"))
        .unwrap()
        .contains("[mcp_servers.fs]"));
}

#[test]
fn test_migrate_to_codex_writes_the_agents_an_earlier_switch_left_in_agents_md() {
    // Codex, then Zed: Zed holds no agents, so the reviewer stayed in the
    // AGENTS.md the earlier switch left. Back to Codex, the agent must reach
    // `.codex/agents/` (or stay in AGENTS.md), never vanish from both.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".zed")).unwrap();
    fs::write(root.join(".rules"), "Use pnpm.\n").unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "Use pnpm.\n\n## Agent: reviewer\n<!-- description: Code review -->\nReview for bugs.\n",
    )
    .unwrap();

    migrate(root, "zed", "codex");

    let agents_md = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("Use pnpm."), "{agents_md}");
    let codex_agent = root.join(".codex/agents/reviewer.toml");
    assert!(
        codex_agent.exists() || agents_md.contains("## Agent: reviewer"),
        "reviewer lost: {agents_md}"
    );
    assert!(codex_agent.exists(), "{agents_md}");
    assert!(fs::read_to_string(&codex_agent)
        .unwrap()
        .contains("Review for bugs."));
    assert!(!agents_md.contains("## Agent:"), "{agents_md}");
}

/// Codex finds an agent by its `name` key anywhere under `.codex/agents/`,
/// while conforme only writes `.codex/agents/<sanitize_name(name)>.toml`.
/// Migrating to a tool without agents keeps the agent at that path only, so
/// a hand-written agent stored elsewhere must never be counted as
/// conforme's and deleted.
#[test]
fn test_migrate_from_codex_keeps_hand_written_agents_conforme_did_not_write() {
    let agent = |name: &str| {
        format!(
            "name = \"{name}\"\ndescription = \"Code review\"\ndeveloper_instructions = \"Review for bugs.\"\n"
        )
    };
    let cases = [
        ("code-reviewer.toml", "reviewer", "zed"),
        ("reviewer.toml", "Code Reviewer", "zed"),
        ("team/reviewer.toml", "reviewer", "zed"),
        ("code-reviewer.toml", "reviewer", "deepseek"),
    ];
    for (file, name, output) in cases {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(root.join("AGENTS.md"), "Use pnpm.\n").unwrap();
        match output {
            "zed" => fs::create_dir_all(root.join(".zed")).unwrap(),
            _ => fs::create_dir_all(root.join(".dsh")).unwrap(),
        }
        let agent_file = root.join(".codex/agents").join(file);
        fs::create_dir_all(agent_file.parent().unwrap()).unwrap();
        fs::write(&agent_file, agent(name)).unwrap();

        migrate(root, "codex", output);

        assert!(
            agent_file.exists(),
            "{file} (name = {name:?}) deleted migrating to {output}"
        );
        assert_eq!(fs::read_to_string(&agent_file).unwrap(), agent(name));
    }
}

/// Changing `source` by hand would rewrite every tool from a source that
/// holds less (Codex has no agents; the generated AGENTS.md has only
/// instructions and rules) and delete the old source's own agents: sync
/// refuses before touching anything and points to `migrate`.
#[test]
fn test_sync_refuses_a_source_changed_by_hand() {
    for new_source in ["source = \"codex\"\n", ""] {
        let dir = claude_source_with_everything(&[".codex"]);
        let root = dir.path();
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        let agents_md = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert!(
            agents_md.starts_with("<!-- Generated by conforme from claude"),
            "{agents_md}"
        );

        fs::write(root.join(".conformerc.toml"), new_source).unwrap();
        for command in ["sync", "check"] {
            conforme()
                .args(["-C", root.to_str().unwrap(), command])
                .assert()
                .failure()
                .stderr(predicate::str::contains("source = \"claude\""));
        }

        assert!(root.join(".claude/agents/reviewer.md").exists());
        assert!(root.join(".agents/skills/notes/SKILL.md").exists());
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            agents_md
        );
    }
}

#[test]
fn test_source_changed_after_migrate_is_accepted() {
    // `migrate` moves the AGENTS.md marker to the output, so setting the new
    // source afterwards is not taken for a switch by hand.
    let dir = claude_source_with_everything(&[".cursor"]);
    let root = dir.path();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    conforme()
        .args([
            "-C",
            root.to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "grok",
        ])
        .assert()
        .success();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(fs::read_to_string(root.join("AGENTS.md"))
        .unwrap()
        .starts_with("<!-- Generated by conforme from grok"));
}

#[test]
fn test_agent_leaving_the_source_leaves_opencode_json_too() {
    // conforme writes an agent both as `.opencode/agents/<name>.md` and as
    // `agent.<name>` in opencode.json; only the file was cleaned, so OpenCode
    // still loaded the agent. An entry the user extended (`permission`) or
    // wrote without a markdown file stays.
    let dir = claude_source_with_everything(&[".opencode"]);
    let root = dir.path();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    let json_path = root.join(".opencode/opencode.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    json["agent"]["mine"] =
        serde_json::json!({"description": "Mine", "mode": "subagent", "prompt": "Mine."});
    fs::write(&json_path, serde_json::to_string_pretty(&json).unwrap()).unwrap();

    fs::remove_file(root.join(".claude/agents/reviewer.md")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    assert!(json["agent"].get("reviewer").is_none(), "{json}");
    assert!(json["agent"].get("mine").is_some(), "{json}");
    assert!(!root.join(".opencode/agents/reviewer.md").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_sync_warns_when_codex_would_truncate_agents_md() {
    // Codex reads `project_doc_max_bytes` = 32768 bytes of instruction files
    // and truncates the rest (codex-rs/config/defaults.toml, core agents_md.rs).
    let big = format!("# Instructions\n{}\n", "Keep this rule. ".repeat(2200));
    let dir = create_project_with_tools(&big, &["codex"]);
    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains("32 KiB"));

    let small = create_project_with_tools("# Instructions\nShort.\n", &["codex"]);
    conforme()
        .args(["-C", small.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains("32 KiB").not());
}

/// Copilot CLI project files "can use either the `mcpServers` top-level object
/// … or the bare top-level format where each key is an MCP server name"
/// (https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers).
const BARE_COPILOT_MCP: &str = r#"{
  // hand-written, bare format
  "playwright": {"type": "local", "command": "npx", "args": ["@playwright/mcp@latest"], "deferTools": true}
}
"#;

#[test]
fn test_copilot_bare_mcp_json_is_read_as_a_source() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".github")).unwrap();
    fs::create_dir_all(dir.path().join(".claude")).unwrap();
    fs::write(
        dir.path().join(".github/copilot-instructions.md"),
        "Be helpful.\n",
    )
    .unwrap();
    fs::write(dir.path().join(".github/mcp.json"), BARE_COPILOT_MCP).unwrap();
    fs::write(
        dir.path().join(".conformerc.toml"),
        "source = \"copilot\"\n",
    )
    .unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let claude: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(
        claude["mcpServers"]["playwright"]["command"], "npx",
        "{claude}"
    );
}

#[test]
fn test_sync_moves_a_bare_copilot_mcp_json_under_mcp_servers() {
    // Once `mcpServers` is in the file, Copilot CLI 1.0.97 lists only its
    // servers: a bare entry left beside it is silently dropped.
    let agents_md = "# Instructions\nBe helpful.\n\n## MCP: fs\n<!-- command: npx -->\n<!-- args: -y, @mcp/fs -->\n\n## MCP: playwright\n<!-- command: npx -->\n<!-- args: @playwright/mcp@latest -->\n";
    let dir = create_project_with_tools(agents_md, &["copilot"]);
    fs::write(dir.path().join(".github/mcp.json"), BARE_COPILOT_MCP).unwrap();

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();

    let text = fs::read_to_string(dir.path().join(".github/mcp.json")).unwrap();
    let json = conforme::json_settings::parse_jsonc(&text).unwrap();
    let root = json.as_object().unwrap();
    assert_eq!(
        root.keys().collect::<Vec<_>>(),
        ["mcpServers"],
        "no bare entry is left beside mcpServers: {text}"
    );
    assert_eq!(json["mcpServers"]["fs"]["command"], "npx", "{text}");
    // Copilot CLI's own per-server key survives the move.
    assert_eq!(
        json["mcpServers"]["playwright"]["deferTools"], true,
        "{text}"
    );
    assert!(text.contains("// hand-written, bare format"), "{text}");

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_sync_warns_when_codex_does_not_trust_the_project() {
    // Codex "loads project `.codex/` layers only when you trust the project"
    // (https://learn.chatgpt.com/docs/config-file/config-basic): an untrusted
    // project's MCP servers and agents are dropped without a word.
    let codex_home = TempDir::new().unwrap();
    let dir = create_project_with_tools(MCP_AGENTS_MD, &["codex"]);
    let sync = || {
        let mut cmd = conforme();
        cmd.env("CODEX_HOME", codex_home.path())
            .args(["-C", dir.path().to_str().unwrap(), "sync"]);
        cmd
    };
    sync()
        .assert()
        .success()
        .stderr(predicate::str::contains("only in a trusted project"));

    // Codex writes the plain path, without Windows' `\\?\` verbatim prefix.
    let root = dir.path().canonicalize().unwrap().display().to_string();
    let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
    fs::write(
        codex_home.path().join("config.toml"),
        format!(
            "[projects.{}]\ntrust_level = \"trusted\"\n",
            toml::Value::String(root.to_string())
        ),
    )
    .unwrap();
    sync()
        .assert()
        .success()
        .stderr(predicate::str::contains("trusted project").not());

    // Nothing gated (no MCP server, no agent): nothing to say.
    let plain = create_project_with_tools("# Instructions\nShort.\n", &["codex"]);
    conforme()
        .env("CODEX_HOME", TempDir::new().unwrap().path())
        .args(["-C", plain.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains("trusted project").not());
}

#[test]
fn test_long_skill_description_warning_names_the_tools_that_skip_it() {
    // Zoo Code and Mistral Vibe skip a skill whose description is over 1024
    // characters (Zoo SkillsManager.ts: "must be 1-1024 characters", Vibe
    // skills/models.py `max_length=1024`); Codex 0.162.0 checks
    // only the name length (codex-rs/skills/src/parser.rs).
    let agents_md = format!(
        "# Instructions\nGlobal.\n\n## Skill: deploy\n<!-- description: {} -->\nRun deploy.\n",
        "d".repeat(1025)
    );
    let dir = create_project_with_tools(&agents_md, &["zoocode", "codex"]);

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "Zoo Code and Mistral Vibe skip it",
        ))
        .stderr(predicate::str::contains("Codex").not());
}

#[test]
fn test_migrate_keeps_an_agent_the_output_skips_as_a_built_in() {
    // Codex writes no agent named like one of its built-ins (`worker`): the
    // agent must survive the migration, in the source file or in AGENTS.md.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    let agent = root.join(".claude/agents/worker.md");
    fs::create_dir_all(agent.parent().unwrap()).unwrap();
    fs::write(
        &agent,
        "---\nname: worker\ndescription: Does the work\n---\nDo it.\n",
    )
    .unwrap();

    migrate(root, "claude", "codex");

    let in_agents_md = fs::read_to_string(root.join("AGENTS.md"))
        .map(|text| text.contains("## Agent: worker"))
        .unwrap_or(false);
    assert!(
        agent.exists() || in_agents_md,
        "the worker agent was lost by the migration"
    );
    assert!(!root.join(".codex/agents/worker.toml").exists());
}

/// An Antigravity project whose instructions are in GEMINI.md (no AGENTS.md),
/// with a rule file and Codex detected.
fn create_antigravity_gemini_md_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Be nice from gemini.\n").unwrap();
    fs::create_dir_all(dir.path().join(".agents/rules")).unwrap();
    fs::write(
        dir.path().join(".agents/rules/db.md"),
        "---\ntrigger: model_decision\ndescription: Database work\n---\n\nDB rule.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join(".codex")).unwrap();
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(
        dir.path().join(".conformerc.toml"),
        "source = \"antigravity\"\n",
    )
    .unwrap();
    dir
}

#[test]
fn test_add_refuses_agents_md_that_would_shadow_the_source_fallback_file() {
    // Antigravity reads GEMINI.md only while AGENTS.md is missing: an
    // AGENTS.md created by `add` would shadow it, and the next sync would
    // rewrite GEMINI.md from AGENTS.md.
    let dir = create_antigravity_gemini_md_project();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "rule",
            "style",
            "--content",
            "Use tabs.",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("GEMINI.md"));
    assert!(!dir.path().join("AGENTS.md").exists());

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(dir.path().join("GEMINI.md")).unwrap(),
        "Be nice from gemini.\n"
    );
}

#[test]
fn test_sync_and_check_warn_agents_md_readers_when_the_source_reads_a_fallback_file() {
    // Codex reads only AGENTS.md, which the project does not have: sync and
    // check say so rather than calling Codex in sync, and never write it.
    let dir = create_antigravity_gemini_md_project();
    let warning = "Codex CLI reads only AGENTS.md, which this project does not have: \
                   Antigravity CLI reads GEMINI.md";

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains(warning));
    assert!(!dir.path().join("AGENTS.md").exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("GEMINI.md")).unwrap(),
        "Be nice from gemini.\n"
    );

    conforme()
        .args(["-C", dir.path().to_str().unwrap(), "check"])
        .assert()
        .stderr(predicate::str::contains(warning));
    assert!(!dir.path().join("AGENTS.md").exists());
}

#[test]
fn test_add_works_for_gemini_source_listing_gemini_md_and_agents_md() {
    // Gemini CLI loads every file `context.fileName` names, so an AGENTS.md
    // created by `add` sits beside GEMINI.md instead of shadowing it.
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".gemini")).unwrap();
    fs::write(
        dir.path().join(".gemini/settings.json"),
        r#"{"context":{"fileName":["GEMINI.md","AGENTS.md"]}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("GEMINI.md"), "Be nice from gemini.\n").unwrap();
    fs::write(dir.path().join(".conformerc.toml"), "source = \"gemini\"\n").unwrap();

    conforme()
        .args([
            "-C",
            dir.path().to_str().unwrap(),
            "add",
            "rule",
            "ts",
            "--content",
            "Use strict mode.",
        ])
        .assert()
        .success();
    assert!(fs::read_to_string(dir.path().join("AGENTS.md"))
        .unwrap()
        .contains("## Rule: ts"));
    assert_eq!(
        fs::read_to_string(dir.path().join("GEMINI.md")).unwrap(),
        "Be nice from gemini.\n"
    );
}

// ===== Audit pass 3: destructive operations =====

#[test]
fn test_init_never_deletes_target_files() {
    // `init` imports CLAUDE.md into AGENTS.md, then syncs: the Cursor rules
    // absent from the new source were deleted on that first sync.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be careful.\n").unwrap();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    for name in ["a", "b", "c"] {
        fs::write(
            root.join(format!(".cursor/rules/{name}.mdc")),
            format!("---\nalwaysApply: true\n---\n\nRule {name}.\n"),
        )
        .unwrap();
    }
    run(root, &["init"])
        .success()
        .stdout(predicate::str::contains("a.mdc"));
    for name in ["a", "b", "c"] {
        assert!(root.join(format!(".cursor/rules/{name}.mdc")).exists());
    }

    // `init --force` does not clean either.
    run(root, &["init", "--force"]).success();
    assert!(root.join(".cursor/rules/a.mdc").exists());
}

#[test]
fn test_bundled_files_of_a_hand_written_skill_folder_survive_sync() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be careful.\n").unwrap();
    let skill = root.join(".claude/skills/deploy");
    fs::create_dir_all(skill.join("scripts")).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\n\nRun scripts/run.sh.\n",
    )
    .unwrap();
    fs::write(skill.join("scripts/run.sh"), "echo deploy\n").unwrap();
    run(root, &["init"]).success();
    run(root, &["sync"]).success();
    assert!(skill.join("scripts/run.sh").exists());
}

#[test]
fn test_sync_refuses_to_replace_a_hand_written_agents_md() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/a.mdc"),
        "---\nalwaysApply: true\n---\n\nRule a.\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();
    fs::write(root.join("AGENTS.md"), "Hand written precious.\n").unwrap();
    run(root, &["sync"])
        .failure()
        .stderr(predicate::str::contains("generate_agents_md = false"));
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "Hand written precious.\n"
    );
}

#[test]
fn test_gitignore_with_a_broken_block_is_left_untouched() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "# Rules\n").unwrap();
    let broken = "*.log\n# ── conforme: generated tool configs ──\n.cursor/rules/*.mdc\nmy-secret.env\nbuild/\n";
    fs::write(root.join(".gitignore"), broken).unwrap();
    run(root, &["gitignore", "install"]).failure();
    assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), broken);
    run(root, &["gitignore", "uninstall"]).failure();
    assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), broken);
}

#[test]
fn test_gitignore_uninstall_removes_the_file_it_created() {
    // conforme never leaves a blank file: a `.gitignore` that held only the
    // conforme block goes with it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "# Rules\n").unwrap();
    run(root, &["gitignore", "install"])
        .success()
        .stdout(predicate::str::contains(".gitignore created."));
    run(root, &["gitignore", "uninstall"])
        .success()
        .stdout(predicate::str::contains(
            "Removed .gitignore (it held only conforme's block).",
        ));
    assert!(!root.join(".gitignore").exists());
}

#[test]
fn test_gitignore_uninstall_keeps_the_user_lines() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("AGENTS.md"), "# Rules\n").unwrap();
    fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
    run(root, &["gitignore", "install"])
        .success()
        .stdout(predicate::str::contains(".gitignore updated."));
    run(root, &["gitignore", "uninstall"])
        .success()
        .stdout(predicate::str::contains(
            "Removed conforme block from .gitignore.",
        ));
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).unwrap(),
        "target/\n*.log\n"
    );
}

#[cfg(unix)]
#[test]
fn test_symlink_loop_in_rules_dir_does_not_hang_or_crash() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/a.mdc"),
        "---\nalwaysApply: true\n---\n\nRule a.\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(root.join(".cursor/rules"), root.join(".cursor/rules/loop"))
        .unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    run(root, &["sync", "--from", "grok"]).success();
    assert!(fs::read_to_string(root.join("CLAUDE.md"))
        .unwrap()
        .contains("Rule a."));
}

#[cfg(unix)]
#[test]
fn test_symlink_migrate_never_deletes_outside_the_project() {
    let outside = TempDir::new().unwrap();
    fs::write(
        outside.path().join("shared.mdc"),
        "---\nalwaysApply: true\n---\n\nShared.\n",
    )
    .unwrap();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/a.mdc"),
        "---\nalwaysApply: true\n---\n\nRule a.\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join(".cursor/rules/ext")).unwrap();
    run(root, &["migrate", "--source", "grok", "--output", "claude"]).success();
    assert!(outside.path().join("shared.mdc").exists());
}

/// A git command isolated from the user's and the system's configuration.
fn git(root: &std::path::Path, args: &[&str]) {
    let empty = root.join(".git-test-config");
    if !empty.exists() {
        fs::write(&empty, "").unwrap();
    }
    let status = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", &empty)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn test_hook_install_in_a_worktree() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("AGENTS.md"), "# test\n").unwrap();
    git(&repo, &["add", "AGENTS.md"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    git(&repo, &["worktree", "add", "-q", "../wt"]);
    let wt = dir.path().join("wt");
    run(&wt, &["hook", "install"]).success();
    let hook = fs::read_to_string(repo.join(".git/hooks/pre-commit")).unwrap();
    assert!(hook.contains("conforme check"), "{hook}");
}

#[test]
fn test_hook_install_follows_core_hooks_path() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    git(root, &["config", "core.hooksPath", ".husky"]);
    run(root, &["hook", "install"]).success();
    assert!(root.join(".husky/pre-commit").exists());
    assert!(!root.join(".git/hooks/pre-commit").exists());
}

#[test]
fn test_hook_install_from_a_subdirectory_checks_that_directory() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    fs::create_dir_all(root.join("app")).unwrap();
    run(&root.join("app"), &["hook", "install"]).success();
    let hook = fs::read_to_string(root.join(".git/hooks/pre-commit")).unwrap();
    assert!(hook.contains("conforme check -C 'app'"), "{hook}");
}

#[test]
fn test_hook_runs_before_an_existing_exit() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    let hook_path = root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook_path.parent().unwrap()).unwrap();
    let original = "#!/bin/sh\nnpm test\nexit 0\n";
    fs::write(&hook_path, original).unwrap();
    run(root, &["hook", "install"]).success();
    let hook = fs::read_to_string(&hook_path).unwrap();
    let check = hook.find("conforme check").unwrap();
    assert!(check < hook.find("exit 0").unwrap(), "{hook}");
    assert!(hook.starts_with("#!/bin/sh\n"), "{hook}");

    run(root, &["hook", "uninstall"]).success();
    assert_eq!(fs::read_to_string(&hook_path).unwrap(), original);
}

#[test]
fn test_hook_uninstall_cleans_a_legacy_block() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    let hook_path = root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook_path.parent().unwrap()).unwrap();
    fs::write(
        &hook_path,
        "#!/bin/sh\nnpm test\n\n#!/bin/sh\n# conforme pre-commit hook\n# Automatically installed by conforme — do not edit this block.\n# See: https://github.com/maxgfr/conforme\n\nconforme check\n",
    )
    .unwrap();
    run(root, &["hook", "uninstall"]).success();
    assert_eq!(
        fs::read_to_string(&hook_path).unwrap(),
        "#!/bin/sh\nnpm test\n"
    );
}

#[test]
fn test_hook_refuses_a_non_shell_hook() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    let hook_path = root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook_path.parent().unwrap()).unwrap();
    let original = "#!/usr/bin/env node\nconsole.log('hi')\n";
    fs::write(&hook_path, original).unwrap();
    run(root, &["hook", "install"])
        .failure()
        .stderr(predicate::str::contains("node"));
    assert_eq!(fs::read_to_string(&hook_path).unwrap(), original);
}

// ===== Audit pass 3: reading what users write =====

#[test]
fn test_frontmatter_cursor_unquoted_glob_is_read() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/ts.mdc"),
        "---\ndescription: Use when: editing TS\nglobs: **/*.ts\nalwaysApply: false\n---\n\nStrict TS.\n",
    )
    .unwrap();
    fs::write(root.join(".cursor/rules/short.mdc"), "Rx\n").unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    run(root, &["sync", "--from", "grok"]).success();
    let ts = fs::read_to_string(root.join(".claude/rules/ts.md")).unwrap();
    assert!(ts.contains("**/*.ts"), "{ts}");
    assert!(ts.contains("Strict TS."), "{ts}");
    let claude = fs::read_to_string(root.join(".claude/rules/short.md"))
        .or_else(|_| fs::read_to_string(root.join("CLAUDE.md")))
        .unwrap();
    assert!(claude.contains("Rx"), "{claude}");
}

#[test]
fn test_frontmatter_read_error_names_the_file() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/bad.mdc"),
        "---\nalwaysApply: true\n[[[ not yaml\n---\nx\n",
    )
    .unwrap();
    run(root, &["sync", "--from", "grok"])
        .failure()
        .stderr(predicate::str::contains("bad.mdc"));
}

#[test]
fn test_bom_and_crlf_in_a_source_do_not_leak() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("CLAUDE.md"),
        "\u{feff}# Project\r\n\r\nBe careful.\r\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    run(root, &["sync"]).success();
    for file in [".cursor/rules/general.mdc", "AGENTS.md"] {
        let text = fs::read_to_string(root.join(file)).unwrap();
        assert!(
            !text.contains('\u{feff}') && !text.contains('\r'),
            "{file}: {text:?}"
        );
        assert_eq!(text.matches("# Project").count(), 1, "{file}: {text}");
    }
    // The marker is still seen behind a BOM.
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    fs::write(root.join("AGENTS.md"), format!("\u{feff}{agents}")).unwrap();
    run(root, &["sync"]).success();
}

#[test]
fn test_crlf_only_difference_is_in_sync() {
    let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok"]);
    let root = dir.path();
    run(root, &["sync"]).success();
    let path = root.join(".cursor/rules/general.mdc");
    let crlf = fs::read_to_string(&path).unwrap().replace('\n', "\r\n");
    fs::write(&path, &crlf).unwrap();
    run(root, &["check"]).success();
    run(root, &["sync"])
        .success()
        .stdout(predicate::str::contains("All configs already in sync."));
    assert_eq!(fs::read_to_string(&path).unwrap(), crlf);
}

// ===== Audit pass 3: every command agrees =====

#[test]
fn test_conformerc_errors_stop_every_command() {
    for (text, needle) in [
        ("exlude = [\"zed\"]\n", "exlude"),
        ("only = [\"cursr\"]\n", "cursr"),
        ("source = \n", ".conformerc.toml"),
    ] {
        let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok", "zed"]);
        let root = dir.path();
        fs::write(root.join(".conformerc.toml"), text).unwrap();
        for args in [
            &["sync"][..],
            &["check"],
            &["diff"],
            &["status"],
            &["watch"],
            &["gitignore", "install"],
        ] {
            run(root, args)
                .failure()
                .stderr(predicate::str::contains(needle));
        }
        assert!(!root.join(".cursor/rules/general.mdc").exists());
        assert!(!root.join(".gitignore").exists());
    }
}

#[test]
fn test_conformerc_gitignore_counts_selected_tools_and_is_idempotent() {
    let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok", "zed"]);
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "only = [\"grok\"]\n").unwrap();
    run(root, &["gitignore", "install"])
        .success()
        .stdout(predicate::str::contains("1 generated tool config(s)"));
    run(root, &["gitignore", "install"])
        .success()
        .stdout(predicate::str::contains("already up to date"));
}

#[test]
fn test_dry_run_lists_orphans_and_agents_md() {
    let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok"]);
    let root = dir.path();
    run(root, &["sync"]).success();
    fs::write(
        root.join(".cursor/rules/gone.mdc"),
        "---\nalwaysApply: true\n---\n\nGone.\n",
    )
    .unwrap();
    run(root, &["sync", "-n"])
        .success()
        .stdout(predicate::str::contains("gone.mdc"));
    assert!(root.join(".cursor/rules/gone.mdc").exists());

    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be careful.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    run(root, &["sync", "-n"])
        .success()
        .stdout(predicate::str::contains("AGENTS.md"));
    assert!(!root.join("AGENTS.md").exists());
}

#[test]
fn test_diff_validates_and_refuses_a_switched_source() {
    let dir = create_project_with_tools("# Rules\n\n## Rule: a\nA.\n\n## Rule: a\nB.\n", &["grok"]);
    run(dir.path(), &["diff"])
        .failure()
        .stderr(predicate::str::contains("Validation failed"));

    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be careful.\n").unwrap();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    run(root, &["sync"]).success();
    run(root, &["diff", "--from", "grok"])
        .failure()
        .stderr(predicate::str::contains("generated from"));
}

#[test]
fn test_status_reports_read_errors_and_empty_sources() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/bad.mdc"),
        "---\nalwaysApply: true\n[[[ not yaml\n---\nx\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();
    run(root, &["status"])
        .success()
        .stdout(predicate::str::contains("bad.mdc"))
        .stdout(predicate::str::contains("No source").not());

    fs::remove_file(root.join(".cursor/rules/bad.mdc")).unwrap();
    run(root, &["status"])
        .success()
        .stdout(predicate::str::contains("Out of sync").not())
        .stdout(predicate::str::contains("nothing to sync"));
}

#[test]
fn test_sync_continues_past_an_unparsable_settings_file() {
    let agents_md = "# Rules\n\nBe careful.\n\n## MCP: on\n<!-- command: y -->\n";
    let dir = create_project_with_tools(agents_md, &["grok", "kiro"]);
    let root = dir.path();
    fs::write(root.join(".cursor/mcp.json"), "{ broken").unwrap();
    run(root, &["sync"])
        .failure()
        .stderr(predicate::str::contains("mcp.json"));
    assert!(root.join(".kiro/settings/mcp.json").exists());
    assert_eq!(
        fs::read_to_string(root.join(".cursor/mcp.json")).unwrap(),
        "{ broken"
    );
}

#[cfg(unix)]
#[test]
fn test_sync_fails_when_an_orphan_cannot_be_removed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok"]);
    let root = dir.path();
    run(root, &["sync"]).success();
    let rules = root.join(".cursor/rules");
    fs::write(
        rules.join("gone.mdc"),
        "---\nalwaysApply: true\n---\n\nGone.\n",
    )
    .unwrap();
    fs::set_permissions(&rules, fs::Permissions::from_mode(0o555)).unwrap();
    let result = run(root, &["sync"]);
    fs::set_permissions(&rules, fs::Permissions::from_mode(0o755)).unwrap();
    result
        .failure()
        .stderr(predicate::str::contains("gone.mdc"));
}

#[test]
fn test_migrate_finishes_the_switch() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules/backend")).unwrap();
    fs::write(
        root.join(".cursor/rules/backend/rpc.mdc"),
        "---\nalwaysApply: true\n---\n\nRPC.\n",
    )
    .unwrap();
    fs::write(
        root.join(".cursor/mcp.json"),
        r#"{"mcpServers":{"fs":{"command":"npx"}}}"#,
    )
    .unwrap();
    fs::write(
        root.join(".conformerc.toml"),
        "# my config\nsource = \"grok\" # the tool we use\nclean = true\n",
    )
    .unwrap();
    run(root, &["migrate", "--source", "grok", "--output", "claude"])
        .success()
        .stdout(predicate::str::contains("exclude"));
    assert!(!root.join(".cursor/rules").exists());
    let rc = fs::read_to_string(root.join(".conformerc.toml")).unwrap();
    assert!(rc.contains("# my config"), "{rc}");
    assert!(rc.contains("source = \"claude\""), "{rc}");
    assert!(rc.contains("clean = true"), "{rc}");
}

#[test]
fn test_add_validates_before_writing() {
    let dir = create_project("# Rules\n\nBe careful.\n");
    let root = dir.path();
    run(root, &["add", "rule", "TS Rule", "--content", "A."]).success();
    let before = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    for name in ["TS Rule", "ts-rule"] {
        run(root, &["add", "rule", name, "--content", "B."]).failure();
        assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), before);
    }
    run(root, &["add", "rule", "globby", "--activation", "glob"]).failure();
    run(root, &["add", "rule", "globby", "--activation", "glob "]).failure();
    assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), before);
    run(
        root,
        &[
            "add",
            "mcp",
            "both",
            "--command",
            "x",
            "--url",
            "https://e.com",
        ],
    )
    .failure();
    run(root, &["add", "mcp", "neither"]).failure();
    assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), before);
    run(root, &["sync"]).success();
}

#[test]
fn test_dir_that_does_not_exist_fails_clearly() {
    conforme()
        .args(["-C", "/nonexistent/conforme-project", "status"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("/nonexistent/conforme-project"));
}

#[cfg(unix)]
#[test]
fn test_dir_status_into_a_closed_pipe_does_not_panic() {
    let dir = create_project_with_tools("# Rules\n\nBe careful.\n", &["grok", "claude", "kiro"]);
    let bin = assert_cmd::cargo::cargo_bin("conforme");
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "'{}' -C '{}' status | head -c 1 >/dev/null",
            bin.display(),
            dir.path().display()
        ))
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
}

#[test]
fn test_migrate_leaves_no_empty_directory_behind() {
    // A source directory already empty before the migration (a rules
    // directory an earlier sync emptied) kept `.claude/` in place, so Claude
    // Code stayed detected and the next sync wrote its files back.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".claude/skills/deploy/scripts")).unwrap();
    fs::create_dir_all(root.join(".claude/skills/review")).unwrap();
    fs::create_dir_all(root.join(".claude/agents")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Use pnpm.\n").unwrap();
    fs::write(
        root.join(".claude/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\n\nRun scripts/run.sh.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/skills/deploy/scripts/run.sh"),
        "echo hi\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/skills/review/SKILL.md"),
        "---\nname: review\ndescription: Review\n---\n\nReview.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews\n---\n\nReview.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    run(root, &["migrate", "--source", "claude", "--output", "grok"]).success();
    assert!(!root.join(".claude").exists());
    run(root, &["sync", "--from", "grok"]).success();
    assert!(!root.join(".claude").exists());
}

#[test]
fn test_sync_warns_about_mcp_servers_claude_code_will_not_use_as_written() {
    // "Claude Code skips it at load time" for a reserved name, and reads a
    // credential variable "as empty" in a remote server's url and headers
    // (https://code.claude.com/docs/en/mcp).
    let dir = create_project_with_tools(
        "# Instructions\nHi.\n\n\
         ## MCP: workspace\n<!-- url: https://example.com/a -->\n\n\
         ## MCP: registry\n<!-- url: https://example.com/b -->\n\
         <!-- headers: Authorization=Bearer ${NPM_TOKEN} -->\n\n\
         ## MCP: fallback\n<!-- url: https://example.com/c -->\n\
         <!-- headers: Authorization=Bearer ${ANTHROPIC_API_KEY:-none} -->\n\n\
         ## MCP: own-token\n<!-- url: https://example.com/d -->\n\
         <!-- headers: Authorization=Bearer ${MY_TOKEN} -->\n\n\
         ## MCP: local\n<!-- command: npx -->\n<!-- env: NPM_TOKEN=${NPM_TOKEN} -->\n",
        &["claude"],
    );
    run(dir.path(), &["sync"])
        .success()
        .stderr(predicate::str::contains(
            "MCP server workspace: Claude Code reserves that name",
        ))
        .stderr(predicate::str::contains(
            "MCP server registry: Claude Code reads ${NPM_TOKEN} as empty",
        ))
        .stderr(predicate::str::contains(
            "MCP server fallback: Claude Code reads ${ANTHROPIC_API_KEY} as empty",
        ))
        .stderr(predicate::str::contains("MCP server own-token").not())
        .stderr(predicate::str::contains("MCP server local").not());
    // The servers are still written: the warning only names the loss.
    let mcp = fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    assert!(mcp.contains("\"workspace\""), "{mcp}");
    assert!(mcp.contains("Bearer ${NPM_TOKEN}"), "{mcp}");
}

#[test]
fn test_sync_warns_about_an_agent_named_like_a_copilot_built_in() {
    // Copilot CLI 1.0.107: "delegating to that name always runs the built-in
    // agent" (https://github.com/github/copilot-cli/blob/main/changelog.md).
    let dir = create_project_with_tools(
        "# Instructions\nHi.\n\n\
         ## Agent: explore\n<!-- description: Explore the code -->\nLook around.\n\n\
         ## Agent: my-reviewer\n<!-- description: Review -->\nReview it.\n",
        &["copilot"],
    );
    run(dir.path(), &["sync"])
        .success()
        .stderr(predicate::str::contains(
            "agent explore: Copilot CLI always runs its built-in agent of that name",
        ))
        .stderr(predicate::str::contains("agent my-reviewer").not());
    assert!(dir.path().join(".github/agents/explore.agent.md").is_file());
}

#[test]
fn test_migrate_keeps_nested_files_the_source_does_not_read() {
    // Kiro loads only the top level of `.kiro/steering/`, does not load an
    // agent file kept in a skill folder, and a skills folder without a
    // SKILL.md is not a skill: migrate never read them, so it must not delete
    // them. An agent in a sub-directory is loaded, so it moves.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kiro/steering/archive")).unwrap();
    fs::write(
        root.join(".kiro/steering/general.md"),
        "---\ninclusion: always\n---\n\nBe helpful.\n",
    )
    .unwrap();
    let nested_rule = root.join(".kiro/steering/archive/old.md");
    fs::write(&nested_rule, "Old steering notes, never loaded.\n").unwrap();
    fs::create_dir_all(root.join(".kiro/agents/drafts")).unwrap();
    let nested_agent = root.join(".kiro/agents/drafts/wip.md");
    fs::write(&nested_agent, "---\nname: wip\n---\n\nDraft.\n").unwrap();
    fs::create_dir_all(root.join(".kiro/agents/kit")).unwrap();
    fs::write(root.join(".kiro/agents/kit/SKILL.md"), "Not an agent.\n").unwrap();
    let in_skill = root.join(".kiro/agents/kit/helper.md");
    fs::write(&in_skill, "Part of the skill.\n").unwrap();
    fs::create_dir_all(root.join(".kiro/skills/notes")).unwrap();
    let skill_notes = root.join(".kiro/skills/notes/README.md");
    fs::write(&skill_notes, "Not a skill.\n").unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();

    migrate(root, "kiro", "grok");

    assert!(!root.join(".kiro/steering/general.md").exists());
    assert_eq!(
        fs::read_to_string(&nested_rule).unwrap(),
        "Old steering notes, never loaded.\n"
    );
    assert!(!nested_agent.exists());
    let moved = fs::read_to_string(root.join(".cursor/agents/wip.md")).unwrap();
    assert!(moved.contains("Draft."), "{moved}");
    assert_eq!(
        fs::read_to_string(&in_skill).unwrap(),
        "Part of the skill.\n"
    );
    assert!(root.join(".kiro/agents/kit/SKILL.md").is_file());
    assert!(!root.join(".cursor/agents/helper.md").exists());
    assert_eq!(fs::read_to_string(&skill_notes).unwrap(), "Not a skill.\n");
}

#[cfg(unix)]
#[test]
fn test_sync_leaves_source_skills_behind_a_symlinked_target_dir_alone() {
    // `.cursor/skills` linked to `.claude/skills` is the source's own skills
    // root under another name: Cursor must not rewrite the source's SKILL.md
    // through it (Cursor drops `allowed-tools`).
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    fs::create_dir_all(root.join(".claude/skills/deploy")).unwrap();
    let skill = root.join(".claude/skills/deploy/SKILL.md");
    let original = "---\nname: deploy\ndescription: Deploy the app\nallowed-tools: Bash\n---\n\nRun the deploy.\n";
    fs::write(&skill, original).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    std::os::unix::fs::symlink("../.claude/skills", root.join(".cursor/skills")).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert_eq!(fs::read_to_string(&skill).unwrap(), original);
    assert!(!root.join(".claude/skills/deploy/.conforme").exists());
    assert!(root.join(".cursor/rules/general.mdc").exists());
}

#[cfg(unix)]
#[test]
fn test_sync_never_writes_the_source_through_a_linked_instructions_file() {
    // `CLAUDE.md -> AGENTS.md` is a common setup: with AGENTS.md as the
    // source, writing Claude Code's CLAUDE.md through the link would replace
    // the source by its instructions alone, losing its rules and skills.
    let source = "# Instructions\nBe helpful.\n\n## Rule: TS\n<!-- activation: glob **/*.ts -->\nUse TS.\n\n## Skill: deploy\n<!-- description: Deploy -->\nRun deploy.\n";
    let dir = create_project_with_tools(source, &["claude", "gemini", "zed"]);
    let root = dir.path();
    fs::remove_file(root.join(".rules")).unwrap();
    for link in ["CLAUDE.md", "GEMINI.md", ".rules"] {
        std::os::unix::fs::symlink("AGENTS.md", root.join(link)).unwrap();
    }

    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), source);
    }
    for link in ["CLAUDE.md", "GEMINI.md", ".rules"] {
        assert!(fs::symlink_metadata(root.join(link))
            .unwrap()
            .file_type()
            .is_symlink());
    }
    // The rest of the tool is still synced, and the project is in sync.
    assert!(root.join(".claude/rules/ts.md").exists());
    assert!(root.join(".claude/skills/deploy/SKILL.md").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    // Removing the tool leaves the link, which is the user's.
    conforme()
        .args(["-C", root.to_str().unwrap(), "remove", "claude"])
        .assert()
        .success();
    assert!(!root.join(".claude/rules/ts.md").exists());
    assert_eq!(fs::read_to_string(root.join("CLAUDE.md")).unwrap(), source);
}

#[cfg(unix)]
#[test]
fn test_sync_does_not_generate_agents_md_over_a_link_to_the_source() {
    // `AGENTS.md -> CLAUDE.md` with Claude Code as the source: the generated
    // AGENTS.md would be written into CLAUDE.md, and grow on every sync.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    let rule = "---\npaths:\n  - \"**/*.ts\"\n---\nUse TS.\n";
    fs::write(root.join(".claude/rules/ts.md"), rule).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", root.join("AGENTS.md")).unwrap();

    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
            "Be helpful.\n"
        );
    }
    assert!(root.join(".cursor/rules/ts.mdc").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    conforme()
        .args(["-C", root.to_str().unwrap(), "status"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Source's own file"));
}

#[cfg(unix)]
#[test]
fn test_sync_leaves_a_target_directory_linked_to_the_sources_alone() {
    // `.kiro/steering -> ../.claude/rules`: Kiro's files would overwrite the
    // Claude Code rules of the same name with Kiro's frontmatter.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    let rule = "---\npaths:\n  - \"**/*.ts\"\n---\nUse TS.\n";
    fs::write(root.join(".claude/rules/ts.md"), rule).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join(".kiro/steering")).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert_eq!(
        fs::read_to_string(root.join(".claude/rules/ts.md")).unwrap(),
        rule
    );
    assert!(!root.join(".claude/rules/general.md").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn test_migrate_replaces_an_output_link_to_a_source_file_with_the_file() {
    // `AGENTS.md -> CLAUDE.md`, Claude Code to Codex: AGENTS.md written
    // through the link lands in CLAUDE.md, which migrate then deletes —
    // leaving a dangling link and nothing of the instructions or rules.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".claude/rules/ts.md"), "Use TS.\n").unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", root.join("AGENTS.md")).unwrap();

    migrate(root, "claude", "codex");

    let agents = root.join("AGENTS.md");
    assert!(fs::symlink_metadata(&agents).unwrap().file_type().is_file());
    let text = fs::read_to_string(&agents).unwrap();
    assert!(text.contains("Be helpful."), "{text}");
    assert!(text.contains("## Rule: ts"), "{text}");
    assert!(text.contains("Use TS."), "{text}");
    assert!(!root.join("CLAUDE.md").exists());
}

#[cfg(unix)]
#[test]
fn test_migrate_does_not_write_through_a_link_to_the_sources_agents_md() {
    // `CLAUDE.md -> AGENTS.md`, Codex to Claude Code: CLAUDE.md written
    // through the link would strip the rules from the AGENTS.md Codex keeps
    // reading, and the next sync would delete the migrated rule.
    let source =
        "# Instructions\nBe helpful.\n\n## Rule: TS\n<!-- activation: glob **/*.ts -->\nUse TS.\n";
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("AGENTS.md"), source).unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();

    migrate(root, "codex", "claude");

    assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), source);
    let claude = root.join("CLAUDE.md");
    assert!(fs::symlink_metadata(&claude).unwrap().file_type().is_file());
    assert_eq!(
        fs::read_to_string(&claude).unwrap(),
        "# Instructions\nBe helpful.\n"
    );
    assert!(root.join(".claude/rules/ts.md").exists());
}

#[test]
fn test_migrate_moves_nested_skills_only_from_tools_that_read_them() {
    // Kiro loads `.kiro/skills/<name>/SKILL.md` only: a skill one level
    // deeper was never read, so it stays. Cursor scans its skills root
    // recursively: there the nested skill is migrated, then removed.
    let skill = "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n";
    let nested = "---\nname: nested\ndescription: Nested\n---\n\nNested skill.\n";
    for (source, source_dir, output, nested_is_read) in [
        ("kiro", ".kiro", "claude", false),
        ("grok", ".cursor", "claude", true),
    ] {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let skills = root.join(source_dir).join("skills");
        fs::create_dir_all(skills.join("deploy/scripts")).unwrap();
        fs::write(skills.join("deploy/SKILL.md"), skill).unwrap();
        fs::write(skills.join("deploy/scripts/run.sh"), "echo run\n").unwrap();
        fs::create_dir_all(skills.join("group/nested")).unwrap();
        fs::write(skills.join("group/nested/SKILL.md"), nested).unwrap();
        fs::create_dir_all(root.join(".claude")).unwrap();

        migrate(root, source, output);

        // The top-level skill moved with its bundled file.
        assert!(root.join(".claude/skills/deploy/SKILL.md").exists());
        assert_eq!(
            fs::read_to_string(root.join(".claude/skills/deploy/scripts/run.sh")).unwrap(),
            "echo run\n"
        );
        assert!(!skills.join("deploy").exists(), "{source}");
        assert_eq!(
            root.join(".claude/skills/nested/SKILL.md").exists(),
            nested_is_read,
            "{source}"
        );
        assert_eq!(
            skills.join("group/nested/SKILL.md").exists(),
            !nested_is_read,
            "{source}"
        );
    }
}

#[test]
fn test_hook_install_refuses_a_hooks_directory_shared_with_other_repositories() {
    // `core.hooksPath` outside the repository (set globally, as a rule) is
    // the pre-commit hook of every repository using it: `conforme check`
    // there would fail commits wherever there is no conforme config.
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("repo");
    let shared = dir.path().join("shared-hooks");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&shared).unwrap();
    git(&root, &["init", "-q"]);
    git(
        &root,
        &["config", "core.hooksPath", shared.to_str().unwrap()],
    );

    run(&root, &["hook", "install"])
        .failure()
        .stderr(predicate::str::contains("core.hooksPath"))
        .stderr(predicate::str::contains("nothing was changed"));
    assert!(!shared.join("pre-commit").exists());
}

#[cfg(unix)]
#[test]
fn test_sync_does_not_generate_agents_md_over_the_file_the_source_links_to() {
    // The other way round: CLAUDE.md is the link and AGENTS.md the file. With
    // Claude Code as the source, AGENTS.md is what it reads through the
    // link, so the generated AGENTS.md would overwrite the source.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            "Be helpful.\n"
        );
    }
    assert!(root.join(".cursor/rules/general.mdc").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

/// A Claude Code source with a rule, a skill and an MCP server, and the
/// source set in `.conformerc.toml`.
#[cfg(unix)]
fn claude_source_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".claude/skills/deploy")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(
        root.join(".claude/rules/ts.md"),
        "---\npaths:\n  - \"**/*.ts\"\n---\nUse TS.\n",
    )
    .unwrap();
    fs::write(
        root.join(".claude/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\nallowed-tools: Bash\n---\n\nRun deploy.\n",
    )
    .unwrap();
    fs::write(
        root.join(".mcp.json"),
        "{\"mcpServers\": {\"api\": {\"type\": \"http\", \"url\": \"https://e.x/mcp\", \"headers\": {\"Authorization\": \"Bearer ${GH_TOKEN}\"}}}}\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn test_sync_never_writes_the_source_through_a_link_below_a_target_directory() {
    // A skill folder, a rule file or a settings file of the target linked to
    // the source's own: each is the source's file under another name.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/skills")).unwrap();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    let link = std::os::unix::fs::symlink::<&str, std::path::PathBuf>;
    link(
        "../../.claude/skills/deploy",
        root.join(".cursor/skills/deploy"),
    )
    .unwrap();
    link(
        "../../.claude/rules/ts.md",
        root.join(".cursor/rules/ts.mdc"),
    )
    .unwrap();
    link("../.mcp.json", root.join(".cursor/mcp.json")).unwrap();
    let sources = [
        ".claude/skills/deploy/SKILL.md",
        ".claude/rules/ts.md",
        ".mcp.json",
        "CLAUDE.md",
    ];
    let before: Vec<String> = sources
        .iter()
        .map(|p| fs::read_to_string(root.join(p)).unwrap())
        .collect();

    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        for (path, text) in sources.iter().zip(&before) {
            assert_eq!(
                &fs::read_to_string(root.join(path)).unwrap(),
                text,
                "{path}"
            );
        }
    }
    assert!(!root.join(".claude/skills/deploy/.conforme").exists());
    assert!(root.join(".cursor/rules/general.mdc").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn test_remove_never_deletes_the_source_through_a_linked_directory() {
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    std::os::unix::fs::symlink("../.claude/skills", root.join(".cursor/skills")).unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join(".kiro/steering")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    conforme()
        .args(["-C", root.to_str().unwrap(), "remove", "grok", "kiro"])
        .assert()
        .success();

    assert!(root.join(".claude/skills/deploy/SKILL.md").exists());
    assert!(root.join(".claude/rules/ts.md").exists());
    assert!(!root.join(".cursor/rules/general.mdc").exists());
}

#[cfg(unix)]
#[test]
fn test_migrate_through_linked_directories_loses_nothing() {
    // The source's skills directory is a link to the output's: deleting the
    // source's skills through it would delete what was just written.
    let dir = claude_source_project();
    let root = dir.path();
    fs::rename(root.join(".claude/skills"), root.join("skills-tmp")).unwrap();
    fs::create_dir_all(root.join(".agents")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::rename(root.join("skills-tmp"), root.join(".agents/skills")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();

    migrate(root, "claude", "codex");

    let skill = fs::read_to_string(root.join(".agents/skills/deploy/SKILL.md")).unwrap();
    assert!(skill.contains("Run deploy."), "{skill}");
    assert!(fs::read_to_string(root.join("AGENTS.md"))
        .unwrap()
        .contains("Use TS."));

    // The output's rules directory is a link to the source's: written
    // through it, the output's files would be deleted as the source's.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join(".kiro/steering")).unwrap();

    migrate(root, "claude", "kiro");

    let steering = root.join(".kiro/steering");
    assert!(fs::symlink_metadata(&steering)
        .unwrap()
        .file_type()
        .is_dir());
    assert!(fs::read_to_string(steering.join("general.md"))
        .unwrap()
        .contains("Be helpful."));
    assert!(fs::read_to_string(steering.join("ts.md"))
        .unwrap()
        .contains("Use TS."));
    assert!(root.join(".kiro/skills/deploy/SKILL.md").exists());
    // The source is cleared as in any migration.
    assert!(!root.join(".claude/rules").exists());
    assert!(!root.join("CLAUDE.md").exists());
}

#[test]
fn test_migrate_clears_a_skill_folder_but_not_a_skill_nested_in_it() {
    // Everything of a migrated skill folder goes with its SKILL.md (editor
    // backups, `.DS_Store`), so the source tool is no longer detected — but a
    // skill nested inside it was never read, nor bundled, and stays.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let skill = "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n";
    let folder = root.join(".cursor/skills/deploy");
    fs::create_dir_all(folder.join("scripts")).unwrap();
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("SKILL.md"), skill).unwrap();
    fs::write(folder.join(".DS_Store"), [0u8, 159, 146, 150]).unwrap();
    fs::write(folder.join("scripts/run.sh"), "echo run\n").unwrap();
    let nested = "---\nname: sub\ndescription: Sub\n---\n\nNested.\n";
    fs::write(folder.join("sub/SKILL.md"), nested).unwrap();
    fs::write(folder.join("sub/data.txt"), "data\n").unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();

    migrate(root, "grok", "kiro");

    assert!(root.join(".kiro/skills/deploy/SKILL.md").exists());
    assert!(!root.join(".kiro/skills/sub").exists());
    assert!(!folder.join("SKILL.md").exists());
    assert!(!folder.join("scripts").exists());
    assert_eq!(
        fs::read_to_string(folder.join("sub/SKILL.md")).unwrap(),
        nested
    );
    assert_eq!(
        fs::read_to_string(folder.join("sub/data.txt")).unwrap(),
        "data\n"
    );
}

#[test]
fn test_migrate_leaves_no_litter_in_the_source_skill_folders() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let folder = root.join(".claude/skills/deploy");
    fs::create_dir_all(folder.join("scripts")).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n",
    )
    .unwrap();
    fs::write(folder.join("notes.txt~"), "backup\n").unwrap();
    fs::write(folder.join("scripts/run.sh"), "echo run\n").unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();

    migrate(root, "claude", "kiro");

    assert!(root.join(".kiro/skills/deploy/scripts/run.sh").exists());
    assert!(
        !root.join(".claude").exists(),
        "source directory left behind"
    );
}

#[cfg(unix)]
#[test]
fn test_migrate_and_remove_keep_files_a_staying_tool_reads_through_its_link() {
    // The staying tool's directory is the link, and the tool being left
    // holds the files: deleting them deletes the only copy.
    let skill = ".claude/skills/deploy/SKILL.md";

    // Claude Code to Codex, Codex reading the skills through its link.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".agents")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    std::os::unix::fs::symlink("../.claude/skills", root.join(".agents/skills")).unwrap();
    migrate(root, "claude", "codex");
    assert!(root.join(skill).exists());
    assert!(root.join(".agents/skills/deploy/SKILL.md").exists());
    assert!(!root.join(".claude/rules/ts.md").exists());

    // Claude Code to Cursor, Cursor's skills directory being the link.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    std::os::unix::fs::symlink("../.claude/skills", root.join(".cursor/skills")).unwrap();
    migrate(root, "claude", "grok");
    assert!(root.join(skill).exists());
    assert!(root.join(".cursor/rules/ts.mdc").exists());

    // Codex is the source and reads its skills through a link into
    // `.claude/skills`: removing Claude Code must leave them.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/skills/deploy")).unwrap();
    fs::create_dir_all(root.join(".agents")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    fs::write(
        root.join(skill),
        "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n",
    )
    .unwrap();
    std::os::unix::fs::symlink("../.claude/skills", root.join(".agents/skills")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "remove", "claude"])
        .assert()
        .success();
    assert!(root.join(skill).exists());
}

#[cfg(unix)]
#[test]
fn test_a_link_to_a_location_the_source_does_not_read_is_written_through() {
    // Mistral Vibe reads `.agents/skills` only when `.vibe/skills` holds no
    // skill. Here it does, so `.claude/skills -> ../.agents/skills` is not a
    // link into the source: Claude Code's skill is written through it, and a
    // migration leaves the link alone.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".vibe/skills/deploy")).unwrap();
    fs::create_dir_all(root.join(".agents/skills/shared")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    fs::write(
        root.join(".vibe/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n",
    )
    .unwrap();
    let shared = "---\nname: shared\ndescription: Shared\n---\n\nHand-written.\n";
    fs::write(root.join(".agents/skills/shared/SKILL.md"), shared).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"vibe\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(root.join(".agents/skills/deploy/SKILL.md").exists());

    migrate(root, "vibe", "claude");
    assert!(fs::symlink_metadata(root.join(".claude/skills"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(root.join(".claude/skills/shared/SKILL.md")).unwrap(),
        shared
    );
}

#[cfg(unix)]
#[test]
fn test_sync_never_rewrites_a_source_file_that_is_itself_a_link() {
    // The source owns the links: one of its skill folders and one of its
    // rule files live in another tool's directory. Those tools must not
    // rewrite them in their own shape.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".agents/skills")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::rename(
        root.join(".claude/skills/deploy"),
        root.join(".agents/skills/deploy"),
    )
    .unwrap();
    fs::rename(
        root.join(".claude/rules/ts.md"),
        root.join(".kiro/steering/ts.md"),
    )
    .unwrap();
    let link = std::os::unix::fs::symlink::<&str, std::path::PathBuf>;
    link(
        "../../.agents/skills/deploy",
        root.join(".claude/skills/deploy"),
    )
    .unwrap();
    link(
        "../../.kiro/steering/ts.md",
        root.join(".claude/rules/ts.md"),
    )
    .unwrap();
    // A nested rule, which Claude Code reads and conforme writes back flat.
    fs::create_dir_all(root.join(".claude/rules/fe")).unwrap();
    fs::write(
        root.join(".kiro/steering/css.md"),
        "---\npaths:\n  - \"**/*.css\"\n---\nUse CSS.\n",
    )
    .unwrap();
    link(
        "../../../.kiro/steering/css.md",
        root.join(".claude/rules/fe/css.md"),
    )
    .unwrap();
    let sources = [
        ".agents/skills/deploy/SKILL.md",
        ".kiro/steering/ts.md",
        ".kiro/steering/css.md",
    ];
    let before: Vec<String> = sources
        .iter()
        .map(|p| fs::read_to_string(root.join(p)).unwrap())
        .collect();

    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        for (path, text) in sources.iter().zip(&before) {
            assert_eq!(
                &fs::read_to_string(root.join(path)).unwrap(),
                text,
                "{path}"
            );
        }
    }
    assert!(root.join(".kiro/steering/general.md").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn test_migrate_replaces_the_link_that_leads_into_the_source_not_an_outer_one() {
    // `.kiro` is a link to the user's own folder, and only its `steering`
    // is a link into the source: that one alone is replaced.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join("kiro-real/settings")).unwrap();
    fs::write(root.join("kiro-real/settings/keep.json"), "{}\n").unwrap();
    std::os::unix::fs::symlink("kiro-real", root.join(".kiro")).unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join("kiro-real/steering")).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap()])
        .args([
            "migrate",
            "--dry-run",
            "--source",
            "claude",
            "--output",
            "kiro",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("would replace"))
        .stdout(predicate::str::contains("would create"));
    migrate(root, "claude", "kiro");

    assert!(fs::symlink_metadata(root.join(".kiro"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(fs::symlink_metadata(root.join("kiro-real/steering"))
        .unwrap()
        .file_type()
        .is_dir());
    assert!(fs::read_to_string(root.join("kiro-real/steering/ts.md"))
        .unwrap()
        .contains("Use TS."));
    assert_eq!(
        fs::read_to_string(root.join("kiro-real/settings/keep.json")).unwrap(),
        "{}\n"
    );
}

#[cfg(unix)]
#[test]
fn test_orphan_cleanup_never_deletes_a_file_the_source_reads_through_a_link() {
    let link = std::os::unix::fs::symlink::<&str, std::path::PathBuf>;

    // Kiro is the source and one of its steering files is a link to a
    // Claude Code rule, which Claude Code does not generate under that name.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    let shared = "---\ninclusion: always\n---\n\nShared security rule.\n";
    fs::write(root.join(".claude/rules/security-team.md"), shared).unwrap();
    link(
        "../../.claude/rules/security-team.md",
        root.join(".kiro/steering/security.md"),
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"kiro\"\n").unwrap();
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(root.join(".claude/rules/security-team.md")).unwrap(),
            shared
        );
    }
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    // A target's rules directory is a link to a sub-folder of the source's.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules/frontend")).unwrap();
    let react = "---\npaths:\n  - \"**/*.tsx\"\n---\nUse hooks.\n";
    fs::write(root.join(".claude/rules/frontend/react.md"), react).unwrap();
    fs::create_dir_all(root.join(".roo")).unwrap();
    link("../.claude/rules/frontend", root.join(".roo/rules")).unwrap();
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(root.join(".claude/rules/frontend/react.md")).unwrap(),
            react
        );
    }
}

#[cfg(unix)]
#[test]
fn test_two_targets_sharing_a_directory_through_a_link_converge() {
    // `.kiro/steering` is a link to Claude Code's rules, Cursor the source:
    // the link's owner yields, so the two tools do not rewrite each other.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/ts.mdc"),
        "---\nglobs: \"**/*.ts\"\nalwaysApply: false\n---\n\nUse TS.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join(".kiro/steering")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("All configs already in sync."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    let rule = fs::read_to_string(root.join(".claude/rules/ts.md")).unwrap();
    assert!(rule.contains("paths:"), "{rule}");
}

#[cfg(unix)]
#[test]
fn test_migrate_never_deletes_outside_the_project_through_a_link() {
    let outside = TempDir::new().unwrap();
    let shared = outside.path().join("skills");
    fs::create_dir_all(shared.join("deploy")).unwrap();
    let skill = "---\nname: deploy\ndescription: Deploy\n---\n\nRun deploy.\n";
    fs::write(shared.join("deploy/SKILL.md"), skill).unwrap();

    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    std::os::unix::fs::symlink(&shared, root.join(".claude/skills")).unwrap();

    migrate(root, "claude", "grok");

    assert!(root.join(".cursor/skills/deploy/SKILL.md").exists());
    assert_eq!(
        fs::read_to_string(shared.join("deploy/SKILL.md")).unwrap(),
        skill
    );

    // `remove` too: the skills Cursor generated in a shared folder outside
    // the project are that folder's, not the project's.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "# Instructions\nBe helpful.\n\n## Skill: deploy\n<!-- description: Deploy -->\nRun deploy.\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(&shared, root.join(".cursor/skills")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    conforme()
        .args(["-C", root.to_str().unwrap(), "remove", "grok"])
        .assert()
        .success();
    assert!(shared.join("deploy/SKILL.md").exists());
}

#[cfg(unix)]
#[test]
fn test_migrate_removes_an_agents_md_link_left_dangling() {
    // `AGENTS.md -> CLAUDE.md`: once CLAUDE.md is migrated away, the link
    // points at nothing, and the next sync would recreate CLAUDE.md through it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", root.join("AGENTS.md")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    migrate(root, "claude", "grok");

    assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }
    assert!(!root.join("CLAUDE.md").exists());
    assert!(!root.join(".claude").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[test]
fn test_migrate_to_a_tool_without_agents_keeps_them_in_agents_md() {
    // Codex reads AGENTS.md; Zed has no agents. After the switch the agent
    // stays in AGENTS.md, and sync keeps it there instead of refusing or
    // deleting it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "# Instructions\nBe helpful.\n\n## Agent: reviewer\n<!-- description: Review -->\nReview for bugs.\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();

    migrate(root, "codex", "zed");
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(
        agents.starts_with("<!-- Generated by conforme from zed"),
        "{agents}"
    );
    assert!(agents.contains("## Agent: reviewer"), "{agents}");
    assert!(agents.contains("Review for bugs."), "{agents}");
    assert!(agents.contains("Be helpful."), "{agents}");
}

#[cfg(unix)]
#[test]
fn test_migrate_with_a_source_file_that_is_a_link_keeps_other_links() {
    // `CLAUDE.md -> AGENTS.md`: CLAUDE.md is the source's file and a link;
    // removing it leaves AGENTS.md, so the other links to AGENTS.md stay.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("AGENTS.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".claude/rules/ts.md"), "Use TS.\n").unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("NOTES.md")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    migrate(root, "claude", "grok");

    assert!(root.join(".cursor/rules/ts.mdc").exists());
    assert_eq!(
        fs::read_to_string(root.join("NOTES.md")).unwrap(),
        "Be helpful.\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "Be helpful.\n"
    );
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(root.join(".cursor/rules/ts.mdc").exists());
}

#[cfg(unix)]
#[test]
fn test_two_tools_managing_the_same_linked_directory_still_write_it() {
    // `.agents/skills` is both Codex's and Zed's, and a link: it is no
    // other tool's directory, so neither yields and the skills are written.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("team-skills")).unwrap();
    fs::create_dir_all(root.join(".agents")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    std::os::unix::fs::symlink("../team-skills", root.join(".agents/skills")).unwrap();
    fs::write(root.join(".rules"), "").unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "# Instructions\nBe helpful.\n\n## Skill: deploy\n<!-- description: Deploy -->\nRun deploy.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(root.join("team-skills/deploy/SKILL.md").exists());

    // A tool the project excludes is not one to yield to.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro")).unwrap();
    std::os::unix::fs::symlink("../.claude/rules", root.join(".kiro/steering")).unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "# Instructions\nBe helpful.\n\n## Rule: TS\n<!-- activation: glob **/*.ts -->\nUse TS.\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "exclude = [\"claude\"]\n").unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(fs::read_to_string(root.join(".kiro/steering/ts.md"))
        .unwrap()
        .contains("inclusion: fileMatch"));
}

#[test]
fn test_a_carried_section_moves_to_the_next_output_that_holds_it() {
    // An agent kept in AGENTS.md while Zed was the source (Zed has no
    // agents) goes to Cursor's agents when the project moves to Cursor.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(
        root.join("AGENTS.md"),
        "# Instructions\nBe helpful.\n\n## Agent: reviewer\n<!-- description: Review -->\nReview for bugs.\n",
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();
    migrate(root, "codex", "zed");
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    fs::create_dir_all(root.join(".cursor")).unwrap();

    migrate(root, "zed", "grok");
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let agent = fs::read_to_string(root.join(".cursor/agents/reviewer.md")).unwrap();
    assert!(agent.contains("Review for bugs."), "{agent}");
}

#[cfg(unix)]
#[test]
fn test_a_target_file_linked_to_another_tools_file_is_left_to_that_tool() {
    // `GEMINI.md -> CLAUDE.md`, Cursor the source: Claude Code writes the
    // file, Gemini CLI reads it through the link; the two no longer rewrite
    // each other on every sync.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/general.mdc"),
        "---\nalwaysApply: true\n---\n\nBe helpful.\n",
    )
    .unwrap();
    // Claude Code writes this one in a rule file, Gemini CLI inline: the two
    // files differ.
    fs::write(
        root.join(".cursor/rules/ts.mdc"),
        "---\nglobs: \"**/*.ts\"\nalwaysApply: false\n---\n\nUse TS.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Old.\n").unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", root.join("GEMINI.md")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("All configs already in sync."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    assert!(fs::symlink_metadata(root.join("GEMINI.md"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(fs::read_to_string(root.join("CLAUDE.md"))
        .unwrap()
        .contains("Be helpful."));
}

#[cfg(unix)]
#[test]
fn test_migrate_removes_a_source_rule_link_into_a_staying_tool() {
    // A Claude Code rule that is a link to a Kiro steering file: migrating
    // away from Claude Code removes the link (the file stays Kiro's), so no
    // dangling link is left once Kiro's next sync renames that file.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Be helpful.\n").unwrap();
    fs::write(root.join(".kiro/steering/team-shared.md"), "Shared rule.\n").unwrap();
    std::os::unix::fs::symlink(
        "../../.kiro/steering/team-shared.md",
        root.join(".claude/rules/shared.md"),
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    migrate(root, "claude", "grok");
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }

    assert!(fs::symlink_metadata(root.join(".claude/rules/shared.md")).is_err());
    assert!(fs::read_to_string(root.join(".cursor/rules/shared.mdc"))
        .unwrap()
        .contains("Shared rule."));
    assert!(fs::read_to_string(root.join(".kiro/steering/shared.md"))
        .unwrap()
        .contains("Shared rule."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn test_a_target_file_linked_to_a_file_no_tool_writes_is_written_through() {
    let link = std::os::unix::fs::symlink::<&str, std::path::PathBuf>;

    // `GEMINI.md -> docs/ai.md`: no other tool writes docs/ai.md, so Gemini
    // CLI writes its instructions there, as before.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join(".gemini")).unwrap();
    fs::write(root.join("docs/ai.md"), "Old.\n").unwrap();
    link("docs/ai.md", root.join("GEMINI.md")).unwrap();
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }
    assert!(fs::read_to_string(root.join("docs/ai.md"))
        .unwrap()
        .contains("Be helpful."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    // `.cursor/mcp.json -> ../.mcp.json` with Claude Code not in use: Cursor
    // gets its servers through the link.
    let dir = create_project_with_tools(
        "# Instructions\nBe helpful.\n\n## MCP: fs\n<!-- command: npx -->\n",
        &["grok"],
    );
    let root = dir.path();
    fs::write(root.join(".mcp.json"), "{ \"mcpServers\": {} }\n").unwrap();
    link("../.mcp.json", root.join(".cursor/mcp.json")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(fs::read_to_string(root.join(".mcp.json"))
        .unwrap()
        .contains("\"fs\""));
}

#[cfg(unix)]
#[test]
fn test_a_file_another_target_reaches_through_its_link_is_not_an_orphan() {
    // `.kiro/steering/security.md -> ../../.claude/rules/security.md`, Cursor
    // the source: Claude Code does not generate that rule file (it writes the
    // always-on rule in CLAUDE.md), but Kiro writes through its link, so
    // Claude Code must not clean it as an orphan.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/security.mdc"),
        "---\nalwaysApply: true\n---\n\nCheck inputs.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::write(root.join(".claude/rules/security.md"), "Old.\n").unwrap();
    std::os::unix::fs::symlink(
        "../../.claude/rules/security.md",
        root.join(".kiro/steering/security.md"),
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();

    for _ in 0..3 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }
    assert!(fs::read_to_string(root.join(".kiro/steering/security.md"))
        .unwrap()
        .contains("Check inputs."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn test_a_settings_file_linked_to_the_sources_is_never_rewritten() {
    let link = std::os::unix::fs::symlink::<&str, std::path::PathBuf>;

    // The only link: `.cursor/mcp.json -> ../.mcp.json`, Claude Code the
    // source. Cursor's shape must not replace the source's servers.
    let dir = claude_source_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    link("../.mcp.json", root.join(".cursor/mcp.json")).unwrap();
    let before = fs::read_to_string(root.join(".mcp.json")).unwrap();
    for _ in 0..3 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(fs::read_to_string(root.join(".mcp.json")).unwrap(), before);
    }

    // The other way round: Kiro the source, its settings a link to
    // `.mcp.json`, which Claude Code (a target) would write.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".kiro/steering")).unwrap();
    fs::create_dir_all(root.join(".kiro/settings")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(
        root.join(".kiro/steering/general.md"),
        "---\ninclusion: always\n---\n\nBe helpful.\n",
    )
    .unwrap();
    let kiro_mcp = "{\"mcpServers\": {\"fs\": {\"command\": \"npx\", \"args\": [\"fs\"]}}}\n";
    fs::write(root.join(".mcp.json"), kiro_mcp).unwrap();
    link("../../.mcp.json", root.join(".kiro/settings/mcp.json")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"kiro\"\n").unwrap();
    for _ in 0..2 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(root.join(".mcp.json")).unwrap(),
            kiro_mcp
        );
    }
}

#[cfg(unix)]
#[test]
fn test_a_tool_file_linked_into_another_tools_directory_converges() {
    // `.github/copilot-instructions.md -> ../.claude/rules/main.md`, Cursor the
    // source: Claude Code must not clean `main.md`, which Copilot writes
    // through its link.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor/rules")).unwrap();
    fs::write(
        root.join(".cursor/rules/general.mdc"),
        "---\nalwaysApply: true\n---\n\nBe helpful.\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude/rules")).unwrap();
    fs::create_dir_all(root.join(".github")).unwrap();
    fs::write(root.join(".claude/rules/main.md"), "Old.\n").unwrap();
    std::os::unix::fs::symlink(
        "../.claude/rules/main.md",
        root.join(".github/copilot-instructions.md"),
    )
    .unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"grok\"\n").unwrap();

    for _ in 0..3 {
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
    }
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    assert!(
        fs::read_to_string(root.join(".github/copilot-instructions.md"))
            .unwrap()
            .contains("Be helpful.")
    );
}

// ===== Plugins =====

const PLUGIN_AGENTS_MD: &str = r#"# Instructions
Use TypeScript.

## Plugin: review-kit
<!-- description: Code review tools -->
<!-- version: 1.2.0 -->

Review every change before merging.

## Skill: lint
<!-- plugin: review-kit -->
<!-- description: Run the linter -->

Run `npm run lint`.

## Agent: reviewer
<!-- plugin: review-kit -->
<!-- description: Reviews diffs -->

Review the diff for bugs.

## MCP: docs
<!-- plugin: review-kit -->
<!-- url: https://example.com/mcp -->
"#;

/// A tool that cannot hold a plugin bundle gets the plugin's content as its
/// own: the instructions as an always-on rule, the skill, agent and server
/// under their names, and a second sync changes nothing.
#[test]
fn test_plugin_content_reaches_every_tool() {
    let dir = create_project_with_tools(PLUGIN_AGENTS_MD, &["claude", "grok", "codex"]);
    let root = dir.path();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let rule = fs::read_to_string(root.join(".cursor/rules/review-kit.mdc")).unwrap();
    assert!(rule.contains("alwaysApply: true"), "{rule}");
    assert!(rule.contains("Review every change before merging."));
    for skill in [
        ".cursor/skills/lint/SKILL.md",
        ".codex/plugins/review-kit/skills/lint/SKILL.md",
    ] {
        let text = fs::read_to_string(root.join(skill)).unwrap();
        assert!(text.contains("Run `npm run lint`."), "{skill}: {text}");
    }
    assert!(fs::read_to_string(root.join(".codex/agents/reviewer.toml"))
        .unwrap()
        .contains("Review the diff for bugs."));
    let mcp = fs::read_to_string(root.join(".cursor/mcp.json")).unwrap();
    assert!(
        mcp.contains("\"docs\"") && mcp.contains("https://example.com/mcp"),
        "{mcp}"
    );
    // Claude Code holds the plugin as a bundle in .claude/skills/<plugin>/.
    let bundle = root.join(".claude/skills/review-kit");
    let manifest = fs::read_to_string(bundle.join(".claude-plugin/plugin.json")).unwrap();
    assert!(manifest.contains("\"name\": \"review-kit\""), "{manifest}");
    assert!(manifest.contains("\"version\": \"1.2.0\""), "{manifest}");
    assert!(fs::read_to_string(bundle.join("skills/lint/SKILL.md"))
        .unwrap()
        .contains("Run `npm run lint`."));
    assert!(fs::read_to_string(bundle.join("agents/reviewer.md"))
        .unwrap()
        .contains("Review the diff for bugs."));
    assert!(fs::read_to_string(bundle.join(".mcp.json"))
        .unwrap()
        .contains("https://example.com/mcp"));
    assert!(!root.join(".claude/skills/lint").exists());
    assert!(!root.join(".mcp.json").exists());
    // Its bundle has no rules: the instructions are an always-on rule, in
    // CLAUDE.md.
    assert!(fs::read_to_string(root.join("CLAUDE.md"))
        .unwrap()
        .contains("Review every change before merging."));
    assert!(!root.join(".claude/rules/review-kit.md").exists());

    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    let before = fs::read_to_string(root.join(".cursor/rules/review-kit.mdc")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(root.join(".cursor/rules/review-kit.mdc")).unwrap(),
        before
    );
}

/// `conforme add plugin` and `--plugin` write sections that read back as one
/// plugin.
#[test]
fn test_add_plugin_and_its_components() {
    let dir = create_project_with_tools("# Instructions\nHi.\n", &["grok"]);
    let root = dir.path().to_str().unwrap();
    conforme()
        .args(["-C", root, "add", "plugin", "kit", "--description", "Kit"])
        .assert()
        .success();
    conforme()
        .args([
            "-C",
            root,
            "add",
            "skill",
            "lint",
            "--description",
            "Lint",
            "--content",
            "Run lint.",
            "--plugin",
            "kit",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("in plugin"));
    let text = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(
        text.contains("## Plugin: kit\n<!-- description: Kit -->"),
        "{text}"
    );
    assert!(
        text.contains("## Skill: lint\n<!-- plugin: kit -->"),
        "{text}"
    );

    conforme().args(["-C", root, "sync"]).assert().success();
    assert!(
        fs::read_to_string(dir.path().join(".cursor/skills/lint/SKILL.md"))
            .unwrap()
            .contains("Run lint.")
    );

    // A second plugin of the same name would break every later sync.
    conforme()
        .args(["-C", root, "add", "plugin", "Kit"])
        .assert()
        .failure();
    assert_eq!(
        fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
        text
    );
}

/// A hand-written AGENTS.md whose plugin holds a skill the tool source lacks
/// is refused, not replaced.
#[test]
fn test_hand_written_agents_md_with_a_plugin_is_not_replaced() {
    let dir = create_project(PLUGIN_AGENTS_MD);
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join("CLAUDE.md"), "# Instructions\nUse TypeScript.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("skill lint"));
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        PLUGIN_AGENTS_MD
    );
}

/// A tool that reads AGENTS.md itself (Codex) reads its plugins too: as the
/// source, it carries them to the other tools.
#[test]
fn test_native_agents_md_reader_carries_plugins() {
    let dir = create_project_with_tools(PLUGIN_AGENTS_MD, &["codex", "grok"]);
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(
        fs::read_to_string(root.join(".cursor/skills/lint/SKILL.md"))
            .unwrap()
            .contains("Run `npm run lint`.")
    );
    assert!(fs::read_to_string(root.join(".cursor/agents/reviewer.md"))
        .unwrap()
        .contains("Review the diff for bugs."));
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

/// A Claude Code project holding a plugin bundle in `.claude/skills/`.
fn claude_plugin_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let bundle = root.join(".claude/skills/review-kit");
    fs::create_dir_all(bundle.join(".claude-plugin")).unwrap();
    fs::create_dir_all(bundle.join("skills/lint")).unwrap();
    fs::create_dir_all(bundle.join("commands")).unwrap();
    fs::create_dir_all(bundle.join("hooks")).unwrap();
    fs::write(
        bundle.join(".claude-plugin/plugin.json"),
        r#"{"name": "review-kit", "version": "2.0.0", "description": "Review tools"}"#,
    )
    .unwrap();
    fs::write(
        bundle.join("skills/lint/SKILL.md"),
        "---\nname: lint\ndescription: Run the linter\n---\nRun lint.\n",
    )
    .unwrap();
    fs::write(
        bundle.join("commands/triage.md"),
        "---\ndescription: Triage issues\n---\nTriage the open issues.\n",
    )
    .unwrap();
    fs::write(
        bundle.join("hooks/hooks.json"),
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/guard.sh", "timeout": 10}]}]}}"#,
    )
    .unwrap();
    fs::write(bundle.join("README.md"), "# Review kit\n").unwrap();
    fs::write(root.join("CLAUDE.md"), "# Project\nUse TypeScript.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    for tool in [".cursor", ".vibe", ".agents/rules"] {
        fs::create_dir_all(root.join(tool)).unwrap();
    }
    dir
}

/// A Claude Code bundle reaches Vibe and Antigravity as bundles of their own
/// format and Cursor as its own skills; a second sync changes nothing.
#[test]
fn test_claude_bundle_reaches_bundle_tools_and_flat_tools() {
    let dir = claude_plugin_project();
    let root = dir.path();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let vibe = root.join(".vibe/plugins/review-kit");
    let manifest = fs::read_to_string(vibe.join("plugin.json")).unwrap();
    assert!(manifest.contains("agent-plugins.org/schemas/1.0.0/plugin.schema.json"));
    assert!(manifest.contains("\"version\": \"2.0.0\""), "{manifest}");
    assert!(fs::read_to_string(vibe.join("skills/lint/SKILL.md"))
        .unwrap()
        .contains("Run lint."));
    // The command is a skill of the plugin elsewhere.
    assert!(fs::read_to_string(vibe.join("skills/triage/SKILL.md"))
        .unwrap()
        .contains("Triage the open issues."));
    // A loose file of the bundle travels with it.
    assert_eq!(
        fs::read_to_string(vibe.join("README.md")).unwrap(),
        "# Review kit\n"
    );
    // Its hook is translated: Vibe's event and tool name, the plugin root.
    let hooks = fs::read_to_string(vibe.join("ai.mistral.vibe/hooks.toml")).unwrap();
    assert!(hooks.contains("type = \"pre_tool\""), "{hooks}");
    assert!(
        hooks.contains("match = \"re:^(bash|process_start)$\""),
        "{hooks}"
    );
    assert!(
        hooks.contains("command = \"${PLUGIN_ROOT}/guard.sh\""),
        "{hooks}"
    );
    assert!(fs::read_to_string(vibe.join("plugin.json"))
        .unwrap()
        .contains("ai.mistral.vibe"));
    let agy = root.join(".agents/plugins/review-kit");
    let agy_hooks = fs::read_to_string(agy.join("hooks.json")).unwrap();
    assert!(agy_hooks.contains("\"PreToolUse\""), "{agy_hooks}");
    // Antigravity's own name for the shell tool.
    assert!(
        agy_hooks.contains("\"matcher\": \"run_command\""),
        "{agy_hooks}"
    );
    // Antigravity runs a plugin hook in the plugin root and asks for a
    // relative path: `agy plugin validate --strict` fails on `${PLUGIN_ROOT}`.
    assert!(agy_hooks.contains("\"./guard.sh\""), "{agy_hooks}");
    assert!(!agy_hooks.contains("PLUGIN_ROOT"), "{agy_hooks}");
    assert!(fs::read_to_string(agy.join("plugin.json"))
        .unwrap()
        .contains("antigravity.google/schemas/v1/plugin.json"));
    assert!(fs::read_to_string(agy.join("skills/lint/SKILL.md"))
        .unwrap()
        .contains("Run lint."));
    assert!(
        fs::read_to_string(root.join(".cursor/skills/lint/SKILL.md"))
            .unwrap()
            .contains("Run lint.")
    );
    assert!(!root.join(".cursor/skills/review-kit").exists());

    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    let before = fs::read_to_string(vibe.join("plugin.json")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(vibe.join("plugin.json")).unwrap(),
        before
    );
}

/// A plugin that leaves the source takes conforme's bundles with it, never a
/// bundle written by hand nor Codex's marketplace file beside them.
#[test]
fn test_plugin_leaving_the_source_removes_only_conformes_bundles() {
    let dir = claude_plugin_project();
    let root = dir.path();
    let mine = root.join(".vibe/plugins/mine");
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("plugin.json"), "{\"name\": \"mine\"}\n").unwrap();
    fs::create_dir_all(root.join(".agents/plugins")).unwrap();
    let marketplace = root.join(".agents/plugins/marketplace.json");
    fs::write(&marketplace, "{\"name\": \"local\", \"plugins\": []}\n").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(root.join(".vibe/plugins/review-kit/plugin.json").is_file());
    assert!(root
        .join(".agents/plugins/review-kit/plugin.json")
        .is_file());

    fs::remove_dir_all(root.join(".claude/skills/review-kit")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .failure();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    assert!(!root.join(".vibe/plugins/review-kit").exists());
    assert!(!root.join(".agents/plugins/review-kit").exists());
    assert!(!root.join(".cursor/skills/lint").exists());
    assert_eq!(
        fs::read_to_string(mine.join("plugin.json")).unwrap(),
        "{\"name\": \"mine\"}\n"
    );
    assert_eq!(
        fs::read_to_string(&marketplace).unwrap(),
        "{\"name\": \"local\", \"plugins\": []}\n"
    );
}

/// A disabled plugin stays off in every bundle tool: Claude Code's manifest
/// `defaultEnabled`, Antigravity's `disabled`, Vibe's `disabled_plugins`.
#[test]
fn test_disabled_plugin_stays_off_in_bundle_tools() {
    let dir = claude_plugin_project();
    let root = dir.path();
    fs::write(
        root.join(".claude/settings.json"),
        "{\"enabledPlugins\": {\"review-kit@skills-dir\": false}}\n",
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains("plugin review-kit is disabled"));

    assert!(
        fs::read_to_string(root.join(".agents/plugins/review-kit/plugin.json"))
            .unwrap()
            .contains("\"disabled\": true")
    );
    assert!(fs::read_to_string(root.join(".vibe/config.toml"))
        .unwrap()
        .contains("disabled_plugins = [\"review-kit\"]"));
    // Cursor has no switch: it does not get the plugin's skills.
    assert!(!root.join(".cursor/skills/lint").exists());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

/// `migrate` to a tool without bundles carries the plugin's content and
/// leaves the source bundle in place: its hooks have nowhere else to go.
#[test]
fn test_migrate_keeps_the_source_bundle() {
    let dir = claude_plugin_project();
    let root = dir.path();
    conforme()
        .args([
            "-C",
            root.to_str().unwrap(),
            "migrate",
            "--source",
            "claude",
            "--output",
            "grok",
        ])
        .assert()
        .success();
    assert!(
        fs::read_to_string(root.join(".cursor/skills/lint/SKILL.md"))
            .unwrap()
            .contains("Run lint.")
    );
    let bundle = root.join(".claude/skills/review-kit");
    assert!(bundle.join(".claude-plugin/plugin.json").is_file());
    assert!(bundle.join("hooks/hooks.json").is_file());
    assert!(bundle.join("skills/lint/SKILL.md").is_file());
}

/// `migrate` to a tool that holds plugin bundles writes the plugin there as a
/// bundle, as `sync` does: flattened, it would be written loose beside the
/// bundle a sync left, and loaded twice.
#[test]
fn test_migrate_into_a_bundle_tool_keeps_the_plugin_a_bundle() {
    for (output, tool_dir, bundle, loose) in [
        (
            "codex",
            ".codex",
            ".codex/plugins/review-kit",
            ".agents/skills/lint",
        ),
        (
            "vibe",
            ".vibe",
            ".vibe/plugins/review-kit",
            ".vibe/skills/lint",
        ),
        (
            "antigravity",
            ".agents/rules",
            ".agents/plugins/review-kit",
            ".agents/skills/lint",
        ),
    ] {
        let dir = claude_plugin_project();
        let root = dir.path();
        for tool in [".cursor", ".vibe", ".agents"] {
            fs::remove_dir_all(root.join(tool)).unwrap();
        }
        fs::create_dir_all(root.join(tool_dir)).unwrap();
        conforme()
            .args(["-C", root.to_str().unwrap(), "sync"])
            .assert()
            .success();
        conforme()
            .args([
                "-C",
                root.to_str().unwrap(),
                "migrate",
                "--source",
                "claude",
                "--output",
                output,
            ])
            .assert()
            .success();
        let bundle = root.join(bundle);
        assert!(
            bundle.join("skills/lint/SKILL.md").is_file(),
            "{output}: bundle kept"
        );
        assert!(
            !root.join(loose).exists(),
            "{output}: the plugin's skill is not written loose"
        );
        if output == "codex" {
            let marketplace =
                fs::read_to_string(root.join(".agents/plugins/marketplace.json")).unwrap();
            assert!(marketplace.contains("./.codex/plugins/review-kit"));
            let config = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
            assert!(config.contains("[plugins.\"review-kit@conforme\"]"));
        }
        // The source bundle stays, so Claude Code is still detected: left
        // out, the output is in sync with itself.
        fs::write(
            root.join(".conformerc.toml"),
            format!("source = \"{output}\"\nexclude = [\"claude\"]\n"),
        )
        .unwrap();
        conforme()
            .args(["-C", root.to_str().unwrap(), "check"])
            .assert()
            .success();
    }
}

/// A folder that is both a skill and a plugin (a root `SKILL.md` beside the
/// manifest) is a skill elsewhere without the plugin's files attached.
#[test]
fn test_hybrid_skill_and_plugin_folder() {
    let dir = claude_plugin_project();
    let root = dir.path();
    let bundle = root.join(".claude/skills/review-kit");
    fs::write(
        bundle.join("SKILL.md"),
        "---\nname: review-kit\ndescription: Review entry point\n---\nStart a review.\n",
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let skill = root.join(".cursor/skills/review-kit");
    assert!(fs::read_to_string(skill.join("SKILL.md"))
        .unwrap()
        .contains("Start a review."));
    assert!(!skill.join(".claude-plugin").exists());
    assert!(!skill.join("hooks").exists());
    assert!(!skill.join("skills").exists());
    // The plugin still reaches the bundle tools.
    assert!(root
        .join(".vibe/plugins/review-kit/skills/lint/SKILL.md")
        .is_file());
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

/// Codex gets the bundle in `.codex/plugins/`, listed in the repository
/// marketplace next to the user's own entries and enabled in
/// `.codex/config.toml` next to their settings; when the plugin leaves the
/// source, only conforme's entry, table and bundle go.
#[test]
fn test_codex_bundle_through_the_repository_marketplace() {
    let dir = claude_plugin_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(
        root.join(".codex/config.toml"),
        "model = \"gpt-5\"\n\n[plugins.\"theirs@team\"]\nenabled = true\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".agents/plugins")).unwrap();
    let marketplace = root.join(".agents/plugins/marketplace.json");
    fs::write(
        &marketplace,
        r#"{"name": "team", "plugins": [{"name": "theirs", "source": {"source": "local", "path": "./tools/theirs"}}]}"#,
    )
    .unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();

    let bundle = root.join(".codex/plugins/review-kit");
    let manifest = fs::read_to_string(bundle.join("plugin.json")).unwrap();
    assert!(manifest.contains("agent-plugins.org/schemas/1.0.0/plugin.schema.json"));
    assert!(fs::read_to_string(bundle.join("skills/lint/SKILL.md"))
        .unwrap()
        .contains("Run lint."));
    let listed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&marketplace).unwrap()).unwrap();
    assert_eq!(listed["name"], "team");
    let names: Vec<&str> = listed["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["theirs", "review-kit"]);
    assert_eq!(
        listed["plugins"][1]["source"]["path"],
        "./.codex/plugins/review-kit"
    );
    let config = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
    assert!(config.contains("model = \"gpt-5\""), "{config}");
    assert!(config.contains("[plugins.\"theirs@team\"]"), "{config}");
    assert!(
        config.contains("[plugins.\"review-kit@team\"]\nenabled = true"),
        "{config}"
    );
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    fs::remove_dir_all(root.join(".claude/skills/review-kit")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert!(!bundle.exists());
    let listed = fs::read_to_string(&marketplace).unwrap();
    assert!(
        listed.contains("theirs") && !listed.contains("review-kit"),
        "{listed}"
    );
    let config = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
    assert!(config.contains("[plugins.\"theirs@team\"]"), "{config}");
    assert!(!config.contains("review-kit"), "{config}");
}

/// A Claude Code bundle's hooks reach the Codex bundle (Codex 0.175.0:
/// "Agent Plugins can now declare hooks in `plugin.json`"), declared by the
/// root manifest's `com.openai` extension, and come back whole into a Claude
/// Code bundle with Codex as the source.
#[test]
fn test_codex_bundle_hooks_round_trip_with_claude() {
    let dir = claude_plugin_project();
    let root = dir.path();
    for tool in [".cursor", ".vibe", ".agents"] {
        fs::remove_dir_all(root.join(tool)).unwrap();
    }
    fs::create_dir_all(root.join(".codex")).unwrap();

    let out = conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).to_string();
    assert!(
        stderr.contains("(Claude Code, Mistral Vibe, Antigravity CLI, Codex)"),
        "{stderr}"
    );

    let bundle = root.join(".codex/plugins/review-kit");
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bundle.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["extensions"]["com.openai"]["hooks"],
        "./hooks/hooks.json"
    );
    let hooks: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bundle.join("hooks/hooks.json")).unwrap())
            .unwrap();
    let handler = &hooks["hooks"]["PreToolUse"][0];
    assert_eq!(handler["matcher"], "Bash");
    assert_eq!(handler["hooks"][0]["command"], "${PLUGIN_ROOT}/guard.sh");
    assert_eq!(handler["hooks"][0]["timeout"], 10);
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    // Back into Claude Code from Codex.
    fs::remove_dir_all(root.join(".claude/skills/review-kit")).unwrap();
    fs::remove_file(root.join("AGENTS.md")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"codex\"\n").unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    let claude: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join(".claude/skills/review-kit/hooks/hooks.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        claude,
        serde_json::json!({ "hooks": { "PreToolUse": [{
            "matcher": "Bash",
            "hooks": [{
                "type": "command",
                "command": "${CLAUDE_PLUGIN_ROOT}/guard.sh",
                "timeout": 10
            }]
        }] } })
    );
}

/// A disabled plugin is listed but switched off in Codex.
#[test]
fn test_codex_disabled_plugin_is_switched_off() {
    let dir = claude_plugin_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(
        root.join(".claude/settings.json"),
        "{\"enabledPlugins\": {\"review-kit@skills-dir\": false}}\n",
    )
    .unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    let config = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
    assert!(
        config.contains("[plugins.\"review-kit@conforme\"]\nenabled = false"),
        "{config}"
    );
    assert!(
        fs::read_to_string(root.join(".agents/plugins/marketplace.json"))
            .unwrap()
            .contains("\"name\": \"conforme\"")
    );
}

/// The marketplace plugins Claude Code's project settings enable reach
/// Copilot's repository settings and Codex's `[plugins]`; a tool with no such
/// setting is warned about; a bundle's `@skills-dir` switch is not one of
/// them; a plugin dropped from the source is dropped everywhere.
#[test]
fn test_marketplace_plugins_reach_copilot_and_codex() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join("CLAUDE.md"), "# Project\nUse TypeScript.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    let settings = r#"{
  "permissions": {"allow": ["Bash(npm test)"]},
  "enabledPlugins": {"formatter@team": true, "legacy@team": false, "kit@skills-dir": false},
  "extraKnownMarketplaces": {"team": {"source": {"source": "github", "repo": "acme/tools"}}}
}
"#;
    fs::write(root.join(".claude/settings.json"), settings).unwrap();
    fs::create_dir_all(root.join(".github")).unwrap();
    fs::write(root.join(".github/copilot-instructions.md"), "").unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join(".codex/config.toml"), "model = \"gpt-5\"\n").unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "codex plugin marketplace add acme/tools",
        ))
        .stderr(predicate::str::contains(
            "Grok Build has no project setting that enables a marketplace plugin",
        ));

    let copilot: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join(".github/copilot/settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(copilot["enabledPlugins"]["formatter@team"], true);
    assert_eq!(copilot["enabledPlugins"]["legacy@team"], false);
    assert!(copilot["enabledPlugins"].get("kit@skills-dir").is_none());
    assert_eq!(
        copilot["extraKnownMarketplaces"]["team"]["source"]["repo"],
        "acme/tools"
    );
    let codex = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
    assert!(codex.contains("model = \"gpt-5\""), "{codex}");
    assert!(
        codex.contains("[plugins.\"formatter@team\"]\nenabled = true"),
        "{codex}"
    );
    assert!(
        codex.contains("[plugins.\"legacy@team\"]\nenabled = false"),
        "{codex}"
    );
    // The source's own file is never rewritten.
    assert_eq!(
        fs::read_to_string(root.join(".claude/settings.json")).unwrap(),
        settings
    );
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();

    fs::write(
        root.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"formatter@team": true}}"#,
    )
    .unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    let copilot = fs::read_to_string(root.join(".github/copilot/settings.json")).unwrap();
    assert!(!copilot.contains("legacy@team"), "{copilot}");
    let codex = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
    assert!(!codex.contains("legacy@team"), "{codex}");
    assert!(codex.contains("formatter@team"), "{codex}");
}

/// A Claude Code project whose settings hold a project hook, with Codex,
/// Vibe, Antigravity, Copilot and Cursor detected; Vibe and Antigravity
/// already hold a hook of the user's.
fn claude_hooks_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join("CLAUDE.md"), "# Project\nUse TypeScript.\n").unwrap();
    fs::write(
        root.join(".claude/settings.json"),
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "./scripts/guard.sh", "timeout": 10}]}]}}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::create_dir_all(root.join(".vibe")).unwrap();
    fs::write(
        root.join(".vibe/hooks.toml"),
        "[[hooks]]\nname = \"mine\"\ntype = \"post_agent\"\ncommand = \"echo mine\"\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(".agents/rules")).unwrap();
    fs::write(
        root.join(".agents/hooks.json"),
        r#"{"mine": {"Stop": [{"type": "command", "command": "echo mine"}]}}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join(".github")).unwrap();
    fs::write(root.join(".github/copilot-instructions.md"), "").unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    dir
}

/// Without `hooks = true`, the project's hooks are left where they are and
/// `sync` says why.
#[test]
fn test_project_hooks_are_opt_in() {
    let dir = claude_hooks_project();
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains("set `hooks = true`"));
    assert!(!root.join(".codex/hooks.json").exists());
    assert!(!fs::read_to_string(root.join(".vibe/hooks.toml"))
        .unwrap()
        .contains("conforme-"));
}

/// With `hooks = true`, the hook reaches Codex, Vibe and Antigravity next to
/// the user's own hooks; Copilot and Cursor, which read Claude Code's hooks
/// themselves, get no copy.
#[test]
fn test_project_hooks_reach_each_tool() {
    let dir = claude_hooks_project();
    let root = dir.path();
    fs::write(
        root.join(".conformerc.toml"),
        "source = \"claude\"\nhooks = true\n",
    )
    .unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "Grok Build does not get the project's hooks: it loads Claude Code's",
        ))
        .stderr(predicate::str::contains("its hooks run in Vibe"));

    let codex: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".codex/hooks.json")).unwrap()).unwrap();
    assert_eq!(
        codex["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "./scripts/guard.sh"
    );
    assert_eq!(codex["hooks"]["PreToolUse"][0]["matcher"], "Bash");
    let vibe = fs::read_to_string(root.join(".vibe/hooks.toml")).unwrap();
    assert!(vibe.contains("name = \"mine\""), "{vibe}");
    assert!(
        vibe.contains("name = \"conforme-pre-tool-use-1\""),
        "{vibe}"
    );
    assert!(
        vibe.contains("match = \"re:^(bash|process_start)$\""),
        "{vibe}"
    );
    let agy: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".agents/hooks.json")).unwrap())
            .unwrap();
    assert_eq!(agy["mine"]["Stop"][0]["command"], "echo mine");
    assert_eq!(agy["conforme"]["PreToolUse"][0]["matcher"], "run_command");
    // Antigravity runs a project hook in `.agents/`, not at the root.
    assert_eq!(
        agy["conforme"]["PreToolUse"][0]["hooks"][0]["command"],
        "cd .. && ./scripts/guard.sh"
    );
    assert!(!root.join(".github/copilot/settings.json").exists());

    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    let before = fs::read_to_string(root.join(".vibe/hooks.toml")).unwrap();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(root.join(".vibe/hooks.toml")).unwrap(),
        before
    );
}

/// From an AGENTS.md source with `hooks = true`, Claude Code and Copilot
/// both get the hook in their settings, each in its own shape: Claude Code's
/// matcher groups, Copilot's flat entries ("the same schema as
/// `.github/hooks/*.json`", where a matcher group is an invalid item that
/// rejects the whole `hooks` field). Copilot has no `Notification` event
/// under a Claude Code name, so that hook is left out of its file; Codex has
/// none at all, and gets the guard alone.
#[test]
fn test_agents_md_hooks_reach_claude_and_copilot() {
    let agents_md = "# Instructions\nHi.\n\n## Hook: guard\n<!-- event: PreToolUse -->\n\
                     <!-- matcher: Bash -->\n<!-- timeout: 20 -->\n\n```sh\n./guard.sh\n```\n\n\
                     ## Hook: ping\n<!-- event: Notification -->\n\n```sh\n./ping.sh\n```\n";
    let dir = create_project_with_tools(agents_md, &["claude", "copilot", "codex"]);
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "hooks = true\n").unwrap();
    let out = conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("hook ping is not written: Copilot has no Notification event"),
        "{stderr}"
    );
    assert!(
        stderr.contains("hook ping is not written: Codex has no Notification event"),
        "{stderr}"
    );
    let read = |path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(root.join(path)).unwrap()).unwrap()
    };
    let claude = read(".claude/settings.json");
    assert_eq!(
        claude["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "./guard.sh"
    );
    assert_eq!(
        claude["hooks"]["Notification"][0]["hooks"][0]["command"],
        "./ping.sh"
    );
    let copilot = read(".github/copilot/settings.json");
    assert_eq!(
        copilot["hooks"],
        serde_json::json!({ "PreToolUse": [{
            "type": "command",
            "command": "./guard.sh",
            "matcher": "Bash",
            "timeoutSec": 20
        }] })
    );
    let codex = read(".codex/hooks.json");
    assert_eq!(
        codex["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "./guard.sh"
    );
    assert!(codex["hooks"].get("Notification").is_none(), "{codex}");
    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
}

/// Codex, Zed and Antigravity share `.agents/skills/`: Zed, which holds no
/// bundle, gets a plugin's skills there, while Codex and Antigravity hold
/// them in their bundles. Neither one's orphan cleanup deletes the other's
/// files, so one sync settles and `check` passes (issue #34).
#[test]
fn test_tools_sharing_a_skills_dir_keep_each_others_plugin_skills() {
    let dir = claude_plugin_project();
    let root = dir.path();
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::write(root.join(".rules"), "").unwrap();

    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success();
    // Zed's copy, in the shared directory.
    assert!(
        fs::read_to_string(root.join(".agents/skills/lint/SKILL.md"))
            .unwrap()
            .contains("Run lint.")
    );
    // Codex's and Antigravity's, in their bundles.
    assert!(root
        .join(".codex/plugins/review-kit/skills/lint/SKILL.md")
        .is_file());
    assert!(root
        .join(".agents/plugins/review-kit/skills/lint/SKILL.md")
        .is_file());

    conforme()
        .args(["-C", root.to_str().unwrap(), "check"])
        .assert()
        .success();
    conforme()
        .args(["-C", root.to_str().unwrap(), "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wrote").not());
    assert!(root.join(".agents/skills/lint/SKILL.md").is_file());
}

/// Migrating to a tool without agents (Devin) keeps them in the generated
/// AGENTS.md: the next sync would otherwise delete every tool's copy as an
/// orphan, and a later migrate to a tool with agents gets them back.
#[test]
fn test_migrate_keeps_agents_the_output_cannot_hold() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let cli = |args: &[&str]| {
        conforme()
            .args(["-C", root.to_str().unwrap()])
            .args(args)
            .assert()
            .success()
    };
    fs::create_dir_all(root.join(".claude/agents")).unwrap();
    for tool in [".cursor", ".devin", ".github"] {
        fs::create_dir_all(root.join(tool)).unwrap();
    }
    fs::write(root.join(".github/copilot-instructions.md"), "").unwrap();
    fs::write(root.join("CLAUDE.md"), "# Project\nUse TypeScript.\n").unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    fs::write(
        root.join(".claude/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews code\n---\nReview the diff.\n",
    )
    .unwrap();
    cli(&["sync"]);
    cli(&["migrate", "--source", "claude", "--output", "grok"]);
    cli(&["sync"]);

    cli(&["migrate", "--source", "grok", "--output", "devin"])
        .stdout(predicate::str::contains("AGENTS.md: kept agent reviewer"));
    cli(&["sync"]);
    let agents_md = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents_md.contains("## Agent: reviewer"), "{agents_md}");
    assert!(agents_md.contains("Review the diff."), "{agents_md}");
    cli(&["check"]);

    cli(&["migrate", "--source", "devin", "--output", "copilot"]);
    cli(&["sync"]);
    assert!(
        fs::read_to_string(root.join(".github/agents/reviewer.agent.md"))
            .unwrap()
            .contains("Review the diff.")
    );
}

// ===== A command that compared nothing never says "in sync" =====

#[test]
fn test_check_fails_on_a_source_that_reads_back_empty() {
    // An emptied CLAUDE.md left stale instructions in every other tool, and
    // `check` passed: a CI gate never saw it.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
    fs::write(root.join("CLAUDE.md"), "Use tabs.\n").unwrap();
    run(root, &["sync"]).success();
    fs::write(root.join("CLAUDE.md"), "").unwrap();

    run(root, &["check"])
        .failure()
        .stderr(predicate::str::contains("nothing was checked"))
        .stdout(predicate::str::contains("in sync").not());
    run(root, &["diff"])
        .success()
        .stderr(predicate::str::contains("nothing to sync"))
        .stdout(predicate::str::contains("in sync").not());
}

#[test]
fn test_no_other_tool_is_not_reported_as_in_sync() {
    let dir = create_project("# Instructions\nHello.\n");
    let root = dir.path();
    for command in ["check", "diff", "sync"] {
        run(root, &[command])
            .success()
            .stdout(predicate::str::contains("in sync").not())
            .stdout(predicate::str::contains("No other tool"));
    }
}

#[test]
fn test_check_names_what_it_compared() {
    let dir = create_project_with_tools("# Instructions\nHello.\n", &["grok", "kiro"]);
    let root = dir.path();
    fs::write(root.join(".conformerc.toml"), "exclude = [\"kiro\"]\n").unwrap();
    run(root, &["sync"]).success();
    run(root, &["check"])
        .success()
        .stdout(predicate::str::contains(
            "All configs in sync (Grok Build).",
        ));
}

#[test]
fn test_diff_warns_about_an_unknown_tool() {
    let dir = create_project_with_tools("# Instructions\nHello.\n", &["grok"]);
    run(dir.path(), &["diff", "--only", "nonexistent"])
        .success()
        .stderr(predicate::str::contains("Unknown tool 'nonexistent'"))
        .stdout(predicate::str::contains("in sync").not());
}

// ===== Init keeps what the user wrote =====

#[test]
fn test_init_force_imports_the_tools_config_again() {
    // `init --force` wrote the empty template to AGENTS.md, then synced it
    // over CLAUDE.md: the instructions were gone from every file.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".cursor")).unwrap();
    fs::write(root.join("CLAUDE.md"), "Precious instructions.\n").unwrap();
    run(root, &["init"]).success();
    run(root, &["init", "--force"]).success();
    for file in ["CLAUDE.md", "AGENTS.md", ".cursor/rules/general.mdc"] {
        let text = fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains("Precious instructions."), "{file}: {text}");
    }
}

#[test]
fn test_init_force_keeps_an_agents_md_the_tool_only_imports() {
    // A CLAUDE.md that is just `@AGENTS.md` was imported over the AGENTS.md
    // it points to: the instructions were gone and AGENTS.md named itself.
    for import in ["@AGENTS.md\n", "@./AGENTS.md\n"] {
        let dir = create_project_with_tools("# Rules\n\nPrecious.\n", &["claude"]);
        let root = dir.path();
        fs::write(root.join("CLAUDE.md"), import).unwrap();
        run(root, &["init", "--force"])
            .success()
            .stdout(predicate::str::contains("AGENTS.md is kept"));
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            "# Rules\n\nPrecious.\n"
        );
        run(root, &["check"]).success();
    }

    // With text of its own beside the import, neither file is overwritten.
    let dir = create_project_with_tools("# Rules\n\nPrecious.\n", &["claude"]);
    let root = dir.path();
    fs::write(root.join("CLAUDE.md"), "@AGENTS.md\n\nMore.\n").unwrap();
    run(root, &["init", "--force"])
        .failure()
        .stderr(predicate::str::contains("move that text into AGENTS.md"));
    assert!(fs::read_to_string(root.join("AGENTS.md"))
        .unwrap()
        .contains("Precious."));
    assert!(fs::read_to_string(root.join("CLAUDE.md"))
        .unwrap()
        .contains("More."));
}

#[test]
fn test_init_with_a_configured_source_syncs_from_it() {
    // The source's config was imported into an AGENTS.md without conforme's
    // marker, which every later sync, check and diff refused.
    for args in [&["init"][..], &["init", "--force"][..]] {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".cursor")).unwrap();
        fs::write(root.join(".conformerc.toml"), "source = \"claude\"\n").unwrap();
        fs::write(root.join("CLAUDE.md"), "Precious instructions.\n").unwrap();
        run(root, args).success();
        run(root, &["check"]).success();
        assert_eq!(
            fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
            "Precious instructions.\n"
        );
        assert!(fs::read_to_string(root.join(".cursor/rules/general.mdc"))
            .unwrap()
            .contains("Precious instructions."));
    }
}

// ===== Add writes what it was given =====

#[test]
fn test_add_refuses_a_line_break_in_a_one_line_field() {
    // Written over two lines, the comment did not read back: a glob rule
    // became always active, a server lost its arguments.
    let dir = create_project("# Rules\n\nBe careful.\n");
    let root = dir.path();
    let before = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    for args in [
        &["rule", "r", "--activation", "glob **/*.ts\n**/*.js"][..],
        &["skill", "s", "--tools", "Read\nGrep"],
        &["agent", "a", "--tools", "Read\nGrep"],
        &["agent", "a", "--model", "opus\nfast"],
        &["mcp", "m", "--command", "npx", "--args", "pkg\nmore"],
        &["plugin", "p", "--version", "1.0\n2.0"],
        &["rule", "r", "--plugin", "p\nq"],
    ] {
        run(root, &[&["add"][..], args].concat())
            .failure()
            .stderr(predicate::str::contains("holds a line break"));
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            before,
            "{args:?}"
        );
    }
}

#[test]
fn test_add_keeps_a_description_on_several_lines() {
    let dir = create_project_with_tools("# Instructions\nHello.\n", &["claude"]);
    let root = dir.path();
    run(
        root,
        &[
            "add",
            "skill",
            "multi",
            "--description",
            "Line one\nline two",
            "--content",
            "Body.",
        ],
    )
    .success();
    run(root, &["sync"]).success();
    let skill = fs::read_to_string(root.join(".claude/skills/multi/SKILL.md")).unwrap();
    let (frontmatter, body) = skill.split_once("\n---\n").unwrap();
    assert!(frontmatter.contains("Line one"), "{skill}");
    assert!(frontmatter.contains("line two"), "{skill}");
    assert_eq!(body.trim(), "Body.");
}

#[test]
fn test_add_refuses_content_that_starts_another_section() {
    let dir = create_project("# Instructions\nHello.\n");
    let root = dir.path();
    let before = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    run(
        root,
        &[
            "add",
            "rule",
            "outer",
            "--content",
            "Intro.\n\n## Skill: inner\nBody.",
        ],
    )
    .failure()
    .stderr(predicate::str::contains("section of its own"));
    assert_eq!(fs::read_to_string(root.join("AGENTS.md")).unwrap(), before);
    // In a code fence the heading is an example, which stays text.
    run(
        root,
        &[
            "add",
            "rule",
            "fenced",
            "--content",
            "```\n## Skill: inner\n```",
        ],
    )
    .success();
}

#[test]
fn test_add_after_content_with_an_open_fence() {
    let dir = create_project_with_tools("# Instructions\nHello.\n", &["claude"]);
    let root = dir.path();
    run(root, &["add", "skill", "one", "--content", "```\nopen"]).success();
    run(root, &["add", "skill", "two", "--content", "Second."]).success();
    run(root, &["sync"]).success();
    assert!(root.join(".claude/skills/two/SKILL.md").exists());
}
