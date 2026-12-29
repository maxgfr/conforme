use anyhow::{bail, Context, Result};
use owo_colors::OwoColorize;
use similar::{ChangeTag, TextDiff};
use std::path::Path;

use crate::adapters::contents_match;
use crate::adapters::{self, AiToolAdapter};
use crate::cli::AddTarget;
use crate::config::NormalizedConfig;
use crate::detect;
use crate::markdown;
use crate::project_config::{check_renamed_ids, ProjectConfig};
use crate::redact::Redactor;
use crate::validate;

fn find_adapter(id: &str) -> Option<Box<dyn AiToolAdapter>> {
    adapters::all_adapters().into_iter().find(|a| a.id() == id)
}

/// Whether `path` is one of `dirs`, spelled alike or reached through a
/// symbolic link (`.cursor/skills -> ../.claude/skills`).
fn is_one_of(path: &Path, dirs: &[std::path::PathBuf]) -> bool {
    if dirs.iter().any(|dir| dir == path) {
        return true;
    }
    let Ok(canonical) = std::fs::canonicalize(path) else {
        return false;
    };
    dirs.iter()
        .any(|dir| std::fs::canonicalize(dir).is_ok_and(|dir| dir == canonical))
}

/// The config a target tool is generated from. When the target writes skills
/// into a directory the source tool reads its own skills from
/// (`.agents/skills/` is shared by Codex and Zed), that directory is
/// left to the source: the target would add flat copies of the source's
/// nested skills there, which the source would then load twice.
fn target_config<'a>(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &'a NormalizedConfig,
) -> std::borrow::Cow<'a, NormalizedConfig> {
    let skills_dirs = |adapter: &dyn AiToolAdapter| -> Vec<std::path::PathBuf> {
        adapter
            .managed_directories(project_root)
            .into_iter()
            .filter(|d| d.kind == adapters::ManagedKind::Skills && d.superseded_by.is_none())
            .map(|d| d.path)
            .collect()
    };
    // The plugins the target cannot hold as bundles become its own items
    // first, so a plugin's skills are left to the source like the others.
    let config: std::borrow::Cow<'a, NormalizedConfig> = if config.plugins.is_empty() {
        std::borrow::Cow::Borrowed(config)
    } else {
        match crate::plugins::flatten_for(config, target.plugin_shape()) {
            Ok((flat, _)) => std::borrow::Cow::Owned(flat),
            Err(_) => std::borrow::Cow::Borrowed(config),
        }
    };
    let config = match without_hooks_it_reads(source_id, target, &config) {
        std::borrow::Cow::Owned(without) => std::borrow::Cow::Owned(without),
        std::borrow::Cow::Borrowed(_) => config,
    };
    let Some(source) = find_adapter(source_id) else {
        return config;
    };
    // The source's skills roots, plus a fallback root it reads (DeepSeek's
    // `.agents/skills` when `.dsh/skills` is empty).
    let mut source_dirs = skills_dirs(source.as_ref());
    source_dirs.extend(source.source_files(project_root));
    if skills_dirs(target)
        .iter()
        .any(|d| is_one_of(d, &source_dirs))
    {
        let mut stripped = config.into_owned();
        stripped.skills.clear();
        std::borrow::Cow::Owned(stripped)
    } else {
        config
    }
}

/// `config` without its hooks for a target that runs the source's own: Copilot
/// CLI reads Claude Code's `.claude/settings.json` hooks itself, and a copy in
/// its own settings would run each hook twice.
fn without_hooks_it_reads<'a>(
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &'a NormalizedConfig,
) -> std::borrow::Cow<'a, NormalizedConfig> {
    if source_id == "claude" && target.id() == "copilot" && !config.hooks.is_empty() {
        let mut without = config.clone();
        without.hooks.clear();
        std::borrow::Cow::Owned(without)
    } else {
        std::borrow::Cow::Borrowed(config)
    }
}

/// A target's managed directories, minus those the source reads its own
/// config from (`.agents/skills` shared by Codex and Zed, DeepSeek's
/// fallback root): orphan cleanup there would delete the source's skills,
/// conforme's marker or not.
fn target_managed_dirs(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
) -> Vec<adapters::ManagedDir> {
    let source_dirs = source_locations(project_root, source_id);
    target
        .managed_directories(project_root)
        .into_iter()
        .filter(|dir| !is_one_of(&dir.path, &source_dirs))
        .collect()
}

/// Everything the source reads: its [`source_files`] and its managed
/// directories.
fn source_locations(project_root: &Path, source_id: &str) -> Vec<std::path::PathBuf> {
    let mut locations = source_files(project_root, source_id);
    if let Some(source) = find_adapter(source_id) {
        locations.extend(
            source
                .managed_directories(project_root)
                .into_iter()
                .map(|d| d.path),
        );
    }
    locations
}

/// The files the source holds for `config` — what it generates, which is
/// what it reads back, its settings files included — with its managed
/// directories and its [`source_files`], symbolic links resolved: what a
/// path that goes through a link is compared with (see [`LinkWalk`]). A
/// fallback location the source does not read in this project (Mistral
/// Vibe's `.agents/skills` when `.vibe/skills` holds skills) is not one.
fn source_read_paths(
    project_root: &Path,
    source_id: &str,
    config: &NormalizedConfig,
) -> Vec<std::path::PathBuf> {
    let mut paths = source_locations(project_root, source_id);
    if let Some(Ok(files)) = find_adapter(source_id).map(|a| a.generate(project_root, config)) {
        paths.extend(files.into_iter().map(|(path, _)| path));
    }
    let mut resolved: Vec<_> = paths.iter().map(|p| adapters::resolved_path(p)).collect();
    resolved.sort();
    resolved.dedup();
    resolved
}

/// Whether `path`, once its symbolic links are resolved, is one of `resolved`
/// (paths resolved likewise) or beneath one.
fn is_beneath(path: &Path, resolved: &[std::path::PathBuf]) -> bool {
    !resolved.is_empty() && {
        let real = adapters::resolved_path(path);
        resolved.iter().any(|location| real.starts_with(location))
    }
}

/// The symbolic links on the way to the files of a project, each directory
/// looked at once. A path that goes through one (`.cursor/skills ->
/// ../.claude/skills`, a skill folder or a single file linked likewise) names
/// a file that lives elsewhere: before it is written or deleted, where it
/// really is must be compared with what the source or another tool owns.
struct LinkWalk<'a> {
    project_root: &'a Path,
    links: std::collections::HashMap<std::path::PathBuf, bool>,
}

impl<'a> LinkWalk<'a> {
    fn new(project_root: &'a Path) -> Self {
        Self {
            project_root,
            links: std::collections::HashMap::new(),
        }
    }

    /// The outermost symbolic link among `path` and the directories leading
    /// to it below the project root, if any.
    fn first_link(&mut self, path: &Path) -> Option<std::path::PathBuf> {
        let relative = path.strip_prefix(self.project_root).ok()?;
        let mut current = self.project_root.to_path_buf();
        for part in relative.components() {
            current.push(part);
            let is_link = *self.links.entry(current.clone()).or_insert_with(|| {
                std::fs::symlink_metadata(&current).is_ok_and(|m| m.file_type().is_symlink())
            });
            if is_link {
                return Some(current);
            }
        }
        None
    }

    /// Every symbolic link among `path` and the directories leading to it
    /// below the project root, outermost first.
    fn links(&self, path: &Path) -> Vec<std::path::PathBuf> {
        let Ok(relative) = path.strip_prefix(self.project_root) else {
            return Vec::new();
        };
        let mut current = self.project_root.to_path_buf();
        let mut links = Vec::new();
        for part in relative.components() {
            current.push(part);
            if std::fs::symlink_metadata(&current).is_ok_and(|m| m.file_type().is_symlink()) {
                links.push(current.clone());
            }
        }
        links
    }

    /// Those of `paths` that go through a symbolic link, resolved: where the
    /// files a tool reaches through its links really are. A file spelled
    /// without any link may be one of them (`.claude/skills/x/SKILL.md` when
    /// `.agents/skills -> ../.claude/skills`); see [`is_beneath`].
    fn linked<'p>(
        &mut self,
        paths: impl Iterator<Item = &'p std::path::PathBuf>,
    ) -> Vec<std::path::PathBuf> {
        let mut resolved: Vec<_> = paths
            .filter(|path| self.first_link(path).is_some())
            .map(|path| adapters::resolved_path(path))
            .collect();
        resolved.sort();
        resolved.dedup();
        resolved
    }
}

/// What the source reads outside its own managed directories (see
/// [`AiToolAdapter::source_files`]); `AGENTS.md` itself when it is the source.
/// No target writes these, and `remove`/`migrate` never delete them.
pub(crate) fn source_files(project_root: &Path, source_id: &str) -> Vec<std::path::PathBuf> {
    let mut files = if source_id == "agents.md" {
        vec![project_root.join("AGENTS.md")]
    } else {
        find_adapter(source_id)
            .map(|source| source.source_files(project_root))
            .unwrap_or_default()
    };
    // A source file that is a symbolic link (`CLAUDE.md -> AGENTS.md`, Claude
    // Code the source) reads the file it points to: that one is the source's
    // as well.
    let linked: Vec<_> = files
        .iter()
        .filter_map(|file| link_target(project_root, file))
        .collect();
    for file in linked {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

/// [`source_files`], plus the files the source reads through a symbolic link
/// of its own (a skill folder or a rule file of the source that lives in
/// another tool's directory), named where they really are: those are the
/// source's too, and the tool whose directory they sit in must not rewrite
/// them. They are the links found in the source's managed directories (a
/// nested rule is read where it is, though written back flat) and the files
/// it holds for `config` that go through a link (a settings file).
fn source_files_for(
    project_root: &Path,
    source_id: &str,
    config: &NormalizedConfig,
) -> Vec<std::path::PathBuf> {
    let mut files = source_files(project_root, source_id);
    let Some(source) = find_adapter(source_id) else {
        return files;
    };
    let mut linked = Vec::new();
    if project_has_links(project_root) {
        for dir in source.managed_directories(project_root) {
            links_in(&dir.path, &mut linked);
        }
    }
    let mut walk = LinkWalk::new(project_root);
    if let Ok(generated) = source.generate(project_root, config) {
        linked.extend(
            generated
                .into_iter()
                .map(|(path, _)| path)
                .filter(|path| walk.first_link(path).is_some()),
        );
    }
    if linked.is_empty() {
        return files;
    }
    let Ok(root) = std::fs::canonicalize(project_root) else {
        return files;
    };
    for path in linked {
        if let Ok(relative) = adapters::resolved_path(&path).strip_prefix(&root) {
            let real = project_root.join(relative);
            if !files.contains(&real) {
                files.push(real);
            }
        }
    }
    files
}

/// The file whose content goes when `path` is removed: `path` itself, links
/// resolved, unless `path` is a link (removing it leaves its file in place).
fn removed_file_target(path: &Path) -> Option<std::path::PathBuf> {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    (!is_link).then(|| adapters::resolved_path(path))
}

/// The symbolic links directly in `project_root`, each with the file it
/// resolves to.
fn root_links(project_root: &Path) -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
    let Ok(entries) = std::fs::read_dir(project_root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()))
        .filter_map(|entry| {
            let link = entry.path();
            std::fs::canonicalize(&link)
                .ok()
                .map(|target| (link, target))
        })
        .collect()
}

/// The symbolic links in `dir`, at any depth, without following any.
fn links_in(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_symlink() => found.push(entry.path()),
            Ok(kind) if kind.is_dir() => links_in(&entry.path(), found),
            _ => {}
        }
    }
}

/// The file of the project a symbolic link resolves to, spelled under
/// `project_root`; `None` for anything but a link into the project.
fn link_target(project_root: &Path, path: &Path) -> Option<std::path::PathBuf> {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link {
        return None;
    }
    let resolved = std::fs::canonicalize(path).ok()?;
    let root = std::fs::canonicalize(project_root).ok()?;
    Some(project_root.join(resolved.strip_prefix(root).ok()?))
}

/// Whether `path` is one of the source's files: in `source_files` (or beneath
/// one that is a directory), or a symbolic link to one — a `CLAUDE.md`
/// linked to the `AGENTS.md` source is that source under another name, and
/// writing it would replace the source with one tool's share of it.
pub(crate) fn is_source_file(path: &Path, source_files: &[std::path::PathBuf]) -> bool {
    source_files.iter().any(|p| path.starts_with(p)) || is_link_into(path, source_files)
}

/// Whether `path` is a symbolic link into what `source_id` reads: one of its
/// files or its managed directories (`gitignore install` keeps such a link
/// tracked).
pub(crate) fn is_link_into_source(project_root: &Path, source_id: &str, path: &Path) -> bool {
    is_link_into(path, &source_locations(project_root, source_id))
}

/// Whether `path` is a symbolic link that resolves to one of `locations`, or
/// beneath one that is a directory.
fn is_link_into(path: &Path, locations: &[std::path::PathBuf]) -> bool {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    is_link
        && std::fs::canonicalize(path).is_ok_and(|resolved| {
            locations
                .iter()
                .any(|p| std::fs::canonicalize(p).is_ok_and(|p| resolved.starts_with(p)))
        })
}

/// The detected tools sync writes to: every tool but the source, filtered by
/// `only` (command line, else `.conformerc.toml`) and `exclude`. `check`,
/// `diff` and `status` use the same set, so an excluded tool is never
/// reported out of sync.
fn selected_targets<'a>(
    adapters: &'a [Box<dyn AiToolAdapter>],
    project_root: &Path,
    source_id: &str,
    only: Option<&[String]>,
    project_cfg: &ProjectConfig,
) -> Vec<&'a dyn AiToolAdapter> {
    let only = only
        .map(<[String]>::to_vec)
        .or_else(|| project_cfg.only.clone());
    adapters
        .iter()
        .map(|a| a.as_ref())
        .filter(|a| a.id() != source_id)
        .filter(|a| {
            only.as_ref()
                .is_none_or(|o| o.iter().any(|id| id == a.id()))
        })
        .filter(|a| {
            project_cfg
                .exclude
                .as_ref()
                .is_none_or(|e| !e.iter().any(|id| id == a.id()))
        })
        .filter(|a| a.detect(project_root))
        .collect()
}

/// A target's output, generated once per command.
struct TargetOutput {
    /// Every file the target generates from [`target_config`]: orphan
    /// cleanup compares against all of them.
    expected: Vec<(std::path::PathBuf, String)>,
    /// The files sync writes: `expected` minus the files the source reads (an
    /// Kilo Code source reading `CLAUDE.md` keeps it out of the Claude Code
    /// target's reach).
    files: Vec<(std::path::PathBuf, String)>,
    /// What the target must leave alone, written or deleted.
    guard: TargetGuard,
    /// The target's instruction file, when the source has no instructions
    /// left for it (see [`stale_instructions`]).
    stale: Vec<std::path::PathBuf>,
}

/// The files a target must neither write nor delete as an orphan: those that
/// really are the source's — read by it outside its directories, reached
/// through a link into what it reads, or read by it through a link of its
/// own — and those reached through a link into another detected tool's
/// directory (`.kiro/steering -> ../.claude/rules`: the link's owner yields,
/// or the two would rewrite each other). It never deletes a file a link
/// leads out of the project to, either. Without any link in the target's
/// reach, only the first check applies.
struct TargetGuard {
    project_root: std::path::PathBuf,
    source_files: Vec<std::path::PathBuf>,
    linked_sources: Vec<std::path::PathBuf>,
    /// Empty unless a link is in the target's reach.
    source_paths: Vec<std::path::PathBuf>,
    canonical_root: Option<std::path::PathBuf>,
    any_link: bool,
    /// What the other targets write, worked out only when needed (a path
    /// through a link, an orphan to clean), and only in a project holding a
    /// link.
    others: Option<OtherTargets>,
    /// The files other selected targets generate in a directory this target
    /// manages too (`.agents/skills/` of Codex, Zed and Antigravity): never
    /// this target's orphans (see [`shared_files`]).
    shared: Vec<std::path::PathBuf>,
}

/// Whether the project holds a symbolic link at its root or in any tool's
/// directory, looked up once per project and command (see
/// [`forget_project_links`]).
fn project_has_links(project_root: &Path) -> bool {
    let mut memo = PROJECT_LINKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((root, found)) = memo.as_ref() {
        if root == project_root {
            return *found;
        }
    }
    let mut walk = LinkWalk::new(project_root);
    let adapters = adapters::all_adapters();
    // Every location a tool reads (`watch` follows the same list), its
    // single files included (`.github/copilot-instructions.md`), then what
    // its directories hold.
    let found = !root_links(project_root).is_empty()
        || adapters.iter().any(|adapter| {
            crate::watch::source_locations(adapter.id())
                .iter()
                .any(|location| walk.first_link(&project_root.join(location)).is_some())
        })
        || adapters.iter().any(|adapter| {
            adapter.managed_directories(project_root).iter().any(|dir| {
                let mut links = Vec::new();
                links_in(&dir.path, &mut links);
                walk.first_link(&dir.path).is_some() || !links.is_empty()
            })
        });
    *memo = Some((project_root.to_path_buf(), found));
    found
}

