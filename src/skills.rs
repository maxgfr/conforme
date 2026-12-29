use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::{sanitize_name, NormalizedAgent, NormalizedSkill};
use crate::frontmatter;

/// Parse a frontmatter tool list that may be a scalar string (space- or
/// comma-separated, e.g. `Read, Bash Write`) or a YAML sequence. Spaces and
/// commas inside parentheses belong to the tool (`Bash(git add:*)`). Shared
/// by the per-tool skill/agent readers.
pub(crate) fn parse_frontmatter_tool_list(value: Option<&serde_norway::Value>) -> Vec<String> {
    match value {
        Some(serde_norway::Value::String(s)) => split_tool_list(s),
        Some(serde_norway::Value::Sequence(seq)) => seq
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Split a tool list on spaces and commas outside parentheses.
fn split_tool_list(text: &str) -> Vec<String> {
    let mut tools = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && (c == ',' || c.is_whitespace()) {
            if !current.trim().is_empty() {
                tools.push(current.trim().to_string());
            }
            current.clear();
        } else {
            current.push(c);
        }
    }
    if !current.trim().is_empty() {
        tools.push(current.trim().to_string());
    }
    tools
}

/// Read `<dir>/<name>/SKILL.md` skill files into `NormalizedSkill`s.
/// Mirrors the SKILL.md folder layout every per-rule adapter writes, so `read()`
/// can round-trip the skills that `generate()` produced.
pub(crate) fn read_skills_from_dir(skills_dir: &Path) -> Result<Vec<NormalizedSkill>> {
    read_skills_from_dir_where(skills_dir, |_| true)
}

/// [`read_skills_from_dir`], for a tool that skips some folder names (Claude
/// Code refuses a name holding control or `<`/`>` characters): only a folder
/// whose name `loads` accepts is read.
pub(crate) fn read_skills_from_dir_where(
    skills_dir: &Path,
    loads: impl Fn(&str) -> bool,
) -> Result<Vec<NormalizedSkill>> {
    read_skills_from_dir_as(skills_dir, loads, SkillReader::Common)
}

/// Whose rules a skill folder is read by.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SkillReader {
    /// The frontmatter `name`, else the folder's.
    Common,
    /// OpenCode 2: "The file path determines the skill ID. The frontmatter
    /// `name` is only a display label", and `opencode/autoinvoke` wins over
    /// `disable-model-invocation` (<https://opencode.ai/docs/skills/>).
    OpenCode,
}

fn read_skills_from_dir_as(
    skills_dir: &Path,
    loads: impl Fn(&str) -> bool,
    reader: SkillReader,
) -> Result<Vec<NormalizedSkill>> {
    let mut skills = Vec::new();
    if !skills_dir.is_dir() {
        return Ok(skills);
    }
    let mut entries: Vec<_> = std::fs::read_dir(skills_dir)?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let skill_dir = entry.path();
        if !skill_dir.is_dir() || !loads(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let skill_file = skill_dir.join("SKILL.md");
        if !skill_file.exists() {
            continue;
        }
        let (fields, body) = frontmatter::read(&skill_file)?;
        let name = fields
            .get("name")
            .filter(|_| reader == SkillReader::Common)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                skill_dir
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            });
        let description = fields
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let allowed_tools = parse_frontmatter_tool_list(fields.get("allowed-tools"));
        skills.push(NormalizedSkill {
            name,
            description,
            content: body.trim().to_string(),
            allowed_tools,
            manual_invocation: match opencode_autoinvoke(&fields) {
                Some(auto) if reader == SkillReader::OpenCode => !auto,
                _ => read_manual_invocation(&fields, &skill_dir)?,
            },
            files: read_bundled_files(&skill_dir)?,
        });
    }
    Ok(skills)
}

/// The marker conforme writes in every skill folder it generates. A folder
/// holding it is conforme's copy: once its skill leaves the source, sync
/// deletes it. A skill folder without it (written by hand in that tool) is
/// never deleted.
pub const SKILL_MARKER: &str = ".conforme";

const SKILL_MARKER_CONTENT: &str =
    "This skill folder is a copy generated by conforme from the source config.\n\
Edit the skill in the source; conforme deletes this copy when the skill leaves the source.\n";

/// Files in a skill folder that are not part of the skill's content:
/// conforme's marker and Codex policy sidecar, and system or editor litter.
fn is_skill_metadata_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel == "agents/openai.yaml"
        || rel == SKILL_MARKER
        || name == ".DS_Store"
        || name.ends_with('~')
        || name.ends_with(".swp")
}

/// The files bundled in a skill folder besides `SKILL.md` (scripts,
/// references, templates), by `/`-separated relative path. A sub-folder that
/// holds its own `SKILL.md` is a nested skill, not part of this one. A file
/// that is not UTF-8 text is not carried (see [`uncarried_skill_files`]).
pub(crate) fn read_bundled_files(skill_dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for path in skill_bundle_paths(skill_dir)? {
        if let Ok(content) = std::fs::read_to_string(&path) {
            files.insert(bundle_rel(skill_dir, &path), content);
        }
    }
    Ok(files)
}

/// Bundled files of a skill folder that conforme cannot carry to the other
/// tools (not UTF-8 text: images, binaries).
pub fn uncarried_skill_files(skill_dir: &Path) -> Result<Vec<PathBuf>> {
    Ok(skill_bundle_paths(skill_dir)?
        .into_iter()
        .filter(|path| std::fs::read_to_string(path).is_err())
        .collect())
}

