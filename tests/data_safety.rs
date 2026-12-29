//! What conforme must never do to a user's files: overwrite or delete text it
//! did not write, print a secret, or report as in sync what is not.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// A project holding `files`; a path ending with `/` is an empty directory.
fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text.as_bytes());
    }
    dir
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let full = root.join(path);
    if path.ends_with('/') {
        fs::create_dir_all(full).unwrap();
        return;
    }
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, bytes).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The output names this file, with the separators of any platform.
fn names(file: &str) -> impl Predicate<str> + '_ {
    predicate::function(move |output: &str| output.replace('\\', "/").contains(file))
}

fn run(root: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("conforme")
        .unwrap()
        .arg("-C")
        .arg(root)
        .args(args)
        .assert()
}

/// Every file of a project with its content.
fn snapshot(root: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

// ===== init =====

#[test]
fn test_init_changes_nothing_when_a_tool_cannot_be_read() {
    // The error was dropped, and the empty template replaced the instructions.
    for (path, text) in [
        (".mcp.json", &b"{"[..]),
        (".claude/rules/a.md", b"\xff\xfe"),
        (".claude/skills/ship/SKILL.md", b"\xff\xfe"),
    ] {
        for args in [&["init"][..], &["init", "--force"][..]] {
            let dir = project(&[("CLAUDE.md", "Precious.\n"), (".cursor/", "")]);
            write(dir.path(), path, text);
            let before = snapshot(dir.path());
            run(dir.path(), args)
                .failure()
                .stderr(predicate::str::contains("Claude Code"))
                .stderr(predicate::str::contains("nothing was changed"));
            assert_eq!(snapshot(dir.path()), before, "{path} {args:?}");
        }
    }
}

#[test]
fn test_init_ignores_an_unreadable_tool_that_is_excluded() {
    let dir = project(&[
        ("CLAUDE.md", "Precious.\n"),
        (".mcp.json", "{"),
        (
            ".cursor/rules/style.mdc",
            "---\nalwaysApply: true\n---\nStyle.\n",
        ),
        (".conformerc.toml", "exclude = [\"claude\"]\n"),
    ]);
    run(dir.path(), &["init"]).success();
    assert_eq!(read(dir.path(), "CLAUDE.md"), "Precious.\n");
    assert!(read(dir.path(), "AGENTS.md").contains("Style."));
}

#[test]
fn test_init_takes_the_configured_source_first() {
    // Claude's text was imported into an AGENTS.md that then hid the source's
    // own file, and the sync replaced that file with it.
    for args in [&["init"][..], &["init", "--force"][..]] {
        for (source, own, tool) in [
            ("antigravity", "GEMINI.md", ".agents/rules/"),
            ("kilo", "CONTEXT.md", ".kilo/"),
            ("codex", "AGENTS.md", ".codex/"),
        ] {
            let dir = project(&[
                (own, "The source.\n"),
                (tool, ""),
                (
                    ".cursor/rules/other.mdc",
                    "---\nalwaysApply: true\n---\nOther.\n",
                ),
                (".conformerc.toml", &format!("source = \"{source}\"\n")),
            ]);
            let root = dir.path();
            run(root, args).success();
            assert_eq!(read(root, own), "The source.\n", "{source} {args:?}");
            assert_eq!(root.join("AGENTS.md").exists(), own == "AGENTS.md");
            assert!(read(root, ".cursor/rules/general.mdc").contains("The source."));
            // The first sync only names Grok Build's own rule: this one takes
            // it away, then all is in sync.
            run(root, &["sync"]).success();
            run(root, &["check"]).success();
        }
    }
    // The example of the report: Antigravity's GEMINI.md beside a CLAUDE.md.
    let dir = project(&[
        ("GEMINI.md", "The source.\n"),
        ("CLAUDE.md", "Other.\n"),
        (".agents/rules/", ""),
        (".conformerc.toml", "source = \"antigravity\"\n"),
    ]);
    run(dir.path(), &["init"]).success();
    assert_eq!(read(dir.path(), "GEMINI.md"), "The source.\n");
    assert_eq!(read(dir.path(), "CLAUDE.md"), "The source.\n");
}

#[test]
fn test_init_imports_for_a_configured_source_without_instructions() {
    let dir = project(&[
        ("CLAUDE.md", "Precious.\n"),
        (".codex/", ""),
        (".conformerc.toml", "source = \"codex\"\n"),
    ]);
    run(dir.path(), &["init"]).success();
    assert!(read(dir.path(), "AGENTS.md").contains("Precious."));
    assert!(read(dir.path(), "CLAUDE.md").contains("Precious."));
}

// ===== migrate =====

#[test]
fn test_migrate_keeps_a_nested_skill_with_a_binary_file() {
    let dir = project(&[
        (
            ".cursor/rules/a.mdc",
            "---\nalwaysApply: true\n---\nHello.\n",
        ),
        (
            ".cursor/skills/team/ship/SKILL.md",
            "---\nname: ship\ndescription: Ship\n---\nShip it.\n",
        ),
        (
            ".cursor/skills/team/deep/plain/SKILL.md",
            "---\nname: plain\ndescription: Plain\n---\nPlain.\n",
        ),
    ]);
    let root = dir.path();
    write(root, ".cursor/skills/team/ship/image.png", b"\xff\xfe");
    run(root, &["migrate", "--source", "grok", "--output", "claude"]).success();
    assert_eq!(
        fs::read(root.join(".cursor/skills/team/ship/image.png")).unwrap(),
        b"\xff\xfe"
    );
    assert!(root.join(".cursor/skills/team/ship/SKILL.md").exists());
    assert!(root.join(".claude/skills/ship/SKILL.md").exists());
    // A nested skill of text files is carried whole, and leaves.
    assert!(root.join(".claude/skills/plain/SKILL.md").exists());
    assert!(!root.join(".cursor/skills/team/deep").exists());
}

#[test]
fn test_migrate_keeps_two_skills_of_the_same_name() {
    // Only the first one is read: the other was deleted without a copy.
    let skill = |body: &str| format!("---\nname: ship\ndescription: Ship\n---\n{body}\n");
    let dir = project(&[
        (
            ".cursor/rules/a.mdc",
            "---\nalwaysApply: true\n---\nHello.\n",
        ),
        (".cursor/skills/a/ship/SKILL.md", &skill("First.")),
        (".cursor/skills/b/ship/SKILL.md", &skill("Second.")),
    ]);
    run(
        dir.path(),
        &["migrate", "--source", "grok", "--output", "claude"],
    )
    .success();
    assert!(read(dir.path(), ".cursor/skills/a/ship/SKILL.md").contains("First."));
    assert!(read(dir.path(), ".cursor/skills/b/ship/SKILL.md").contains("Second."));
}

#[test]
fn test_migrate_keeps_the_agents_the_output_cannot_hold_as_they_are() {
    let claude =
        "---\nname: reviewer\ndescription: Review\nmemory: project\nmaxTurns: 7\n---\nReview it.\n";
    let toml =
        "name = \"reviewer\"\ndescription = \"Review\"\ndeveloper_instructions = \"Review it.\"\n";
    for output in ["zed", "devin", "zoocode", "deepseek"] {
        for (source, own, path, text) in [
            (
                "claude",
                "CLAUDE.md",
                ".claude/agents/team/reviewer.md",
                claude,
            ),
            // The file name is not the agent's.
            ("claude", "CLAUDE.md", ".claude/agents/second.md", claude),
            (
                "copilot",
                ".github/copilot-instructions.md",
                ".github/agents/team/r.agent.md",
                claude,
            ),
            ("codex", "AGENTS.md", ".codex/agents/team/r.toml", toml),
        ] {
            let dir = project(&[(own, "Hello.\n"), (path, text)]);
            let args = ["migrate", "--source", source, "--output", output];
            run(dir.path(), &[&args[..], &["--dry-run"]].concat())
                .success()
                .stdout(names(path).not());
            run(dir.path(), &args).success();
            assert_eq!(read(dir.path(), path), text, "{source} to {output}");
        }
    }
    // An output that holds agents gets them, and the source's leave.
    let dir = project(&[
        ("CLAUDE.md", "Hello.\n"),
        (".claude/agents/team/reviewer.md", claude),
    ]);
    run(
        dir.path(),
        &["migrate", "--source", "claude", "--output", "grok"],
    )
    .success();
    assert!(!dir.path().join(".claude/agents").exists());
    assert!(dir.path().join(".cursor/agents/reviewer.md").exists());
}

// ===== remove =====

#[test]
fn test_remove_keeps_files_written_by_hand() {
    let source = "Source.\n\n## Rule: ts\n<!-- activation: glob **/*.ts -->\nStrict.\n\n\
                  ## Skill: ship\n<!-- description: Ship -->\nShip it.\n\n\
                  ## Agent: reviewer\n<!-- description: Review -->\nReview it.\n";
    for (tool, files) in [
        (
            "claude",
            &[
                "CLAUDE.md",
                ".claude/rules/ts.md",
                ".claude/skills/ship/SKILL.md",
                ".claude/agents/reviewer.md",
            ][..],
        ),
        (
            "grok",
            &[
                ".cursor/rules/general.mdc",
                ".cursor/rules/ts.mdc",
                ".cursor/skills/ship/SKILL.md",
            ],
        ),
        ("gemini", &["GEMINI.md", ".gemini/skills/ship/SKILL.md"]),
        (
            "copilot",
            &[
                ".github/copilot-instructions.md",
                ".github/instructions/ts.instructions.md",
            ],
        ),
        (
            "kiro",
            &[".kiro/steering/general.md", ".kiro/steering/ts.md"],
        ),
    ] {
        let dir = project(&[("AGENTS.md", source)]);
        let root = dir.path();
        for file in files {
            write(
                root,
                file,
                b"---\nname: mine\ndescription: Mine\n---\nBy hand.\n",
            );
        }
        let before = snapshot(root);
        let mut shown = run(root, &["remove", tool]).success();
        for file in files {
            shown = shown.stdout(names(file));
        }
        shown
            .stdout(predicate::str::contains("Kept"))
            .stdout(predicate::str::contains("removed").not());
        assert_eq!(snapshot(root), before, "{tool}");
    }
}

#[test]
fn test_remove_deletes_what_sync_wrote_and_keeps_what_was_edited() {
    let dir = project(&[
        (
            "AGENTS.md",
            "Source.\n\n## Rule: ts\n<!-- activation: glob **/*.ts -->\nStrict.\n\n\
             ## Skill: ship\n<!-- description: Ship -->\nShip it.\n",
        ),
        (".claude/", ""),
    ]);
    let root = dir.path();
    run(root, &["sync"]).success();
    write(root, "CLAUDE.md", b"Source.\n\nMy own note.\n");
    // CRLF line ends are not an edit.
    let rule = read(root, ".claude/rules/ts.md").replace('\n', "\r\n");
    write(root, ".claude/rules/ts.md", rule.as_bytes());
    run(root, &["remove", "claude"])
        .success()
        .stdout(predicate::str::contains("Kept"));
    assert_eq!(read(root, "CLAUDE.md"), "Source.\n\nMy own note.\n");
    assert!(!root.join(".claude").exists());
}

// ===== Secrets in what is printed =====

const SECRET: &str = "fakeValue123";

fn shows_no_secret(root: &Path, args: &[&str]) -> String {
    let output = Command::cargo_bin("conforme")
        .unwrap()
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!shown.contains(SECRET), "{args:?}: {shown}");
    shown
}