static PROJECT_LINKS: std::sync::Mutex<Option<(std::path::PathBuf, bool)>> =
    std::sync::Mutex::new(None);

/// Forget what [`project_has_links`] found: `watch` syncs the same project
/// again and again, links may come and go in between.
fn forget_project_links() {
    *PROJECT_LINKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The other targets of a command, to tell what they write from a link.
struct OtherTargets {
    source_id: String,
    target_id: String,
    config: NormalizedConfig,
    /// The target's own files as spelled: a file both write (Codex's and
    /// Zed's `.agents/skills`) is no other tool's.
    own: Vec<std::path::PathBuf>,
    files: std::cell::OnceCell<OtherFiles>,
}

/// The files the other targets generate, links resolved, and those of them
/// they reach through a link.
struct OtherFiles {
    generated: Vec<std::path::PathBuf>,
    through_links: Vec<std::path::PathBuf>,
}

impl OtherTargets {
    fn files(&self, project_root: &Path) -> &OtherFiles {
        self.files.get_or_init(|| {
            let adapters = adapters::all_adapters();
            let mut walk = LinkWalk::new(project_root);
            let mut files = OtherFiles {
                generated: Vec::new(),
                through_links: Vec::new(),
            };
            let project_cfg = ProjectConfig::load(project_root).unwrap_or_default();
            for other in
                selected_targets(&adapters, project_root, &self.source_id, None, &project_cfg)
            {
                if other.id() == self.target_id {
                    continue;
                }
                let config = target_config(project_root, &self.source_id, other, &self.config);
                for (path, _) in other.generate(project_root, &config).unwrap_or_default() {
                    if self.own.contains(&path) {
                        continue;
                    }
                    let resolved = adapters::resolved_path(&path);
                    if walk.first_link(&path).is_some() {
                        files.through_links.push(resolved.clone());
                    }
                    files.generated.push(resolved);
                }
            }
            files
        })
    }
}

impl TargetGuard {
    fn new(
        project_root: &Path,
        source_id: &str,
        source_config: &NormalizedConfig,
        target: &dyn AiToolAdapter,
        source_files: &[std::path::PathBuf],
        expected: &[(std::path::PathBuf, String)],
    ) -> Self {
        // Without a single link in the project, nor on the way to a file the
        // target writes (a settings file such as `.cursor/mcp.json`), only
        // the source's own files need keeping out: the common case, and the
        // cheap one.
        let mut walk = LinkWalk::new(project_root);
        if !project_has_links(project_root)
            && !expected
                .iter()
                .any(|(path, _)| walk.first_link(path).is_some())
        {
            return Self {
                project_root: project_root.to_path_buf(),
                source_files: source_files.to_vec(),
                linked_sources: Vec::new(),
                source_paths: Vec::new(),
                canonical_root: None,
                any_link: false,
                others: None,
                shared: Vec::new(),
            };
        }
        let linked_sources = walk.linked(source_locations(project_root, source_id).iter());
        let managed = target.managed_directories(project_root);
        let mut links = Vec::new();
        for dir in &managed {
            if walk.first_link(&dir.path).is_some() {
                links.push(dir.path.clone());
            }
            links_in(&dir.path, &mut links);
        }
        let any_link =
            !links.is_empty() || expected.iter().any(|(p, _)| walk.first_link(p).is_some());
        let source_paths = if any_link {
            source_read_paths(project_root, source_id, source_config)
        } else {
            Vec::new()
        };
        Self {
            project_root: project_root.to_path_buf(),
            source_files: source_files.to_vec(),
            linked_sources,
            source_paths,
            canonical_root: std::fs::canonicalize(project_root).ok(),
            any_link,
            others: Some(OtherTargets {
                source_id: source_id.to_string(),
                target_id: target.id().to_string(),
                config: source_config.clone(),
                own: expected.iter().map(|(path, _)| path.clone()).collect(),
                files: std::cell::OnceCell::new(),
            }),
            shared: Vec::new(),
        }
    }

    fn through_link(&self, path: &Path) -> bool {
        self.any_link && LinkWalk::new(&self.project_root).first_link(path).is_some()
    }

    /// Whether the target must not write `path`.
    fn keeps(&self, path: &Path) -> bool {
        is_source_file(path, &self.source_files)
            || is_beneath(path, &self.linked_sources)
            || (self.through_link(path)
                && (is_beneath(path, &self.source_paths) || self.is_another_targets_file(path)))
    }

    /// Whether `path`, reached through a link, really is a file another
    /// target writes (`GEMINI.md -> CLAUDE.md`, `.kiro/steering ->
    /// ../.claude/rules`): that target writes it, and this one reads it
    /// through the link rather than overwrite it with its own version on
    /// every sync. A file no other tool writes is written through.
    fn is_another_targets_file(&self, path: &Path) -> bool {
        self.others.as_ref().is_some_and(|others| {
            let real = adapters::resolved_path(path);
            others.files(&self.project_root).generated.contains(&real)
        })
    }

    /// Whether orphan cleanup may delete `path`: not when it is a file
    /// another target writes through a link of its own
    /// (`.kiro/steering/security.md -> ../../.claude/rules/security.md`).
    fn may_delete(&self, path: &Path) -> bool {
        !self.keeps(path)
            && !self.shared.iter().any(|shared| shared == path)
            && !self.others.as_ref().is_some_and(|others| {
                is_beneath(path, &others.files(&self.project_root).through_links)
            })
            && !(self.through_link(path)
                && self
                    .canonical_root
                    .as_ref()
                    .is_some_and(|root| !adapters::resolved_path(path).starts_with(root)))
    }
}

/// The files the other selected targets generate in a directory `target`
/// manages too. Tools sharing a directory may write different things there:
/// with a plugin in the source, Zed gets its skills in `.agents/skills/`
/// while Codex and Antigravity hold them in their bundles. Each one's orphan
/// cleanup would delete the other's, and every sync write them again; so a
/// file another target writes in the shared directory is never an orphan.
/// Only the targets that share a directory with `target` are generated.
fn shared_files(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Vec<std::path::PathBuf> {
    let dirs: Vec<std::path::PathBuf> = target_managed_dirs(project_root, source_id, target)
        .into_iter()
        .map(|dir| dir.path)
        .collect();
    if dirs.is_empty() {
        return Vec::new();
    }
    let adapters = adapters::all_adapters();
    let project_cfg = ProjectConfig::load(project_root).unwrap_or_default();
    let mut shared = Vec::new();
    for other in selected_targets(&adapters, project_root, source_id, None, &project_cfg) {
        if other.id() == target.id()
            || !other
                .managed_directories(project_root)
                .iter()
                .any(|dir| dirs.contains(&dir.path))
        {
            continue;
        }
        let config = target_config(project_root, source_id, other, config);
        for (path, _) in other.generate(project_root, &config).unwrap_or_default() {
            if dirs.iter().any(|dir| path.starts_with(dir)) {
                shared.push(path);
            }
        }
    }
    shared
}

fn target_output(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &NormalizedConfig,
    source_files: &[std::path::PathBuf],
) -> Result<TargetOutput> {
    let source_config = config;
    let config = target_config(project_root, source_id, target, config);
    let expected = target.generate(project_root, &config)?;
    // A file of the target that really is one of the source's (reached
    // through a link into what the source reads, `.cursor/mcp.json ->
    // ../.mcp.json`, or read by the source through a link of its own) or
    // another tool's is not written (see [`TargetGuard`]).
    let mut guard = TargetGuard::new(
        project_root,
        source_id,
        source_config,
        target,
        source_files,
        &expected,
    );
    guard.shared = shared_files(project_root, source_id, target, source_config);
    let files = expected
        .iter()
        .filter(|(path, _)| !guard.keeps(path))
        .cloned()
        .collect();
    let stale = stale_instructions(project_root, target, &expected, &guard)?;
    Ok(TargetOutput {
        expected,
        files,
        guard,
        stale,
    })
}

/// The instruction files of a target (`CLAUDE.md`, `GEMINI.md`,
/// `.github/copilot-instructions.md`, `.rules`) that hold text while the
/// source has none for it. Nothing in such a file says whether an earlier
/// sync or the user wrote it, so `sync` never deletes it; but the tool loads
/// it, so `sync` names it, and `check`, `diff` and `status` report it. One in a
/// managed directory is an orphan like any other, and one that only imports
/// AGENTS.md holds nothing of its own.
fn stale_instructions(
    project_root: &Path,
    target: &dyn AiToolAdapter,
    expected: &[(std::path::PathBuf, String)],
    guard: &TargetGuard,
) -> Result<Vec<std::path::PathBuf>> {
    let with_instructions = target.generate(
        project_root,
        &NormalizedConfig {
            instructions: "Instructions.".to_string(),
            ..Default::default()
        },
    )?;
    let managed = target.managed_directories(project_root);
    let mut stale = Vec::new();
    for (path, _) in with_instructions {
        if expected.iter().any(|(expected, _)| *expected == path)
            || target.is_shared_file(&path)
            || managed.iter().any(|dir| path.starts_with(&dir.path))
            || !path.is_file()
            || guard.keeps(&path)
        {
            continue;
        }
        let holds_text = std::fs::read_to_string(&path).map_or(true, |text| {
            !text.trim().is_empty() && beside_agents_md_import(&text) != Some(false)
        });
        if holds_text {
            stale.push(path);
        }
    }
    Ok(stale)
}

/// What to do about [`stale_instructions`].
const STALE_INSTRUCTIONS: &str =
    "the source has no instructions, but the tool still loads this file. conforme does not \
     delete it, since you may have written it: delete it, or move its text into the source";

/// The AGENTS.md sync generates, when it does: a tool is the source, the
/// source does not read AGENTS.md itself, and `generate_agents_md` is on.
fn generated_agents_md(
    project_root: &Path,
    source_id: &str,
    project_cfg: &ProjectConfig,
    config: &NormalizedConfig,
) -> Option<(std::path::PathBuf, String)> {
    let flat = flat_view(config);
    let config: &NormalizedConfig = &flat;
    let source_reads_agents_md =
        find_adapter(source_id).is_some_and(|a| a.reads_agents_md(project_root));
    // An AGENTS.md linked to a file the source reads (`AGENTS.md ->
    // CLAUDE.md`) is that file: generating it would overwrite the source.
    let is_the_source = || {
        is_source_file(
            &project_root.join("AGENTS.md"),
            &source_files(project_root, source_id),
        )
    };
    (source_id != "agents.md"
        && !source_reads_agents_md
        && project_cfg.generate_agents_md
        && !is_the_source())
    .then(|| {
        let path = project_root.join("AGENTS.md");
        let mut content = instructions_and_rules(config);
        let carried = carried_agents_md_sections(&path, source_id, config);
        content.skills = carried.skills;
        content.agents = carried.agents;
        content.mcp_servers = carried.mcp_servers;
        (
            path,
            format!(
                "{}\n\n{}",
                markdown::generated_marker(source_id),
                markdown::export_as_agents_md(&content)
            ),
        )
    })
}

/// The `## Skill:`, `## Agent:` and `## MCP:` sections of the existing
/// AGENTS.md (hand-written, or generated from this source) that the source
/// lacks and cannot hold at all (Zed, Devin and Zoo Code have no agents):
/// the generated AGENTS.md keeps them, or the next sync would delete the
/// only copy. A section the source could hold but lacks is not carried: it
/// belongs in the source (see [`refuse_hand_written_agents_md`]).
fn carried_agents_md_sections(
    path: &Path,
    source_id: &str,
    config: &NormalizedConfig,
) -> NormalizedConfig {
    let flat = flat_view(config);
    let config: &NormalizedConfig = &flat;
    let Some(source) = find_adapter(source_id) else {
        return NormalizedConfig::default();
    };
    let Ok(existing) = std::fs::read_to_string(path) else {
        return NormalizedConfig::default();
    };
    if markdown::generated_from(&existing).is_some_and(|id| id != source_id) {
        return NormalizedConfig::default();
    }
    let Ok(old) = parse_agents_md_flat(&existing) else {
        return NormalizedConfig::default();
    };
    let caps = source.capabilities();
    let mut missing = sections_missing_from(config, &old);
    if caps.skills {
        missing.skills.clear();
    }
    if caps.agents {
        missing.agents.clear();
    }
    if caps.mcp {
        missing.mcp_servers.clear();
    }
    missing
}

/// Refuse to replace an AGENTS.md conforme did not generate (no marker on its
/// first line) with the one generated from a tool source, when its
/// instructions or rules hold text the source lacks: that is the user's, and
/// would be lost. One the source already covers (synced into it earlier) is
/// replaced.
fn refuse_hand_written_agents_md(
    project_root: &Path,
    source_id: &str,
    project_cfg: &ProjectConfig,
    config: &NormalizedConfig,
) -> Result<()> {
    let flat = flat_view(config);
    let config: &NormalizedConfig = &flat;
    let Some((path, content)) = generated_agents_md(project_root, source_id, project_cfg, config)
    else {
        return Ok(());
    };
    let existing = match std::fs::read_to_string(&path) {
        Ok(existing) => existing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // Not UTF-8 or unreadable: it cannot be compared with the source, so
        // it is not replaced.
        Err(e) => {
            return Err(e).with_context(|| {
                format!(
                    "failed to read {}; nothing was changed (set `generate_agents_md = false` \
                     in .conformerc.toml to leave it alone)",
                    path.display()
                )
            })
        }
    };
    if markdown::generated_from(&existing).is_some() || contents_match(&existing, &content) {
        return Ok(());
    }
    // The generated file holds instructions and rules only: the skills,
    // agents and MCP servers of the hand-written one must be in the source
    // too, or replacing it loses them.
    let old = parse_agents_md_flat(&existing).ok();
    // Sections the source cannot hold are carried into the generated file
    // (see [`carried_agents_md_sections`]): only those it could hold count.
    let carried = carried_agents_md_sections(&path, source_id, config);
    let missing = old
        .as_ref()
        .map(|old| sections_missing_from(config, old))
        .map(|mut missing| {
            let same = |a: &str, b: &str| {
                crate::config::sanitize_name(a) == crate::config::sanitize_name(b)
            };
            missing
                .skills
                .retain(|s| !carried.skills.iter().any(|c| same(&c.name, &s.name)));
            missing
                .agents
                .retain(|a| !carried.agents.iter().any(|c| same(&c.name, &a.name)));
            missing
                .mcp_servers
                .retain(|m| !carried.mcp_servers.iter().any(|c| c.name == m.name));
            missing
        })
        .unwrap_or_default();
    let lost: Vec<String> = (missing.skills.iter().map(|s| format!("skill {}", s.name)))
        .chain(missing.agents.iter().map(|a| format!("agent {}", a.name)))
        .chain(
            missing
                .mcp_servers
                .iter()
                .map(|m| format!("MCP server {}", m.name)),
        )
        .chain(
            old.iter()
                .flat_map(|old| sections_that_differ(old, config))
                .map(|section| format!("{section}, with other content")),
        )
        .collect();
    if old.is_some_and(|old| text_is_covered(&old, config)) && lost.is_empty() {
        return Ok(());
    }
    let name =
        find_adapter(source_id).map_or_else(|| source_id.to_string(), |a| a.name().to_string());
    let lost = if lost.is_empty() {
        String::new()
    } else {
        format!(" (it defines what {name} does not: {})", lost.join(", "))
    };
    bail!(
        "AGENTS.md was not generated by conforme (its first line has no conforme marker), and \
         `generate_agents_md` would replace it with the {name} config{lost}; nothing was changed. \
         To carry its text into {name}, run `conforme migrate --source codex --output {source_id}` \
         (it reads AGENTS.md as Codex does), then delete AGENTS.md; or delete AGENTS.md if \
         {name} already holds it; or set `generate_agents_md = false` in .conformerc.toml to \
         leave it alone."
    );
}

/// Refuse a source changed by hand since `sync` generated AGENTS.md from
/// another one: syncing would rewrite every tool, the old source included,
/// from a source that holds less (Codex has no agents, the generated
/// AGENTS.md only instructions and rules) and delete the rest. `migrate`
/// moves the marker to its output, so a switch done with it passes.
fn refuse_source_changed_by_hand(project_root: &Path, source_id: &str) -> Result<()> {
    let Ok(text) = std::fs::read_to_string(project_root.join("AGENTS.md")) else {
        return Ok(());
    };
    let Some(old) = markdown::generated_from(&text) else {
        return Ok(());
    };
    if old == source_id {
        return Ok(());
    }
    let name = |id: &str| {
        find_adapter(id).map_or_else(|| "AGENTS.md".to_string(), |a| a.name().to_string())
    };
    let now = if source_id == "agents.md" {
        "no source is set, so AGENTS.md itself would be the source, and it holds only \
         instructions and rules"
            .to_string()
    } else {
        format!("the source is now {}", name(source_id))
    };
    let switch = if source_id == "agents.md" {
        String::new()
    } else {
        format!("To switch tools, run `conforme migrate --source {old} --output {source_id}`. ")
    };
    bail!(
        "AGENTS.md was generated from {} (its first line says so), but {now}. A sync would \
         rewrite every tool from that source and delete what it does not hold, {}'s own \
         agents and skills included; nothing was changed. {switch}To keep {} as the source, \
         set `source = \"{old}\"` in .conformerc.toml. To sync from the new source anyway, \
         delete AGENTS.md first.",
        name(old),
        name(old),
        name(old)
    );
}

/// The part of a config AGENTS.md carries when it is an output: the tools
/// that load it read it whole as instructions, so a skill, agent or MCP
/// section there would sit in the model's context (a manual skill included)
/// and count against Codex's 32 KiB budget. Each tool gets those in its own
/// files.
fn instructions_and_rules(config: &NormalizedConfig) -> NormalizedConfig {
    NormalizedConfig {
        instructions: config.instructions.clone(),
        rules: config.rules.clone(),
        ..Default::default()
    }
}

/// What each tool writes for an empty config, computed once per command: an
/// item a tool holds is one it writes a file for beyond these (see
/// [`Held::writes_a_file`]).
#[derive(Default)]
struct Held {
    baselines: std::cell::RefCell<
        std::collections::HashMap<
            String,
            std::rc::Rc<std::collections::HashSet<std::path::PathBuf>>,
        >,
    >,
}

impl Held {
    /// Whether `tool` writes a file for `only` that it does not write for an
    /// empty config.
    fn writes_a_file(
        &self,
        project_root: &Path,
        tool: &dyn AiToolAdapter,
        only: &NormalizedConfig,
    ) -> Result<bool> {
        let cached = self.baselines.borrow().get(tool.id()).cloned();
        let baseline = match cached {
            Some(baseline) => baseline,
            None => {
                let baseline: std::rc::Rc<std::collections::HashSet<std::path::PathBuf>> =
                    std::rc::Rc::new(
                        tool.generate(project_root, &NormalizedConfig::default())?
                            .into_iter()
                            .map(|(path, _)| path)
                            .collect(),
                    );
                self.baselines
                    .borrow_mut()
                    .insert(tool.id().to_string(), baseline.clone());
                baseline
            }
        };
        Ok(tool
            .generate(project_root, only)?
            .iter()
            .any(|(path, _)| !baseline.contains(path)))
    }
}

/// The skills and agents `output` writes no file for: all of them when it has
/// no such capability, and any single one it skips (an agent named like one of
/// its built-ins, a name it reserves). Each item is tried on its own, so one
/// the output drops is never counted as held.
fn unheld_skills_and_agents(
    held: &Held,
    project_root: &Path,
    output: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<NormalizedConfig> {
    let caps = output.capabilities();
    let writes_a_file = |only: NormalizedConfig| held.writes_a_file(project_root, output, &only);
    let mut unheld = NormalizedConfig::default();
    for skill in &config.skills {
        let is_held = caps.skills
            && writes_a_file(NormalizedConfig {
                skills: vec![skill.clone()],
                ..Default::default()
            })?;
        if !is_held {
            unheld.skills.push(skill.clone());
        }
    }
    for agent in &config.agents {
        let is_held = caps.agents
            && writes_a_file(NormalizedConfig {
                agents: vec![agent.clone()],
                ..Default::default()
            })?;
        if !is_held {
            unheld.agents.push(agent.clone());
        }
    }
    Ok(unheld)
}

/// The rules `output` writes no file for. Each rule is tried on its own
/// against what the output writes for an empty config: Codex or OpenCode write
/// nothing for a rule (AGENTS.md holds it), Antigravity writes
/// `.agents/rules/<name>.md` with its trigger.
fn unheld_rules(
    held: &Held,
    project_root: &Path,
    output: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<Vec<crate::config::NormalizedRule>> {
    let mut unheld = Vec::new();
    for rule in &config.rules {
        let only = NormalizedConfig {
            rules: vec![rule.clone()],
            ..Default::default()
        };
        if !held.writes_a_file(project_root, output, &only)? {
            unheld.push(rule.clone());
        }
    }
    Ok(unheld)
}

/// The rules a source that keeps its instructions in AGENTS.md (its own
/// file) reads from files of its own (Antigravity `.agents/rules/`, a Claude
/// Code `.claude/rules/` beside a fallback AGENTS.md) and that `output` cannot
/// hold: AGENTS.md is the only place a tool reading only it would find them,
/// and they are not there. A rule AGENTS.md already holds as a `## Rule:`
/// section with the same text does not count.
fn rules_outside_agents_md(
    held: &Held,
    project_root: &Path,
    source: &dyn AiToolAdapter,
    output: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<Vec<crate::config::NormalizedRule>> {
    let path = project_root.join("AGENTS.md");
    if config.rules.is_empty() || !source.source_files(project_root).contains(&path) {
        return Ok(Vec::new());
    }
    let in_file = parse_agents_md_flat(&std::fs::read_to_string(&path)?)?.rules;
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(unheld_rules(held, project_root, output, config)?
        .into_iter()
        .filter(|rule| {
            !in_file.iter().any(|section| {
                crate::config::rule_file_name(&section.name)
                    == crate::config::rule_file_name(&rule.name)
                    && normalize(&section.content) == normalize(&rule.content)
            })
        })
        .collect())
}

/// The instruction files a source reads beside AGENTS.md (Gemini CLI
/// `GEMINI.md`, `.claude/AGENTS.md`), each as an always-active rule named
/// after it, unless `agents_md` holds the same text or the file only imports
/// it.
fn instructions_outside_agents_md(
    project_root: &Path,
    source: &dyn AiToolAdapter,
    agents_md: &str,
) -> Result<Vec<crate::config::NormalizedRule>> {
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let covered = normalize(agents_md);
    let agents_md_path = project_root.join("AGENTS.md");
    let mut rules = Vec::new();
    for path in source.source_files(project_root) {
        if path == agents_md_path
            || !path.is_file()
            || path.extension().is_none_or(|extension| extension != "md")
        {
            continue;
        }
        let text = crate::config::read_text(&path)?;
        if beside_agents_md_import(&text) == Some(false) || covered.contains(&normalize(&text)) {
            continue;
        }
        rules.push(crate::config::NormalizedRule {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            content: text.trim().to_string(),
            activation: crate::config::ActivationMode::Always,
        });
    }
    Ok(rules)
}

/// Warn about each rule the source holds outside AGENTS.md that `target`,
/// which reads only AGENTS.md, will never see: AGENTS.md is the source's own
/// file, so sync does not rewrite it.
fn warn_rules_outside_agents_md(
    held: &Held,
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<()> {
    let flat = flat_view(config);
    let config: &NormalizedConfig = &flat;
    let Some(source) = find_adapter(source_id) else {
        return Ok(());
    };
    if !target.reads_agents_md(project_root) {
        return Ok(());
    }
    let missing = rules_outside_agents_md(held, project_root, source.as_ref(), target, config)?;
    if !missing.is_empty() {
        let names: Vec<String> = missing
            .iter()
            .map(|r| crate::config::rule_file_name(&r.name))
            .collect();
        eprintln!(
            "  {} {} reads only AGENTS.md: the rules {} holds outside it ({}) do not reach it; \
             add them to AGENTS.md as ## Rule: sections to share them",
            "!".yellow(),
            target.name(),
            source.name(),
            names.join(", ")
        );
    }
    Ok(())
}

/// Whether `tool` keeps the config's instructions only in AGENTS.md: it reads
/// AGENTS.md and writes no file for them (Codex, OpenCode, DeepSeek, Vibe,
/// Kilo, Antigravity). With no instructions, the rules stand in for them.
/// Only the instructions are asked about: a tool that keeps its rules in files
/// but its instructions in AGENTS.md (Antigravity) must not look as if it held
/// them because of the rule files.
fn keeps_instructions_only_in_agents_md(
    project_root: &Path,
    tool: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<bool> {
    if config.instructions.trim().is_empty() && config.rules.is_empty() {
        return Ok(false);
    }
    if !tool.reads_agents_md(project_root) {
        return Ok(false);
    }
    let has_instructions = !config.instructions.trim().is_empty();
    let instructions_only = NormalizedConfig {
        instructions: config.instructions.clone(),
        rules: if has_instructions {
            Vec::new()
        } else {
            config.rules.clone()
        },
        ..Default::default()
    };
    Ok(tool.generate(project_root, &instructions_only)?.is_empty())
}

/// Sources that load only the first existing file of an ordered list that
/// starts with AGENTS.md (Antigravity: AGENTS.md, else GEMINI.md; Kilo:
/// AGENTS.md, else CLAUDE.md, else CONTEXT.md; DeepSeek: AGENTS.md, else
/// CLAUDE.md). Gemini CLI loads every file `context.fileName` names, Claude
/// Code has its own fallback handling and OpenCode 2 reads AGENTS.md only, so
/// none of them is listed.
const AGENTS_MD_FIRST_SOURCES: &[&str] = &["antigravity", "kilo", "deepseek"];

/// The instruction file a source that reads AGENTS.md natively falls back to
/// while the project has no AGENTS.md (Antigravity `GEMINI.md`; Kilo
/// `CLAUDE.md`, else `CONTEXT.md`; DeepSeek `CLAUDE.md`). An AGENTS.md
/// created then would shadow that file, and the next sync would rewrite it
/// from AGENTS.md.
fn agents_md_fallback_file(project_root: &Path, source_id: &str) -> Option<std::path::PathBuf> {
    let source = find_adapter(source_id)?;
    if !AGENTS_MD_FIRST_SOURCES.contains(&source.id()) {
        return None;
    }
    if !source.reads_agents_md(project_root) || project_root.join("AGENTS.md").exists() {
        return None;
    }
    source.source_files(project_root).into_iter().find(|path| {
        path.parent() == Some(project_root)
            && path.is_file()
            && path.file_name().is_some_and(|name| name != "AGENTS.md")
            && path.extension().is_some_and(|ext| ext == "md")
    })
}

/// Warns, once, about the targets that keep their instructions only in
/// AGENTS.md while the source reads a fallback file and AGENTS.md is missing:
/// they get no instructions, and sync never writes AGENTS.md there (it would
/// shadow the source's file).
fn warn_agents_md_readers_without_agents_md(
    project_root: &Path,
    source_id: &str,
    targets: &[&dyn AiToolAdapter],
    config: &NormalizedConfig,
) -> Result<()> {
    let flat = flat_view(config);
    let config: &NormalizedConfig = &flat;
    let Some(fallback) = agents_md_fallback_file(project_root, source_id) else {
        return Ok(());
    };
    let Some(source) = find_adapter(source_id) else {
        return Ok(());
    };
    let mut names = Vec::new();
    for target in targets {
        if keeps_instructions_only_in_agents_md(project_root, *target, config)? {
            names.push(target.name().to_string());
        }
    }
    if names.is_empty() {
        return Ok(());
    }
    let file = fallback
        .strip_prefix(project_root)
        .unwrap_or(&fallback)
        .display()
        .to_string();
    eprintln!(
        "  {} {} {} only AGENTS.md, which this project does not have: {} reads {}; \
         rename it to AGENTS.md to share the instructions",
        "!".yellow(),
        names.join(", "),
        if names.len() == 1 { "reads" } else { "read" },
        source.name(),
        file
    );
    Ok(())
}

/// The instructions plus the rules, skills, agents and MCP servers a tool
/// cannot hold in files of its own (Codex rules, agents named like a built-in,
/// DeepSeek agents and MCP): after `migrate`, AGENTS.md is the only place left
/// to keep them. A rule the output writes in a file of its own (Antigravity
/// `.agents/rules/`) stays out: AGENTS.md loads whole as always-on, so it
/// would apply everywhere and load twice. It stays in, though, while a
/// staying tool (`staying`: the output and every other detected tool) reads
/// AGENTS.md and writes no file for that rule (Codex, OpenCode, Kilo, Vibe,
/// DeepSeek): AGENTS.md is the only place that tool finds it.
fn instructions_rules_and_unheld(
    held: &Held,
    project_root: &Path,
    output: &dyn AiToolAdapter,
    staying: &[&dyn AiToolAdapter],
    config: &NormalizedConfig,
) -> Result<NormalizedConfig> {
    let unheld = unheld_skills_and_agents(held, project_root, output, config)?;
    let mut rules = unheld_rules(held, project_root, output, config)?;
    for tool in staying {
        if tool.id() == output.id() || !tool.reads_agents_md(project_root) {
            continue;
        }
        // Another tool's unreadable settings file must not block the
        // migration (as in `run_migrate`): a tool that cannot be probed is
        // taken to hold no rule, so AGENTS.md keeps them all for it.
        let needed = match unheld_rules(held, project_root, *tool, config) {
            Ok(needed) => needed,
            Err(_) => config.rules.clone(),
        };
        for rule in needed {
            if !rules.iter().any(|r| r.name == rule.name) {
                rules.push(rule);
            }
        }
    }
    // Keep the source order.
    let rules = config
        .rules
        .iter()
        .filter(|rule| rules.iter().any(|r| r.name == rule.name))
        .cloned()
        .collect();
    Ok(NormalizedConfig {
        rules,
        skills: unheld.skills,
        agents: unheld.agents,
        mcp_servers: if output.capabilities().mcp {
            Vec::new()
        } else {
            config.mcp_servers.clone()
        },
        ..instructions_and_rules(config)
    })
}

/// The source config, its plugins checked: each target gets them as bundles
/// or as its own items (see [`crate::plugins::flatten_for`]); what the tools
/// without bundles lose is warned about here, once.
fn gated_hooks(mut config: NormalizedConfig, project_cfg: &ProjectConfig) -> NormalizedConfig {
    if !project_cfg.hooks && !config.hooks.is_empty() {
        eprintln!(
            "  {} the project's {} hook(s) are not synced: a hook script receives each tool's own \
             payload, so set `hooks = true` in .conformerc.toml once they handle it",
            "!".yellow(),
            config.hooks.len()
        );
        config.hooks.clear();
    }
    config
}

fn checked_plugins(config: NormalizedConfig) -> Result<NormalizedConfig> {
    if config.plugins.is_empty() {
        return Ok(config);
    }
    let (_, warnings) = crate::plugins::flatten(&config)?;
    for warning in warnings {
        eprintln!("  {} {warning}", "!".yellow());
    }
    Ok(config)
}

/// A checked source config ([`checked_plugins`]) with every plugin flattened
/// ([`crate::plugins::flatten`]): what `migrate` compares, validates and
/// deletes with, and carries to an output that holds no bundle.
fn flattened(config: &NormalizedConfig) -> Result<NormalizedConfig> {
    if config.plugins.is_empty() {
        return Ok(config.clone());
    }
    Ok(crate::plugins::flatten(config)?.0)
}

/// `config` as AGENTS.md holds it and as it is compared with an existing
/// one: every plugin flattened. Borrowed when there is no plugin.
fn flat_view(config: &NormalizedConfig) -> std::borrow::Cow<'_, NormalizedConfig> {
    if config.plugins.is_empty() {
        return std::borrow::Cow::Borrowed(config);
    }
    match crate::plugins::flatten(config) {
        Ok((flat, _)) => std::borrow::Cow::Owned(flat),
        Err(_) => std::borrow::Cow::Borrowed(config),
    }
}

/// An AGENTS.md read the way the source is ([`flattened`], without its
/// warnings), so it compares with it: a `## Skill:` section placed in a
/// plugin is the same skill once flattened.
fn parse_agents_md_flat(text: &str) -> Result<NormalizedConfig> {
    let config = markdown::parse_agents_md(text)?;
    if config.plugins.is_empty() {
        return Ok(config);
    }
    Ok(crate::plugins::flatten(&config)?.0)
}

/// Resolve the source config: reads from the configured source tool or AGENTS.md.
fn resolve_config(
    project_root: &Path,
    from: Option<&str>,
    project_cfg: &ProjectConfig,
    verbose: bool,
) -> Result<(NormalizedConfig, String)> {
    let adapters = adapters::all_adapters();

    // Priority: --from flag > .conformerc.toml source > AGENTS.md fallback
    let source_id = from
        .map(|s| s.to_string())
        .or_else(|| project_cfg.source.clone());

    if let Some(ref id) = source_id {
        check_renamed_ids([id.as_str()])?;
        // Read from a specific tool adapter
        let adapter = adapters
            .iter()
            .find(|a| a.id() == id.as_str())
            .ok_or_else(|| {
                let known: Vec<&str> = adapters.iter().map(|a| a.id()).collect();
                anyhow::anyhow!(
                    "Unknown source tool '{}'. Known tools: {}",
                    id,
                    known.join(", ")
                )
            })?;

        if verbose {
            println!("  Reading config from {}...", adapter.name().bold());
        }

        let config = adapter
            .read(project_root)
            .with_context(|| format!("failed to read config from {}", adapter.name()))?;

        return Ok((
            gated_hooks(checked_plugins(config)?, project_cfg),
            id.clone(),
        ));
    }

    // Fallback: read AGENTS.md
    let agents_md = project_root.join("AGENTS.md");
    if agents_md.exists() {
        let content = std::fs::read_to_string(&agents_md).context("failed to read AGENTS.md")?;
        let config = markdown::parse_agents_md(&content)?;
        return Ok((
            gated_hooks(checked_plugins(config)?, project_cfg),
            "agents.md".to_string(),
        ));
    }

    bail!(
        "No source configured. Either:\n  \
         - Create AGENTS.md with {}\n  \
         - Set source in .conformerc.toml: source = \"claude\"\n  \
         - Use --from flag: conforme sync --from claude",
        "conforme init".bold()
    );
}

/// Warn about the ids given on the command line that name no tool.
fn warn_unknown_tools<'a>(ids: impl IntoIterator<Item = &'a String>) {
    let adapters = adapters::all_adapters();
    let known: Vec<&str> = adapters.iter().map(|a| a.id()).collect();
    for id in ids {
        if !known.contains(&id.as_str()) {
            eprintln!(
                "{} Unknown tool '{id}'. Known tools: {}",
                "!".yellow(),
                known.join(", ")
            );
        }
    }
}

/// What a source that reads back empty has none of.
const NOTHING_TO_SYNC: &str =
    "has no instructions, rules, skills, agents or MCP servers: nothing to sync";

/// Say that a command had no file to compare or write, rather than that all
/// is in sync.
fn print_no_other_tool() {
    println!(
        "{} No other tool to compare: none is detected here, or `only` / `exclude` leaves them out.",
        "!".yellow()
    );
}

/// What `init` does before the first sync, worked out before anything is
/// written.
enum InitPlan {
    /// The configured source holds a config of its own: it is synced as it is.
    SyncFrom(String),
    /// AGENTS.md exists, and `--force` was not given.
    KeepAgentsMd,
    /// The tool's instructions only import AGENTS.md, which holds the text.
    KeepImported(String),
    /// AGENTS.md is written from the tool's config.
    Import { tool: String, content: String },
    /// No tool has instructions: AGENTS.md starts from the template.
    Template,
}

/// Work out what `init` writes. A tool whose config cannot be read stops it:
/// its instructions would be missing from AGENTS.md, then replaced by it.
fn plan_init(
    project_root: &Path,
    force: bool,
    verbose: bool,
    project_cfg: &ProjectConfig,
) -> Result<InitPlan> {
    let agents_md = project_root.join("AGENTS.md");
    let read = |adapter: &dyn AiToolAdapter| {
        adapter.read(project_root).with_context(|| {
            format!(
                "failed to read config from {}; nothing was changed",
                adapter.name()
            )
        })
    };
    let has_text =
        |config: &NormalizedConfig| !config.instructions.is_empty() || !config.rules.is_empty();

    // A configured source is synced as it is. When it does not read
    // AGENTS.md, one written here would be a file conforme did not generate,
    // which every later sync refuses to replace. When it does, one written
    // from another tool would take the place of its own instructions
    // (AGENTS.md itself, or the GEMINI.md Antigravity falls back to).
    if let Some(source) = project_cfg.source.as_deref().and_then(find_adapter) {
        let own_file = source.reads_agents_md(project_root);
        if !own_file || ((force || !agents_md.exists()) && has_text(&read(source.as_ref())?)) {
            return Ok(InitPlan::SyncFrom(source.id().to_string()));
        }
    }
    if agents_md.exists() && !force {
        return Ok(InitPlan::KeepAgentsMd);
    }

    // Try to import from an existing tool config
    for adapter in adapters::all_adapters() {
        if !adapter.detect(project_root) {
            continue;
        }
        if verbose {
            println!("  Importing from {}...", adapter.name());
        }
        let config = match read(adapter.as_ref()) {
            Ok(config) => config,
            // No sync writes to an excluded tool.
            Err(_)
                if project_cfg
                    .exclude
                    .iter()
                    .flatten()
                    .any(|id| id == adapter.id()) =>
            {
                continue
            }
            Err(e) => return Err(e),
        };
        if !has_text(&config) {
            continue;
        }
        // Instructions that import AGENTS.md hold a pointer, not the text:
        // written there, they would replace it.
        if agents_md.exists() {
            match beside_agents_md_import(&config.instructions) {
                Some(true) => bail!(
                    "{}'s instructions import AGENTS.md and hold text of their own: move that \
                     text into AGENTS.md, then run `conforme init`. Neither file was changed",
                    adapter.name()
                ),
                Some(false) => return Ok(InitPlan::KeepImported(adapter.name().to_string())),
                None => {}
            }
        }
        return Ok(InitPlan::Import {
            tool: adapter.name().to_string(),
            content: markdown::export_as_agents_md(&config),
        });
    }
    Ok(InitPlan::Template)
}

/// Run the `init` command.
pub fn run_init(project_root: &Path, force: bool, verbose: bool) -> Result<()> {
    let project_cfg = ProjectConfig::load(project_root)?;
    let plan = plan_init(project_root, force, verbose, &project_cfg)?;

    // Create .conformerc.toml if it doesn't exist
    let config_path = project_root.join(".conformerc.toml");
    if !config_path.exists() {
        let template = r#"# conforme configuration
# Source tool — conforme reads config from here and syncs to all others
# source = "claude"

# Only sync to these tools (default: all detected)
# only = ["grok", "copilot", "devin"]

# Exclude these tools from sync
# exclude = ["zed", "kilo"]

# Auto-generate AGENTS.md from source (default: true; never applies when the
# source reads AGENTS.md itself: codex, opencode, deepseek, vibe, kilo; claude when the
# project has no CLAUDE.md; gemini when context.fileName names AGENTS.md)
generate_agents_md = true

# Clean orphan files on sync (default: true)
clean = true
"#;
        std::fs::write(&config_path, template)?;
        println!("{} Created .conformerc.toml", "+".green());
    }

    let agents_md = project_root.join("AGENTS.md");
    match plan {
        InitPlan::SyncFrom(source) => println!(
            "{} The source is {} (.conformerc.toml): syncing from it.",
            "=".green(),
            source.bold()
        ),
        InitPlan::KeepAgentsMd => println!(
            "{} AGENTS.md already exists. Use {} to overwrite.",
            "!".yellow(),
            "--force".bold()
        ),
        InitPlan::KeepImported(tool) => println!(
            "{} {} only imports AGENTS.md: AGENTS.md is kept.",
            "=".green(),
            tool.bold()
        ),
        InitPlan::Import { tool, content } => {
            std::fs::write(&agents_md, content)?;
            println!(
                "{} Imported existing config from {} into AGENTS.md",
                "+".green(),
                tool.bold()
            );
        }
        InitPlan::Template => {
            std::fs::write(&agents_md, markdown::template_agents_md())?;
            println!("{} Created AGENTS.md template", "+".green());
        }
    }

    // Now sync to all detected tools. The first sync never cleans: the
    // tools' files that the new source lacks were written by hand, and are
    // only listed.
    run_sync(project_root, false, None, None, true, verbose)?;
    report_pending_orphans(project_root)
}

/// Whether `instructions` hold text beside a line that imports AGENTS.md
/// (`@AGENTS.md`), or `None` when they have no such line.
fn beside_agents_md_import(instructions: &str) -> Option<bool> {
    let is_import =
        |line: &str| matches!(line.trim(), "@AGENTS.md" | "@./AGENTS.md" | "@../AGENTS.md");
    instructions.lines().any(is_import).then(|| {
        instructions
            .lines()
            .any(|line| !line.trim().is_empty() && !is_import(line))
    })
}

/// List what a later `sync` would remove (see [`target_orphans`]), after an
/// `init` that left it in place.
fn report_pending_orphans(project_root: &Path) -> Result<()> {
    let project_cfg = ProjectConfig::load(project_root)?;
    let (config, source_id) = resolve_config(project_root, None, &project_cfg, false)?;
    if config.is_empty() || !project_cfg.clean {
        return Ok(());
    }
    let adapters = adapters::all_adapters();
    let source_files = source_files_for(project_root, &source_id, &config);
    let mut pending = Vec::new();
    for target in selected_targets(&adapters, project_root, &source_id, None, &project_cfg) {
        let output = target_output(project_root, &source_id, target, &config, &source_files)?;
        pending.extend(target_orphans(project_root, &source_id, target, &output)?);
    }
    if pending.is_empty() {
        return Ok(());
    }
    println!(
        "{} These files are not in the new source, and the next `conforme sync` would remove them:",
        "!".yellow()
    );
    for path in &pending {
        println!(
            "    {}",
            path.strip_prefix(project_root).unwrap_or(path).display()
        );
    }
    println!(
        "  Add them to the source to keep them, or exclude their tool in .conformerc.toml \
         (`exclude = [\"<tool>\"]`), or set `clean = false`."
    );
    Ok(())
}

/// Run the `sync` command.
pub fn run_sync(
    project_root: &Path,
    dry_run: bool,
    only: Option<&[String]>,
    from: Option<&str>,
    no_clean: bool,
    verbose: bool,
) -> Result<()> {
    forget_project_links();
    let project_cfg = ProjectConfig::load(project_root)?;
    let (config, source_id) = resolve_config(project_root, from, &project_cfg, verbose)?;
    if source_id == "opencode" {
        if let Some(notice) = adapters::opencode::opencode_1_notice(project_root) {
            eprintln!("  {} OpenCode: {notice}", "!".yellow());
        }
    }
    refuse_source_changed_by_hand(project_root, &source_id)?;

    if verbose {
        println!(
            "  Source: {} ({} rules, {} skills, {} agents, {} MCP servers)",
            source_id.bold(),
            config.rules.len(),
            config.skills.len(),
            config.agents.len(),
            config.mcp_servers.len(),
        );
    }

    // Validate
    if !validate::validate(&config, verbose) {
        bail!("Validation failed. Fix the errors above before syncing.");
    }

    // A source that reads back as empty (an unconfigured tool, a format
    // conforme does not read) would blank AGENTS.md and clean every rule,
    // skill and agent of the other tools: refuse to treat it as a config.
    if config.is_empty() {
        eprintln!("{} {source_id} {NOTHING_TO_SYNC}.", "!".yellow(),);
        return Ok(());
    }

    refuse_hand_written_agents_md(project_root, &source_id, &project_cfg, &config)?;

    let adapters = adapters::all_adapters();
    let mut any_written = false;

    // Resolve the effective --only list (CLI > .conformerc.toml)
    let effective_only: Option<Vec<String>> = only
        .map(|o| o.to_vec())
        .or_else(|| project_cfg.only.clone());
    check_renamed_ids(
        effective_only
            .iter()
            .chain(project_cfg.exclude.iter())
            .flatten()
            .map(String::as_str),
    )?;

    warn_unknown_tools(effective_only.iter().flatten());

    // Determine if we should clean orphans
    let should_clean = !no_clean && project_cfg.clean;
    let source_files = source_files_for(project_root, &source_id, &config);

    if verbose {
        for adapter in &adapters {
            if adapter.id() != source_id && !adapter.detect(project_root) {
                println!(
                    "  {} {} (not detected, skipping)",
                    "-".dimmed(),
                    adapter.name().dimmed()
                );
            }
        }
    }

    let held = &Held::default();
    let targets = selected_targets(&adapters, project_root, &source_id, only, &project_cfg);
    warn_agents_md_readers_without_agents_md(project_root, &source_id, &targets, &config)?;
    let codex_reads_agents_md =
        source_id == "codex" || targets.iter().any(|adapter| adapter.id() == "codex");
    // One tool that cannot be synced (an unparsable settings file) does not
    // stop the others; the command fails at the end.
    let mut failed = Vec::new();
    let mut any_stale = false;
    let mut any_output = !targets.is_empty();
    for adapter in targets {
        // Warn about capability loss
        warn_capability_loss(
            adapter,
            project_root,
            &without_hooks_it_reads(&source_id, adapter, &config),
        );
        warn_rules_outside_agents_md(held, project_root, &source_id, adapter, &config)?;

        let synced = target_output(project_root, &source_id, adapter, &config, &source_files)
            .and_then(|output| {
                for path in &output.stale {
                    any_stale = true;
                    eprintln!(
                        "  {} {} {}: {STALE_INSTRUCTIONS}",
                        "!".yellow(),
                        adapter.name(),
                        path.strip_prefix(project_root).unwrap_or(path).display()
                    );
                }
                if dry_run {
                    preview_target(project_root, &source_id, adapter, &output, should_clean)
                        .map(|()| false)
                } else {
                    write_and_clean_target(
                        project_root,
                        &source_id,
                        adapter,
                        &output,
                        should_clean,
                        verbose,
                    )
                }
            });
        match synced {
            Ok(written) => any_written |= written,
            Err(e) => {
                eprintln!("{} {}: {e:#}", "x".red(), adapter.name().bold());
                failed.push(adapter.name().to_string());
            }
        }
    }

    // Optionally generate AGENTS.md as output — unless the source tool reads
    // AGENTS.md itself, in which case that file is the source.
    if let Some((agents_path, agents_content)) =
        generated_agents_md(project_root, &source_id, &project_cfg, &config)
    {
        any_output = true;
        if dry_run {
            preview_files(
                project_root,
                std::slice::from_ref(&(agents_path, agents_content)),
            )?;
        } else {
            let should_write = match std::fs::read_to_string(&agents_path) {
                Ok(existing) => !contents_match(&existing, &agents_content),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("failed to read {}", agents_path.display()))
                }
            };
            if should_write {
                std::fs::write(&agents_path, &agents_content)?;
                any_written = true;
                println!(
                    "{} {} (generated from {})",
                    ">".green(),
                    "AGENTS.md".bold(),
                    source_id
                );
            }
        }
    }

    if !failed.is_empty() {
        bail!(
            "{} could not be synced (see above); the other tools were.",
            failed.join(", ")
        );
    }

    if !dry_run && codex_reads_agents_md {
        warn_codex_instruction_budget(project_root);
    }

    if !any_output {
        print_no_other_tool();
    } else if !dry_run && !any_written && !any_stale {
        println!("{} All configs already in sync.", "=".green());
    }

    Ok(())
}

/// Print what a dry run would do to a target: each file it would create or
/// update (with its diff), and each orphan it would remove.
fn preview_target(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    output: &TargetOutput,
    clean: bool,
) -> Result<()> {
    println!("{} {} (dry-run):", ">".cyan(), target.name().bold());
    preview_files(project_root, &output.files)?;
    if clean {
        for path in target_orphans(project_root, source_id, target, output)? {
            println!(
                "    {} {}",
                "would remove".red(),
                path.strip_prefix(project_root).unwrap_or(&path).display()
            );
        }
    }
    Ok(())
}

fn preview_files(project_root: &Path, files: &[(std::path::PathBuf, String)]) -> Result<()> {
    for (path, expected) in files {
        let rel = path.strip_prefix(project_root).unwrap_or(path).display();
        if path.exists() {
            let existing = std::fs::read_to_string(path)?;
            if contents_match(&existing, expected) {
                println!("    {} {rel}", "unchanged".dimmed());
            } else {
                println!("    {} {rel}", "would update".yellow());
                print_diff(path, &existing, expected);
            }
        } else {
            println!("    {} {rel}", "would create".green());
        }
    }
    Ok(())
}

/// Write a target's files, then remove its orphans; whether anything changed.
fn write_and_clean_target(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    output: &TargetOutput,
    clean: bool,
    verbose: bool,
) -> Result<bool> {
    let report = adapters::write_files(target, &output.files)?;
    let mut changed = !report.files_written.is_empty();
    if changed {
        println!("{} {}:", ">".green(), target.name().bold());
        for path in &report.files_written {
            println!(
                "    {} {}",
                "wrote".green(),
                path.strip_prefix(project_root).unwrap_or(path).display()
            );
        }
    }
    if verbose {
        for path in &report.files_unchanged {
            println!(
                "    {} {}",
                "unchanged".dimmed(),
                path.strip_prefix(project_root).unwrap_or(path).display()
            );
        }
    }
    if clean {
        let managed_dirs = target_managed_dirs(project_root, source_id, target);
        let cleaned = adapters::clean_orphans_where(&managed_dirs, &output.expected, |path| {
            output.guard.may_delete(path)
        })?;
        for path in cleaned {
            changed = true;
            println!(
                "    {} {}",
                "cleaned".red(),
                path.strip_prefix(project_root).unwrap_or(&path).display()
            );
        }
    }
    Ok(changed)
}

/// Codex loads at most `project_doc_max_bytes` (32 KiB by default) of
/// instruction files and truncates the rest
/// (`DEFAULT_PROJECT_DOC_MAX_BYTES`, codex-rs/config/src/config_toml.rs;
/// core/src/agents_md.rs).
const CODEX_INSTRUCTION_BUDGET: u64 = 32 * 1024;

fn warn_codex_instruction_budget(project_root: &Path) {
    let size = std::fs::metadata(project_root.join("AGENTS.md")).map_or(0, |m| m.len());
    if size > CODEX_INSTRUCTION_BUDGET {
        eprintln!(
            "  {} Codex CLI: AGENTS.md is {} KiB, and Codex reads only the first 32 KiB \
             (`project_doc_max_bytes`): move content into skills or rules, or raise \
             `project_doc_max_bytes` in ~/.codex/config.toml",
            "!".yellow(),
            size.div_ceil(1024)
        );
    }
}

/// Warn about capabilities lost when syncing to this adapter.
fn warn_capability_loss(
    adapter: &dyn AiToolAdapter,
    project_root: &Path,
    config: &NormalizedConfig,
) {
    // Counted as the tool gets them: the plugins it cannot hold, flattened.
    let warnings = adapter.warnings(project_root, config);
    let flat = crate::plugins::flatten_for(config, adapter.plugin_shape());
    let config: &NormalizedConfig = flat.as_ref().map_or(config, |(flat, _)| flat);
    let caps = adapter.capabilities();

    if !caps.activation_modes {
        let has_non_always = config
            .rules
            .iter()
            .any(|r| !matches!(r.activation, crate::config::ActivationMode::Always));
        if has_non_always {
            eprintln!(
                "  {} {} does not support activation modes — all rules will be always-on",
                "!".yellow(),
                adapter.name()
            );
        }
    }

    if !caps.skills && !config.skills.is_empty() {
        eprintln!(
            "  {} {} does not support skills — {} skill(s) will be skipped",
            "!".yellow(),
            adapter.name(),
            config.skills.len()
        );
    }

    if !caps.agents && !config.agents.is_empty() {
        eprintln!(
            "  {} {} does not support agents — {} agent(s) will be skipped",
            "!".yellow(),
            adapter.name(),
            config.agents.len()
        );
    }

    if !caps.mcp && !config.mcp_servers.is_empty() {
        eprintln!(
            "  {} {} does not support MCP servers — {} server(s) will be skipped",
            "!".yellow(),
            adapter.name(),
            config.mcp_servers.len()
        );
    }

    if let (Err(reason), false) = (adapter.holds_hooks(), config.hooks.is_empty()) {
        eprintln!(
            "  {} {} does not get the project's hooks: {reason}",
            "!".yellow(),
            adapter.name()
        );
    }

    if !adapter.holds_plugin_refs() && !config.plugin_refs.is_empty() {
        let ids: Vec<String> = config.plugin_refs.iter().map(|r| r.id()).collect();
        eprintln!(
            "  {} {} has no project setting that enables a marketplace plugin — not enabled \
             there: {}",
            "!".yellow(),
            adapter.name(),
            ids.join(", ")
        );
    }

    for warning in warnings {
        eprintln!("  {} {}: {}", "!".yellow(), adapter.name(), warning);
    }
}

/// Run the `remove` command.
pub fn run_remove(project_root: &Path, tools: &[String], verbose: bool) -> Result<()> {
    let project_cfg = ProjectConfig::load(project_root)?;
    check_renamed_ids(tools.iter().map(String::as_str))?;
    let (config, source_id) = resolve_config(project_root, None, &project_cfg, verbose)?;

    let adapters = adapters::all_adapters();

    // A file the source or another tool that stays also generates is never
    // removed: `.agents/skills/` belongs to Codex and Zed at once. Nor is
    // a file the source reads (a Kilo Code source reading `CLAUDE.md`).
    let source_files = source_files_for(project_root, &source_id, &config);
    let mut kept = std::collections::HashSet::new();
    let mut kept_dirs = Vec::new();
    for adapter in &adapters {
        let is_source = adapter.id() == source_id;
        if !is_source && (tools.iter().any(|t| t == adapter.id()) || !adapter.detect(project_root))
        {
            continue;
        }
        let generated = match adapter.generate(project_root, &config) {
            Err(_) if !is_source => {
                // Another tool's unreadable settings file must not block the
                // removal (as in migrate). The files it generates besides
                // its MCP settings (shared files, never removed) and what it
                // manages stay protected.
                kept_dirs.extend(
                    adapter
                        .managed_directories(project_root)
                        .into_iter()
                        .map(|dir| dir.path),
                );
                let without_servers = NormalizedConfig {
                    mcp_servers: Vec::new(),
                    ..config.clone()
                };
                adapter.generate(project_root, &without_servers)?
            }
            result => result?,
        };
        kept.extend(generated.into_iter().map(|(path, _)| path));
    }

    warn_unknown_tools(tools);

    let mut any_removed = false;
    let mut hand_written = Vec::new();
    // A file reached through a symbolic link (`.cursor/skills ->
    // ../.claude/skills`) lives elsewhere: it stays when that is something
    // the source reads, or that a tool that stays generates or manages. So
    // does a file the source or a staying tool reaches through a link of
    // its own (`.agents/skills -> ../.claude/skills`, Codex staying).
    let mut walk = LinkWalk::new(project_root);
    let mut protected = None;
    let source_dirs = source_locations(project_root, &source_id);
    let linked_owners = walk.linked(kept.iter().chain(&kept_dirs).chain(&source_dirs));
    // A link out of the project leads to files that are not its to delete.
    let canonical_root = std::fs::canonicalize(project_root).ok();

    for adapter in &adapters {
        if !tools.iter().any(|t| t == adapter.id()) {
            continue;
        }

        let generated = adapter.generate(project_root, &config)?;
        let mut removed_files = Vec::new();
        // Told apart before anything is deleted: a marker goes with its folder.
        let own: Vec<bool> = generated
            .iter()
            .map(|(path, content)| is_conformes_file(project_root, path, content))
            .collect();

        for ((path, _), own) in generated.iter().zip(own) {
            let behind_a_link = is_beneath(path, &linked_owners)
                || (walk.first_link(path).is_some() && {
                    let protected = protected.get_or_insert_with(|| {
                        let mut paths = source_read_paths(project_root, &source_id, &config);
                        paths.extend(
                            kept.iter()
                                .chain(kept_dirs.iter())
                                .map(|p| adapters::resolved_path(p)),
                        );
                        paths
                    });
                    is_beneath(path, protected)
                        || canonical_root
                            .as_ref()
                            .is_some_and(|root| !adapters::resolved_path(path).starts_with(root))
                });
            if adapter.is_shared_file(path)
                || kept.contains(path)
                || kept_dirs.iter().any(|dir| path.starts_with(dir))
                || is_source_file(path, &source_files)
                || behind_a_link
            {
                if verbose && path.exists() {
                    println!(
                        "  {} preserved shared config {}",
                        "-".dimmed(),
                        path.strip_prefix(project_root).unwrap_or(path).display()
                    );
                }
                continue;
            }
            if !path.exists() {
                continue;
            }
            if own {
                std::fs::remove_file(path)?;
                removed_files.push(path.clone());
            } else {
                hand_written.push(path.clone());
            }
        }
        prune_empty_parents(project_root, &removed_files, &[]);

        if !removed_files.is_empty() {
            any_removed = true;
            println!("{} {}:", "x".red(), adapter.name().bold());
            for path in &removed_files {
                println!(
                    "    {} {}",
                    "removed".red(),
                    path.strip_prefix(project_root).unwrap_or(path).display()
                );
            }
        } else if verbose {
            println!(
                "  {} {} (no files to remove)",
                "-".dimmed(),
                adapter.name().dimmed()
            );
        }
        warn_still_detected(project_root, adapter.as_ref());
    }

    if !hand_written.is_empty() {
        println!(
            "{} Kept, since they are not what conforme generates from the source (written or \
             edited by hand, or not synced since the source changed):",
            "!".yellow()
        );
        for path in &hand_written {
            println!(
                "    {}",
                path.strip_prefix(project_root).unwrap_or(path).display()
            );
        }
        println!(
            "  Delete them yourself, or run {} first if the source should replace them.",
            "conforme sync".bold()
        );
    } else if !any_removed {
        println!("{} No files to remove.", "=".green());
    }

    Ok(())
}

/// Whether the file at `path`, which conforme would generate with `content`,
/// is conforme's: it holds that content, or sits in a skill or plugin folder
/// marked as conforme's copy. Any other file there is the user's, and so is a
/// Codex sidecar holding settings conforme only kept.
fn is_conformes_file(project_root: &Path, path: &Path, content: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|existing| {
        contents_match(&existing, content)
            && !crate::skills::has_own_codex_settings(path, &existing)
    }) || path
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != project_root)
        .any(|dir| {
            [crate::skills::SKILL_MARKER, crate::plugins::PLUGIN_MARKER]
                .iter()
                .any(|marker| dir.join(marker).is_file())
        })
}

/// The source `check` and `diff` compare against, refused where `sync` would
/// refuse it: they never report as in sync, or preview, what sync would not
/// write.
fn checked_source(
    project_root: &Path,
    from: Option<&str>,
    project_cfg: &ProjectConfig,
    verbose: bool,
) -> Result<(NormalizedConfig, String)> {
    let (config, source_id) = resolve_config(project_root, from, project_cfg, verbose)?;
    refuse_source_changed_by_hand(project_root, &source_id)?;
    if !validate::validate(&config, verbose) {
        bail!("Validation failed. Fix the errors above, then run `conforme sync`.");
    }
    if !config.is_empty() {
        refuse_hand_written_agents_md(project_root, &source_id, project_cfg, &config)?;
    }
    Ok((config, source_id))
}

/// A target's files that differ from what sync writes, then the orphans it
/// would remove (when cleaning is on).
fn target_differences(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    config: &NormalizedConfig,
    source_files: &[std::path::PathBuf],
    clean: bool,
) -> Result<(TargetOutput, Vec<std::path::PathBuf>)> {
    let output = target_output(project_root, source_id, target, config, source_files)?;
    let mut differing = differing_files(&output.files)?;
    differing.extend(output.stale.iter().cloned());
    if clean {
        differing.extend(target_orphans(project_root, source_id, target, &output)?);
    }
    Ok((output, differing))
}

/// Remove the directories that deleting `removed` left empty, and the empty
/// directories among `dirs` (a migrated tool's own, emptied by an earlier
/// sync), with every parent they leave empty, up to (not including) the
/// project root: a directory left behind would keep the tool detected
/// (`.cursor/`), so the next sync would write everything back. Deepest
/// first, so the order of the paths does not matter.
fn prune_empty_parents(
    project_root: &Path,
    removed: &[std::path::PathBuf],
    dirs: &[std::path::PathBuf],
) {
    let mut candidates: Vec<&Path> = removed
        .iter()
        .flat_map(|path| path.ancestors().skip(1))
        .chain(dirs.iter().flat_map(|dir| dir.ancestors()))
        .filter(|dir| *dir != project_root && dir.starts_with(project_root))
        .collect();
    candidates.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    candidates.dedup();
    for dir in candidates {
        if adapters::is_real_dir(dir) {
            // Fails, as it should, while the directory holds anything.
            std::fs::remove_dir(dir).ok();
        }
    }
}

/// Say that a tool whose files were removed is still detected, and how to
/// stop syncing it.
fn warn_still_detected(project_root: &Path, adapter: &dyn AiToolAdapter) {
    if adapter.detect(project_root) {
        println!(
            "  {} {} is still detected, so the next sync writes its files back: add \"{}\" to `exclude` in .conformerc.toml to stop syncing it",
            "!".yellow(),
            adapter.name(),
            adapter.id()
        );
    }
}

/// Point `source` in `.conformerc.toml` at `output` when it named `source`,
/// keeping the file's comments and layout.
fn retarget_conformerc(project_root: &Path, source: &str, output: &str) -> Result<bool> {
    let path = project_root.join(".conformerc.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(false);
    };
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .with_context(|| format!("invalid {}", path.display()))?;
    let Some(value) = document
        .get_mut("source")
        .and_then(toml_edit::Item::as_value_mut)
        .filter(|v| v.as_str() == Some(source))
    else {
        return Ok(false);
    };
    let decor = value.decor().clone();
    *value = toml_edit::Value::from(output);
    *value.decor_mut() = decor;
    std::fs::write(&path, document.to_string())?;
    Ok(true)
}

/// Run the `check` command.
pub fn run_check(project_root: &Path, from: Option<&str>, verbose: bool) -> Result<()> {
    let project_cfg = ProjectConfig::load(project_root)?;
    let (config, source_id) = checked_source(project_root, from, &project_cfg, verbose)?;

    let adapters = adapters::all_adapters();
    let mut out_of_sync = Vec::new();
    let mut stale = Vec::new();
    let source_files = source_files_for(project_root, &source_id, &config);
    // An empty source makes sync stop without writing anything: there is
    // nothing to compare, and what the other tools hold is stale.
    if config.is_empty() {
        bail!("{source_id} {NOTHING_TO_SYNC}, so nothing was checked.");
    }
    let targets = selected_targets(&adapters, project_root, &source_id, None, &project_cfg);
    let mut compared: Vec<String> = targets.iter().map(|a| a.name().to_string()).collect();
    warn_agents_md_readers_without_agents_md(project_root, &source_id, &targets, &config)?;
    let held = &Held::default();

    for adapter in targets {
        warn_rules_outside_agents_md(held, project_root, &source_id, adapter, &config)?;
        // An orphan sync would remove (a stale rule, a bundled file the source
        // dropped) is out of sync too.
        let (output, tool_diffs) = target_differences(
            project_root,
            &source_id,
            adapter,
            &config,
            &source_files,
            project_cfg.clean,
        )?;

        stale.extend(output.stale);
        if !tool_diffs.is_empty() {
            out_of_sync.push((adapter.name().to_string(), tool_diffs));
        } else if verbose {
            println!("{} {} in sync", "+".green(), adapter.name());
        }
    }

    // The AGENTS.md sync generates is an output like any other: Codex,
    // OpenCode, DeepSeek, Vibe and Kilo read it.
    if let Some(agents_md) = generated_agents_md(project_root, &source_id, &project_cfg, &config) {
        compared.push("AGENTS.md".to_string());
        let diffs = differing_files(&[agents_md])?;
        if !diffs.is_empty() {
            out_of_sync.push(("AGENTS.md".to_string(), diffs));
        }
    }

    if compared.is_empty() {
        print_no_other_tool();
        Ok(())
    } else if out_of_sync.is_empty() {
        println!(
            "{} All configs in sync ({}).",
            "+".green(),
            compared.join(", ")
        );
        Ok(())
    } else {
        println!("{} Configs out of sync:", "x".red());
        for (tool_name, files) in &out_of_sync {
            println!("  {} ({} files differ):", tool_name.bold(), files.len());
            for path in files {
                println!(
                    "    {}",
                    path.strip_prefix(project_root).unwrap_or(path).display()
                );
            }
        }
        println!();
        for path in &stale {
            println!(
                "{}: {STALE_INSTRUCTIONS}.",
                path.strip_prefix(project_root).unwrap_or(path).display()
            );
        }
        let to_sync: usize = out_of_sync.iter().map(|(_, files)| files.len()).sum();
        if to_sync > stale.len() {
            println!("Run {} to fix.", "conforme sync".bold());
        }
        std::process::exit(1);
    }
}

/// Run the `status` command.
pub fn run_status(project_root: &Path, _verbose: bool) -> Result<()> {
    let has_agents = detect::has_agents_md(project_root);
    let tools = detect::detect_tools(project_root);
    let project_cfg = ProjectConfig::load(project_root)?;

    println!("{}", "Tool Status".bold().underline());
    println!();

    // Source info
    if let Some(ref source) = project_cfg.source {
        println!("  {:<20} {}", "Source:".bold(), source.green());
    } else if has_agents {
        println!(
            "  {:<20} {}",
            "Source:".bold(),
            "AGENTS.md (default)".green()
        );
    } else {
        println!("  {:<20} {}", "Source:".bold(), "Not configured".red());
    }

    // AGENTS.md status
    if has_agents {
        println!(
            "  {:<20} {:<12} {}",
            "AGENTS.md",
            "Yes".green(),
            match project_cfg.source.as_deref() {
                None => "Source of truth",
                // Codex, OpenCode, DeepSeek, Vibe, Kilo (and Claude Code or Gemini
                // CLI when they fall back to it) read AGENTS.md as their config.
                Some(source)
                    if find_adapter(source).is_some_and(|a| a.reads_agents_md(project_root))
                        || is_source_file(
                            &project_root.join("AGENTS.md"),
                            &source_files(project_root, source),
                        ) =>
                {
                    "Source's own file"
                }
                Some(_) if project_cfg.generate_agents_md => "Generated output",
                Some(_) => "Not managed",
            }
            .dimmed()
        );
    } else {
        println!(
            "  {:<20} {:<12} {}",
            "AGENTS.md",
            "No".red(),
            "Run `conforme init` to create".dimmed()
        );
    }

    // Check sync status for each tool. A source that cannot be read says
    // why; one that reads back empty has nothing to compare.
    let resolved = resolve_config(project_root, None, &project_cfg, false);
    let no_source = (project_cfg.source.is_none() && !has_agents).then(|| "No source".to_string());
    let (config, source_id, blocked) = match resolved {
        Ok((config, id)) if config.is_empty() => {
            println!(
                "  {:<20} {}",
                "",
                format!("{id} has nothing to sync").yellow()
            );
            (config, id, Some("Nothing to sync".to_string()))
        }
        Ok((config, id)) => (config, id, None),
        Err(e) => {
            if no_source.is_none() {
                println!(
                    "  {:<20} {}",
                    "",
                    format!("cannot read the source: {e:#}").red()
                );
            }
            (
                NormalizedConfig::default(),
                project_cfg.source.clone().unwrap_or_default(),
                Some(no_source.unwrap_or_else(|| "Source unreadable".to_string())),
            )
        }
    };

    let adapters = adapters::all_adapters();
    let selected: Vec<&str> =
        selected_targets(&adapters, project_root, &source_id, None, &project_cfg)
            .iter()
            .map(|a| a.id())
            .collect();
    let source_files = source_files_for(project_root, &source_id, &config);
    for (tool, adapter) in tools.iter().zip(adapters.iter()) {
        let detected_str = if tool.detected {
            "Yes".green().to_string()
        } else {
            "No".dimmed().to_string()
        };

        let sync_status = if !tool.detected {
            "--".dimmed().to_string()
        } else if adapter.id() == source_id.as_str() {
            "Source".cyan().to_string()
        } else if let Some(blocked) = &blocked {
            blocked.dimmed().to_string()
        } else if !selected.contains(&adapter.id()) {
            "Excluded".dimmed().to_string()
        } else {
            match target_differences(
                project_root,
                &source_id,
                adapter.as_ref(),
                &config,
                &source_files,
                project_cfg.clean,
            ) {
                Ok((_, differing)) if differing.is_empty() => "In sync".green().to_string(),
                Ok(_) => "Out of sync".yellow().to_string(),
                Err(e) => format!("{}: {e:#}", "Error".red()),
            }
        };

        println!("  {:<20} {:<12} {}", tool.name, detected_str, sync_status);
    }

    println!();
    Ok(())
}

/// The orphans `sync` would remove from a target's managed directories (see
/// [`adapters::find_orphans`]).
fn target_orphans(
    project_root: &Path,
    source_id: &str,
    target: &dyn AiToolAdapter,
    output: &TargetOutput,
) -> Result<Vec<std::path::PathBuf>> {
    Ok(adapters::find_orphans(
        &target_managed_dirs(project_root, source_id, target),
        &output.expected,
    )?
    .into_iter()
    .filter(|path| output.guard.may_delete(path))
    .collect())
}

/// The generated files whose content on disk differs (or that are missing).
fn differing_files(generated: &[(std::path::PathBuf, String)]) -> Result<Vec<std::path::PathBuf>> {
    let mut differing = Vec::new();
    for (path, expected) in generated {
        let in_sync = path.exists() && contents_match(&std::fs::read_to_string(path)?, expected);
        if !in_sync {
            differing.push(path.clone());
        }
    }
    Ok(differing)
}

/// Run the `diff` command.
pub fn run_diff(
    project_root: &Path,
    only: Option<&[String]>,
    from: Option<&str>,
    verbose: bool,
) -> Result<()> {
    let project_cfg = ProjectConfig::load(project_root)?;
    check_renamed_ids(only.into_iter().flatten().map(String::as_str))?;
    warn_unknown_tools(only.into_iter().flatten());
    let (config, source_id) = checked_source(project_root, from, &project_cfg, verbose)?;

    let adapters = adapters::all_adapters();
    let mut any_diff = false;
    let source_files = source_files_for(project_root, &source_id, &config);
    type Output = (
        String,
        Vec<(std::path::PathBuf, String)>,
        Vec<std::path::PathBuf>,
        Vec<std::path::PathBuf>,
    );
    let mut outputs: Vec<Output> = Vec::new();
    if !config.is_empty() {
        for adapter in selected_targets(&adapters, project_root, &source_id, only, &project_cfg) {
            let output = target_output(project_root, &source_id, adapter, &config, &source_files)?;
            let orphans = if project_cfg.clean {
                target_orphans(project_root, &source_id, adapter, &output)?
            } else {
                Vec::new()
            };
            outputs.push((
                adapter.name().to_string(),
                output.files,
                orphans,
                output.stale,
            ));
        }
        if let Some(agents_md) =
            generated_agents_md(project_root, &source_id, &project_cfg, &config)
        {
            outputs.push((
                "AGENTS.md".to_string(),
                vec![agents_md],
                Vec::new(),
                Vec::new(),
            ));
        }
    }

    for (name, generated, orphans, stale) in &outputs {
        let mut tool_has_diff = false;
        let left_over = orphans
            .iter()
            .map(|path| (path, "orphan, sync removes it"))
            .chain(stale.iter().map(|path| (path, STALE_INSTRUCTIONS)));
        for (path, why) in left_over {
            if !tool_has_diff {
                println!("{} {}:", ">".cyan(), name.bold());
                tool_has_diff = true;
                any_diff = true;
            }
            let rel_path = path.strip_prefix(project_root).unwrap_or(path);
            println!("  {}: {}", rel_path.display().to_string().bold(), why.red());
        }

        for (path, expected) in generated {
            let existing = if path.exists() {
                std::fs::read_to_string(path)?
            } else {
                String::new()
            };

            if !contents_match(&existing, expected) {
                if !tool_has_diff {
                    println!("{} {}:", ">".cyan(), name.bold());
                    tool_has_diff = true;
                    any_diff = true;
                }
                let rel_path = path.strip_prefix(project_root).unwrap_or(path);
                println!("  {}:", rel_path.display().to_string().bold());
                print_diff(path, &existing, expected);
            }
        }
    }

    if config.is_empty() {
        eprintln!("{} {source_id} {NOTHING_TO_SYNC}.", "!".yellow());
    } else if outputs.is_empty() {
        print_no_other_tool();
    } else if !any_diff {
        println!("{} All configs in sync.", "+".green());
    }

    Ok(())
}

/// Print a unified diff between two versions of a file, without the secrets
/// they hold (see [`Redactor`]).
fn print_diff(path: &Path, old: &str, new: &str) {
    let redactor = Redactor::new(path, &[old, new]);
    let diff = TextDiff::from_lines(old, new);
    for change in diff.iter_all_changes() {
        let line = redactor.line(&change.to_string());
        match change.tag() {
            ChangeTag::Delete => print!("    {}", format!("-{line}").red()),
            ChangeTag::Insert => print!("    {}", format!("+{line}").green()),
            ChangeTag::Equal => {}
        }
    }
}

/// Run the `migrate` command: read from source, write to output, delete source files.
pub fn run_migrate(
    project_root: &Path,
    source: &str,
    output: &str,
    dry_run: bool,
    verbose: bool,
) -> Result<()> {
    check_renamed_ids([source, output])?;
    if source == output {
        bail!("Source and output tools cannot be the same.");
    }

    let adapters = adapters::all_adapters();
    let known_ids: Vec<&str> = adapters.iter().map(|a| a.id()).collect();

    let source_adapter = adapters.iter().find(|a| a.id() == source).ok_or_else(|| {
        anyhow::anyhow!(
            "Unknown source tool '{}'. Known tools: {}",
            source,
            known_ids.join(", ")
        )
    })?;

    let output_adapter = adapters.iter().find(|a| a.id() == output).ok_or_else(|| {
        anyhow::anyhow!(
            "Unknown output tool '{}'. Known tools: {}",
            output,
            known_ids.join(", ")
        )
    })?;

    if !source_adapter.detect(project_root) {
        bail!(
            "{} is not detected in this project. Cannot read config from it.",
            source_adapter.name()
        );
    }

    // Read config from source. Its plugins stay whole for the output, which
    // holds them as bundles when it can (as `sync` writes them); everything
    // else (validation, AGENTS.md, the source files to delete, what the
    // other tools keep) works on the flattened config, as before.
    let source_config =
        gated_hooks(
            checked_plugins(source_adapter.read(project_root).with_context(|| {
                format!("failed to read config from {}", source_adapter.name())
            })?)?,
            &ProjectConfig::load(project_root)?,
        );
    let config = flattened(&source_config)?;
    if source == "opencode" {
        if let Some(notice) = adapters::opencode::opencode_1_notice(project_root) {
            eprintln!("  {} OpenCode: {notice}", "!".yellow());
        }
    }

    if verbose {
        println!(
            "  Source: {} ({} rules, {} skills, {} agents, {} MCP servers)",
            source_adapter.name().bold(),
            config.rules.len(),
            config.skills.len(),
            config.agents.len(),
            config.mcp_servers.len(),
        );
    }

    // What sync would refuse, migrate refuses too: it deletes the source.
    if !validate::validate(&config, verbose) {
        bail!("Validation failed. Fix the errors above before migrating.");
    }
    if config.is_empty() {
        bail!(
            "{} has no instructions, rules, skills, agents or MCP servers: nothing to migrate.",
            source_adapter.name()
        );
    }

    // Warn about capability loss on the output adapter
    warn_capability_loss(output_adapter.as_ref(), project_root, &config);

    // The output leaves a skills directory it shares with the source
    // (`.agents/skills/` for Codex and Zed) alone, as `sync` does: the
    // skills there are already the output's, and regenerating them would drop
    // frontmatter conforme does not model and flatten nested skills.
    // A plugin is a bundle in an output that holds bundles (Codex, Vibe,
    // Antigravity): flattened there, it would be written twice, loose and in
    // the bundle a previous sync left.
    let mut output_config = target_config(
        project_root,
        source,
        output_adapter.as_ref(),
        &source_config,
    )
    .into_owned();

    // Codex, OpenCode, DeepSeek, Vibe and Kilo (and Gemini CLI when it only loads
    // AGENTS.md) keep their instructions in AGENTS.md: generating nothing
    // for them would delete the source's instructions and rules into nothing.
    // Tools that keep using the project after the migration: the output and
    // every other detected tool.
    let staying: Vec<&Box<dyn AiToolAdapter>> = adapters
        .iter()
        .filter(|a| a.id() == output || (a.id() != source && a.detect(project_root)))
        .collect();
    let staying_tools: Vec<&dyn AiToolAdapter> = staying.iter().map(|a| a.as_ref()).collect();
    let held = &Held::default();
    let (agents_md, carried) = migrated_agents_md(
        held,
        project_root,
        source_adapter.as_ref(),
        output_adapter.as_ref(),
        &staying_tools,
        &config,
    )?;
    // The sections carried from an earlier switch's AGENTS.md that the output
    // holds in its own files are written there: the new AGENTS.md leaves them
    // out, keeping only those the output cannot hold.
    output_config.skills.extend(carried.skills);
    output_config.agents.extend(carried.agents);
    output_config.mcp_servers.extend(carried.mcp_servers);
    // So are the sections the generated AGENTS.md kept because the source
    // could not hold them (an agent, with Zed as the source): the output
    // writes those it holds, the next AGENTS.md keeps the others.
    let kept_in_agents_md =
        carried_agents_md_sections(&project_root.join("AGENTS.md"), source, &config);
    let same =
        |a: &str, b: &str| crate::config::sanitize_name(a) == crate::config::sanitize_name(b);
    for skill in kept_in_agents_md.skills {
        if !output_config
            .skills
            .iter()
            .any(|s| same(&s.name, &skill.name))
        {
            output_config.skills.push(skill);
        }
    }
    for agent in kept_in_agents_md.agents {
        if !output_config
            .agents
            .iter()
            .any(|a| same(&a.name, &agent.name))
        {
            output_config.agents.push(agent);
        }
    }
    for server in kept_in_agents_md.mcp_servers {
        if !output_config
            .mcp_servers
            .iter()
            .any(|s| s.name == server.name)
        {
            output_config.mcp_servers.push(server);
        }
    }

    // Collect source files to delete (generated files for the source adapter)
    let source_files = source_adapter.generate(project_root, &config)?;
    // A file a staying tool generates is never deleted, even when it sits in
    // a directory it shares with the source.
    let mut kept_paths = std::collections::HashSet::new();
    let mut staying_dirs = Vec::new();
    for adapter in &staying {
        let adapter_config = target_config(project_root, source, adapter.as_ref(), &config);
        // Another tool's unreadable settings file must not block the
        // migration; its managed directories below are still protected.
        let generated = match adapter.generate(project_root, &adapter_config) {
            Err(e) if adapter.id() == output => return Err(e),
            result => result.unwrap_or_default(),
        };
        kept_paths.extend(generated.into_iter().map(|(path, _)| path));
        staying_dirs.extend(
            adapter
                .managed_directories(project_root)
                .into_iter()
                .map(|dir| dir.path),
        );
    }
    // What the output cannot hold stays where it is: skills or agents for a
    // tool without them (`sync` warned about it above).
    let lost = unheld_skills_and_agents(held, project_root, output_adapter.as_ref(), &config)?;
    if !lost.skills.is_empty() || !lost.agents.is_empty() {
        kept_paths.extend(
            source_adapter
                .generate(project_root, &lost)?
                .into_iter()
                .map(|(path, _)| path),
        );
        kept_paths.extend(lost_agent_files(
            project_root,
            source_adapter.as_ref(),
            &lost,
        )?);
    }
    for path in hidden_agent_files(project_root, source_adapter.as_ref(), &config)? {
        eprintln!(
            "  {} {} is kept: {} does not load that agent (it is turned off, or another one has \
             its name), so it is not migrated; a later sync to {} may delete it, move it \
             elsewhere to keep it",
            "!".yellow(),
            path.strip_prefix(project_root).unwrap_or(&path).display(),
            source_adapter.name(),
            source_adapter.name()
        );
        kept_paths.insert(path);
    }
    // An output file reached through a link into the source's files
    // (`AGENTS.md -> CLAUDE.md`, `.kiro/steering -> ../.claude/rules`) would
    // be written into a file that is deleted below, or that the source tool
    // keeps reading: the link is removed before the output is written, which
    // gets a file or a directory of its own.
    // Of the links on the way, the one replaced is the one that leads into
    // the source: a `.kiro` linked to a folder of the user's is left alone.
    let source_paths = source_read_paths(project_root, source, &config);
    let mut replaced_links: Vec<std::path::PathBuf> = Vec::new();
    for (path, _) in output_adapter
        .generate(project_root, &output_config)?
        .iter()
        .chain(agents_md.iter())
    {
        let into_source = LinkWalk::new(project_root)
            .links(path)
            .into_iter()
            .find(|link| is_beneath(link, &source_paths));
        if let Some(link) = into_source {
            if !replaced_links.contains(&link) {
                replaced_links.push(link);
            }
        }
    }
    let staying_dirs_left: Vec<std::path::PathBuf> = staying_dirs
        .iter()
        .filter(|dir| !replaced_links.iter().any(|link| dir.starts_with(link)))
        .cloned()
        .collect();
    // Migrating away from a tool clears what conforme manages in its
    // directories, except a directory a staying tool manages too (as
    // spelled, or through a link that stays): everything in it (bundled
    // skill scripts included) belongs to that tool.
    let source_managed_dirs: Vec<adapters::ManagedDir> = source_adapter
        .managed_directories(project_root)
        .into_iter()
        .filter(|dir| !is_one_of(&dir.path, &staying_dirs_left))
        .collect();
    // A skill folder the output does not get whole stays (see
    // [`uncarried_skill_folders`]); text files (scripts, references) are
    // copied.
    let uncarried_skill_dirs: Vec<std::path::PathBuf> = source_adapter
        .managed_directories(project_root)
        .iter()
        .filter(|dir| dir.kind == adapters::ManagedKind::Skills)
        .flat_map(|dir| uncarried_skill_folders(dir, &lost))
        .collect();
    // A source file may really be a staying tool's: reached through a link
    // (`.claude/skills -> ../.agents/skills`), or the file a staying tool
    // reaches through a link of its own (`.agents/skills ->
    // ../.claude/skills`). It is kept. What sits behind a link replaced
    // above no longer counts: the output gets its own copy.
    let staying_owned = || {
        kept_paths
            .iter()
            .chain(staying_dirs.iter())
            .filter(|path| !replaced_links.iter().any(|link| path.starts_with(link)))
    };
    let staying_linked = LinkWalk::new(project_root).linked(staying_owned());
    let walk = std::cell::RefCell::new(LinkWalk::new(project_root));
    let staying_resolved = std::cell::OnceCell::new();
    let canonical_root = std::fs::canonicalize(project_root).ok();
    // A file the source does not load (notes beside Claude Code's agents) is
    // not one of its own, even where conforme would write an agent.
    let kept_dirs: Vec<adapters::ManagedDir> = source_adapter
        .managed_directories(project_root)
        .into_iter()
        .filter(|dir| dir.keep.is_some())
        .collect();
    let is_users = |path: &Path| {
        kept_dirs
            .iter()
            .any(|dir| path.starts_with(&dir.path) && dir.keep.is_some_and(|keep| keep(path)))
    };
    let is_kept = |path: &std::path::PathBuf| {
        if kept_paths.contains(path)
            || is_users(path)
            || staying_dirs.iter().any(|dir| path.starts_with(dir))
            || uncarried_skill_dirs.iter().any(|dir| path.starts_with(dir))
        {
            return true;
        }
        // A source file that is itself a link goes: removing it leaves the
        // file it points to (a staying tool's, or outside the project) as it
        // is, and a link left behind would dangle once that file moves.
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            return false;
        }
        if is_beneath(path, &staying_linked) {
            return true;
        }
        let through_a_link = walk.borrow_mut().first_link(path).is_some();
        through_a_link && {
            let staying = staying_resolved.get_or_init(|| {
                staying_owned()
                    .map(|p| adapters::resolved_path(p))
                    .collect::<Vec<_>>()
            });
            // A link out of the project (a skills folder shared between
            // projects) leads to files that are not this project's to delete.
            is_beneath(path, staying)
                || canonical_root
                    .as_ref()
                    .is_some_and(|root| !adapters::resolved_path(path).starts_with(root))
        }
    };
    let managed_files = |dir: &adapters::ManagedDir| -> Result<Vec<std::path::PathBuf>> {
        Ok(migrated_files(dir)?
            .into_iter()
            .filter(|path| !is_kept(path))
            .collect())
    };

    if dry_run {
        // Show what would be written
        let generated = output_adapter.generate(project_root, &output_config)?;
        println!(
            "{} {} (dry-run, would generate):",
            ">".cyan(),
            output_adapter.name().bold()
        );
        for link in &replaced_links {
            println!(
                "    {} {} (a link into {}'s files) with its own copy",
                "would replace".yellow(),
                link.strip_prefix(project_root).unwrap_or(link).display(),
                source_adapter.name()
            );
        }
        for (path, content) in generated.iter().chain(agents_md.iter()) {
            let rel = path.strip_prefix(project_root).unwrap_or(path);
            let behind_replaced_link = replaced_links.iter().any(|link| path.starts_with(link));
            if !path.exists() || behind_replaced_link {
                println!("    {} {}", "would create".green(), rel.display());
            } else if contents_match(&std::fs::read_to_string(path)?, content) {
                println!("    {} {}", "unchanged".dimmed(), rel.display());
            } else {
                println!("    {} {}", "would update".yellow(), rel.display());
            }
        }

        // Show what would be deleted
        println!(
            "{} {} (dry-run, would delete):",
            "x".cyan(),
            source_adapter.name().bold()
        );
        for (path, _) in &source_files {
            if path.exists() && !is_kept(path) {
                let rel = path.strip_prefix(project_root).unwrap_or(path);
                if source_adapter.is_shared_file(path) {
                    println!(
                        "    {} {}",
                        "would preserve shared config".yellow(),
                        rel.display()
                    );
                } else {
                    println!("    {} {}", "would remove".red(), rel.display());
                }
            }
        }
        // Also show managed directory contents (recursive)
        let mut removed: Vec<std::path::PathBuf> = source_files
            .iter()
            .map(|(path, _)| path)
            .filter(|path| path.exists() && !is_kept(path) && !source_adapter.is_shared_file(path))
            .filter_map(|path| removed_file_target(path))
            .collect();
        let removed_links: Vec<&std::path::PathBuf> = source_files
            .iter()
            .map(|(path, _)| path)
            .filter(|path| {
                std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
                    && !is_kept(path)
            })
            .collect();
        for dir in &source_managed_dirs {
            for path in managed_files(dir)? {
                removed.extend(removed_file_target(&path));
                if source_files.iter().any(|(p, _)| *p == path) {
                    continue;
                }
                let rel = path.strip_prefix(project_root).unwrap_or(&path);
                println!("    {} {}", "would remove".red(), rel.display());
            }
        }
        for (link, _) in root_links(project_root)
            .into_iter()
            .filter(|(link, target)| removed.contains(target) && !removed_links.contains(&link))
        {
            let rel = link.strip_prefix(project_root).unwrap_or(&link);
            println!(
                "    {} {} (a link to a removed file)",
                "would remove".red(),
                rel.display()
            );
        }
    } else {
        for link in &replaced_links {
            std::fs::remove_file(link).or_else(|_| std::fs::remove_dir(link))?;
        }

        // 1. Write output files
        let mut report = output_adapter.write(project_root, &output_config)?;
        if let Some((path, content)) = &agents_md {
            adapters::write_if_changed(path, content, &mut report)?;
        }
        if !report.files_written.is_empty() {
            println!("{} {}:", ">".green(), output_adapter.name().bold());
            for path in &report.files_written {
                println!(
                    "    {} {}",
                    "wrote".green(),
                    path.strip_prefix(project_root).unwrap_or(path).display()
                );
            }
        }

        // 2. Delete source files. What the managed directories hold is
        // listed first: a skill folder is told by its SKILL.md, which goes
        // with the source's own files just below.
        let mut managed = Vec::new();
        for dir in &source_managed_dirs {
            managed.extend(managed_files(dir)?);
        }
        let mut any_removed = false;
        let mut removed_paths = Vec::new();
        // A link at the project root to a file removed below
        // (`AGENTS.md -> CLAUDE.md`) would be left dangling, and a later
        // sync would write through it, bringing the old source back.
        let links = root_links(project_root);
        let mut removed_targets = Vec::new();

        for (path, _) in &source_files {
            if source_adapter.is_shared_file(path) || is_kept(path) {
                continue;
            }
            if path.exists() {
                removed_targets.extend(removed_file_target(path));
                std::fs::remove_file(path)?;
                removed_paths.push(path.clone());
            }
        }

        // Also clean managed directories (recursive)
        for path in managed {
            if path.exists() {
                removed_targets.extend(removed_file_target(&path));
                std::fs::remove_file(&path)?;
                removed_paths.push(path);
            }
        }
        for (link, target) in links {
            // Only a link that now points at nothing, because its file was
            // removed above (not one removed itself, nor one whose file is
            // still there).
            let dangling = std::fs::symlink_metadata(&link).is_ok() && !link.exists();
            if dangling && removed_targets.contains(&target) && !kept_paths.contains(&link) {
                std::fs::remove_file(&link)?;
                removed_paths.push(link);
            }
        }

        let source_dirs: Vec<std::path::PathBuf> = source_managed_dirs
            .iter()
            .map(|dir| dir.path.clone())
            .collect();
        prune_empty_parents(project_root, &removed_paths, &source_dirs);
        if !removed_paths.is_empty() {
            any_removed = true;
            println!("{} {}:", "x".red(), source_adapter.name().bold());
            for path in &removed_paths {
                println!(
                    "    {} {}",
                    "removed".red(),
                    path.strip_prefix(project_root).unwrap_or(path).display()
                );
            }
        }

        if report.files_written.is_empty() && !any_removed {
            println!("{} Nothing to do.", "=".green());
        } else {
            println!(
                "\n{} Migrated from {} to {}.",
                "+".green(),
                source_adapter.name().bold(),
                output_adapter.name().bold()
            );
        }
        // An AGENTS.md sync generated from the source now stands for the
        // output: setting `source` to it afterwards is no switch by hand.
        let agents_md_path = project_root.join("AGENTS.md");
        if let Ok(text) = std::fs::read_to_string(&agents_md_path) {
            if markdown::generated_from(&text) == Some(source) {
                let body = text.split_once('\n').map_or("", |(_, rest)| rest);
                std::fs::write(
                    &agents_md_path,
                    format!("{}\n{body}", markdown::generated_marker(output)),
                )?;
            }
        }
        if retarget_conformerc(project_root, source, output)? {
            println!("  {} .conformerc.toml: source = \"{output}\"", "+".green());
        }
        keep_unheld_in_agents_md(project_root, output_adapter.as_ref(), &lost)?;
        warn_still_detected(project_root, source_adapter.as_ref());
        // What migrate kept because the output cannot hold it (agents for
        // Zed, Zoo Code or Devin) is an orphan to the next sync, which reads
        // the output: name it before that sync deletes it. A source that
        // cannot be read now is the next sync's error to report.
        let _ = report_pending_orphans(project_root);
        if output == "codex" {
            warn_codex_instruction_budget(project_root);
        }
    }

    Ok(())
}

