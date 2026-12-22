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