#[test]
fn test_previews_hide_secrets() {
    let server = |fields: &str| format!("{{\"mcpServers\": {{\"api\": {{{fields}}}}}}}\n");
    for fields in [
        r#""command": "npx", "env": {"API_KEY": "fakeValue123"}"#,
        r#""command": "npx", "args": ["--token", "fakeValue123="]"#,
        r#""command": "npx", "args": ["--api-key=fakeValue123"]"#,
        r#""command": "npx", "env": {"DB": "postgres://me:fakeValue123@h/db"}"#,
        r#""type": "http", "url": "https://h.dev/mcp?token=fakeValue123""#,
        r#""type": "http", "url": "https://h.dev", "headers": {"Authorization": "Bearer fakeValue123"}"#,
    ] {
        let dir = project(&[
            ("CLAUDE.md", "Hello.\n"),
            (".mcp.json", &server(fields)),
            (".cursor/mcp.json", "{}\n"),
            (".codex/config.toml", "model = \"x\"\n"),
            (".vibe/config.toml", "model = \"x\"\n"),
            (".gemini/settings.json", "{}\n"),
            (".opencode/opencode.json", "{}\n"),
            (".zed/settings.json", "{}\n"),
        ]);
        for args in [
            &["diff", "--from", "claude"][..],
            &["sync", "--from", "claude", "--dry-run"],
        ] {
            let shown = shows_no_secret(dir.path(), args);
            assert!(shown.contains("<redacted>"), "{args:?} {fields}: {shown}");
            assert!(shown.contains("\"api\""), "{shown}");
        }
    }
}