/// The skills and agents `migrate` carried over that the output cannot hold
/// (agents for Devin, Zoo Code, Zed or DeepSeek Harness), written as
/// `## Skill:` / `## Agent:` sections of the AGENTS.md that `sync` generates
/// from the output. That AGENTS.md keeps the sections its source cannot hold
/// (see [`carried_agents_md_sections`]), and a later `migrate` moves them to
/// an output that holds them; without them there, the next sync would delete
/// every tool's copy as an orphan, and the item would be gone. Nothing is
/// written when the output reads AGENTS.md itself (its `migrate` writes that
/// file whole), when `generate_agents_md` is off, or when AGENTS.md was
/// generated from another tool. An AGENTS.md without conforme's marker (the
/// previous source's own, OpenCode's or Codex's) is no source any more: the
/// next sync replaces it by the one it generates, carrying these sections.
fn keep_unheld_in_agents_md(
    project_root: &Path,
    output: &dyn AiToolAdapter,
    lost: &NormalizedConfig,
) -> Result<()> {
    if (lost.skills.is_empty() && lost.agents.is_empty())
        || output.reads_agents_md(project_root)
        || !ProjectConfig::load(project_root)?.generate_agents_md
    {
        return Ok(());
    }
    let path = project_root.join("AGENTS.md");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) if markdown::generated_from(&text).is_none_or(|from| from == output.id()) => text,
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("{}\n", markdown::generated_marker(output.id()))
        }
        Err(e) => return Err(e).with_context(|| format!("failed to read {}", path.display())),
    };
    let existing = markdown::parse_agents_md(&text).unwrap_or_default();
    let same =
        |a: &str, b: &str| crate::config::sanitize_name(a) == crate::config::sanitize_name(b);
    let kept = NormalizedConfig {
        skills: lost
            .skills
            .iter()
            .filter(|s| !existing.skills.iter().any(|e| same(&e.name, &s.name)))
            .cloned()
            .collect(),
        agents: lost
            .agents
            .iter()
            .filter(|a| !existing.agents.iter().any(|e| same(&e.name, &a.name)))
            .cloned()
            .collect(),
        ..Default::default()
    };
    if kept.skills.is_empty() && kept.agents.is_empty() {
        return Ok(());
    }
    let mut out = text.trim_end().to_string();
    out.push('\n');
    out.push_str(&markdown::export_as_agents_md(&kept));
    std::fs::write(&path, out)?;
    let names: Vec<String> = kept
        .skills
        .iter()
        .map(|s| format!("skill {}", s.name))
        .chain(kept.agents.iter().map(|a| format!("agent {}", a.name)))
        .collect();
    println!(
        "  {} AGENTS.md: kept {}, which {} cannot hold",
        "+".green(),
        names.join(", "),
        output.name()
    );
    Ok(())
}