fn bundle_rel(skill_dir: &Path, path: &Path) -> String {
    path.strip_prefix(skill_dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// What a Claude Code plugin keeps in its folder besides a root skill: a
/// folder that is both (a `SKILL.md` beside `.claude-plugin/plugin.json`)
/// bundles none of it with the skill.
const PLUGIN_PARTS: &[&str] = &[
    ".claude-plugin/",
    "skills/",
    "commands/",
    "agents/",
    "hooks/",
    "output-styles/",
    "bin/",
    ".mcp.json",
    ".lsp.json",
    "settings.json",
    crate::plugins::PLUGIN_MARKER,
];

fn skill_bundle_paths(skill_dir: &Path) -> Result<Vec<PathBuf>> {
    let is_plugin = skill_dir
        .join(".claude-plugin")
        .join("plugin.json")
        .is_file();
    let mut found = Vec::new();
    let mut stack = vec![skill_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)?.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                if crate::adapters::is_real_dir(&path) && !path.join("SKILL.md").exists() {
                    stack.push(path);
                }
            } else if path.is_file() {
                let rel = bundle_rel(skill_dir, &path);
                let plugin_part = is_plugin
                    && PLUGIN_PARTS
                        .iter()
                        .any(|part| rel == *part || (part.ends_with('/') && rel.starts_with(part)));
                if rel != "SKILL.md" && !is_skill_metadata_file(&rel) && !plugin_part {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Bundled files left in a skill folder whose `SKILL.md` conforme generates
/// but that the source no longer bundles: the copy must mirror the source.
/// Only a folder conforme marked as its copy ([`SKILL_MARKER`]) is pruned.
pub(crate) fn stale_bundled_files(
    skill_dir: &Path,
    expected: &std::collections::HashSet<PathBuf>,
) -> Result<Vec<PathBuf>> {
    if !expected.contains(&skill_dir.join("SKILL.md")) || !skill_dir.join(SKILL_MARKER).is_file() {
        return Ok(Vec::new());
    }
    Ok(skill_bundle_paths(skill_dir)?
        .into_iter()
        .filter(|path| !expected.contains(path))
        .collect())
}

/// Every file of a skill folder conforme generated but whose skill is no
/// longer expected: the folder holds conforme's marker, and its `SKILL.md`
/// is not in `expected`. A folder without the marker is someone's own skill.
/// A file the current output still expects is never one of them: the folder
/// may hold something else conforme writes (a plugin bundle beside a skill).
pub(crate) fn stale_skill_folder_files(
    skill_dir: &Path,
    expected: &std::collections::HashSet<PathBuf>,
) -> Result<Vec<PathBuf>> {
    if !skill_dir.join(SKILL_MARKER).is_file() || expected.contains(&skill_dir.join("SKILL.md")) {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    let mut stack = vec![skill_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for path in std::fs::read_dir(&dir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
        {
            if path.is_dir() {
                // A nested skill inside the copy is not conforme's.
                if crate::adapters::is_real_dir(&path) && !path.join("SKILL.md").exists() {
                    stack.push(path);
                }
            } else if !expected.contains(&path) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// The bundled files of `skill` written into a tool's `skill_dir`, and
/// conforme's marker. A skill folder that already holds a `SKILL.md` without
/// the marker was written by hand: conforme keeps its `SKILL.md` in step but
/// never adopts the folder, so nothing in it is ever pruned.
fn bundled_outputs(skill_dir: &Path, skill: &NormalizedSkill) -> Vec<(PathBuf, String)> {
    let hand_written =
        skill_dir.join("SKILL.md").exists() && !skill_dir.join(SKILL_MARKER).exists();
    skill
        .files
        .iter()
        .map(|(rel, content)| (skill_dir.join(rel), content.clone()))
        .chain((!hand_written).then(|| {
            (
                skill_dir.join(SKILL_MARKER),
                SKILL_MARKER_CONTENT.to_string(),
            )
        }))
        .collect()
}

/// Depth used for tools that walk their skills root without a limit.
pub(crate) const UNBOUNDED_SKILL_DEPTH: usize = 16;

/// Read skills from every `SKILL.md` folder under `skills_dir`, up to
/// `max_depth` levels below it, for the tools that search their skills root
/// recursively (Codex: 6 levels, Grok Build and OpenCode: unbounded). A
/// folder holding a `SKILL.md` is one skill; its sub-folders are not
/// searched. A skill nested deeper than one level is written back flat.
pub(crate) fn read_skills_recursive(
    skills_dir: &Path,
    max_depth: usize,
) -> Result<Vec<NormalizedSkill>> {
    read_skills_recursive_as(skills_dir, max_depth, SkillReader::Common)
}

/// [`read_skills_recursive`], by the rules of `reader`.
pub(crate) fn read_skills_recursive_as(
    skills_dir: &Path,
    max_depth: usize,
    reader: SkillReader,
) -> Result<Vec<NormalizedSkill>> {
    let mut skills = read_skills_from_dir_as(skills_dir, |_| true, reader)?;
    let mut frontier: Vec<PathBuf> = Vec::new();
    if skills_dir.is_dir() {
        frontier.push(skills_dir.to_path_buf());
    }
    for _ in 1..max_depth {
        let mut next = Vec::new();
        for dir in frontier {
            let mut children: Vec<PathBuf> = std::fs::read_dir(&dir)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| crate::adapters::is_real_dir(p) && !p.join("SKILL.md").exists())
                .collect();
            children.sort();
            for child in children {
                for skill in read_skills_from_dir_as(&child, |_| true, reader)? {
                    if !skills.iter().any(|s| s.name == skill.name) {
                        skills.push(skill);
                    }
                }
                next.push(child);
            }
        }
        if next.is_empty() {
            break;
        }
        frontier = next;
    }
    Ok(skills)
}

/// Read flat `<dir>/<name>.md` skill files, the single-file layout the
/// DeepSeek Harness accepts next to `<name>/SKILL.md` bundles.
pub(crate) fn read_flat_skills_from_dir(skills_dir: &Path) -> Result<Vec<NormalizedSkill>> {
    let mut skills = Vec::new();
    if !skills_dir.is_dir() {
        return Ok(skills);
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(skills_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "md"))
        .collect();
    paths.sort();
    for path in paths {
        let Ok((fields, body)) = frontmatter::read(&path) else {
            continue;
        };
        // A flat file is a skill only with a kebab-case `name` and a
        // `description` (a README beside the skills is not one).
        let text = |key: &str| {
            fields
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let (Some(name), Some(description)) = (text("name"), text("description")) else {
            continue;
        };
        if sanitize_name(name) != name {
            continue;
        }
        skills.push(NormalizedSkill {
            name: name.to_string(),
            description: description.to_string(),
            content: body.trim().to_string(),
            allowed_tools: parse_frontmatter_tool_list(fields.get("allowed-tools")),
            manual_invocation: fields
                .get("disable-model-invocation")
                .and_then(yaml_flag)
                .unwrap_or(false),
            files: Default::default(),
        });
    }
    Ok(skills)
}

/// A frontmatter boolean. Claude Code documents that boolean fields accept
/// `yes`/`no`, `on`/`off` and `1`/`0` besides `true`/`false`; YAML 1.2
/// parses those as strings or integers, so they are matched here.
pub(crate) fn yaml_flag(value: &serde_norway::Value) -> Option<bool> {
    match value {
        serde_norway::Value::Bool(b) => Some(*b),
        serde_norway::Value::Number(n) => match n.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        serde_norway::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Some(true),
            "false" | "no" | "off" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// OpenCode 2's `metadata.opencode/autoinvoke`, when it is set.
fn opencode_autoinvoke(fields: &BTreeMap<String, serde_norway::Value>) -> Option<bool> {
    fields
        .get("metadata")
        .and_then(|v| v.get("opencode/autoinvoke"))
        .and_then(yaml_flag)
}

/// Read explicit-only settings from supported skill metadata.
pub(crate) fn read_manual_invocation(
    fields: &BTreeMap<String, serde_norway::Value>,
    skill_dir: &Path,
) -> Result<bool> {
    if fields.get("disable-model-invocation").and_then(yaml_flag) == Some(true) {
        return Ok(true);
    }
    // Devin: `triggers` lists who may invoke the skill (`user`, `model`).
    if let Some(serde_norway::Value::Sequence(triggers)) = fields.get("triggers") {
        return Ok(!triggers.iter().any(|t| t.as_str() == Some("model")));
    }
    // OpenCode 2's own key (https://opencode.ai/docs/skills/), which
    // conforme reads but does not write: `disable-model-invocation` has the
    // same effect there.
    if opencode_autoinvoke(fields) == Some(false) {
        return Ok(true);
    }
    let policy_path = skill_dir.join("agents/openai.yaml");
    if policy_path.exists() {
        let value: serde_norway::Value =
            serde_norway::from_str(&crate::config::read_text(&policy_path)?)?;
        return Ok(value
            .get("policy")
            .and_then(|v| v.get("allow_implicit_invocation"))
            .and_then(|v| v.as_bool())
            == Some(false));
    }
    Ok(false)
}

/// The `description` to write for a skill or agent. Codex, Copilot, Gemini,
/// OpenCode and Zoo Code silently skip a skill or agent without one (Gemini
/// also rejects an empty string), so an empty description falls back to the
/// name rather than being left out.
pub(crate) fn description_or_name(description: &str, name: &str) -> String {
    if description.trim().is_empty() {
        name.to_string()
    } else {
        description.to_string()
    }
}

fn add_invocation_fields(
    fields: &mut BTreeMap<String, serde_norway::Value>,
    skill: &NormalizedSkill,
) {
    if !skill.manual_invocation {
        return;
    }
    fields.insert(
        "disable-model-invocation".into(),
        serde_norway::Value::Bool(true),
    );
}

/// The Codex `agents/openai.yaml` policy sidecar of a skill. Codex reads it,
/// and so does Mistral Vibe beside its own skills; it is created (`create`)
/// only in `.agents/skills/`, the root Codex scans. Elsewhere an existing
/// sidecar is kept in step with the skill but never added, since the tool's
/// own frontmatter (`disable-model-invocation`) already says it.
fn invocation_policy(
    skill_dir: &Path,
    skill: &NormalizedSkill,
    create: bool,
) -> Result<Option<(PathBuf, String)>> {
    let path = skill_dir.join("agents/openai.yaml");
    if !path.exists() && !(create && skill.manual_invocation) {
        return Ok(None);
    }
    let mut fields: BTreeMap<String, serde_norway::Value> = if path.exists() {
        serde_norway::from_str(&crate::config::read_text(&path)?)?
    } else {
        BTreeMap::new()
    };
    let policy = fields
        .entry("policy".into())
        .or_insert_with(|| serde_norway::Value::Mapping(Default::default()));
    let policy = policy.as_mapping_mut().ok_or_else(|| {
        anyhow::anyhow!("skill policy must be a YAML mapping: {}", path.display())
    })?;
    policy.insert(
        "allow_implicit_invocation".into(),
        serde_norway::Value::Bool(!skill.manual_invocation),
    );
    Ok(Some((path, serde_norway::to_string(&fields)?)))
}

/// Whether the file at `path` is a skill's `agents/openai.yaml` that holds
/// more than the policy conforme writes there (`interface`, `dependencies`):
/// [`invocation_policy`] keeps those settings, which are the user's.
pub(crate) fn has_own_codex_settings(path: &Path, text: &str) -> bool {
    path.ends_with("agents/openai.yaml")
        && serde_norway::from_str::<BTreeMap<String, serde_norway::Value>>(text).map_or(
            true,
            |fields| {
                fields.iter().any(|(key, value)| {
                    key != "policy" || value.as_mapping().is_none_or(|policy| policy.len() > 1)
                })
            },
        )
}

/// Read `<dir>/*.md` agent files into `NormalizedAgent`s (the common frontmatter
/// subset: `name`, `description`, `model`, `tools`). Used by adapters whose
/// subagents live one-per-markdown-file. `recursive` follows sub-directories,
/// for tools that scan their agents directory recursively (OpenCode).
pub(crate) fn read_agents_from_dir(
    agents_dir: &Path,
    recursive: bool,
) -> Result<Vec<NormalizedAgent>> {
    read_agent_files(&agent_files(agents_dir, recursive)?)
}

/// The `*.md` files of an agents directory, sorted (see [`read_agents_from_dir`]).
pub(crate) fn agent_files(agents_dir: &Path, recursive: bool) -> Result<Vec<PathBuf>> {
    if !agents_dir.is_dir() {
        return Ok(Vec::new());
    }
    if recursive {
        return crate::adapters::collect_rule_files(agents_dir, "md");
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(agents_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "md"))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Read agent markdown files (see [`read_agents_from_dir`]).
pub(crate) fn read_agent_files(paths: &[PathBuf]) -> Result<Vec<NormalizedAgent>> {
    let mut agents = Vec::new();
    for path in paths {
        let (fields, body) = frontmatter::read(path)?;
        let name = fields
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| agent_name_from_path(path));
        let description = fields
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        // Copilot CLI tries the models of a list in order: the first one is kept.
        let model = fields
            .get("model")
            .and_then(|v| v.as_str().or_else(|| v.as_sequence()?.first()?.as_str()))
            .map(|s| s.to_string());
        let tools = parse_frontmatter_tool_list(fields.get("tools"));
        agents.push(NormalizedAgent {
            name,
            description,
            content: body.trim().to_string(),
            model,
            tools,
            ..Default::default()
        });
    }
    Ok(agents)
}

/// The agents of a tool that merges them over several layers, config files
/// and markdown directories (OpenCode, Kilo Code). A later layer changes the
/// fields it sets and keeps the others, and the last one that sets `disabled`
/// (`disable` for Kilo) says whether the agent exists.
pub(crate) struct AgentLayers {
    /// The key of an agent's prompt in the tool's config files.
    prompt_key: &'static str,
    /// Every layer added so far, merged by agent id, the prompt under `prompt`.
    merged: serde_json::Value,
    /// The name conforme gives an agent a markdown file defines: its declared
    /// `name`, else the file's own.
    names: BTreeMap<String, String>,
    /// The `tools` list of the last markdown file that has one.
    tools: BTreeMap<String, Vec<String>>,
    /// The ids a layer turned off, or on again.
    off: BTreeMap<String, bool>,
}

impl AgentLayers {
    /// OpenCode 2's: prompt in `system`, model variant in `model`.
    pub(crate) fn opencode() -> Self {
        Self::new("system")
    }

    /// Kilo Code's: prompt in `prompt`, model variant in `variant`.
    pub(crate) fn kilo() -> Self {
        Self::new("prompt")
    }

    fn new(prompt_key: &'static str) -> Self {
        Self {
            prompt_key,
            merged: serde_json::Value::Null,
            names: BTreeMap::new(),
            tools: BTreeMap::new(),
            off: BTreeMap::new(),
        }
    }

    /// Merge what one layer says of an agent, its prompt under `prompt`.
    fn add(&mut self, id: &str, mut entry: serde_json::Map<String, serde_json::Value>) {
        let switch = [entry.remove("disabled"), entry.remove("disable")];
        if let Some(off) = switch.iter().flatten().find_map(|v| v.as_bool()) {
            self.off.insert(id.to_string(), off);
        }
        // OpenCode replaces the whole model, its variant included; Kilo's
        // `variant` is a field of its own.
        if self.prompt_key == "system" {
            let model = crate::mcp::opencode_agent_model(&entry);
            entry.remove("variant");
            entry.remove("model");
            if let Some(model) = model {
                entry.insert("model".to_string(), model.into());
            }
        }
        let layer = serde_json::json!({ id: entry });
        crate::json_settings::merge_deep(&mut self.merged, &layer);
    }

    /// Add the agents object of a config file.
    pub(crate) fn add_entries(&mut self, agents: &serde_json::Value) {
        for (id, entry) in agents.as_object().into_iter().flatten() {
            let Some(mut entry) = entry.as_object().cloned() else {
                continue;
            };
            let prompt = entry.remove(self.prompt_key);
            entry.remove("prompt");
            if let Some(prompt) = prompt {
                entry.insert("prompt".to_string(), prompt);
            }
            self.add(id, entry);
        }
    }

    /// Add the markdown files of a directory, sub-directories included.
    pub(crate) fn add_dir(&mut self, dir: &Path) -> Result<()> {
        for path in agent_files(dir, true)? {
            let (fields, body) = frontmatter::read(&path)?;
            // Without a `name`, `team/reviewer.md` is the agent `team/reviewer`.
            let declared = fields.get("name").and_then(|v| v.as_str());
            let id = match declared {
                Some(name) => name.to_string(),
                None => path
                    .strip_prefix(dir)
                    .unwrap_or(&path)
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/"),
            };
            let name = declared.map_or_else(|| agent_name_from_path(&path), str::to_string);
            self.names.insert(id.clone(), name);
            if let Some(tools) = fields.get("tools") {
                self.tools
                    .insert(id.clone(), parse_frontmatter_tool_list(Some(tools)));
            }
            let mut entry = serde_json::Map::new();
            for key in ["description", "model", "variant", "disabled", "disable"] {
                if let Some(value) = fields.get(key).filter(|v| !v.is_null()) {
                    if let Ok(value) = serde_json::to_value(value) {
                        entry.insert(key.to_string(), value);
                    }
                }
            }
            // The body is the prompt, even an empty one.
            entry.insert("prompt".to_string(), body.trim().into());
            self.add(&id, entry);
        }
        Ok(())
    }

    /// The names of the agents the layers turn off.
    pub(crate) fn turned_off(&self) -> impl Iterator<Item = &String> {
        self.off.iter().filter(|(_, off)| **off).map(|(id, _)| id)
    }

    /// The agents that are on, the first of a name winning. Those `is_builtin`
    /// accepts tune the tool's own agent and are left out.
    pub(crate) fn finish(mut self, is_builtin: fn(&str) -> bool) -> Vec<NormalizedAgent> {
        if let Some(entries) = self.merged.as_object_mut() {
            entries.retain(|id, _| self.off.get(id) != Some(&true));
        }
        let mut agents: Vec<NormalizedAgent> = Vec::new();
        for mut agent in crate::mcp::parse_opencode_agent_object(&self.merged) {
            agent.tools = self.tools.remove(&agent.name).unwrap_or_default();
            if let Some(name) = self.names.remove(&agent.name) {
                agent.name = name;
            }
            if !is_builtin(&agent.name) && !agents.iter().any(|a| a.name == agent.name) {
                agents.push(agent);
            }
        }
        agents
    }
}

/// The agents of `agents` that the tool's own config turns off, whatever file
/// a sync writes for them.
pub(crate) fn turned_off_warnings(
    layers: &AgentLayers,
    agents: &[NormalizedAgent],
    by: &str,
) -> Vec<String> {
    agents
        .iter()
        .map(|agent| sanitize_name(&agent.name))
        .filter(|name| layers.turned_off().any(|id| id == name))
        .map(|name| format!("agent {name} is turned off by {by}: remove that entry to use it"))
        .collect()
}

/// The agent name a file stands for when its frontmatter has no `name`:
/// the file name without `.agent.md` (Copilot) or `.md`.
fn agent_name_from_path(path: &Path) -> String {
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    file_name
        .strip_suffix(".agent.md")
        .or_else(|| file_name.strip_suffix(".md"))
        .unwrap_or(&file_name)
        .to_string()
}

/// How a manual-only skill is marked in its frontmatter.
#[derive(Clone, Copy)]
pub enum ManualInvocation {
    /// `disable-model-invocation: true` (OpenCode 2 reads it like its own
    /// `metadata.opencode/autoinvoke: false`).
    DisableModelInvocation,
    /// Devin's `triggers: [user]` (the default is `[user, model]`).
    UserTrigger,
}

/// How one tool writes a skill folder: `<dir>/<name>/SKILL.md` with `name`
/// and `description`, the skill's bundled files and conforme's marker.
pub struct SkillShape {
    /// Skills directory, relative to the project root.
    pub dir: &'static str,
    /// The separator `allowed-tools` is written with, if it is written at
    /// all: only Claude Code (space-separated) and Copilot (comma-separated)
    /// read it as a list of tool names.
    pub allowed_tools: Option<&'static str>,
    pub manual: ManualInvocation,
    /// Whether the Codex policy sidecar (`agents/openai.yaml`) is created for
    /// a manual skill; elsewhere an existing one is only kept in step (see
    /// [`invocation_policy`]).
    pub create_policy: bool,
}

const fn shape(dir: &'static str) -> SkillShape {
    SkillShape {
        dir,
        allowed_tools: None,
        manual: ManualInvocation::DisableModelInvocation,
        create_policy: false,
    }
}

/// Claude Code `.claude/skills/`.
pub const CLAUDE_SKILLS: SkillShape = SkillShape {
    allowed_tools: Some(" "),
    ..shape(".claude/skills")
};
/// GitHub Copilot `.github/skills/` (the same location for Copilot CLI and the
/// cloud agent): `name` and `description` required, `allowed-tools`
/// pre-approves tools, a "Comma-separated list or YAML array of tools"
/// (https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference).
/// Prompt files (`.github/prompts/`) are a separate VS Code feature, not
/// Copilot's skills format.
pub const COPILOT_SKILLS: SkillShape = SkillShape {
    allowed_tools: Some(", "),
    ..shape(".github/skills")
};
/// The shared `.agents/skills/` Codex scans (Zed and Antigravity CLI read it
/// too): the only place the Codex policy sidecar is created.
pub const CODEX_SKILLS: SkillShape = SkillShape {
    create_policy: true,
    ..shape(".agents/skills")
};
/// Devin `.devin/skills/`: no `disable-model-invocation`, a manual-only skill
/// is `triggers: [user]`. `allowed-tools` only pre-approves Devin's own tool
/// names (`read`, `edit`, `exec`, …) and restricts nothing, so it is not
/// copied.
pub const DEVIN_SKILLS: SkillShape = SkillShape {
    manual: ManualInvocation::UserTrigger,
    ..shape(".devin/skills")
};
/// Grok Build `.cursor/skills/`.
pub const CURSOR_SKILLS: SkillShape = shape(".cursor/skills");
/// Mistral Vibe `.vibe/skills/`: a kebab-case `name` and a `description`
/// required, `disable-model-invocation: true` keeps a skill out of automatic
/// use.
pub const VIBE_SKILLS: SkillShape = shape(".vibe/skills");
/// The `skills/` of an Antigravity CLI or Codex plugin bundle (no Codex
/// policy sidecar there).
pub const PLUGIN_SKILLS: SkillShape = shape("skills");
/// Kiro `.kiro/skills/`.
pub const KIRO_SKILLS: SkillShape = shape(".kiro/skills");
/// Zoo Code `.roo/skills/`.
pub const ZOOCODE_SKILLS: SkillShape = shape(".roo/skills");
/// OpenCode `.opencode/skills/`: OpenCode recognizes only `name`,
/// `description`, `license`, `compatibility` and `metadata`.
pub const OPENCODE_SKILLS: SkillShape = shape(".opencode/skills");
/// Kilo Code `.kilo/skills/`, read like OpenCode's.
pub const KILO_SKILLS: SkillShape = shape(".kilo/skills");
/// DeepSeek Harness `.dsh/skills/`: required `name` (kebab-case) and
/// `description`, optional `disable-model-invocation`; no `allowed-tools`.
pub const DEEPSEEK_SKILLS: SkillShape = shape(".dsh/skills");
/// Gemini CLI `.gemini/skills/`: its loader reads only `name` and
/// `description`. A manual skill still gets `disable-model-invocation` and
/// `metadata`, shared with the other tools reading the same skill; Gemini
/// ignores them and has no manual-only mechanism.
pub const GEMINI_SKILLS: SkillShape = shape(".gemini/skills");

/// The frontmatter fields of `skill`'s `SKILL.md` in a tool of `shape`.
fn skill_fields(skill: &NormalizedSkill, shape: &SkillShape) -> frontmatter::Fields {
    let mut fields = BTreeMap::new();
    fields.insert(
        "name".to_string(),
        serde_norway::Value::String(sanitize_name(&skill.name)),
    );
    fields.insert(
        "description".to_string(),
        serde_norway::Value::String(description_or_name(&skill.description, &skill.name)),
    );
    if let Some(separator) = shape.allowed_tools {
        if !skill.allowed_tools.is_empty() {
            fields.insert(
                "allowed-tools".to_string(),
                serde_norway::Value::String(skill.allowed_tools.join(separator)),
            );
        }
    }
    match shape.manual {
        ManualInvocation::DisableModelInvocation => add_invocation_fields(&mut fields, skill),
        ManualInvocation::UserTrigger if skill.manual_invocation => {
            fields.insert(
                "triggers".to_string(),
                serde_norway::Value::Sequence(vec!["user".into()]),
            );
        }
        ManualInvocation::UserTrigger => {}
    }
    fields
}

/// The largest frontmatter Claude Code loads, in bytes. Claude Code 2.1.340:
/// "Changed skills, commands, and agents from a project or plugin to not load
/// if the frontmatter at the top of their file is over 64 KB"
/// (https://code.claude.com/docs/en/changelog). The changelog does not say
/// whether the `---` fences count: conforme counts the YAML between them
/// (they add 8 bytes) against 64 × 1024 bytes.
pub const CLAUDE_FRONTMATTER_LIMIT: usize = 64 * 1024;

/// The size in bytes of a frontmatter block's YAML, between the fences, as
/// [`frontmatter::serialize`] writes it.
fn frontmatter_len(fields: &frontmatter::Fields) -> usize {
    serde_norway::to_string(fields).map_or(0, |yaml| yaml.trim_end().len())
}

/// The skills and agents whose frontmatter Claude Code would not load
/// ([`CLAUDE_FRONTMATTER_LIMIT`]), as `skill <name> (<bytes> bytes)` /
/// `agent <name> (<bytes> bytes)`, `prefix` put in front (a plugin's).
pub(crate) fn claude_oversized_frontmatter(
    skills: &[NormalizedSkill],
    agents: &[NormalizedAgent],
    prefix: &str,
) -> Vec<String> {
    let skills = skills.iter().map(|skill| {
        (
            "skill",
            &skill.name,
            frontmatter_len(&skill_fields(skill, &CLAUDE_SKILLS)),
        )
    });
    let agents = agents.iter().map(|agent| {
        (
            "agent",
            &agent.name,
            frontmatter_len(&claude_agent_fields(agent)),
        )
    });
    skills
        .chain(agents)
        .filter(|(_, _, len)| *len > CLAUDE_FRONTMATTER_LIMIT)
        .map(|(kind, name, len)| format!("{prefix}{kind} {} ({len} bytes)", sanitize_name(name)))
        .collect()
}

/// Generate a tool's skill folders (see [`SkillShape`]).
pub fn generate_skills(
    project_root: &Path,
    skills: &[NormalizedSkill],
    shape: &SkillShape,
) -> Result<Vec<(PathBuf, String)>> {
    let skills_dir = shape
        .dir
        .split('/')
        .fold(project_root.to_path_buf(), |dir, part| dir.join(part));
    generate_skills_in(&skills_dir, skills, shape)
}

/// [`generate_skills`] into `skills_dir` rather than the shape's own
/// directory: the `skills/` folder of a plugin bundle.
pub fn generate_skills_in(
    skills_dir: &Path,
    skills: &[NormalizedSkill],
    shape: &SkillShape,
) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();

    for skill in skills {
        let skill_dir = skills_dir.join(sanitize_name(&skill.name));
        let fields = skill_fields(skill, shape);
        let content = frontmatter::serialize(&fields, &format!("{}\n", skill.content))?;
        files.push((skill_dir.join("SKILL.md"), content));
        files.extend(bundled_outputs(&skill_dir, skill));
        if let Some(policy) = invocation_policy(&skill_dir, skill, shape.create_policy)? {
            files.push(policy);
        }
    }

    Ok(files)
}

/// Mistral Vibe's built-in tools, by the Gemini CLI name `gemini_tools`
/// translates to first: custom subagents get built-in tools only. Search and
/// subagent tools have none: Vibe 3.2.3 retired `grep` ("the agent searches
/// through `bash`") and `task` ("subagents are started with the built-in
/// `agents.spawn` tool"), and "a tool filter naming one matches nothing"
/// (`RETIRED_TOOL_NAMES`, `vibe/core/config/_setting_keys.py`), so they are
/// left out ([`vibe_ungranted_tools`]). Reading a Vibe file back still maps
/// `grep` and `task` through `TOOL_EQUIVALENTS`.
const VIBE_TOOLS: &[(&str, &str)] = &[
    ("read_file", "read_file"),
    ("read_many_files", "read_file"),
    ("list_directory", "read_file"),
    ("write_file", "write_file"),
    ("replace", "edit"),
    ("run_shell_command", "bash"),
    ("web_fetch", "web_fetch"),
    ("google_web_search", "web_search"),
    ("write_todos", "todo"),
    ("activate_skill", "skill"),
    ("ask_user", "ask_user_question"),
];

/// One tool name in Vibe's built-in vocabulary, when it has one there (a
/// hook matcher names one tool; nothing is widened to `read_file`).
pub(crate) fn vibe_tool(name: &str) -> Option<&'static str> {
    let gemini = gemini_tools(&[name.to_string()]);
    let gemini = gemini.first()?;
    VIBE_TOOLS
        .iter()
        .find(|(g, _)| g == gemini)
        .map(|(_, vibe)| *vibe)
}

/// The Gemini CLI names of the search tools Vibe has no tool for.
const VIBE_RETIRED_SEARCH: &[&str] = &["glob", "grep_search", "search_file_content"];

/// The tools of `tools` (as written) that Vibe cannot grant: those asking for
/// search, then those asking for subagents (see [`VIBE_TOOLS`]).
pub(crate) fn vibe_ungranted_tools(tools: &[String]) -> (Vec<String>, Vec<String>) {
    let mut search = Vec::new();
    let mut subagents = Vec::new();
    for tool in tools {
        match gemini_tools(std::slice::from_ref(tool))
            .first()
            .map(String::as_str)
        {
            Some(name) if VIBE_RETIRED_SEARCH.contains(&name) => search.push(tool.clone()),
            Some("invoke_agent") => subagents.push(tool.clone()),
            _ => {}
        }
    }
    (search, subagents)
}

/// Translate a tool list into Vibe's built-in tool names; a restricted list
/// in which nothing translates becomes read-only access, never every tool.
pub(crate) fn vibe_tools(tools: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for gemini in gemini_tools(tools) {
        if let Some((_, vibe)) = VIBE_TOOLS.iter().find(|(g, _)| *g == gemini) {
            if !out.iter().any(|t| t == vibe) {
                out.push(vibe.to_string());
            }
        }
    }
    if out.is_empty() && !tools.is_empty() {
        out.push("read_file".to_string());
    }
    out
}

/// Generate Mistral Vibe subagents as `.vibe/agents/<name>.toml`
/// (`agent_type = "subagent"`, a required `description`, the prompt as
/// `instructions`, tools as `enabled_tools`). `model` is left out: Vibe models
/// are aliases each user defines.
pub fn generate_vibe_agents(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    generate_vibe_agents_in(&project_root.join(".vibe").join("agents"), agents)
}

/// [`generate_vibe_agents`] into `agents_dir` (a plugin bundle's
/// `ai.mistral.vibe/agents/`).
pub fn generate_vibe_agents_in(
    agents_dir: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();
    for agent in agents {
        let mut document = toml_edit::DocumentMut::new();
        document["agent_type"] = toml_edit::value("subagent");
        document["description"] =
            toml_edit::value(description_or_name(&agent.description, &agent.name));
        document["instructions"] = toml_edit::value(agent.content.trim());
        let tools = vibe_tools(&agent.tools);
        if !tools.is_empty() {
            let mut array = toml_edit::Array::new();
            for tool in tools {
                array.push(tool);
            }
            document["enabled_tools"] = toml_edit::value(array);
        }
        files.push((
            agents_dir.join(format!("{}.toml", sanitize_name(&agent.name))),
            document.to_string(),
        ));
    }
    Ok(files)
}

/// Agent names Codex defines itself; a project file of that name would override
/// a built-in role, so conforme never writes one.
const CODEX_BUILTIN_AGENTS: &[&str] = &["default", "worker", "explorer"];

/// Whether `name` is one of Codex's built-in agent roles.
pub(crate) fn is_codex_builtin_agent(name: &str) -> bool {
    let name = sanitize_name(name);
    CODEX_BUILTIN_AGENTS.contains(&name.as_str())
}

/// Generate Codex custom agents as `.codex/agents/<name>.toml` (`name`,
/// `description`, `developer_instructions`). Built-in role names are skipped.
pub fn generate_codex_agents(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let agents_dir = project_root.join(".codex").join("agents");
    let mut files = Vec::new();
    for agent in agents {
        if is_codex_builtin_agent(&agent.name) {
            continue;
        }
        let name = sanitize_name(&agent.name);
        let mut document = toml_edit::DocumentMut::new();
        document["name"] = toml_edit::value(name.as_str());
        document["description"] =
            toml_edit::value(description_or_name(&agent.description, &agent.name));
        document["developer_instructions"] = toml_edit::value(agent.content.trim());
        files.push((
            agents_dir.join(format!("{name}.toml")),
            document.to_string(),
        ));
    }
    Ok(files)
}

/// Whether a `.codex/agents/*.toml` file has the shape conforme writes: it
/// parses as TOML and holds only `name`, `description` and
/// `developer_instructions` (any other key is the user's own setting).
pub(crate) fn is_conforme_codex_agent_file(path: &Path) -> bool {
    crate::config::read_text(path)
        .ok()
        .and_then(|content| content.parse::<toml::Table>().ok())
        .is_some_and(|table| {
            table.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "name" | "description" | "developer_instructions"
                )
            })
        })
}

/// Read Codex custom agents back from `.codex/agents/**/*.toml`. A file
/// without a non-empty `name`, `description` ("agent role … must define a
/// description", `codex-rs/agent-roles/src/loader.rs`) or
/// `developer_instructions`, and a built-in role name, is skipped.
pub(crate) fn read_codex_agents(project_root: &Path) -> Result<Vec<NormalizedAgent>> {
    let agents_dir = project_root.join(".codex").join("agents");
    let mut agents = Vec::new();
    for path in crate::adapters::collect_rule_files(&agents_dir, "toml")? {
        let Ok(content) = crate::config::read_text(&path) else {
            continue;
        };
        let Ok(table) = content.parse::<toml::Table>() else {
            continue;
        };
        let text = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
        };
        let name = text("name");
        let instructions = text("developer_instructions");
        let description = text("description");
        if [name, description, instructions].contains(&"") || is_codex_builtin_agent(name) {
            continue;
        }
        agents.push(NormalizedAgent {
            name: name.to_string(),
            description: description.to_string(),
            content: instructions.to_string(),
            ..Default::default()
        });
    }
    Ok(agents)
}

/// Whether a `.vibe/agents/*.toml` file is a subagent (`agent_type =
/// "subagent"`), the kind conforme writes; anything else is a mode the user
/// defined.
pub(crate) fn is_vibe_subagent_file(path: &Path) -> bool {
    crate::config::read_text(path)
        .ok()
        .and_then(|content| content.parse::<toml::Value>().ok())
        .is_some_and(|value| {
            value.get("agent_type").and_then(toml::Value::as_str) == Some("subagent")
        })
}

/// Read Mistral Vibe subagents back from `.vibe/agents/*.toml`. The prompt is
/// `instructions`, or the `.vibe/prompts/<system_prompt_id>.md` file.
pub(crate) fn read_vibe_agents(project_root: &Path) -> Result<Vec<NormalizedAgent>> {
    read_vibe_agents_in(
        &project_root.join(".vibe").join("agents"),
        &project_root.join(".vibe").join("prompts"),
    )
}

/// The subagents in `agents_dir` (`.vibe/agents/`, or a plugin bundle's
/// `ai.mistral.vibe/agents/`), a `system_prompt_id` read from `prompts_dir`.
pub(crate) fn read_vibe_agents_in(
    agents_dir: &Path,
    prompts_dir: &Path,
) -> Result<Vec<NormalizedAgent>> {
    let mut agents = Vec::new();
    if !agents_dir.is_dir() {
        return Ok(agents);
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(agents_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "toml") && is_vibe_subagent_file(p))
        .collect();
    paths.sort();
    for path in paths {
        let value = crate::redact::toml_table(&crate::config::read_text(&path)?)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        let text = |key: &str| {
            value
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
        };
        let content = match text("instructions") {
            Some(instructions) => instructions,
            None => text("system_prompt_id")
                .and_then(|id| crate::config::read_text(&prompts_dir.join(format!("{id}.md"))).ok())
                .unwrap_or_default(),
        };
        let tools = value
            .get("enabled_tools")
            .and_then(toml::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        agents.push(NormalizedAgent {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            description: text("description").unwrap_or_default(),
            content: content.trim().to_string(),
            tools,
            ..Default::default()
        });
    }
    Ok(agents)
}

/// Generate Copilot agent files in `.github/agents/<name>.agent.md`.
pub fn generate_copilot_agents(
    project_root: &Path,
    agents: &[crate::config::NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let agents_dir = project_root.join(".github").join("agents");
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.agent.md", sanitize_name(&agent.name));
        let mut fields = BTreeMap::new();
        fields.insert(
            "name".to_string(),
            serde_norway::Value::String(agent.name.clone()),
        );
        fields.insert(
            "description".to_string(),
            serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
        );
        if let Some(model) = copilot_model(agent.model.as_deref()) {
            fields.insert(
                "model".to_string(),
                serde_norway::Value::String(model.to_string()),
            );
        }
        insert_tool_list(&mut fields, &copilot_tools(&agent.tools));

        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// Generate Claude Code subagent files in `.claude/agents/<name>.md`.
pub fn generate_claude_agents(
    project_root: &Path,
    agents: &[crate::config::NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    generate_claude_agents_in(&project_root.join(".claude").join("agents"), agents)
}

/// [`generate_claude_agents`] into `agents_dir` (a plugin bundle's
/// `agents/`).
pub fn generate_claude_agents_in(
    agents_dir: &Path,
    agents: &[crate::config::NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.md", sanitize_name(&agent.name));
        let fields = claude_agent_fields(agent);
        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// The frontmatter fields of a Claude Code subagent file.
fn claude_agent_fields(agent: &NormalizedAgent) -> frontmatter::Fields {
    let mut fields = BTreeMap::new();
    fields.insert(
        "name".to_string(),
        serde_norway::Value::String(sanitize_name(&agent.name)),
    );
    fields.insert(
        "description".to_string(),
        serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
    );
    if let Some(model) = claude_model(agent.model.as_deref()) {
        fields.insert(
            "model".to_string(),
            serde_norway::Value::String(model.to_string()),
        );
    }
    // Names from other hosts are translated; a list in which nothing
    // resolves would make Claude Code refuse to launch the subagent, so an
    // untranslatable list becomes read-only access (never every tool).
    let tools = claude_tools(&agent.tools);
    if !tools.is_empty() {
        fields.insert(
            "tools".to_string(),
            serde_norway::Value::String(tools.join(", ")),
        );
    }
    if let Some(color) = &agent.color {
        fields.insert(
            "color".to_string(),
            serde_norway::Value::String(color.clone()),
        );
    }
    if let Some(permission_mode) = &agent.permission_mode {
        fields.insert(
            "permissionMode".to_string(),
            serde_norway::Value::String(permission_mode.clone()),
        );
    }
    fields
}

/// Generate Grok Build agent files in `.cursor/agents/<name>.md`.
/// Grok Build subagents use `.md` (not `.mdc`) and support only `name`, `description`,
/// `model`, `readonly`, `is_background`. The `tools` field is not recognized;
/// tool access is inherited from the parent agent.
pub fn generate_cursor_agents(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let agents_dir = project_root.join(".cursor").join("agents");
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.md", sanitize_name(&agent.name));
        let mut fields = BTreeMap::new();
        // Grok Build subagent names use lowercase letters and hyphens.
        fields.insert(
            "name".to_string(),
            serde_norway::Value::String(sanitize_name(&agent.name)),
        );
        fields.insert(
            "description".to_string(),
            serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
        );
        if let Some(model) = cursor_model(agent.model.as_deref()) {
            fields.insert(
                "model".to_string(),
                serde_norway::Value::String(model.to_string()),
            );
        }

        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// Generate Kiro agent files in `.kiro/agents/<name>.md`.
pub fn generate_kiro_agents(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let agents_dir = project_root.join(".kiro").join("agents");
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.md", sanitize_name(&agent.name));
        // Kiro derives the agent name from the file path: the frontmatter
        // `name` is optional, so we do not emit one.
        let mut fields = BTreeMap::new();
        fields.insert(
            "description".to_string(),
            serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
        );
        if let Some(model) = kiro_model(agent.model.as_deref()) {
            fields.insert(
                "model".to_string(),
                serde_norway::Value::String(model.to_string()),
            );
        }
        insert_tool_list(&mut fields, &kiro_tools(&agent.tools));

        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// Common tool names across hosts (Claude Code, Copilot, Gemini CLI, Kiro,
/// Codex) and their equivalent in each tool that validates `tools` against
/// its own vocabulary. Matching is case-insensitive.
const TOOL_EQUIVALENTS: &[(&str, &str, &str, &str)] = &[
    // (source name, Gemini tool, Kiro tool, Claude Code tool)
    ("read", "read_file", "read", "Read"),
    ("read_file", "read_file", "read", "Read"),
    ("read_many_files", "read_many_files", "read", "Read"),
    ("fs_read", "read_file", "read", "Read"),
    // Kiro: the `read` tag, which CLI 2.x and V3 both accept; their tool IDs
    // differ (2.x `glob` / `grep`, V3 `file_search` / `grep_search`,
    // https://kiro.dev/docs/tools/).
    ("glob", "glob", "read", "Glob"),
    ("file_search", "glob", "read", "Glob"),
    ("grep", "grep_search", "read", "Grep"),
    ("grep_search", "grep_search", "read", "Grep"),
    ("search_file_content", "grep_search", "read", "Grep"),
    ("search", "grep_search", "read", "Grep"),
    ("codebase", "grep_search", "read", "Grep"),
    ("ls", "list_directory", "read", "Glob"),
    ("list_directory", "list_directory", "read", "Glob"),
    ("write", "write_file", "write", "Write"),
    ("write_file", "write_file", "write", "Write"),
    ("fs_write", "write_file", "write", "Write"),
    ("edit", "replace", "write", "Edit"),
    ("replace", "replace", "write", "Edit"),
    ("str_replace", "replace", "write", "Edit"),
    ("fs_append", "write_file", "write", "Write"),
    ("multiedit", "replace", "write", "Edit"),
    ("editfiles", "replace", "write", "Edit"),
    ("notebookedit", "replace", "write", "NotebookEdit"),
    ("bash", "run_shell_command", "shell", "Bash"),
    ("run_shell_command", "run_shell_command", "shell", "Bash"),
    ("execute", "run_shell_command", "shell", "Bash"),
    ("execute_bash", "run_shell_command", "shell", "Bash"),
    ("execute_cmd", "run_shell_command", "shell", "Bash"),
    ("execute_pwsh", "run_shell_command", "shell", "PowerShell"),
    ("exec", "run_shell_command", "shell", "Bash"),
    ("shell", "run_shell_command", "shell", "Bash"),
    ("terminal", "run_shell_command", "shell", "Bash"),
    ("runcommands", "run_shell_command", "shell", "Bash"),
    ("powershell", "run_shell_command", "shell", "PowerShell"),
    ("webfetch", "web_fetch", "web_fetch", "WebFetch"),
    ("web_fetch", "web_fetch", "web_fetch", "WebFetch"),
    ("fetch", "web_fetch", "web_fetch", "WebFetch"),
    // Kiro: the `web` tag (2.x `web_search`, V3 `remote_web_search`).
    ("websearch", "google_web_search", "web", "WebSearch"),
    ("web_search", "google_web_search", "web", "WebSearch"),
    ("remote_web_search", "google_web_search", "web", "WebSearch"),
    ("google_web_search", "google_web_search", "web", "WebSearch"),
    ("web", "web_fetch", "web", "WebFetch"),
    // Kiro's task-list tool is CLI 2.x's `task` (aliases `todo`, `todo_list`);
    // "CLI V3 has no task-list tool" (https://kiro.dev/docs/tools/), where
    // `todo` selects nothing.
    ("todowrite", "write_todos", "todo", "TodoWrite"),
    ("write_todos", "write_todos", "todo", "TodoWrite"),
    ("todo", "write_todos", "todo", "TodoWrite"),
    ("todo_list", "write_todos", "todo", "TodoWrite"),
    ("task", "invoke_agent", "subagent", "Agent"),
    ("agent", "invoke_agent", "subagent", "Agent"),
    ("invoke_agent", "invoke_agent", "subagent", "Agent"),
    ("subagent", "invoke_agent", "subagent", "Agent"),
    ("use_subagent", "invoke_agent", "subagent", "Agent"),
    ("invoke_sub_agent", "invoke_agent", "subagent", "Agent"),
    ("askuserquestion", "ask_user", "", "AskUserQuestion"),
    ("ask_user", "ask_user", "", "AskUserQuestion"),
    ("skill", "activate_skill", "", "Skill"),
    ("activate_skill", "activate_skill", "", "Skill"),
    ("ask_user_question", "ask_user", "", "AskUserQuestion"),
    // Every MCP tool: Gemini `mcp_*`, Kiro `@mcp`; Claude Code has no
    // wildcard for it.
    ("mcp_*", "mcp_*", "@mcp", ""),
    ("@mcp", "mcp_*", "@mcp", ""),
];

/// Gemini CLI built-in tool names (`ALL_BUILTIN_TOOL_NAMES` plus the legacy
/// `search_file_content` alias). A subagent listing any other name is
/// rejected whole.
const GEMINI_TOOLS: &[&str] = &[
    "glob",
    "write_todos",
    "write_file",
    "google_web_search",
    "web_fetch",
    "replace",
    "run_shell_command",
    "grep_search",
    "search_file_content",
    "read_many_files",
    "read_file",
    "list_directory",
    "activate_skill",
    "ask_user",
    "tracker_create_task",
    "tracker_update_task",
    "tracker_get_task",
    "tracker_list_tasks",
    "tracker_add_dependency",
    "tracker_visualize",
    "get_internal_docs",
    "enter_plan_mode",
    "exit_plan_mode",
    "update_topic",
    "complete_task",
    "invoke_agent",
    "read_mcp_resource",
    "list_mcp_resources",
    "*",
];

/// Kiro agent `tools` values: the category tags, the individual built-in
/// tools, and their documented legacy aliases (besides `@server[/tool]`).
const KIRO_TOOLS: &[&str] = &[
    // tags
    "read",
    "write",
    "shell",
    "web",
    "subagent",
    "knowledge",
    "todo_list",
    "@builtin",
    "@mcp",
    "*",
    // built-in tools (`glob`, `grep` and `web_search`, CLI 2.x IDs V3 renamed,
    // are written as their `read` / `web` tag through TOOL_EQUIVALENTS)
    "aws",
    "web_fetch",
    "introspect",
    "code",
    "tool_search",
    "delegate",
    "report",
    "thinking",
    "todo",
    "goal",
    "session",
    // aliases
    "fs_read",
    "fsRead",
    "fs_write",
    "fsWrite",
    "execute_bash",
    "execute_cmd",
    "use_aws",
    "use_subagent",
];

/// Claude Code built-in tool names a subagent's `tools` may list. A list in
/// which nothing resolves makes Claude Code refuse to launch the subagent.
const CLAUDE_TOOLS: &[&str] = &[
    "Agent",
    "Artifact",
    "AskUserQuestion",
    "Bash",
    "CodeHost",
    "CronCreate",
    "CronDelete",
    "CronList",
    "Edit",
    "EndConversation",
    "EnterPlanMode",
    "EnterWorktree",
    "ExitPlanMode",
    "ExitWorktree",
    "Glob",
    "Grep",
    "ListAgents",
    "ListConnectors",
    "ListMcpResourcesTool",
    "ListPlugins",
    "ListSkills",
    "LSP",
    "McpEvents",
    "Monitor",
    "NotebookEdit",
    "PowerShell",
    "PushNotification",
    "Read",
    "ReadMcpResourceTool",
    "ReadNotifications",
    "RemoteTrigger",
    "REPL",
    "ReportFindings",
    "ScheduleWakeup",
    "SearchMcpRegistry",
    "SearchPlugins",
    "SearchSkills",
    "SendFeedback",
    "SendMessage",
    "SendUserFile",
    "ShareOnboardingGuide",
    "Skill",
    "SubagentHandback",
    "SuggestConnectors",
    "SuggestPluginInstall",
    "SuggestSkills",
    "Task",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "TaskUpdate",
    "TodoWrite",
    "ToolSearch",
    "WaitForMcpServers",
    "WebFetch",
    "WebSearch",
    "Workflow",
    "Write",
];

/// VS Code's tool sets, whose tools are written `read/readFile` like the tools
/// of an MCP server (`SpecedToolAliases` in its `languageModelToolsService.ts`).
const VSCODE_TOOL_SETS: &[&str] = &[
    "agent", "edit", "execute", "read", "search", "todo", "vscode", "web",
];

/// An MCP tool reference in any host's spelling, as `(server, tool)`, where
/// `tool` is `None` for "every tool of the server":
/// Claude Code / Devin `mcp__srv__tool` and `mcp__srv`, Gemini
/// `mcp_srv_tool` and `mcp_srv_*`, Kiro `@srv/tool` and `@srv`, Copilot
/// `srv/tool` and `srv/*`.
fn parse_mcp_tool(name: &str) -> Option<(&str, Option<&str>)> {
    if let Some(rest) = name.strip_prefix("mcp__") {
        return match rest.split_once("__") {
            Some((server, "*")) => Some((server, None)),
            Some((server, tool)) => Some((server, Some(tool))),
            None => Some((rest, None)),
        }
        .filter(|(server, _)| !server.is_empty());
    }
    if let Some(rest) = name.strip_prefix("mcp_") {
        let (server, tool) = rest.split_once('_')?;
        let tool = if tool == "*" { None } else { Some(tool) };
        return (!server.is_empty() && tool != Some("")).then_some((server, tool));
    }
    if let Some(rest) = name.strip_prefix('@') {
        if rest == "builtin" || rest == "mcp" {
            return None;
        }
        return match rest.split_once('/') {
            Some((server, tool)) => Some((server, Some(tool))),
            None => Some((rest, None)),
        }
        .filter(|(server, _)| !server.is_empty());
    }
    // A `.` marks a VS Code extension (`azure.some-extension/some-tool`).
    let slug = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let (server, tool) = name.split_once('/')?;
    let tool = if tool == "*" { None } else { Some(tool) };
    let is_server = !server.is_empty()
        && server.chars().all(slug)
        && !VSCODE_TOOL_SETS.contains(&server)
        && tool != Some("");
    is_server.then_some((server, tool))
}

/// Whether `name` is an MCP tool name Gemini's agent validator accepts
/// (`mcp_<server>_<tool>` or `mcp_<server>_*`, slug characters only).
fn is_gemini_mcp_tool(name: &str) -> bool {
    let slug = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
    };
    name.strip_prefix("mcp_")
        .filter(|rest| !rest.starts_with('_'))
        .and_then(|rest| rest.split_once('_'))
        .is_some_and(|(server, tool)| {
            slug(server) && (tool == "*" || (slug(tool) && !tool.chars().all(|c| c == '_')))
        })
}

/// Translate a tool list into Gemini CLI tool names. Names Gemini already
/// knows (built-ins, `*`, `mcp_<server>_<tool>`, `discovered_tool_*`) pass
/// through, MCP tools in another host's spelling are rewritten, known
/// equivalents are mapped, and anything else is dropped so the agent is not
/// rejected.
fn gemini_tools(tools: &[String]) -> Vec<String> {
    translate_tools(
        tools,
        |t| {
            if GEMINI_TOOLS.contains(&t)
                || is_gemini_mcp_tool(t)
                || t.starts_with("discovered_tool_")
            {
                return Some(t.to_string());
            }
            let (server, tool) = parse_mcp_tool(t)?;
            let fqn = format!("mcp_{server}_{}", tool.unwrap_or("*"));
            is_gemini_mcp_tool(&fqn).then_some(fqn)
        },
        |row| row.1,
        "read_file",
    )
}

/// The entries of `tools` that name every tool of an MCP server Gemini CLI
/// cannot select: it reads a server's name up to the first `_`
/// (`parseMcpToolName`), so `mcp_my_server_*` is not a valid tool name there
/// and [`gemini_tools`] leaves it out.
pub(crate) fn gemini_unselectable_servers(tools: &[String]) -> Vec<&str> {
    tools
        .iter()
        .map(String::as_str)
        .filter(|tool| match parse_mcp_tool(tool) {
            Some((server, None)) => server.contains('_'),
            Some((_, Some(rest))) => !tool.starts_with("mcp__") && rest.ends_with("_*"),
            None => false,
        })
        .collect()
}

/// What precedes a name in a Kiro `tools` entry that allows one subagent.
const KIRO_SUBAGENT: &str = "subagent/";

/// The agents Claude Code's `Agent(a, b)` (formerly `Task(a, b)`) allows.
fn allowed_subagents(tool: &str) -> Option<Vec<&str>> {
    let names = ["Agent(", "Task("]
        .iter()
        .find_map(|prefix| tool.strip_prefix(prefix))?
        .strip_suffix(')')?;
    let names: Vec<&str> = names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    (!names.is_empty()).then_some(names)
}

/// Respell what other hosts would misread in the `tools` of a Kiro agent:
/// - `task` is its task-list tool (aliases `todo`, `todo_list`), which they
///   would take for their subagent tool;
/// - `subagent/<name>` allows one subagent, and looks like the tool of an MCP
///   server: it becomes Claude Code's `Agent(<name>)`.
pub(crate) fn normalize_kiro_tools(tools: &mut Vec<String>) {
    let allowed: Vec<String> = tools
        .iter()
        .filter_map(|tool| tool.strip_prefix(KIRO_SUBAGENT))
        // conforme names a nested agent (`team/planner`) by its file.
        .map(|name| sanitize_name(name.rsplit('/').next().unwrap_or(name)))
        .collect();
    tools.retain(|tool| !tool.starts_with(KIRO_SUBAGENT));
    for tool in tools.iter_mut().filter(|tool| *tool == "task") {
        *tool = "todo".to_string();
    }
    // The plain tag allows every subagent.
    if !allowed.is_empty() && !tools.iter().any(|tool| tool == "subagent") {
        tools.push(format!("Agent({})", allowed.join(", ")));
    }
}

/// Translate a tool list into Kiro tools and tags, the same way as
/// [`gemini_tools`]; MCP tools become `@server[/tool]`.
///
/// Claude Code's `Agent(a, b)` is `subagent/a`, `subagent/b`: "To limit which
/// agents an agent can spawn in CLI V3, list `subagent/<name>` entries in its
/// `tools` instead of `subagent`"
/// (<https://kiro.dev/docs/custom-agents/subagents/>).
fn kiro_tools(tools: &[String]) -> Vec<String> {
    let tools: Vec<String> = tools
        .iter()
        .flat_map(|tool| match allowed_subagents(tool) {
            Some(names) => names
                .iter()
                .map(|name| format!("{KIRO_SUBAGENT}{}", sanitize_name(name)))
                .collect(),
            None => vec![tool.clone()],
        })
        .collect();
    translate_tools(
        &tools,
        |t| {
            if KIRO_TOOLS.contains(&t) || t.starts_with('@') || t.starts_with(KIRO_SUBAGENT) {
                return Some(t.to_string());
            }
            let (server, tool) = parse_mcp_tool(t)?;
            Some(match tool {
                Some(tool) => format!("@{server}/{tool}"),
                None => format!("@{server}"),
            })
        },
        |row| row.2,
        "read",
    )
}

/// Translate a tool list into Claude Code tool names, the same way as
/// [`gemini_tools`]; MCP tools become `mcp__server[__tool]`, and
/// `Agent(type)`-style restrictions of a known tool pass through.
fn claude_tools(tools: &[String]) -> Vec<String> {
    // Kiro's `*` / `@builtin` mean every tool; Claude Code has no wildcard,
    // and an absent `tools` means the same.
    if tools.iter().any(|t| t == "*" || t == "@builtin") {
        return Vec::new();
    }
    translate_tools(
        tools,
        |t| {
            let base = t.split_once('(').map_or(t, |(base, _)| base);
            if CLAUDE_TOOLS.contains(&base) {
                return Some(t.to_string());
            }
            let (server, tool) = parse_mcp_tool(t)?;
            Some(match tool {
                Some(tool) => format!("mcp__{server}__{tool}"),
                // "Without the trailing `__*`, `mcp__reports__v2` matches none
                // of that server's tools"
                // (https://code.claude.com/docs/en/sub-agents).
                None if server.contains("__") => format!("mcp__{server}__*"),
                None => format!("mcp__{server}"),
            })
        },
        |row| row.3,
        "Read",
    )
}

/// Write a tool list with names Copilot knows. It takes Claude Code's names as
/// aliases and VS Code's own, but ignores Gemini CLI's and Kiro's tool IDs
/// (`read_file`), which would leave the agent without tools; an MCP tool is
/// `server/tool`. Any other name is kept: "All unrecognized tool names are
/// ignored".
/// <https://docs.github.com/en/copilot/reference/custom-agents-configuration>
fn copilot_tools(tools: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tool in tools {
        let name = if tool == "@builtin" {
            "*".to_string()
        } else if let Some((server, mcp_tool)) = parse_mcp_tool(tool) {
            format!("{server}/{}", mcp_tool.unwrap_or("*"))
        } else if tool.contains('_') || tool == "replace" {
            TOOL_EQUIVALENTS
                .iter()
                .find(|row| row.0.eq_ignore_ascii_case(tool))
                .map_or_else(|| tool.clone(), |row| row.3.to_string())
        } else {
            tool.clone()
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Translate `tools` into a target vocabulary. A restricted source list in
/// which nothing translates becomes `[read_only]` rather than an empty list:
/// leaving `tools` out would hand the agent every tool, including shell and
/// write access the source never granted.
fn translate_tools(
    tools: &[String],
    native: impl Fn(&str) -> Option<String>,
    target: fn(&(&str, &'static str, &'static str, &'static str)) -> &'static str,
    read_only: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tool in tools {
        let mapped = native(tool).or_else(|| {
            TOOL_EQUIVALENTS
                .iter()
                .find(|row| row.0.eq_ignore_ascii_case(tool))
                .map(target)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
        });
        if let Some(name) = mapped {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    if out.is_empty() && !tools.is_empty() {
        out.push(read_only.to_string());
    }
    out
}

/// Insert `tools` as a YAML list, or leave it out when empty.
fn insert_tool_list(fields: &mut BTreeMap<String, serde_norway::Value>, tools: &[String]) {
    if tools.is_empty() {
        return;
    }
    let yaml_tools = tools
        .iter()
        .map(|t| serde_norway::Value::String(t.clone()))
        .collect();
    fields.insert(
        "tools".to_string(),
        serde_norway::Value::Sequence(yaml_tools),
    );
}

/// Generate Gemini CLI subagent files in `.gemini/agents/<name>.md`.
/// Gemini format: name, description, kind (local), tools, model in YAML frontmatter.
pub fn generate_gemini_agents(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    let agents_dir = project_root.join(".gemini").join("agents");
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.md", sanitize_name(&agent.name));
        let mut fields = BTreeMap::new();
        fields.insert(
            "name".to_string(),
            serde_norway::Value::String(sanitize_name(&agent.name)),
        );
        fields.insert(
            "description".to_string(),
            serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
        );
        fields.insert(
            "kind".to_string(),
            serde_norway::Value::String("local".to_string()),
        );
        insert_tool_list(&mut fields, &gemini_tools(&agent.tools));
        if let Some(model) = gemini_model(agent.model.as_deref()) {
            fields.insert(
                "model".to_string(),
                serde_norway::Value::String(model.to_string()),
            );
        }

        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// Generate OpenCode subagent markdown files in `.opencode/agents/<name>.md`.
/// OpenCode reads per-project agent markdown files from `.opencode/agents/`.
pub fn generate_opencode_agents_md(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    generate_opencode_style_agents(
        &project_root.join(".opencode").join("agents"),
        agents,
        false,
    )
}

/// Generate Kilo Code subagent markdown files in `.kilo/agents/<name>.md`,
/// in OpenCode's format (`description`, `mode: subagent`, `provider/model`),
/// except that a model variant has its own `variant` key: Kilo's `parseModel`
/// takes all that follows the `/` as the model id.
pub fn generate_kilo_agents_md(
    project_root: &Path,
    agents: &[NormalizedAgent],
) -> Result<Vec<(PathBuf, String)>> {
    generate_opencode_style_agents(&project_root.join(".kilo").join("agents"), agents, true)
}

fn generate_opencode_style_agents(
    agents_dir: &Path,
    agents: &[NormalizedAgent],
    variant_key: bool,
) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();

    for agent in agents {
        let filename = format!("{}.md", sanitize_name(&agent.name));
        let mut fields = BTreeMap::new();
        fields.insert(
            "description".to_string(),
            serde_norway::Value::String(description_or_name(&agent.description, &agent.name)),
        );
        fields.insert(
            "mode".to_string(),
            serde_norway::Value::String("subagent".to_string()),
        );
        if let Some(model) = opencode_model(agent.model.as_deref()) {
            let model = match model.split_once('#') {
                Some((model, variant)) if variant_key => {
                    if !variant.is_empty() {
                        fields.insert(
                            "variant".to_string(),
                            serde_norway::Value::String(variant.to_string()),
                        );
                    }
                    model
                }
                _ => model,
            };
            fields.insert(
                "model".to_string(),
                serde_norway::Value::String(model.to_string()),
            );
        }

        let content = frontmatter::serialize(&fields, &format!("{}\n", agent.content))?;
        files.push((agents_dir.join(filename), content));
    }

    Ok(files)
}

/// The `model` to write for an OpenCode agent. OpenCode resolves it as
/// `provider/model`, so a bare id such as `gpt-4o` or `sonnet` would become
/// provider `gpt-4o` with an empty model; such values are left out and the
/// agent uses OpenCode's default model.
pub(crate) fn opencode_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| {
        m.split_once('/')
            .is_some_and(|(provider, id)| !provider.is_empty() && !id.is_empty())
    })
}

/// The `model` to write for a Claude Code subagent: an alias (`sonnet`,
/// `opus`, `haiku`, `fable`), `inherit`, or a full `claude-*` id. Another
/// vendor's id (`gpt-4o`, `gemini-2.5-pro`) is left out, and the subagent
/// uses Claude Code's default model order. So is a dotted id such as Kiro's
/// `claude-sonnet-4.5`: Claude Code spells versions with hyphens.
pub(crate) fn claude_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| {
        matches!(*m, "sonnet" | "opus" | "haiku" | "fable" | "inherit")
            || (m.starts_with("claude-") && !m.contains('.'))
    })
}

/// A model value that only means something to another host: a Claude Code or
/// Gemini CLI alias, or an OpenCode `provider/model` id.
fn is_foreign_model_alias(model: &str) -> bool {
    matches!(
        model,
        "sonnet" | "opus" | "haiku" | "fable" | "pro" | "flash" | "flash-lite" | "flash_lite"
    ) || model.contains('/')
}

/// The `model` to write for a Kiro agent. With a model Kiro cannot use, "the
/// first prompt can fail instead of falling back automatically", so another
/// host's alias and `inherit` (not a Kiro value) are left out and the agent
/// uses Kiro's default.
pub(crate) fn kiro_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| *m != "inherit" && !is_foreign_model_alias(m))
}

/// The `model` to write for a Copilot custom agent (a model name or id such
/// as `GPT-5 (copilot)` or `gpt-4o`); another host's alias is left out.
pub(crate) fn copilot_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| *m != "inherit" && !is_foreign_model_alias(m))
}

/// The `model` to write for an Antigravity subagent: only `inherit` and its
/// tiers `pro`, `flash` and `flash_lite` (Gemini CLI's `flash-lite`, which
/// Antigravity refuses: "The loader skips this agent"); any other value is
/// left out.
pub(crate) fn antigravity_model(model: &str) -> Option<String> {
    match model {
        "inherit" | "flash" | "pro" => Some(model.to_string()),
        "flash-lite" | "flash_lite" => Some("flash_lite".to_string()),
        _ => None,
    }
}

/// The `model` to write for a Grok Build subagent: `inherit` or a model id;
/// another host's alias is left out.
pub(crate) fn cursor_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| !is_foreign_model_alias(m))
}

/// The `model` to write for a Gemini CLI subagent. Gemini passes any other
/// value to its API unchanged, so a Claude alias such as `sonnet` would load
/// and then fail on every call; only `inherit`, Gemini's aliases (`auto`,
/// `pro`, `flash`, `flash-lite`), `gemini-*` ids and the `gemma-*` ids
/// Gemini CLI also accepts are written.
pub(crate) fn gemini_model(model: Option<&str>) -> Option<&str> {
    model.filter(|m| {
        matches!(*m, "inherit" | "auto" | "pro" | "flash" | "flash-lite")
            || m.starts_with("gemini-")
            || m.starts_with("gemma-")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vibe 3.2.3 retired `grep` and `task` (`RETIRED_TOOL_NAMES`: "a tool
    /// filter naming one matches nothing"), so neither is ever written; a
    /// restricted list left with nothing still gets read-only access.
    #[test]
    fn test_vibe_tools_leave_out_grep_and_task() {
        let tools = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            vibe_tools(&tools(&["Read", "Grep", "Glob", "Task", "Bash"])),
            vec!["read_file", "bash"]
        );
        assert_eq!(vibe_tools(&tools(&["Grep", "Glob"])), vec!["read_file"]);
        assert_eq!(vibe_tools(&tools(&["invoke_agent"])), vec!["read_file"]);
        assert_eq!(vibe_tool("Grep"), None);
        assert_eq!(vibe_tool("Task"), None);
        assert_eq!(
            vibe_ungranted_tools(&tools(&["Read", "Grep", "Glob", "Task"])),
            (
                vec!["Grep".to_string(), "Glob".to_string()],
                vec!["Task".to_string()]
            )
        );
        let files = generate_vibe_agents(
            Path::new("/tmp/test"),
            &[NormalizedAgent {
                name: "reviewer".into(),
                tools: tools(&["Read", "Grep", "Glob"]),
                ..Default::default()
            }],
        )
        .unwrap();
        assert!(
            files[0].1.contains("enabled_tools = [\"read_file\"]"),
            "{}",
            files[0].1
        );
    }

    #[test]
    fn test_tool_list_all_forms() {
        use serde_norway::Value;
        // Comma-separated string
        assert_eq!(
            parse_frontmatter_tool_list(Some(&Value::String("Read, Bash, Write".to_string()))),
            vec!["Read", "Bash", "Write"]
        );
        // Space-separated string (the form conforme writes for subagents/skills)
        assert_eq!(
            parse_frontmatter_tool_list(Some(&Value::String("Read Bash Write".to_string()))),
            vec!["Read", "Bash", "Write"]
        );
        // Mixed comma + space (must not collapse into one token)
        assert_eq!(
            parse_frontmatter_tool_list(Some(&Value::String("Read, Bash Write".to_string()))),
            vec!["Read", "Bash", "Write"]
        );
        // YAML sequence (Claude's own `--agents` JSON / list-style frontmatter)
        let seq = Value::Sequence(vec![
            Value::String("Read".to_string()),
            Value::String("Grep".to_string()),
        ]);
        assert_eq!(
            parse_frontmatter_tool_list(Some(&seq)),
            vec!["Read", "Grep"]
        );
        // Spaces and commas inside parentheses belong to the tool
        assert_eq!(
            parse_frontmatter_tool_list(Some(&Value::String(
                "Bash(git add:*), Bash(git status:*) Read".to_string()
            ))),
            vec!["Bash(git add:*)", "Bash(git status:*)", "Read"]
        );
        // Missing field
        assert!(parse_frontmatter_tool_list(None).is_empty());
    }

    #[test]
    fn test_codex_agent_file_round_trips() {
        let dir = tempfile::TempDir::new().unwrap();
        let agents = vec![NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Code review".to_string(),
            content: "Review for bugs.\n".to_string(),
            ..Default::default()
        }];
        let files = generate_codex_agents(dir.path(), &agents).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, dir.path().join(".codex/agents/reviewer.toml"));
        std::fs::create_dir_all(files[0].0.parent().unwrap()).unwrap();
        std::fs::write(&files[0].0, &files[0].1).unwrap();
        assert!(is_conforme_codex_agent_file(&files[0].0));
        let read = read_codex_agents(dir.path()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "reviewer");
        assert_eq!(read[0].description, "Code review");
        assert_eq!(read[0].content, "Review for bugs.");
    }

    #[test]
    fn test_codex_builtin_agent_names_are_not_written() {
        let agents: Vec<NormalizedAgent> = ["default", "Worker", "explorer", "custom"]
            .iter()
            .map(|name| NormalizedAgent {
                name: name.to_string(),
                description: "d".to_string(),
                content: "c".to_string(),
                ..Default::default()
            })
            .collect();
        let files = generate_codex_agents(Path::new("/tmp/test"), &agents).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].0.ends_with("custom.toml"));
        assert!(is_codex_builtin_agent("Explorer"));
        assert!(!is_codex_builtin_agent("custom"));
    }

    #[test]
    fn test_codex_agent_with_other_keys_is_not_conforme_shaped() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("mine.toml");
        std::fs::write(
            &path,
            "name = \"mine\"\ndescription = \"d\"\ndeveloper_instructions = \"x\"\nmodel = \"gpt-5\"\n",
        )
        .unwrap();
        assert!(!is_conforme_codex_agent_file(&path));
    }

    #[test]
    fn test_empty_description_falls_back_to_name_for_every_host() {
        // Codex, Copilot, Gemini, OpenCode and Zoo Code skip a skill or agent
        // without a description, so none may be written without one.
        let root = Path::new("/tmp/test");
        let skills = vec![NormalizedSkill {
            name: "deploy".to_string(),
            content: "Run deploy.".to_string(),
            ..Default::default()
        }];
        let agents = vec![NormalizedAgent {
            name: "reviewer".to_string(),
            content: "Review.".to_string(),
            ..Default::default()
        }];
        let skill_files = [
            generate_skills(root, &skills, &CLAUDE_SKILLS).unwrap(),
            generate_skills(root, &skills, &CURSOR_SKILLS).unwrap(),
            generate_skills(root, &skills, &CODEX_SKILLS).unwrap(),
            generate_skills(root, &skills, &COPILOT_SKILLS).unwrap(),
            generate_skills(root, &skills, &KIRO_SKILLS).unwrap(),
            generate_skills(root, &skills, &DEVIN_SKILLS).unwrap(),
            generate_skills(root, &skills, &ZOOCODE_SKILLS).unwrap(),
            generate_skills(root, &skills, &OPENCODE_SKILLS).unwrap(),
            generate_skills(root, &skills, &DEEPSEEK_SKILLS).unwrap(),
            generate_skills(root, &skills, &GEMINI_SKILLS).unwrap(),
        ];
        for files in skill_files {
            assert!(
                files[0].1.contains("description: deploy\n"),
                "{}",
                files[0].1
            );
        }
        let agent_files = [
            generate_claude_agents(root, &agents).unwrap(),
            generate_cursor_agents(root, &agents).unwrap(),
            generate_copilot_agents(root, &agents).unwrap(),
            generate_kiro_agents(root, &agents).unwrap(),
            generate_gemini_agents(root, &agents).unwrap(),
            generate_opencode_agents_md(root, &agents).unwrap(),
        ];
        for files in agent_files {
            assert!(
                files[0].1.contains("description: reviewer\n"),
                "{}",
                files[0].1
            );
        }
    }

    #[test]
    fn test_cursor_agent_name_is_sanitized() {
        // Grok Build subagent names use lowercase letters and hyphens.
        let agents = vec![NormalizedAgent {
            name: "Code Reviewer".to_string(),
            description: "Review".to_string(),
            ..Default::default()
        }];
        let files = generate_cursor_agents(Path::new("/tmp/test"), &agents).unwrap();
        assert!(
            files[0].1.contains("name: code-reviewer\n"),
            "{}",
            files[0].1
        );
    }

    #[test]
    fn test_generate_claude_skill() {
        let skills = vec![NormalizedSkill {
            name: "deploy".to_string(),
            description: "Deploy the app".to_string(),
            content: "Run npm run deploy".to_string(),
            allowed_tools: vec!["Bash".to_string()],
            ..Default::default()
        }];
        let files = generate_skills(Path::new("/tmp/test"), &skills, &CLAUDE_SKILLS).unwrap();
        assert_eq!(files.len(), 2); // SKILL.md + conforme marker
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .ends_with("SKILL.md"));
        assert!(files[0].1.contains("name: deploy"));
        assert!(files[0].1.contains("description: Deploy the app"));
        assert!(files[0].1.contains("allowed-tools: Bash"));
    }

    #[test]
    fn test_generate_copilot_skill() {
        // Copilot documents skills at `.github/skills/<name>/SKILL.md`.
        let skills = vec![NormalizedSkill {
            name: "Deploy App".to_string(),
            description: "Deploy the app".to_string(),
            content: "Run npm run deploy".to_string(),
            allowed_tools: vec![
                "shell".to_string(),
                "bash".to_string(),
                "Bash(git add:*)".to_string(),
            ],
            ..Default::default()
        }];
        let files = generate_skills(Path::new("/tmp/test"), &skills, &COPILOT_SKILLS).unwrap();
        assert_eq!(files.len(), 2); // SKILL.md + conforme marker
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .ends_with(".github/skills/deploy-app/SKILL.md"));
        assert!(files[0].1.contains("name: deploy-app"));
        assert!(files[0].1.contains("description: Deploy the app"));
        // "Comma-separated list or YAML array of tools" (Copilot CLI
        // command reference), read back whole.
        assert!(
            files[0]
                .1
                .contains("allowed-tools: shell, bash, Bash(git add:*)")
                || files[0]
                    .1
                    .contains("allowed-tools: 'shell, bash, Bash(git add:*)'"),
            "{}",
            files[0].1
        );
        assert!(files[0].1.contains("Run npm run deploy"));
        let (fields, _) = crate::frontmatter::parse(&files[0].1).unwrap();
        assert_eq!(
            parse_frontmatter_tool_list(fields.get("allowed-tools")),
            skills[0].allowed_tools
        );
    }

    #[test]
    fn test_generate_copilot_agent() {
        let agents = vec![crate::config::NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Code reviewer".to_string(),
            content: "Review for bugs.".to_string(),
            model: Some("gpt-4o".to_string()),
            tools: vec!["codebase".to_string()],
            ..Default::default()
        }];
        let files = generate_copilot_agents(Path::new("/tmp/test"), &agents).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0]
            .0
            .to_string_lossy()
            .replace('\\', "/")
            .ends_with(".agent.md"));
        assert!(files[0].1.contains("name: reviewer"));
        assert!(files[0].1.contains("model: gpt-4o"));
    }

    #[test]
    fn test_copilot_agent_tools_use_names_copilot_knows() {
        // Copilot ignores a tool name it does not know: an agent synced from
        // Gemini CLI had no tool at all.
        let tools = |names: &[&str]| {
            copilot_tools(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            tools(&[
                "read_file",
                "grep_search",
                "run_shell_command",
                "replace",
                "write_file",
                "web_fetch"
            ]),
            ["Read", "Grep", "Bash", "Edit", "Write", "WebFetch"]
        );
        assert_eq!(
            tools(&["mcp__github__get_issue", "mcp__docs"]),
            ["github/get_issue", "docs/*"]
        );
        assert_eq!(tools(&["@docs/find", "@builtin"]), ["docs/find", "*"]);
        // And back: Copilot's spelling was dropped by the other tools.
        let mcp = ["Read", "github/get_issue", "docs/*", "Read(src/*)"].map(String::from);
        assert_eq!(
            claude_tools(&mcp),
            ["Read", "mcp__github__get_issue", "mcp__docs", "Read(src/*)"]
        );
        // Copilot's and VS Code's own names, and unknown ones, stay.
        let own = [
            "read",
            "codebase",
            "gh/*",
            "x_custom",
            "read/readFile",
            "azure.ext/find",
        ];
        assert_eq!(tools(&own), own);
        // VS Code's tool sets and extensions are not MCP servers.
        let vscode = [
            "Bash",
            "read/readFile",
            "vscode/askQuestions",
            "azure.ext/find",
        ];
        assert_eq!(claude_tools(&vscode.map(String::from)), ["Bash"]);
    }

    #[test]
    fn test_foreign_model_aliases_are_left_out() {
        // A Claude alias or an OpenCode `provider/model` id means nothing to
        // Kiro (whose V3 requests then fail), Copilot or Grok Build.
        for m in ["sonnet", "opus", "flash", "anthropic/claude-sonnet-4-5"] {
            assert_eq!(kiro_model(Some(m)), None, "{m}");
            assert_eq!(copilot_model(Some(m)), None, "{m}");
            assert_eq!(cursor_model(Some(m)), None, "{m}");
        }
        assert_eq!(kiro_model(Some("inherit")), None);
        assert_eq!(cursor_model(Some("inherit")), Some("inherit"));
        assert_eq!(kiro_model(Some("auto")), Some("auto"));
        assert_eq!(
            kiro_model(Some("claude-sonnet-4.5")),
            Some("claude-sonnet-4.5")
        );
        assert_eq!(
            copilot_model(Some("GPT-5 (copilot)")),
            Some("GPT-5 (copilot)")
        );
        assert_eq!(copilot_model(Some("gpt-4o")), Some("gpt-4o"));
        assert_eq!(gemini_model(Some("gemma-4-27b-it")), Some("gemma-4-27b-it"));
        assert_eq!(claude_model(Some("claude-sonnet-4.5")), None);
        assert_eq!(
            claude_model(Some("claude-sonnet-4-5")),
            Some("claude-sonnet-4-5")
        );
        assert_eq!(gemini_model(Some("sonnet")), None);
    }

    #[test]
    fn test_agent_model_is_filtered_for_kiro_copilot_and_cursor() {
        let agents = vec![crate::config::NormalizedAgent {
            name: "reviewer".to_string(),
            description: "Review".to_string(),
            content: "Review.".to_string(),
            model: Some("sonnet".to_string()),
            ..Default::default()
        }];
        let root = Path::new("/tmp/test");
        for files in [
            generate_kiro_agents(root, &agents).unwrap(),
            generate_copilot_agents(root, &agents).unwrap(),
            generate_cursor_agents(root, &agents).unwrap(),
        ] {
            assert!(!files[0].1.contains("model:"), "{}", files[0].1);
        }
    }

    #[test]
    fn test_mcp_wildcard_translates_between_gemini_and_kiro() {
        assert_eq!(gemini_tools(&["mcp_*".to_string()]), vec!["mcp_*"]);
        assert_eq!(gemini_tools(&["@mcp".to_string()]), vec!["mcp_*"]);
        assert_eq!(kiro_tools(&["mcp_*".to_string()]), vec!["@mcp"]);
    }

    #[test]
    fn test_kiro_todo_tool_is_todo() {
        assert_eq!(kiro_tools(&["TodoWrite".to_string()]), vec!["todo"]);
        assert_eq!(kiro_tools(&["write_todos".to_string()]), vec!["todo"]);
    }

    #[test]
    fn test_current_claude_code_tools_pass_through() {
        let tools: Vec<String> = [
            "Read",
            "Workflow",
            "ListAgents",
            "ScheduleWakeup",
            "SendUserFile",
        ]
        .iter()
        .map(|t| t.to_string())
        .collect();
        assert_eq!(claude_tools(&tools), tools);
    }

    #[test]
    fn test_bundled_files_skip_metadata_and_nested_skills() {
        let dir = tempfile::tempdir().unwrap();
        let skill = dir.path().join("deploy");
        std::fs::create_dir_all(skill.join("scripts")).unwrap();
        std::fs::create_dir_all(skill.join("agents")).unwrap();
        std::fs::create_dir_all(skill.join("nested")).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: deploy\n---\nRun.\n").unwrap();
        std::fs::write(skill.join("scripts/run.sh"), "echo\n").unwrap();
        std::fs::write(skill.join("agents/openai.yaml"), "policy: {}\n").unwrap();
        std::fs::write(skill.join(".DS_Store"), "x").unwrap();
        std::fs::write(
            skill.join("nested/SKILL.md"),
            "---\nname: nested\n---\nN.\n",
        )
        .unwrap();
        std::fs::write(skill.join("logo.png"), [0xffu8, 0xfe, 0x00]).unwrap();

        let files = read_bundled_files(&skill).unwrap();

        assert_eq!(files.keys().collect::<Vec<_>>(), vec!["scripts/run.sh"]);
        assert_eq!(
            uncarried_skill_files(&skill).unwrap(),
            vec![skill.join("logo.png")]
        );
    }

    /// A marked folder whose skill left the source is swept, but never a
    /// file the current output still writes there.
    #[test]
    fn test_stale_skill_folder_keeps_expected_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("demo");
        std::fs::create_dir_all(folder.join(".claude-plugin")).unwrap();
        std::fs::write(folder.join(SKILL_MARKER), SKILL_MARKER_CONTENT).unwrap();
        std::fs::write(folder.join("SKILL.md"), "---\nname: demo\n---\nOld.\n").unwrap();
        let manifest = folder.join(".claude-plugin/plugin.json");
        std::fs::write(&manifest, "{\"name\":\"demo\"}\n").unwrap();

        let none = std::collections::HashSet::new();
        assert_eq!(
            stale_skill_folder_files(&folder, &none).unwrap().len(),
            3,
            "every file of a skill that left the source is stale"
        );

        let expected: std::collections::HashSet<PathBuf> = [manifest.clone()].into();
        let stale = stale_skill_folder_files(&folder, &expected).unwrap();
        assert!(!stale.contains(&manifest), "{stale:?}");
        assert!(stale.contains(&folder.join("SKILL.md")));
    }

    #[test]
    fn test_kiro_allowed_subagents_translate_both_ways() {
        let list = |tools: &[&str]| tools.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let kiro = kiro_tools(&list(&["Read", "Agent(planner, reviewer)"]));
        assert!(kiro.contains(&"subagent/planner".to_string()), "{kiro:?}");
        assert!(kiro.contains(&"subagent/reviewer".to_string()), "{kiro:?}");
        assert!(!kiro.contains(&"subagent".to_string()), "{kiro:?}");

        let mut read = list(&["read", "task", "subagent/team/planner"]);
        normalize_kiro_tools(&mut read);
        assert_eq!(read, list(&["read", "todo", "Agent(planner)"]));
        // The plain tag allows them all.
        let mut all = list(&["subagent", "subagent/planner"]);
        normalize_kiro_tools(&mut all);
        assert_eq!(all, list(&["subagent"]));
    }

    #[test]
    fn test_claude_whole_server_with_double_underscore() {
        assert_eq!(
            claude_tools(&["@reports__v2".to_string(), "@github".to_string()]),
            ["mcp__reports__v2__*", "mcp__github"]
        );
    }

    #[test]
    fn test_kilo_writes_a_model_variant_in_its_own_key() {
        let agent = NormalizedAgent {
            name: "rev".to_string(),
            description: "R".to_string(),
            content: "P".to_string(),
            model: Some("anthropic/claude-x#high".to_string()),
            ..Default::default()
        };
        let agents = std::slice::from_ref(&agent);
        let kilo = &generate_kilo_agents_md(Path::new("/p"), agents).unwrap()[0].1;
        assert!(kilo.contains("model: anthropic/claude-x\n"), "{kilo}");
        assert!(kilo.contains("variant: high\n"), "{kilo}");
        let opencode = &generate_opencode_agents_md(Path::new("/p"), agents).unwrap()[0].1;
        assert!(opencode.contains("anthropic/claude-x#high"), "{opencode}");
        assert!(!opencode.contains("variant"), "{opencode}");
    }

    #[test]
    fn test_codex_agent_without_description_is_not_loaded() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".codex/agents");
        std::fs::create_dir_all(&dir).unwrap();
        let bare = "name = \"a\"\ndeveloper_instructions = \"Do.\"\n";
        std::fs::write(dir.join("a.toml"), bare).unwrap();
        std::fs::write(
            dir.join("b.toml"),
            "name = \"b\"\ndescription = \"B\"\ndeveloper_instructions = \"Do.\"\n",
        )
        .unwrap();
        let agents = read_codex_agents(tmp.path()).unwrap();
        assert_eq!(agents.len(), 1, "{agents:?}");
        assert_eq!(agents[0].name, "b");
    }
}