#[test]
fn test_diff_hides_a_secret_only_the_target_holds() {
    let dir = project(&[
        ("CLAUDE.md", "Hello.\n"),
        (
            ".mcp.json",
            "{\"mcpServers\": {\"api\": {\"command\": \"npx\"}}}\n",
        ),
        (
            ".cursor/mcp.json",
            "{\"mcpServers\": {\"old\": {\"command\": \"npx\", \"env\": {\"TOKEN\": \"fakeValue123\"}}}}\n",
        ),
    ]);
    let shown = shows_no_secret(dir.path(), &["diff", "--from", "claude"]);
    assert!(shown.contains("<redacted>"), "{shown}");
}

#[test]
fn test_errors_and_warnings_hide_secrets() {
    // A TOML error quotes the line it stops at.
    let broken = "[mcp_servers.api.env]\nAPI_KEY = \"fakeValue123\n";
    for file in [".codex/config.toml", ".vibe/config.toml"] {
        let dir = project(&[
            (
                "AGENTS.md",
                "Hello.\n\n## MCP: api\n<!-- command: npx -->\n",
            ),
            (file, broken),
        ]);
        let shown = shows_no_secret(dir.path(), &["sync"]);
        assert!(shown.contains("line 2"), "{shown}");
        let source = if file.contains("codex") {
            "codex"
        } else {
            "vibe"
        };
        let shown = shows_no_secret(dir.path(), &["sync", "--from", source]);
        assert!(shown.contains("line 2"), "{shown}");
    }
    // A default a tool drops is the credential itself.
    let dir = project(&[
        (
            "AGENTS.md",
            "Hello.\n\n## MCP: api\n<!-- command: npx -->\n<!-- env: API_KEY=${API_KEY:-fakeValue123} -->\n",
        ),
        (".cursor/", ""),
        (".opencode/", ""),
    ]);
    let shown = shows_no_secret(dir.path(), &["sync"]);
    assert!(shown.contains("loses its default"), "{shown}");
}