/// Run the `add` command.
pub fn run_add(project_root: &Path, target: &AddTarget, verbose: bool) -> Result<()> {
    let agents_path = project_root.join("AGENTS.md");

    // With a tool source that does not read AGENTS.md, the next sync
    // regenerates AGENTS.md from that tool and the addition is lost.
    if let Some(source) = ProjectConfig::load(project_root)?.source {
        if find_adapter(&source).is_some_and(|a| !a.reads_agents_md(project_root)) {
            bail!(
                "the source is {source}, so AGENTS.md is regenerated from it on every sync; \
                 add the entry in {source}'s own files instead"
            );
        }
        // A source that reads AGENTS.md but, without one, reads a fallback
        // file (Antigravity GEMINI.md, Kilo CLAUDE.md): an AGENTS.md
        // created here would shadow that file, and the next sync would
        // rewrite it from AGENTS.md.
        if let Some(fallback) = agents_md_fallback_file(project_root, &source) {
            let file = fallback
                .strip_prefix(project_root)
                .unwrap_or(&fallback)
                .display()
                .to_string();
            bail!(
                "the source is {source}, which reads {file} because this project has no AGENTS.md; \
                 creating AGENTS.md would shadow {file}: add the entry to {file} or to {source}'s own rules instead"
            );
        }
    }

    // Read existing AGENTS.md or start fresh
    let mut content = if agents_path.exists() {
        std::fs::read_to_string(&agents_path)?
    } else {
        "# Project Instructions\n\n".to_string()
    };

    // Ensure trailing newline
    if !content.ends_with('\n') {
        content.push('\n');
    }

    // The comment that places an entry in a plugin, right after its heading.
    let plugin_line = |plugin: &Option<String>| {
        plugin
            .as_ref()
            .map(|p| format!("<!-- plugin: {p} -->\n"))
            .unwrap_or_default()
    };
    let in_plugin = |plugin: &Option<String>| {
        plugin
            .as_ref()
            .map(|p| format!(" in plugin '{}'", p.bold()))
            .unwrap_or_default()
    };
    // Written so that it reads back: in JSON when it holds a line break or
    // `-->`. A value already given in that form is kept.
    let text = |value: &str| markdown::encode_text(&markdown::decode_text(value));
    let (name, body) = match target {
        AddTarget::Rule { name, content, .. }
        | AddTarget::Skill { name, content, .. }
        | AddTarget::Agent { name, content, .. }
        | AddTarget::Plugin { name, content, .. } => (name, content.as_str()),
        AddTarget::Mcp { name, .. } => (name, ""),
    };
    // Each of these is written on one line, and a comment cut in two does not
    // read back: a glob rule would become always active.
    let or_empty = |value: &Option<String>| value.clone().unwrap_or_default();
    let one_line = match target {
        AddTarget::Rule {
            activation, plugin, ..
        } => vec![
            ("activation", activation.clone()),
            ("plugin", or_empty(plugin)),
        ],
        AddTarget::Skill { tools, plugin, .. } => {
            vec![("tools", tools.clone()), ("plugin", or_empty(plugin))]
        }
        AddTarget::Agent {
            model,
            tools,
            plugin,
            ..
        } => vec![
            ("model", or_empty(model)),
            ("tools", tools.clone()),
            ("plugin", or_empty(plugin)),
        ],
        AddTarget::Mcp {
            command,
            args,
            url,
            plugin,
            ..
        } => vec![
            ("command", or_empty(command)),
            ("args", args.clone()),
            ("url", or_empty(url)),
            ("plugin", or_empty(plugin)),
        ],
        AddTarget::Plugin { version, .. } => vec![("version", or_empty(version))],
    };
    for (field, value) in [("name", name.clone())].into_iter().chain(one_line) {
        if value.contains(['\n', '\r']) {
            bail!("the {field} holds a line break; AGENTS.md was not changed");
        }
    }
    if markdown::starts_a_section(body) {
        bail!(
            "the content holds a heading such as `## Rule:` or `## Skill:`, which starts a \
             section of its own in AGENTS.md; add that section by itself, or put the heading in \
             a code fence. AGENTS.md was not changed"
        );
    }
    let added = match target {
        AddTarget::Rule {
            name,
            activation,
            content: rule_content,
            plugin,
        } => {
            content.push_str(&format!("\n## Rule: {name}\n"));
            content.push_str(&plugin_line(plugin));
            content.push_str(&format!("<!-- activation: {activation} -->\n"));
            if !rule_content.is_empty() {
                content.push('\n');
                markdown::push_section_text(&mut content, rule_content);
            } else {
                content.push_str("\n<!-- Add rule content here -->\n");
            }
            format!("rule '{}'{}", name.bold(), in_plugin(plugin))
        }
        AddTarget::Skill {
            name,
            description,
            tools,
            content: skill_content,
            plugin,
        } => {
            content.push_str(&format!("\n## Skill: {name}\n"));
            content.push_str(&plugin_line(plugin));
            if !description.is_empty() {
                content.push_str(&format!("<!-- description: {} -->\n", text(description)));
            }
            if !tools.is_empty() {
                content.push_str(&format!("<!-- tools: {tools} -->\n"));
            }
            if !skill_content.is_empty() {
                content.push('\n');
                markdown::push_section_text(&mut content, skill_content);
            } else {
                content.push_str("\n<!-- Add skill content here -->\n");
            }
            format!("skill '{}'{}", name.bold(), in_plugin(plugin))
        }
        AddTarget::Agent {
            name,
            description,
            model,
            tools,
            content: agent_content,
            plugin,
        } => {
            content.push_str(&format!("\n## Agent: {name}\n"));
            content.push_str(&plugin_line(plugin));
            if !description.is_empty() {
                content.push_str(&format!("<!-- description: {} -->\n", text(description)));
            }
            if let Some(m) = model {
                content.push_str(&format!("<!-- model: {m} -->\n"));
            }
            if !tools.is_empty() {
                content.push_str(&format!("<!-- tools: {tools} -->\n"));
            }
            if !agent_content.is_empty() {
                content.push('\n');
                markdown::push_section_text(&mut content, agent_content);
            } else {
                content.push_str("\n<!-- Add agent instructions here -->\n");
            }
            format!("agent '{}'{}", name.bold(), in_plugin(plugin))
        }
        AddTarget::Mcp {
            name,
            command,
            args,
            url,
            plugin,
        } => {
            content.push_str(&format!("\n## MCP: {name}\n"));
            content.push_str(&plugin_line(plugin));
            if let Some(cmd) = command {
                content.push_str(&format!("<!-- command: {cmd} -->\n"));
                if !args.is_empty() {
                    content.push_str(&format!("<!-- args: {args} -->\n"));
                }
            } else if let Some(u) = url {
                content.push_str(&format!("<!-- url: {u} -->\n"));
            }
            content.push('\n');
            format!("MCP server '{}'{}", name.bold(), in_plugin(plugin))
        }
        AddTarget::Plugin {
            name,
            description,
            version,
            content: plugin_content,
        } => {
            content.push_str(&format!("\n## Plugin: {name}\n"));
            if !description.is_empty() {
                content.push_str(&format!("<!-- description: {} -->\n", text(description)));
            }
            if let Some(v) = version {
                content.push_str(&format!("<!-- version: {v} -->\n"));
            }
            if !plugin_content.is_empty() {
                content.push('\n');
                markdown::push_section_text(&mut content, plugin_content);
            }
            format!("plugin '{}'", name.bold())
        }
    };

    // The addition must leave a config sync accepts: a duplicate or colliding
    // name, or a glob activation without a pattern, is refused here rather
    // than breaking every later sync.
    let parsed = parse_agents_md_flat(&content)
        .context("the entry would not read back; AGENTS.md was not changed")?;
    if !validate::validate(&parsed, verbose) {
        bail!("Validation failed; AGENTS.md was not changed.");
    }
    std::fs::write(&agents_path, &content)?;
    println!("{} Added {added}", "+".green());

    if verbose {
        println!("  Updated AGENTS.md");
    }

    Ok(())
}

