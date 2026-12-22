use anyhow::{bail, Context, Result};
use notify::{RecursiveMode, Watcher};
use notify_debouncer_mini::new_debouncer;
use owo_colors::OwoColorize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use crate::adapters;
use crate::project_config::ProjectConfig;

/// The project root as the watcher reports event paths: absolute, links
/// resolved (FSEvents reports `/private/tmp/p` for `-C /tmp/p` or `-C .`), so
/// they can be compared with the watched paths.
fn watch_root(project_root: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(project_root)
        .with_context(|| format!("failed to resolve {}", project_root.display()))
}

/// Run the `watch` command — watch source files and auto-sync on changes.
pub fn run_watch(project_root: &Path, only: Option<&[String]>, verbose: bool) -> Result<()> {
    let project_root = &watch_root(project_root)?;
    let project_cfg = ProjectConfig::load(project_root)?;

    // Determine what paths to watch based on the source
    let relevant = get_watch_paths(project_root, &project_cfg)?;

    if project_cfg.source.is_none() && !project_root.join("AGENTS.md").exists() {
        bail!(
            "No source paths to watch. Configure a source in .conformerc.toml or create AGENTS.md."
        );
    }

    println!("{} Watching for changes...", ">".cyan());
    for path in &relevant {
        println!(
            "  {} {}",
            "watching".dimmed(),
            path.strip_prefix(project_root).unwrap_or(path).display()
        );
    }
    println!("  Press Ctrl+C to stop.\n");

    let (tx, rx) = mpsc::channel();

    let mut debouncer = new_debouncer(Duration::from_millis(500), tx)?;
    let mut watched = HashSet::new();
    add_watches(
        debouncer.watcher(),
        &watch_plan(project_root, &relevant),
        &mut watched,
    );

    // Each sync reads `.conformerc.toml` again (no `--from`), so an edit
    // to it (a new source, `exclude`) applies from the next change on.
    let sync = || {
        crate::sync::run_sync(project_root, false, only, None, false, verbose)
            .map_err(|e| eprintln!("{} Sync failed: {e:#}", "!".red()))
            .ok();
    };

    // Initial sync
    sync();
    let mut last = fingerprint(&relevant);

    // Watch loop
    loop {
        match rx.recv() {
            Ok(Ok(events)) => {
                let relevant_now = match ProjectConfig::load(project_root)
                    .and_then(|cfg| get_watch_paths(project_root, &cfg))
                {
                    Ok(paths) => paths,
                    Err(e) => {
                        eprintln!("{} {e:#}", "!".red());
                        continue;
                    }
                };
                // A watched path that disappeared is watched again once it
                // is back; a directory created since is watched from now on.
                for path in forget_missing(&mut watched) {
                    debouncer.watcher().unwatch(&path).ok();
                }
                add_watches(
                    debouncer.watcher(),
                    &watch_plan(project_root, &relevant_now),
                    &mut watched,
                );

                let touched = events.iter().any(|e| {
                    !is_noise(&e.path)
                        && (is_relevant(&e.path, &relevant_now)
                            || (e.path.is_dir()
                                && relevant_now.iter().any(|p| p.starts_with(&e.path))))
                });
                // Only a change of content syncs: the sync's own write of
                // AGENTS.md, or a file saved unchanged, does not.
                let now = fingerprint(&relevant_now);
                if touched && now != last {
                    println!("\n{} Change detected, syncing...", ">".cyan());
                    sync();
                    last = synced_fingerprint(now, &fingerprint(&relevant_now), project_root);
                }
            }
            Ok(Err(errors)) => {
                eprintln!("{} Watch error: {}", "!".red(), errors);
            }
            Err(e) => {
                eprintln!("{} Channel error: {}", "!".red(), e);
                break;
            }
        }
    }

    Ok(())
}

fn add_watches(
    watcher: &mut dyn Watcher,
    plan: &[(PathBuf, RecursiveMode)],
    watched: &mut HashSet<(PathBuf, bool)>,
) {
    for (path, mode) in plan {
        let key = (path.clone(), *mode == RecursiveMode::Recursive);
        if watched.contains(&key) {
            continue;
        }
        if watcher.watch(path, *mode).is_ok() {
            watched.insert(key);
        }
    }
}