// ===== Stale instructions =====

#[test]
fn test_instructions_the_source_dropped_are_out_of_sync() {
    let skill = "## Skill: ship\n<!-- description: Ship -->\nShip it.\n";
    for (tool, marker, file) in [
        ("Claude Code", ".claude/", "CLAUDE.md"),
        ("Claude Code", ".claude/CLAUDE.md", ".claude/CLAUDE.md"),
        ("Gemini CLI", ".gemini/", "GEMINI.md"),
        (
            "GitHub Copilot",
            ".github/instructions/",
            ".github/copilot-instructions.md",
        ),
        ("Zed", ".zed/", ".rules"),
    ] {
        let dir = project(&[
            ("AGENTS.md", &format!("Obsolete.\n\n{skill}")),
            (marker, ""),
        ]);
        let root = dir.path();
        run(root, &["sync"]).success();
        run(root, &["check"]).success();
        write(root, "AGENTS.md", skill.as_bytes());
        run(root, &["sync"])
            .success()
            .stderr(names(file))
            .stdout(predicate::str::contains("already in sync").not());
        // It may be the user's: named, never deleted.
        assert!(read(root, file).contains("Obsolete."), "{tool}");
        run(root, &["check"])
            .failure()
            .stdout(names(file))
            .stdout(predicate::str::contains("to fix").not());
        run(root, &["diff"])
            .success()
            .stdout(names(file))
            .stdout(predicate::str::contains("All configs in sync").not());
        run(root, &["status"])
            .success()
            .stdout(predicate::str::contains("Out of sync"));
        fs::remove_file(root.join(file)).unwrap();
        run(root, &["check"]).success();
        run(root, &["diff"])
            .success()
            .stdout(predicate::str::contains("All configs in sync"));
    }
}