/// The AGENTS.md `migrate` writes when the output keeps its instructions
/// there (it reads AGENTS.md and generates nothing for instructions or
/// rules), or `None`, with the skill, agent and MCP sections it carries over
/// from an existing AGENTS.md (see [`sections_missing_from`]): the output must
/// write those it holds, since the new AGENTS.md leaves them out. An existing
/// AGENTS.md whose text the source lacks, and that the source does not read
/// itself, is refused rather than overwritten.
fn migrated_agents_md(
    held: &Held,
    project_root: &Path,
    source: &dyn AiToolAdapter,
    output: &dyn AiToolAdapter,
    staying: &[&dyn AiToolAdapter],
    config: &NormalizedConfig,
) -> Result<(Option<(std::path::PathBuf, String)>, NormalizedConfig)> {
    let none = || (None, NormalizedConfig::default());
    if !keeps_instructions_only_in_agents_md(project_root, output, config)? {
        return Ok(none());
    }
    let path = project_root.join("AGENTS.md");
    if source.source_files(project_root).contains(&path) {
        // The source already keeps its instructions there; the rules it
        // holds in files of its own (Antigravity `.agents/rules/`) that the
        // output cannot hold join them as `## Rule:` sections, or migrate
        // would delete them into nothing. AGENTS.md is the user's own file:
        // its text is kept exactly and the rules are only appended.
        // So does the text of the other instruction files it reads beside
        // AGENTS.md (Gemini CLI `GEMINI.md`).
        let existing = std::fs::read_to_string(&path)?;
        let mut missing = instructions_outside_agents_md(project_root, source, &existing)?;
        missing.extend(rules_outside_agents_md(
            held,
            project_root,
            source,
            output,
            config,
        )?);
        if missing.is_empty() {
            return Ok(none());
        }
        let mut taken: std::collections::HashSet<String> = parse_agents_md_flat(&existing)?
            .rules
            .iter()
            .map(|r| crate::config::rule_file_name(&r.name))
            .collect();
        let mut appended = NormalizedConfig::default();
        for mut rule in missing {
            if taken.contains(&crate::config::rule_file_name(&rule.name)) {
                let original = rule.name.clone();
                let mut candidate = format!("{original} (rules file)");
                let mut n = 2;
                while taken.contains(&crate::config::rule_file_name(&candidate)) {
                    candidate = format!("{original} (rules file {n})");
                    n += 1;
                }
                eprintln!(
                    "  {} AGENTS.md already has a '## Rule: {}' section that differs from the {} rule file '{}': \
                     the section is kept as is and the file rule is added as '## Rule: {}'; merge them by hand",
                    "!".yellow(),
                    original,
                    source.name(),
                    original,
                    candidate
                );
                rule.name = candidate;
            }
            taken.insert(crate::config::rule_file_name(&rule.name));
            appended.rules.push(rule);
        }
        let mut content = existing;
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&markdown::export_as_agents_md(&appended));
        return Ok((Some((path, content)), NormalizedConfig::default()));
    }
    let Some(existing) = path
        .exists()
        .then(|| std::fs::read_to_string(&path))
        .transpose()?
    else {
        let content = markdown::export_as_agents_md(&instructions_rules_and_unheld(
            held,
            project_root,
            output,
            staying,
            config,
        )?);
        return Ok((Some((path, content)), NormalizedConfig::default()));
    };
    // An AGENTS.md left by an earlier switch (Codex, then Zed) is rewritten
    // when its instructions and rules are already in the source (only the
    // layout differs); its skill, agent and MCP sections the source lacks
    // (an agent Zed cannot hold) are carried into the new one, unless the
    // output holds them in its own files, where the caller writes them. Text
    // the source lacks is the user's: refused.
    let old = parse_agents_md_flat(&existing).ok();
    let carried = old
        .as_ref()
        .map(|old| sections_missing_from(config, old))
        .unwrap_or_default();
    let mut merged = config.clone();
    merged.skills.extend(carried.skills.iter().cloned());
    merged.agents.extend(carried.agents.iter().cloned());
    merged
        .mcp_servers
        .extend(carried.mcp_servers.iter().cloned());
    let content = markdown::export_as_agents_md(&instructions_rules_and_unheld(
        held,
        project_root,
        output,
        staying,
        &merged,
    )?);
    // The one `sync` generated from this very source holds nothing of the
    // user's: `sync` itself rewrites it, and it adds a title and a marker the
    // source does not have.
    let text_kept = markdown::generated_from(&existing) == Some(source.id())
        || contents_match(&existing, &content)
        || old.as_ref().is_some_and(|old| {
            text_is_covered(old, config) && sections_that_differ(old, config).is_empty()
        });
    if !text_kept {
        bail!(
            "{} keeps its instructions in AGENTS.md, which already exists and differs from what {} holds. \
             Merge the two by hand (or remove AGENTS.md), then migrate again; nothing was changed.",
            output.name(),
            source.name()
        );
    }
    Ok((Some((path, content)), carried))
}