/// Drop the watched paths that no longer exist, so the next plan watches them
/// again when they come back; returns them, to unwatch.
fn forget_missing(watched: &mut HashSet<(PathBuf, bool)>) -> Vec<PathBuf> {
    let mut gone: Vec<PathBuf> = watched
        .iter()
        .filter(|(path, _)| !path.exists())
        .map(|(path, _)| path.clone())
        .collect();
    watched.retain(|(path, _)| path.exists());
    gone.sort();
    gone.dedup();
    gone
}

/// The content of every file under the relevant paths (directories walked
/// without following links), to tell a real change from an event alone.
fn fingerprint(relevant: &[PathBuf]) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut stack: Vec<PathBuf> = relevant.to_vec();
    while let Some(path) = stack.pop() {
        if adapters::is_real_dir(&path) {
            if let Ok(entries) = std::fs::read_dir(&path) {
                stack.extend(entries.filter_map(|e| e.ok()).map(|e| e.path()));
            }
        } else if path.is_file() && !is_noise(&path) {
            if let Ok(content) = std::fs::read(&path) {
                files.insert(path, content);
            }
        }
    }
    files
}

/// What a sync leaves as "already synced": the content it started from
/// (`before`), so an edit saved while it ran still differs and syncs when
/// its event arrives — except the AGENTS.md the sync itself generates, taken
/// as it is afterwards (`after`): its own write is not a change to sync.
fn synced_fingerprint(
    mut before: std::collections::BTreeMap<PathBuf, Vec<u8>>,
    after: &std::collections::BTreeMap<PathBuf, Vec<u8>>,
    project_root: &Path,
) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let agents_md = project_root.join("AGENTS.md");
    if let Some(content) = after.get(&agents_md) {
        let generated = std::str::from_utf8(content)
            .is_ok_and(|text| crate::markdown::generated_from(text).is_some());
        if generated {
            before.insert(agents_md, content.clone());
        }
    }
    before
}

/// An event concerns the source when it is inside a relevant path.
fn is_relevant(event: &Path, relevant: &[PathBuf]) -> bool {
    relevant.iter().any(|path| event.starts_with(path))
}

/// How to watch the relevant paths: an existing directory recursively; a file
/// (editors save by replacing it) or a path that does not exist yet through
/// its nearest existing parent directory, not recursively — a whole `.claude/`
/// or `.github/` tree is never watched just to see one file appear.
fn watch_plan(project_root: &Path, relevant: &[PathBuf]) -> Vec<(PathBuf, RecursiveMode)> {
    let mut plan: Vec<(PathBuf, RecursiveMode)> = Vec::new();
    let mut push = |entry: (PathBuf, RecursiveMode)| {
        if !plan.contains(&entry) {
            plan.push(entry);
        }
    };
    for path in relevant {
        if path.is_dir() {
            push((path.clone(), RecursiveMode::Recursive));
            continue;
        }
        let parent = path
            .ancestors()
            .skip(1)
            .find(|a| a.is_dir() && a.starts_with(project_root))
            .unwrap_or(project_root);
        push((parent.to_path_buf(), RecursiveMode::NonRecursive));
    }
    plan
}

/// Files that change without the configuration changing: Finder metadata and
/// editor swap or backup files. Other dot-files (`.mcp.json`, `.rules`,
/// `.windsurfrules`) are real sources and must trigger a sync.
fn is_noise(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy()) else {
        return false;
    };
    name == ".DS_Store"
        || name.starts_with(".#")
        || name.ends_with('~')
        || name.ends_with(".swp")
        || name.ends_with(".swx")
        || name.ends_with(".tmp")
}