#[test]
fn test_an_instruction_file_that_holds_nothing_stale_is_in_sync() {
    let skill = "## Skill: ship\n<!-- description: Ship -->\nShip it.\n";
    for text in ["", "\n", "@AGENTS.md\n"] {
        let dir = project(&[("AGENTS.md", skill), ("CLAUDE.md", text), (".claude/", "")]);
        run(dir.path(), &["sync"]).success();
        run(dir.path(), &["check"]).success();
        assert_eq!(read(dir.path(), "CLAUDE.md"), text);
    }
    // Kilo Code reads CLAUDE.md itself: it is the source.
    let dir = project(&[
        (
            "CLAUDE.md",
            "## Rule: ts\n<!-- activation: glob **/*.ts -->\nStrict.\n",
        ),
        (".kilo/", ""),
        (".conformerc.toml", "source = \"kilo\"\n"),
    ]);
    run(dir.path(), &["sync"]).success();
    run(dir.path(), &["check"]).success();
}

// ===== what a generated AGENTS.md replaces =====

#[test]
fn test_a_hand_written_agents_md_that_says_something_else_is_not_replaced() {
    // The names alone were compared: the text of the section was lost.
    for (section, file, text) in [
        (
            "## Skill: ship\n\nOriginal steps.\n",
            ".claude/skills/ship/SKILL.md",
            "---\nname: ship\ndescription: Ship\n---\nOther steps.\n",
        ),
        (
            "## Agent: reviewer\n\nOriginal steps.\n",
            ".claude/agents/reviewer.md",
            "---\nname: reviewer\ndescription: Review\n---\nOther steps.\n",
        ),
        (
            "## MCP: docs\n<!-- url: https://original.example/mcp -->\n",
            ".mcp.json",
            r#"{"mcpServers": {"docs": {"type": "http", "url": "https://other.example/mcp"}}}"#,
        ),
    ] {
        for args in [
            &["sync", "--from", "claude"][..],
            &["migrate", "--source", "claude", "--output", "codex"],
        ] {
            let dir = project(&[
                ("AGENTS.md", &format!("Intro.\n\n{section}")),
                ("CLAUDE.md", "Intro.\n"),
                (file, text),
                (".cursor/", ""),
            ]);
            let before = snapshot(dir.path());
            run(dir.path(), args)
                .failure()
                .stderr(predicate::str::contains("nothing was changed"));
            assert_eq!(snapshot(dir.path()), before, "{file} {args:?}");
        }
    }
}