/// Whether the instructions and every rule body of an existing AGENTS.md
/// are already in `config` (whitespace aside).
fn text_is_covered(old: &NormalizedConfig, config: &NormalizedConfig) -> bool {
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = config.instructions.clone();
    for rule in &config.rules {
        text.push('\n');
        text.push_str(&rule.content);
    }
    let text = normalize(&text);
    std::iter::once(old.instructions.as_str())
        .chain(old.rules.iter().map(|r| r.content.as_str()))
        .map(normalize)
        .filter(|piece| !piece.is_empty())
        .all(|piece| text.contains(&piece))
}

/// The skill, agent and MCP sections of `old` that `config` lacks.
fn sections_missing_from(config: &NormalizedConfig, old: &NormalizedConfig) -> NormalizedConfig {
    let same =
        |a: &str, b: &str| crate::config::sanitize_name(a) == crate::config::sanitize_name(b);
    let mut missing = NormalizedConfig::default();
    for skill in &old.skills {
        if !config.skills.iter().any(|s| same(&s.name, &skill.name)) {
            missing.skills.push(skill.clone());
        }
    }
    for agent in &old.agents {
        if !config.agents.iter().any(|a| same(&a.name, &agent.name)) {
            missing.agents.push(agent.clone());
        }
    }
    for server in &old.mcp_servers {
        if !config.mcp_servers.iter().any(|s| s.name == server.name) {
            missing.mcp_servers.push(server.clone());
        }
    }
    missing
}