/// Every location a source tool's `read()` may load, whether or not it exists
/// yet: a file created later must trigger a sync too.
pub(crate) fn source_locations(id: &str) -> &'static [&'static str] {
    match id {
        "claude" => &[
            "CLAUDE.md",
            ".claude/CLAUDE.md",
            "AGENTS.md",
            ".claude/AGENTS.md",
            ".claude/rules",
            ".claude/skills",
            ".claude/commands",
            ".claude/agents",
            ".claude/settings.json",
            ".mcp.json",
        ],
        "grok" => &[
            ".cursor/rules",
            ".cursor/skills",
            ".cursor/agents",
            ".grok/agents",
            ".cursor/mcp.json",
            ".cursorrules",
        ],
        "devin" => &[
            ".devin/rules",
            ".devin/skills",
            ".devin/global_rules.md",
            ".devin/mcp_config.json",
            ".windsurf/rules",
            ".windsurf/skills",
            ".windsurf/global_rules.md",
            ".windsurfrules",
        ],
        "copilot" => &[
            ".github/copilot-instructions.md",
            ".github/instructions",
            ".github/skills",
            ".github/agents",
            ".vscode/mcp.json",
            ".github/mcp.json",
            ".mcp.json",
            ".copilot/skills",
            ".copilot/mcp-config.json",
            ".github/copilot/settings.json",
        ],
        "codex" => &[
            "AGENTS.md",
            ".agents/skills",
            ".agents/plugins/marketplace.json",
            ".codex",
        ],
        "opencode" => &[
            "AGENTS.md",
            "CLAUDE.md",
            "opencode.json",
            "opencode.jsonc",
            ".opencode/opencode.json",
            ".opencode/opencode.jsonc",
            ".opencode/skills",
            ".opencode/skill",
            ".opencode/agents",
            ".opencode/agent",
        ],
        "zoocode" => &[".roo/rules", ".roo/skills", ".roo/mcp.json", ".roorules"],
        "gemini" => &[
            "GEMINI.md",
            ".gemini/settings.json",
            ".gemini/skills",
            ".gemini/agents",
        ],
        "zed" => &[
            ".rules",
            ".cursorrules",
            ".windsurfrules",
            ".clinerules",
            ".github/copilot-instructions.md",
            "AGENT.md",
            "AGENTS.md",
            "CLAUDE.md",
            "GEMINI.md",
            ".agents/skills",
            ".zed/settings.json",
        ],
        "kiro" => &[
            ".kiro/steering",
            ".kiro/skills",
            ".kiro/agents",
            ".kiro/settings/mcp.json",
            ".agents/skills",
        ],
        "deepseek" => &["AGENTS.md", "CLAUDE.md", ".dsh/skills", ".agents/skills"],
        "vibe" => &[
            "AGENTS.md",
            ".vibe/skills",
            ".vibe/agents",
            ".vibe/prompts",
            ".vibe/plugins",
            ".vibe/config.toml",
            ".vibe/hooks.toml",
            ".agents/skills",
        ],
        "antigravity" => &[
            "AGENTS.md",
            "GEMINI.md",
            ".agents/rules",
            ".agents/skills",
            ".agents/agents",
            ".agents/plugins",
            ".agents/hooks.json",
            ".agents/mcp_config.json",
        ],
        "kilo" => &[
            "AGENTS.md",
            "CLAUDE.md",
            "CONTEXT.md",
            ".kilo/rules",
            ".kilo/skills",
            ".kilo/skill",
            ".kilo/agents",
            ".kilo/agent",
            ".kilo/kilo.json",
            ".kilo/kilo.jsonc",
            ".kilocode/rules",
            ".kilocode/skills",
            ".kilocode/skill",
            ".kilocode/agents",
            ".kilocode/agent",
            ".kilocode/kilo.json",
            ".kilocode/kilo.jsonc",
            ".kilocode/opencode.json",
            ".kilocode/opencode.jsonc",
            ".kilo/opencode.json",
            ".kilo/opencode.jsonc",
            "kilo.json",
            "kilo.jsonc",
            "opencode.json",
            "opencode.jsonc",
        ],
        _ => &[],
    }
}