#[test]
fn test_a_hand_written_agents_md_the_source_covers_is_still_replaced() {
    let dir = project(&[
        (
            "AGENTS.md",
            "Intro.\n\n## Skill: ship\n\nThe steps.\n\n## MCP: docs\n<!-- url: https://docs.example/mcp -->\n<!-- headers: Authorization=Bearer ${TOKEN} -->\n",
        ),
        ("CLAUDE.md", "Intro.\n"),
        (".mcp.json", "{}"),
        (".cursor/", ""),
    ]);
    run(dir.path(), &["sync"]).success();
    run(dir.path(), &["sync", "--from", "claude"]).success();
    assert!(read(dir.path(), "AGENTS.md").starts_with("<!-- Generated by conforme from claude"));
}

// ===== migrate =====

#[test]
fn test_migrate_carries_a_context_file_read_beside_agents_md() {
    // GEMINI.md was deleted, and its text was nowhere else.
    let dir = project(&[
        (
            ".gemini/settings.json",
            r#"{"context": {"fileName": ["AGENTS.md", "GEMINI.md"]}}"#,
        ),
        ("AGENTS.md", "Shared text.\n"),
        ("GEMINI.md", "Only for Gemini.\n"),
    ]);
    let root = dir.path();
    run(
        root,
        &["migrate", "--source", "gemini", "--output", "codex"],
    )
    .success();
    let agents_md = read(root, "AGENTS.md");
    assert!(agents_md.starts_with("Shared text.\n"), "{agents_md}");
    assert!(agents_md.contains("Only for Gemini."), "{agents_md}");
}

#[test]
fn test_migrate_adds_nothing_from_a_context_file_agents_md_covers() {
    for gemini in ["@AGENTS.md\n", "Shared\ntext.\n"] {
        let dir = project(&[
            (
                ".gemini/settings.json",
                r#"{"context": {"fileName": ["AGENTS.md", "GEMINI.md"]}}"#,
            ),
            ("AGENTS.md", "Shared text.\n"),
            ("GEMINI.md", gemini),
        ]);
        run(
            dir.path(),
            &["migrate", "--source", "gemini", "--output", "codex"],
        )
        .success();
        assert_eq!(read(dir.path(), "AGENTS.md"), "Shared text.\n");
    }
}

#[test]
fn test_migrate_keeps_an_agent_hidden_by_another_of_the_same_name() {
    // Grok Build has two agent directories: the terminal's own definition was
    // deleted, though only the Agents Window's was carried over.
    let agent = |text: &str| format!("---\nname: reviewer\ndescription: Review\n---\n{text}\n");
    let dir = project(&[
        (".cursor/agents/reviewer.md", &agent("In the window.")),
        (".grok/agents/reviewer.md", &agent("In the terminal.")),
        (".cursor/agents/same.md", "---\nname: same\n---\nSame.\n"),
        (".grok/agents/same.md", "---\nname: same\n---\nSame.\n"),
    ]);
    let root = dir.path();
    run(root, &["migrate", "--source", "grok", "--output", "claude"])
        .success()
        .stderr(names(".grok/agents/reviewer.md"));
    assert!(read(root, ".claude/agents/reviewer.md").contains("In the window."));
    assert!(read(root, ".grok/agents/reviewer.md").contains("In the terminal."));
    for carried in [
        ".cursor/agents/reviewer.md",
        ".cursor/agents/same.md",
        ".grok/agents/same.md",
    ] {
        assert!(!root.join(carried).exists(), "{carried}");
    }
}

#[test]
fn test_migrate_keeps_an_agent_its_tool_turns_off() {
    // It is not carried over, being off: deleting it would lose it.
    let agent =
        |name: &str, more: &str| format!("---\ndescription: {name}\n{more}---\nText of {name}.\n");
    for (tool, dir, key) in [
        ("opencode", ".opencode", "disabled"),
        ("kilo", ".kilo", "disable"),
    ] {
        let off = format!("{dir}/agents/off.md");
        let on = format!("{dir}/agents/on.md");
        let dir = project(&[
            (&on, &agent("on", "")),
            (&off, &agent("off", &format!("{key}: true\n"))),
        ]);
        let root = dir.path();
        run(root, &["migrate", "--source", tool, "--output", "claude"])
            .success()
            .stderr(names(&off).and(names("may delete it")));
        assert!(root.join(".claude/agents/on.md").exists(), "{tool}");
        assert!(!root.join(".claude/agents/off.md").exists(), "{tool}");
        assert!(!root.join(&on).exists(), "{tool}");
        assert!(read(root, &off).contains("Text of off."), "{tool}");
    }
}