/// The skill, agent and MCP sections of `old` that `config` holds under the
/// same name with other content: that content is nowhere else. A server
/// written with a variable is not compared, since each tool spells it its own
/// way.
fn sections_that_differ(old: &NormalizedConfig, config: &NormalizedConfig) -> Vec<String> {
    let same =
        |a: &str, b: &str| crate::config::sanitize_name(a) == crate::config::sanitize_name(b);
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let covers = |new: &str, old: &str| normalize(new).contains(&normalize(old));
    let target = |server: &crate::config::NormalizedMcpServer| match &server.transport {
        crate::config::McpTransport::Stdio { command, args } => {
            format!("{command} {}", args.join(" "))
        }
        crate::config::McpTransport::Http { url, .. }
        | crate::config::McpTransport::Sse { url, .. } => url.clone(),
    };
    let has_variable = |text: &str| text.contains("${") || text.contains("{env:");
    let mut differing = Vec::new();
    for skill in &old.skills {
        let mut found = config.skills.iter().filter(|s| same(&s.name, &skill.name));
        if found
            .next()
            .is_some_and(|s| !covers(&s.content, &skill.content))
        {
            differing.push(format!("skill {}", skill.name));
        }
    }
    for agent in &old.agents {
        let mut found = config.agents.iter().filter(|a| same(&a.name, &agent.name));
        if found
            .next()
            .is_some_and(|a| !covers(&a.content, &agent.content))
        {
            differing.push(format!("agent {}", agent.name));
        }
    }
    for server in &old.mcp_servers {
        let old = target(server);
        let mut found = config.mcp_servers.iter().filter(|s| s.name == server.name);
        if found.next().is_some_and(|s| {
            let new = target(s);
            old != new && !has_variable(&old) && !has_variable(&new)
        }) {
            differing.push(format!("MCP server {}", server.name));
        }
    }
    differing
}