/// The paths whose changes trigger a sync: every location the source reads
/// (see [`source_locations`]), its managed directories, the files it reads
/// in this project (`source_files`: Gemini's `context.fileName` files, …),
/// `.conformerc.toml`, and `AGENTS.md`.
fn get_watch_paths(project_root: &Path, project_cfg: &ProjectConfig) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !paths.contains(&path) {
            paths.push(path);
        }
    };

    if let Some(ref source_id) = project_cfg.source {
        let adapters = adapters::all_adapters();
        if let Some(adapter) = adapters.iter().find(|a| a.id() == source_id.as_str()) {
            for location in source_locations(adapter.id()) {
                push(project_root.join(location));
            }
            for dir in adapter.managed_directories(project_root) {
                push(dir.path);
            }
            for file in adapter.source_files(project_root) {
                push(file);
            }
        }
    }

    push(project_root.join("AGENTS.md"));
    push(project_root.join(".conformerc.toml"));
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn config(source: &str) -> ProjectConfig {
        ProjectConfig {
            source: Some(source.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn test_events_reported_under_the_resolved_root_are_relevant() {
        // The watcher reports resolved absolute paths; a root given as `.`,
        // relative or through a link (`/tmp` on macOS) must still match.
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("project")).unwrap();
        std::fs::write(dir.path().join("project").join("AGENTS.md"), "# A\n").unwrap();
        let unresolved = dir.path().join("project").join("..").join("project");
        let event = std::fs::canonicalize(dir.path().join("project").join("AGENTS.md")).unwrap();

        let root = watch_root(&unresolved).unwrap();
        let paths = get_watch_paths(&root, &ProjectConfig::default()).unwrap();
        assert!(is_relevant(&event, &paths), "{paths:?}");
    }

    #[test]
    fn test_codex_source_watches_config_directory() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".codex")).unwrap();

        let paths = get_watch_paths(root, &config("codex")).unwrap();

        // The config directory (editors replace config.toml atomically), the
        // shared skills root Codex reads, and AGENTS.md.
        for path in [".codex", ".agents/skills", "AGENTS.md"] {
            assert!(paths.contains(&root.join(path)), "{path}: {paths:?}");
        }
        let plan = watch_plan(root, &paths);
        assert!(plan.contains(&(root.join(".codex"), RecursiveMode::Recursive)));
    }

    /// Every file a source reads is watched, including those that do not
    /// exist when `watch` starts.
    #[test]
    fn test_every_source_read_location_is_watched() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        for (source, path) in [
            ("claude", ".claude/AGENTS.md"),
            ("claude", ".claude/commands"),
            ("gemini", ".gemini/settings.json"),
            ("devin", ".devin/global_rules.md"),
            ("devin", ".windsurfrules"),
            ("opencode", ".opencode/agent"),
            ("opencode", "CLAUDE.md"),
            ("kiro", ".agents/skills"),
            ("kilo", "CLAUDE.md"),
            ("zoocode", ".roorules"),
            ("deepseek", ".agents/skills"),
            ("opencode", ".opencode/opencode.json"),
            ("kilo", ".kilo/rules"),
            ("kilo", "opencode.json"),
            ("grok", ".cursorrules"),
            ("kilo", ".kilo/opencode.jsonc"),
            ("copilot", ".github/mcp.json"),
            ("copilot", ".mcp.json"),
            ("copilot", ".copilot/skills"),
            ("copilot", ".copilot/mcp-config.json"),
            ("grok", ".grok/agents"),
            ("zed", ".cursorrules"),
            ("zed", "AGENT.md"),
        ] {
            let paths = get_watch_paths(root, &config(source)).unwrap();
            assert!(
                paths.contains(&root.join(path)),
                "{source} {path}: {paths:?}"
            );
        }
    }

    #[test]
    fn test_gemini_context_files_are_watched() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".gemini")).unwrap();
        std::fs::write(
            root.join(".gemini/settings.json"),
            r#"{"context": {"fileName": "CONTEXT.md"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("CONTEXT.md"), "Instr.\n").unwrap();

        let paths = get_watch_paths(root, &config("gemini")).unwrap();

        assert!(paths.contains(&root.join("CONTEXT.md")), "{paths:?}");
    }

    /// A missing path is watched through its nearest existing parent, never
    /// by watching a whole tree recursively.
    #[test]
    fn test_missing_paths_are_watched_through_their_parent() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".opencode")).unwrap();

        let plan = watch_plan(
            root,
            &[root.join(".opencode/agent"), root.join("AGENTS.md")],
        );

        assert_eq!(
            plan,
            vec![
                (root.join(".opencode"), RecursiveMode::NonRecursive),
                (root.to_path_buf(), RecursiveMode::NonRecursive),
            ]
        );
    }

    #[test]
    fn test_events_outside_the_source_are_ignored() {
        let root = Path::new("/p");
        let relevant = vec![root.join(".claude/rules"), root.join("CLAUDE.md")];
        assert!(is_relevant(&root.join(".claude/rules/ts.md"), &relevant));
        // An ancestor (`.claude/` touched by `.claude/settings.local.json`) is
        // not a change to the source.
        assert!(!is_relevant(&root.join(".claude"), &relevant));
        assert!(!is_relevant(root, &relevant));
        assert!(!is_relevant(&root.join("src/main.rs"), &relevant));
        assert!(!is_relevant(&root.join(".cursor/rules/ts.mdc"), &relevant));
    }

    #[test]
    fn test_synced_fingerprint_keeps_mid_sync_edits_but_not_the_generated_agents_md() {
        let root = Path::new("/p");
        let (claude, agents) = (root.join("CLAUDE.md"), root.join("AGENTS.md"));
        let generated = |body: &str| {
            format!("{}\n\n{body}", crate::markdown::generated_marker("claude")).into_bytes()
        };
        let map = |claude_text: &str, agents_text: Vec<u8>| {
            std::collections::BTreeMap::from([
                (claude.clone(), claude_text.as_bytes().to_vec()),
                (agents.clone(), agents_text),
            ])
        };

        // The sync rewrote the generated AGENTS.md and nothing else changed:
        // its event must not sync again.
        let before = map("one", generated("old"));
        let after = map("one", generated("one"));
        assert_eq!(synced_fingerprint(before, &after, root), after);

        // CLAUDE.md was saved again while the sync ran: still a change.
        let before = map("one", generated("old"));
        let after = map("two", generated("one"));
        let synced = synced_fingerprint(before, &after, root);
        assert_ne!(synced, after);
        assert_eq!(synced[&agents], after[&agents]);

        // A hand-written AGENTS.md is the source, never the sync's write.
        let before = map("one", b"# Mine".to_vec());
        let after = map("one", b"# Mine, edited".to_vec());
        assert_ne!(synced_fingerprint(before, &after, root), after);
    }

    #[test]
    fn test_dot_files_are_not_noise() {
        assert!(!is_noise(Path::new("/p/.mcp.json")));
        assert!(!is_noise(Path::new("/p/.rules")));
        assert!(is_noise(Path::new("/p/.DS_Store")));
        assert!(is_noise(Path::new("/p/.CLAUDE.md.swp")));
        assert!(is_noise(Path::new("/p/CLAUDE.md~")));
    }

    #[test]
    fn test_watch_fingerprint_follows_content() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".claude/rules")).unwrap();
        std::fs::write(root.join(".claude/rules/a.md"), "A").unwrap();
        std::fs::write(root.join("CLAUDE.md"), "x").unwrap();
        let relevant = vec![root.join(".claude/rules"), root.join("CLAUDE.md")];
        let first = fingerprint(&relevant);
        assert_eq!(first, fingerprint(&relevant));
        std::fs::write(root.join("CLAUDE.md"), "x").unwrap();
        assert_eq!(first, fingerprint(&relevant));
        std::fs::write(root.join(".claude/rules/a.md"), "B").unwrap();
        assert_ne!(first, fingerprint(&relevant));
    }

    #[test]
    fn test_watch_forgets_paths_that_disappeared() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".claude/rules")).unwrap();
        let mut watched = HashSet::from([
            (root.join(".claude/rules"), true),
            (root.to_path_buf(), false),
        ]);
        std::fs::remove_dir(root.join(".claude/rules")).unwrap();
        assert_eq!(
            forget_missing(&mut watched),
            vec![root.join(".claude/rules")]
        );
        assert_eq!(watched, HashSet::from([(root.to_path_buf(), false)]));
    }
}