#[test]
fn test_migrate_keeps_notes_named_like_an_agent_found_elsewhere() {
    // The notes are no agent, but they sit where conforme would write one.
    let dir = project(&[
        (
            ".claude/agents/team/r.md",
            "---\nname: reviewer\ndescription: Review\n---\nReview.\n",
        ),
        (".claude/agents/reviewer.md", "Notes on the reviewer.\n"),
    ]);
    let root = dir.path();
    let migrate = ["migrate", "--source", "claude", "--output", "grok"];
    run(root, &[&migrate[..], &["--dry-run"]].concat())
        .success()
        .stdout(names(".claude/agents/reviewer.md").not());
    run(root, &migrate).success();
    assert_eq!(
        read(root, ".claude/agents/reviewer.md"),
        "Notes on the reviewer.\n"
    );
    assert!(!root.join(".claude/agents/team/r.md").exists());
}

// ===== remove =====

#[test]
fn test_remove_keeps_the_codex_settings_of_a_skill_written_by_hand() {
    let dir = project(&[
        (
            "AGENTS.md",
            "Intro.\n\n## Skill: ship\n<!-- description: Ship -->\n\nThe steps.\n",
        ),
        (".codex/", ""),
        (
            ".agents/skills/ship/SKILL.md",
            "---\nname: ship\ndescription: Ship\n---\nThe steps.\n",
        ),
        (
            ".agents/skills/ship/agents/openai.yaml",
            "interface:\n  display_name: Mine\n",
        ),
    ]);
    let root = dir.path();
    run(root, &["sync"]).success();
    run(root, &["remove", "codex"])
        .success()
        .stdout(names(".agents/skills/ship/agents/openai.yaml"));
    assert!(read(root, ".agents/skills/ship/agents/openai.yaml").contains("display_name: Mine"));
    assert!(!root.join(".agents/skills/ship/SKILL.md").exists());
}

// ===== bundled scripts =====

#[cfg(unix)]
#[test]
fn test_the_script_of_a_skill_can_still_be_run_in_its_copies() {
    use std::os::unix::fs::PermissionsExt;
    let runs = |path: std::path::PathBuf| {
        fs::metadata(path).unwrap().permissions().mode() & 0o111 == 0o111
    };
    let dir = project(&[
        ("CLAUDE.md", "Intro.\n"),
        (
            ".claude/skills/ship/SKILL.md",
            "---\nname: ship\ndescription: Ship\n---\nRun `scripts/ship.sh`.\n",
        ),
        (
            ".claude/skills/ship/scripts/ship.sh",
            "#!/bin/sh\necho ok\n",
        ),
        (".claude/skills/ship/notes.txt", "Notes.\n"),
        // A copy an earlier version wrote.
        (
            ".cursor/skills/ship/scripts/ship.sh",
            "#!/bin/sh\necho ok\n",
        ),
        (".codex/", ""),
    ]);
    let root = dir.path();
    let script = root.join(".claude/skills/ship/scripts/ship.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    run(root, &["sync", "--from", "claude"]).success();
    for copy in [".agents/skills/ship", ".cursor/skills/ship"] {
        assert!(runs(root.join(copy).join("scripts/ship.sh")), "{copy}");
        assert!(!runs(root.join(copy).join("notes.txt")), "{copy}");
    }
    // `migrate` deletes the original: the copy is all that is left.
    run(root, &["migrate", "--source", "claude", "--output", "kiro"]).success();
    assert!(!script.exists());
    assert!(runs(root.join(".kiro/skills/ship/scripts/ship.sh")));
}