/// The skill folders of a skills directory, at any depth when the tool scans
/// it recursively, that `migrate` does not carry whole to the output, and so
/// leaves in place:
/// - one that bundles a file conforme cannot carry (not UTF-8 text: an image,
///   a binary), or that cannot be read;
/// - one of `lost`, the skills the output cannot hold;
/// - those that share their name: only one of them was read.
fn uncarried_skill_folders(
    dir: &adapters::ManagedDir,
    lost: &NormalizedConfig,
) -> Vec<std::path::PathBuf> {
    let mut folders = Vec::new();
    let mut parents = vec![dir.path.clone()];
    while let Some(parent) = parents.pop() {
        let Ok(entries) = std::fs::read_dir(&parent) else {
            continue;
        };
        for folder in entries.filter_map(|e| e.ok()).map(|e| e.path()) {
            if folder.join("SKILL.md").is_file() {
                folders.push((item_names(&folder.join("SKILL.md"), &folder), folder));
            } else if dir.recursive && adapters::is_real_dir(&folder) {
                parents.push(folder);
            }
        }
    }
    folders
        .iter()
        .enumerate()
        .filter(|(at, (names, folder))| {
            crate::skills::uncarried_skill_files(folder).map_or(true, |files| !files.is_empty())
                || is_named(names, lost.skills.iter().map(|skill| &skill.name))
                || folders
                    .iter()
                    .enumerate()
                    .any(|(other, (others, _))| other != *at && names.last() == others.last())
        })
        .map(|(_, (_, folder))| folder.clone())
        .collect()
}

/// The files of the source that hold the agents of `lost`, the ones the
/// output cannot hold: where they really are (nested in a team folder, or
/// under a file name that is not the agent's), with the settings conforme does
/// not model.
fn lost_agent_files(
    project_root: &Path,
    source: &dyn AiToolAdapter,
    lost: &NormalizedConfig,
) -> Result<Vec<std::path::PathBuf>> {
    let generated = source.generate(
        project_root,
        &NormalizedConfig {
            agents: lost.agents.clone(),
            ..Default::default()
        },
    )?;
    let mut files = Vec::new();
    for dir in source.managed_directories(project_root) {
        if generated
            .iter()
            .any(|(path, _)| path.starts_with(&dir.path))
        {
            files.extend(migrated_files(&dir)?.into_iter().filter(|path| {
                is_named(
                    &item_names(path, path),
                    lost.agents.iter().map(|agent| &agent.name),
                )
            }));
        }
    }
    Ok(files)
}

/// The agent files of the source that share their name with another one and
/// say something else: only one of them was read (Grok Build has
/// `.cursor/agents/` for its window and `.grok/agents/` for its terminal), so
/// the others are nowhere in `config`.
fn hidden_agent_files(
    project_root: &Path,
    source: &dyn AiToolAdapter,
    config: &NormalizedConfig,
) -> Result<Vec<std::path::PathBuf>> {
    let only_agents = NormalizedConfig {
        agents: config.agents.clone(),
        ..Default::default()
    };
    let generated = source.generate(project_root, &only_agents)?;
    let mut by_name: std::collections::BTreeMap<String, Vec<(std::path::PathBuf, String)>> =
        Default::default();
    for dir in source.managed_directories(project_root) {
        if !generated
            .iter()
            .any(|(path, _)| path.starts_with(&dir.path))
        {
            continue;
        }
        for path in migrated_files(&dir)? {
            let text = crate::config::read_text(&path)?;
            if let Some(name) = item_names(&path, &path).pop() {
                by_name.entry(name).or_default().push((path, text));
            }
        }
    }
    let mut hidden = Vec::new();
    for (name, files) in by_name {
        // One that was not read at all is one the tool does not load
        // (`disabled: true`): it stays too.
        let is_read = config
            .agents
            .iter()
            .any(|agent| crate::config::sanitize_name(&agent.name) == name);
        if is_read
            && files
                .iter()
                .all(|(_, text)| contents_match(text, &files[0].1))
        {
            continue;
        }
        let read = config
            .agents
            .iter()
            .find(|agent| crate::config::sanitize_name(&agent.name) == name)
            .and_then(|agent| {
                files.iter().find(|(_, text)| {
                    crate::frontmatter::parse(text)
                        .is_ok_and(|(_, body)| body.trim() == agent.content.trim())
                })
            })
            .map(|(_, text)| text.clone());
        // When none can be told to be the one read, they all stay.
        hidden.extend(
            files
                .into_iter()
                .filter(|(_, text)| !read.as_ref().is_some_and(|read| contents_match(read, text)))
                .map(|(path, _)| path),
        );
    }
    Ok(hidden)
}

/// The names the skill or agent in `file` may go by: the one its file or
/// folder (`named`) has, then the one it declares. None when it cannot be
/// parsed.
fn item_names(file: &Path, named: &Path) -> Vec<String> {
    let base = named.file_name().unwrap_or_default().to_string_lossy();
    let base = [".agent.md", ".md", ".toml"]
        .iter()
        .find_map(|suffix| base.strip_suffix(suffix))
        .unwrap_or(&base)
        .to_string();
    let declared = if file.extension().is_some_and(|e| e == "toml") {
        crate::config::read_text(file)
            .and_then(|text| crate::redact::toml_table(&text))
            .map(|table| {
                table
                    .get("name")
                    .and_then(toml::Value::as_str)
                    .map(str::to_string)
            })
    } else {
        crate::frontmatter::read(file).map(|(fields, _)| {
            fields
                .get("name")
                .and_then(|name| name.as_str())
                .map(str::to_string)
        })
    };
    match declared {
        Ok(declared) => [base]
            .into_iter()
            .chain(declared)
            .map(|name| crate::config::sanitize_name(&name))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Whether an item going by `names` (see [`item_names`]) is one of `wanted`.
/// One that cannot be parsed may be any of them.
fn is_named<'a>(names: &[String], mut wanted: impl Iterator<Item = &'a String>) -> bool {
    wanted.any(|name| names.is_empty() || names.contains(&crate::config::sanitize_name(name)))
}

/// The files `migrate` removes from a managed directory of the source tool:
/// in a rules or agents directory, the files (nested ones included) with the
/// suffix conforme reads there and that `keep` does not protect; in a skills
/// directory, every file inside a skill folder. A file the tool accepts but
/// conforme never reads (a Kiro `.json` agent, a Zoo Code `.txt` rule, a dsh
/// flat skill) was not migrated, so it stays.
fn migrated_files(dir: &adapters::ManagedDir) -> Result<Vec<std::path::PathBuf>> {
    let files = collect_files_recursive(&dir.path)?;
    Ok(match dir.kind {
        // A nested file of a directory the tool reads only at its top level
        // was never read: it stays.
        adapters::ManagedKind::Files(suffix) => files
            .into_iter()
            .filter(|path| {
                (dir.recursive || path.parent() == Some(dir.path.as_path()))
                    && path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().ends_with(suffix))
                    && !dir.keep.is_some_and(|keep| keep(path))
            })
            .collect(),
        // Only a skill folder (one holding a `SKILL.md`) was read: a direct
        // child of the skills directory, or the first one met at any depth
        // when the tool scans it recursively. Any other sub-folder is the
        // user's, and so is a skill nested inside a skill folder: readers
        // stop at the first `SKILL.md` and bundle nothing below another.
        // A plugin bundle stays: the output gets its content as plain items
        // at best, never its hooks, scripts or the files that need its folder.
        adapters::ManagedKind::Bundles => Vec::new(),
        adapters::ManagedKind::Skills => files
            .into_iter()
            .filter(|path| {
                // The folders between the skills directory and the file,
                // outermost first.
                let mut folders: Vec<&Path> = path
                    .ancestors()
                    .skip(1)
                    .take_while(|ancestor| *ancestor != dir.path.as_path())
                    .collect();
                folders.reverse();
                // A plugin bundle in the skills directory (Claude Code) stays
                // whole, a root `SKILL.md` beside its manifest included.
                if folders
                    .first()
                    .is_some_and(|bundle| crate::plugins::is_bundle_dir(bundle))
                {
                    return false;
                }
                let mut skills = folders
                    .iter()
                    .enumerate()
                    .filter(|(_, folder)| folder.join("SKILL.md").is_file())
                    .map(|(depth, _)| depth);
                match skills.next() {
                    Some(depth) => (dir.recursive || depth == 0) && skills.next().is_none(),
                    None => false,
                }
            })
            .collect(),
    })
}

/// Recursively collect all files under a directory.
fn collect_files_recursive(dir: &Path) -> Result<Vec<std::path::PathBuf>> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if adapters::is_real_dir(&path) {
                files.extend(collect_files_recursive(&path)?);
            }
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}
